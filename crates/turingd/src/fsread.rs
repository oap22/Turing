//! Strictly read-only filesystem interface for reading under source roots.
//!
//! This is the ONLY module allowed to open paths under a configured source root.
//! No write, create, rename, remove, or flock operations exist here.

use std::fs::{self, File, Metadata, ReadDir};
pub type RoFile = File;
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub dev: u64,
    pub ino: u64,
    pub size: u64,
    pub mtime_sec: i64,
    pub mtime_nsec: i64,
}

impl FileIdentity {
    pub fn from_meta(meta: &Metadata) -> Self {
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
            size: meta.len(),
            mtime_sec: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
        }
    }
}

pub fn open_ro(path: &Path) -> io::Result<File> {
    File::open(path)
}

pub fn metadata(path: &Path) -> io::Result<Metadata> {
    fs::metadata(path)
}

pub fn symlink_metadata(path: &Path) -> io::Result<Metadata> {
    fs::symlink_metadata(path)
}

pub fn file_identity(path: &Path) -> io::Result<FileIdentity> {
    let meta = fs::metadata(path)?;
    Ok(FileIdentity::from_meta(&meta))
}

pub fn is_real_dir(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(m) => m.file_type().is_dir(),
        Err(_) => false,
    }
}

pub fn is_file(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(m) => m.is_file(),
        Err(_) => false,
    }
}

pub fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub fn read_dir(path: &Path) -> io::Result<ReadDir> {
    fs::read_dir(path)
}

pub fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path)
}

pub fn read_string(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn read_at_exact(file: &File, offset: u64, buf: &mut [u8]) -> io::Result<()> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = file.read_at(&mut buf[filled..], offset + filled as u64)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "unexpected EOF in read_at_exact",
            ));
        }
        filled += n;
    }
    Ok(())
}

pub fn read_at_up_to(file: &File, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = file.read_at(&mut buf[filled..], offset + filled as u64)?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

/// Read up to `max_bytes` starting from `offset`, returning `(bytes, identity)`.
pub fn read_from_offset(
    path: &Path,
    offset: u64,
    max_bytes: usize,
) -> io::Result<(Vec<u8>, FileIdentity)> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    let id = FileIdentity::from_meta(&meta);
    if offset >= id.size {
        return Ok((Vec::new(), id));
    }
    let avail = (id.size - offset).min(max_bytes as u64) as usize;
    let mut buf = vec![0u8; avail];
    let n = read_at_up_to(&file, offset, &mut buf)?;
    buf.truncate(n);
    Ok((buf, id))
}

/// Read the last `limit` lines before `before_offset` (or EOF if `None`).
/// Returns `(lines, next_before_offset, has_more, file_size)`.
pub fn read_log_chunk(
    path: &Path,
    before_offset: Option<u64>,
    limit: usize,
) -> io::Result<(Vec<String>, u64, bool, u64)> {
    let limit = limit.clamp(1, 5000);
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    let end = before_offset.unwrap_or(size).min(size);
    if end == 0 {
        return Ok((Vec::new(), 0, false, size));
    }

    // Read backwards in 64 KB chunks until we have `limit + 1` newlines or hit offset 0.
    const CHUNK: u64 = 64 * 1024;
    let mut cursor = end;
    let mut collected = Vec::new();
    let mut newline_count = 0usize;

    while cursor > 0 && newline_count <= limit {
        let start = cursor.saturating_sub(CHUNK);
        let len = (cursor - start) as usize;
        let mut buf = vec![0u8; len];
        let n = read_at_up_to(&file, start, &mut buf)?;
        buf.truncate(n);

        for &b in buf.iter().rev() {
            if b == b'\n' {
                newline_count += 1;
            }
        }
        collected.push((start, buf));
        cursor = start;
    }

    // Assemble in forward order.
    collected.reverse();
    let base_offset = collected.first().map(|(s, _)| *s).unwrap_or(0);
    let total_len: usize = collected.iter().map(|(_, b)| b.len()).sum();
    let mut combined = Vec::with_capacity(total_len);
    for (_, b) in collected {
        combined.extend_from_slice(&b);
    }

    // Ignore a single trailing newline at `end` so we don't emit a bogus empty last line.
    let effective_len = if combined.last() == Some(&b'\n') {
        combined.len() - 1
    } else {
        combined.len()
    };

    // Walk backwards to find line starts.
    let mut line_starts = Vec::new();
    let mut pos = effective_len;
    while line_starts.len() < limit {
        if pos == 0 {
            if effective_len > 0 {
                line_starts.push(0);
            }
            break;
        }
        match combined[..pos].iter().rposition(|&b| b == b'\n') {
            Some(nl) => {
                line_starts.push(nl + 1);
                pos = nl;
            }
            None => {
                line_starts.push(0);
                break;
            }
        }
    }
    line_starts.reverse();

    let first_start_in_buf = line_starts.first().copied().unwrap_or(effective_len);
    let next_before = base_offset + first_start_in_buf as u64;
    let has_more = next_before > 0;

    let mut lines = Vec::with_capacity(line_starts.len());
    for (idx, &st) in line_starts.iter().enumerate() {
        let en = if idx + 1 < line_starts.len() {
            line_starts[idx + 1].saturating_sub(1)
        } else {
            effective_len
        };
        let slice = &combined[st..en];
        let slice = slice.strip_suffix(b"\r").unwrap_or(slice);
        lines.push(String::from_utf8_lossy(slice).into_owned());
    }

    Ok((lines, next_before, has_more, size))
}

/// Read the entire file into `buf` (reusable buffer helper).
pub fn read_into_buf(path: &Path, buf: &mut Vec<u8>) -> io::Result<usize> {
    buf.clear();
    let mut f = File::open(path)?;
    f.read_to_end(buf)
}
