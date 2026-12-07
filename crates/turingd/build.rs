use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn collect_files(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(&path, base, out);
        } else if path.is_file() {
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, path));
        }
    }
}

fn content_type(rel: &str) -> &'static str {
    if rel.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if rel.ends_with(".js") || rel.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if rel.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if rel.ends_with(".woff2") {
        "font/woff2"
    } else if rel.ends_with(".svg") {
        "image/svg+xml"
    } else if rel.ends_with(".png") {
        "image/png"
    } else if rel.ends_with(".json") {
        "application/json; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn should_precompress(rel: &str) -> bool {
    !rel.ends_with(".woff2") && !rel.ends_with(".png") && !rel.ends_with(".gif")
}

fn compress_br(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 11, 22);
    writer.write_all(data).unwrap();
    drop(writer);
    out
}

fn compress_gz(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(data).unwrap();
    enc.finish().unwrap()
}

fn main() {
    println!("cargo:rerun-if-changed=web/dist");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dist_dir = PathBuf::from("web/dist");
    let assets_out = out_dir.join("embedded_assets");
    let _ = fs::remove_dir_all(&assets_out);
    fs::create_dir_all(&assets_out).unwrap();

    let mut files = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut files);
    }

    let mut code = String::new();
    code.push_str("pub struct EmbeddedAsset {\n");
    code.push_str("    pub path: &'static str,\n");
    code.push_str("    pub content_type: &'static str,\n");
    code.push_str("    pub raw: &'static [u8],\n");
    code.push_str("    pub br: Option<&'static [u8]>,\n");
    code.push_str("    pub gz: Option<&'static [u8]>,\n");
    code.push_str("}\n\n");
    code.push_str("pub static ASSETS: &[EmbeddedAsset] = &[\n");

    for (idx, (rel, src_path)) in files.iter().enumerate() {
        println!("cargo:rerun-if-changed={}", src_path.display());
        let raw = fs::read(src_path).unwrap();
        let raw_file = assets_out.join(format!("asset_{idx}.raw"));
        fs::write(&raw_file, &raw).unwrap();

        let (br_expr, gz_expr) = if should_precompress(rel) && raw.len() >= 128 {
            let br = compress_br(&raw);
            let gz = compress_gz(&raw);
            let br_expr = if br.len() < raw.len() {
                let f = assets_out.join(format!("asset_{idx}.br"));
                fs::write(&f, &br).unwrap();
                format!("Some(include_bytes!({:?}))", f.to_string_lossy())
            } else {
                "None".to_string()
            };
            let gz_expr = if gz.len() < raw.len() {
                let f = assets_out.join(format!("asset_{idx}.gz"));
                fs::write(&f, &gz).unwrap();
                format!("Some(include_bytes!({:?}))", f.to_string_lossy())
            } else {
                "None".to_string()
            };
            (br_expr, gz_expr)
        } else {
            ("None".to_string(), "None".to_string())
        };

        code.push_str(&format!(
            "    EmbeddedAsset {{ path: {:?}, content_type: {:?}, raw: include_bytes!({:?}), br: {}, gz: {} }},\n",
            rel,
            content_type(rel),
            raw_file.to_string_lossy(),
            br_expr,
            gz_expr
        ));
    }

    code.push_str("];\n");
    fs::write(out_dir.join("assets_generated.rs"), code).unwrap();
}
