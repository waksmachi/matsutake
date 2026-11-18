"""Measure the billing of P6 (1 noul per reading) against P1 on the same items.
usage: python3 -I p6_cost.py ENV ITEMS MODELS FILTER_RESULTS OUT"""
import json, sys, urllib.request, urllib.error, collections
env, items_p, models_p, base_p, out = sys.argv[1:6]
key = next(l.split("=", 1)[1].strip().strip('"\'') for l in open(env) if l.startswith("OPENROUTER_API_KEY="))
items = [json.loads(l) for l in open(items_p)][:5]
models = [m.strip() for m in open(models_p) if m.strip()]
base = {}
for l in open(base_p):
    r = json.loads(l)
    if r["status"] == 200 and r.get("variant", "P1") == "P1": base[(r["model_requested"], r["key"])] = r["response"]["usage"]
rows = collections.defaultdict(list)
with open(out, "w") as f:
    for m in models:
        for it in items:
            qs = {f"q{i}": {"type": "noul", "instructions": f"The word in 【】 in this sentence is read {k}",
                            "criteria": {"true": f"It is read {k}: {d}", "false": f"It is not read {k}"}}
                  for i, (k, d) in enumerate(it["options"].items())}
            body = json.dumps({"model": m, "state": {"sentence": it["sentence"], "word": it["word"],
                               "dictionary_form": it["dictionary_form"]}, "questions": qs}, ensure_ascii=False).encode()
            req = urllib.request.Request("https://openrouter.ai/api/alpha/decisions", data=body, method="POST",
                                         headers={"Authorization": "Bearer " + key, "Content-Type": "application/json"})
            try:
                with urllib.request.urlopen(req, timeout=90) as resp: r = json.loads(resp.read())
            except urllib.error.HTTPError as e:
                print(m, it["key"], e.code, e.read()[:200]); continue
            f.write(json.dumps(dict(model=m, key=it["key"], response=r), ensure_ascii=False) + "\n")
            b = base.get((m, it["key"]))
            rows[m].append((len(it["options"]), r["usage"]["input_tokens"], r["usage"].get("cost") or 0,
                            b["input_tokens"] if b else None, b.get("cost") if b else None))
for m, rs in rows.items():
    n = sum(x[0] for x in rs) / len(rs)
    t6 = sum(x[1] for x in rs); c6 = sum(x[2] for x in rs)
    t1 = sum(x[3] for x in rs if x[3]); c1 = sum(x[4] for x in rs if x[4])
    print(f"{m:44} options {n:.1f}  P6/P1 tokens {t6/t1:5.2f}  P6/P1 cost {c6/c1 if c1 else float('nan'):5.2f}")
