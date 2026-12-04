#!/bin/sh
# Downloads the casual Korean corpora of the KO key model (README.md) into DIR, which should be a
# new directory outside the repo: the downloads are untrusted data, read only as text by casual.py,
# and never committed.
#
#     sh tools/keyprob/fetch_ko_casual.sh DIR
set -e
D=${1:?usage: fetch_ko_casual.sh DIR}
mkdir -p "$D/nsmc" "$D/chatbot" "$D/qpair" "$D/sarcasm" "$D/tatoeba" "$D/massive" "$D/fineweb"
get() { curl -fsSL -o "$D/$1" "$2"; }
GH=https://raw.githubusercontent.com
get nsmc/ratings.txt $GH/e9t/nsmc/master/ratings.txt
get nsmc/README.md $GH/e9t/nsmc/master/README.md
get chatbot/ChatbotData.csv $GH/songys/Chatbot_data/master/ChatbotData.csv
get chatbot/LICENSE $GH/songys/Chatbot_data/master/LICENSE
get qpair/kor_pair_train.csv $GH/songys/Question_pair/master/kor_pair_train.csv
get qpair/kor_Pair_test.csv $GH/songys/Question_pair/master/kor_Pair_test.csv
get qpair/LICENSE $GH/songys/Question_pair/master/LICENSE
get sarcasm/train.csv $GH/SpellOnYou/korean-sarcasm/master/data/jiwon/train.csv
get sarcasm/test.csv $GH/SpellOnYou/korean-sarcasm/master/data/jiwon/test.csv
get sarcasm/LICENSE $GH/SpellOnYou/korean-sarcasm/master/LICENSE
get tatoeba/kor_sentences.tsv.bz2 https://downloads.tatoeba.org/exports/per_language/kor/kor_sentences.tsv.bz2
bunzip2 -f "$D/tatoeba/kor_sentences.tsv.bz2"
get massive/massive.tar.gz https://amazon-massive-nlu-dataset.s3.amazonaws.com/amazon-massive-dataset-1.1.tar.gz
tar -xzf "$D/massive/massive.tar.gz" -C "$D/massive" 1.1/data/ko-KR.jsonl 1.1/LICENSE
rm "$D/massive/massive.tar.gz"
get fineweb/kor_test.parquet https://huggingface.co/datasets/HuggingFaceFW/fineweb-2/resolve/main/data/kor_Hang/test/000_00000.parquet
echo "done: KO_CASUAL=$D python3 -I tools/keyprob/casual.py (README.md)"
