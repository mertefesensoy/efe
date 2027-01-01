"""Plants one fault at a time in the runtime and says which tests notice it. `faults.py K N` takes every N-th.

The tests read the .efe files and raw.s when they run, so they are built once."""
import json, pathlib, re, subprocess, sys, time

ROOT = pathlib.Path('.').resolve()
RT = ROOT / 'runtime'
LISTS, TEXT = 'backend_run_lists', 'backend_text_lists'
ALL = [LISTS, TEXT]
HELP = 'crates/efe_cli/tests/backend_common/containers.rs'
FREE = 'crates/efe_cli/tests/backend_files/lists/free.efe'

F = []
def fault(what, tests, path, old, new): F.append((what, tests, path, old, new))
L, T = [LISTS], [TEXT]
fault('growing with drop', L, 'lists.efe', '        memory.release(xs, widths.bytes(tag, if widths.step(tag) == 0 { 0 } else { raw.load64(xs + 24) }));\n', '        raw.drop(xs);\n')
fault('a copy without keep on items', L, 'lists.efe', '        if part != 0 { raw.keep(part); }\n', '')
fault('a copy without keep on the node', L, 'lists.efe', '    raw.keep(raw.load64(p + 8));\n    let mut i', '    let mut i')
fault('a shared list with room changed in place', L, 'lists.efe', '    if alone && n <= raw.load64(xs + 24) { return xs; }', '    if n <= raw.load64(xs + 24) { return xs; }')
fault('the fast push into a shared list', L, 'lists.efe', ' && n < raw.load64(xs + 24) && raw.sole(xs) {', ' && n < raw.load64(xs + 24) {')
fault('a part that moved out gets a count', L, 'lists.efe', '        if part != 0 { raw.keep(part); }', '        raw.keep(part);')
fault('the old part is dropped though it moved out', L, 'lists.efe', '    if tag == 0 && old != 0 { raw.drop(old); }', '    if tag == 0 { raw.drop(old); }')
fault('the old part is not dropped', L, 'lists.efe', '    if tag == 0 && old != 0 { raw.drop(old); }', '')
fault('pop forgets the item', L, 'lists.efe', '    if raw.load32(p + 4) == 0 { raw.drop(raw.load64(p + 32 + n * 8)); }\n    p\n', '    p\n')
fault('a missing sign', L, 'widths.efe', '    if tag == 4 && v > 32767 {', '    if tag == 4 && v > 65535 {')
fault('room for one item too few', L, 'lists.efe', '    let p = open(xs, n + 1, code, payload);\n    put(p, raw.load32(p + 4), n, code, payload);', '    let p = open(xs, n, code, payload);\n    put(p, raw.load32(p + 4), n, code, payload);')
fault('a slice without counts', L, 'lists.efe', '    if tag == 0 { shared(p, 0, end - start); }', '')
fault('concat counts one too few', L, 'lists.efe', '    if tag == 0 { shared(p, n, n + more); }', '    if tag == 0 { shared(p, n + 1, n + more); }')
fault('insert moves down', L, 'lists.efe', 'raw.copy_up(p + 32', 'raw.copy(p + 32')
fault('a new type is not stored', L, 'lists.efe', '        raw.store64(p + 8, types.list_of(new));\n        raw.drop(node);\n', '')
fault('the old type is not dropped', L, 'lists.efe', '        raw.drop(node);\n', '')
fault('a freed list forgets its items', L, FREE, '            if tag == 0 { chain = each(dead, raw.load64(dead + 16), chain); }', '')
fault('a freed list walks its room', L, FREE, '            if tag == 0 { chain = each(dead, raw.load64(dead + 16), chain); }', '            if tag == 0 { chain = each(dead, raw.load64(dead + 24), chain); }')
fault('a freed object forgets its node', L, FREE, '        chain = raw.drop_later(node, chain);\n', '')
fault('the check of the length is off by one', L, 'lists.efe', '    if i >= end {', '    if i > end {')
fault('a chain that forgets what was on it', L, FREE, 'chain = word / 1048576 * 16;', 'chain = 0;')
fault('a freed list of numbers gives back too little', L, FREE, 'else { raw.load64(dead + 24) });', 'else { raw.load64(dead + 16) });')
fault('a freed node forgets its parts', L, FREE, 'chain = each(dead, parts, chain);', '')
fault('the longest list is one too long', T, 'widths.efe', '140737488355296 / step(tag)', '140737488355296 / step(tag) + 1')
fault('a list that grows is copied each time', T + L, 'lists.efe', 'if alone { sizes.grown(bytes) } else { bytes }', 'bytes')
fault('no memory names another length', L, 'lists.efe', 'if p == 0 { bounds.memory(n); }\n    raw.store64(p + 16, 0);', 'if p == 0 { bounds.memory(n + 1); }\n    raw.store64(p + 16, 0);')
fault('a list without memory goes on', L, 'lists.efe', 'if p == 0 { bounds.memory(n); }\n    raw.store64(p + 16, 0);', 'raw.store64(p + 16, 0);')
fault('bytes that move up start at the wrong end', L, HELP, '  sub rcx, 8\n  mov rax, qword ptr [rsi + rcx]', '  sub rcx, 8\n  mov rax, qword ptr [rsi]')
fault('the rest of the bytes that move up is lost', L, HELP, '.L15:\n  test rcx, rcx\n  je .L16', '.L15:\n  jmp .L16')
fault('drop_later frees one too early', L, HELP, r'sub dword ptr [rax], 1   # count\\n  jne {after}', r'sub dword ptr [rax], 1   # count\\n  jl {after}')
fault('the link forgets the tag', L, HELP, 'mov edx, dword ptr [rax + 4]', 'mov edx, 0')
fault('a static empty list without a tag', L, HELP, 'if k == 21 { 255 }', 'if k == 21 { 0 }')
fault('equal: the lengths are not compared', L, 'equals.efe', '    if n != raw.load64(b + 16) { return false; }\n', '')
fault('equal: only the first items', L, 'equals.efe', '    while i < n && item(a, b, tag, i) {', '    while i < 1 && item(a, b, tag, i) {')
fault('equal: NaN equals itself', L, 'equals.efe', '    if v % sign > infinity(code) { return false; }\n', '')
fault('equal: 0 and -0 differ', L, 'equals.efe', ' || v % sign == 0 && w % sign == 0', '')
fault('equal: the rest of the bytes is not read', L, 'equals.efe', '    while i < n && raw.load8(', '    while i + 8 < n && raw.load8(')
fault('equal: eight bytes without a check of the end', L, 'equals.efe', 'while n - i >= 8 &&', 'while n - i >= 1 &&')
fault('equal: the rest of the outer list is forgotten', L, 'equals.efe', 'if i < n { stack = pending.push(stack, x, y, i); }', '')
fault('equal: the stack stays', L, 'equals.efe', '    pending.done(stack);\n    same', '    same')
fault('show: the stack stays', L, 'shows.efe', '    pending.done(stack);\n}', '}')
fault('show: no comma after an inner list', L, 'shows.efe', 'if i > 0 { output.text(raw.text(", ")); }', 'if i > 0 && raw.load32(x + 4) != 0 { output.text(raw.text(", ")); }')
fault('a walk without memory goes on', L, 'pending.efe', '    if p == 0 { bounds.memory(0); }\n', '')
fault('a type of a list without memory goes on', L, 'types.efe', 'let p = memory.object(40, 6, raw.types());\n    if p == 0 { bounds.memory(0); }', 'let p = memory.object(40, 6, raw.types());')
fault('a new type without memory goes on', L, 'types.efe', 'raw.load32(a + 4), raw.types());\n    if p == 0 { bounds.memory(0); }', 'raw.load32(a + 4), raw.types());')
fault('the type of a list says nothing of what is inside', L, 'types.efe', 'if flags / 8 % 2 == 1 { flags - 8 } else { flags }', '0')
fault('mixed: a flag of the second one is lost', L, 'types.efe', '(has(a, bit) || has(b, bit))', 'has(a, bit)')
fault('mixed: a part that lacks something is not seen', L, 'types.efe', 'if has(part, 4) && !has(p, 4)', 'if false')
fault('show: a range without its end', L, 'shows.efe', 'raw.load32(p + 36)', '0')
fault('show: a bound that is missing is shown', L, 'shows.efe', 'if code != 0 { bounds', 'if true { bounds')
fault('show: an inner text without quotes', L, 'shows.efe', 'strings.quoted(p, 0);', 'output.text(p);')
fault('pending: an entry is lost when the stack grows', L, 'pending.efe', 'stack + 32, n * 24)', 'stack + 32, n * 24 - 24)')
fault('pending: room for one entry too few', L, 'pending.efe', '56 + n * 24', '33 + n * 24')
fault('joined: what the second lacks is not seen', L, 'types.efe', 'if other == 1 { return if kind == 1 { 0 } else { 2 }; }', 'if other == 1 { return 0; }')
fault('joined: only the first part is compared', L, 'types.efe', 'let mut i = raw.load32(x + 20) - 1;', 'let mut i: u64 = 0;')
fault('joined: two structs are the same', L, 'types.efe', 'if raw.load64(x + 24) != raw.load64(y + 24) { return 4; }', '')
fault('joined: an enum without arguments holds all', L, 'types.efe', 'if parts == 0 { 1 } else { 2 }', '2')
fault('mixed: a part gets no count', L, 'types.efe', '                if part == 1 { raw.keep(w); } else { raw.keep(v); }\n', '')
fault('mixed: the wrong one of two parts', L, 'types.efe', 'if part == 1 { w } else { v });', 'v);')
fault('the joined type is not dropped', L, 'lists.efe', '    raw.drop(new);\n', '')
fault('joined: a float after whole numbers is not seen', L, 'types.efe', 'if code == 17 && other == 19 { return 1; }', 'if code == 17 && other == 19 { return 0; }')
fault('a code of a number without a type is lost', L, 'lists.efe', 'raw.store64(xs + 32 + i * 16, code);', 'raw.store64(xs + 32 + i * 16, 17);')
fault('a length is not checked before its size is computed', L, 'lists.efe', '    if n > widths.most(tag) { bounds.memory(n); }\n', '')

def binaries():
    out = subprocess.run(['cargo', 'test', '--release', '--locked', '-p', 'efe_cli', '--no-run', '--message-format=json']
                         + [a for t in ALL for a in ('--test', t)], stdout=subprocess.PIPE, check=True, text=True, encoding='utf-8').stdout
    found = {}
    for line in out.splitlines():
        m = json.loads(line) if line.startswith('{') else {}
        if m.get('reason') == 'compiler-artifact' and m.get('executable') and m['target']['name'] in ALL:
            found[m['target']['name']] = m['executable']
    assert sorted(found) == sorted(ALL), found
    return found

def run(found, tests):
    failed = []
    for t in tests:
        p = subprocess.run([found[t]], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8', errors='replace', cwd=ROOT / 'crates' / 'efe_cli')
        names = re.findall(r'^test (\S+) \.\.\. FAILED', p.stdout, re.M)
        assert (p.returncode == 0) == (not names), p.stdout[-3000:]
        failed += names
        if failed: break
    return failed

def main():
    k, n = int(sys.argv[1]), int(sys.argv[2])
    global F
    if len(sys.argv) > 3: F = [f for f in F if any(w in f[0] for w in sys.argv[3].split(';'))]
    for what, tests, path, old, new in F:
        file = ROOT / path if '/' in path else RT / path
        c = file.read_text(encoding='utf-8').count(old)
        assert c == 1, (what, c)
    if n == 0: return print(len(F), 'faults, each has its place')
    rust = [f for f in F if '/' in f[2]]
    plain = [f for f in F if '/' not in f[2]]
    found = binaries()
    base = run(found, ALL)
    assert base == [], f'without a fault: {base}'
    missed = []
    mine = plain[k::n] + rust[k::n]
    for what, tests, path, old, new in mine:
        start = time.time()
        file = ROOT / path if '/' in path else RT / path
        good = file.read_text(encoding='utf-8')
        file.write_text(good.replace(old, new), encoding='utf-8', newline='\n')
        try:
            failed = run(binaries() if '/' in path else found, tests)
        finally:
            file.write_text(good, encoding='utf-8', newline='\n')
        print(f'{"FOUND " if failed else "MISSED"} | {what} | {", ".join(failed)} | {time.time() - start:.0f} s', flush=True)
        if not failed: missed.append(what)
    print(f'{len(mine) - len(missed)} of {len(mine)} found; missed: {missed}')

main()
