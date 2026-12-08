//! Decoder for `GET /api/runs/<id>/series.bin` (crates/turingd/SPEC.md §8).
//!
//! Layout: a little-endian u32 header length, a JSON header
//! `{n, step_offset, time_offset, keys: [{key, n, offset}], ...}`, zero padding to an
//! 8-byte boundary, then f64 little-endian arrays. Offsets count from the start of the
//! arrays. Every metric shares one step axis; NaN marks a missing point.

/// Every metric of one run, on one shared step axis.
#[derive(Clone, Debug, Default)]
pub struct RunSeries {
    pub steps: Vec<f64>,
    pub times: Vec<f64>,
    /// (metric key, values), in turingd's order. Values are NaN where missing.
    pub metrics: Vec<(String, Vec<f64>)>,
}

impl RunSeries {
    pub fn decode(bytes: &[u8]) -> anyhow::Result<Self> {
        #[derive(serde::Deserialize)]
        struct Key {
            key: String,
            n: usize,
            offset: usize,
        }
        #[derive(serde::Deserialize)]
        struct Header {
            n: usize,
            step_offset: usize,
            time_offset: usize,
            keys: Vec<Key>,
        }
        let len_bytes: [u8; 4] = bytes.get(..4).ok_or_else(|| anyhow::anyhow!("series.bin: no header length"))?.try_into()?;
        let hlen = u32::from_le_bytes(len_bytes) as usize;
        let header = bytes.get(4..4 + hlen).ok_or_else(|| anyhow::anyhow!("series.bin: header cut short"))?;
        let h: Header = serde_json::from_slice(header)?;
        let base = (4 + hlen).next_multiple_of(8);
        let array = |offset: usize, n: usize| -> anyhow::Result<Vec<f64>> {
            let start = base + offset;
            let raw = bytes
                .get(start..start + n * 8)
                .ok_or_else(|| anyhow::anyhow!("series.bin: array at {offset} (n={n}) runs past the body"))?;
            Ok(raw.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect())
        };
        Ok(Self {
            steps: array(h.step_offset, h.n)?,
            times: array(h.time_offset, h.n)?,
            metrics: h.keys.into_iter().map(|k| Ok((k.key, array(k.offset, k.n)?))).collect::<anyhow::Result<_>>()?,
        })
    }

    /// Append one metrics line (a live `pt`). Metrics the line does not name get NaN;
    /// a metric seen for the first time is NaN for every earlier step.
    pub fn push(&mut self, step: f64, time: f64, values: &[(String, Option<f64>)]) {
        let n = self.steps.len();
        for (key, _) in values {
            if !self.metrics.iter().any(|(k, _)| k == key) {
                self.metrics.push((key.clone(), vec![f64::NAN; n]));
            }
        }
        self.steps.push(step);
        self.times.push(time);
        for (key, col) in &mut self.metrics {
            let v = values.iter().find(|(k, _)| k == key).and_then(|(_, v)| *v);
            col.push(v.unwrap_or(f64::NAN));
        }
    }

    /// Add a live point. The same step as the last point merges into it (turingd sends one
    /// `pt` per metrics line, and two lines can share a step). A lower step cuts the series
    /// back to before that step first (SPEC.md §7.2: a resumed run's steps go back; newest wins).
    pub fn put(&mut self, step: f64, time: f64, values: &[(String, Option<f64>)]) {
        if let Some(&last) = self.steps.last() {
            if step == last {
                let n = self.steps.len();
                for (key, v) in values {
                    let Some(v) = v else { continue };
                    match self.metrics.iter_mut().find(|(k, _)| k == key) {
                        Some((_, col)) => col[n - 1] = *v,
                        None => {
                            let mut col = vec![f64::NAN; n];
                            col[n - 1] = *v;
                            self.metrics.push((key.clone(), col));
                        }
                    }
                }
                return;
            }
            if step < last {
                // Pop from the end: after a resume the steps are not sorted, so no binary search.
                let mut keep = self.steps.len();
                while keep > 0 && self.steps[keep - 1] >= step {
                    keep -= 1;
                }
                self.steps.truncate(keep);
                self.times.truncate(keep);
                for (_, col) in &mut self.metrics {
                    col.truncate(keep);
                }
            }
        }
        self.push(step, time, values);
    }

    pub fn get(&self, key: &str) -> Option<&[f64]> {
        self.metrics.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIN: &[u8] = include_bytes!("../../fixtures/series-bundle_s10.bin");

    #[test]
    fn a_lower_step_cuts_back_even_when_steps_are_not_sorted() {
        // After a resume turingd appends the new attempt's lower steps without sorting.
        let mut s = RunSeries::default();
        for step in [100.0, 200.0, 300.0, 150.0, 250.0] {
            s.push(step, 0.0, &[("x".into(), Some(step))]);
        }
        s.put(200.0, 0.0, &[("x".into(), Some(-1.0))]);
        assert_eq!(s.steps, vec![100.0, 200.0, 300.0, 150.0, 200.0]);
        assert_eq!(s.get("x").unwrap(), &[100.0, 200.0, 300.0, 150.0, -1.0]);
    }

    #[test]
    fn decodes_steps_times_and_eval_score_of_a_real_run() {
        let s = RunSeries::decode(BIN).unwrap();
        assert_eq!(s.steps.len(), 191);
        assert_eq!(&s.steps[..3], &[0.0, 264.0, 4060.0]);
        assert_eq!(s.steps[190], 405264.0);
        assert_eq!(s.times[0], 1796353382.486277);
        assert_eq!(s.metrics.len(), 58);

        let ev = s.get("episode/eval_score").unwrap();
        let finite: Vec<(f64, f64)> = s.steps.iter().zip(ev).filter(|(_, v)| v.is_finite()).map(|(a, b)| (*a, *b)).collect();
        assert_eq!(finite.len(), 41);
        assert_eq!(finite[0], (0.0, -21.0));
        assert_eq!(finite[40], (400000.0, -3.6000001430511475));
    }

    #[test]
    fn a_truncated_body_is_an_error_not_a_panic() {
        assert!(RunSeries::decode(&BIN[..BIN.len() / 2]).is_err());
        assert!(RunSeries::decode(&BIN[..3]).is_err());
    }
}
