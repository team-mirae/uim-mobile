# keyprob

Builds `engine/data/{en,ko}-keys.bin`, the key n-gram models behind the touch biases (SPEC §1.3),
and measures them.

| File | What |
|---|---|
| `build.py` | Counts key n-grams and writes the models (`python3 -I tools/keyprob/build.py [en] [ko]`) |
| `fetch_ko_casual.sh` | Downloads the casual Korean corpora into a directory outside the repo |
| `casual.py` | Turns those downloads into `cache/ko-casual.tsv` (source, split, text) |
| `touch_eval.sh` | The KO touch evaluation (`engine/examples/touch_eval.rs`): no bias, the previous model, this one |

`cache/` is ignored by git: raw corpora and held-out text never go into the repo; only key
n-gram counts do.

## English

Unchanged since commit f57c003: order 6, Witten-Bell, from bada's `lists.tsv` (Leipzig, Tatoeba,
17 U.S.C.; see `engine/data/LICENSE-corpora.txt`). Rebuilding it needs a bada checkout with that
cache.

## Korean

The first KO model (f57c003) was counted from bada's `ko-words.tsv`, 552 M word tokens of mostly
formal text (news, petitions, papers, documentation, FineWeb-2 web text), each word typed alone.
Its likeliest words are 수, 것, 있다, 및, 있습니다, 그러나, 또한: it predicted the keys of written
prose, not of what people type on a phone.

The model now is trained on a mix **weighted toward casual text**: 80% of its key events come from
the casual corpora below (texts typed as written: spacing, ㅋㅋ, ㅠㅠ, 반말 and 해요체 endings), 20% from
`ko-words.tsv` scaled down, so words the casual corpora are too small to contain still get counts.

| Source | Register | Texts | Words | Licence | Use |
|---|---|---|---|---|---|
| [NSMC](https://github.com/e9t/nsmc) (Naver movie reviews, Lucy Park) | user reviews, very casual | 194,543 | 1.51 M | CC0 1.0 | train / test |
| [Chatbot_data](https://github.com/songys/Chatbot_data) (songys) | chat questions and answers | 19,436 | 72 k | MIT | train / test |
| [Question_pair](https://github.com/songys/Question_pair) (songys) | casual questions | 13,890 | 51 k | MIT | train / test |
| [Tatoeba](https://tatoeba.org) Korean sentences | everyday sentences | 15,970 | 70 k | CC BY 2.0 FR | train / test |
| [Amazon MASSIVE 1.1](https://github.com/alexa/massive) ko-KR | spoken commands to an assistant | 15,740 | 78 k | CC BY 4.0 | train / test |
| [FineWeb-2](https://huggingface.co/datasets/HuggingFaceFW/fineweb-2) kor_Hang, `test` shard: casual lines only | blogs, forums | 86,986 lines | 721 k | ODC-By 1.0 | train (weight ½) / test |
| [korean-sarcasm](https://github.com/SpellOnYou/korean-sarcasm) (`data/jiwon`) | tweets | 9,248 | 91 k | MIT | **evaluation only** (unseen source) |

FineWeb-2's lines are chosen by a heuristic in `casual.py` (chat letters, or a 해요체 / 반말 ending, and
no 합쇼체); it lets some formal and spam lines through, so its texts count half. One text in 10 of
each training source is held out (by CRC) for the test; another one in 10 was held out as `dev`
(`KO_DEV=1`) to choose the settings, then trained on. The sarcasm tweets are never trained on.

Settings, chosen on `dev` at a 2 mm touch spread (key accuracy %):

| Choice | Tried | Effect |
|---|---|---|
| Order | 4, 5, **6** | 4: −0.4; 6: +0.1 over 5 (and 0.1 bits/key less) |
| Pruning (`KO_MIN_SHARE`) | 2e-7, 5e-7, **1e-6** | order 6 at 1e-6: 4.8 MB, within 0.01 of 2e-7 (7.9 MB) |
| Backoff strength | 0.5, 1, 2, **4**, 8 | more weight on shorter contexts: +0.05 overall and on near-ties (sparse long contexts no longer swing a border); 8 starts to cost bits/key |
| Formal share (`KO_FORMAL`) | 0, 0.1, **0.2**, 0.4 | casual: within 0.04; formal held-out words: +0.16 from 0 to 0.2 |

Backoff strength is in the file (`UIMK2`): the shorter context's weight is backoff × the number of
distinct next keys (1 = plain Witten-Bell).

Note: bada's `ko-words.tsv` itself counted NSMC, Chatbot_data, Question_pair and korean-sarcasm
among its sources, so the formal 20% (and the whole old model) has seen those texts' words as word
counts. Its share is tiny (those corpora are under 0.5% of its 552 M tokens), and it is the same for
the old model.

### Rebuild

```sh
sh tools/keyprob/fetch_ko_casual.sh /some/dir/outside/the/repo
KO_CASUAL=/that/dir uv run --with pyarrow python -I tools/keyprob/casual.py   # pyarrow: FineWeb-2
BADA=../bada python3 -I tools/keyprob/build.py ko                             # about 1.5 minutes
sh tools/keyprob/touch_eval.sh                                                # about 1 minute
```

Without pyarrow, `casual.py` skips FineWeb-2 (the model then differs from the shipped one).

## Evaluation

`touch_eval.sh` types held-out text with every touch drawn from a Gaussian around the intended key's
centre (σ in mm, key pitch 6.8 × 7.5 mm), through the shell's biased hit. The engine's history is
what was read, so a miss changes the next biases too. Accuracy is per key, also on two subsets
defined by the test text's own next-key counts (so the same for every model):

- **near-tie**: the intended key has a physical neighbour about as likely next (both ≥ 5%, within a
  factor of 1.5): the case where a model's noise decides a border;
- **rare**: the intended key is under 2% likely: what a bias takes away.

`--sweep` tabulates β and the dead zone; `--floor` changes the bias floor.

The bias function is unchanged (β = 0.15, floor −4, no dead zone). A dead zone (a border moves
only once a neighbour is 0.25 to 1 nats likelier) lowered accuracy overall and on near-ties at
β = 0.15, in Korean and in English; at larger β it helps, but only by undoing part of a too-large β,
and never reaches β = 0.15 without one. It gives back some rare keys. A lower floor (2 or 3) did the
same. β = 0.15 is also what Bayes' rule gives for a calibrated model at this spread (2σ² ≈ 0.16). A key always
gets every touch within 0.2 of a key of its centre (`keyprob::tests::unlikely_keys_stay_hittable`).
