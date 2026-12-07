//! Fast TFRecord + protobuf-prefix walker for TensorBoard event files.
//!
//! Reads only the first 256 bytes of each record payload so indexing a 258 MB
//! event file skips GIF payloads and finishes in ~10 ms. Falls back to full
//! field-order-independent protobuf scanning if a record deviates from the
//! standard writer order.

use crate::fsread::{self, FileIdentity, RoFile};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub tag: String,
    pub step: i64,
    pub wall_time: f64,
    pub dev: u64,
    pub ino: u64,
    pub path: PathBuf,
    pub gif_offset: u64,
    pub gif_len: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Default)]
pub struct StepTimePoint {
    pub step: i64,
    pub wall_time: f64,
}

#[derive(Debug, Clone, Default)]
pub struct TfEventsScanResult {
    pub next_offset: u64,
    pub clips: Vec<ClipEntry>,
    pub step_times: Vec<StepTimePoint>,
    pub last_scalar_step: Option<i64>,
    pub records_read: usize,
}

#[inline]
pub fn mask_crc32c(crc: u32) -> u32 {
    crc.rotate_right(15).wrapping_add(0xa282ead8)
}

#[inline]
fn decode_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift = 0u32;
    while *pos < buf.len() && shift < 64 {
        let b = buf[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

enum ParsedEvent {
    Scalar {
        step: i64,
        wall_time: f64,
    },
    Gif {
        tag: String,
        step: i64,
        wall_time: f64,
        gif_rel_offset: u64,
        gif_len: u64,
        width: u32,
        height: u32,
    },
    Other,
}

/// Fast prefix parse for the common r2dreamer/PyTorch SummaryWriter field order.
/// Returns `None` if field order or nesting doesn't fit within `prefix`, signaling fallback.
fn parse_event_prefix(prefix: &[u8], payload_len: u64) -> Option<ParsedEvent> {
    let mut pos = 0usize;
    let mut wall_time: Option<f64> = None;
    let mut step: i64 = 0;

    while pos < prefix.len() {
        let key = decode_varint(prefix, &mut pos)?;
        let field_num = key >> 3;
        let wire_type = key & 7;
        match (field_num, wire_type) {
            (1, 1) => {
                // wall_time: double (fixed64)
                if pos + 8 > prefix.len() {
                    return None;
                }
                let arr: [u8; 8] = prefix[pos..pos + 8].try_into().ok()?;
                wall_time = Some(f64::from_le_bytes(arr));
                pos += 8;
            }
            (2, 0) => {
                // step: int64 (varint)
                step = decode_varint(prefix, &mut pos)? as i64;
            }
            (5, 2) => {
                // summary: Summary
                let summary_len = decode_varint(prefix, &mut pos)?;
                let summary_end_abs = pos as u64 + summary_len;
                if summary_end_abs > payload_len {
                    return None;
                }
                let wt = wall_time?;
                return parse_summary_prefix(prefix, pos, payload_len, step, wt);
            }
            (3, 2) => {
                // file_version string (e.g. "brain.Event:2")
                let slen = decode_varint(prefix, &mut pos)?;
                if pos as u64 + slen > prefix.len() as u64 {
                    return Some(ParsedEvent::Other);
                }
                pos += slen as usize;
            }
            _ => {
                // Unexpected field order or unknown large field: trigger fallback.
                return None;
            }
        }
    }
    Some(ParsedEvent::Other)
}

fn parse_summary_prefix(
    prefix: &[u8],
    mut pos: usize,
    payload_len: u64,
    step: i64,
    wall_time: f64,
) -> Option<ParsedEvent> {
    // Summary.value[0] is field 1, wire 2 (tag 0x0A)
    if pos >= prefix.len() {
        return Some(ParsedEvent::Other);
    }
    let key = decode_varint(prefix, &mut pos)?;
    if key != ((1 << 3) | 2) {
        return None;
    }
    let val_len = decode_varint(prefix, &mut pos)?;
    if pos as u64 + val_len > payload_len {
        return None;
    }
    let val_end_in_prefix = (pos as u64 + val_len).min(prefix.len() as u64) as usize;

    let mut tag: Option<String> = None;
    let mut is_scalar = false;
    let mut gif_info: Option<(u64, u64, u32, u32)> = None;

    while pos < val_end_in_prefix {
        let vkey = decode_varint(prefix, &mut pos)?;
        let fnum = vkey >> 3;
        let wtype = vkey & 7;
        match (fnum, wtype) {
            (1, 2) => {
                let tlen = decode_varint(prefix, &mut pos)? as usize;
                if pos + tlen > prefix.len() {
                    return None;
                }
                tag = Some(String::from_utf8_lossy(&prefix[pos..pos + tlen]).into_owned());
                pos += tlen;
            }
            (2, 5) => {
                // simple_value: float (fixed32)
                if pos + 4 > prefix.len() {
                    return None;
                }
                is_scalar = true;
                pos += 4;
            }
            (4, 2) => {
                // image: Summary.Image
                let img_len = decode_varint(prefix, &mut pos)?;
                let img_end_abs = pos as u64 + img_len;
                if img_end_abs > payload_len {
                    return None;
                }
                let mut width = 0u32;
                let mut height = 0u32;
                while (pos as u64) < img_end_abs && pos < prefix.len() {
                    let ikey = decode_varint(prefix, &mut pos)?;
                    let ifnum = ikey >> 3;
                    let iwtype = ikey & 7;
                    match (ifnum, iwtype) {
                        (1, 0) => height = decode_varint(prefix, &mut pos)? as u32,
                        (2, 0) => width = decode_varint(prefix, &mut pos)? as u32,
                        (3, 0) => {
                            let _colorspace = decode_varint(prefix, &mut pos)?;
                        }
                        (4, 2) => {
                            let gif_len = decode_varint(prefix, &mut pos)?;
                            let gif_rel_offset = pos as u64;
                            if gif_rel_offset + gif_len > payload_len {
                                return None;
                            }
                            gif_info = Some((gif_rel_offset, gif_len, width, height));
                            // Done! No need to read the GIF bytes!
                            break;
                        }
                        _ => return None,
                    }
                }
                if gif_info.is_some() {
                    break;
                }
                return None;
            }
            (7, 2) => {
                // node_name string
                let nlen = decode_varint(prefix, &mut pos)? as usize;
                if pos + nlen > prefix.len() {
                    return None;
                }
                pos += nlen;
            }
            _ => return None,
        }
    }

    if let Some((gif_rel_offset, gif_len, width, height)) = gif_info {
        let tag = tag?;
        return Some(ParsedEvent::Gif {
            tag,
            step,
            wall_time,
            gif_rel_offset,
            gif_len,
            width,
            height,
        });
    }
    if is_scalar {
        return Some(ParsedEvent::Scalar { step, wall_time });
    }
    Some(ParsedEvent::Other)
}

/// Full fallback parser for arbitrarily ordered protobuf Event payloads.
/// Reads small sub-fields and skips large byte fields using `read_at` without loading GIFs.
fn parse_event_full_seek(
    file: &RoFile,
    payload_file_offset: u64,
    payload_len: u64,
) -> io::Result<ParsedEvent> {
    // For payloads <= 64 KB (all scalars, metadata, small records), read once into RAM.
    if payload_len <= 65536 {
        let mut buf = vec![0u8; payload_len as usize];
        fsread::read_at_exact(file, payload_file_offset, &mut buf)?;
        return Ok(parse_event_full_slice(&buf));
    }

    // For large payloads (images/videos/histograms), stream field headers using read_at.
    let mut wall_time = 0.0f64;
    let mut step = 0i64;
    let mut summary_range: Option<(u64, u64)> = None;

    let mut pos = 0u64;
    while pos < payload_len {
        let Some((key, next_pos)) = read_varint_at(file, payload_file_offset, pos, payload_len)?
        else {
            break;
        };
        pos = next_pos;
        let fnum = key >> 3;
        let wtype = key & 7;
        match (fnum, wtype) {
            (1, 1) => {
                if pos + 8 > payload_len {
                    break;
                }
                let mut b = [0u8; 8];
                fsread::read_at_exact(file, payload_file_offset + pos, &mut b)?;
                wall_time = f64::from_le_bytes(b);
                pos += 8;
            }
            (2, 0) => {
                let Some((v, np)) = read_varint_at(file, payload_file_offset, pos, payload_len)?
                else {
                    break;
                };
                step = v as i64;
                pos = np;
            }
            (5, 2) => {
                let Some((len, np)) = read_varint_at(file, payload_file_offset, pos, payload_len)?
                else {
                    break;
                };
                if np + len > payload_len {
                    break;
                }
                summary_range = Some((np, len));
                pos = np + len;
            }
            (_, 0) => {
                let Some((_, np)) = read_varint_at(file, payload_file_offset, pos, payload_len)?
                else {
                    break;
                };
                pos = np;
            }
            (_, 1) => pos = pos.saturating_add(8),
            (_, 2) => {
                let Some((len, np)) = read_varint_at(file, payload_file_offset, pos, payload_len)?
                else {
                    break;
                };
                pos = np.saturating_add(len);
            }
            (_, 5) => pos = pos.saturating_add(4),
            _ => break,
        }
    }

    if let Some((s_rel, s_len)) = summary_range {
        let s_end = s_rel + s_len;
        let mut p = s_rel;
        while p < s_end {
            let Some((key, np)) = read_varint_at(file, payload_file_offset, p, s_end)? else {
                break;
            };
            p = np;
            let fnum = key >> 3;
            let wtype = key & 7;
            if fnum == 1 && wtype == 2 {
                let Some((vlen, vp)) = read_varint_at(file, payload_file_offset, p, s_end)? else {
                    break;
                };
                let v_end = (vp + vlen).min(s_end);
                if let Some(parsed) =
                    parse_value_seek(file, payload_file_offset, vp, v_end, step, wall_time)?
                {
                    return Ok(parsed);
                }
                p = v_end;
            } else {
                p = skip_wire_at(file, payload_file_offset, p, s_end, wtype)?;
            }
        }
    }

    Ok(ParsedEvent::Other)
}

fn parse_value_seek(
    file: &RoFile,
    base: u64,
    mut p: u64,
    v_end: u64,
    step: i64,
    wall_time: f64,
) -> io::Result<Option<ParsedEvent>> {
    let mut tag: Option<String> = None;
    let mut is_scalar = false;
    let mut img_range: Option<(u64, u64)> = None;

    while p < v_end {
        let Some((key, np)) = read_varint_at(file, base, p, v_end)? else {
            break;
        };
        p = np;
        let fnum = key >> 3;
        let wtype = key & 7;
        match (fnum, wtype) {
            (1, 2) => {
                let Some((tlen, tp)) = read_varint_at(file, base, p, v_end)? else {
                    break;
                };
                if tlen <= 4096 && tp + tlen <= v_end {
                    let mut tb = vec![0u8; tlen as usize];
                    fsread::read_at_exact(file, base + tp, &mut tb)?;
                    tag = Some(String::from_utf8_lossy(&tb).into_owned());
                }
                p = tp.saturating_add(tlen);
            }
            (2, 5) => {
                is_scalar = true;
                p = p.saturating_add(4);
            }
            (4, 2) => {
                let Some((ilen, ip)) = read_varint_at(file, base, p, v_end)? else {
                    break;
                };
                if ip + ilen <= v_end {
                    img_range = Some((ip, ilen));
                }
                p = ip.saturating_add(ilen);
            }
            _ => {
                p = skip_wire_at(file, base, p, v_end, wtype)?;
            }
        }
    }

    if let (Some(tag), Some((i_rel, i_len))) = (tag, img_range) {
        let i_end = i_rel + i_len;
        let mut ip = i_rel;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut gif_span: Option<(u64, u64)> = None;
        while ip < i_end {
            let Some((key, np)) = read_varint_at(file, base, ip, i_end)? else {
                break;
            };
            ip = np;
            let fnum = key >> 3;
            let wtype = key & 7;
            match (fnum, wtype) {
                (1, 0) => {
                    if let Some((v, np2)) = read_varint_at(file, base, ip, i_end)? {
                        height = v as u32;
                        ip = np2;
                    } else {
                        break;
                    }
                }
                (2, 0) => {
                    if let Some((v, np2)) = read_varint_at(file, base, ip, i_end)? {
                        width = v as u32;
                        ip = np2;
                    } else {
                        break;
                    }
                }
                (4, 2) => {
                    if let Some((glen, gp)) = read_varint_at(file, base, ip, i_end)? {
                        if gp + glen <= i_end {
                            gif_span = Some((gp, glen));
                        }
                        ip = gp.saturating_add(glen);
                    } else {
                        break;
                    }
                }
                _ => {
                    ip = skip_wire_at(file, base, ip, i_end, wtype)?;
                }
            }
        }
        if let Some((gif_rel_offset, gif_len)) = gif_span {
            return Ok(Some(ParsedEvent::Gif {
                tag,
                step,
                wall_time,
                gif_rel_offset,
                gif_len,
                width,
                height,
            }));
        }
    }
    if is_scalar {
        return Ok(Some(ParsedEvent::Scalar { step, wall_time }));
    }
    Ok(None)
}

fn read_varint_at(file: &RoFile, base: u64, pos: u64, limit: u64) -> io::Result<Option<(u64, u64)>> {
    let avail = (limit.saturating_sub(pos)).min(10) as usize;
    if avail == 0 {
        return Ok(None);
    }
    let mut b = [0u8; 10];
    let n = fsread::read_at_up_to(file, base + pos, &mut b[..avail])?;
    let mut p = 0usize;
    match decode_varint(&b[..n], &mut p) {
        Some(v) => Ok(Some((v, pos + p as u64))),
        None => Ok(None),
    }
}

fn skip_wire_at(file: &RoFile, base: u64, pos: u64, limit: u64, wtype: u64) -> io::Result<u64> {
    match wtype {
        0 => Ok(read_varint_at(file, base, pos, limit)?
            .map(|(_, np)| np)
            .unwrap_or(limit)),
        1 => Ok(pos.saturating_add(8).min(limit)),
        2 => match read_varint_at(file, base, pos, limit)? {
            Some((len, np)) => Ok(np.saturating_add(len).min(limit)),
            None => Ok(limit),
        },
        5 => Ok(pos.saturating_add(4).min(limit)),
        _ => Ok(limit),
    }
}

fn parse_event_full_slice(buf: &[u8]) -> ParsedEvent {
    let mut pos = 0usize;
    let mut wall_time = 0.0f64;
    let mut step = 0i64;
    let mut summary_slice: Option<&[u8]> = None;

    while pos < buf.len() {
        let Some(key) = decode_varint(buf, &mut pos) else {
            break;
        };
        let fnum = key >> 3;
        let wtype = key & 7;
        match (fnum, wtype) {
            (1, 1) if pos + 8 <= buf.len() => {
                wall_time = f64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
                pos += 8;
            }
            (2, 0) => {
                if let Some(v) = decode_varint(buf, &mut pos) {
                    step = v as i64;
                } else {
                    break;
                }
            }
            (5, 2) => {
                let Some(len) = decode_varint(buf, &mut pos) else {
                    break;
                };
                let len = len as usize;
                if pos + len <= buf.len() {
                    summary_slice = Some(&buf[pos..pos + len]);
                }
                pos = pos.saturating_add(len);
            }
            (_, 0) => {
                if decode_varint(buf, &mut pos).is_none() {
                    break;
                }
            }
            (_, 1) => pos = pos.saturating_add(8),
            (_, 2) => {
                let Some(len) = decode_varint(buf, &mut pos) else {
                    break;
                };
                pos = pos.saturating_add(len as usize);
            }
            (_, 5) => pos = pos.saturating_add(4),
            _ => break,
        }
    }

    let Some(sbuf) = summary_slice else {
        return ParsedEvent::Other;
    };
    let sbuf_base = sbuf.as_ptr() as usize - buf.as_ptr() as usize;
    let mut sp = 0usize;
    while sp < sbuf.len() {
        let Some(key) = decode_varint(sbuf, &mut sp) else {
            break;
        };
        let fnum = key >> 3;
        let wtype = key & 7;
        if fnum == 1 && wtype == 2 {
            let Some(vlen) = decode_varint(sbuf, &mut sp) else {
                break;
            };
            let vlen = vlen as usize;
            if sp + vlen > sbuf.len() {
                break;
            }
            let vbuf = &sbuf[sp..sp + vlen];
            let vbuf_base = sbuf_base + sp;
            sp += vlen;

            let mut vp = 0usize;
            let mut tag: Option<String> = None;
            let mut is_scalar = false;
            let mut img_slice: Option<(usize, &[u8])> = None;
            while vp < vbuf.len() {
                let Some(vk) = decode_varint(vbuf, &mut vp) else {
                    break;
                };
                let vf = vk >> 3;
                let vw = vk & 7;
                match (vf, vw) {
                    (1, 2) => {
                        let Some(tl) = decode_varint(vbuf, &mut vp) else {
                            break;
                        };
                        let tl = tl as usize;
                        if vp + tl <= vbuf.len() {
                            tag = Some(String::from_utf8_lossy(&vbuf[vp..vp + tl]).into_owned());
                        }
                        vp = vp.saturating_add(tl);
                    }
                    (2, 5) => {
                        is_scalar = true;
                        vp = vp.saturating_add(4);
                    }
                    (4, 2) => {
                        let Some(il) = decode_varint(vbuf, &mut vp) else {
                            break;
                        };
                        let il = il as usize;
                        if vp + il <= vbuf.len() {
                            img_slice = Some((vbuf_base + vp, &vbuf[vp..vp + il]));
                        }
                        vp = vp.saturating_add(il);
                    }
                    (_, 0) => {
                        if decode_varint(vbuf, &mut vp).is_none() {
                            break;
                        }
                    }
                    (_, 1) => vp = vp.saturating_add(8),
                    (_, 2) => {
                        let Some(l) = decode_varint(vbuf, &mut vp) else {
                            break;
                        };
                        vp = vp.saturating_add(l as usize);
                    }
                    (_, 5) => vp = vp.saturating_add(4),
                    _ => break,
                }
            }
            if let (Some(tag), Some((ibase, ibuf))) = (tag, img_slice) {
                let mut ip = 0usize;
                let mut width = 0u32;
                let mut height = 0u32;
                let mut gif_span: Option<(u64, u64)> = None;
                while ip < ibuf.len() {
                    let Some(ik) = decode_varint(ibuf, &mut ip) else {
                        break;
                    };
                    let ifn = ik >> 3;
                    let iwt = ik & 7;
                    match (ifn, iwt) {
                        (1, 0) => height = decode_varint(ibuf, &mut ip).unwrap_or(0) as u32,
                        (2, 0) => width = decode_varint(ibuf, &mut ip).unwrap_or(0) as u32,
                        (4, 2) => {
                            let Some(gl) = decode_varint(ibuf, &mut ip) else {
                                break;
                            };
                            if ip + gl as usize <= ibuf.len() {
                                gif_span = Some(((ibase + ip) as u64, gl));
                            }
                            ip = ip.saturating_add(gl as usize);
                        }
                        (_, 0) => {
                            if decode_varint(ibuf, &mut ip).is_none() {
                                break;
                            }
                        }
                        (_, 1) => ip = ip.saturating_add(8),
                        (_, 2) => {
                            let Some(l) = decode_varint(ibuf, &mut ip) else {
                                break;
                            };
                            ip = ip.saturating_add(l as usize);
                        }
                        (_, 5) => ip = ip.saturating_add(4),
                        _ => break,
                    }
                }
                if let Some((gif_rel_offset, gif_len)) = gif_span {
                    return ParsedEvent::Gif {
                        tag,
                        step,
                        wall_time,
                        gif_rel_offset,
                        gif_len,
                        width,
                        height,
                    };
                }
            }
            if is_scalar {
                return ParsedEvent::Scalar { step, wall_time };
            }
        } else {
            match wtype {
                0 => {
                    if decode_varint(sbuf, &mut sp).is_none() {
                        break;
                    }
                }
                1 => sp = sp.saturating_add(8),
                2 => {
                    let Some(l) = decode_varint(sbuf, &mut sp) else {
                        break;
                    };
                    sp = sp.saturating_add(l as usize);
                }
                5 => sp = sp.saturating_add(4),
                _ => break,
            }
        }
    }
    ParsedEvent::Other
}

fn is_gif_magic(magic: &[u8]) -> bool {
    magic.len() >= 6 && (&magic[..6] == b"GIF89a" || &magic[..6] == b"GIF87a")
}

/// Scan TFRecord events from `start_offset` up to the last complete record.
pub fn scan_file_from(
    path: &Path,
    start_offset: u64,
    prev_last_scalar_step: Option<i64>,
) -> io::Result<(TfEventsScanResult, FileIdentity)> {
    let file = fsread::open_ro(path)?;
    let meta = file.metadata()?;
    let id = FileIdentity::from_meta(&meta);
    let file_size = id.size;

    let mut offset = start_offset;
    let mut clips = Vec::new();
    let mut step_times = Vec::new();
    let mut last_scalar_step = prev_last_scalar_step;
    let mut records_read = 0usize;

    let mut header = [0u8; 12];
    let mut prefix = [0u8; 256];

    while offset + 12 <= file_size {
        if fsread::read_at_exact(&file, offset, &mut header).is_err() {
            break;
        }
        let len = u64::from_le_bytes(header[0..8].try_into().unwrap());
        let expected_crc = u32::from_le_bytes(header[8..12].try_into().unwrap());
        let actual_crc = mask_crc32c(crc32c::crc32c(&header[0..8]));
        if actual_crc != expected_crc {
            // Corrupt or incomplete header; stop without advancing past it.
            break;
        }
        let Some(rec_end) = offset
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .and_then(|v| v.checked_add(4))
        else {
            break;
        };
        if rec_end > file_size {
            // Half-written TFRecord: stop without consuming it.
            break;
        }

        let payload_offset = offset + 12;
        let pref_len = (len.min(256)) as usize;
        if pref_len > 0 && fsread::read_at_exact(&file, payload_offset, &mut prefix[..pref_len]).is_err() {
            break;
        }

        let parsed = match parse_event_prefix(&prefix[..pref_len], len) {
            Some(p) => p,
            None => parse_event_full_seek(&file, payload_offset, len)?,
        };

        match parsed {
            ParsedEvent::Scalar { step, wall_time } => {
                if last_scalar_step != Some(step) {
                    step_times.push(StepTimePoint { step, wall_time });
                    last_scalar_step = Some(step);
                }
            }
            ParsedEvent::Gif {
                tag,
                step,
                wall_time,
                gif_rel_offset,
                gif_len,
                width,
                height,
            } => {
                if gif_len >= 6 {
                    let gif_offset = payload_offset + gif_rel_offset;
                    let valid_gif = if gif_rel_offset as usize + 6 <= pref_len {
                        is_gif_magic(&prefix[gif_rel_offset as usize..gif_rel_offset as usize + 6])
                    } else {
                        let mut m = [0u8; 6];
                        fsread::read_at_exact(&file, gif_offset, &mut m).is_ok()
                            && is_gif_magic(&m)
                    };
                    if valid_gif {
                        clips.push(ClipEntry {
                            tag,
                            step,
                            wall_time,
                            dev: id.dev,
                            ino: id.ino,
                            path: path.to_path_buf(),
                            gif_offset,
                            gif_len,
                            width,
                            height,
                        });
                    }
                }
            }
            ParsedEvent::Other => {}
        }

        offset = rec_end;
        records_read += 1;
    }

    Ok((
        TfEventsScanResult {
            next_offset: offset,
            clips,
            step_times,
            last_scalar_step,
            records_read,
        },
        id,
    ))
}

/// Deduplicate clips by `(tag, step)`, keeping newest `wall_time` (tie -> later record wins).
pub fn dedup_clips(clips: Vec<ClipEntry>) -> HashMap<(String, i64), ClipEntry> {
    let mut map: HashMap<(String, i64), ClipEntry> = HashMap::new();
    for clip in clips {
        let key = (clip.tag.clone(), clip.step);
        match map.get(&key) {
            Some(prev) if clip.wall_time < prev.wall_time => {}
            _ => {
                map.insert(key, clip);
            }
        }
    }
    map
}

/// Extract the epoch from `events.out.tfevents.<epoch>.<host>.<pid>.<n>`.
pub fn parse_tfevents_filename(name: &str) -> Option<(i64, u32)> {
    let rest = name.strip_prefix("events.out.tfevents.")?;
    let mut parts = rest.split('.');
    let epoch: i64 = parts.next()?.parse().ok()?;
    let _host = parts.next()?;
    let pid: u32 = parts.next()?.parse().ok()?;
    Some((epoch, pid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn write_tfrecord(f: &mut impl Write, payload: &[u8]) {
        let len = payload.len() as u64;
        let len_bytes = len.to_le_bytes();
        let len_crc = mask_crc32c(crc32c::crc32c(&len_bytes));
        let data_crc = mask_crc32c(crc32c::crc32c(payload));
        f.write_all(&len_bytes).unwrap();
        f.write_all(&len_crc.to_le_bytes()).unwrap();
        f.write_all(payload).unwrap();
        f.write_all(&data_crc.to_le_bytes()).unwrap();
    }

    fn make_scalar_event(wall_time: f64, step: i64, tag: &str, val: f32) -> Vec<u8> {
        let mut value = Vec::new();
        value.push(0x0a);
        encode_varint(tag.len() as u64, &mut value);
        value.extend_from_slice(tag.as_bytes());
        value.push(0x15);
        value.extend_from_slice(&val.to_le_bytes());

        let mut summary = Vec::new();
        summary.push(0x0a);
        encode_varint(value.len() as u64, &mut summary);
        summary.extend_from_slice(&value);

        let mut ev = Vec::new();
        ev.push(0x09);
        ev.extend_from_slice(&wall_time.to_le_bytes());
        if step != 0 {
            ev.push(0x10);
            encode_varint(step as u64, &mut ev);
        }
        ev.push(0x2a);
        encode_varint(summary.len() as u64, &mut ev);
        ev.extend_from_slice(&summary);
        ev
    }

    fn make_gif_event(wall_time: f64, step: i64, tag: &str, w: u32, h: u32, gif: &[u8]) -> Vec<u8> {
        let mut img = Vec::new();
        img.push(0x08);
        encode_varint(h as u64, &mut img);
        img.push(0x10);
        encode_varint(w as u64, &mut img);
        img.push(0x18);
        encode_varint(3, &mut img);
        img.push(0x22);
        encode_varint(gif.len() as u64, &mut img);
        img.extend_from_slice(gif);

        let mut value = Vec::new();
        value.push(0x0a);
        encode_varint(tag.len() as u64, &mut value);
        value.extend_from_slice(tag.as_bytes());
        value.push(0x22);
        encode_varint(img.len() as u64, &mut value);
        value.extend_from_slice(&img);

        let mut summary = Vec::new();
        summary.push(0x0a);
        encode_varint(value.len() as u64, &mut summary);
        summary.extend_from_slice(&value);

        let mut ev = Vec::new();
        ev.push(0x09);
        ev.extend_from_slice(&wall_time.to_le_bytes());
        if step != 0 {
            ev.push(0x10);
            encode_varint(step as u64, &mut ev);
        }
        ev.push(0x2a);
        encode_varint(summary.len() as u64, &mut ev);
        ev.extend_from_slice(&summary);
        ev
    }

    #[test]
    fn test_synthetic_tfevents_and_partial_record() {
        let mut tmp = NamedTempFile::new().unwrap();
        let gif_bytes = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        let s0 = make_scalar_event(1700000000.5, 0, "episode/eval_score", -21.0);
        let s1 = make_scalar_event(1700000001.0, 0, "episode/eval_length", 760.0);
        let s2 = make_scalar_event(1700000100.25, 5000, "train/loss/image", 42.5);
        let g1 = make_gif_event(1700000102.0, 5000, "open_loop", 384, 192, gif_bytes);

        write_tfrecord(&mut tmp, &s0);
        write_tfrecord(&mut tmp, &s1);
        write_tfrecord(&mut tmp, &s2);
        write_tfrecord(&mut tmp, &g1);
        // Append a half-written record
        let partial_len = 500u64.to_le_bytes();
        tmp.write_all(&partial_len).unwrap();
        tmp.write_all(&mask_crc32c(crc32c::crc32c(&partial_len)).to_le_bytes())
            .unwrap();
        tmp.write_all(b"partial-bytes-only").unwrap();
        tmp.flush().unwrap();

        let (res, _) = scan_file_from(tmp.path(), 0, None).unwrap();
        assert_eq!(res.records_read, 4);
        assert_eq!(res.step_times.len(), 2);
        assert_eq!(res.step_times[0].step, 0);
        assert!((res.step_times[0].wall_time - 1700000000.5).abs() < 1e-6);
        assert_eq!(res.step_times[1].step, 5000);
        assert_eq!(res.clips.len(), 1);
        let c = &res.clips[0];
        assert_eq!(c.tag, "open_loop");
        assert_eq!(c.step, 5000);
        assert_eq!(c.width, 384);
        assert_eq!(c.height, 192);

        let file = fsread::open_ro(tmp.path()).unwrap();
        let mut extracted = vec![0u8; c.gif_len as usize];
        fsread::read_at_exact(&file, c.gif_offset, &mut extracted).unwrap();
        assert_eq!(&extracted, gif_bytes);
    }
}
