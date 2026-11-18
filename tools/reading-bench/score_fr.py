"""Score free-response runs by stratum and estimate full-benchmark accuracy.

usage: python3 -I score_fr.py strata.json NAME=results_dir/details/all.jsonl ...
"""
import json, sys, math, collections
st = json.load(open(sys.argv[1])); strata, w = st["strata"], st["weights"]
print(f"{'system':34} {'ambiguous':>10} {'other':>8} {'full est.':>10}  95% CI")
for arg in sys.argv[2:]:
    name, path = arg.split("=", 1)
    ok = collections.defaultdict(list)
    for l in open(path):
        r = json.loads(l)
        if r["key"] in strata: ok[strata[r["key"]]].append(bool(r["target_exact"]))
    est = var = 0.0; cells = []
    for s in ("ambiguous", "other"):
        n = len(ok[s]); p = sum(ok[s]) / n
        pa = (sum(ok[s]) + 1) / (n + 2)                     # smoothed, so an all-right stratum still has variance
        est += w[s] * p; var += w[s] ** 2 * pa * (1 - pa) / n
        cells.append(f"{100*p:9.1f}%")
    se = math.sqrt(var)
    print(f"{name:34} {cells[0]:>10} {cells[1]:>8} {100*est:9.2f}%  {100*(est-1.96*se):.1f}-{100*min(1,est+1.96*se):.1f}")
