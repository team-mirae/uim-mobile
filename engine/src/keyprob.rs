//! Key n-gram models (SPEC §1.3): how likely each EN narrow / KO narrow key is next, given the keys
//! typed since the word began. The shell gives likely keys more of the touch area.
//!
//! Built by `tools/keyprob/build.py` (`data/{en,ko}-keys.bin`), read in place: no parsing at load.
//! File: `UIMK1`, order u8, nsym u8, n u32, n × record offset u32, then records sorted by context:
//! len u8, context (key ids; `nsym` is the word start), total u32, nnz u8, nnz × (key u8, count u32).
//! A next key `nsym` is the word's end. Interpolated Witten-Bell smoothing.

use std::cmp::Ordering;

/// Must match `tools/keyprob/build.py`.
pub const EN_KEYS: &str = "abcdefghijklmnopqrstuvwxyz,.?!";
pub const KO_KEYS: &str = "ㅃㅉㄸㄲㅆㅢㅝㅘㅒㅖㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅙㅋㅌㅊㅍㅠㅜㅡ";

pub struct Model {
    data: &'static [u8],
    order: usize,
    nsym: usize,
    n: usize,
}

fn u32_at(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

impl Model {
    pub fn new(data: &'static [u8]) -> Option<Model> {
        if data.len() < 11 || &data[..5] != b"UIMK1" {
            return None;
        }
        let n = u32_at(data, 7) as usize;
        if data.len() < 11 + 4 * n {
            return None;
        }
        Some(Model { data, order: data[5] as usize, nsym: data[6] as usize, n })
    }

    pub fn nsym(&self) -> usize {
        self.nsym
    }

    fn record(&self, i: usize) -> Option<&'static [u8]> {
        let off = u32_at(self.data, 11 + 4 * i) as usize;
        let len = *self.data.get(off)? as usize;
        let head = off + 1 + len + 5;
        let nnz = *self.data.get(head - 1)? as usize;
        self.data.get(off..head + 5 * nnz)
    }

    fn find(&self, ctx: &[u8]) -> Option<&'static [u8]> {
        let (mut lo, mut hi) = (0, self.n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let r = self.record(mid)?;
            let c = &r[1..1 + r[0] as usize];
            match c.cmp(ctx) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(r),
            }
        }
        None
    }

    /// P(next key) for every key id 0..nsym, then the word's end (index nsym). `typed`: the key ids
    /// typed since the word began.
    pub fn next(&self, typed: &[u8]) -> Vec<f64> {
        let k = self.nsym + 1;
        let mut hist = vec![self.nsym as u8];
        hist.extend_from_slice(typed);
        let mut p = vec![1.0 / k as f64; k];
        for len in 0..self.order.min(hist.len() + 1) {
            let ctx = &hist[hist.len() - len..];
            let Some(r) = self.find(ctx) else { break };
            let h = 1 + r[0] as usize;
            let total = u32_at(r, h) as f64;
            let nnz = r[h + 4] as usize;
            let t = nnz as f64;
            let mut q: Vec<f64> = p.iter().map(|&x| t * x).collect();
            for j in 0..nnz {
                let s = r[h + 5 + 5 * j] as usize;
                if s < k {
                    q[s] += u32_at(r, h + 6 + 5 * j) as f64;
                }
            }
            let z = total + t;
            p = q.into_iter().map(|x| x / z).collect();
        }
        p
    }
}

pub fn en() -> Option<&'static Model> {
    static M: std::sync::OnceLock<Option<Model>> = std::sync::OnceLock::new();
    M.get_or_init(|| Model::new(include_bytes!("../data/en-keys.bin"))).as_ref()
}

pub fn ko() -> Option<&'static Model> {
    static M: std::sync::OnceLock<Option<Model>> = std::sync::OnceLock::new();
    M.get_or_init(|| Model::new(include_bytes!("../data/ko-keys.bin"))).as_ref()
}

/// The key id of a label in `keys` (EN: either case).
pub fn key_id(keys: &str, label: &str) -> Option<u8> {
    let mut cs = label.chars();
    let c = cs.next()?;
    if cs.next().is_some() {
        return None;
    }
    let c = c.to_lowercase().next()?;
    keys.chars().position(|k| k == c).map(|i| i as u8)
}

/// The most a key's bias goes below the likeliest key's (natural log): past this, all the same.
pub const FLOOR: f64 = 4.0;

/// Per-key bias from P: ln p − ln max p, clamped to [−FLOOR, 0].
pub fn biases(p: &[f64], ids: &[Option<u8>]) -> Vec<Option<f32>> {
    let max = ids.iter().flatten().map(|&i| p[i as usize]).fold(0.0, f64::max);
    ids.iter()
        .map(|id| id.map(|i| ((p[i as usize] / max).ln().max(-FLOOR)) as f32))
        .collect()
}

/// The touch model the shell implements (KeyboardView.hit), for evaluation: score of a key for a
/// touch at (dx, dy) from its centre, in key widths / heights.
pub fn score(dx: f64, dy: f64, bias: f64, beta: f64) -> f64 {
    -(dx * dx) - (dy * dy) + beta * bias
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_to_one_and_ranks() {
        let m = en().unwrap();
        let id = |c: char| EN_KEYS.find(c).unwrap() as u8;
        let p = m.next(&[id('t'), id('h')]);
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(p[id('e') as usize] > p[id('z') as usize] * 20.0);
        let k = ko().unwrap();
        let kid = |c: char| KO_KEYS.chars().position(|x| x == c).unwrap() as u8;
        let p = k.next(&[kid('ㄱ')]);
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        // After an initial consonant, a vowel.
        assert!(p[kid('ㅏ') as usize] > p[kid('ㄴ') as usize]);
    }
}
