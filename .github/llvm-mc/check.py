"""Compare llvm-mc's bytes with cases.txt.  Usage: check.py <llvm-mc> <cases.txt>"""
import struct, subprocess, sys

HEAD = ".intel_syntax noprefix\n.text\n"
KINDS = {1: "ADDR64", 3: "ADDR32NB", 4: "REL32"}


def llvm_mc(tool, text):
    command = [tool, "--triple=x86_64-pc-windows-msvc", "--filetype=obj", "-o", "-", "-"]
    done = subprocess.run(command, input=text.encode(), capture_output=True)
    if done.returncode:
        raise ValueError(done.stderr.decode().strip().replace("\n", " / "))
    return done.stdout


def text_section(obj):
    """The bytes and the relocations of `.text` in a COFF object."""
    _, sections, _, table, symbols, optional, _ = struct.unpack_from("<HHIIIHH", obj)
    names = {}
    strings = table + 18 * symbols
    i = 0
    while i < symbols:
        at = table + 18 * i
        if obj[at : at + 4] == b"\0\0\0\0":
            start = strings + struct.unpack_from("<I", obj, at + 4)[0]
            name = obj[start : obj.index(b"\0", start)]
        else:
            name = obj[at : at + 8].rstrip(b"\0")
        names[i] = name.decode()
        i += 1 + obj[at + 17]
    for s in range(sections):
        at = 20 + optional + 40 * s
        if obj[at : at + 8].rstrip(b"\0") != b".text":
            continue
        size, data, relocs, _, count = struct.unpack_from("<IIIIH", obj, at + 16)
        found = []
        for r in range(count):
            offset, symbol, kind = struct.unpack_from("<IIH", obj, relocs + 10 * r)
            found.append(f"{offset}:{KINDS.get(kind, kind)}:{names[symbol]}")
        return obj[data : data + size].hex(" ").upper(), " ".join(found)
    return "", ""


def cases(path):
    for number, line in enumerate(open(path, encoding="utf-8"), 1):
        if line.strip() and not line.startswith("#"):
            code, relocs, text = (part.strip() for part in line.split("|", 2))
            yield number, code, relocs, text


def main(assemble, path):
    wrong = total = 0
    for number, code, relocs, text in cases(path):
        total += 1
        try:
            got = text_section(assemble(HEAD + text.replace("\\n", "\n") + "\n"))
        except ValueError as error:
            got = (f"error: {error}", "")
        if got != (code, relocs):
            wrong += 1
        mark = "ok   " if got == (code, relocs) else "WRONG"
        print(f"{mark} {number:4} {text}: {got[0]} {got[1]}" + ("" if mark == "ok   " else f"   expected {code} {relocs}"))
    print(f"{total} cases, {wrong} wrong")
    return 1 if wrong or not total else 0


if __name__ == "__main__":
    sys.exit(main(lambda text: llvm_mc(sys.argv[1], text), sys.argv[2]))
