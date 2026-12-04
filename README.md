# uim-mobile

**uim** (Universal Input Method) is a touch keyboard for **English, Korean and Japanese** in one
IME. Android first.

The design goal: on a phone the keys are too small to hit reliably, so uim gets bigger targets by
**removing keys, not by predicting**: every key types what it shows. Japanese conversions are
offered on a candidate bar for you to pick; they never rewrite what you typed. The full design is in [SPEC.md](SPEC.md).

## Layouts

Each language has a **narrow** layout (portrait phones, a foldable's cover screen) and a **wide**
one (from 600 dp: landscape, an unfolded foldable, tablets).

| | Narrow | Wide |
|---|---|---|
| English | 10 × 4: digits, QWERTY, and a hold-for-other-case (MO) key | QWERTY |
| Korean | 10 × 4, one jamo per key (2-set rows plus tense consonants and compound vowels) | JIS Korean (Mode A) |
| Japanese | 5 × 4 **flick kana** (Gboard's convention) | JIS kana |

Shared on every layout: a top bar (Copy, Paste, candidate bar, Backspace), a symbol layer, and a
bottom row of mode keys. The bottom row is a setting, with idempotent and cycle variants
(SPEC §1.2).

**Touch biases.** On the narrow English and Korean layouts, a key n-gram model gives the likely
next keys a larger touch area (SPEC §1.3); the Korean one is trained mostly on casual text (reviews,
chat), as people type on a phone. In simulation this halves key errors in English and cuts them by
over 40% in casual Korean ([tools/keyprob](tools/keyprob/README.md)).

**Japanese conversion.** The candidate bar offers kanji conversions of the composition, from a
Viterbi converter over [Mozc](https://github.com/google/mozc)'s open dictionary.

## Repository

| Path | What |
|---|---|
| `engine/` | The Rust engine: modes, layouts, composition, kana-kanji conversion. C ABI in `include/uim.h`. All behavior lives here. |
| `android/` | The Android shell: draws what the engine describes and sends back (row, key, direction). See [android/README.md](android/README.md). |
| `tools/` | Data builders: the kanji converter (`kanji/`) and the key models (`keyprob/`, from `../bada` and casual Korean corpora). |
| `layouts.html` | Interactive layout drafts. |

Korean composition comes from [jis-korean](https://github.com/team-mirae/jis-korean), which must
be checked out next to this repo (`../jis-korean`).

## Build

```sh
git clone https://github.com/team-mirae/jis-korean
git clone https://github.com/team-mirae/uim-mobile
cd uim-mobile/engine && cargo test       # engine tests, including conversion accuracy
cd ../android && ./gradlew installDebug  # onto a connected device
```

The Android build needs JDK 21, the Android SDK (platform 36, NDK 30.0.16248370, CMake 4.1.2) and
the Rust Android targets; details in [android/README.md](android/README.md).
`engine/.cargo/config.toml` points at the NDK's linkers under one machine's home directory: change
those paths to your NDK.

## Data and licences

The code is MIT-licensed (see [LICENSE](LICENSE)). The data in `engine/data` has its own terms:

| File | Source | Terms |
|---|---|---|
| `kanji.bin` | Mozc's open dictionary (IPAdic, Okinawa dictionary, Google's additions), rebuilt by `tools/kanji/build_kanji.py` | [LICENSE-mozc.txt](engine/data/LICENSE-mozc.txt) |
| `en-keys.bin`, `ko-keys.bin` | Key n-gram counts: EN from bada's corpora (Leipzig, Tatoeba, 17 U.S.C.); KO from casual Korean (NSMC, Chatbot_data, Question_pair, Tatoeba, MASSIVE, FineWeb-2's casual lines) and bada's Korean word counts. Built by `tools/keyprob/build.py` | [LICENSE-corpora.txt](engine/data/LICENSE-corpora.txt) |

## Status

A working draft. Open questions and the build plan are in
SPEC.md §8–§9.
