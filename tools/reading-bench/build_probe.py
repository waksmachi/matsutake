"""Build the probe items: python3 -I build_probe.py content.db source.jsonl aligned.jsonl out.jsonl"""
import json, random, sqlite3, sys, unicodedata, collections
db, src, aligned, out = sys.argv[1:5]
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
src = {json.loads(l)["key"]: json.loads(l) for l in open(src)}
rows = [json.loads(l) for l in open(aligned)]
amb = [r for r in rows if not r.get("unmatched") and r["n_readings"] > 1]

def kata(s): return "".join(chr(ord(c) + 0x60) if "\u3041" <= c <= "\u3096" else c for c in s)
def hira(s): return "".join(chr(ord(c) - 0x60) if "\u30a1" <= c <= "\u30f6" else c for c in s)
def nkey(s): return kata(unicodedata.normalize("NFKC", s))

rank = {(w, sp, rd): k for w, sp, rd, k in con.execute("select word_id, spelling, reading, rank from card_frequency")}
def glosses(word, n=2):
    out = []
    for (sid,) in con.execute("select id from sense where word_id=? order by position limit ?", (word, n)):
        out.append("; ".join(t for (t,) in con.execute("select text from gloss where sense_id=? order by position limit 3", (sid,))))
    return " / ".join(out)

def options(r):
    """Merge candidates by kana; key = hiragana reading; description = glosses of each entry."""
    opts = collections.OrderedDict()
    for w, rd in sorted(r["candidates"], key=lambda c: (c[0], c[1])):
        k = hira(nkey(rd))
        o = opts.setdefault(k, {"pairs": [], "desc": []})
        o["pairs"].append([w, rd])
        g = glosses(w)
        if g not in o["desc"]: o["desc"].append(g)
    return opts

def freq_pick(r, opts):
    best = min(((rank[(w, f, rd)], hira(nkey(rd))) for w, rd in r["candidates"] for f in r["forms"] if (w, f, rd) in rank), default=None)
    return best[1] if best else None

items = []
for r in amb:
    opts = options(r)
    if len(opts) < 2: continue
    gold = sorted(k for k, o in opts.items() if any(p in r["gold"] for p in o["pairs"]))
    if len(gold) == len(opts): continue                         # every option is right: nothing to decide
    s = src[r["key"]]
    a, b = r["span"]
    t = s["text"]
    items.append(dict(key=r["key"], category=r["category"], source=s["source"],
                      sentence=t[:a] + "【" + t[a:b] + "】" + t[b:], word=t[a:b],
                      dictionary_form=r["forms"][0] if len(r["forms"]) == 1 else " / ".join(r["forms"]),
                      options={k: " | ".join(o["desc"]) for k, o in opts.items()},
                      gold=gold, freq_pick=freq_pick(r, opts)))

random.seed(20261028)
if len(sys.argv) > 5:                                          # N EXCLUDE_JSONL: a natural sample of N pairs' rows
    n_want = int(sys.argv[5])
    exclude = {json.loads(l)["key"].rsplit("_", 1)[0] for l in open(sys.argv[6])}
    pairs = collections.defaultdict(list)
    for x in items:
        p = x["key"].rsplit("_", 1)[0]
        if p not in exclude: pairs[p].append(x)
    chosen = []
    for p in random.sample(sorted(pairs), len(pairs)):
        if len(chosen) >= n_want: break
        chosen.append(random.choice(pairs[p]))                 # 1 sentence per kanji-reading pair
    with open(out, "w") as f:
        for x in chosen: f.write(json.dumps(x, ensure_ascii=False) + "\n")
    print(len(chosen), "picked;", collections.Counter(x["category"] for x in chosen),
          "; frequency right:", sum(x["freq_pick"] in x["gold"] for x in chosen),
          "; gold first:", sum(next(iter(x["options"])) in x["gold"] for x in chosen))
    sys.exit()
pick = [max(items, key=lambda x: len(x["options"]))]          # the largest item
want = {"kun_yomi": 11, "on_yomi": 5, "joyo_appendix_reading": 3}
for cat, n in want.items():
    pool = [x for x in items if x["category"] == cat and x not in pick]
    miss = [x for x in pool if x["freq_pick"] not in x["gold"]]
    hit = [x for x in pool if x["freq_pick"] in x["gold"]]
    k_miss = round(n * 0.4)                                     # oversample the baseline's misses
    pick += random.sample(miss, k_miss) + random.sample(hit, n - k_miss)
with open(out, "w") as f:
    for x in pick: f.write(json.dumps(x, ensure_ascii=False) + "\n")
print(len(items), "eligible;", len(pick), "picked;", sum(x["freq_pick"] not in x["gold"] for x in pick), "where frequency is wrong")
for x in pick: print(x["key"], x["sentence"], list(x["options"]), "gold", x["gold"], "freq", x["freq_pick"])
