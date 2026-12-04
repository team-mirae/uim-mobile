//! Key n-gram models (SPEC §1.3): how likely each EN narrow / KO narrow key is next, given the keys
//! typed since the word began. The shell gives likely keys more of the touch area.
//!
//! Built by `tools/keyprob/build.py` (`data/{en,ko}-keys.bin`), read in place: no parsing at load.
//! File: `UIMK2`, order u8, nsym u8, backoff f32, n u32, n × record offset u32, then records sorted
//! by context: len u8, context (key ids; `nsym` is the word start), total u32, nnz u8, nnz × (key u8,
//! count u32). A next key `nsym` is the word's end. Interpolated Witten-Bell smoothing, the shorter
//! context weighted by `backoff` × the number of distinct next keys. (`UIMK1`: no backoff field, 1.)

use std::cmp::Ordering;

/// Must match `tools/keyprob/build.py`.
pub const EN_KEYS: &str = "abcdefghijklmnopqrstuvwxyz,.?!";
pub const KO_KEYS: &str = "ㅃㅉㄸㄲㅆㅢㅝㅘㅒㅖㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅙㅋㅌㅊㅍㅠㅜㅡ";

pub struct Model {
    data: &'static [u8],
    order: usize,
    nsym: usize,
    backoff: f64,
    /// Where the record offsets start.
    table: usize,
    n: usize,
}

fn u32_at(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

impl Model {
    pub fn new(data: &'static [u8]) -> Option<Model> {
        let (backoff, table) = match data.get(..5)? {
            b"UIMK1" => (1.0, 11),
            b"UIMK2" if data.len() >= 15 => (f32::from_le_bytes([data[7], data[8], data[9], data[10]]) as f64, 15),
            _ => return None,
        };
        if data.len() < table || !(backoff.is_finite() && backoff > 0.0) {
            return None;
        }
        let n = u32_at(data, table - 4) as usize;
        if data.len() < table + 4 * n {
            return None;
        }
        Some(Model { data, order: data[5] as usize, nsym: data[6] as usize, backoff, table, n })
    }

    pub fn nsym(&self) -> usize {
        self.nsym
    }

    fn record(&self, i: usize) -> Option<&'static [u8]> {
        let off = u32_at(self.data, self.table + 4 * i) as usize;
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
            let t = self.backoff * nnz as f64;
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

/// Weight of the bias in hit-testing (the shell's KeyboardView.BETA).
pub const BETA: f64 = 0.15;
/// Dead zone (natural log): a key must be this much likelier than the key under the touch before it
/// takes any of its area. 0, which the shell implements: on held-out casual Korean and on English, a
/// dead zone at β = 0.15 lowered key accuracy overall and on near-tie neighbours alike, and with a
/// larger β it never caught up (examples/touch_eval.rs `--sweep`; tools/keyprob/README.md).
pub const DEAD: f64 = 0.0;

/// How much of `delta` = bias(key) − bias(key under the touch) counts: none of the first `dead`.
pub fn gain(delta: f64, dead: f64) -> f64 {
    delta.signum() * (delta.abs() - dead).max(0.0)
}

/// The biased hit the shell implements (KeyboardView.hit, with dead = 0: there the score is
/// −dx² − dy² + β·bias, the same argmax), for evaluation and tests. `keys`: each
/// biased key's (dx, dy) from the touch to its centre, in key pitches, and bias; `plain`: the one
/// the touch is on. The touch goes to the key with the best −dx² − dy² + β·gain(bias − bias(plain)).
/// So a border between two keys moves toward the less likely one by β·gain/2 of a key: at most
/// β·(FLOOR − dead)/2, and not at all while they are within `dead` of each other.
pub fn hit(keys: &[(f64, f64, f32)], plain: usize, beta: f64, dead: f64) -> usize {
    let bp = keys[plain].2 as f64;
    let mut best = (f64::NEG_INFINITY, plain);
    for (i, &(dx, dy, b)) in keys.iter().enumerate() {
        let s = -(dx * dx) - (dy * dy) + beta * gain(b as f64 - bp, dead);
        if s > best.0 || (s == best.0 && i == plain) {
            best = (s, i);
        }
    }
    best.1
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
        // Casual text: ㅋ after ㅋ.
        let p = k.next(&[kid('ㅋ')]);
        assert!(p[kid('ㅋ') as usize] > p[kid('ㅌ') as usize]);
    }

    /// No bias makes a key un-hittable: a key at the floor, between neighbours at the top, still
    /// gets every touch within 0.5 − β·FLOOR/2 (0.2) of its centre, in any direction.
    #[test]
    fn unlikely_keys_stay_hittable() {
        let core = 0.5 - BETA * FLOOR / 2.0;
        assert!(core >= 0.2 - 1e-9);
        // A 3 × 3 block, the middle key (index 4) at the floor, the rest at 0.
        let biases = |i: usize| if i == 4 { -FLOOR as f32 } else { 0.0 };
        for step in 0..=40 {
            let a = step as f64 / 40.0 * std::f64::consts::TAU;
            for r in [0.0, core * 0.5, core - 1e-6] {
                let (x, y) = (r * a.cos(), r * a.sin());
                let keys: Vec<(f64, f64, f32)> =
                    (0..9).map(|i| (x - (i % 3) as f64 + 1.0, y - (i / 3) as f64 + 1.0, biases(i))).collect();
                assert_eq!(hit(&keys, 4, BETA, DEAD), 4, "touch at ({x:.3}, {y:.3})");
            }
        }
        // Just past the core, toward a likely neighbour, the neighbour takes it.
        let x = core + 0.01;
        let keys: Vec<(f64, f64, f32)> =
            (0..9).map(|i| (x - (i % 3) as f64 + 1.0, -((i / 3) as f64) + 1.0, biases(i))).collect();
        assert_eq!(hit(&keys, 4, BETA, DEAD), 5);
        // Equal biases: plain hit-testing.
        let keys: Vec<(f64, f64, f32)> = (0..9).map(|i| (0.49 - (i % 3) as f64 + 1.0, -((i / 3) as f64) + 1.0, -1.0)).collect();
        assert_eq!(hit(&keys, 4, BETA, DEAD), 4);
    }
}
