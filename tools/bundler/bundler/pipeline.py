"""The stages of the bundler that run here: check, link and build. `__main__.py` runs them.

Files of WORK:
  sentences.jsonl     the input (sentences.py)
  read-first/         the batches of the first model; read-second/, of the second
  checks.jsonl        for each sentence, why each of its readings fails the check, or null
  escalate.jsonl      the sentences whose readings both fail: to review by hand
  review.jsonl        {"id", "reading"} of the reviewed sentences (written by hand), optional
  links.jsonl         the reading, furigana and words of each sentence: each word as [entry, how,
                      start, end, text, reading, candidates, checked]
  homographs.jsonl    the prompts for the words that only their meaning can tell
  choose/             the batches of the model that chooses among them
  bundle.db, report.txt

The reading of a sentence: a person's, else the first model's if it passes, else the second's
if it passes, else the reviewed reading, else the second model's (or the first's).
"""
import collections
import re
import glob
import json
import multiprocessing
import os
import sqlite3
import time

from . import sentences as S
from .numbers import kanji_texts
from .llm import clean_reading

BUNDLE_APPLICATION_ID = 0x4D545342
BUNDLE_SCHEMA_VERSION = 3
CREATE_BUNDLE_TABLES = """
CREATE TABLE bundle (
  id           TEXT NOT NULL,
  title        TEXT NOT NULL,
  version      TEXT NOT NULL,
  licence      TEXT NOT NULL,
  attribution  TEXT NOT NULL,
  url          TEXT,
  sentence_url TEXT,
  role         TEXT NOT NULL CHECK (role IN ('core', 'supplementary'))
) STRICT;
CREATE TABLE sentence (
  id       INTEGER PRIMARY KEY,
  text     TEXT NOT NULL,
  furigana TEXT,
  author   TEXT
) STRICT;
CREATE TABLE translation (
  sentence_id INTEGER NOT NULL REFERENCES sentence(id),
  position    INTEGER NOT NULL,
  language    TEXT NOT NULL,
  text        TEXT NOT NULL,
  author      TEXT,
  PRIMARY KEY (sentence_id, position)
) STRICT, WITHOUT ROWID;
CREATE TABLE sentence_word (
  word_id     INTEGER NOT NULL,
  sentence_id INTEGER NOT NULL REFERENCES sentence(id),
  position    INTEGER NOT NULL,
  sense       INTEGER,
  start       INTEGER,
  end         INTEGER,
  checked     INTEGER NOT NULL CHECK (checked IN (0, 1)),
  PRIMARY KEY (word_id, sentence_id, position)
) STRICT, WITHOUT ROWID;
CREATE INDEX sentence_word_sentence_id ON sentence_word(sentence_id, position);
CREATE TABLE sentence_name (
  sentence_id INTEGER NOT NULL REFERENCES sentence(id),
  start       INTEGER NOT NULL,
  end         INTEGER NOT NULL,
  PRIMARY KEY (sentence_id, start)
) STRICT, WITHOUT ROWID;
"""                                                 # as jpdag::schema::CREATE_BUNDLE_TABLES

HOMOGRAPH_PROMPT = """Sentence: {marked}
Reading: {reading}

Which dictionary entry is the marked word 【{word}】 ({word_reading}) in this sentence?
{candidates}

Answer with the number only. If no entry fits, answer 0."""


def answers(folder):
    """{key: answer} of the batches in folder that are done, cut off or not: a cut-off reading
    fails the check, and so is read again."""
    from .llm import folder_answers
    return folder_answers(folder, keep_cut=True)


def jsonl(path):
    return {str(r["id"]): r for r in S.read(path)} if os.path.exists(path) else {}


# The dictionaries, loaded once, before the workers fork.
_D = {}


def _load(content, jmnedict, need=("kd", "lx", "en", "fg")):
    from .dictcheck import Dictionary
    from .words import Lexicon
    if "kd" not in _D:
        t = time.time()
        _D["kd"] = Dictionary(content, jmnedict)
        _D["lx"] = Lexicon(_D["kd"], content)
        print(f"dictionaries loaded in {time.time() - t:.0f}s", flush=True)
    if "en" in need and "en" not in _D:
        from .entries import Entries
        from .furigana import Furigana
        _D["en"] = Entries(content, _D["lx"])
        _D["fg"] = Furigana(content)
    return _D


def _pool_map(fn, items, chunk=200):
    """fn over items, in forked workers that share the loaded dictionaries."""
    try:
        ctx = multiprocessing.get_context("fork")
        with ctx.Pool(max(1, (os.cpu_count() or 2) - 1)) as pool:
            return list(pool.imap(fn, items, chunksize=chunk))
    except (ValueError, OSError):
        return [fn(x) for x in items]


TRANSLATION_ROUNDS = ("translate", "translate-again", "translate-again-2", "translate-live")
TRANSLATOR_NAME = "GPT-6 Luna"


def model_translations(work):
    """{id: the model's English translation} of the rounds of the translate stage, without
    square brackets."""
    from .llm import folder_answers
    out = {}
    for folder in TRANSLATION_ROUNDS:
        for k, v in folder_answers(os.path.join(work, folder)).items():
            out.setdefault(k, unbracket(" ".join(v.split())))
    return out


def unbracket(text):
    """text without the square brackets of the words that an earlier prompt had the model put in
    them, where the Japanese leaves them unsaid: [I] went to the park."""
    return text.replace("[", "").replace("]", "")


CHECK_VERSION = 4                                       # a cached verdict of an older check is redone
NOT_READ = re.compile(r"[0-9０-９A-Za-zＡ-Ｚａ-ｚ\u3041-\u3096\u3400-\u9fff]")


def _verdict(args):
    text, reading = args
    from .dictcheck import check as dict_check
    if not reading:
        return "empty"
    m = NOT_READ.search(reading)
    if m:
        return f"not read: {m.group()}"                 # a digit, letter, kanji or hiragana left in
    first = None
    for t in kanji_texts(text):                         # digits are checked as kanji numerals
        r = dict_check(_D["kd"], t, reading)
        r = f"dictionary: {r}" if r else (f"parse: {r}" if (r := _D["lx"].passes(t, reading)) else None)
        if r is None:
            return None
        first = first or r
    return first


def check(work, content, jmnedict):
    rows = S.read(os.path.join(work, "sentences.jsonl"))
    first = {k: clean_reading(v) for k, v in answers(os.path.join(work, "read-first")).items()}
    second = {k: clean_reading(v) for k, v in answers(os.path.join(work, "read-second")).items()}
    old = jsonl(os.path.join(work, "checks.jsonl"))
    todo, keys = [], []
    for r in rows:
        k = str(r["id"])
        for src, reading in (("person", r.get("reading")), ("first", first.get(k)), ("second", second.get(k))):
            if reading is None:
                continue
            prev = old.get(k, {}).get(src)
            if prev and prev["reading"] == reading and prev.get("v") == CHECK_VERSION:
                continue
            todo.append((r["text"], reading))
            keys.append((k, src, reading))
    print(f"{len(todo)} readings to check", flush=True)
    if todo:
        _load(content, jmnedict, need=("kd", "lx"))
        t = time.time()
        verdicts = _pool_map(_verdict, todo)
        print(f"checked in {time.time() - t:.0f}s", flush=True)
        for (k, src, reading), v in zip(keys, verdicts):
            old.setdefault(k, {"id": int(k)})[src] = {"reading": reading, "fail": v, "v": CHECK_VERSION}
    S.write(os.path.join(work, "checks.jsonl"), [old[k] for k in sorted(old, key=int)])
    escalate = []
    by_id = {str(r["id"]): r for r in rows}
    c = collections.Counter()
    for k, ch in old.items():
        if "person" in ch:
            c["person"] += 1
            c["person, fails"] += ch["person"]["fail"] is not None
        if "first" in ch:
            c["first"] += 1
            c["first, fails"] += ch["first"]["fail"] is not None
        if "second" in ch:
            c["second"] += 1
            c["second, fails"] += ch["second"]["fail"] is not None
        first_fails = ch.get("first", {}).get("fail")
        second_fails = "second" not in ch or ch["second"]["fail"]
        if first_fails and second_fails and "person" not in ch:
            escalate.append(dict(id=int(k), text=by_id[k]["text"], first=ch["first"], second=ch.get("second")))
    S.write(os.path.join(work, "escalate.jsonl"), escalate)
    for k, v in c.items():
        print(f"{k:20} {v}")
    print(f"escalate.jsonl: {len(escalate)} sentences")
    measure(work, old)


def measure(work, checks):
    """The models against the readings of people, where a sentence has both: how often each model
    reads as the person did, and how the check splits the readings that differ. A person can be
    wrong too; the check fails 0.4% of their readings, mostly mistakes."""
    from .words import reading_chars
    # People write the particles は, へ, を as ハ, ヘ, ヲ; the models write ワ, エ, オ, as the prompt asks.
    spoken = str.maketrans("ハヘヲ", "ワエオ")
    same = lambda a, b: reading_chars(a)[0].translate(spoken) == reading_chars(b)[0].translate(spoken)
    lines = []
    for src in ("first", "second"):
        c = collections.Counter()
        for ch in checks.values():
            if "person" not in ch or src not in ch:
                continue
            p, m = ch["person"]["reading"], ch[src]["reading"]
            agree = same(p, m)
            fails = ch[src]["fail"] is not None
            c["sentences"] += 1
            c["reads as the person" if agree else "reads otherwise"] += 1
            c[("same, check fails" if agree else "otherwise, check fails") if fails else
              ("same, check passes" if agree else "otherwise, check passes")] += 1
        if c["sentences"]:
            n = c["sentences"]
            lines.append(f"{src} model against people, {n} sentences")
            for k in ("reads as the person", "reads otherwise", "otherwise, check fails",
                      "otherwise, check passes", "same, check fails"):
                lines.append(f"  {k:30} {c[k]:>7} ({100 * c[k] / n:.2f}%)")
    if lines:
        text = "\n".join(lines) + "\n"
        open(os.path.join(work, "measure.txt"), "w").write(text)
        print(text)


def rejected(work):
    """The ids of the sentences with no person's reading whose first reading fails."""
    checks = jsonl(os.path.join(work, "checks.jsonl"))
    rows = S.read(os.path.join(work, "sentences.jsonl"))
    out = []
    for r in rows:
        k = str(r["id"])
        ch = checks.get(k, {})
        if r.get("reading"):
            continue
        if "first" not in ch or ch["first"]["fail"]:
            out.append(k)
    return out


def final_reading(row, ch, review):
    """(reading, source) of a sentence."""
    k = str(row["id"])
    if row.get("reading"):
        return row["reading"], "person"
    f, s = ch.get("first"), ch.get("second")
    if f and not f["fail"]:
        return f["reading"], "first model"
    if s and not s["fail"]:
        return s["reading"], "second model"
    if k in review:
        return review[k]["reading"], "review"
    if s and s["reading"]:
        return s["reading"], "second model, failed"
    if f and f["reading"]:
        return f["reading"], "first model, failed"
    return None, "none"


def _link(args):
    row, reading = args
    lx, en, fg = _D["lx"], _D["en"], _D["fg"]
    text = row["text"]
    cut = lx.cut(text, reading) if reading else None
    if not cut:
        return dict(id=row["id"], reading=reading, cut=False, furigana=row.get("furigana"), links=[])
    t, ms, pieces = cut
    links = [[L.word_id, L.how, L.start, L.end, L.text, L.reading, L.candidates, False]
             for L in en.links(t, ms, pieces)]
    names = row.get("names") or []                  # a word in a name is not linked: the name is
    links = [x for x in links if not any(x[2] < e and s < x[3] for s, e, _ in names)]
    links = sorted(links + [[None, "name", s, e, n, None, None, False] for s, e, n in names], key=lambda x: (x[2], -x[3]))
    furigana = row.get("furigana") or fg.sentence(text, pieces)
    return dict(id=row["id"], reading=reading, cut=True, furigana=furigana, links=links)


def index_links(path):
    """{sentence id: (text, [(entry, start, end, checked)])} of an index bundle: the links that the
    people of the Tanaka Corpus made, where they have the characters."""
    con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    out = {i: (text, []) for i, text in con.execute("SELECT id, text FROM sentence")}
    for w, i, s, e, checked in con.execute(
            "SELECT word_id, sentence_id, start, end, checked FROM sentence_word WHERE start IS NOT NULL"):
        out[i][1].append((w, s, e, bool(checked)))
    con.close()
    return out


def add_index_links(out, texts, index):
    """Adds to the links of each sentence of out the links of the index for the entries that no
    link of the bundler names: the words that Sudachi's dictionary cannot make one word (では,
    ために, 一緒に). A link that partly overlaps a word of the bundler, or overlaps a name, is
    left out; one that holds words of the bundler, or lies in one, stays. Gives the number added
    and the number left out."""
    linked = {x[0] for o in out for x in o["links"] if x[0] is not None}
    added = left = 0
    for o in out:
        text, links = index.get(o["id"], (None, []))
        if text != texts[o["id"]]:
            continue
        words = [(x[2], x[3]) for x in o["links"] if x[1] != "name" and x[2] is not None]
        names = [(x[2], x[3]) for x in o["links"] if x[1] == "name"]
        new = []
        for w, s, e, checked in links:
            if w in linked:
                continue
            crosses = any(s < e2 and s2 < e and not (s <= s2 and e2 <= e) and not (s2 <= s and e <= e2)
                          for s2, e2 in words)
            if crosses or any(s < e2 and s2 < e for s2, e2 in names):
                left += 1
                continue
            new.append([w, "tatoeba index", s, e, text[s:e], None, None, checked])
        if new:
            o["links"] = sorted(o["links"] + new, key=lambda x: (x[2], -x[3]))
            added += len(new)
    return added, left


def link(work, content, jmnedict, index=None):
    rows = S.read(os.path.join(work, "sentences.jsonl"))
    checks = jsonl(os.path.join(work, "checks.jsonl"))
    review = jsonl(os.path.join(work, "review.jsonl"))
    names = jsonl(os.path.join(work, "names.jsonl"))
    todo, sources = [], {}
    for r in rows:
        reading, src = final_reading(r, checks.get(str(r["id"]), {}), review)
        sources[r["id"]] = src
        if str(r["id"]) in names:
            r = dict(r, names=names[str(r["id"])]["names"])
        todo.append((r, reading))
    d = _load(content, jmnedict)
    t = time.time()
    out = _pool_map(_link, todo, chunk=100)
    print(f"linked in {time.time() - t:.0f}s", flush=True)
    for x in out:
        x["source"] = sources[x["id"]]
    if index:
        added, left = add_index_links(out, {r["id"]: r["text"] for r in rows}, index_links(index))
        print(f"index links of the entries the bundler does not link: {added} added, {left} left out "
              f"as they cross a word or a name")
    S.write(os.path.join(work, "links.jsonl"), out)
    # the words that only their meaning can tell: a prompt for each
    con = d["en"].con
    gloss = {}

    def senses(w):
        if w not in gloss:
            ss = collections.defaultdict(list)
            for sp, g in con.execute("select s.position, g.text from gloss g join sense s on s.id = g.sense_id "
                                     "where s.word_id = ? order by s.position, g.position", (w,)):
                ss[sp].append(g)
            forms = [f for (f,) in con.execute("select text from written_form where word_id = ? order by position", (w,))]
            # Every gloss of a sense: its last can be the one that fits (to think that, of なんて).
            gloss[w] = ("/".join(forms[:3]), " | ".join("; ".join(v) for _, v in sorted(ss.items())[:4]),
                        sorted(d["en"].pos.get(w, ())))
        return gloss[w]
    by_id = {r["id"]: r for r in rows}
    homs = []
    for x in out:
        for w, how, s, e, text, rd, cands, checked in x["links"]:
            if how != "homograph":
                continue
            sentence = by_id[x["id"]]["text"]
            marked = sentence[:s] + "【" + sentence[s:e] + "】" + sentence[e:]
            lines = []
            for i, c in enumerate(cands, 1):
                forms, ss, pos = senses(c)
                lines.append(f"{i}. {forms} ({', '.join(pos)}): {ss}")
            prompt = HOMOGRAPH_PROMPT.format(marked=marked, reading=x["reading"], word=sentence[s:e],
                                             word_reading=rd, candidates="\n".join(lines))
            homs.append(dict(id=homograph_key(x["id"], s, e), candidates=cands, prompt=prompt))
    S.write(os.path.join(work, "homographs.jsonl"), homs)
    c = collections.Counter(x["source"] for x in out)
    print("readings:", dict(c))
    print("no cut:", sum(not x["cut"] for x in out))
    print("homographs:", len(homs))


def homograph_key(sentence_id, start, end):
    """The key of the homograph at start..end of a sentence: by its characters, which other
    links of the sentence do not move."""
    return f"{sentence_id}:{start}-{end}"


def homograph_prompts(work):
    return {h["id"]: h["prompt"] for h in S.read(os.path.join(work, "homographs.jsonl"))}


def build(work, content, a):
    rows = S.read(os.path.join(work, "sentences.jsonl"))
    links = {x["id"]: x for x in S.read(os.path.join(work, "links.jsonl"))}
    homs = {h["id"]: h for h in S.read(os.path.join(work, "homographs.jsonl"))} \
        if os.path.exists(os.path.join(work, "homographs.jsonl")) else {}
    chosen = answers(os.path.join(work, "choose"))
    machine = model_translations(work)
    path = os.path.join(work, "bundle.db")
    tmp = path + ".tmp"
    if os.path.exists(tmp):
        os.remove(tmp)
    con = sqlite3.connect(tmp)
    con.executescript(CREATE_BUNDLE_TABLES)
    con.execute("INSERT INTO bundle VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (a.id, a.title, a.version, a.licence, a.attribution, a.url, a.sentence_url, a.role))
    c = collections.Counter()
    for r in rows:
        x = links.get(r["id"])
        if not x:
            continue
        c["sentences"] += 1
        c[f"reading: {x['source']}"] += 1
        if x["furigana"] and S.furigana_text(x["furigana"]) != r["text"]:
            c["furigana that do not spell the sentence (dropped)"] += 1
            x["furigana"] = None
        c["with furigana"] += bool(x["furigana"])
        c["no cut"] += not x["cut"]
        con.execute("INSERT INTO sentence VALUES (?, ?, ?, ?)", (r["id"], r["text"], x["furigana"], r.get("author")))
        translations = r.get("translations") or []
        if str(r["id"]) in machine:                 # the literal one first: the app shows the first
            translations = [dict(language="eng", text=machine[str(r["id"])], author=TRANSLATOR_NAME)] + translations
            c["machine translations"] += 1
        for i, t in enumerate(translations, 1):
            con.execute("INSERT INTO translation VALUES (?, ?, ?, ?, ?)",
                        (r["id"], i, t["language"], t["text"], t.get("author")))
            c["translations"] += 1
        position = 0
        for w, how, s, e, text, rd, cands, checked in x["links"]:
            if how == "homograph":
                k = homograph_key(r["id"], s, e)
                ans = (chosen.get(k) or "").strip()
                if ans.isdigit() and 1 <= int(ans) <= len(cands):
                    w, how = cands[int(ans) - 1], "homograph, chosen"
                elif ans == "0":
                    w, how = None, "homograph, none fits"
                else:
                    how = "homograph, not chosen: most frequent"
            c[f"words: {how}"] += 1
            if how == "name":
                con.execute("INSERT OR IGNORE INTO sentence_name VALUES (?, ?, ?)", (r["id"], s, e))
                c["names"] += 1
                continue
            if w is None:
                continue
            position += 1
            con.execute("INSERT INTO sentence_word VALUES (?, ?, ?, NULL, ?, ?, ?)",
                        (w, r["id"], position, s, e, int(checked)))
            c["links"] += 1
        c["sentences with no link"] += position == 0
    con.commit()
    con.execute(f"PRAGMA user_version = {BUNDLE_SCHEMA_VERSION}")
    con.execute(f"PRAGMA application_id = {BUNDLE_APPLICATION_ID}")
    con.commit()
    con.execute("ANALYZE")
    con.execute("VACUUM")
    con.close()
    os.replace(tmp, path)
    lines = [f"{a.title}, version {a.version}", ""]
    for k in sorted(c, key=lambda k: (not k.startswith("sentences"), k)):
        lines.append(f"{k:50} {c[k]:>9}")
    report = "\n".join(lines) + "\n"
    open(os.path.join(work, "report.txt"), "w").write(report)
    print(report)


def name_prompts(rows, before=8, after=2):
    """{id: the prompt that asks for the names of a sentence}, with the sentences around it in the
    same episode as context; a source without episodes gives none."""
    from .llm import NAMES_PROMPT
    line = lambda r: (f"（{r['speaker']}）" if r.get("speaker") else "") + r["text"]
    out = {}
    for n, r in enumerate(rows):
        ep = r.get("episode")
        near = lambda rs: [line(x) for x in rs if ep is not None and x.get("episode") == ep] or ["(none)"]
        out[str(r["id"])] = NAMES_PROMPT.format(before="\n".join(near(rows[max(0, n - before):n])),
                                                line=r["text"], after="\n".join(near(rows[n + 1:n + 1 + after])))
    return out


def translation_prompt(text, names=(), genders=None):
    """The translation prompt of the sentence text, with its proper names, as [[start, end, name]],
    between ［ and ］ and the rule that says what they are, and the genders of those that the cast
    gives as female or male ({name: gender}). With no names, the prompt is the sentence alone."""
    from .llm import NAMES_RULE, TRANSLATION_PROMPT
    marked = text
    for start, end, _ in sorted(names, reverse=True):
        marked = marked[:start] + "［" + marked[start:end] + "］" + marked[end:]
    known = []
    for _, _, name in names:
        gender = (genders or {}).get(name)
        if gender in ("female", "male") and f"{name} {gender}" not in known:
            known.append(f"{name} {gender}")
    return TRANSLATION_PROMPT.format(sentence=marked, names=NAMES_RULE if names else "",
                                     genders=f"Genders: {', '.join(known)}\n" if known else "")


CAST_LINES = 8                                          # lines of a name that the cast prompt shows
CAST_GENDERS = ("female", "male", "person", "other")


def cast_prompts(rows, names):
    """{name: the cast prompt}: for each proper name of names ({id: [[start, end, name]]}), its
    first lines (rows: {id: sentence}), with the name marked and the speaker where known."""
    from .llm import CAST_PROMPT
    lines = collections.defaultdict(list)
    for i in sorted(names):
        for start, end, name in names[i]:
            if len(lines[name]) < CAST_LINES:
                r = rows[i]
                line = r["text"][:start] + "［" + name + "］" + r["text"][end:]
                lines[name].append(f"- {r.get('speaker') or '(not said)'}: {line}")
    return {name: CAST_PROMPT.format(name=name, lines="\n".join(ls)) for name, ls in lines.items()}


def cast_gender(answer):
    """The gender of a cast answer, or None if it is not one of CAST_GENDERS."""
    word = (answer or "").strip().strip(".").lower()
    return word if word in CAST_GENDERS else None


def name_spans(text, answer):
    """The names that an answer marks in text, as [[start, end, name]], or None when the answer,
    without its marks, is not the text."""
    s = (answer or "").strip().splitlines()[0] if (answer or "").strip() else ""
    spans, plain, start = [], "", None
    for c in s:
        if c == "［":
            start = len(plain)
        elif c == "］" and start is not None:
            spans.append([start, len(plain), plain[start:]])
            start = None
        else:
            plain += c
    return spans if plain == text else None
