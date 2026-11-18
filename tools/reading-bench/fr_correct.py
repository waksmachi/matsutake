"""The error-correction loop: a first model reads every sentence, validate.py rejects the readings
that the dictionary does not allow, and a second model reads the rejected sentences again.

usage:
  fr_correct.py prepare WORK FIRST RULE OUT_DIR    writes OUT_DIR/rejects.jsonl: the rows to read again
  fr_correct.py score   WORK FIRST RULE OUT_DIR SIMULATE_WITH

FIRST is a full run in WORK/full/ with a validate.jsonl (validate.py), RULE a column of it, such as
"word+names". Submit OUT_DIR/rejects.jsonl with `fr_run.py submit`, into OUT_DIR, and fetch it.
`score` merges the new readings into those of FIRST, runs jkyb-eval, and compares the accuracy
with the simulation that takes the readings of the full run SIMULATE_WITH for the rejected rows.
"""
import json, os, subprocess, sys


def load(path):
    return {r["key"]: r for r in map(json.loads, open(path))}


def main():
    cmd, W, first, rule, out = sys.argv[1:6]
    verdicts = load(f"{W}/full/{first}/validate.jsonl")
    rejected = [k for k, v in verdicts.items() if v[rule]]
    os.makedirs(out, exist_ok=True)
    if cmd == "prepare":
        source = load(f"{W}/hf/data/common_kanji_source.jsonl")
        with open(f"{out}/rejects.jsonl", "w") as f:
            for k in rejected:
                f.write(json.dumps({"key": k, "text": source[k]["text"]}, ensure_ascii=False) + "\n")
        print(f"{len(rejected)} of {len(verdicts)} rows rejected by {rule}: {out}/rejects.jsonl")
        return

    other = sys.argv[6]
    preds = {k: r["yomi"] for k, r in load(f"{W}/full/{first}/predictions.jsonl").items()}
    again = {k: r["yomi"] for k, r in load(f"{out}/predictions.jsonl").items()}
    missing = [k for k in rejected if k not in again]
    preds.update(again)
    with open(f"{out}/merged.jsonl", "w") as f:
        for k, y in preds.items():
            f.write(json.dumps({"key": k, "yomi": y}, ensure_ascii=False) + "\n")
    subprocess.run([f"{W}/sudachi/.venv/bin/jkyb-eval", "g2p", f"{out}/merged.jsonl",
                    "--dataset", f"{W}/hf/data/common_kanji_source.jsonl", "--allow-missing",
                    "--output-dir", f"{out}/eval"], check=True, capture_output=True)
    acc = json.load(open(f"{out}/eval/summary.json"))["metrics"]["accuracy"]

    def right(run):
        return {r["key"]: r["target_exact"] for r in map(json.loads, open(f"{W}/full/{run}/eval/details/all.jsonl"))}
    a, b = right(first), right(other)
    simulated = sum(b[k] if verdicts[k][rule] else a[k] for k in a)
    new = {r["key"]: r["target_exact"] for r in map(json.loads, open(f"{out}/eval/details/all.jsonl"))}
    fixed = sum(not a[k] and new[k] for k in rejected)
    broke = sum(a[k] and not new[k] for k in rejected)
    still = sum(not new[k] for k in rejected)
    cost = (json.load(open(f"{out}/results.json")).get("usage") or {}).get("cost") or 0
    n = len(a)
    print(f"{first} alone:       {100 * sum(a.values()) / n:.2f}%  ({n - sum(a.values())} wrong)")
    print(f"simulated with {other}: {100 * simulated / n:.2f}%  ({n - simulated} wrong)")
    print(f"actual loop:     {100 * acc['rate']:.2f}%  ({n - acc['matches']} wrong)")
    print(f"rejected rows read again: {len(rejected)} (missing {len(missing)}), fixed {fixed}, "
          f"broken {broke}, still wrong {still}; batch cost ${cost:.4f}")


if __name__ == "__main__":
    main()
