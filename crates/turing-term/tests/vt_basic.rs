//! libghostty-vt on aarch64: feed bytes, read back cells and the cursor,
//! and round-trip a snapshot (what turingd sends on attach).

use libghostty_vt::snapshot::Decoder;
use turing_term::vt::{self, GridView, Reader};

fn grid(t: &libghostty_vt::Terminal<'_>) -> GridView {
    let mut g = GridView::default();
    Reader::new().read(t, &mut g);
    g
}

#[test]
fn feeds_bytes_reads_cells_and_cursor() {
    let mut t = vt::new_terminal(20, 5);
    t.vt_write(b"hi \x1b[31mX\x1b[0m\r\nab\x1b[1;4mc");
    let g = grid(&t);
    assert_eq!(g.cols, 20);
    assert_eq!(g.rows, 5);
    assert_eq!(g.cell(0, 0).unwrap().text, "h");
    assert_eq!(g.cell(1, 0).unwrap().text, "i");
    let x = g.cell(3, 0).unwrap();
    assert_eq!(x.text, "X");
    assert_eq!(x.fg, vt::ANSI16[1], "palette red from Kanagawa Dragon");
    let c = g.cell(2, 1).unwrap();
    assert!(c.bold && c.underline);
    assert_eq!(g.cursor, Some((3, 1)));
    assert_eq!((t.cursor_x().unwrap(), t.cursor_y().unwrap()), (3, 1));
    assert!(!g.alt_screen);
}

#[test]
fn wide_chars_and_alt_screen() {
    let mut t = vt::new_terminal(20, 5);
    t.vt_write("日本".as_bytes());
    let g = grid(&t);
    assert_eq!(g.cell(0, 0).unwrap().text, "日");
    assert_eq!(g.cell(2, 0).unwrap().text, "本");
    assert_eq!(g.cursor, Some((4, 0)));
    t.vt_write(b"\x1b[?1049h\x1b[Hvim");
    let g = grid(&t);
    assert!(g.alt_screen);
    assert_eq!(g.cell(0, 0).unwrap().text, "v");
}

#[test]
fn snapshot_round_trip_is_cell_exact() {
    let mut t = vt::new_terminal(40, 6);
    for i in 0..200 {
        t.vt_write(format!("\x1b[3{}mline {i}\x1b[0m\r\n", i % 8).as_bytes());
    }
    t.vt_write(b"\x1b[1mbold\x1b[0m $ ");
    let snap = t.encode_snapshot_alloc(None).unwrap().unwrap().to_vec();
    let mut u = Decoder::new_buf(&snap).unwrap().decode().unwrap();
    vt::apply_theme(&mut u);
    assert_eq!(vt::dump(&grid(&t)), vt::dump(&grid(&u)));
    // and both keep agreeing when fed the same bytes afterwards
    t.vt_write(b"more\r\n\x1b[42mgreen bg\x1b[0m");
    u.vt_write(b"more\r\n\x1b[42mgreen bg\x1b[0m");
    assert_eq!(vt::dump(&grid(&t)), vt::dump(&grid(&u)));
}
