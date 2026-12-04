"""Collects casual Korean text for the KO key model (SPEC §1.3) into tools/keyprob/cache/ko-casual.tsv
(source, split, text), which build.py counts and touch_eval.sh types.

Reads the downloads of fetch_ko_casual.sh from KO_CASUAL (a directory outside the repo; the data is
untrusted, so this only reads it as text and never runs anything from it). Sources and licences are
in README.md. Deterministic: a text is held out (split `test`) by CRC, one in 10; the Twitter
sarcasm corpus is held out whole (split `unseen`): casual text from a source the model never saw.

    python3 -I tools/keyprob/casual.py            # without FineWeb-2
    uv run --with pyarrow python -I tools/keyprob/casual.py   # with FineWeb-2's casual lines
"""
import csv, json, os, re, sys, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC = os.environ.get("KO_CASUAL", "")
CACHE = os.path.join(ROOT, "tools", "keyprob", "cache")
HELD = 10

SPACE = re.compile(r"\s+")


def clean(t):
    return SPACE.sub(" ", t).strip()


def split_of(text):
    return "test" if zlib.crc32(text.encode("utf-8")) % HELD == 0 else "train"


def nsmc(d):
    with open(os.path.join(d, "nsmc", "ratings.txt"), encoding="utf-8") as f:
        next(f)
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if len(parts) == 3:
                yield parts[1]


def chatbot(d):
    with open(os.path.join(d, "chatbot", "ChatbotData.csv"), encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            yield row["Q"]
            yield row["A"]


def qpair(d):
    for name in ("kor_pair_train.csv", "kor_Pair_test.csv"):
        with open(os.path.join(d, "qpair", name), encoding="utf-8-sig", newline="") as f:
            for row in csv.DictReader(f):
                yield row["question1"]
                yield row["question2"]


def tatoeba(d):
    with open(os.path.join(d, "tatoeba", "kor_sentences.tsv"), encoding="utf-8") as f:
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if len(parts) == 3:
                yield parts[2]


def massive(d):
    with open(os.path.join(d, "massive", "1.1", "data", "ko-KR.jsonl"), encoding="utf-8") as f:
        for line in f:
            yield json.loads(line)["utt"]


MENTION = re.compile(r"@\w+")
# The corpus is tokenised: "? ?", "다 ." Join punctuation back to the word before it.
PUNCT_GAP = re.compile(r" ([.,!?~^]+)")


def sarcasm(d):
    for name in ("train.csv", "test.csv"):
        with open(os.path.join(d, "sarcasm", name), encoding="utf-8", newline="") as f:
            for row in csv.DictReader(f):
                yield PUNCT_GAP.sub(r"\1", MENTION.sub("", row["tokens"]))


# FineWeb-2 is web text, mostly formal; keep only lines in a casual register: chat letters
# (ㅋㅋ ㅎㅎ ㅠㅠ), or a 해요체 / 반말 ending, and no 합쇼체.
CHAT = re.compile(r"[ㅋㅎ]{2}|[ㅠㅜ]{2}|ㄹㅇ|ㅇㅇ|ㅇㅋ")
FORMAL = re.compile(r"(습니다|습니까|십시오|됩니다|입니다|합니다|였다|이다)\b")
CASUAL_END = re.compile(
    r"(요|어|아|야|(?<![까페])지|냐|니|네|게|걸|래|하자|가자|보자|먹자|함|음|임|듯|셈|봐|해|줘|거든|잖아|더라|넹|궁|쥬|죠|까"
    r"|ㅋ|ㅎ|ㅠ|ㅜ)"
    r"[\s.!?~^;ㅋㅎㅠㅜ]*$"
)
SENT = re.compile(r"(?<=[.!?])\s+|\n+")


def fineweb(d):
    path = os.path.join(d, "fineweb", "kor_test.parquet")
    try:
        import pyarrow.parquet as pq
    except ImportError:
        print("fineweb: skipped (needs pyarrow)", file=sys.stderr)
        return
    for doc in pq.read_table(path, columns=["text"]).column("text").to_pylist():
        for s in SENT.split(doc):
            s = clean(s)
            if not 4 <= len(s) <= 160 or " " not in s or FORMAL.search(s):
                continue
            if CHAT.search(s) or CASUAL_END.search(s):
                yield s


SOURCES = [("nsmc", nsmc), ("chatbot", chatbot), ("qpair", qpair), ("tatoeba", tatoeba), ("massive", massive),
           ("fineweb", fineweb), ("sarcasm", sarcasm)]
UNSEEN = {"sarcasm"}


def main():
    if not SRC or not os.path.isdir(SRC):
        sys.exit("set KO_CASUAL to the directory fetch_ko_casual.sh downloaded into")
    os.makedirs(CACHE, exist_ok=True)
    seen = set()
    out = os.path.join(CACHE, "ko-casual.tsv")
    with open(out, "w", encoding="utf-8") as f:
        for name, read in SOURCES:
            n = 0
            for t in read(SRC):
                t = clean(t)
                if not t or (name, t) in seen:
                    continue
                seen.add((name, t))
                split = "unseen" if name in UNSEEN else split_of(t)
                f.write(f"{name}\t{split}\t{t}\n")
                n += 1
            print(f"{name}: {n} texts", file=sys.stderr)
    print(f"wrote {out}", file=sys.stderr)


if __name__ == "__main__":
    main()
