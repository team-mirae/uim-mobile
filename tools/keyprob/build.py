"""Builds engine/data/{en,ko}-keys.bin: key n-gram models over the EN narrow and KO narrow keys
(SPEC §1.3), which the engine uses to give likely next keys a larger touch area.

Reads bada's corpora, read only (BADA, default ../../bada from the repo root):
- English: tools/keymodel/cache/lists.tsv (Leipzig, Tatoeba, 17 U.S.C., bada's en-words list), the
  `word` rows as letter runs and the `token` rows for , . ? ! after a word.
- Korean, typed on KO narrow's keys, from a mix weighted toward casual text (README.md):
- tools/keyprob/cache/ko-casual.tsv (casual.py): reviews, chat, questions, casual web lines; its
  `train` texts, one count per word as written (spacing and all);
- bada's engine/data/ko-words.tsv (word counts, mostly formal), scaled to KO_FORMAL of all key
  events, for the words casual text is too small to cover.
Terms: engine/data/LICENSE-corpora.txt. Held out to tools/keyprob/cache: one EN word in HELD (by
CRC); KO's casual `test` and `unseen` texts (ko-casual-test.tsv, typed by touch_eval.sh) and one
ko-words word in HELD (ko-test.tsv, the formal check).

    python3 -I tools/keyprob/build.py [en] [ko]
    KO_DEV=1 python3 -I tools/keyprob/build.py ko   # also holds out casual `dev` texts, for tuning
"""
import collections, os, re, struct, sys, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BADA = os.path.abspath(os.environ.get("BADA", os.path.join(ROOT, "..", "bada")))
OUT = os.environ.get("KEYPROB_OUT", os.path.join(ROOT, "engine", "data"))
CACHE = os.path.join(ROOT, "tools", "keyprob", "cache")
# Where the held-out files go (tuning runs in parallel give each its own).
TESTS = os.environ.get("KEYPROB_TESTS", CACHE)
HELD = 20

# Must match engine/src/keyprob.rs.
EN_KEYS = "abcdefghijklmnopqrstuvwxyz,.?!"
KO_KEYS = "ㅃㅉㄸㄲㅆㅢㅝㅘㅒㅖㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅙㅋㅌㅊㅍㅠㅜㅡ"

# KO's settings were chosen on the casual `dev` texts (README.md); the KO_* variables override them.
ORDER = {"en": 6, "ko": int(os.environ.get("KO_ORDER", 6))}
# Contexts seen less than this share of all key events are dropped (size).
MIN_SHARE = {"en": 2e-7, "ko": float(os.environ.get("KO_MIN_SHARE", 1e-6))}
# Backoff strength (Witten-Bell's weight on the shorter context, 1 = plain), in the file header.
BACKOFF = {"en": 1.0, "ko": float(os.environ.get("KO_BACKOFF", 4.0))}
# KO: the share of key events from ko-words.tsv (formal); the rest is casual.
KO_FORMAL = float(os.environ.get("KO_FORMAL", 0.2))
# KO: casual sources' weight per text (FineWeb-2's lines are casual by a heuristic: weighted down).
KO_WEIGHT = {"fineweb": 0.5}
KO_DEV = os.environ.get("KO_DEV") == "1"

CHO = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ"
JUNG = "ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ"
JONG = ["", "ㄱ", "ㄲ", "ㄱㅅ", "ㄴ", "ㄴㅈ", "ㄴㅎ", "ㄷ", "ㄹ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ",
        "ㅁ", "ㅂ", "ㅂㅅ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ"]
# Medials KO narrow has no key for: two keys.
SPLIT = {"ㅚ": "ㅗㅣ", "ㅟ": "ㅜㅣ", "ㅞ": "ㅜㅔ", "ㄳ": "ㄱㅅ", "ㄵ": "ㄴㅈ", "ㄶ": "ㄴㅎ", "ㄺ": "ㄹㄱ", "ㄻ": "ㄹㅁ",
         "ㄼ": "ㄹㅂ", "ㄽ": "ㄹㅅ", "ㄾ": "ㄹㅌ", "ㄿ": "ㄹㅍ", "ㅀ": "ㄹㅎ", "ㅄ": "ㅂㅅ"}


def ko_keys(word):
    """The KO narrow keys typing `word`, as runs (split where something isn't Hangul)."""
    runs, cur = [], []
    for ch in word:
        o = ord(ch)
        if 0xAC00 <= o <= 0xD7A3:
            i = o - 0xAC00
            s = CHO[i // 588] + SPLIT.get(JUNG[i % 588 // 28], JUNG[i % 588 // 28]) + JONG[i % 28]
        elif ch in KO_KEYS or ch in SPLIT:
            s = SPLIT.get(ch, ch)
        else:
            s = None
        if s is None:
            if cur:
                runs.append(cur)
            cur = []
        else:
            cur.extend(KO_KEYS.index(c) for c in s)
    if cur:
        runs.append(cur)
    return runs


def held(text):
    return zlib.crc32(text.encode("utf-8")) % HELD == 0


def en_runs():
    """(keys, count, held) from lists.tsv."""
    word_re = re.compile(r"[a-z]+")
    punct_re = re.compile(r"^[^a-z]*([a-z]+)([,.?!])[\"')\]]*$")
    for line in open(os.path.join(BADA, "tools", "keymodel", "cache", "lists.tsv"), encoding="utf-8"):
        lang, _src, kind, split, text, count = line.rstrip("\n").split("\t")
        if lang != "en":
            continue
        n = int(count)
        t = text.lower()
        if kind == "word":
            for w in word_re.findall(t):
                yield [EN_KEYS.index(c) for c in w], n, split == "test", True
        elif kind == "token":
            m = punct_re.match(t)
            if m:
                # Only the punctuation after the word: its letters are counted as a `word`.
                yield [EN_KEYS.index(c) for c in m.group(1) + m.group(2)], n, split == "test", False


def dev(text):
    return zlib.crc32(text.encode("utf-8")) % 10 == 1


def ko_runs():
    """(keys, weight, held, whole): casual texts' words, then ko-words.tsv scaled to KO_FORMAL."""
    casual = os.path.join(CACHE, "ko-casual.tsv")
    if not os.path.exists(casual):
        sys.exit("tools/keyprob/cache/ko-casual.tsv: run casual.py first (README.md)")
    tests = {"test": [], "unseen": [], "dev": []}
    events = 0.0
    for line in open(casual, encoding="utf-8"):
        src, split, text = line.rstrip("\n").split("\t")
        if split == "train" and KO_DEV and dev(text):
            split = "dev"
        runs = ko_keys(text)
        if split != "train":
            tests[split].append((src, runs))
            continue
        w = KO_WEIGHT.get(src, 1.0)
        for r in runs:
            events += w * (len(r) + 1)
            yield r, w, False, True
    os.makedirs(TESTS, exist_ok=True)
    with open(os.path.join(TESTS, "ko-casual-test.tsv"), "w", encoding="utf-8") as f:
        for split in ("test", "unseen", "dev"):
            for src, runs in tests[split]:
                if runs:
                    f.write(f"{split}\t{src}\t" + " ".join("".join(KO_KEYS[i] for i in r) for r in runs) + "\n")
    words = []
    path = os.path.join(BADA, "engine", "data", "ko-words.tsv")
    for line in open(path, encoding="utf-8"):
        if line.startswith("#") or "\t" not in line:
            continue
        w, n = line.rstrip("\n").split("\t")
        words.append((w, int(n)))
    formal = sum(n * (len(r) + 1) for w, n in words if not held(w) for r in ko_keys(w))
    scale = KO_FORMAL / (1 - KO_FORMAL) * events / formal if KO_FORMAL < 1 else 1.0
    print(f"ko: casual {events:.0f} key events, formal scaled by {scale:.2e}")
    for w, n in words:
        for r in ko_keys(w):
            yield r, (n if held(w) else n * scale), held(w), True


def build(lang, runs, nsym):
    order = ORDER[lang]
    end = nsym  # BOS in a context, END as a next key
    counts = collections.defaultdict(lambda: collections.defaultdict(float))
    test = collections.Counter()
    total = 0
    for keys, n, is_test, whole in runs:
        if is_test:
            if whole:
                test[tuple(keys)] += n
            continue
        seq = [end] + keys + [end]
        # A punctuation token adds only its last key (and the end after it).
        first = 1 if whole else len(seq) - 2
        for i in range(first, len(seq)):
            nxt = seq[i]
            for k in range(0, order):
                if i - k < 0:
                    break
                counts[tuple(seq[i - k:i])][nxt] += n
                if k > 0 and seq[i - k] == end:
                    break  # nothing before BOS
            total += n
    floor = max(1.0, MIN_SHARE[lang] * total)
    scale = max(1, int(total) // (1 << 30) + 1)
    kept = {c: d for c, d in counts.items() if len(c) == 0 or sum(d.values()) >= floor}
    # Keep only contexts whose shorter suffix is kept (backoff chain intact).
    kept = {c: d for c, d in kept.items() if all(c[j:] in kept for j in range(1, len(c)))}
    ctxs = sorted(kept)
    recs = []
    for c in ctxs:
        if lang == "en":  # as before: integer counts
            d = {s: max(1, int(v) // scale) for s, v in kept[c].items()}
        else:  # KO's counts are weighted: round, dropping what rounds to nothing
            d = {s: max(1, round(v / scale)) for s, v in kept[c].items() if v / scale >= 0.5 or len(c) == 0}
        if not d:
            continue
        r = bytes([len(c)]) + bytes(c) + struct.pack("<IB", sum(d.values()), len(d))
        r += b"".join(struct.pack("<BI", s, v) for s, v in sorted(d.items()))
        recs.append(r)
    head = (b"UIMK1" + bytes([order, nsym]) if lang == "en" else
            b"UIMK2" + bytes([order, nsym]) + struct.pack("<f", BACKOFF[lang])) + struct.pack("<I", len(recs))
    offs, pos = [], len(head) + 4 * len(recs)
    for r in recs:
        offs.append(pos)
        pos += len(r)
    data = head + b"".join(struct.pack("<I", o) for o in offs) + b"".join(recs)
    path = os.path.join(OUT, f"{lang}-keys.bin")
    open(path, "wb").write(data)
    os.makedirs(TESTS, exist_ok=True)
    keys = EN_KEYS if lang == "en" else KO_KEYS
    with open(os.path.join(TESTS, f"{lang}-test.tsv"), "w", encoding="utf-8") as f:
        for k, n in test.most_common():
            f.write("".join(keys[i] for i in k) + f"\t{round(n)}\n")
    print(f"{lang}: {len(counts)} contexts, kept {len(recs)}, {len(data) / 1e6:.2f} MB, {len(test)} held-out words")


if __name__ == "__main__":
    langs = sys.argv[1:] or ["en", "ko"]
    if "en" in langs:
        build("en", en_runs(), len(EN_KEYS))
    if "ko" in langs:
        build("ko", ko_runs(), len(KO_KEYS))
