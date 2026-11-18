"""Give each JKYB-Parakeet row the frequency rank of its headword.

usage: python3 -I row_ranks.py content.db aligned.jsonl out.jsonl

The headword is the dictionary word around the tagged kanji, from align.py. Its rank is
the rank of that word in the written form of the sentence (written_form_frequency). When the
alignment leaves several words, the row takes the best rank among them. A row with no ranked
form has rank null.
"""
import json, sqlite3, sys

db, aligned, out = sys.argv[1:4]
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
rank = {}                                    # (word_id, text) -> rank
for w, t, r in con.execute("select wf.word_id, wf.text, f.rank from written_form wf "
                           "join written_form_frequency f on f.written_form_id = wf.id"):
    rank[(w, t)] = r
best_of_word = {}
for (w, t), r in rank.items():
    best_of_word[w] = min(r, best_of_word.get(w, r))

with open(out, "w") as o:
    for line in open(aligned):
        a = json.loads(line)
        words = {w for w, _ in (a.get("gold") or a.get("candidates") or [])}
        rs = [(rank[(w, f)], f) for w in words for f in a.get("forms", []) if (w, f) in rank]
        how = "form"
        if not rs:
            rs = [(best_of_word[w], a.get("surface")) for w in words if w in best_of_word]
            how = "word"
        r, head = min(rs) if rs else (None, (a.get("forms") or [a.get("surface")])[-1])
        o.write(json.dumps({"key": a["key"], "headword": head, "rank": r,
                            "how": how if r else None}, ensure_ascii=False) + "\n")
