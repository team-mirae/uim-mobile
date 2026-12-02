//! Simulated typing on EN narrow and KO narrow (SPEC §1.3): touches scattered around the intended
//! key's centre, read by plain hit-testing and by the biased hit the shell uses, on the held-out
//! words of `tools/keyprob/build.py`. Prints the key error rate for each touch spread and β.
//!
//!     cargo run --release --example touch_eval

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

struct Grid {
    /// (row, col) → key id, or None (unweighted).
    ids: Vec<Vec<Option<u8>>>,
    pos: Vec<(usize, usize)>,
}

fn grid(rows: &[&str], keys: &str) -> Grid {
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
    Grid { ids, pos }
}

fn run(name: &str, m: &Model, g: &Grid, keys: &str, test: &str) {
    let mut words: Vec<(Vec<u8>, f64)> = test
        .lines()
        .filter_map(|l| {
            let (w, n) = l.split_once('\t')?;
            let ids: Option<Vec<u8>> = w.chars().map(|c| keyprob::key_id(keys, &c.to_string())).collect();
            Some((ids?, n.parse().ok()?))
        })
        .collect();
    words.truncate(20000);
    let total: f64 = words.iter().map(|w| w.1).sum();
    println!("{name}: {} held-out words", words.len());
    println!("  spread σ (key widths/heights) | β = 0 (plain) | {}", BETAS.map(|b| format!("β = {b}")).join(" | "));
    for sigma in [0.25, 0.3, 0.35, 0.4] {
        let mut errs = vec![0.0; BETAS.len() + 1];
        let mut events = 0.0;
        for (wi, (w, n)) in words.iter().enumerate() {
            // Each word typed a few times, weighted by its count.
            let weight = n / total;
            for (bi, beta) in std::iter::once(0.0).chain(BETAS).enumerate() {
                let mut rng = Rng(0x9E3779B97F4A7C15 ^ (wi as u64 * 7919 + 1));
                let mut typed: Vec<u8> = Vec::new();
                for &k in w {
                    let p = m.next(&typed);
                    let (r, c) = g.pos[k as usize];
                    let x = c as f64 + 0.5 + sigma * rng.normal();
                    let y = r as f64 + 0.5 + sigma * rng.normal();
                    let br = (y.floor().max(0.0) as usize).min(g.ids.len() - 1);
                    let bc = (x.floor().max(0.0) as usize).min(g.ids[br].len() - 1);
                    let got = match g.ids[br][bc] {
                        Some(_) if beta > 0.0 => {
                            let flat: Vec<Option<u8>> = g.ids.iter().flatten().copied().collect();
                            let b = keyprob::biases(&p, &flat);
                            let mut best = (f64::MIN, None);
                            for (i, id) in flat.iter().enumerate() {
                                let Some(id) = id else { continue };
                                let (rr, cc) = (i / 10, i % 10);
                                let s = keyprob::score(x - cc as f64 - 0.5, y - rr as f64 - 0.5, b[i].unwrap() as f64, beta);
                                if s > best.0 {
                                    best = (s, Some(*id));
                                }
                            }
                            best.1
                        }
                        other => other,
                    };
                    if got != Some(k) {
                        errs[bi] += weight;
                    }
                    if bi == 0 {
                        events += weight;
                    }
                    // The engine's history is what was read, not what was meant.
                    match got {
                        Some(id) => typed.push(id),
                        None => typed.clear(),
                    }
                }
            }
        }
        let base = errs[0] / events * 100.0;
        let cells: Vec<String> =
            errs[1..].iter().map(|e| format!("{:.2}% ({:+.0}%)", e / events * 100.0, (e / events * 100.0 / base - 1.0) * 100.0)).collect();
        println!("  {sigma} | {base:.2}% | {}", cells.join(" | "));
    }
}

const BETAS: [f64; 4] = [0.1, 0.15, 0.2, 0.25];

fn main() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/keyprob/cache/");
    let en = grid(&["1 2 3 4 5 6 7 8 9 0", "q w e r t y u i o p", "a s d f g h j k l ?", "MO z x c v b n m , ."], keyprob::EN_KEYS);
    run("EN narrow", keyprob::en().unwrap(), &en, keyprob::EN_KEYS, &std::fs::read_to_string(format!("{root}en-test.tsv")).unwrap());
    let ko = grid(
        &["ㅃ ㅉ ㄸ ㄲ ㅆ ㅢ ㅝ ㅘ ㅒ ㅖ", "ㅂ ㅈ ㄷ ㄱ ㅅ ㅛ ㅕ ㅑ ㅐ ㅔ", "ㅁ ㄴ ㅇ ㄹ ㅎ ㅗ ㅓ ㅏ ㅣ ㅙ", "ㅋ ㅌ ㅊ ㅍ ㅠ ㅜ ㅡ , . ?"],
        keyprob::KO_KEYS,
    );
    run("KO narrow", keyprob::ko().unwrap(), &ko, keyprob::KO_KEYS, &std::fs::read_to_string(format!("{root}ko-test.tsv")).unwrap());
}
