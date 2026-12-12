//! turingd spike: owns a pty running the user's shell, keeps the truth in a
//! libghostty-vt terminal, keeps a byte ring buffer, and serves clients over
//! 127.0.0.1 with a token.
//!
//!   turingd [--state-dir DIR] [--port N] [--cmd "bash --norc"] [--cols C --rows R] [--foreground]
//!   turingd --status | --dump | --shutdown   (talk to a running daemon)

use std::collections::{HashMap, VecDeque};
use std::ffi::CString;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use libghostty_vt::{Terminal, effect};
use turing_term::proto::{self, *};
use turing_term::vt;

const RING_CAP: usize = 8 << 20;
/// Like mosh's ECHO_TIMEOUT: input is "acked" for prediction checks once it has
/// been in the pty this long, so the app had time to echo it.
const ECHO_GRACE: Duration = Duration::from_millis(50);

enum Ev {
    Pty(Vec<u8>),
    PtyEof,
    Hello { id: u64, tx: Sender<Vec<u8>>, cols: u16, rows: u16, resume: Option<u64> },
    Input { id: u64, seq: u64, data: Vec<u8> },
    Resize { cols: u16, rows: u16, cw: u32, ch: u32 },
    Dump { id: u64, tx: Sender<Vec<u8>> },
    Gone { id: u64 },
    Shutdown,
}

struct Client {
    tx: Sender<Vec<u8>>,
    /// (input_seq, time written to pty) not yet acked
    pending: VecDeque<(u64, Instant)>,
}

struct Effects {
    pty: std::fs::File,
    cell: (u32, u32),
}
impl effect::OnPtyWrite for Effects {
    fn on_pty_write(&mut self, _t: &Terminal<'_>, data: &[u8]) {
        let _ = self.pty.write_all(data);
    }
}
impl effect::OnSize for Effects {
    fn on_size(&mut self, t: &Terminal<'_>) -> Option<libghostty_vt::report::SizeReportSize> {
        Some(libghostty_vt::report::SizeReportSize {
            rows: t.rows().ok()?,
            columns: t.cols().ok()?,
            cell_width: self.cell.0,
            cell_height: self.cell.1,
        })
    }
}
impl effect::OnDeviceAttributes for Effects {
    fn on_device_attributes(&mut self, _t: &Terminal<'_>) -> Option<effect::DeviceAttributes> {
        Some(effect::DeviceAttributes {
            primary: effect::PrimaryDeviceAttributes::new(
                effect::ConformanceLevel::VT220,
                &[effect::DeviceAttributeFeature::COLUMNS_132, effect::DeviceAttributeFeature::ANSI_COLOR],
            ),
            secondary: effect::SecondaryDeviceAttributes {
                device_type: effect::DeviceType::VT220,
                firmware_version: 1,
                rom_cartridge: 0,
            },
            tertiary: effect::TertiaryDeviceAttributes::default(),
        })
    }
}
impl effect::OnXtversion for Effects {
    fn on_xtversion<'t>(&mut self, _t: &'t Terminal<'_>) -> Option<&'t [u8]> {
        Some(b"turingd-spike (libghostty-vt 1.0.2)")
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn pid_alive(pid: u32) -> bool {
    pid != 0 && unsafe { libc::kill(pid as i32, 0) } == 0
}

fn random_token() -> String {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("urandom");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn client_cmd(dir: &Path, kind: u8) -> i32 {
    let s = match proto::connect(dir, 0, 0, None) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("turingd not reachable: {e}");
            return 1;
        }
    };
    let mut r = &s;
    // first frame is the attach snapshot; ignore it
    let _ = proto::read_frame(&mut r);
    if kind == 0 {
        println!("running");
        return 0;
    }
    let mut w = &s;
    proto::write_frame(&mut w, kind, &[]).unwrap();
    if kind == SHUTDOWN {
        return 0;
    }
    loop {
        match proto::read_frame(&mut r) {
            Ok((DUMP_REPLY, p)) => {
                print!("seq {}\n{}", u64_at(&p, 0), String::from_utf8_lossy(&p[8..]));
                return 0;
            }
            Ok(_) => continue,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir: PathBuf = arg(&args, "--state-dir").map(Into::into).unwrap_or_else(proto::default_state_dir);
    if args.iter().any(|a| a == "--status") {
        std::process::exit(client_cmd(&dir, 0));
    }
    if args.iter().any(|a| a == "--dump") {
        std::process::exit(client_cmd(&dir, DUMP));
    }
    if args.iter().any(|a| a == "--shutdown") {
        std::process::exit(client_cmd(&dir, SHUTDOWN));
    }
    if let Ok(ep) = proto::read_endpoint(&dir)
        && pid_alive(ep.pid)
        && TcpStream::connect(("127.0.0.1", ep.port)).is_ok()
    {
        println!("turingd already running (pid {}, port {})", ep.pid, ep.port);
        return;
    }
    let port: u16 = arg(&args, "--port").and_then(|p| p.parse().ok()).unwrap_or(0);
    let cols: u16 = arg(&args, "--cols").and_then(|p| p.parse().ok()).unwrap_or(100);
    let rows: u16 = arg(&args, "--rows").and_then(|p| p.parse().ok()).unwrap_or(30);
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
    let cmd = arg(&args, "--cmd").unwrap_or(shell);

    // Security: loopback only, never 0.0.0.0.
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind 127.0.0.1");
    let port = listener.local_addr().unwrap().port();
    let token = random_token();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let tok_path = dir.join("turingd.token");
    let _ = std::fs::remove_file(&tok_path);
    {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tok_path).unwrap();
        writeln!(f, "port={port}\ntoken={token}\npid={}", std::process::id()).unwrap();
    }
    eprintln!("turingd: listening on 127.0.0.1:{port}, token in {} (0600), shell: {cmd}", tok_path.display());

    // pty + shell
    let (master, child) = spawn_pty(&cmd, cols, rows);
    let (tx, rx) = mpsc::channel::<Ev>();
    {
        let tx = tx.clone();
        let mut f = unsafe { std::fs::File::from_raw_fd(libc::dup(master)) };
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            loop {
                match f.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        let _ = tx.send(Ev::PtyEof);
                        return;
                    }
                    Ok(n) => {
                        if tx.send(Ev::Pty(buf[..n].to_vec())).is_err() {
                            return;
                        }
                    }
                }
            }
        });
    }
    {
        let tx = tx.clone();
        let token = token.clone();
        std::thread::spawn(move || {
            let mut next_id = 1u64;
            for s in listener.incoming().flatten() {
                let id = next_id;
                next_id += 1;
                let tx = tx.clone();
                let token = token.clone();
                std::thread::spawn(move || serve_client(id, s, token, tx));
            }
        });
    }
    core(master, child, rx, cols, rows);
    let _ = std::fs::remove_file(&tok_path);
}

fn spawn_pty(cmd: &str, cols: u16, rows: u16) -> (RawFd, libc::pid_t) {
    let argv: Vec<CString> = cmd.split_whitespace().map(|s| CString::new(s).unwrap()).collect();
    let mut argv_p: Vec<*const libc::c_char> = argv.iter().map(|c| c.as_ptr()).collect();
    argv_p.push(std::ptr::null());
    // Env is set before fork so the child does no allocation.
    unsafe {
        std::env::set_var("TERM", "xterm-256color");
        std::env::set_var("COLORTERM", "truecolor");
        std::env::set_var("TURINGD", "1");
    }
    let mut ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    let mut master: libc::c_int = -1;
    let pid = unsafe { libc::forkpty(&mut master, std::ptr::null_mut(), std::ptr::null_mut(), &mut ws) };
    if pid < 0 {
        panic!("forkpty failed");
    }
    if pid == 0 {
        unsafe {
            libc::execvp(argv_p[0], argv_p.as_ptr());
            libc::_exit(127);
        }
    }
    (master, pid)
}

fn serve_client(id: u64, s: TcpStream, token: String, tx: Sender<Ev>) {
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut r = s.try_clone().unwrap();
    let (cols, rows, resume) = match proto::read_frame(&mut r) {
        Ok((HELLO, p)) if p.len() == 64 + 12 && proto::ct_eq(&p[..64], token.as_bytes()) => {
            let resume = u64_at(&p, 68);
            (u16_at(&p, 64), u16_at(&p, 66), if resume == u64::MAX { None } else { Some(resume) })
        }
        _ => {
            eprintln!("turingd: rejected connection {id} (bad or missing token)");
            return;
        }
    };
    let _ = s.set_read_timeout(None);
    let (ctx, crx) = mpsc::channel::<Vec<u8>>();
    let mut w = s.try_clone().unwrap();
    std::thread::spawn(move || {
        while let Ok(buf) = crx.recv() {
            if w.write_all(&buf).is_err() {
                let _ = w.shutdown(std::net::Shutdown::Both);
                return;
            }
        }
    });
    let _ = tx.send(Ev::Hello { id, tx: ctx.clone(), cols, rows, resume });
    loop {
        match proto::read_frame(&mut r) {
            Ok((INPUT, p)) if p.len() >= 8 => {
                let _ = tx.send(Ev::Input { id, seq: u64_at(&p, 0), data: p[8..].to_vec() });
            }
            Ok((RESIZE, p)) if p.len() >= 12 => {
                let _ = tx.send(Ev::Resize { cols: u16_at(&p, 0), rows: u16_at(&p, 2), cw: u32_at(&p, 4), ch: u32_at(&p, 8) });
            }
            Ok((DUMP, _)) => {
                let _ = tx.send(Ev::Dump { id, tx: ctx.clone() });
            }
            Ok((SHUTDOWN, _)) => {
                let _ = tx.send(Ev::Shutdown);
            }
            Ok(_) => {}
            Err(_) => {
                let _ = tx.send(Ev::Gone { id });
                return;
            }
        }
    }
}

fn set_winsize(fd: RawFd, cols: u16, rows: u16, cw: u32, ch: u32) {
    let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: (cols as u32 * cw) as u16, ws_ypixel: (rows as u32 * ch) as u16 };
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &ws) };
}

fn core(master: RawFd, child: libc::pid_t, rx: Receiver<Ev>, cols: u16, rows: u16) {
    let mut term = vt::new_terminal(cols, rows);
    let pty_w = unsafe { std::fs::File::from_raw_fd(libc::dup(master)) };
    term.register_effects(Effects { pty: pty_w.try_clone().unwrap(), cell: (9, 18) })
        .unwrap()
        .with_on_pty_write()
        .unwrap()
        .with_on_size()
        .unwrap()
        .with_on_device_attributes()
        .unwrap()
        .with_on_xtversion()
        .unwrap();
    let mut pty_w = pty_w;
    let mut reader = vt::Reader::new();
    let mut grid = vt::GridView::default();
    let mut ring: VecDeque<u8> = VecDeque::with_capacity(RING_CAP);
    let mut seq: u64 = 0; // total pty bytes processed
    let mut clients: HashMap<u64, Client> = HashMap::new();
    let mut cell_px = (9u32, 18u32);
    loop {
        let ev = rx.recv_timeout(Duration::from_millis(5));
        match ev {
            Ok(Ev::Pty(data)) => {
                // Coalesce whatever else is already queued so one big burst is one frame.
                let mut data = data;
                while data.len() < (1 << 20) {
                    match rx.try_recv() {
                        Ok(Ev::Pty(more)) => data.extend_from_slice(&more),
                        Ok(other) => {
                            handle_out(&mut term, &mut ring, &mut seq, &clients, &data);
                            data.clear();
                            if !handle_other(other, &mut term, &mut pty_w, master, child, &mut clients, &ring, seq, &mut cell_px, &mut reader, &mut grid) {
                                return;
                            }
                            break;
                        }
                        Err(_) => break,
                    }
                }
                if !data.is_empty() {
                    handle_out(&mut term, &mut ring, &mut seq, &clients, &data);
                }
            }
            Ok(other) => {
                if !handle_other(other, &mut term, &mut pty_w, master, child, &mut clients, &ring, seq, &mut cell_px, &mut reader, &mut grid) {
                    return;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        // echo acks (in-band, after all output so far)
        let now = Instant::now();
        for c in clients.values_mut() {
            let mut acked = None;
            while let Some(&(s, t)) = c.pending.front() {
                if now.duration_since(t) >= ECHO_GRACE {
                    acked = Some(s);
                    c.pending.pop_front();
                } else {
                    break;
                }
            }
            if let Some(s) = acked {
                let _ = c.tx.send(proto::frame(ECHO_ACK, &s.to_le_bytes()));
            }
        }
    }
}

fn handle_out(term: &mut Terminal<'_>, ring: &mut VecDeque<u8>, seq: &mut u64, clients: &HashMap<u64, Client>, data: &[u8]) {
    term.vt_write(data);
    let start = *seq;
    *seq += data.len() as u64;
    ring.extend(data);
    if ring.len() > RING_CAP {
        let drop = ring.len() - RING_CAP;
        ring.drain(..drop);
    }
    let mut p = Vec::with_capacity(8 + data.len());
    p.extend_from_slice(&start.to_le_bytes());
    p.extend_from_slice(data);
    let f = proto::frame(OUTPUT, &p);
    for c in clients.values() {
        let _ = c.tx.send(f.clone());
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_other(
    ev: Ev,
    term: &mut Terminal<'static>,
    pty_w: &mut std::fs::File,
    master: RawFd,
    child: libc::pid_t,
    clients: &mut HashMap<u64, Client>,
    ring: &VecDeque<u8>,
    seq: u64,
    cell_px: &mut (u32, u32),
    reader: &mut vt::Reader,
    grid: &mut vt::GridView,
) -> bool {
    match ev {
        Ev::Hello { id, tx, cols, rows, resume } => {
            let ring_start = seq - ring.len() as u64;
            let (tc, tr) = (term.cols().unwrap(), term.rows().unwrap());
            match resume {
                // Bounded replay: the client already has state up to `r`.
                Some(r) if r >= ring_start && r <= seq => {
                    let mut p = Vec::new();
                    p.extend_from_slice(&r.to_le_bytes());
                    p.extend_from_slice(&tc.to_le_bytes());
                    p.extend_from_slice(&tr.to_le_bytes());
                    let _ = tx.send(proto::frame(REPLAY, &p));
                    let off = (r - ring_start) as usize;
                    let bytes: Vec<u8> = ring.iter().skip(off).copied().collect();
                    let mut p = r.to_le_bytes().to_vec();
                    p.extend_from_slice(&bytes);
                    let _ = tx.send(proto::frame(OUTPUT, &p));
                }
                _ => {
                    let snap = term.encode_snapshot_alloc(None).ok().flatten().map(|b| b.to_vec()).unwrap_or_default();
                    let mut p = Vec::with_capacity(12 + snap.len());
                    p.extend_from_slice(&seq.to_le_bytes());
                    p.extend_from_slice(&tc.to_le_bytes());
                    p.extend_from_slice(&tr.to_le_bytes());
                    p.extend_from_slice(&snap);
                    let _ = tx.send(proto::frame(SNAPSHOT, &p));
                }
            }
            // A size of 0 means "observer" (status/dump tools).
            if cols > 0 && rows > 0 && (cols, rows) != (tc, tr) {
                apply_resize(term, master, clients, Some(&tx), cols, rows, *cell_px);
            }
            clients.insert(id, Client { tx, pending: VecDeque::new() });
        }
        Ev::Input { id, seq: iseq, data } => {
            let _ = pty_w.write_all(&data);
            if let Some(c) = clients.get_mut(&id) {
                c.pending.push_back((iseq, Instant::now()));
            }
        }
        Ev::Resize { cols, rows, cw, ch } => {
            *cell_px = (cw, ch);
            if let Ok(h) = term.effect_handler_mut::<Effects>() {
                h.cell = (cw, ch);
            }
            apply_resize(term, master, clients, None, cols, rows, (cw, ch));
        }
        Ev::Dump { tx, .. } => {
            reader.read(term, grid);
            let mut p = seq.to_le_bytes().to_vec();
            p.extend_from_slice(vt::dump(grid).as_bytes());
            let _ = tx.send(proto::frame(DUMP_REPLY, &p));
        }
        Ev::Gone { id } => {
            clients.remove(&id);
        }
        Ev::PtyEof => {
            for c in clients.values() {
                let _ = c.tx.send(proto::frame(BYE, &[]));
            }
            std::thread::sleep(Duration::from_millis(100));
            eprintln!("turingd: shell exited");
            return false;
        }
        Ev::Shutdown => {
            unsafe { libc::kill(child, libc::SIGHUP) };
            for c in clients.values() {
                let _ = c.tx.send(proto::frame(BYE, &[]));
            }
            std::thread::sleep(Duration::from_millis(100));
            return false;
        }
        Ev::Pty(_) => unreachable!(),
    }
    true
}

fn apply_resize(
    term: &mut Terminal<'_>,
    master: RawFd,
    clients: &HashMap<u64, Client>,
    extra: Option<&Sender<Vec<u8>>>,
    cols: u16,
    rows: u16,
    cell: (u32, u32),
) {
    if cols == 0 || rows == 0 {
        return;
    }
    let _ = term.resize(cols, rows, cell.0, cell.1);
    set_winsize(master, cols, rows, cell.0, cell.1);
    let mut p = Vec::new();
    p.extend_from_slice(&cols.to_le_bytes());
    p.extend_from_slice(&rows.to_le_bytes());
    p.extend_from_slice(&cell.0.to_le_bytes());
    p.extend_from_slice(&cell.1.to_le_bytes());
    let f = proto::frame(SIZE, &p);
    for c in clients.values() {
        let _ = c.tx.send(f.clone());
    }
    if let Some(tx) = extra {
        let _ = tx.send(f);
    }
}
