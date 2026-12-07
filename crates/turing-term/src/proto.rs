//! Wire protocol between `turingd` and its clients.
//!
//! Every message is a frame: `[kind: u8][len: u32 LE][payload]`.
//! The connection is plain TCP on 127.0.0.1 only. The first frame a client
//! sends must be `HELLO` with the token from the state file; anything else
//! (or a wrong token) closes the connection.

use std::io::{self, Read, Write};

// client -> daemon
pub const HELLO: u8 = 1; // token[64 hex] cols u16 rows u16 resume_seq u64 (u64::MAX = no resume)
pub const INPUT: u8 = 2; // input_seq u64, bytes
pub const RESIZE: u8 = 3; // cols u16 rows u16 cell_w u32 cell_h u32
pub const DUMP: u8 = 4; // ask for the daemon's screen dump (tests)
pub const SHUTDOWN: u8 = 5; // ask the daemon to exit (tests)

// daemon -> client
pub const SNAPSHOT: u8 = 101; // seq u64, cols u16, rows u16, libghostty-vt snapshot bytes
pub const OUTPUT: u8 = 102; // seq_start u64, bytes
pub const SIZE: u8 = 103; // cols u16 rows u16 cell_w u32 cell_h u32 (in-band resize)
pub const ECHO_ACK: u8 = 104; // input_seq u64: all input up to here reached the pty >= ECHO_GRACE ago
pub const DUMP_REPLY: u8 = 105; // seq u64, utf-8 dump
pub const REPLAY: u8 = 106; // seq u64, cols u16, rows u16: next OUTPUT frames replay the ring from seq
pub const BYE: u8 = 107; // shell exited

pub const MAX_FRAME: usize = 64 << 20;

pub fn write_frame<W: Write>(w: &mut W, kind: u8, payload: &[u8]) -> io::Result<()> {
    let mut hdr = [0u8; 5];
    hdr[0] = kind;
    hdr[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    w.write_all(&hdr)?;
    w.write_all(payload)?;
    Ok(())
}

pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(5 + payload.len());
    v.push(kind);
    v.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    v.extend_from_slice(payload);
    v
}

pub fn read_frame<R: Read>(r: &mut R) -> io::Result<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 5];
    r.read_exact(&mut hdr)?;
    let len = u32::from_le_bytes(hdr[1..5].try_into().unwrap()) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok((hdr[0], buf))
}

pub fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
pub fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
pub fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

/// Where the daemon writes its port and token. Directory 0700, file 0600.
pub fn default_state_dir() -> std::path::PathBuf {
    if let Ok(d) = std::env::var("TURING_STATE_DIR") {
        return d.into();
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join(".local/state/turing")
}

pub struct Endpoint {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

pub fn read_endpoint(dir: &std::path::Path) -> io::Result<Endpoint> {
    let s = std::fs::read_to_string(dir.join("turingd.token"))?;
    let mut port = 0;
    let mut token = String::new();
    let mut pid = 0;
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("port=") {
            port = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("token=") {
            token = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("pid=") {
            pid = v.trim().parse().unwrap_or(0);
        }
    }
    if port == 0 || token.len() != 64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad token file"));
    }
    Ok(Endpoint { port, token, pid })
}

/// Constant-time comparison so the token can't be guessed byte by byte.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    d == 0
}

pub fn hello_payload(token: &str, cols: u16, rows: u16, resume: Option<u64>) -> Vec<u8> {
    let mut p = token.as_bytes().to_vec();
    p.extend_from_slice(&cols.to_le_bytes());
    p.extend_from_slice(&rows.to_le_bytes());
    p.extend_from_slice(&resume.unwrap_or(u64::MAX).to_le_bytes());
    p
}

/// Connect and authenticate. Returns the stream after HELLO is sent.
pub fn connect(dir: &std::path::Path, cols: u16, rows: u16, resume: Option<u64>) -> io::Result<std::net::TcpStream> {
    let ep = read_endpoint(dir)?;
    let s = std::net::TcpStream::connect(("127.0.0.1", ep.port))?;
    s.set_nodelay(true)?;
    let mut w = &s;
    write_frame(&mut w, HELLO, &hello_payload(&ep.token, cols, rows, resume))?;
    Ok(s)
}
