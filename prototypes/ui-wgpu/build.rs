// Counts lines of Rust in src/ for the bench JSON's `loc` field.
fn count(dir: &std::path::Path) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            n += count(&p);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            n += std::fs::read_to_string(&p).map(|s| s.lines().count()).unwrap_or(0);
        }
    }
    n
}
fn main() {
    println!("cargo:rerun-if-changed=src");
    let n = count(std::path::Path::new("src"));
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{}/loc.rs", out), format!("{}", n)).unwrap();
}
