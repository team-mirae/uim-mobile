"""Builds engine/data/{en,ko}-keys.bin: key n-gram models over the EN narrow and KO narrow keys
(SPEC §1.3), which the engine uses to give likely next keys a larger touch area.

Reads bada's corpora, read only (BADA, default ../../bada from the repo root):
- English: tools/keymodel/cache/lists.tsv (Leipzig, Tatoeba, 17 U.S.C., bada's en-words list), the
  `word` rows as letter runs and the `token` rows for , . ? ! after a word.
- Korean: engine/data/ko-words.tsv (word counts), typed on KO narrow's keys.
Terms: engine/data/LICENSE-corpora.txt. One word in HELD (by CRC) is held out to tools/keyprob/cache.

    python3 -I tools/keyprob/build.py
"""
import collections, os, re, struct, sys, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BADA = os.path.abspath(os.environ.get("BADA", os.path.join(ROOT, "..", "bada")))
OUT = os.path.join(ROOT, "engine", "data")
CACHE = os.path.join(ROOT, "tools", "keyprob", "cache")
HELD = 20

# Must match engine/src/keyprob.rs.
EN_KEYS = "abcdefghijklmnopqrstuvwxyz,.?!"
KO_KEYS = "ㅃㅉㄸㄲㅆㅢㅝㅘㅒㅖㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅙㅋㅌㅊㅍㅠㅜㅡ"

ORDER = {"en": 6, "ko": 5}
# Contexts seen less than this share of all key events are dropped (size).
MIN_SHARE = {"en": 2e-7, "ko": 2e-7}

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


def ko_runs():
    path = os.path.join(BADA, "engine", "data", "ko-words.tsv")
    for line in open(path, encoding="utf-8"):
        if line.startswith("#") or "\t" not in line:
            continue
        w, n = line.rstrip("\n").split("\t")
        for r in ko_keys(w):
            yield r, int(n), held(w), True


def build(lang, runs, nsym):
    order = ORDER[lang]
    end = nsym  # BOS in a context, END as a next key
    counts = collections.defaultdict(lambda: collections.defaultdict(int))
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
    floor = MIN_SHARE[lang] * total
    scale = max(1, total // (1 << 30) + 1)
    kept = {c: d for c, d in counts.items() if len(c) == 0 or sum(d.values()) >= floor}
    # Keep only contexts whose shorter suffix is kept (backoff chain intact).
    kept = {c: d for c, d in kept.items() if all(c[j:] in kept for j in range(1, len(c)))}
    ctxs = sorted(kept)
    recs = []
    for c in ctxs:
        d = {s: max(1, v // scale) for s, v in kept[c].items()}
        r = bytes([len(c)]) + bytes(c) + struct.pack("<IB", sum(d.values()), len(d))
        r += b"".join(struct.pack("<BI", s, v) for s, v in sorted(d.items()))
        recs.append(r)
    head = b"UIMK1" + bytes([order, nsym]) + struct.pack("<I", len(recs))
    offs, pos = [], len(head) + 4 * len(recs)
    for r in recs:
        offs.append(pos)
        pos += len(r)
    data = head + b"".join(struct.pack("<I", o) for o in offs) + b"".join(recs)
    path = os.path.join(OUT, f"{lang}-keys.bin")
    open(path, "wb").write(data)
    os.makedirs(CACHE, exist_ok=True)
    keys = EN_KEYS if lang == "en" else KO_KEYS
    with open(os.path.join(CACHE, f"{lang}-test.tsv"), "w", encoding="utf-8") as f:
        for k, n in test.most_common():
            f.write("".join(keys[i] for i in k) + f"\t{n}\n")
    print(f"{lang}: {len(counts)} contexts, kept {len(recs)}, {len(data) / 1e6:.2f} MB, {len(test)} held-out words")


if __name__ == "__main__":
    langs = sys.argv[1:] or ["en", "ko"]
    if "en" in langs:
        build("en", en_runs(), len(EN_KEYS))
    if "ko" in langs:
        build("ko", ko_runs(), len(KO_KEYS))
