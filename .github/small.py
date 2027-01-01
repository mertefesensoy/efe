# Only on lane/C-faults: writes down what each question of the search costs.
p='crates/efe_cli/tests/backend_run_random.rs'
s=open(p,encoding='utf8').read()
def sub(a,b):
    global s
    assert s.count(a)==1,a
    s=s.replace(a,b)
sub('    let texts = catch_unwind(|| compile(few)).ok()?;\n','''    static BEGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let begin = BEGIN.get_or_init(std::time::Instant::now);
    let t0 = begin.elapsed().as_secs_f64();
    let texts = catch_unwind(|| compile(few)).ok()?;
    let t1 = begin.elapsed().as_secs_f64();
''')
sub('    shows.iter().position(|&s| s)\n','''    let t2 = begin.elapsed().as_secs_f64();
    let found = shows.iter().position(|&s| s);
    let sizes: Vec<usize> = few.iter().map(|p| p.ir.len()).collect();
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(std::env::var("SEARCH_LOG").unwrap()).unwrap();
    writeln!(f, "{} at {t0:.1} compile {:.1} run {:.1} ir {sizes:?} {found:?}", place.file_name().unwrap().to_string_lossy(), t1 - t0, t2 - t1).unwrap();
    found
''')
open(p,'w',encoding='utf8',newline='\n').write(s)
