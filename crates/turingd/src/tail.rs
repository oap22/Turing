//! Incremental file tailers keyed by `(device, inode)` so renamed attempts and
//! truncated files are handled cleanly without losing or duplicating lines.

use crate::fsread::{self, FileIdentity};
use crate::tfevents::{self, TfEventsScanResult};
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct LineTailer {
    pub dev: u64,
    pub ino: u64,
    pub offset: u64,
    pub initialized: bool,
}

#[derive(Debug, Clone)]
pub struct LineTailBatch {
    pub lines: Vec<String>,
    pub reset: bool,
    pub identity: FileIdentity,
}

impl LineTailer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Poll `path` for complete lines (terminated by `\n`).
    /// Never consumes a partial trailing line.
    pub fn poll(&mut self, path: &Path) -> io::Result<Option<LineTailBatch>> {
        let id = fsread::file_identity(path)?;
        let mut reset = false;

        if !self.initialized || id.dev != self.dev || id.ino != self.ino || id.size < self.offset {
            self.dev = id.dev;
            self.ino = id.ino;
            self.offset = 0;
            self.initialized = true;
            reset = true;
        }

        if id.size == self.offset {
            return Ok(if reset {
                Some(LineTailBatch {
                    lines: Vec::new(),
                    reset: true,
                    identity: id,
                })
            } else {
                None
            });
        }

        // Read up to 8 MiB per poll tick to keep memory bounded.
        let (buf, read_id) = fsread::read_from_offset(path, self.offset, 8 * 1024 * 1024)?;
        if read_id.dev != self.dev || read_id.ino != self.ino {
            // File rotated mid-read; retry from 0 on next tick.
            self.initialized = false;
            return Ok(None);
        }

        let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') else {
            // No complete line yet.
            return Ok(if reset {
                Some(LineTailBatch {
                    lines: Vec::new(),
                    reset: true,
                    identity: read_id,
                })
            } else {
                None
            });
        };

        let complete = &buf[..=last_nl];
        self.offset += complete.len() as u64;

        let mut lines = Vec::new();
        let mut start = 0usize;
        for (i, &b) in complete.iter().enumerate() {
            if b == b'\n' {
                let slice = &complete[start..i];
                let slice = slice.strip_suffix(b"\r").unwrap_or(slice);
                lines.push(String::from_utf8_lossy(slice).into_owned());
                start = i + 1;
            }
        }

        Ok(Some(LineTailBatch {
            lines,
            reset,
            identity: read_id,
        }))
    }
}

#[derive(Debug, Clone, Default)]
pub struct TfEventsTailer {
    pub dev: u64,
    pub ino: u64,
    pub offset: u64,
    pub last_scalar_step: Option<i64>,
    pub initialized: bool,
}

#[derive(Debug, Clone)]
pub struct TfEventsTailBatch {
    pub scan: TfEventsScanResult,
    pub reset: bool,
    pub identity: FileIdentity,
}

impl TfEventsTailer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poll(&mut self, path: &Path) -> io::Result<Option<TfEventsTailBatch>> {
        let id = fsread::file_identity(path)?;
        let mut reset = false;
        if !self.initialized || id.dev != self.dev || id.ino != self.ino || id.size < self.offset {
            self.dev = id.dev;
            self.ino = id.ino;
            self.offset = 0;
            self.last_scalar_step = None;
            self.initialized = true;
            reset = true;
        }
        if id.size == self.offset && !reset {
            return Ok(None);
        }

        let (scan, read_id) = tfevents::scan_file_from(path, self.offset, self.last_scalar_step)?;
        if read_id.dev != self.dev || read_id.ino != self.ino {
            self.initialized = false;
            return Ok(None);
        }
        self.offset = scan.next_offset;
        self.last_scalar_step = scan.last_scalar_step;

        if scan.records_read == 0 && !reset {
            return Ok(None);
        }

        Ok(Some(TfEventsTailBatch {
            scan,
            reset,
            identity: read_id,
        }))
    }
}
