"""usage: python3 -I split_sudachi.py SUDACHI_ALL ALIGNED DEV TEST LUNA_TEST ERRORS_OUT"""
import json, sys, math, collections
s_all, aligned, dev, test, luna, err_out = sys.argv[1:7]
S = {json.loads(l)["key"]: json.loads(l) for l in open(s_all)}
A = {json.loads(l)["key"]: json.loads(l) for l in open(aligned)}
Dv = {json.loads(l)["key"]: json.loads(l) for l in open(dev)}
T = {json.loads(l)["key"]: json.loads(l) for l in open(test)}
amb = set(Dv) | set(T)
unm = {k for k, a in A.items() if "unmatched" in a}
groups = {"all": set(S), "ambiguous": amb, "  dev": set(Dv), "  test": set(T),
          "not ambiguous": set(S) - amb - unm, "  1 reading": {k for k in set(S) - amb - unm if A[k]["n_readings"] == 1},
          "  2+ readings, all accepted": {k for k in set(S) - amb - unm if A[k]["n_readings"] > 1}, "unmatched": unm}
ok = {k: S[k]["target_exact"] for k in S}
def wilson(h, n, z=1.96):
    p = h / n; d = 1 + z * z / n; c = p + z * z / (2 * n); r = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    return (c - r) / d, (c + r) / d
print(f"{'group':30} {'rows':>6} {'sudachi':>8}  95% CI")
for g, ks in groups.items():
    h = sum(ok[k] for k in ks); lo, hi = wilson(h, len(ks))
    print(f"{g:30} {len(ks):6} {100*h/len(ks):7.2f}%  {100*lo:.1f}-{100*hi:.1f}")
for c in ("on_yomi", "kun_yomi", "joyo_appendix_reading"):
    for name, ks in (("ambiguous", amb), ("not ambiguous", groups["not ambiguous"])):
        kk = [k for k in ks if S[k]["reading_category"] == c]
        print(f"  {c:24} {name:14} {len(kk):6} {100*sum(ok[k] for k in kk)/len(kk):7.2f}%")

def norm(p, it):
    q = {o: max(p.get(o, 0.0), 0.0) for o in it["options"]}; s = sum(q.values()) or 1
    return {o: x / s for o, x in q.items()}
def top(p): return max(p, key=lambda o: (p[o], -list(p).index(o)))
L = collections.defaultdict(dict)
for l in open(luna):
    r = json.loads(l)
    if r["run"] == "1" and r["status"] == 200 and "probs" in r and r["key"] in T:
        L[r["variant"]][r["key"]] = top(norm(r["probs"], T[r["key"]])) in T[r["key"]]["gold"]
def mcnemar(a, b):
    n10 = sum(a[k] and not b[k] for k in a); n01 = sum(b[k] and not a[k] for k in a); n = n10 + n01
    p = min(1.0, 2 * sum(math.comb(n, i) for i in range(0, min(n10, n01) + 1)) / 2 ** n) if n else 1.0
    return n10, n01, p
print("\ntest set, same 2,025 items")
sud = {k: ok[k] for k in T}; freq = {k: T[k]["freq_pick"] in T[k]["gold"] for k in T}
print(f"  sudachi {100*sum(sud.values())/len(T):.2f}%   frequency {100*sum(freq.values())/len(T):.2f}%")
n10, n01, p = mcnemar(sud, freq); print(f"  sudachi vs frequency: sudachi-only right {n10}, frequency-only right {n01}, p={p:.3g}")
for v in ("P1", "P5"):
    lv = L[v]; ks = [k for k in T if k in lv]
    a = {k: lv[k] for k in ks}; b = {k: sud[k] for k in ks}
    n10, n01, p = mcnemar(a, b)
    both_wrong = sum(not a[k] and not b[k] for k in ks)
    print(f"  luna {v} {100*sum(a.values())/len(ks):.2f}% vs sudachi: luna-only right {n10}, sudachi-only right {n01}, both wrong {both_wrong}, p={p:.3g}")
    print(f"    oracle (either right) {100*sum(a[k] or b[k] for k in ks)/len(ks):.2f}%   when they agree: {sum(a[k]==b[k] for k in ks)} items, accuracy {100*sum(a[k] for k in ks if a[k]==b[k])/max(1,sum(a[k]==b[k] for k in ks)):.2f}%")
with open(err_out, "w") as f:
    for k in sorted(set(S) - amb - unm):
        if not ok[k]:
            s = S[k]; f.write(json.dumps(dict(key=k, text=s["tagged_text"], ref=s["reference_target"], got=s["mapped_target"],
                                               jmdict=A[k]["surface"], candidates=[c[1] for c in A[k]["candidates"]]), ensure_ascii=False) + "\n")
