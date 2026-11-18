"""Check a model's katakana reading of a sentence against the dictionary.

usage: python3 -I validate.py content.db WORK [MODEL ...] [--jmnedict JMnedict.xml.gz]

A reading that fails is checked again with names as pieces too: the name readings of the kanji
(character_nanori, from KANJIDIC2), and with --jmnedict JMnedict.xml.gz the names of JMnedict.
So a name that no dictionary lists can pass kanji by kanji, and a listed name passes whole.

The reading is aligned to the sentence: kana in the sentence must appear in the reading (は may
be ワ, へ may be エ, を may be オ), and each run of kanji must take a reading that the dictionary
allows. A run of kanji is cut into pieces, where a piece is the kanji of a JMdict written form
(with the readings of the word) or a single kanji (with its KANJIDIC readings as well).

  loose     any cut of the run into pieces will do
  rank<=T   a word of rank T or better counts as 1 piece, and the cut must use the fewest
            pieces, so 水分 (rank 7371) must be read as スイブン, not as 水 + 分 (ミズブン).
            A rarer word counts as many pieces as it has kanji, so it neither forces its
            reading nor stops a cut (三匹 can be サン + ビキ). When kana follow the run, its
            last kanji may also stand alone, as the stem of a word that the kana inflect
            (夜見た is 夜 + 見た, though 夜見 is a word), unless the kana is a particle
            that follows nouns (水分を is still 水分).
            Numbers and counters: a word made only of numerals counts as many pieces as it
            has, so 二八一八 may be read digit by digit (ニハチイチハチ), and after a number
            (3日間, 三ヶ月間) the first kanji of the run may stand alone as the counter
            (日 + 間, 月 + 間), though 日間 and 月間 are words.

Sound changes: a reading may voice its first kana (rendaku), and a ク or キ before a カ-row kana,
or a ツ or チ before a カ-, サ-, タ- or ハ-row kana, may become ッ (with ハ becoming パ), at the end
of a piece or inside it (屋上緑化 オクジョウリョクカ is also オクジョウリョッカ).

A reading that holds kanji or does not align is rejected by both. The benchmark mode checks
the predictions of each full run and prints how the checks split the right and wrong rows.
"""
import json, sqlite3, sys, collections, functools, re, unicodedata

def kata(s):
    return "".join(chr(ord(c) + 0x60) if "ぁ" <= c <= "ゖ" else c for c in s)

FOLD = str.maketrans("ヂヅヲヮヵヶ", "ジズオワカケ")

def norm(s):
    return kata(unicodedata.normalize("NFKC", s)).translate(FOLD)

def is_kana(c):
    return "ぁ" <= c <= "ゖ" or "ァ" <= c <= "ヺ" or c == "ー"

def is_kanji(c):
    return "一" <= c <= "鿿" or "㐀" <= c <= "䶿" or c in "々〆"

def is_punct(c):
    cat = unicodedata.category(c)
    return cat[0] in "PZ" or c in "・〜～…" or cat == "So"

ANCHOR = {"ハ": {"ハ", "ワ"}, "ヘ": {"ヘ", "エ"}, "オ": {"オ"}, "ー": None,
          "ヶ": {"カ", "コ", "ガ", "ケ"}}
VOWEL = {}
for row, v in [("アカガサザタダナハバパマヤャラワァ", "ア"), ("イキギシジチニヒビピミリィ", "イ"),
               ("ウクグスズツヌフブプムユュルゥ", "ウ"), ("エケゲセゼテデネヘベペメレェ", "エ"),
               ("オコゴソゾトドノホボポモヨョロォ", "オ")]:
    for c in row: VOWEL[c] = v
VOICE = dict(zip("カキクケコサシスセソタチツテトハヒフヘホ", "ガギグゲゴザジズゼゾダヂヅデドバビブベボ"))
SEMI = dict(zip("ハヒフヘホ", "パピプペポ"))
NUMERALS = set("〇一二三四五六七八九十百千万億兆")
GEMINATE = {"ク": "カキクケコ", "キ": "カキクケコ",
            "ツ": "カキクケコサシスセソタチツテトハヒフヘホ", "チ": "カキクケコサシスセソタチツテトハヒフヘホ"}


def align(text, reading):
    """The readings of the kanji runs of a written form, or None if its kana do not match."""
    parts, runs, i = [], [], 0
    while i < len(text):
        if is_kanji(text[i]):
            j = i
            while j < len(text) and is_kanji(text[j]): j += 1
            parts.append("(.+?)" if j < len(text) else "(.+)"); runs.append(text[i:j]); i = j
        else:
            parts.append(re.escape(norm(text[i]))); i += 1
    if not runs or len(runs) > 3:
        return None
    m = re.fullmatch("".join(parts), norm(reading))
    return list(zip(runs, m.groups())) if m else None


def jmnedict_names(path):
    """Each (written form, reading) of the names of JMnedict. The DTD's entities are name types,
    which the check does not use, so each is kept as its name."""
    import gzip, io, xml.etree.ElementTree as ET
    body = gzip.open(path).read().decode("utf-8").split("]>", 1)[1]
    body = re.sub(r"&([A-Za-z][\w-]*);",
                  lambda m: m.group(0) if m.group(1) in ("amp", "lt", "gt", "quot", "apos") else m.group(1),
                  body)
    for _, e in ET.iterparse(io.StringIO(body)):
        if e.tag != "entry":
            continue
        kebs = [k.text for k in e.iter("keb")]
        for r in e.iter("r_ele"):
            for k in [x.text for x in r.iter("re_restr")] or kebs:
                yield k, r.findtext("reb")
        e.clear()


class Dictionary:
    def __init__(self, path, jmnedict=None):
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
        self.word = collections.defaultdict(set)     # kanji string -> readings, from words
        segs = collections.defaultdict(list)
        for wf, rd, text, start, length, kana in con.execute(
                "select f.written_form_id, f.reading_id, w.text, f.start, f.length, f.kana "
                "from furigana f join written_form w on w.id = f.written_form_id "
                "order by f.written_form_id, f.reading_id, f.position"):
            segs[(wf, rd, text)].append((start, length, kana))
        for (_, _, text), ss in segs.items():
            # the reading of each maximal run of kanji in the written form
            i = 0
            while i < len(text):
                if not is_kanji(text[i]):
                    i += 1; continue
                j = i
                while j < len(text) and is_kanji(text[j]): j += 1
                inside = [s for s in ss if s[0] >= i and s[0] + s[1] <= j]
                if sum(s[1] for s in inside) == j - i:
                    self.word[text[i:j]].add(norm("".join(s[2] for s in inside)))
                i = j
        # The furigana miss many readings (彼方 かなた, 水面 みなも), so also align each written
        # form with each reading of its word: its kana must match, its kanji runs take the rest.
        for text, reading in con.execute(
                "select w.text, r.text from written_form w join reading r on r.word_id = w.word_id"):
            for run, g in align(text, reading) or ():
                self.word[run].add(g)
        self.word = {k: rs | {v for r in rs for v in self.variants(r)} for k, rs in self.word.items()}
        self.char = collections.defaultdict(set)     # kanji -> KANJIDIC readings (stems)
        for cp, text in con.execute("select character_id, text from character_reading"):
            stem = norm(text.strip("-").split(".")[0])
            if stem:
                self.char[chr(cp)] |= {stem} | self.variants(stem)
        # Names, for a second try: the name readings of kanji (nanori), and the names of JMnedict.
        self.name = collections.defaultdict(set)
        for cp, text in con.execute("select character_id, text from character_nanori"):
            self.name[chr(cp)].add(norm(text))
        for text, reading in jmnedict_names(jmnedict) if jmnedict else ():
            for run, g in align(text, reading) or ():
                self.name[run].add(g)
        self.name = {k: rs | {v for r in rs for v in self.variants(r)} for k, rs in self.name.items()}
        # spell ー in the dictionary's readings as in the model's (炒飯 チャーハン is チャアハン)
        self.word = {k: {long_vowels(r) for r in rs} for k, rs in self.word.items()}
        self.name = {k: {long_vowels(r) for r in rs} for k, rs in self.name.items()}
        self.longest = max(len(k) for k in list(self.word) + list(self.name))
        self.rank = {}                               # kanji run -> best rank of a word with it
        for text, r in con.execute(
                "select w.text, min(f.rank) from written_form w "
                "join written_form_frequency f on f.written_form_id = w.id group by w.text"):
            runs = re.findall("[\u3400-\u4dbf\u4e00-\u9fff々〆]+", text)
            if len(runs) == 1 and len(runs[0]) > 1:
                self.rank[runs[0]] = min(r, self.rank.get(runs[0], r))

    def cost(self, k, T):
        """1 for a single kanji or a word of rank T or better, else its length. A word of
        numerals only (二八, 一八) is its length too: any cut of a number is as good."""
        if len(k) > 1 and all(c in NUMERALS for c in k):
            return len(k)
        return 1 if len(k) == 1 or self.rank.get(k, 10**9) <= T else len(k)

    @staticmethod
    def variants(r):
        """Rendaku at the start, a small ッ for a final ツ, チ, ク or キ, and ッ inside the
        reading where two pieces of a compound join (緑化 リョクカ, リョッカ)."""
        forms = {r}
        for i in range(len(r) - 1):
            if r[i + 1] in GEMINATE.get(r[i], ""):
                nxt = SEMI.get(r[i + 1], r[i + 1])
                forms |= {f[:i] + "ッ" + nxt + f[i + 2:] for f in forms}
        out = set(forms)
        for f in forms:
            if f[0] in VOICE: out.add(VOICE[f[0]] + f[1:])
            if f[0] in SEMI: out.add(SEMI[f[0]] + f[1:])
            if len(f) > 1 and f[-1] in "ツチクキ": out.add(f[:-1] + "ッ")
            if f.endswith("ジュウ"): out |= {f[:-1] + "ッ", f[:-2] + "ッ"}  # 十分 ジュップン, ジップン
        return out - {r}

    def pieces(self, run, i, prev, names=False, single_names=True):
        """(length, readings) of each piece that starts at run[i]. With names, a piece also takes
        the readings of the names; a single kanji only with single_names."""
        for n in range(1, min(self.longest, len(run) - i) + 1):
            k = run[i:i + n]
            rs = set(self.word.get(k, ()))
            if names and (n > 1 or single_names):
                rs |= self.name.get(k, set())
            if n == 1:
                c = k if k != "々" else prev
                rs |= self.char.get(c, set())
                if k == "々":
                    rs |= {v for r in self.word.get(prev, set()) | self.char.get(prev, set())
                           for v in self.variants(r)} if prev else set()
            if rs:
                yield n, rs

    @functools.lru_cache(maxsize=200000)
    def fewest(self, run, T):
        """The least cost of a cut of run into pieces (None if it cannot be cut)."""
        best = [0] + [None] * len(run)
        for i in range(len(run)):
            if best[i] is None: continue
            for n, _ in self.pieces(run, i, run[i - 1] if i else ""):
                c = best[i] + self.cost(run[i:i + n], T)
                if best[i + n] is None or c < best[i + n]:
                    best[i + n] = c
        return best[len(run)]


def long_vowels(s):
    """Spell ー as the dictionary does: ウ after an オ-row kana, イ after an エ-row one, else the
    vowel (シュー is シュウ, ケー is ケイ, カー is カア)."""
    o = []
    for c in s:
        if c == "ー" and o and o[-1] in VOWEL:
            v = VOWEL[o[-1]]
            c = {"オ": "ウ", "エ": "イ"}.get(v, v)
        o.append(c)
    return "".join(o)


def tokens(sentence):
    """The sentence as ('kana', c), ('kanji', run) and ('any', text) tokens."""
    out, i, s = [], 0, unicodedata.normalize("NFKC", sentence)
    while i < len(s):
        c = s[i]
        if is_kanji(c):
            j = i
            while j < len(s) and is_kanji(s[j]): j += 1
            out.append(("kanji", s[i:j])); i = j
        elif c in "ヶヵ":
            out.append(("kana", "ヶ")); i += 1
        elif is_kana(c):
            out.append(("kana", norm(c))); i += 1
        elif is_punct(c):
            i += 1
        else:
            j = i
            while j < len(s) and not (is_kana(s[j]) or is_kanji(s[j]) or is_punct(s[j])): j += 1
            out.append(("any", s[i:j])); i = j
    return out


def check(d, sentence, reading, T=None, names=False):
    """None if the reading passes, or why it fails. T is the rank of the rule; None is loose.
    With names, a reading that fails is tried again with the names as pieces too; a name never
    counts as 1 piece, so it can allow a reading but not force one."""
    r = check1(d, sentence, reading, T, False)
    if r and names and r == "does not align":
        r2 = check1(d, sentence, reading, T, True)
        return None if r2 is None else r
    return r


def check1(d, sentence, reading, T, names):
    out = long_vowels("".join(c for c in norm(reading) if not is_punct(c)))
    if not out:
        return "empty"
    if any(is_kanji(c) for c in out):
        return "kanji in the reading"
    toks = tokens(sentence)
    L = len(out)

    def run_ends(run, p, before_kana, after_number):
        """Positions in out where run, read from p, can end. A run with a number inside may
        also be read as the kanji before the number, the number, and the rest after it with
        its counter first (下四桁 シモ + ヨン + ケタ, though 四桁 is ヨケタ)."""
        ends = cut_ends(run, p, before_kana, after_number)
        a = next((i for i, c in enumerate(run) if c in NUMERALS), None)
        if T is None or a is None:
            return ends
        b = a
        while b < len(run) and run[b] in NUMERALS: b += 1
        if b == len(run):                           # no counter after the number
            return ends
        for q in cut_ends(run[:a], p, False, after_number) if a else {p}:
            for q2 in cut_ends(run[a:b], q, False, False):
                ends |= run_ends(run[b:], q2, before_kana, True)
        return ends

    def cut_ends(run, p, before_kana, after_number):
        need = d.fewest(run, T) if T is not None else None
        strict = need is not None                   # a run with no cut falls back to loose
        stem = (d.fewest(run[:-1], T) if strict and before_kana and len(run) > 1 else None)
        head = (d.fewest(run[1:], T) if strict and after_number and len(run) > 1 else None)
        both = (d.fewest(run[1:-1], T) if head is not None and stem is not None and len(run) > 2
                else None)                          # 3日間続いた: 日 + 間 + 続
        top = max(need, (stem or 0) + 1, (head or 0) + 1, (both or 0) + 2) if strict else None
        ends = set()
        stack = [(0, p, 0, 0, 0)]
        seen = set()
        while stack:
            i, q, k, last, first = stack.pop()
            if (i, q, k, last, first) in seen: continue
            seen.add((i, q, k, last, first))
            if i == len(run):
                if (not strict or k == need or (stem is not None and last == 1 and k == stem + 1)
                        or (head is not None and first == 1 and k == head + 1)
                        or (both is not None and first == 1 and last == 1 and k == both + 2)):
                    ends.add(q)
                continue
            # a lone kanji before its inflection (安く, 高すぎる) is no name: no name reading there
            for n, rs in d.pieces(run, i, run[i - 1] if i else "", names, not before_kana):
                k2 = k + (d.cost(run[i:i + n], T) if strict else 0)
                if strict and k2 > top: continue
                for r in rs:
                    if out.startswith(r, q):
                        stack.append((i + n, q + len(r), k2, n, first or n))
        return ends

    @functools.lru_cache(maxsize=None)
    def go(t, p):
        if t == len(toks):
            return p == L
        kind, v = toks[t]
        if kind == "kana":
            if p < L:
                c = out[p]
                ok = ANCHOR.get(v, {v})
                if v == "ー" and p:
                    pv = VOWEL.get(out[p - 1], "")
                    ok = {"ー", pv, {"オ": "ウ", "エ": "イ"}.get(pv, pv)}
                if c in ok or (c == "ー" and p and VOWEL.get(out[p - 1]) == VOWEL.get(v)):
                    if go(t + 1, p + 1): return True
            # a small kana or ー that the reading leaves out
            return v in "ーッ" and go(t + 1, p)
        if kind == "any":
            return any(go(t + 1, q) for q in range(p, min(L, p + 4 * len(v) + 6) + 1))
        # kana that can inflect the last kanji (見た, 代わり), not a particle after a noun (水分を)
        before_kana = (t + 1 < len(toks) and toks[t + 1][0] == "kana"
                       and toks[t + 1][1] not in NOUN_NEXT)
        # the counter after a number (3日間, 三ヶ月間), whose first kanji may stand alone
        after_number = t > 0 and (toks[t - 1] == ("kana", "ヶ")
                                  or (toks[t - 1][0] == "any" and toks[t - 1][1][-1].isdigit()))
        return any(go(t + 1, q) for q in run_ends(v, p, before_kana, after_number))

    return None if go(0, 0) else "does not align"


NOUN_NEXT = set(norm("をがはのもへやとでだにな")) | {"ヶ"}

MODES = {"loose": (None, False), "loose+names": (None, True),
         "word": (10**9, False), "word+names": (10**9, True)}


def main():
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("db"); ap.add_argument("work"); ap.add_argument("models", nargs="*")
    ap.add_argument("--jmnedict")
    a = ap.parse_args()
    db, work, models = a.db, a.work, a.models
    d = Dictionary(db, a.jmnedict)
    import glob
    paths = sorted(glob.glob(f"{work}/full/*/eval/details/all.jsonl"))
    if models:
        paths = [p for p in paths if p.split("/")[-4] in models]
    for path in paths:
        name = path.split("/")[-4]
        tally = collections.Counter()
        with open(f"{work}/full/{name}/validate.jsonl", "w") as o:
            for line in open(path):
                x = json.loads(line)
                right = x["target_exact"]
                junk = not right and (not x["prediction_yomi"] or x["sentence_kana_cer"] > 0.3)
                kind = "right" if right else "breakdown" if junk else "misread"
                tally[kind] += 1
                res = {m: check(d, x["text"], x["prediction_yomi"] or "", T, nm)
                       for m, (T, nm) in MODES.items()}
                for m, r in res.items():
                    tally[(kind, m)] += r is not None
                o.write(json.dumps({"key": x["key"], "kind": kind, **res}, ensure_ascii=False) + "\n")
        print(f"\n{name}   rows rejected, by rule")
        print(f"  {'':10} {'rows':>6}" + "".join(f"{m:>14}" for m in MODES))
        for kind in ("right", "breakdown", "misread"):
            if tally[kind]:
                print(f"  {kind:10} {tally[kind]:6}" + "".join(f"{tally[(kind, m)]:14}" for m in MODES))


if __name__ == "__main__":
    main()
