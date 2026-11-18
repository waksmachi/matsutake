"""Build the free-response sample: N_AMB ambiguous test rows and N_OTHER other rows, 1 row per kanji-reading pair.

usage: python3 -I build_fr_sample.py source.jsonl aligned.jsonl test.jsonl N_AMB N_OTHER OUT_DIR
Writes sample.jsonl (benchmark rows, for jkyb-eval --dataset) and strata.json (key -> stratum, and the weights).
"""
import json, sys, random, collections, os
src_p, aligned_p, test_p, n_amb, n_other, out = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), sys.argv[6]
src = [json.loads(l) for l in open(src_p)]
A = {json.loads(l)["key"]: json.loads(l) for l in open(aligned_p)}
test = {json.loads(l)["key"] for l in open(test_p)}
amb_all = test | {k for k in A if False}
# "ambiguous" = the rows of the decision sets (dev + test); only test rows are sampled
dev_p = test_p.replace("test.jsonl", "dev.jsonl")
dev = {json.loads(l)["key"] for l in open(dev_p)}
ambiguous = dev | test
other = [r["key"] for r in src if r["key"] not in ambiguous]
rng = random.Random(20261029)
def one_per_pair(keys, n):
    by = collections.defaultdict(list)
    for k in keys: by[k.rsplit("_", 1)[0]].append(k)
    pairs = rng.sample(sorted(by), n)
    return [rng.choice(sorted(by[p])) for p in pairs]
pick_amb = one_per_pair(sorted(test), n_amb)
pick_other = one_per_pair(other, n_other)
strata = {k: "ambiguous" for k in pick_amb} | {k: "other" for k in pick_other}
os.makedirs(out, exist_ok=True)
with open(os.path.join(out, "sample.jsonl"), "w") as f:
    for r in src:
        if r["key"] in strata: f.write(json.dumps(r, ensure_ascii=False) + "\n")
w = {"ambiguous": len(ambiguous) / len(src), "other": len(other) / len(src)}
json.dump({"strata": strata, "weights": w, "population": {"ambiguous": len(ambiguous), "other": len(other)}},
          open(os.path.join(out, "strata.json"), "w"), ensure_ascii=False, indent=0)
cats = collections.Counter((strata[r["key"]], r["reading_category"]) for r in src if r["key"] in strata)
print(len(strata), "rows;", dict(cats), "weights", w)
