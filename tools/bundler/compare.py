"""Compares the links of a bundle with those of the old Tatoeba bundle, whose links people made
(the Japanese index of the Tanaka Corpus). A word of the index matches a link of the new bundle
that starts at the same character; the index spans words with their inflection (戻ります for 戻る),
so the end is not compared.

usage: python3 compare.py OLD.db NEW.db [--examples N]
"""
import collections
import random
import sqlite3
import sys

old_path, new_path = sys.argv[1:3]
examples = int(sys.argv[sys.argv.index("--examples") + 1]) if "--examples" in sys.argv else 0
old = sqlite3.connect(f"file:{old_path}?mode=ro", uri=True)
new = sqlite3.connect(f"file:{new_path}?mode=ro", uri=True)
ids = {i for (i,) in new.execute("select id from sentence")}
text = dict(new.execute("select id, text from sentence"))


def links(con):
    out = collections.defaultdict(dict)
    for sid, w, s, e in con.execute("select sentence_id, word_id, start, end from sentence_word "
                                    "where start is not null order by sentence_id, position"):
        if sid in ids:
            out[sid].setdefault(s, (w, e))         # the first link at a character: not a part
    return out


o, n = links(old), links(new)
c = collections.Counter()
ex = collections.defaultdict(list)
gloss = lambda w: (new.execute("select 1").fetchone() and None)
for sid in ids:
    for s, (w, e) in o.get(sid, {}).items():
        c["index words"] += 1
        hit = n.get(sid, {}).get(s)
        if hit is None:
            c["no new link at its start"] += 1
            ex["no new link"].append((text[sid], text[sid][s:e], w))
        elif hit[0] == w:
            c["same entry"] += 1
        else:
            c["another entry"] += 1
            ex["another entry"].append((text[sid], text[sid][s:e], w, text[sid][s:hit[1]], hit[0]))
    for s, (w, e) in n.get(sid, {}).items():
        c["new links (first at a character)"] += 1
        if s not in o.get(sid, {}):
            c["new links where the index has none"] += 1
for k, v in c.items():
    share = f"  ({100 * v / c['index words']:.1f}% of the index words)" if k in ("same entry", "another entry", "no new link at its start") else ""
    print(f"{k:40} {v:>9}{share}")
random.seed(0)
for k, xs in ex.items():
    if examples:
        print(f"\n{k}:")
        for x in random.sample(xs, min(examples, len(xs))):
            print("  ", x)
