# uim-mobile — Universal Input Method (mobile)

A touch keyboard for English, Korean and Japanese in one IME. Android first.

Status: **draft v0.18** (2026-12-04: v0.18 retrains the KO key model on casual text (§1.3); v0.17 adds touch biases from key n-gram models (§1.3); v0.16 drops EN predictive and the E key, and redesigns EN narrow and KO narrow as tap-only 10 × 4 grids (§3.2, §4.2); earlier: v0.2 adds EN narrow and the 10 × 4 symbol layer; v0.3 adds the reserved E key and makes K and J 1.5u; v0.4 drops the 13th number-row key from EN wide and KO wide so their key area is a straight 12 × 4 grid; v0.5 designs KO narrow as an 8 × 4 grid of equal keys with flick vowels, and adds flick as KO narrow's exception to Principle 1; v0.6 adds Hi (F6), Ka (F7) and a っ key to JA wide, making it a 13 × 4 grid; v0.7 designs JA narrow as a 5 × 4 flick layout after Gboard; v0.8 replaces J with ひ and カ script modes, makes K 1u, and turns JA wide's Hi / Ka into the same mode keys; v0.9 adds four alternative bottom rows as a setting, relabels the Korean mode key K as 한, and drops Shift+Z = F10 in KO wide; v0.10 drafts EN predictive as a 24-key sound layout; v0.11 adds its consonant-flick variant as a setting; v0.12 adds QWERTY groups as a second EN predictive candidate; v0.13 adds a near-exact third candidate with a capitalize-previous-word key; v0.14 adds a 20-key fourth candidate with only the rare letters grouped, its groups chosen by search as ZQP XJK VBY; v0.15 makes that layout EN predictive (§3.3) and keeps the others as alternatives considered (§3.4)). Items marked **[decide]** are not settled. Where this spec gives
a default, implement the default and say so; don't guess silently.

---

## 0. Problem and principles

**Problem.** On a phone the keys are too small to hit reliably.

What has been tried:

| Tried | Result |
|---|---|
| `team-mirae/flick-korean` (12-key flick) | Too tiring: every character is a swipe direction. |
| flick-korean 초성입력모드 (initial-consonant prediction) | Too inaccurate: the word you want often never shows up. |

**Principles**

1. **Tap only, except JA narrow.** No character needs a swipe, flick or
   long-press, with one exception: **JA narrow (§4.4) uses 4-way flicks**
   (N/E/S/W) on their keys, which is how they fit everything into a phone-width grid. Elsewhere
   gestures may be added later as shortcuts, but every character can always be typed with taps
   alone. Flicks are deterministic too: the same key and direction always give the same output.
2. **No predictive layouts.** Every key types what its label shows; nothing depends on a
   predictor guessing right. Composition is deterministic: the same taps always give the same text.
3. **Predictions are something you can pick, never a correction.** The candidate bar suggests; it never rewrites
   what you typed.
4. **All behavior lives in the engine** (as in `jis-korean` and `flick-korean`). The Android shell
   turns touches into key ids, draws the labels it gets from the engine, and applies the engine's output. A
   shell that decides what a key types is a bug.
5. **Offline.** No `INTERNET` permission. Dictionaries and learned data stay on the device.

**Inspiration (prior art the layouts draw on)**

- **JIS Korean** (`team-mirae/jis-korean`, the owner's own layout). Its Mode A is the wide Korean
  layout as it stands, and its engine is reused unchanged.
- **The JIS kana layout** (JIS X 6002). Every kana on its own key, so no flicks and no multi-tap.
  This is the wide Japanese layout.
- **Japanese PC IMEs (ATOK, MS-IME, Mozc).** A conversion candidate bar on a full-key layout.
- **Big-key "quick" phone keyboards** (단모음 keyboards, Gboard 五段 / Godan). They make keys bigger by
  splitting the alphabet into separate consonant and vowel groups instead of overloading keys.
  The narrow Korean layout follows this idea.

---

## 1. Grid and units

- The keyboard is a grid **13u wide**. `u = keyboard width / 13`.
- Every layout has **6 rows of equal height**: the top bar, four key rows, and the bottom row.
  The row height is a setting (default 7.5 mm, in physical units through `DisplayMetrics.xdpi/ydpi`).
- **No dead zones.** A touch goes to the key whose rectangle contains it. A touch in a gap goes to the
  nearest key centre. No area ignores touches.
- Rows with fewer than 13u of keys stretch their keys evenly to fill the 13u. **[decide]** Option:
  a JIS-style stagger instead. The default is stretch, because stagger leaves edge area unused.

### 1.1 Shared rows

The top bar and the bottom row are **the same in every layout and mode** (the bottom row can be swapped in settings, §1.2):

```
Top:    [Copy 1u][Paste 1u][ Candidates 8u ][ Backspace 3u ]
Bottom: [S 1u][A 1u][a 1u][ Space 4u ][ 한 1u ][ ひ 1u ][ カ 1u ][ Enter 3u ]
```

| Key | Behavior |
|---|---|
| Copy | `InputConnection.performContextMenuAction(android.R.id.copy)`. If nothing is selected, it does nothing (light haptic). **[decide]** Copy the whole field instead? |
| Paste | `performContextMenuAction(android.R.id.paste)`. Flushes the composition first. |
| Candidates | Up to 4 candidates in 8u (§6). Tap one to commit it. |
| Backspace | Deletes one unit through the engine: a jamo from the syllable being composed, otherwise a whole character (in KO, a finished syllable goes as one block, as in the JIS Korean automaton). Hold to repeat (400 ms delay, then 50 ms). |
| S | Opens the symbol layer (§5): page 1, then page 2, then closed. |
| A | Switches to English upper case (latched). |
| a | Switches to English lower case. |
| Space | Space. In KO and JA it commits the composition first, as the engine says. |
| 한 | Switches to Korean. The screen class (§2) picks narrow or wide. |
| ひ | Switches to Japanese, **hiragana** script. The screen class picks narrow or wide. |
| カ | Switches to Japanese, **katakana** script. |
| Enter | Commits the composition, then runs the editor's `imeOptions` action (send, search, go, next, done) or inserts a newline. The label follows the action. |

Switching modes **flushes** the current composition (`jk_flush` or the equivalent).
The active mode key is highlighted.

**ひ and カ work like A and a.** They're one Japanese mode with two scripts, the way A and a are
one English mode with two cases:

- Kana keys type the active script: ひ types hiragana, カ types full-width katakana. The key
  legends follow (か in ひ, カ in カ), as letter legends follow A and a.
- Switching between ひ and カ **doesn't flush**: kana already being composed keep their script, and
  the next kana uses the new one. Switching to or from any other mode flushes as usual.
- **Prediction uses both scripts in both modes.** The candidate bar (§6) offers hiragana,
  katakana and kanji candidates either way, but the active script is **weighted more heavily**,
  so katakana words rank higher in カ and hiragana and kanji rank higher in ひ.

### 1.2 Alternative bottom rows (setting)

The bottom row in §1.1 is the **default**. Settings offers four alternatives. The choice applies to
every layout and mode, in both screen classes; only the bottom row changes.

| Setting | Bottom row | Widths |
|---|---|---|
| **Idempotent, KO priority** (default) | `[S][A][a][ Space ][한][ひ][カ][ Enter ]` | 1 1 1 4 1 1 1 3 |
| **Idempotent, JA priority** | `[S][A][a][ Space ][ひ][カ][한][ Enter ]` | 1 1 1 4 1 1 1 3 |
| **Cycle, A** | `[한A1][あA1][A][      Space      ][ Enter ]` | 1.5 1.5 1 6 3 |
| **Cycle, a** | `[한A1][あA1][a][      Space      ][ Enter ]` | 1.5 1.5 1 6 3 |

**Idempotent rows** give every mode its own key, so a key always lands on the same state and
pressing it again changes nothing. The two differ only in order: **KO priority** puts 한 first
(한 ひ カ), and **JA priority** puts the Japanese keys first (ひ カ 한). Labels and dimensions are
the same in both.

**Cycle rows** put every mode on two cycle keys, like Gboard's あa1 key, and give Space 6u:

| Key | Cycle | From a state outside its cycle |
|---|---|---|
| **한A1** | KO → EN → symbols → KO | goes to **KO** |
| **あA1** | ひ → カ → EN → symbols → ひ | goes to **ひ** |
| **A** (Cycle, A) | goes to EN **A** from any state; if already in A, goes to **a** | |
| **a** (Cycle, a) | goes to EN **a** from any state; if already in a, goes to **A** | |

- Each cycle key steps from the current state if that state is in its cycle, and otherwise jumps
  to its first state. So from JA, 한A1 goes to KO; from EN, 한A1 goes to symbols and あA1 goes to
  symbols too; from the symbol layer either key goes to its first state.
- **EN** in a cycle means the EN case last used (a on first use).
- **Symbols** in a cycle is symbol page 1. **[decide]** How to reach page 2 without an S key: a
  page key inside the layer, or a further step in the cycle?
- The A / a toggle-when-already-there rule applies to the cycle rows only. On the idempotent
  rows, A and a stay latched as in §1.1.
- Stepping between ひ and カ doesn't flush (§1.1). Every other step flushes, as any mode switch does.

### 1.3 Touch biases (EN narrow, KO narrow)

Keys stay drawn the same size, but a **likely next key gets more of the touch area** and an
unlikely one less (the invisible resizing of iOS's keyboard).

- **Model.** A key n-gram model per layout over the keys typed since the word began: EN over
  `a–z , . ? !` (order 6), KO over KO narrow's 37 jamo keys (order 6), with interpolated
  Witten-Bell smoothing (KO: backoff strength 4). Trained by `tools/keyprob/build.py`: EN on bada's
  corpora; KO on text as people type it on a phone (reviews, chat, casual web lines: 80%) and
  bada's mostly formal word counts (20%) (`tools/keyprob/README.md`, `data/LICENSE-corpora.txt`);
  built into the engine (`data/{en,ko}-keys.bin`).
- **Bias.** After every key the engine gives each modelled key `bias = ln P(key) − ln P(likeliest
  key)`, clamped to [−4, 0]. Other keys (digits, the MO key, KO's `, . ?`, mode and function keys)
  have none.
- **Hit.** The shell finds the key as before (§1). If that key has a bias, the touch goes instead
  to the biased key with the best `−(dx/w)² − (dy/h)² + β·bias`, where dx, dy are from the key's
  centre and w, h the key pitch. **β = 0.15**: a border moves at most 0.3 of a key, so a touch
  within 0.2 of a key's centre always gets that key.
- **The word so far** grows with each modelled key, loses one on Backspace (in KO only while a
  syllable is being composed), and is cleared by any other key, a mode switch, a candidate, a
  caret drag or a flush.
- **JA narrow** has no biases: its flicks already give every kana a big key.
- **No dead zone.** Two neighbours about equally likely keep a border near the middle because
  the shift is proportional to the log ratio; a dead zone on top of that, tried, lowered accuracy on
  near-tie neighbours as well as overall (`tools/keyprob/README.md`).
- `engine/examples/touch_eval.rs` (`tools/keyprob/touch_eval.sh`) simulates touches scattered
  around the intended key (σ = 2 mm over a 6.8 × 7.5 mm key) on held-out text. EN (f57c003's
  simulation, σ = 0.3 key, held-out words): key errors fall from 13.9% to 7.1%. KO, on held-out casual text:
  from 13.7% to 7.7% (the first, formal-text model: 8.8%); where the intended key has a neighbour
  about as likely, from 13.7% to 8.9% (formal model: 10.0%).

---

## 2. Screen class: narrow and wide

The layout depends on the **keyboard's width in dp**, not on orientation alone:

- **Wide** if the keyboard is at least `wideThresholdDp` wide (default **600 dp**). This covers
  landscape phones, an unfolded Galaxy Fold and tablets.
- **Narrow** otherwise: portrait phones and the Fold's cover screen.
- The class is checked again on `onConfigurationChanged` and `onStartInputView`. While a
  composition is in progress, a change waits until the next commit, so the layout never jumps
  mid-syllable.
- Settings: the threshold, plus a per-mode override (auto, always narrow, always wide).

| Mode | Narrow | Wide |
|---|---|---|
| EN | **EN narrow** (§3.2) | **EN wide** (§3.1) |
| KO | **KO narrow** (§4.2) | **KO wide = JIS Korean Mode A** (§4.1) |
| JA | **JA narrow = flick kana** (§4.4) | **JA wide = JIS kana** (§4.3) |

---

## 3. EN layouts

### 3.1 EN wide

```
[Copy][Paste][     Candidates 8u     ][  Backspace 3u  ]
 1  2  3  4  5  6  7  8  9  0  -  ^
 q  w  e  r  t  y  u  i  o  p  @  [
 a  s  d  f  g  h  j  k  l  ;  :  ]
 ⇪  z  x  c  v  b  n  m  ,  .  /  \
[S][A][a][  Space 4u  ][한][ひ][カ][  Enter 3u  ]
```

- This is the JIS key set without the `¥` key. **Every key row has 12 keys**, so the key area is a
  straight 12 × 4 ortho grid (each key 13/12 ≈ 1.08u). The em dash (U+2014) is on symbol page 2 (§5).
- **⇪ (Caps), one grid key, left of Z.** A wide up-arrow icon. It **toggles between A and a**, the same state
  as the bottom-row A and a keys. It's highlighted while A is active.
- In A, the letter keys type capitals. The symbol and digit keys don't change.
- No one-shot Shift in EN. Case is only A or a. **[decide]** Automatic capitals at the start of a
  sentence? Off by default.

### 3.2 EN narrow

A **10 × 4 straight grid** (each key 1.3u), digits on top.

**a (lowercase)**

```
[Copy][Paste][     Candidates 8u     ][  Backspace 3u  ]
 1   2  3  4  5  6  7  8  9  0
 q   w  e  r  t  y  u  i  o  p
 a   s  d  f  g  h  j  k  l  ?
 ABC z  x  c  v  b  n  m  ,  .
[S][A][a][  Space 4u  ][한][ひ][カ][  Enter 3u  ]
```

**A (uppercase)**

```
 1   2  3  4  5  6  7  8  9  0
 Q   W  E  R  T  Y  U  I  O  P
 A   S  D  F  G  H  J  K  L  !
 abc Z  X  C  V  B  N  M  ,  .
```

- Case is latched with the bottom-row **A** and **a** keys.
- **ABC / abc is MO (momentary layer, as in QMK):** while it's held the grid shows and types the
  other case (the a-row's `?` becomes `!` and back). A tap alone does nothing. It's highlighted
  while held.

---

## 4. KO and JA layouts

### 4.1 KO wide: JIS Korean Mode A

The full **JIS Korean Mode A** key map (`jis-korean/docs/spec.md` §3) on the same grid as EN wide:

```
 ㅃ ㅉ ㄸ ㄲ ㅆ ㅟ ㅝ ㅚ ㅢ ㅘ  !  (
 ㅂ ㅈ ㄷ ㄱ ㅅ ㅛ ㅕ ㅑ ㅐ ㅔ  '  [
 ㅁ ㄴ ㅇ ㄹ ㅎ ㅗ ㅓ ㅏ ㅣ  ~  :  ]
 ⇧  ㅋ ㅌ ㅊ ㅍ ㅠ ㅜ ㅡ  ,  .  ·  \
```

- **12 keys per row, like EN wide (§3.1).** Mode A's 13th number-row key (`—`, Shift `^`) is
  left out so the key area is a straight 12 × 4 grid. Both characters stay reachable on the symbol
  layer (§5). The engine is unchanged; the shell just never sends that key.
- **⇧ (Shift), one grid key, left of Z.** A one-shot modifier. Tap it once for the next key only, double-tap
  to lock (shown as locked). It sends `JK_MOD_SHIFT` with the next key.
  Mode A puts **digits on Shift** (⇧ then 1 gives 1), and `?` `)` `"` `「` `-` `;` `」` `_` there too.
- Keys are sent to the jis-korean engine as physical key ids (`JK_KEY_*`). The engine does
  composition, the implied ㅇ, backspace and commit. Nothing here changes what it does.
- **Shift+Z is not F10.** The engine treats Shift+Z as F10 (half-width letters), but uim never
  sends it: ⇧ then ㅋ types plain ㅋ (the shell sends `KEYZ` without Shift, and the one-shot ⇧ is
  used up). The literal letters are still one tap away, because the candidate bar's "English on
  the same keys" reading (§6) shows them. The engine itself is unchanged.
- **F6–F10 / Hanja.** There are no function-row keys. Hanja and the other readings show up in the
  candidate bar (§6) from the engine's predictor. **[decide]** Do we need a 한자 key?

### 4.2 KO narrow

A **10 × 4 straight grid** (each key 1.3u), tap only: one jamo per key.

```
[Copy][Paste][     Candidates 8u     ][  Backspace 3u  ]
[ㅃ][ㅉ][ㄸ][ㄲ][ㅆ][ㅢ][ㅝ][ㅘ][ㅒ][ㅖ]
[ㅂ][ㅈ][ㄷ][ㄱ][ㅅ][ㅛ][ㅕ][ㅑ][ㅐ][ㅔ]
[ㅁ][ㄴ][ㅇ][ㄹ][ㅎ][ㅗ][ㅓ][ㅏ][ㅣ][ㅙ]
[ㅋ][ㅌ][ㅊ][ㅍ][ㅠ][ㅜ][ㅡ][ , ][ . ][ ? ]
[S][A][a][  Space 4u  ][한][ひ][カ][  Enter 3u  ]
```

The rows 2–4 follow 2-set (두벌식); the top row holds the tense consonants and the compound
vowels that don't come from two taps. ㅚ ㅟ ㅞ are typed as two vowels (ㅗ ㅣ, ㅜ ㅣ, ㅜ ㅔ).

#### Engine mapping

KO narrow is a **subset view of Mode A**: every key is sent to the same jis-korean engine as Mode
A physical keys, so there are no new composition rules.

| Output | Physical keys sent |
|---|---|
| ㅃ ㅉ ㄸ ㄲ ㅆ | `DIGIT1`–`DIGIT5` |
| ㅝ ㅢ ㅘ | `DIGIT7` `DIGIT9` `DIGIT0` |
| ㅂ ㅈ ㄷ ㄱ ㅅ | `KEYQ`–`KEYT` |
| ㅁ ㄴ ㅇ ㄹ ㅎ | `KEYA`–`KEYG` |
| ㅋ ㅌ ㅊ ㅍ | `KEYZ`–`KEYV` |
| ㅛ ㅕ ㅑ ㅐ ㅔ | `KEYY` `KEYU` `KEYI` `KEYO` `KEYP` |
| ㅒ ㅖ | Shift + `KEYO`, Shift + `KEYP` |
| ㅗ ㅓ ㅏ ㅣ | `KEYH` `KEYJ` `KEYK` `KEYL` |
| ㅠ ㅜ ㅡ | `KEYB` `KEYN` `KEYM` |
| ㅙ | `KEYH` then `KEYO` (ㅗ + ㅐ; Mode A has no ㅙ key) |
| , . ? | committed as text (flushes the syllable) |

- A vowel combines with the vowel before it (고 then ㅏ → 과), exactly as on KO wide.
- **Backspace follows the JIS Korean automaton** (`jis-korean/docs/spec.md` §4.3): the
  **unfinished** syllable loses its last jamo and recomposes (간 → 가 → ㄱ → empty), and a
  **finished** syllable is deleted as a whole block.

### 4.3 JA wide: JIS kana (JIS X 6002)

```
 ぬ ふ あ う え お や ゆ よ わ ほ へ ー
 た て い す か ん な に ら せ ゛ ゜  Hi
 ち と し は き く ま の り れ け む  Ka
 ⇧  っ つ さ そ ひ こ み も ね る め ろ
```

- **13 keys in every row**, so the key area is a straight 13 × 4 grid (each key 1u). The three
  keys that make it square are Hi, Ka and っ.
- **Hi, end of the た row, and Ka, end of the ち row,** are the script keys, like ⇪ in EN wide
  (§3.1). **They do exactly what the bottom row's ひ and カ do** (§1.1): Hi switches to hiragana
  and Ka to katakana, without flushing. The active one is highlighted. They don't convert the
  segment the way F6 and F7 do in PC IMEs; the candidate bar offers both scripts instead (§6).
- **っ, between ⇧ and つ.** Types っ with one tap. ⇧ then つ (JIS Shift+Z) still types っ too.

- **⇧ (Shift), 1u, left of っ.** One-shot or locked, as in §4.1. Shifted keys (standard JIS kana):
  ぁ(3) ぃ(E) ぅ(4) ぇ(5) ぉ(6) ゃ(7) ゅ(8) ょ(9) を(0) っ(Z) 「([) 」(]) 、(,) 。(.) ・(/).
- **゛ and ゜** apply to the kana before them in the composition (か゛→が, は゜→ぱ, う゛→ゔ). After a kana
  they can't apply to, they're inserted as is.
- **Kana and katakana.** The kana keys type the active script (ひ or カ, §1.1), which then goes to
  conversion (§6).

### 4.4 JA narrow: flick kana

A **5 × 4 straight grid, every key the same width** (13/5 = 2.6u, about 80 dp on a 400 dp
phone). Flicks work as in §4.2 (touch-down picks the key, threshold, no diagonals) and follow
**Gboard's 12-key convention**: **C a, W i, N u, E e, S o**.

```
[Copy][Paste][     Candidates 8u     ][  Backspace 3u  ]
[あ][か][さ][ぁ][、]
[た][な][は][っ][。]
[ま][や][ら][ゃ][「」]
[゛][わ][゜][ゎ][・]
[S][A][a][  Space 4u  ][한][ひ][カ][  Enter 3u  ]
```

- **Columns 1–3 are Gboard's block** in Gboard's positions: あかさ / たなは / まやら, with わ
  under や. ゛ and ゜ flank わ, where Gboard has its 小゛゜ key and its punctuation key.
- **Column 4 is small kana**, each in the row of its full-size kana.
- **Column 5 is punctuation**, always the rightmost column.

| Key | C | W | N | E | S |
|---|---|---|---|---|---|
| あ か さ た な は ま ら | *-a* | *-i* | *-u* | *-e* | *-o* |
| や | や | （ | ゆ | ） | よ |
| わ | わ | を | ん | ー | — |
| ぁ (小) | ぁ | ぃ | ぅ | ぇ | ぉ |
| っ (小) | っ | — | — | — | — |
| ゃ (小) | ゃ | — | ゅ | — | ょ |
| ゎ (小) | ゎ | — | — | — | — |
| ゛ | ゛ | — | — | — | — |
| ゜ | ゜ | — | — | — | — |
| 、 | 、 | ！ | — | ？ | — |
| 。 | 。 | ！ | — | ？ | — |
| 「」 | `"` | 「 | 『 | 」 | 』 |
| ・ | ・ | caret | — | caret | — |

- **や and わ** keep Gboard's extras: （ ） on や W/E, and を W, ん N, ー E on わ.
- **゛ and ゜** apply to the kana before them, as on JA wide (§4.3): か゛→が, は゜→ぱ, う゛→ゔ.
  So all 21 dakuten and 5 handakuten kana come from two keys.
- **、 and 。** both flick **W for ！ and E for ？**, so either key gives the sentence enders.
- **「」** taps `"`. W and E are 「 」, and N and S are the doubled 『 』. **[decide]** ASCII `"`
  (U+0022) or full-width ＂ (U+FF02)?
- **・** taps ・. A **horizontal drag moves the caret** instead of typing: one character per step,
  for as long as the finger stays down. It flushes the composition first. **[decide]** The step
  size (default: half the flick threshold per character).
- **Coverage:** all 46 basic kana, all 10 small kana, the 26 voiced kana via ゛ ゜, and ー.
- ⇧, Hi and Ka aren't on this layout. Small kana have their own keys, so ⇧ isn't needed, and the
  script is chosen with the bottom row's ひ and カ (§1.1), whose legends and outputs switch the
  kana keys between hiragana and katakana.

---

## 5. Symbol layer (S)

**One layer for every mode and both screen classes.** It's a **10 × 4** grid (each key 1.3u)
with the **digits on the top row**. The top bar and the bottom row are unchanged.

**JIS conventions.** Symbols follow the JIS keyboard, not US ANSI: the shifted digits are
`! " # $ % & ' ( )` (not `! @ # $`), and the other symbols come in JIS key order, each
unshifted symbol next to its Shift partner (`^ ~`, `[ {`, `] }`, `; +`, `: *`, `/ ?`, `\ _`
and so on).

```
[Copy][Paste][     Candidates 8u     ][  Backspace 3u  ]
 1  2  3  4  5  6  7  8  9  0
 !  "  #  $  %  &  '  (  )  =
 -  ^  ~  |  @  `  [  {  ]  }
 ;  +  :  *  ,  .  /  ?  \  _
[S][A][a][  Space 4u  ][한][ひ][カ][  Enter 3u  ]
```

- **Row 2** is JIS Shift+1 to Shift+9, then `=` (JIS Shift+−, since JIS Shift+0 types nothing).
- **Rows 3–4** are the remaining JIS symbol keys in order. Only `< >` (Shift+, and Shift+.) don't
  fit, so they go to page 2.
- **Rows 2–4 are a proposal [decide].** "10 × 4, digits on top, JIS conventions" is decided.
- **Page 2 [decide]:** `< > — …` and the CJK punctuation `、 。 ・ 「 」 『 』 【 】 ※ 〜 ￥`, under
  the same digit row. Reached by tapping S again on page 1. A third tap closes the layer.
- Tap S to open it. Any mode key (E, A, a, 한, ひ, カ) also leaves the layer. A symbol tap doesn't leave it.
- In KO and JA, the composition is committed first, then the symbol is inserted.

---

## 6. Candidate bar

| Mode | Source | Content |
|---|---|---|
| KO (both classes) | jis-korean predictor (full build, `learned.bin`) | Its up to 4 readings: the Korean as composed, English on the same keys, finals-kept, Hanja, particles (jis-korean spec §10.2) |
| EN | uim word list plus a user dictionary on the device | Up to 4 completions of the current word |
| JA | Kana-kanji converter (§8 M6): a Viterbi search over Mozc's open dictionary (`data/kanji.bin`, built by `tools/kanji/build_kanji.py`, ported from jis-moonshot) | Conversions of the whole composition, cheapest first, then the other script in the last slot. The kana as typed isn't listed (it's the preedit, and Space commits it). In カ, all-katakana conversions come first and hiragana is last; in ひ, katakana is last. Space moves to the next candidate (IME convention) **[decide]**; for now Space commits the kana as typed |

- The first candidate is never committed automatically. Space commits what you typed, and a candidate only goes in
  when you tap it. (The JA Space-to-convert behavior is a deliberate exception and needs a decision.)
- If there are more than 4 candidates, a `▾` at the right end of the bar opens a full candidate
  sheet over the key area.
- Learning from picks is opt-in, stays on the device and can be reset (jis-korean §10.11
  learning in KO).

---

## 7. Architecture (Android)

The repo follows the pattern of `flick-korean` and `jis-korean`: a Rust engine with one C ABI and thin shells.

```
uim-mobile/
  engine/                 Rust crate `uim-engine`, C ABI `uim_*` (include/uim.h, src/ffi.rs)
    deps: jis-korean-engine (path ../jis-korean/engine for development, pinned git rev for CI)
    src/mode.rs           Mode state machine: EN-a / EN-A / KO / JA-ひ / JA-カ / S, flush on switch (not ひ ↔ カ)
    src/latin.rs          EN: direct commit, word completion
    src/kana.rs           JA: kana composition, ゛ ゜, small kana
    src/convert/          JA kana-kanji converter (M6)
    src/layout.rs         Layout data → key ids, labels, flick outputs, slot geometry (in u), reserved slots
    tests/header.rs       Fails if include/uim.h and src/ffi.rs drift
  android/
    app/src/main/cpp/uim_jni.c       JNI over the C ABI
    app/src/main/java/me/sjun/uim/
      UimInputService.kt   InputMethodService: composing text, commits, editor actions
      KeyboardView.kt      Custom Canvas View (not Compose: input latency and IME lifecycle)
      Geometry.kt          Grid → rectangles; `hit()` is the only place a touch becomes a key
                           (and, in JA narrow, a key plus a flick direction or a caret drag)
      ScreenClass.kt       Narrow or wide decision with hysteresis (§2)
      SettingsActivity.kt  Compose UI: enable IME, threshold, row height, bottom row (§1.2), haptics, learning
  web/                    (later) wasm playground with the same engine
```

- **Engine API:** event in, actions out. A flick is part of the key id (key + direction from the
  layout data), so the shell never decides what a flick types.
  `uim_key(engine, key_id, mods) → { commit, preedit,
  candidates[], action }`. No callbacks and no global state. One engine per input context.
  The engine must never panic.
- **KO delegates fully** to `jis-korean-engine`. uim never re-implements Hangul composition.
- **Toolchain** (same as flick-korean): JDK 21, compileSdk/targetSdk 36, minSdk 29,
  NDK 30.0.16248370, CMake 4.1.2. The engine is built as a staticlib per ABI (`aarch64`, `armv7`,
  `x86_64`) by a Gradle task that runs `cargo rustc --crate-type staticlib`.
- **Package:** `me.sjun.uim`. The app is named "uim".
- **Size budget:** under 25 MB APK, covering jis-korean predict data (~3 MB), hanja (~4 MB) and the JA dictionary
  (to be measured in M6).

---

## 8. Build plan (Android)

Each milestone ends on a device (the user's phone and a Galaxy Fold, or an emulator with the Fold profile).

| # | Milestone | Scope | Done when |
|---|---|---|---|
| **M0** | Skeleton | Repo, Gradle with the Rust build, JNI, an IME that shows up in system settings. `KeyboardView` draws the 13u × 6-row grid from layout data. Top bar and bottom row: Copy, Paste, Backspace (with repeat), Space, Enter (editor actions). | Space, Enter and Backspace work in any app. Copy and Paste work. |
| **M1** | EN and symbols | EN wide (§3.1) and EN narrow (§3.2), basic narrow/wide switching by width (§2), A/a/⇪ case state, the other-case keys in narrow, page 1 of the symbol layer (§5, so digits work on narrow), mode-key highlighting, haptics. Hit-testing with no dead zones (§1). | Can type an English paragraph with digits on both a phone and an unfolded Fold. Unit tests for case state, plus screenshot tests of both layouts and the symbol layer. |
| **M2** | KO wide | Link jis-korean-engine. Mode A layout (§4.1), ⇧ one-shot or lock, preedit as composing text, flush on mode switch, focus loss and app switch. | jis-korean's own engine tests pass via `uim-engine`. Typing on the Fold inner screen matches JIS Korean on a Mac. |
| **M3** | KO narrow | The §4.2 10 × 4 layout and its Mode A mapping, including ㅙ as a key pair. Screen-class hysteresis (no switch mid-composition, §2) and settings overrides. | Can type a Korean paragraph with every vowel. Folding and unfolding swaps narrow and wide without losing text. |
| **M4** | KO candidates | jis-korean predictor (full) in the candidate bar, the `▾` sheet, opt-in learning. | The 4 readings match jis-korean on the same keys. |
| **M5** | JA kana | JIS kana layout (§4.3), ⇧ small kana, ゛ ゜, hiragana commit (no conversion yet). JA narrow flick layout (§4.4), including ・ caret drag. | Can type a kana sentence on both a phone and an unfolded Fold. |
| **M6** | JA conversion | **Built (2026-11-02):** option (b), jis-moonshot's converter and data (70% exact sentences on Mozc's evaluation set, 5.6 MB compressed in the APK, about 0.1 ms per keystroke). Whole-composition conversion only; segment editing is still to do. **Spike first (1–2 days):** (a) Mozc via NDK vs (b) a small Rust Viterbi converter over Mozc's OSS dictionary data. Check license, size and quality for each. Default pick: (b), so everything stays in one Rust engine and can target wasm. Then: segment conversion, candidates, Space to convert **[decide]**. | Common sentences convert correctly. Size is within budget. |
| **M7** | Symbols page 2 and EN prediction | Symbol page 2 and the final rows 2–4 (§5) once decided. EN completions and a user dictionary. | |
| **M8** | Accuracy work | **Fit to your hand:** opt-in calibration (type a fixed text, measure the average touch offset per row and key, apply it as a fixed shift, so taps stay deterministic). Opt-in local touch log for tuning. Measure WPM, error rate and backspace rate against Gboard. | Fewer errors than the Gboard baseline on the same phone, by the user's own measurement. |
| **M9** | Daily use | Run it as the daily keyboard for 2 weeks. Fix what turns up. Settings polish, light and dark themes. | |

M3 depends on M2, and M6 on M5. M5 can start alongside M3 and M4 if needed.

**Tests:** `cargo test` on the engine (composition, mode switching, kana ゛ ゜, the C ABI header check);
JVM unit tests for `Geometry.hit()` and `ScreenClass`; screenshot tests (Roborazzi) for every layout
in both screen classes; on-device instrumented tests for composing text and editor actions.

---

## 9. Open questions

1. **JA narrow** (§4.4): the 「」 tap character and the caret-drag step.
2. *(Dropped in v0.16: KO narrow no longer flicks.)*
3. **EN narrow's MO key** (§3.2): whether a tap should also latch the other case.
4. Grid filling: stretch or JIS stagger (§1).
5. Copy with no selection (§1.1).
6. A 한자 key in KO wide (§4.1)?
7. JA: Space to convert or Space to commit.
8. Symbol layer rows 2–4 and page 2 (§5).
9. Automatic capitals in EN (§3.1, §3.2).
10. *(Dropped in v0.16: EN predictive removed.)*
11. iOS / iPhone: out of scope for now. The engine's C ABI keeps that door open (XCFramework, as
   flick-korean plans).
12. **Cycle bottom rows** (§1.2): reaching symbol page 2.
