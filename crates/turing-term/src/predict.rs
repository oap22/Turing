//! Mosh-style predictive local echo.
//!
//! - Printable keys are drawn at once at the predicted cursor, underlined.
//! - A prediction is confirmed (removed, the real cell shows) as soon as the
//!   client's terminal (fed by the daemon) shows the same text at that cell.
//! - The daemon sends ECHO_ACK(n) in-band once input n has been in the pty for
//!   50 ms (mosh's ECHO_TIMEOUT). If a prediction with seq <= n still doesn't
//!   match, we guessed wrong: drop all predictions (roll back) and the real
//!   screen shows.
//! - No predictions on the alternate screen (vim, htop, btop) and none after a
//!   control key (Enter, arrows, Ctrl-x, Tab, Esc) until the daemon acks it.

use crate::vt::GridView;

#[derive(Clone, Debug, PartialEq)]
pub enum PredKind {
    Char(String),
    Erase,
}

#[derive(Clone, Debug)]
pub struct Prediction {
    pub seq: u64,
    pub x: u16,
    pub y: u16,
    pub kind: PredKind,
}

pub enum KeyClass {
    Printable(String),
    Backspace,
    Control,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub predicted: u64,
    pub confirmed: u64,
    pub rollbacks: u64,
}

#[derive(Default)]
pub struct Predictor {
    pub enabled: bool,
    pub preds: Vec<Prediction>,
    cursor: Option<(u16, u16)>,
    blocked_until: Option<u64>,
    acked: u64,
    pub stats: Stats,
}

impl Predictor {
    pub fn new(enabled: bool) -> Self {
        Predictor { enabled, ..Default::default() }
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.preds.clear();
        self.cursor = None;
    }

    /// The cursor to draw: predicted if we have live predictions.
    pub fn cursor(&self, grid: &GridView) -> Option<(u16, u16)> {
        if !self.preds.is_empty() { self.cursor } else { grid.cursor }
    }

    pub fn blocked(&self) -> bool {
        self.blocked_until.is_some()
    }

    /// Called for every key sent to the daemon, with its input sequence number.
    pub fn on_key(&mut self, seq: u64, class: KeyClass, grid: &GridView) {
        let can = self.enabled && !grid.alt_screen && self.blocked_until.is_none() && grid.cursor_visible;
        match class {
            KeyClass::Control => {
                self.blocked_until = Some(seq);
            }
            KeyClass::Printable(text) => {
                if !can {
                    return;
                }
                let Some((x, y)) = self.cursor(grid) else { return };
                // Stop at the right edge: wrapping is where guesses go wrong.
                if x + 1 >= grid.cols {
                    return;
                }
                self.preds.push(Prediction { seq, x, y, kind: PredKind::Char(text) });
                self.cursor = Some((x + 1, y));
                self.stats.predicted += 1;
            }
            KeyClass::Backspace => {
                // Only predict erasing what we ourselves predicted on this line;
                // anything else (line editing in the app) is the app's business.
                let ok = can
                    && matches!(self.preds.last(), Some(p) if matches!(p.kind, PredKind::Char(_)) && Some((p.x + 1, p.y)) == self.cursor);
                if !ok {
                    self.blocked_until = Some(seq);
                    return;
                }
                let (x, y) = self.cursor.unwrap();
                self.preds.push(Prediction { seq, x: x - 1, y, kind: PredKind::Erase });
                self.cursor = Some((x - 1, y));
                self.stats.predicted += 1;
            }
        }
    }

    pub fn on_ack(&mut self, seq: u64) {
        self.acked = self.acked.max(seq);
    }

    /// Re-check predictions after the client's terminal changed or an ack came in.
    pub fn verify(&mut self, grid: &GridView) {
        if let Some(b) = self.blocked_until
            && b <= self.acked
        {
            self.blocked_until = None;
        }
        if self.preds.is_empty() {
            return;
        }
        if grid.alt_screen {
            self.stats.rollbacks += 1;
            self.reset();
            return;
        }
        // An erase overrides the char under it, so judge each cell by its
        // latest prediction; older ones on that cell follow its fate.
        let n = self.preds.len();
        let mut decided: std::collections::HashMap<(u16, u16), bool> = Default::default();
        let mut keep_idx = Vec::with_capacity(n);
        for i in (0..n).rev() {
            let p = &self.preds[i];
            if let Some(&k) = decided.get(&(p.x, p.y)) {
                if k {
                    keep_idx.push(i);
                }
                continue;
            }
            let shown = grid.cell(p.x, p.y).map(|c| c.text.as_str()).unwrap_or("");
            let matches = match &p.kind {
                PredKind::Char(t) => shown == t,
                PredKind::Erase => shown.is_empty() || shown == " ",
            };
            if matches {
                self.stats.confirmed += 1;
                decided.insert((p.x, p.y), false);
            } else if p.seq <= self.acked {
                // The app had time to echo and didn't: wrong guess, roll back everything.
                self.stats.rollbacks += 1;
                self.reset();
                return;
            } else {
                decided.insert((p.x, p.y), true);
                keep_idx.push(i);
            }
        }
        keep_idx.reverse();
        let keep: Vec<Prediction> = keep_idx.into_iter().map(|i| self.preds[i].clone()).collect();
        // Keep order; confirmed predictions disappear so the real cell shows through.
        self.preds = keep;
        if self.preds.is_empty() {
            self.cursor = None;
        }
    }

    /// What the screen should show at a cell, prediction first.
    pub fn overlay(&self, x: u16, y: u16) -> Option<&PredKind> {
        self.preds.iter().rev().find(|p| p.x == x && p.y == y).map(|p| &p.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vt::{self, GridView, Reader};

    fn grid(t: &libghostty_vt::Terminal<'_>) -> GridView {
        let mut g = GridView::default();
        Reader::new().read(t, &mut g);
        g
    }

    #[test]
    fn predict_confirm_and_rollback() {
        let mut t = vt::new_terminal(20, 3);
        t.vt_write(b"$ ");
        let mut p = Predictor::new(true);
        let g = grid(&t);
        p.on_key(1, KeyClass::Printable("l".into()), &g);
        p.on_key(2, KeyClass::Printable("s".into()), &g);
        assert_eq!(p.cursor(&g), Some((4, 0)));
        assert_eq!(p.overlay(2, 0), Some(&PredKind::Char("l".into())));
        // daemon echoes "l"
        t.vt_write(b"l");
        let g = grid(&t);
        p.verify(&g);
        assert_eq!(p.preds.len(), 1);
        assert_eq!(p.stats.confirmed, 1);
        // the app echoes something else for key 2 (e.g. a password prompt); ack it
        t.vt_write(b"*");
        let g = grid(&t);
        p.on_ack(2);
        p.verify(&g);
        assert!(p.preds.is_empty());
        assert_eq!(p.stats.rollbacks, 1);
        assert_eq!(p.cursor(&g), Some((4, 0)));
    }

    #[test]
    fn no_predictions_after_control_until_acked() {
        let mut t = vt::new_terminal(20, 3);
        t.vt_write(b"$ ");
        let g = grid(&t);
        let mut p = Predictor::new(true);
        p.on_key(1, KeyClass::Control, &g);
        p.on_key(2, KeyClass::Printable("a".into()), &g);
        assert!(p.preds.is_empty());
        p.on_ack(1);
        p.verify(&g);
        p.on_key(3, KeyClass::Printable("a".into()), &g);
        assert_eq!(p.preds.len(), 1);
    }

    #[test]
    fn no_predictions_on_alt_screen() {
        let mut t = vt::new_terminal(20, 3);
        t.vt_write(b"\x1b[?1049h");
        let g = grid(&t);
        assert!(g.alt_screen);
        let mut p = Predictor::new(true);
        p.on_key(1, KeyClass::Printable("j".into()), &g);
        assert!(p.preds.is_empty());
    }

    #[test]
    fn backspace_over_own_prediction() {
        let mut t = vt::new_terminal(20, 3);
        t.vt_write(b"$ ");
        let g = grid(&t);
        let mut p = Predictor::new(true);
        p.on_key(1, KeyClass::Printable("x".into()), &g);
        p.on_key(2, KeyClass::Backspace, &g);
        assert_eq!(p.cursor(&g), Some((2, 0)));
        assert_eq!(p.overlay(2, 0), Some(&PredKind::Erase));
        t.vt_write(b"x\x08 \x08");
        let g = grid(&t);
        p.on_ack(2);
        p.verify(&g);
        assert!(p.preds.is_empty());
        assert_eq!(p.stats.rollbacks, 0);
    }
}
