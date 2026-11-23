"""usage: python -m bundler STAGE WORK [options]

Stages, in order. Each reads and writes files in the folder WORK, so a stage can run again.

  prepare WORK --source tatoeba|text|srt PATH [--min-words N]
                                            the sentences (WORK/sentences.jsonl), without those
                                            of fewer than N content words (not particles,
                                            auxiliaries, interjections, affixes or symbols)
  read    WORK [--all]                      the first model reads each sentence with no reading,
                                            or every sentence with --all, through the Batch API
  check   WORK                              the dictionary checks each reading (WORK/checks.jsonl)
  names   WORK [--live]                     a model marks the proper names of each sentence, in
                                            the context of the lines around it (WORK/names.jsonl);
                                            --live: through the live API, not a batch
  cast    WORK                              a model says whether each proper name is female, male,
                                            a person, or other, from its lines (WORK/cast.jsonl),
                                            through the live API
  translate WORK [--live]                   a model translates each sentence into literal English,
                                            with the proper names of WORK/names.jsonl marked, if
                                            the names stage ran, and their genders of the cast; --live: what the batches left,
                                            through the live API
  reread  WORK [--live]                     the second model (Sol) reads the sentences that fail again;
                                            --live: through the live API, not a batch
  link    WORK [--index BUNDLE]             the words of each sentence (WORK/links.jsonl), and
                                            the homographs to ask about; --index: the old Tatoeba
                                            bundle, whose links of the people of the Tanaka Corpus
                                            serve for the entries that the bundler never links
  choose  WORK                              a model chooses the entry of each homograph
  build   WORK --title T --id ID ...        the bundle (WORK/bundle.db) and WORK/report.txt

Options of the paid stages: --env PATH (OPENROUTER_API_KEY, default the .env of the repository),
--budget DOLLARS (stop sending chunks past this spend).
"""
import argparse
import collections
import os
import sys

from . import sentences as S

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
FIRST = ("openai/gpt-6-luna", 750, None)                   # model, output cap, reasoning effort
SECOND = ("openai/gpt-6.1-sol", 300, None)
TRANSLATOR = ("openai/gpt-6-luna", 750, None)
NAMER = ("openai/gpt-6-luna", 1000, None)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="bundler", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("stage")
    ap.add_argument("work")
    ap.add_argument("--source", nargs=2, metavar=("KIND", "PATH"))
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--min-words", type=int)
    ap.add_argument("--live", action="store_true")
    ap.add_argument("--index")
    ap.add_argument("--env", default=os.path.join(REPO, ".env"))
    ap.add_argument("--budget", type=float)
    ap.add_argument("--content", default=os.path.join(REPO, "app", "assets", "content.db"))
    ap.add_argument("--jmnedict", default=os.path.join(REPO, "tools", "bundler", "sources", "JMnedict.xml.gz"))
    ap.add_argument("--title")
    ap.add_argument("--id")
    ap.add_argument("--version")
    ap.add_argument("--licence")
    ap.add_argument("--attribution")
    ap.add_argument("--url")
    ap.add_argument("--sentence-url")
    ap.add_argument("--role", choices=("core", "supplementary"), default="supplementary",
                    help="core: sentences of as many words as it can; supplementary: sentences a card takes first")
    a = ap.parse_args(argv)
    os.makedirs(a.work, exist_ok=True)
    path = lambda name: os.path.join(a.work, name)

    if a.stage == "prepare":
        from .adapters import ADAPTERS, at_least
        kind, src = a.source
        counts = collections.Counter()
        rows = ADAPTERS[kind](src, counts)
        if a.min_words:
            rows = at_least(rows, a.min_words, counts)
        rows = list(rows)
        S.write(path("sentences.jsonl"), rows)
        for k, v in counts.items():
            print(f"{k:55} {v}")
        return

    if a.stage == "names":
        from .llm import Batch, live
        from .pipeline import name_prompts, name_spans
        rows = {str(r["id"]): r for r in S.read(path("sentences.jsonl"))}
        items = name_prompts(list(rows.values()))
        model, cap, effort = NAMER

        def ask(folder, todo, cap):
            if a.live:
                return live(a.env, path(folder + "-live"), model, todo, cap, effort)
            b = Batch(a.env, path(folder), model, todo, cap, effort, a.budget)
            b.run()
            return b.answers()

        spans = {k: name_spans(rows[k]["text"], v) for k, v in ask("names", items, cap).items()}
        again = {k: v for k, v in items.items() if spans.get(k) is None}
        print(f"{len(again)} answers missing, cut off or not a copy of the sentence; asking again with a cap of {cap * 4}")
        if again:
            spans.update({k: name_spans(rows[k]["text"], v) for k, v in ask("names-again", again, cap * 4).items()})
        out = [dict(id=int(k), names=v) for k, v in spans.items() if v is not None]
        S.write(path("names.jsonl"), sorted(out, key=lambda x: x["id"]))
        print(f"{len(out)} of {len(items)} sentences marked, {sum(bool(x['names']) for x in out)} with a name")
        return

    if a.stage == "cast":
        import hashlib
        from .llm import live
        from .pipeline import cast_gender, cast_prompts
        rows = {r["id"]: r for r in S.read(path("sentences.jsonl"))}
        names = {r["id"]: r["names"] for r in S.read(path("names.jsonl")) if r["names"]}
        prompts = cast_prompts(rows, names)
        key = lambda name: hashlib.sha1(name.encode()).hexdigest()[:12]   # a file name for any name
        model, cap, effort = NAMER
        got = live(a.env, path("cast-live"), model, {key(n): p for n, p in prompts.items()}, cap, effort)
        out = []
        for name in sorted(prompts):
            out.append(dict(name=name, gender=cast_gender(got.get(key(name)))))
        S.write(path("cast.jsonl"), out)
        print(collections.Counter(x["gender"] for x in out))
        return

    if a.stage == "translate":
        from .llm import Batch, live
        from .pipeline import TRANSLATION_ROUNDS, model_translations, translation_prompt
        rows = S.read(path("sentences.jsonl"))
        names = {r["id"]: r["names"] for r in S.read(path("names.jsonl"))} if os.path.exists(path("names.jsonl")) else {}
        genders = {r["name"]: r["gender"] for r in S.read(path("cast.jsonl"))} if os.path.exists(path("cast.jsonl")) else {}
        items = {str(r["id"]): translation_prompt(r["text"], names.get(r["id"], ()), genders) for r in rows}
        model, cap, effort = TRANSLATOR
        if a.live:                                  # what the batches left, now
            done = model_translations(a.work)
            todo = {k: v for k, v in items.items() if k not in done}
            live(a.env, path(TRANSLATION_ROUNDS[-1]), model, todo, cap * (4 if done else 1), effort)
        else:
            done = {}
            for n, folder in enumerate(TRANSLATION_ROUNDS[:-1]):
                todo = {k: v for k, v in items.items() if k not in done}
                if not todo:
                    break
                if n:
                    print(f"{len(todo)} translations missing or cut off; sending them again with a cap of {cap * 4}")
                b = Batch(a.env, path(folder), model, todo, cap * (4 if n else 1), effort, a.budget)
                b.run()
                done.update(b.answers())
        print(f"{len(model_translations(a.work))} of {len(items)} sentences translated")
        return

    if a.stage in ("read", "reread", "choose"):
        from .llm import Batch, READING_PROMPT
        if a.stage == "read":
            rows = S.read(path("sentences.jsonl"))
            items = {str(r["id"]): READING_PROMPT.format(text=r["text"]) for r in rows
                     if a.all or not r.get("reading")}
            model, cap, effort = FIRST
            folder = path("read-first")
        elif a.stage == "reread":
            from .pipeline import rejected
            rows = {str(r["id"]): r for r in S.read(path("sentences.jsonl"))}
            items = {k: READING_PROMPT.format(text=rows[k]["text"]) for k in rejected(a.work)}
            model, cap, effort = SECOND
            folder = path("read-second")
        else:
            from .pipeline import homograph_prompts
            items = homograph_prompts(a.work)
            model, cap, effort = FIRST
            folder = path("choose")
        if not items:
            print("nothing to send")
            return
        if a.live:
            from .llm import live
            live(a.env, folder, model, items, cap, effort)
        else:
            Batch(a.env, folder, model, items, cap, effort, a.budget).run()
        return

    from . import pipeline
    if a.stage == "check":
        pipeline.check(a.work, a.content, a.jmnedict)
    elif a.stage == "link":
        pipeline.link(a.work, a.content, a.jmnedict, a.index)
    elif a.stage == "build":
        pipeline.build(a.work, a.content, a)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
