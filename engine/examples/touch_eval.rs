//! Simulated noisy typing on EN narrow / KO narrow (SPEC §1.3): every key of held-out text is a
//! touch scattered around the intended key's centre, read by plain hit-testing and by the biased
//! hit (`keyprob::hit`, what the shell does) under each model given. Run by
//! `tools/keyprob/touch_eval.sh`, which builds the held-out text and fetches the previous model.
//!
//!     cargo run --release --example touch_eval -- LANG TEST [label=model.bin ...] [options]
//!
//! LANG: `ko` or `en`. TEST: lines of `split<TAB>source<TAB>text`, the text as keys with a space
//! where the word history ends (`ko-casual-test.tsv`); or `keys<TAB>count` (`ko-test.tsv`,
//! `en-test.tsv`), each line typed once with that weight. Options: `--split S` (default `test`;
//! `all`: every line), `--mm 1.5,2,2.5` (touch spread σ in mm), `--beta B` and `--dead D` (bias
//! weight and dead zone; default keyprob's), `--floor F` (bias floor), `--sweep` (a table over β and the dead zone at the
//! middle spread), `--head N` (the first N lines), `--max N`
//! (about N lines, every k-th).
//!
//! Touches are Gaussian around the key centre, σ in mm over a key pitch of 6.8 mm × 7.5 mm (a
//! 68 mm-wide phone's 10 columns; SPEC's 7.5 mm rows). The engine's history is what was read, not
//! what was meant, so a miss also changes the next key's biases. Reported per key event:
//! - all: every modelled key;
//! - near-tie: the intended key k has a physical neighbour j (8 around) that the test text itself
//!   makes about as likely next (both ≥ 5%, within a factor 1.5, by the test's own counts of the
//!   next key after the last 3 intended keys, ≥ 20 events): where noise in a model decides a border;
//! - rare: k is under 2% likely by those same counts: what a strong bias could take away.
//!
//! And each model's cross-entropy (bits per key) on the intended keys.

use std::collections::HashMap;
use uim::keyprob::{self, Model};

/// A tiny deterministic RNG (xorshift) with Box-Muller normals.
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.f().max(1e-12), self.f());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
}

const PITCH_MM: (f64, f64) = (6.8, 7.5);

struct Grid {
    /// (row, col) → key id, or None (a key without a bias).
    ids: Vec<Vec<Option<u8>>>,
    pos: Vec<(usize, usize)>,
    /// Row-major index of each biased key, and its id.
    biased: Vec<(usize, u8)>,
}

impl Grid {
    fn new(rows: &[&str], keys: &str) -> Grid {
        let ids: Vec<Vec<Option<u8>>> =
            rows.iter().map(|r| r.split(' ').map(|l| keyprob::key_id(keys, l)).collect()).collect();
        let mut pos = vec![(0, 0); keys.chars().count()];
        for (r, row) in ids.iter().enumerate() {
            for (c, id) in row.iter().enumerate() {
                if let Some(i) = id {
                    pos[*i as usize] = (r, c);
                }
            }
        }
        let biased = ids.iter().flatten().enumerate().filter_map(|(i, id)| id.map(|id| (i, id))).collect();
        Grid { ids, pos, biased }
    }

    fn adjacent(&self, a: u8, b: u8) -> bool {
        let (ra, ca) = self.pos[a as usize];
        let (rb, cb) = self.pos[b as usize];
        a != b && ra.abs_diff(rb) <= 1 && ca.abs_diff(cb) <= 1
    }

    /// The key read for a touch at (x, y) in key pitches (cell (r, c) spans [c, c+1) × [r, r+1)).
    fn read(&self, x: f64, y: f64, biases: Option<&[Option<f32>]>, beta: f64, dead: f64) -> Option<u8> {
        let br = (y.floor().max(0.0) as usize).min(self.ids.len() - 1);
        let bc = (x.floor().max(0.0) as usize).min(self.ids[br].len() - 1);
        let plain = self.ids[br][bc];
        let (Some(b), Some(_)) = (biases, plain) else { return plain };
        let cols = self.ids[0].len();
        let keys: Vec<(f64, f64, f32)> = self
            .biased
            .iter()
            .map(|&(i, _)| (x - (i % cols) as f64 - 0.5, y - (i / cols) as f64 - 0.5, b[i].unwrap()))
            .collect();
        let plain_i = self.biased.iter().position(|&(i, _)| i == br * cols + bc).unwrap();
        Some(self.biased[keyprob::hit(&keys, plain_i, beta, dead)].1)
    }
}

struct Line {
    runs: Vec<Vec<u8>>,
    weight: f64,
}

fn load(path: &str, keys: &str, split: &str) -> Vec<Line> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let id = |w: &str| -> Option<Vec<u8>> { w.chars().map(|c| keyprob::key_id(keys, &c.to_string())).collect() };
    let mut out = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let line = match f.len() {
            3 if split == "all" || f[0] == split => {
                Line { runs: f[2].split(' ').filter_map(id).filter(|r| !r.is_empty()).collect(), weight: 1.0 }
            }
            2 => match (id(f[0]), f[1].parse()) {
                (Some(r), Ok(n)) => Line { runs: vec![r], weight: n },
                _ => continue,
            },
            _ => continue,
        };
        out.push(line);
    }
    out
}

/// The test's own next-key counts after the last 3 intended keys (word start included).
struct Oracle {
    counts: HashMap<Vec<u8>, HashMap<u8, f64>>,
    nsym: u8,
}

impl Oracle {
    fn new(lines: &[Line], nsym: u8) -> Oracle {
        let mut counts: HashMap<Vec<u8>, HashMap<u8, f64>> = HashMap::new();
        for l in lines {
            for r in &l.runs {
                for i in 0..r.len() {
                    *counts.entry(Self::ctx(r, i, nsym)).or_default().entry(r[i]).or_default() += l.weight;
                }
            }
        }
        Oracle { counts, nsym }
    }

    fn ctx(r: &[u8], i: usize, nsym: u8) -> Vec<u8> {
        let mut c = if i < 3 { vec![nsym] } else { vec![] };
        c.extend_from_slice(&r[i.saturating_sub(3)..i]);
        c
    }

    /// (near-tie, rare) for the intended key r[i].
    fn class(&self, r: &[u8], i: usize, g: &Grid) -> (bool, bool) {
        let d = &self.counts[&Self::ctx(r, i, self.nsym)];
        let total: f64 = d.values().sum();
        let p = |k: u8| d.get(&k).copied().unwrap_or(0.0) / total;
        let k = r[i];
        let rare = p(k) < 0.02;
        if total < 20.0 || p(k) < 0.05 {
            return (false, rare);
        }
        let tie = d.keys().any(|&j| g.adjacent(k, j) && p(j) >= 0.05 && (p(k) / p(j)).ln().abs() <= 1.5f64.ln());
        (tie, rare)
    }
}

#[derive(Default, Clone, Copy)]
struct Tally {
    n: [f64; 3],
    err: [f64; 3],
}

impl Tally {
    fn add(&mut self, w: f64, class: (bool, bool), ok: bool) {
        for (j, on) in [true, class.0, class.1].into_iter().enumerate() {
            if on {
                self.n[j] += w;
                if !ok {
                    self.err[j] += w;
                }
            }
        }
    }

    fn acc(&self, j: usize) -> f64 {
        100.0 * (1.0 - self.err[j] / self.n[j])
    }

    fn cell(&self) -> String {
        format!("{:.2} / {:.2} / {:.2}", self.acc(0), self.acc(1), self.acc(2))
    }
}

type Config<'a> = (Option<&'a Model>, f64, f64);

/// Bias floor for the run (`--floor`; keyprob::FLOOR by default).
static FLOOR: std::sync::OnceLock<f64> = std::sync::OnceLock::new();

/// Types every line once at spread σ (key pitches) under each config, on the same touches.
fn simulate(lines: &[Line], oracle: &Oracle, g: &Grid, sigma: (f64, f64), configs: &[Config]) -> Vec<Tally> {
    let flat: Vec<Option<u8>> = g.ids.iter().flatten().copied().collect();
    let mut tallies = vec![Tally::default(); configs.len()];
    for (ci, &(model, beta, dead)) in configs.iter().enumerate() {
        let mut rng = Rng(0x9E3779B97F4A7C15);
        for l in lines {
            for r in &l.runs {
                let mut typed: Vec<u8> = Vec::new();
                for (i, &k) in r.iter().enumerate() {
                    let (row, col) = g.pos[k as usize];
                    let x = col as f64 + 0.5 + sigma.0 * rng.normal();
                    let y = row as f64 + 0.5 + sigma.1 * rng.normal();
                    let floor = *FLOOR.get_or_init(|| keyprob::FLOOR) as f32;
                    let b = model.map(|m| {
                        let mut b = keyprob::biases(&m.next(&typed), &flat);
                        b.iter_mut().flatten().for_each(|x| *x = x.max(-floor));
                        b
                    });
                    let got = g.read(x, y, b.as_deref(), beta, dead);
                    tallies[ci].add(l.weight, oracle.class(r, i, g), got == Some(k));
                    match got {
                        Some(id) => typed.push(id),
                        None => typed.clear(),
                    }
                }
            }
        }
    }
    tallies
}

fn bits(lines: &[Line], m: &Model) -> f64 {
    let (mut h, mut n) = (0.0, 0.0);
    for l in lines {
        for r in &l.runs {
            for i in 0..r.len() {
                h -= l.weight * m.next(&r[..i])[r[i] as usize].log2();
                n += l.weight;
            }
        }
    }
    h / n
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (lang, test) = (args[0].as_str(), args[1].as_str());
    let (mut split, mut mms, mut beta, mut dead, mut sweep, mut max, mut head) =
        ("test".to_string(), vec![1.5, 2.0, 2.5], keyprob::BETA, keyprob::DEAD, false, usize::MAX, usize::MAX);
    let mut models: Vec<(String, &'static Model)> = Vec::new();
    let mut it = args[2..].iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().expect("a value").clone();
        match a.as_str() {
            "--split" => split = val(),
            "--mm" => mms = val().split(',').map(|x| x.parse().unwrap()).collect(),
            "--beta" => beta = val().parse().unwrap(),
            "--dead" => dead = val().parse().unwrap(),
            "--max" => max = val().parse().unwrap(),
            "--head" => head = val().parse().unwrap(),
            "--floor" => FLOOR.set(val().parse().unwrap()).unwrap(),
            "--sweep" => sweep = true,
            m => {
                let (label, path) = m.split_once('=').expect("label=model.bin");
                let data: &'static [u8] =
                    Box::leak(std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}")).into_boxed_slice());
                models.push((label.to_string(), Box::leak(Box::new(Model::new(data).expect(path)))));
            }
        }
    }
    let (g, keys) = match lang {
        "ko" => (
            Grid::new(
                &["ㅃ ㅉ ㄸ ㄲ ㅆ ㅢ ㅝ ㅘ ㅒ ㅖ", "ㅂ ㅈ ㄷ ㄱ ㅅ ㅛ ㅕ ㅑ ㅐ ㅔ", "ㅁ ㄴ ㅇ ㄹ ㅎ ㅗ ㅓ ㅏ ㅣ ㅙ", "ㅋ ㅌ ㅊ ㅍ ㅠ ㅜ ㅡ , . ?"],
                keyprob::KO_KEYS,
            ),
            keyprob::KO_KEYS,
        ),
        "en" => (
            Grid::new(&["1 2 3 4 5 6 7 8 9 0", "q w e r t y u i o p", "a s d f g h j k l ?", "MO z x c v b n m , ."], keyprob::EN_KEYS),
            keyprob::EN_KEYS,
        ),
        _ => panic!("LANG: ko or en"),
    };
    let mut lines = load(test, keys, &split);
    lines.truncate(head);
    let k = lines.len().div_ceil(max.max(1)).max(1);
    let lines: Vec<Line> = lines.into_iter().step_by(k).collect();
    let oracle = Oracle::new(&lines, keys.chars().count() as u8);
    let events: f64 = lines.iter().map(|l| l.weight * l.runs.iter().map(|r| r.len()).sum::<usize>() as f64).sum();
    println!("{lang} {test} [{split}]: {} lines, {events:.0} key events (weighted)", lines.len());
    for (label, m) in &models {
        println!("  {label}: {:.3} bits/key", bits(&lines, m));
    }
    if sweep {
        let mm = mms[mms.len() / 2];
        let sigma = (mm / PITCH_MM.0, mm / PITCH_MM.1);
        let deads = [0.0, 0.25, 0.5, 1.0];
        println!("sweep at σ = {mm} mm; key accuracy %: all / near-tie / rare");
        println!("  no bias: {}", simulate(&lines, &oracle, &g, sigma, &[(None, 0.0, 0.0)])[0].cell());
        for (label, m) in &models {
            for b in [0.1, 0.15, 0.2, 0.25, 0.3] {
                let configs: Vec<Config> = deads.iter().map(|&d| (Some(*m), b, d)).collect();
                let t = simulate(&lines, &oracle, &g, sigma, &configs);
                let cells: Vec<String> = deads.iter().zip(&t).map(|(d, t)| format!("dead {d}: {}", t.cell())).collect();
                println!("  {label} β {b}: {}", cells.join(" | "));
            }
        }
        return;
    }
    println!("β = {beta}, dead zone = {dead}; key accuracy %: all / near-tie / rare");
    let mut header = vec!["σ (mm)".to_string(), "no bias".to_string()];
    header.extend(models.iter().map(|m| m.0.clone()));
    println!("| {} |", header.join(" | "));
    println!("|{}", "---|".repeat(header.len()));
    let mut n = [0.0; 3];
    for &mm in &mms {
        let sigma = (mm / PITCH_MM.0, mm / PITCH_MM.1);
        let mut configs: Vec<Config> = vec![(None, 0.0, 0.0)];
        configs.extend(models.iter().map(|(_, m)| (Some(*m), beta, dead)));
        let t = simulate(&lines, &oracle, &g, sigma, &configs);
        n = t[0].n;
        let cells: Vec<String> = t.iter().map(Tally::cell).collect();
        println!("| {mm} | {} |", cells.join(" | "));
    }
    println!("near-tie: {:.1}% of key events, rare: {:.1}%", 100.0 * n[1] / n[0], 100.0 * n[2] / n[0]);
}
