"""Score every finished free-response run and print accuracy and price-performance.

usage: python3 -I fr_report.py SCRATCHPAD
"""
import json, sys, os, glob, math, subprocess, collections, statistics
S = sys.argv[1]
st = json.load(open(f"{S}/fr/strata.json")); strata, w = st["strata"], st["weights"]
EVAL = f"{S}/sudachi/.venv/bin/jkyb-eval"

def score(all_jsonl):
    ok = collections.defaultdict(list)
    for l in open(all_jsonl):
        r = json.loads(l)
        if r["key"] in strata: ok[strata[r["key"]]].append(bool(r["target_exact"]))
    est = var = 0.0; acc = {}
    for s in ("ambiguous", "other"):
        n = len(ok[s]); p = sum(ok[s]) / n; pa = (sum(ok[s]) + 1) / (n + 2)
        acc[s] = p; est += w[s] * p; var += w[s] ** 2 * pa * (1 - pa) / n
    return acc, est, math.sqrt(var), ok

rows = []
for run in sorted(glob.glob(f"{S}/fr/runs/*/")):
    if not os.path.exists(run + "predictions.jsonl"): continue
    meta = json.load(open(run + "batch.json")); res = json.load(open(run + "results.json"))
    out = run + "eval"
    if not os.path.exists(out + "/details/all.jsonl"):
        subprocess.run([EVAL, "g2p", run + "predictions.jsonl", "--dataset", f"{S}/fr/sample.jsonl",
                        "--allow-missing", "--output-dir", out], check=True, capture_output=True)
    acc, est, se, _ = score(out + "/details/all.jsonl")
    rz = []; errs = 0
    for x in res.get("results") or []:
        if not x.get("response"): errs += 1; continue
        u = x["response"]["body"].get("usage") or {}
        rz.append(((u.get("completion_tokens_details") or {}).get("reasoning_tokens")) or 0)
    cost = (res.get("usage") or {}).get("cost")
    rows.append(dict(name=os.path.basename(run.rstrip("/")).split("_", 1)[1], amb=acc["ambiguous"], oth=acc["other"],
                     est=est, se=se, cost=cost, reasoning=statistics.mean(rz) if rz else 0, errors=errs,
                     n=len(res.get("results") or [])))
acc, est, se, _ = score(f"{S}/sudachi/results_sample/details/all.jsonl")
rows.append(dict(name="sudachi (local, free)", amb=acc["ambiguous"], oth=acc["other"], est=est, se=se, cost=0.0, reasoning=0, errors=0, n=500))
rows.sort(key=lambda r: -r["amb"])
print(f"{'run':34} {'ambig.':>7} {'other':>7} {'full est.':>9} {'95% CI':>12} {'cost':>7} {'$/1k sent.':>10} {'reason.':>7} {'errs':>4}")
for r in rows:
    c = r["cost"]; per = (1000 * c / r["n"]) if c is not None and r["n"] else None
    print(f"{r['name']:34} {100*r['amb']:6.1f}% {100*r['oth']:6.1f}% {100*r['est']:8.2f}% "
          f"{100*(r['est']-1.96*r['se']):5.1f}-{100*min(1,r['est']+1.96*r['se']):5.1f} "
          f"{'$%.3f' % c if c is not None else '?':>7} {'$%.3f' % per if per is not None else '?':>10} {r['reasoning']:7.0f} {r['errors']:4}")
