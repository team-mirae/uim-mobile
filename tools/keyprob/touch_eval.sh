#!/bin/sh
# Touch-bias evaluation for KO narrow (SPEC §1.3; engine/examples/touch_eval.rs): key accuracy with
# no bias, the previous KO model (commit f57c003, trained on bada's mostly formal word counts) and
# the shipped one, on held-out casual text, held-out casual text from a source the model never saw
# (Twitter), and held-out formal words.
#
#     sh tools/keyprob/touch_eval.sh [touch_eval options, e.g. --sweep or --mm 2]
#
# Needs tools/keyprob/cache/ko-casual-test.tsv and ko-test.tsv: casual.py, then build.py ko
# (README.md). Deterministic: the same files give the same table.
set -e
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
CACHE=$ROOT/tools/keyprob/cache
[ -f "$CACHE/ko-casual-test.tsv" ] || { echo "no $CACHE/ko-casual-test.tsv: run casual.py and build.py ko (README.md)"; exit 1; }
[ -f "$CACHE/ko-keys-f57c003.bin" ] || git -C "$ROOT" show f57c003:engine/data/ko-keys.bin > "$CACHE/ko-keys-f57c003.bin"
cd "$ROOT/engine"
cargo build --release --quiet --example touch_eval
EVAL=$ROOT/engine/target/release/examples/touch_eval
MODELS="old=$CACHE/ko-keys-f57c003.bin new=$ROOT/engine/data/ko-keys.bin"
echo "== casual, held out (1 in 10 of each source's texts)"
$EVAL ko "$CACHE/ko-casual-test.tsv" $MODELS --split test "$@"
echo "== casual, unseen source (Korean sarcasm tweets)"
$EVAL ko "$CACHE/ko-casual-test.tsv" $MODELS --split unseen "$@"
echo "== formal, held-out words of ko-words.tsv (by count; the 20000 most frequent)"
$EVAL ko "$CACHE/ko-test.tsv" $MODELS --head 20000 "$@"
