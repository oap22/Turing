use std::ffi::{CString, c_void};

#[repr(C)]
struct BlobVtbl {
    qi: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut Blob) -> u32,
    ptr: unsafe extern "system" fn(*mut Blob) -> *const u8,
    size: unsafe extern "system" fn(*mut Blob) -> usize,
}
#[repr(C)]
struct Blob {
    vtbl: *const BlobVtbl,
}

#[link(name = "d3dcompiler_47")]
unsafe extern "system" {
    fn D3DCompile(
        src: *const c_void, len: usize, name: *const i8, defines: *const c_void, include: *const c_void,
        entry: *const i8, target: *const i8, f1: u32, f2: u32, code: *mut *mut Blob, errs: *mut *mut Blob,
    ) -> i32;
}

const MODULES: [&str; 8] = ["quad", "opaque_quad", "shadow", "path_tile", "underline", "monochrome_sprite", "subpixel_sprite", "polychrome_sprite"];

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let src = std::fs::read(&a[1]).expect("read hlsl");
    let out = std::path::PathBuf::from(&a[2]);
    std::fs::create_dir_all(&out).unwrap();
    let name = CString::new("shaders.hlsl").unwrap();
    for m in MODULES {
        for (stage, suf) in [("vertex", "vs"), ("fragment", "ps")] {
            let entry = CString::new(format!("{m}_{stage}")).unwrap();
            let target = CString::new(format!("{suf}_4_1")).unwrap();
            let mut code: *mut Blob = std::ptr::null_mut();
            let mut errs: *mut Blob = std::ptr::null_mut();
            // D3DCOMPILE_OPTIMIZATION_LEVEL3, same as fxc /O3
            let hr = unsafe {
                D3DCompile(src.as_ptr() as _, src.len(), name.as_ptr(), std::ptr::null(), std::ptr::null(), entry.as_ptr(), target.as_ptr(), 1 << 15, 0, &mut code, &mut errs)
            };
            if hr < 0 {
                let msg = if errs.is_null() { String::new() } else { unsafe { let v = &*(*errs).vtbl; String::from_utf8_lossy(std::slice::from_raw_parts((v.ptr)(errs), (v.size)(errs))).into_owned() } };
                eprintln!("{m}_{stage}: hr={hr:#x} {msg}");
                std::process::exit(1);
            }
            let bytes = unsafe { let v = &*(*code).vtbl; std::slice::from_raw_parts((v.ptr)(code), (v.size)(code)).to_vec() };
            std::fs::write(out.join(format!("{m}_{suf}.cso")), &bytes).unwrap();
            println!("{m}_{suf}.cso {} bytes", bytes.len());
        }
    }
}
