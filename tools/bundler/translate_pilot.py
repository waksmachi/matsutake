"""A pilot of literal English translations by GPT-6 Luna, with and without Tatoeba's
English as a hint, on 200 sentences: 100 at random and 100 whose English strays furthest from
the words of the Japanese.

usage (from tools/bundler):
  .venv/bin/python translate_pilot.py sample OLD_BUNDLE.db CONTENT.db   writes work/translate-pilot/sample.jsonl
  .venv/bin/python translate_pilot.py run RUN                           RUN: luna_A, luna_B (batch)
  .venv/bin/python translate_pilot.py report                            writes work/translate-pilot/report.md
"""
import collections
import json
import os
import random
import re
import sqlite3
import sys

from bundler import sentences as S
from bundler.llm import Batch, clean_reading

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = os.path.join(HERE, "work", "translate-pilot")
ENV = os.path.join(HERE, "..", "..", ".env")

PROMPT = """Translate this Japanese sentence into English for a learner who reads the two side by side and wants to see what the Japanese actually says.

- Stay as close to the Japanese as natural English allows. Keep the meanings of its words, its subject and object, its tense and negation, and how certain or polite it sounds where English can show it. Follow the Japanese order of ideas when English can.
- Add nothing the Japanese does not say, and leave nothing out. Where English needs a word that the Japanese leaves unsaid, such as a subject or object, supply the most likely one in square brackets: [I] went to the park.
- Where a word-for-word rendering of an idiom, set phrase or proverb would mislead or make no sense, translate its meaning instead.
- Write English, not a gloss: no slashes, notes or alternatives.
- Output only the translation, on one line.

{hint}Japanese: {sentence}
English:"""

HINT = """A person's free translation, which may reword the sentence: {english}
Use it only to understand what the sentence means. Do not copy its wording where it departs from the Japanese.

"""

RUNS = {"luna_A": ("openai/gpt-6-luna", 1200, False), "luna_B": ("openai/gpt-6-luna", 1200, True)}

STOP = set("the a an to of and or be is are was in on at for with by from as it that this one's someone "
           "something oneself not no do does did have has had".split())


def tokens(s):
    out = set()
    for w in re.findall(r"[a-z]+", s.lower()):
        if len(w) < 3 or w in STOP:
            continue
        out.add(w)
        for suf in ("ing", "ed", "es", "s", "ly"):
            if w.endswith(suf) and len(w) - len(suf) >= 3:
                out.add(w[: -len(suf)])
    return out


def sample(old_db, content_db):
    rows = {r["id"]: r for r in S.read(os.path.join(HERE, "work", "tatoeba", "sentences.jsonl"))}
    eng = {i: next((t["text"] for t in r["translations"] if t["language"] == "eng"), None) for i, r in rows.items()}
    c = sqlite3.connect(content_db)
    gloss = collections.defaultdict(set)
    for wid, text in c.execute("select s.word_id, g.text from gloss g join sense s on s.id = g.sense_id"):
        gloss[wid] |= tokens(text)
    o = sqlite3.connect(old_db)
    words = collections.defaultdict(list)
    for wid, sid in o.execute("select word_id, sentence_id from sentence_word"):
        if gloss.get(wid):
            words[sid].append(wid)
    drift = []
    for sid, ws in words.items():
        if sid not in rows or not eng.get(sid) or len(ws) < 4:
            continue
        e = tokens(eng[sid])
        cover = sum(bool(gloss[w] & e) for w in ws) / len(ws)
        drift.append((cover, sid))
    drift.sort()
    rnd = random.Random(7)
    low = [sid for _, sid in drift[: len(drift) // 20]]              # the 5% that stray furthest
    picked = rnd.sample(low, 100)
    rest = [i for i in rows if eng.get(i) and i not in set(picked)]
    picked += rnd.sample(rest, 100)
    os.makedirs(WORK, exist_ok=True)
    cov = {sid: c for c, sid in drift}
    out = [dict(id=i, text=rows[i]["text"], english=eng[i], group="strays" if n < 100 else "random",
                cover=round(cov.get(i, -1), 2)) for n, i in enumerate(picked)]
    S.write(os.path.join(WORK, "sample.jsonl"), out)
    print(f"{len(out)} sentences; the 'strays' group covers at most {drift[len(drift) // 20][0]:.2f} of its words")


def run(name):
    model, cap, hint = RUNS[name]
    rows = S.read(os.path.join(WORK, "sample.jsonl"))
    items = {str(r["id"]): PROMPT.format(hint=HINT.format(english=r["english"]) if hint else "", sentence=r["text"])
             for r in rows}
    Batch(ENV, os.path.join(WORK, name), model, items, cap, None, budget=2).run(poll=60)


def report():
    rows = S.read(os.path.join(WORK, "sample.jsonl"))
    got = {}
    cost = {}
    for name in RUNS:
        b = Batch(ENV, os.path.join(WORK, name), RUNS[name][0], {str(r["id"]): "" for r in rows}, RUNS[name][1])
        got[name] = {k: clean_reading(v) for k, v in b.answers().items()}
        cost[name] = b.spent()
    lines = ["# Literal translation pilot", "",
             "A: the sentence only. B: with Tatoeba's English as a hint. Cost: "
             + ", ".join(f"{k} ${v:.3f}" for k, v in cost.items()), ""]
    for group in ("strays", "random"):
        lines += [f"## {'English that strays furthest from the words' if group == 'strays' else 'At random'}", ""]
        for r in (r for r in rows if r["group"] == group):
            k = str(r["id"])
            lines += [f"**{r['text']}** ([{r['id']}](https://tatoeba.org/sentences/show/{r['id']}))", "",
                      f"- Tatoeba: {r['english']}"]
            lines += [f"- {name}: {got[name].get(k, '(none)')}" for name in RUNS]
            lines.append("")
    open(os.path.join(WORK, "report.md"), "w").write("\n".join(lines))
    print("wrote", os.path.join(WORK, "report.md"))


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "sample":
        sample(sys.argv[2], sys.argv[3])
    elif cmd == "run":
        run(sys.argv[2])
    elif cmd == "report":
        report()
