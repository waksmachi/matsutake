"""Build the dev and test sets.

usage: python3 -I build_sets.py content.db source.jsonl aligned.jsonl USED_1.jsonl,USED_2.jsonl OUT_DIR
The kanji-reading pairs of the USED files (items already run) go to dev; more pairs are added until
dev has at least 500 items. Each pair's items all go to 1 set.
"""
import json, random, sqlite3, sys, unicodedata, collections, os
db, src_p, aligned_p, used_p, out_dir = sys.argv[1:6]
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
src = {json.loads(l)["key"]: json.loads(l) for l in open(src_p)}
rows = [json.loads(l) for l in open(aligned_p)]

def kata(s): return "".join(chr(ord(c) + 0x60) if "\u3041" <= c <= "\u3096" else c for c in s)
def hira(s): return "".join(chr(ord(c) - 0x60) if "\u30a1" <= c <= "\u30f6" else c for c in s)
def nkey(s): return hira(kata(unicodedata.normalize("NFKC", s)))

rank = {(w, sp, rd): k for w, sp, rd, k in con.execute("select word_id, spelling, reading, rank from card_frequency")}
tags_of = collections.defaultdict(list)       # sense_id -> [(category, name)]
for sid, cat, name in con.execute("select st.sense_id, t.category, t.name from sense_tag st join tag t on t.id = st.tag_id"):
    tags_of[sid].append((cat, name))
rtags = collections.defaultdict(list)          # (word_id, reading text) -> [description]
for w, rd, d in con.execute("select r.word_id, r.text, t.description from reading_tag rt join reading r on r.id = rt.reading_id join tag t on t.id = rt.tag_id"):
    rtags[(w, rd)].append(d)
ftags = collections.defaultdict(list)          # (word_id, form text) -> [description]
for w, f, d in con.execute("select wf.word_id, wf.text, t.description from written_form_tag wt join written_form wf on wf.id = wt.written_form_id join tag t on t.id = wt.tag_id"):
    ftags[(w, f)].append(d)

def senses(word, n):
    return [(sid, "; ".join(t for (t,) in con.execute("select text from gloss where sense_id=? order by position limit 3", (sid,))))
            for (sid,) in con.execute("select id from sense where word_id=? order by position limit ?", (word, n))]

def plain(word):
    return " / ".join(g for _, g in senses(word, 2))

def rich(word, rd, forms):
    ss = senses(word, 3)
    pos = []
    for sid, _ in ss:
        for c, nm in tags_of[sid]:
            if c == "pos" and nm not in pos: pos.append(nm)
    d = {"part_of_speech": pos,
         "senses": [g + ("" if not [nm for c, nm in tags_of[sid] if c == "misc"] else
                         " (" + ", ".join(nm for c, nm in tags_of[sid] if c == "misc") + ")") for sid, g in ss]}
    if rtags[(word, rd)]: d["reading_notes"] = rtags[(word, rd)]
    fn = [x for f in forms for x in ftags[(word, f)]]
    if fn: d["written_form_notes"] = fn
    return d

items = []
for r in rows:
    if r.get("unmatched") or r["n_readings"] < 2: continue
    opts = collections.OrderedDict()
    for w, rd in sorted(r["candidates"], key=lambda c: (c[0], c[1])):
        o = opts.setdefault(nkey(rd), {"pairs": [], "plain": [], "rich": [], "rank": None})
        o["pairs"].append([w, rd])
        p = plain(w)
        if p not in o["plain"]: o["plain"].append(p)
        o["rich"].append(rich(w, rd, r["forms"]))
        for f in r["forms"]:
            k = rank.get((w, f, rd))
            if k is not None and (o["rank"] is None or k < o["rank"]): o["rank"] = k
    gold = sorted(k for k, o in opts.items() if any(p in r["gold"] for p in o["pairs"]))
    if len(gold) == len(opts) or not gold: continue
    s = src[r["key"]]; a, b = r["span"]; t = s["text"]
    ranked = [(o["rank"], k) for k, o in opts.items() if o["rank"] is not None]
    items.append(dict(key=r["key"], pair=r["key"].rsplit("_", 1)[0], category=r["category"], source=s["source"],
                      sentence=t[:a] + "【" + t[a:b] + "】" + t[b:], word=t[a:b],
                      dictionary_form=r["forms"][0] if len(r["forms"]) == 1 else " / ".join(r["forms"]),
                      options={k: " | ".join(o["plain"]) for k, o in opts.items()},
                      options_rich={k: (o["rich"][0] if len(o["rich"]) == 1 else o["rich"]) for k, o in opts.items()},
                      ranks={k: o["rank"] for k, o in opts.items()},
                      gold=gold, marginal=sorted(nkey(x) for x in s["readings"]["marginal"]),
                      freq_pick=min(ranked)[1] if ranked else None))

by_pair = collections.defaultdict(list)
for x in items: by_pair[x["pair"]].append(x)
used = {json.loads(l)["key"].rsplit("_", 1)[0] for p in used_p.split(",") for l in open(p)}
dev_pairs = [p for p in sorted(by_pair) if p in used]
rest = [p for p in sorted(by_pair) if p not in used]
random.seed(20261029); random.shuffle(rest)
while sum(len(by_pair[p]) for p in dev_pairs) < 500: dev_pairs.append(rest.pop())
dev = [x for p in dev_pairs for x in by_pair[p]]
test = [x for p in rest for x in by_pair[p]]
os.makedirs(out_dir, exist_ok=True)
for name, xs in (("dev", dev), ("test", test)):
    with open(os.path.join(out_dir, name + ".jsonl"), "w") as f:
        for x in xs: f.write(json.dumps(x, ensure_ascii=False) + "\n")
    print(name, len(xs), "items,", len({x["pair"] for x in xs}), "pairs,", dict(collections.Counter(x["category"] for x in xs)),
          "frequency right", sum(x["freq_pick"] in x["gold"] for x in xs))
