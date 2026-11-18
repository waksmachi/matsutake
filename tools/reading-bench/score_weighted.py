"""Score the full-benchmark runs with the errors weighted by how common the headword is.

usage: python3 -I score_weighted.py WORK      (needs WORK/row_ranks.jsonl from row_ranks.py)

Each row's weight comes from its headword's frequency rank (rows with no rank take the rarest
rank). The score is 1 - (weight of the missed rows) / (weight of all rows).
  flat     every row counts the same: plain accuracy
  log      ln(RMAX / rank) + 1: the commonest words count about 10x the rarest
  zipf     1 / rank: the share of words in running text, by Zipf's law
  zipf100  1 / max(rank, 100): zipf, with the top 100 words capped so one miss on 私 does not
           swing the score
'Effective n' is how many equally weighted rows the weighting is worth; the smaller it is,
the noisier the score.
"""
import json, math, glob, os, sys
W = sys.argv[1]
ranks = {}
for l in open(f'{W}/row_ranks.jsonl'):
    r = json.loads(l); ranks[r['key']] = (r['rank'] or 184144, str(r['headword']))
RMAX = 184144
schemes = {
  'flat': lambda r: 1.0,
  'log': lambda r: math.log(RMAX / r) + 1,          # rank 19 -> 10.2, median -> 3.4, rarest -> 1
  'zipf': lambda r: 1.0 / r,                        # share of running text
  'zipf100': lambda r: 1.0 / max(r, 100),           # zipf with the top 100 capped
}
for name, f in schemes.items():
    w = [f(r) for r, _ in ranks.values()]
    print(f'{name:8} effective n = {sum(w)**2/sum(x*x for x in w):8.0f}')
print()
print(f'{"model":34}' + ''.join(f'{s:>10}' for s in schemes))
for d in sorted(glob.glob(f'{W}/full/*/eval/details/all.jsonl')):
    m = d.split('/')[-4]
    rows = [json.loads(l) for l in open(d)]
    out = []
    for name, f in schemes.items():
        tw = sum(f(ranks[x['key']][0]) for x in rows)
        bad = sum(f(ranks[x['key']][0]) for x in rows if not x['target_exact'])
        out.append(100 * (1 - bad / tw))
    print(f'{m:34}' + ''.join(f'{v:10.3f}' for v in out))
    errs = sorted((ranks[x['key']][0], ranks[x['key']][1], x['key']) for x in rows if not x['target_exact'])
    print('   commonest misses:', ', '.join(f'{h}({r})' for r, h, k in errs[:6]))
