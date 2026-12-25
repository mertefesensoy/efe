//! A checker and a loader for Windows programs (PE32+, x86-64), written from
//! Microsoft's description of the format, without the writer in `compiler/pe/`: neither
//! uses the other's code or constants (decision pe-4 of its record). One number does have
//! the same source in both: the largest size of a program, which was measured once.
//!
//! [`check`] knows what the writer promises, which is more than Windows asks for:
//! every byte of the file has one right value once the object is known.
//! [`Image::load`] does what Windows does with a program.

use std::ops::Range;

/// One function of a DLL, and the slot where the program looks for its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub dll: String,
    pub name: String,
    pub slot: usize,
}

/// A section as its header describes it.
#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    /// Its place in memory, from the program's start, and its size there.
    pub rva: usize,
    pub size: usize,
    /// Its place and size in the file.
    pub at: usize,
    pub raw: usize,
}

/// A program that passed [`check`].
#[derive(Debug)]
pub struct Image<'a> {
    file: &'a [u8],
    pub sections: Vec<Section>,
    pub imports: Vec<Import>,
    /// Where the import tables start in memory: after the object's own `.rdata`, which
    /// this checker can't tell from the zeros between the two.
    pub tables: Option<usize>,
    /// The places in memory of the addresses that Windows corrects, in ascending order.
    pub addresses: Vec<usize>,
    /// The functions that Windows can unwind, by their places in memory and in their order.
    pub functions: Vec<Range<usize>>,
    pub entry: usize,
    /// Its size in memory.
    pub size: usize,
    pub stack_reserve: u64,
    pub stack_commit: u64,
}

const PAGE: usize = 4096;
const SECTOR: usize = 512;
const HEADERS: usize = 0x188;
/// Where the program asks to be loaded.
pub const PREFERRED: u64 = 0x1_4000_0000;

/// The names a section can have, in the order of the file, with their rights.
const KINDS: [(&str, u32); 7] = [
    (".text", 0x6000_0020),
    (".rdata", 0x4000_0040),
    (".data", 0xC000_0040),
    (".bss", 0xC000_0080),
    (".pdata", 0x4000_0040),
    (".xdata", 0x4000_0040),
    (".reloc", 0x4200_0040),
];

/// The first 128 bytes: the DOS header and the program that DOS would run.
fn dos() -> Vec<u8> {
    let mut b = vec![0; 128];
    let header: [u16; 14] = [0x5A4D, 0x90, 3, 0, 4, 0, 0xFFFF, 0, 0xB8, 0, 0, 0, 0x40, 0];
    for (i, w) in header.iter().enumerate() {
        b[2 * i..2 * i + 2].copy_from_slice(&w.to_le_bytes());
    }
    b[60] = 0x80;
    let program = b"\x0E\x1F\xBA\x0E\x00\xB4\x09\xCD\x21\xB8\x01\x4C\xCD\x21\
        This program cannot be run in DOS mode.\r\r\n$";
    b[64..64 + program.len()].copy_from_slice(program);
    b
}

fn up(n: usize, a: usize) -> usize {
    n.div_ceil(a) * a
}

/// The little-endian number of `width` bytes at `at`, or an error past the end.
fn number(b: &[u8], at: usize, width: usize) -> Result<u64, String> {
    let end = at.checked_add(width).filter(|&e| e <= b.len());
    let end = end.ok_or_else(|| format!("{width} bytes at {at:#x} are outside"))?;
    let mut all = [0; 8];
    all[..width].copy_from_slice(&b[at..end]);
    Ok(u64::from_le_bytes(all))
}

fn size(b: &[u8], at: usize) -> Result<usize, String> {
    Ok(usize::try_from(number(b, at, 4)?).expect("32 bits fit"))
}

fn same<T: PartialEq + std::fmt::LowerHex>(what: &str, found: T, want: T) -> Result<(), String> {
    if found == want {
        Ok(())
    } else {
        Err(format!("{what} is {found:#x} and must be {want:#x}"))
    }
}

fn zeros(what: &str, b: &[u8]) -> Result<(), String> {
    match b.iter().position(|&x| x != 0) {
        None => Ok(()),
        Some(i) => Err(format!("{what} isn't 0 at its byte {i:#x}")),
    }
}

/// `file` as a program, or the first rule that it breaks. No file makes it panic.
pub fn check(file: &[u8]) -> Result<Image<'_>, String> {
    if file.len() < HEADERS || file.len() % SECTOR != 0 {
        return Err(format!("the file has {} bytes", file.len()));
    }
    if file[..128] != dos()[..] {
        return Err("the DOS header or its program is different".to_owned());
    }
    same("the signature", number(file, 0x80, 4)?, 0x4550)?;
    same("the machine", number(file, 0x84, 2)?, 0x8664)?;
    let count = usize::try_from(number(file, 0x86, 2)?).expect("16 bits fit");
    if count == 0 || count > KINDS.len() {
        return Err(format!("there are {count} sections"));
    }
    zeros("the time or the symbol table", &file[0x88..0x94])?;
    same("the optional header's size", number(file, 0x94, 2)?, 0xF0)?;
    same("the file's kind", number(file, 0x96, 2)?, 0x22)?;

    let sections = sections(file, count)?;
    let last = sections.last().expect("there is one");
    let size_in_memory = up(last.rva + last.size, PAGE);
    let headers = up(HEADERS + 40 * count, SECTOR);
    if file.len() != last_byte(&sections, headers) {
        return Err("the file has bytes after its last section".to_owned());
    }
    // The bytes of the sections of each sort, as the optional header sums them.
    let sum = |sort: &dyn Fn(&str) -> bool| -> u64 {
        let of = sections.iter().filter(|s| sort(&s.name));
        of.map(|s| up(s.size, SECTOR) as u64).sum()
    };
    let field = |at: usize, width: usize| number(file, 0x98 + at, width);
    let entry = size(file, 0x98 + 16)?;
    for (what, found, want) in [
        ("the magic number", field(0, 2)?, 0x20B),
        ("the linker's version", field(2, 2)?, 0),
        ("the size of code", field(4, 4)?, sum(&|n| n == ".text")),
        (
            "the size of data",
            field(8, 4)?,
            sum(&|n| n != ".text" && n != ".bss"),
        ),
        ("the size of zeros", field(12, 4)?, sum(&|n| n == ".bss")),
        ("the base of code", field(20, 4)?, 0x1000),
        ("the preferred address", field(24, 8)?, PREFERRED),
        ("the alignment in memory", field(32, 4)?, 0x1000),
        ("the alignment in the file", field(36, 4)?, 0x200),
        ("the system's version", field(40, 4)?, 6),
        ("the program's version", field(44, 4)?, 0),
        ("the subsystem's version", field(48, 4)?, 6),
        ("the reserved version", field(52, 4)?, 0),
        ("the size in memory", field(56, 4)?, size_in_memory as u64),
        ("the size of the headers", field(60, 4)?, headers as u64),
        ("the checksum", field(64, 4)?, 0),
        ("the subsystem", field(68, 2)?, 3),
        ("the DLL characteristics", field(70, 2)?, 0x8160),
        ("the heap's reserve", field(88, 8)?, 0x10_0000),
        ("the heap's commit", field(96, 8)?, 0x1000),
        ("the loader's flags", field(104, 4)?, 0),
        ("the number of directories", field(108, 4)?, 16),
    ] {
        same(what, found, want)?;
    }
    // The largest program that Windows 11 takes (measured on build 26300).
    if size_in_memory > 0x7700_0000 {
        return Err("it needs more memory than Windows gives a program".to_owned());
    }
    let code = &sections[0];
    if code.name != ".text" || entry < code.rva || entry >= code.rva + code.size {
        return Err(format!("the entry {entry:#x} is outside .text"));
    }
    let mut image = Image {
        file,
        sections,
        imports: Vec::new(),
        tables: None,
        addresses: Vec::new(),
        functions: Vec::new(),
        entry,
        size: size_in_memory,
        stack_reserve: field(72, 8)?,
        stack_commit: field(80, 8)?,
    };
    image.imports = image.directories()?;
    image.tables = image.imports.iter().map(|i| i.slot).min();
    image.addresses = image.corrections()?;
    image.functions = image.functions()?;
    Ok(image)
}

/// The section headers, each checked against the one before.
fn sections(file: &[u8], count: usize) -> Result<Vec<Section>, String> {
    let table = HEADERS + 40 * count;
    let headers = up(table, SECTOR);
    if file.len() < headers {
        return Err("the headers are cut off".to_owned());
    }
    zeros("the space after the headers", &file[table..headers])?;
    let (mut rva, mut at) = (PAGE, headers);
    let mut kinds = KINDS.iter();
    let mut out = Vec::new();
    for i in 0..count {
        let h = HEADERS + 40 * i;
        let name = |n: &str| {
            let mut padded = [0; 8];
            padded[..n.len()].copy_from_slice(n.as_bytes());
            padded == file[h..h + 8]
        };
        let Some(&(kind, rights)) = kinds.find(|(n, _)| name(n)) else {
            return Err(format!("section {i} is unknown, repeated or out of order"));
        };
        let s = Section {
            name: kind.to_owned(),
            size: size(file, h + 8)?,
            rva: size(file, h + 12)?,
            raw: size(file, h + 16)?,
            at: size(file, h + 20)?,
        };
        if s.size == 0 {
            return Err(format!("{kind} is empty"));
        }
        same(&format!("the address of {kind}"), s.rva, rva)?;
        let (raw, place) = match kind {
            ".bss" => (0, 0),
            _ => (up(s.size, SECTOR), at),
        };
        same(&format!("the size of {kind} in the file"), s.raw, raw)?;
        same(&format!("the place of {kind} in the file"), s.at, place)?;
        zeros("a section's old fields", &file[h + 24..h + 36])?;
        same(
            &format!("the rights of {kind}"),
            number(file, h + 36, 4)?,
            u64::from(rights),
        )?;
        if raw > 0 {
            let bytes = file.get(s.at..s.at + s.raw);
            let bytes = bytes.ok_or_else(|| format!("{kind} is cut off"))?;
            zeros(&format!("the space after {kind}"), &bytes[s.size..])?;
        }
        rva += up(s.size, PAGE);
        at += raw;
        out.push(s);
    }
    Ok(out)
}

fn last_byte(sections: &[Section], headers: usize) -> usize {
    let ends = sections.iter().map(|s| s.at + s.raw);
    ends.max().unwrap_or(0).max(headers)
}

impl Image<'_> {
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// The bytes of `.rdata`, and its address.
    fn rdata(&self) -> Result<(&[u8], usize), String> {
        let s = self.section(".rdata").ok_or("there is no .rdata")?;
        Ok((&self.file[s.at..s.at + s.size], s.rva))
    }

    /// The address and size in the data directory number `i`.
    fn directory(&self, i: usize) -> Result<(usize, usize), String> {
        let at = 0x98 + 112 + 8 * i;
        Ok((size(self.file, at)?, size(self.file, at + 4)?))
    }

    /// Checks `.reloc`, a list of blocks, each for one page of memory: the page, the
    /// block's size, and 2 bytes per field, which are the kind and the place in the page.
    /// A field of the kind 10 is an address of 8 bytes. One of the kind 0 is a filler,
    /// and only the last of a block may be one, where the number of fields is odd.
    fn corrections(&self) -> Result<Vec<usize>, String> {
        let Some(s) = self.section(".reloc") else {
            return match self.directory(5)? {
                (0, 0) => Ok(Vec::new()),
                _ => Err("there are corrections without a .reloc".to_owned()),
            };
        };
        if self.directory(5)? != (s.rva, s.size) {
            return Err("directory 5 isn't .reloc".to_owned());
        }
        let b = &self.file[s.at..s.at + s.size];
        let (mut at, mut next_page) = (0, 0);
        let mut out: Vec<usize> = Vec::new();
        while at < b.len() {
            let (page, block) = (size(b, at)?, size(b, at + 4)?);
            if page % PAGE != 0 || page < next_page {
                return Err(format!("the page {page:#x} is wrong or out of order"));
            }
            if block < 12 || block % 4 != 0 || at + block > b.len() {
                return Err(format!("the block of page {page:#x} has {block} bytes"));
            }
            for i in (8..block).step_by(2) {
                let field = usize::try_from(number(b, at + i, 2)?).expect("16 bits fit");
                if field == 0 && i + 2 == block {
                    continue;
                }
                let place = page + field % PAGE;
                same("the kind of a correction", field / PAGE, 10)?;
                if out.last().is_some_and(|last| place < last + 8) {
                    return Err(format!("the correction at {place:#x} is out of order"));
                }
                let mut others = self.sections.iter().filter(|s| s.name != ".reloc");
                let holds =
                    |s: &&Section| s.raw > 0 && s.rva <= place && place + 8 <= s.rva + s.size;
                let Some(s) = others.find(holds) else {
                    return Err(format!("the correction at {place:#x} is outside"));
                };
                // It would make another unwind record out of the one that the file has.
                if s.name == ".xdata" {
                    return Err(format!("the correction at {place:#x} is in .xdata"));
                }
                out.push(place);
            }
            at += block;
            next_page = page + PAGE;
        }
        Ok(out)
    }

    /// Checks `.pdata`: for each function 12 bytes, which are its start, its end and the
    /// place of its unwind record. Windows needs them in the order of the addresses.
    fn functions(&self) -> Result<Vec<Range<usize>>, String> {
        let Some(s) = self.section(".pdata") else {
            return match self.directory(3)? {
                (0, 0) => Ok(Vec::new()),
                _ => Err("there is a table of functions without a .pdata".to_owned()),
            };
        };
        if self.directory(3)? != (s.rva, s.size) || s.size % 12 != 0 {
            return Err("directory 3 isn't .pdata, or an entry is cut off".to_owned());
        }
        let records = self.section(".xdata").ok_or("there is no .xdata")?;
        let code = &self.sections[0];
        let b = &self.file[s.at..s.at + s.size];
        let mut out: Vec<Range<usize>> = Vec::new();
        for at in (0..b.len()).step_by(12) {
            let (start, end) = (size(b, at)?, size(b, at + 4)?);
            let free = out.last().map_or(code.rva, |r| r.end);
            if start < free || end <= start || end > code.rva + code.size {
                return Err(format!(
                    "the function {start:#x} to {end:#x} is out of place"
                ));
            }
            self.record(records, size(b, at + 8)?, end - start)?;
            out.push(start..end);
        }
        Ok(out)
    }

    /// Checks the unwind record at `rva` for a function of `length` bytes: 4 bytes, and 2
    /// for each step of the prologue, from the last to the first. An odd number of steps is
    /// followed by 2 more bytes. A step has the place where it ends, and what it does: it
    /// pushes a register (0), makes the frame larger (2) or sets the frame register (3).
    ///
    /// A record without a frame register sets none. One with it describes code that begins with
    /// `push rbp; mov rbp, rsp`, so its list ends with these two, the other way round. The rest
    /// may set the register again or make the frame larger, but pushes nothing.
    fn record(&self, s: &Section, rva: usize, length: usize) -> Result<(), String> {
        let at = rva.checked_sub(s.rva).filter(|at| at + 4 <= s.size);
        let at = at.ok_or_else(|| format!("the unwind record {rva:#x} isn't in .xdata"))?;
        same("what is left of an unwind record's place", rva % 4, 0)?;
        let b = &self.file[s.at + at..s.at + s.size];
        same("an unwind record's version", b[0], 1)?;
        let steps = usize::from(b[2]).next_multiple_of(2);
        if usize::from(b[1]) > length || 4 + 2 * steps > b.len() {
            return Err(format!("the unwind record {rva:#x} is too long"));
        }
        let steps = b[4..].chunks_exact(2).take(usize::from(b[2]));
        let (ends, does): (Vec<u8>, Vec<_>) =
            steps.map(|s| (s[0], (s[1] & 0xF, s[1] >> 4))).unzip();
        if let Some((kind, _)) = does.iter().find(|(k, _)| ![0, 2, 3].contains(k)) {
            return Err(format!("the unwind record {rva:#x} has a step {kind}"));
        }
        if ends.first() > Some(&b[1]) || ends.windows(2).any(|w| w[0] < w[1]) {
            return Err(format!("the unwind record {rva:#x} has steps out of order"));
        }
        match (b[3] & 0xF, b[3] >> 4, does.as_slice()) {
            (0, _, all) if all.iter().all(|(kind, _)| *kind != 3) => Ok(()),
            (5, 0, [rest @ .., (3, _), (0, 5)]) if rest.iter().all(|(kind, _)| *kind != 0) => {
                Ok(())
            }
            (register, offset, _) => Err(format!(
                "the unwind record {rva:#x} doesn't fit a function with the frame register \
                 {register} at the offset {offset}"
            )),
        }
    }

    /// Checks the other data directories and reads the import tables. The block of tables
    /// must fill the end of `.rdata` without a gap: slots, directory, lookup table,
    /// the functions' names and the DLLs' names.
    fn directories(&self) -> Result<Vec<Import>, String> {
        for i in (0..16).filter(|i| ![1, 3, 5, 12].contains(i)) {
            if self.directory(i)? != (0, 0) {
                return Err(format!("directory {i} isn't empty"));
            }
        }
        let (directory, directory_size) = self.directory(1)?;
        let (slots, slots_size) = self.directory(12)?;
        if directory == 0 {
            return match (directory_size, slots, slots_size) {
                (0, 0, 0) => Ok(Vec::new()),
                _ => Err("there are import slots without a directory".to_owned()),
            };
        }
        let (b, base) = self.rdata()?;
        let inside = |rva: usize| {
            let at = rva.checked_sub(base).filter(|&at| at < b.len());
            at.ok_or_else(|| format!("{rva:#x} isn't in .rdata"))
        };
        if slots % 16 != 0 || directory != slots + slots_size {
            return Err("the import directory doesn't follow its slots".to_owned());
        }
        let table = inside(directory)?;
        let mut lookup = up(directory + directory_size, 8);
        let space = b.get(directory + directory_size - base..lookup - base);
        zeros(
            "the space after the import directory",
            space.ok_or("the import directory is cut off")?,
        )?;
        let mut slot = slots;
        let mut dlls = Vec::new();
        let mut functions = Vec::new();
        for i in 0.. {
            let field = |k: usize| size(b, table + 20 * i + 4 * k);
            if (0..5).map(field).collect::<Result<Vec<_>, _>>()? == [0; 5] {
                same("the import directory's size", directory_size, 20 * (i + 1))?;
                break;
            }
            same("a lookup table's address", field(0)?, lookup)?;
            same("a DLL's time", field(1)?, 0)?;
            same("a DLL's chain", field(2)?, 0)?;
            same("the address of a DLL's slots", field(4)?, slot)?;
            dlls.push(field(3)?);
            let first = functions.len();
            loop {
                let name = number(b, inside(slot)?, 8)?;
                same("a lookup entry", number(b, inside(lookup)?, 8)?, name)?;
                slot += 8;
                lookup += 8;
                if name == 0 {
                    break;
                }
                let name = usize::try_from(name).map_err(|e| e.to_string())?;
                functions.push((i, slot - 8, name));
            }
            if functions.len() == first {
                return Err(format!("nothing is imported from DLL {i}"));
            }
        }
        same("the size of the slots", slots_size, slot - slots)?;

        // The names follow without a gap, in the order of their places.
        let text = |rva: usize| -> Result<String, String> {
            let from = inside(rva)?;
            let end = b[from..].iter().position(|&x| x == 0);
            let name = &b[from..from + end.ok_or("a name has no end")?];
            if name.is_empty() || !name.iter().all(u8::is_ascii_graphic) {
                return Err(format!("the name at {rva:#x} isn't visible ASCII"));
            }
            Ok(String::from_utf8(name.to_vec()).expect("ASCII"))
        };
        let mut free = lookup;
        let mut places: Vec<usize> = functions.iter().map(|f| f.2).collect();
        places.sort_unstable();
        for place in places {
            if free % 2 != 0 {
                same("the byte before a name", b[inside(free)?], 0)?;
                free += 1;
            }
            same("a name's address", place, free)?;
            same("a name's hint", number(b, inside(place)?, 2)?, 0)?;
            free = place + 2 + text(place + 2)?.len() + 1;
        }
        for &place in &dlls {
            same("a DLL name's address", place, free)?;
            free = place + text(place)?.len() + 1;
        }
        same("the end of .rdata", b.len(), free - base)?;
        let read = |&(dll, slot, name): &(usize, usize, usize)| {
            Ok(Import {
                dll: text(dlls[dll])?,
                name: text(name + 2)?,
                slot,
            })
        };
        functions.iter().map(read).collect()
    }

    /// The program's memory once Windows has loaded it at `base`: every section at its
    /// place, zeros between them, the addresses corrected, and in each slot the address
    /// that `address` gives. The headers are left out, as zeros.
    pub fn load(&self, base: u64, address: impl Fn(&Import) -> u64) -> Vec<u8> {
        let mut memory = vec![0; self.size];
        for s in &self.sections {
            let raw = &self.file[s.at..s.at + s.raw];
            memory[s.rva..s.rva + s.raw].copy_from_slice(raw);
        }
        for &at in &self.addresses {
            let v = number(&memory, at, 8).expect("checked");
            let v = v.wrapping_sub(PREFERRED).wrapping_add(base);
            memory[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        for i in &self.imports {
            memory[i.slot..i.slot + 8].copy_from_slice(&address(i).to_le_bytes());
        }
        memory
    }
}
