use std::time::Instant;
fn main() {
    let mut data = Vec::new();
    for i in 1..=std::env::args().nth(1).unwrap().parse::<u32>().unwrap() { data.extend_from_slice(format!("{i}\r\n").as_bytes()); }
    for mode in ["default", "max_lines_10000"] {
        let mut t = libghostty_vt::Terminal::new(100, 30).unwrap();
        if mode != "default" { t.set_scrollback_max_lines(Some(10_000)).unwrap(); }
        let t0 = Instant::now();
        for c in data.chunks(4096) { t.vt_write(c); }
        println!("{mode}: {:.1} ms, scrollback rows {}", t0.elapsed().as_secs_f64()*1e3, t.scrollback_rows().unwrap());
    }
}
