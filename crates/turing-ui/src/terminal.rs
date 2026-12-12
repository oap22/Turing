//! All terminal views mirror the one session served by turing-ptyd.
//! The focused view owns the PTY dimensions. No input is queued while offline.
use crate::{shell::Shell, theme::*};
use futures::{StreamExt, channel::mpsc};
use gpui::{AnyElement, Context, Keystroke, MouseButton, div, prelude::*, px};
use std::sync::{Arc, Mutex};
use turing_term::{
    net::{Incoming, Net},
    proto, vt,
};

pub struct Session {
    net: Net,
    screen: vt::Replica,
    size: Arc<Mutex<(u16, u16)>>,
    seq: u64,
    error: Option<String>,
    child: Option<std::process::Child>,
}

impl Session {
    pub fn start(cx: &mut Context<Shell>) -> Self {
        let (tx, mut rx) = mpsc::channel(1);
        let size = Arc::new(Mutex::new((80, 24)));
        let net = Net::start(
            proto::default_state_dir(),
            0,
            size.clone(),
            Arc::new(Mutex::new(None)),
            Arc::new(move || {
                let _ = tx.clone().try_send(());
            }),
        );
        cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                if this
                    .update(cx, |shell, cx| {
                        if let Some(t) = &mut shell.terminal {
                            t.drain();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            net,
            screen: Default::default(),
            size,
            seq: 0,
            error: None,
            child: None,
        }
    }

    fn drain(&mut self) {
        let mut frames = vec![];
        self.net.drain_due(&mut frames);
        for frame in frames {
            match frame {
                Incoming::Frame(k, p) => self.screen.receive(k, &p),
                Incoming::Disconnected => self.screen = Default::default(),
                Incoming::Connected => self.error = None,
            }
        }
        self.screen.refresh();
    }

    fn launch(&mut self) -> std::io::Result<()> {
        if let Some(child) = &mut self.child {
            if child.try_wait()?.is_none() {
                return Ok(());
            }
        }
        let bin = std::env::current_exe()?.with_file_name("turing-ptyd");
        let mut cmd = std::process::Command::new(bin);
        if let Some(home) = std::env::var_os("HOME") {
            cmd.current_dir(home);
        }
        self.child = Some(cmd.spawn()?);
        Ok(())
    }

    pub fn title(&self) -> &'static str {
        if self.child.is_some() && self.screen.ready() {
            "This Mac · shared shell"
        } else {
            "Terminal · shared session"
        }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        if !self.screen.ready() || bytes.is_empty() {
            return;
        }
        self.seq += 1;
        let mut p = self.seq.to_le_bytes().to_vec();
        p.extend_from_slice(bytes);
        self.net.send(proto::INPUT, &p);
    }

    pub fn view(&self, focused: bool, w: f32, h: f32, cx: &mut Context<Shell>) -> AnyElement {
        let root = div()
            .size_full()
            .overflow_hidden()
            .p(px(8.))
            .flex()
            .flex_col();
        if !self.screen.ready() {
            let configured = proto::default_state_dir().join("turingd.token").exists()
                || std::env::var_os("TURING_STATE_DIR").is_some();
            return root
                .items_center()
                .justify_center()
                .gap(px(12.))
                .text_color(c(MUTE))
                .child(self.error.clone().unwrap_or_else(|| {
                    if configured {
                        "Waiting for turing-ptyd · check the daemon or SSH tunnel".into()
                    } else {
                        "No terminal session connected".into()
                    }
                }))
                .when(!configured, |d| {
                    d.child(
                        div()
                            .id("local-shell")
                            .cursor_pointer()
                            .rounded(px(6.))
                            .bg(c(FG))
                            .text_color(c(BG))
                            .px(px(12.))
                            .py(px(7.))
                            .child("Start a shell on this Mac")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|s, _, _, cx| {
                                    if let Some(t) = &mut s.terminal {
                                        t.error = t.launch().err().map(|e| e.to_string());
                                    }
                                    cx.notify();
                                }),
                            ),
                    )
                })
                .into_any_element();
        }
        let grid = &self.screen.grid;
        if focused {
            let dims = (
                ((w - 16.) / 7.5).clamp(2., 500.) as u16,
                ((h - 16.) / 18.).clamp(2., 240.) as u16,
            );
            let mut size = self.size.lock().unwrap();
            if *size != dims {
                *size = dims;
                let mut p = dims.0.to_le_bytes().to_vec();
                p.extend(dims.1.to_le_bytes());
                p.extend(8u32.to_le_bytes());
                p.extend(18u32.to_le_bytes());
                self.net.send(proto::RESIZE, &p);
            }
        }
        let mut body = root
            .font_family(MONO)
            .text_size(px(12.5))
            .line_height(px(18.))
            .cursor_text();
        for y in 0..grid.rows {
            let mut row = div().h(px(18.)).flex_none().flex();
            let mut x = 0;
            while x < grid.cols {
                let cell = grid.cell(x, y).unwrap();
                let cursor = |col| grid.cursor_visible && grid.cursor == Some((col, y));
                let mut text = String::new();
                let start = x;
                while let Some(next) = grid.cell(x, y) {
                    if next.fg != cell.fg
                        || next.bg != cell.bg
                        || next.bold != cell.bold
                        || next.underline != cell.underline
                        || cursor(x) != cursor(start)
                    {
                        break;
                    }
                    if next.text.is_empty() {
                        text.push(' ');
                    } else {
                        text.push_str(&next.text);
                    }
                    x += 1;
                }
                let fg = if cell.fg == vt::FG { FG } else { cell.fg };
                row = row.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .w(px(7.5 * (x - start) as f32))
                        .text_color(c(fg))
                        .when_some(cell.bg, |d, b| d.bg(c(b)))
                        .when(cell.bold, |d| d.font_weight(gpui::FontWeight::BOLD))
                        .when(cell.underline, |d| d.underline())
                        .when(cursor(start) && focused, |d| d.bg(c(FG)).text_color(c(BG)))
                        .child(text),
                );
            }
            body = body.child(row);
        }
        body.into_any_element()
    }
}

pub fn encode(k: &Keystroke) -> Vec<u8> {
    let key = k.key.as_str();
    if k.modifiers.control && key.len() == 1 {
        return vec![key.as_bytes()[0] & 31];
    }
    let bytes: &[u8] = match key {
        "enter" => b"\r",
        "backspace" => b"\x7f",
        "tab" => b"\t",
        "escape" => b"\x1b",
        "up" => b"\x1b[A",
        "down" => b"\x1b[B",
        "right" => b"\x1b[C",
        "left" => b"\x1b[D",
        "home" => b"\x1b[H",
        "end" => b"\x1b[F",
        "delete" => b"\x1b[3~",
        "space" => b" ",
        _ => k
            .key_char
            .as_deref()
            .unwrap_or(if key.len() == 1 { key } else { "" })
            .as_bytes(),
    };
    bytes.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encodes_terminal_keys() {
        for (key, expected) in [
            ("enter", "\r"),
            ("ctrl-c", "\x03"),
            ("up", "\x1b[A"),
            ("space", " "),
        ] {
            assert_eq!(encode(&Keystroke::parse(key).unwrap()), expected.as_bytes());
        }
    }
}
