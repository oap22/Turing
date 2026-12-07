// Cthulhu's WSL has the runtime X11/Wayland .so files but not the -dev
// packages, so tools/shim-libs.sh makes unversioned symlinks in shim/lib.
// Point the linker there when that folder exists (Linux only). Other machines
// (the Mac, a normal Linux box) don't need it.
fn main() {
    println!("cargo:rerun-if-changed=shim/lib");
    let target = std::env::var("TARGET").unwrap_or_default();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shim/lib");
    if target.contains("linux") && dir.is_dir() {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }
}
