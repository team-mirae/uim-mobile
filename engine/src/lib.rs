//! uim engine (SPEC.md): mode state, layouts, composition and candidates. The Android shell turns
//! touches into (key index, direction) and applies the [`Output`]; it never decides what a key types.

pub mod ffi;
pub mod kana;
pub mod kanji;
pub mod keyprob;
pub mod layout;

use jis_korean::{Engine as Korean, Key as K, Mods};
use layout::{Act, KeyDef, Mode, View};
use std::sync::Arc;

/// The bar's slots (SPEC §6): JA asks the converter for a few more, to fill them after dropping
/// duplicates and the kana as typed.
const SLOTS: usize = 4;
const CONVERSIONS: usize = 8;

/// What the shell does after applying commit and preedit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Action {
    #[default]
    None = 0,
    /// Delete one character before the cursor (Backspace with nothing composing).
    Delete = 1,
    /// Enter: the field's action or a new line.
    Enter = 2,
    Copy = 3,
    Paste = 4,
    /// Move the cursor by `arg` characters (negative = left).
    Cursor = 5,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub commit: String,
    pub preedit: String,
    pub action: Action,
    pub arg: i32,
}

pub struct Uim {
    mode: Mode,
    sym: u8,
    shift: u8,
    wide: bool,
    bottom: u8,
    last_en: Mode,
    ko: Korean,
    ko_preedit: String,
    ko_english: String,
    kana: String,
    /// The EN narrow MO key is down.
    held: bool,
    /// Key ids (keyprob) typed since the word began, for the touch biases (SPEC §1.3).
    typed: Vec<u8>,
    kanji: Option<Arc<kanji::Kanji>>,
    /// JA candidates for `ja_for` (kana, mode): converted once per change, not per query.
    ja_cands: Vec<String>,
    ja_for: (String, Mode),
    out: Output,
    rows: Vec<Vec<KeyDef>>,
}

impl Default for Uim {
    fn default() -> Self {
        Self::new()
    }
}

impl Uim {
    pub fn new() -> Uim {
        let mut u = Uim {
            mode: Mode::EnLower,
            sym: 0,
            shift: 0,
            wide: false,
            bottom: 0,
            last_en: Mode::EnLower,
            ko: Korean::new(),
            ko_preedit: String::new(),
            ko_english: String::new(),
            kana: String::new(),
            held: false,
            typed: Vec::new(),
            kanji: None,
            ja_cands: Vec::new(),
            ja_for: (String::new(), Mode::EnLower),
            out: Output::default(),
            rows: Vec::new(),
        };
        u.relayout();
        u
    }

    fn view(&self) -> View {
        View { mode: self.mode, sym: self.sym, shift: self.shift, wide: self.wide, bottom: self.bottom, held: self.held }
    }

    fn relayout(&mut self) {
        self.rows = layout::build(&self.view());
        self.bias();
    }

    /// The key model and its key set for the current layout: EN narrow and KO narrow only.
    fn model(&self) -> Option<(&'static keyprob::Model, &'static str)> {
        if self.wide || self.sym > 0 {
            return None;
        }
        match self.mode {
            Mode::EnLower | Mode::EnUpper => keyprob::en().map(|m| (m, keyprob::EN_KEYS)),
            Mode::Ko => keyprob::ko().map(|m| (m, keyprob::KO_KEYS)),
            _ => None,
        }
    }

    fn key_id(&self, k: &KeyDef) -> Option<u8> {
        let (_, keys) = self.model()?;
        if k.kind != layout::Kind::Char {
            return None;
        }
        keyprob::key_id(keys, &k.label)
    }

    /// Sets each modelled key's bias (SPEC §1.3) from the keys typed so far.
    fn bias(&mut self) {
        let Some((m, _)) = self.model() else { return };
        let p = m.next(&self.typed);
        let ids: Vec<Option<u8>> = self.rows.iter().flatten().map(|k| self.key_id(k)).collect();
        let b = keyprob::biases(&p, &ids);
        for (k, b) in self.rows.iter_mut().flatten().zip(b) {
            k.bias = b;
        }
    }

    pub fn rows(&self) -> &[Vec<KeyDef>] {
        &self.rows
    }

    pub fn layout_text(&self) -> String {
        layout::serialize(&self.rows)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn output(&self) -> &Output {
        &self.out
    }

    // ---- settings and data

    pub fn set_wide(&mut self, wide: bool) {
        if wide != self.wide {
            self.wide = wide;
            self.shift = 0;
            self.typed.clear();
            self.relayout();
        }
    }

    pub fn set_bottom(&mut self, bottom: u8) {
        self.bottom = if bottom < layout::BOTTOM_ROWS { bottom } else { 0 };
        self.relayout();
    }

    /// JA's kana-kanji converter (`data/kanji.bin`, parsed by the host once, off the UI thread).
    pub fn set_kanji(&mut self, kanji: Option<Arc<kanji::Kanji>>) {
        self.kanji = kanji;
        self.ja_for = (String::new(), Mode::EnLower);
        self.update_ja();
    }

    // ---- input

    fn begin(&mut self) {
        self.out = Output::default();
    }

    fn finish(&mut self) {
        self.update_ja();
        self.out.preedit = self.preedit();
        self.relayout();
    }

    /// A key of the current layout: row, index in row, direction (0 tap, 1 N, 2 E, 3 S, 4 W).
    pub fn press(&mut self, row: usize, col: usize, dir: usize) -> &Output {
        self.begin();
        let act = self.rows.get(row).and_then(|r| r.get(col)).map(|k| {
            let a = k.act(dir);
            if *a == Act::None && dir != layout::TAP { Act::None } else { a.clone() }
        });
        let id = self.rows.get(row).and_then(|r| r.get(col)).and_then(|k| self.key_id(k)).filter(|_| dir == layout::TAP);
        let composing = !self.ko_preedit.is_empty();
        if let Some(act) = act {
            let backspace = act == Act::Backspace;
            let none = act == Act::None;
            self.act(act);
            // The word so far: a modelled key adds to it; Backspace takes a key off (in KO, only
            // inside the syllable being composed); a key that does nothing leaves it; anything
            // else ends it.
            match id {
                Some(id) => self.typed.push(id),
                None if backspace && (self.mode != Mode::Ko || composing) => {
                    self.typed.pop();
                }
                None if none => {}
                None => self.typed.clear(),
            }
        }
        self.finish();
        &self.out
    }

    /// A [`layout::HOLD`] key went down (`true`) or up. The tap, if any, comes separately.
    pub fn hold(&mut self, on: bool) -> &Output {
        self.begin();
        self.held = on;
        self.finish();
        &self.out
    }

    /// Dragging the caret key (JA narrow ・) by `steps` characters.
    pub fn drag(&mut self, steps: i32) -> &Output {
        self.begin();
        self.typed.clear();
        self.commit_composition();
        self.out.action = Action::Cursor;
        self.out.arg = steps;
        self.finish();
        &self.out
    }

    /// The candidate at `index` on the bar.
    pub fn candidate(&mut self, index: usize) -> &Output {
        self.begin();
        self.typed.clear();
        let cands = self.candidates();
        if let Some(c) = cands.get(index).cloned() {
            match self.mode {
                Mode::Ko => {
                    self.ko.clear();
                    self.ko_preedit.clear();
                    self.ko_english.clear();
                    self.out.commit.push_str(&c);
                }
                Mode::JaHira | Mode::JaKata => {
                    self.kana.clear();
                    self.out.commit.push_str(&c);
                }
                _ => {}
            }
        }
        self.finish();
        &self.out
    }

    /// Commits everything composing (focus loss, cursor moved by the user).
    pub fn flush(&mut self) -> &Output {
        self.begin();
        self.typed.clear();
        self.commit_composition();
        self.finish();
        &self.out
    }

    /// Up to 4 candidates for the bar.
    pub fn candidates(&self) -> Vec<String> {
        match self.mode {
            Mode::Ko if !self.ko_preedit.is_empty() && !self.ko_english.is_empty() => vec![self.ko_english.clone()],
            Mode::JaHira | Mode::JaKata if !self.kana.is_empty() => self.ja_cands.clone(),
            _ => Vec::new(),
        }
    }

    /// Recomputes the JA candidates if the kana or the script changed.
    fn update_ja(&mut self) {
        let ja = matches!(self.mode, Mode::JaHira | Mode::JaKata);
        if !ja || self.kana.is_empty() {
            self.ja_cands.clear();
            self.ja_for = (String::new(), self.mode);
            return;
        }
        if self.ja_for.0 == self.kana && self.ja_for.1 == self.mode {
            return;
        }
        self.ja_cands = self.ja_candidates();
        self.ja_for = (self.kana.clone(), self.mode);
    }

    /// The JA bar (SPEC §6): kanji conversions of the whole composition plus the other script.
    /// The kana as typed isn't listed: it's the preedit, and Space commits it. The active script
    /// weighs more: in カ, all-katakana conversions come first and hiragana takes the last slot;
    /// in ひ, katakana does.
    fn ja_candidates(&self) -> Vec<String> {
        let hira = kana::to_hiragana(&self.kana);
        let kata = kana::to_katakana(&self.kana);
        let kata_mode = self.mode == Mode::JaKata;
        let Some(kanji) = &self.kanji else {
            return if kata_mode { vec![kata, hira] } else { vec![hira, kata] };
        };
        let other = if kata_mode { hira.clone() } else { kata.clone() };
        // ー right after a kanji (こー火ー) is a lattice artefact, never a word.
        let artefact = |t: &str| {
            let cs: Vec<char> = t.chars().collect();
            cs.windows(2).any(|w| w[1] == 'ー' && ('\u{4E00}'..='\u{9FFF}').contains(&w[0]))
        };
        let mut convs: Vec<String> =
            kanji.convert(&hira, CONVERSIONS).into_iter().map(|(t, _)| t).filter(|t| !artefact(t)).collect();
        if kata_mode {
            let all_kata = |t: &String| t.chars().all(|c| ('\u{30A0}'..='\u{30FF}').contains(&c));
            convs.sort_by_key(|t| !all_kata(t)); // stable: cost order within each group
        }
        let mut out: Vec<String> = Vec::new();
        for t in convs.into_iter().chain([hira, kata]) {
            if t != self.kana && t != other && !out.contains(&t) {
                out.push(t);
            }
        }
        out.truncate(SLOTS - 1);
        if other != self.kana {
            out.push(other);
        }
        out
    }

    fn preedit(&self) -> String {
        match self.mode {
            Mode::Ko => self.ko_preedit.clone(),
            Mode::JaHira | Mode::JaKata => self.kana.clone(),
            _ => String::new(),
        }
    }

    fn commit_composition(&mut self) {
        match self.mode {
            Mode::Ko => {
                let o = self.ko.flush();
                self.out.commit.push_str(&o.commit);
                self.ko_preedit.clear();
                self.ko_english.clear();
            }
            Mode::JaHira | Mode::JaKata => {
                let k = std::mem::take(&mut self.kana);
                self.out.commit.push_str(&k);
            }
            _ => {}
        }
    }

    fn set_mode(&mut self, m: Mode) {
        let ja = |m: Mode| matches!(m, Mode::JaHira | Mode::JaKata);
        // ひ ↔ カ keeps the composition (SPEC §1.1).
        if !(ja(m) && ja(self.mode)) {
            self.commit_composition();
        }
        self.mode = m;
        self.sym = 0;
        self.shift = 0;
        if matches!(m, Mode::EnLower | Mode::EnUpper) {
            self.last_en = m;
        }
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::None => {}
            Act::Text(s) => {
                self.commit_composition();
                self.out.commit.push_str(&s);
                if self.shift == 1 {
                    self.shift = 0;
                }
            }
            Act::Ko(keys) => {
                for (k, shift) in keys {
                    self.ko_key(k, if shift { Mods::SHIFTED } else { Mods::NONE });
                }
                if self.shift == 1 {
                    self.shift = 0;
                }
            }
            Act::Kana(s) => {
                let s = if self.mode == Mode::JaKata { kana::to_katakana(&s) } else { s };
                self.kana.push_str(&s);
                if self.shift == 1 {
                    self.shift = 0;
                }
            }
            Act::Dakuten => kana::apply_mark(&mut self.kana, false),
            Act::Handakuten => kana::apply_mark(&mut self.kana, true),
            Act::Mode(m) => self.set_mode(m),
            Act::Sym => {
                self.commit_composition();
                self.sym = (self.sym + 1) % 3;
                self.shift = 0;
            }
            Act::CycKo => self.cycle(&["ko", "en", "sym"]),
            Act::CycJa => self.cycle(&["hi", "ka", "en", "sym"]),
            Act::ToggleTo(m) => {
                let other = if m == Mode::EnUpper { Mode::EnLower } else { Mode::EnUpper };
                let target = if self.sym == 0 && self.mode == m { other } else { m };
                self.set_mode(target);
            }
            Act::Caps => {
                let m = if self.mode == Mode::EnUpper { Mode::EnLower } else { Mode::EnUpper };
                self.set_mode(m);
            }
            Act::Shift => self.shift = (self.shift + 1) % 3,
            Act::Copy => self.out.action = Action::Copy,
            Act::Paste => {
                self.commit_composition();
                self.out.action = Action::Paste;
            }
            Act::Backspace => self.backspace(),
            Act::Space => {
                self.commit_composition();
                self.out.commit.push(' ');
            }
            Act::Enter => {
                self.commit_composition();
                self.out.action = Action::Enter;
            }
        }
    }

    /// 한A1 / あA1 (SPEC §1.2): step from the current state if it's in `list`, else go to its
    /// first state. "en" is English in the last used case.
    fn cycle(&mut self, list: &[&str]) {
        let en = matches!(self.mode, Mode::EnLower | Mode::EnUpper);
        let cur = if self.sym > 0 {
            "sym"
        } else if en {
            "en"
        } else {
            match self.mode {
                Mode::Ko => "ko",
                Mode::JaHira => "hi",
                Mode::JaKata => "ka",
                _ => "other",
            }
        };
        let next = match list.iter().position(|s| *s == cur) {
            Some(i) => list[(i + 1) % list.len()],
            None => list[0],
        };
        match next {
            "ko" => self.set_mode(Mode::Ko),
            "hi" => self.set_mode(Mode::JaHira),
            "ka" => self.set_mode(Mode::JaKata),
            "en" => self.set_mode(self.last_en),
            _ => {
                self.commit_composition();
                self.sym = 1;
            }
        }
    }

    fn ko_key(&mut self, k: K, mods: Mods) {
        let o = self.ko.key(k, mods);
        self.out.commit.push_str(&o.commit);
        self.ko_preedit = o.preedit;
        self.ko_english = o.english;
        if !o.consumed {
            // A key Mode A doesn't map: type what its legend shows.
            if let Some(c) = jis_korean::output(jis_korean::Layout::JisKorean, k, mods.shift) {
                self.out.commit.push(c.char());
            }
        }
    }

    fn backspace(&mut self) {
        match self.mode {
            Mode::Ko if !self.ko_preedit.is_empty() => {
                let o = self.ko.key(K::Backspace, Mods::NONE);
                self.out.commit.push_str(&o.commit);
                self.ko_preedit = o.preedit;
                self.ko_english = o.english;
                if !o.consumed {
                    self.out.action = Action::Delete;
                }
            }
            Mode::JaHira | Mode::JaKata if !self.kana.is_empty() => {
                self.kana.pop();
            }
            _ => self.out.action = Action::Delete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use layout::{N, TAP};
    #[allow(unused_imports)]
    use layout::Kind;

    fn find(u: &Uim, label: &str) -> (usize, usize) {
        for (r, row) in u.rows().iter().enumerate() {
            for (c, k) in row.iter().enumerate() {
                if k.label == label {
                    return (r, c);
                }
            }
        }
        panic!("no key {label}");
    }

    /// The bottom row's key with this label.
    fn mode_tap(u: &mut Uim, label: &str) -> Output {
        let r = u.rows().len() - 1;
        let c = u.rows()[r].iter().position(|k| k.label == label).expect(label);
        u.press(r, c, TAP).clone()
    }

    fn tap(u: &mut Uim, label: &str) -> Output {
        let (r, c) = find(u, label);
        u.press(r, c, TAP).clone()
    }

    fn flick(u: &mut Uim, label: &str, dir: usize) -> Output {
        let (r, c) = find(u, label);
        u.press(r, c, dir).clone()
    }

    #[test]
    fn english_narrow() {
        let mut u = Uim::new();
        assert_eq!(tap(&mut u, "h").commit, "h");
        assert_eq!(tap(&mut u, "?").commit, "?");
        assert_eq!(tap(&mut u, "7").commit, "7");
        // MO(upper): upper case while held, nothing on a tap.
        u.hold(true);
        assert_eq!(tap(&mut u, "Q").commit, "Q");
        assert_eq!(tap(&mut u, "!").commit, "!");
        u.hold(false);
        assert_eq!(tap(&mut u, "q").commit, "q");
        assert_eq!(tap(&mut u, "ABC").commit, "");
        assert_eq!(u.mode(), Mode::EnLower);
        mode_tap(&mut u, "A");
        assert_eq!(u.mode(), Mode::EnUpper);
        assert_eq!(tap(&mut u, "Q").commit, "Q");
        // MO(lower).
        u.hold(true);
        assert_eq!(tap(&mut u, "q").commit, "q");
        u.hold(false);
        for r in &u.rows()[1..5] {
            assert_eq!(r.len(), 10);
        }
    }

    #[test]
    fn korean_narrow() {
        let mut u = Uim::new();
        mode_tap(&mut u, "한");
        tap(&mut u, "ㄱ");
        let o = tap(&mut u, "ㅏ");
        assert_eq!(o.preedit, "가");
        let o = tap(&mut u, "ㄴ");
        assert_eq!(o.preedit, "간");
        let o = tap(&mut u, "space");
        assert_eq!(o.commit, "간 ");
        // ㅙ is two keys in one tap.
        tap(&mut u, "ㄷ");
        let o = tap(&mut u, "ㅙ");
        assert_eq!(o.preedit, "돼");
        // Backspace: the unfinished syllable loses its last jamo keystroke.
        let o = tap(&mut u, "⌫");
        assert_eq!(o.preedit, "도");
        tap(&mut u, "ㅣ");
        assert_eq!(u.output().preedit, "되");
        let o = tap(&mut u, "?");
        assert_eq!(o.commit, "되?");
        tap(&mut u, "ㅇ");
        assert_eq!(tap(&mut u, "ㅢ").preedit, "의");
        tap(&mut u, "ㄸ");
        assert_eq!(tap(&mut u, "ㅖ").preedit, "의뗴");
        for r in &u.rows()[1..5] {
            assert_eq!(r.len(), 10);
        }
    }

    #[test]
    fn korean_wide_shift_z() {
        let mut u = Uim::new();
        u.set_wide(true);
        mode_tap(&mut u, "한");
        let (r, c) = find(&u, "Shift");
        u.press(r, c, TAP);
        let o = tap(&mut u, "ㅋ");
        assert_eq!(o.preedit, "ㅋ");
    }

    #[test]
    fn japanese_narrow() {
        let mut u = Uim::new();
        mode_tap(&mut u, "ひ");
        let o = flick(&mut u, "か", N);
        assert_eq!(o.preedit, "く");
        let o = tap(&mut u, "゛");
        assert_eq!(o.preedit, "ぐ");
        // カ keeps the composition and types katakana from here.
        mode_tap(&mut u, "カ");
        let o = tap(&mut u, "ア");
        assert_eq!(o.preedit, "ぐア");
        assert_eq!(u.candidates()[0], "グア");
        let o = u.candidate(1).clone();
        assert_eq!(o.commit, "ぐあ");
    }

    #[test]
    fn touch_bias() {
        let mut u = Uim::new();
        let bias = |u: &Uim, l: &str| {
            let (r, c) = find(u, l);
            u.rows()[r][c].bias
        };
        assert_eq!(bias(&u, "1"), None);
        tap(&mut u, "t");
        tap(&mut u, "h");
        assert_eq!(bias(&u, "e"), Some(0.0));
        assert!(bias(&u, "z").unwrap() < -2.0);
        // Backspace takes the h off: after t, h is likely again.
        tap(&mut u, "⌫");
        assert!(bias(&u, "h").unwrap() > -0.5);
        // Space ends the word.
        tap(&mut u, "space");
        assert!(u.typed.is_empty());
        mode_tap(&mut u, "한");
        tap(&mut u, "ㄱ");
        assert!(bias(&u, "ㅏ").unwrap() > bias(&u, "ㅋ").unwrap());
        u.set_wide(true);
        assert!(u.rows().iter().flatten().all(|k| k.bias.is_none()));
    }

    #[test]
    fn bottom_rows() {
        for b in 0..layout::BOTTOM_ROWS {
            let mut u = Uim::new();
            u.set_bottom(b);
            let last = u.rows().len() - 1;
            let widths: f32 = u.rows()[last].iter().map(|k| k.w).sum();
            assert_eq!(widths, 13.0, "bottom {b}");
        }
    }

    #[test]
    fn cycle_rows() {
        let mut u = Uim::new();
        u.set_bottom(2);
        // From EN, あA1 steps on to symbols; from symbols, to its first state.
        mode_tap(&mut u, "あA1");
        assert_eq!(u.sym, 1);
        mode_tap(&mut u, "あA1");
        assert_eq!((u.sym, u.mode()), (0, Mode::JaHira));
        mode_tap(&mut u, "あA1");
        assert_eq!(u.mode(), Mode::JaKata);
        mode_tap(&mut u, "あA1");
        assert_eq!(u.mode(), Mode::EnLower);
        // From JA, 한A1 goes to its first state, KO.
        mode_tap(&mut u, "あA1");
        assert_eq!(u.sym, 1);
        mode_tap(&mut u, "한A1");
        assert_eq!(u.mode(), Mode::Ko);
        mode_tap(&mut u, "A");
        assert_eq!(u.mode(), Mode::EnUpper);
        mode_tap(&mut u, "A");
        assert_eq!(u.mode(), Mode::EnLower);
    }
}
