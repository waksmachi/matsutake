"""The words of a sentence, from Sudachi's parse (mode C) and a reading of the sentence.

A piece is 1 word of the parse, or neighbouring words whose text is a JMdict written form with
kanji (二十 + 日 = 二十日). A piece takes any reading that Sudachi or JMdict lists for it; an
inflected word takes the readings of its dictionary form, inflected the way Sudachi inflects it
(燃やし: もやす -> モヤシ). Names, numbers, counters, unknown words, and a single kanji that Sudachi
cut from a longer run of kanji may also be read kanji by kanji, with KANJIDIC2 and nanori.

`Lexicon.passes` checks a reading: some cut of the sentence into pieces must spell it, with any
merge allowed. `Lexicon.cut` gives the words of a reading: the cut with the fewest pieces, where a
merge takes in no particle or auxiliary (彼の stays 彼 + の, 変わった stays 変わっ + た) and makes no
JMdict expression (良くなる stays 良く + なる), unless only such a merge spells the reading.
"""
import collections
import functools
import os
import sqlite3
import unicodedata

from sudachipy import Dictionary as SudachiDictionary, SplitMode

from .dictcheck import is_kana, is_kanji, is_punct, kata, long_vowels, norm

MERGE = 6                                       # most words in a merge
GRAMMAR = ("助詞", "助動詞")
E_TO_U = dict(zip("えけげせぜてでねべぺめれ", "うくぐすずつづぬぶぷむる"))


def R(s):
    """A reading as the dictionary compares it: katakana, ー as its vowel, ヲ as オ."""
    return long_vowels(norm(s))


def reading_chars(reading):
    """The reading, punctuation dropped, as R spells it, and the raw characters of each of its
    characters (for furigana)."""
    out, raw = [], []
    for c in reading:
        for ch in unicodedata.normalize("NFKC", c):
            if is_punct(ch):
                continue
            out.append(norm(ch))
            raw.append(ch)
    return long_vowels("".join(out)), raw


class Text:
    """A sentence, NFKC character by character, with the index in the sentence of each
    character of the normalized text."""

    def __init__(self, text):
        self.text = text
        chars, self.orig = [], []
        for i, c in enumerate(text):
            for ch in unicodedata.normalize("NFKC", c):
                chars.append(ch)
                self.orig.append(i)
        self.norm = "".join(chars)

    def span(self, b, e):
        """The characters of the sentence that the normalized characters b..e come from."""
        return self.orig[b], self.orig[e - 1] + 1


def particles(surface, readings):
    """は as ワ and へ as エ, where the text has them."""
    out = set(readings)
    for x, k, v in (("は", "ハ", "ワ"), ("へ", "ヘ", "エ")):
        if x in surface:
            out |= {r.replace(k, v) for r in out}
    return out


def inflect(r, lemma, form):
    """r, a reading of a dictionary form, inflected as lemma (its reading) inflects to form."""
    p = 0
    while p < min(len(lemma), len(form)) and lemma[p] == form[p]:
        p += 1
    x, y = lemma[p:], form[p:]
    return r[:len(r) - len(x)] + y if r.endswith(x) else None


class Piece(collections.namedtuple("Piece", "i j text reading raw by_char start end")):
    """Words i..j of the parse, their text, the reading they take (as R spells it, and raw), and
    the characters of the sentence they cover."""


class Stub:
    """A word of a fine cut, in the place of a morpheme of Sudachi's parse: the Sudachi entry
    that fits it, if any, at its place in the sentence."""

    def __init__(self, surface, entry, reading, begin, end):
        self._s, self._e, self._r, self._b, self._end = surface, entry, reading, begin, end

    def surface(self):
        return self._s

    def begin(self):
        return self._b

    def end(self):
        return self._end

    def reading_form(self):
        return self._e.reading_form() if self._e else self._r

    def part_of_speech(self):
        return self._e.part_of_speech() if self._e else ("名詞", "普通名詞", "一般", "*", "*", "*")

    def dictionary_form(self):
        return self._e.dictionary_form() if self._e else self._s

    def normalized_form(self):
        return self._e.normalized_form() if self._e else self._s

    def is_oov(self):
        return self._e is None

    def split(self, mode):
        return []


class Lexicon:
    def __init__(self, kd, content_db):
        """kd: the dictcheck.Dictionary of content.db, for the readings of kanji and names."""
        self.kd = kd
        self.sd = SudachiDictionary(dict="full")
        self.tok = self.sd.tokenizer()
        self.jm = collections.defaultdict(set)          # JMdict written forms with kanji
        con = sqlite3.connect(f"file:{content_db}?mode=ro", uri=True)
        for text, rd in con.execute(
                "select w.text, r.text from written_form w join reading r on r.word_id = w.word_id"):
            if any(is_kanji(c) for c in text):
                self.jm[unicodedata.normalize("NFKC", text)].add(R(rd))
        # written forms all of whose entries are expressions (良くなる, 問題ない): no merge into them
        exp = {w for (w,) in con.execute("select distinct s.word_id from sense s join sense_tag st on "
                                         "st.sense_id = s.id join tag t on t.id = st.tag_id where t.name = 'exp'")}
        forms = collections.defaultdict(set)
        for w, text in con.execute("select word_id, text from written_form"):
            forms[unicodedata.normalize("NFKC", text)].add(w)
        self.expressions = {t for t, ws in forms.items() if ws <= exp}

    def parse(self, text):
        """The words of the parse (mode C) of a Text, punctuation left out."""
        return [m for m in self.tok.tokenize(text.norm, SplitMode.C)
                if not all(is_punct(c) for c in m.surface())]

    @functools.lru_cache(maxsize=None)
    def lemma_reading(self, dform, pos0, form):
        """Sudachi's reading of a dictionary form: the one closest to the inflected reading."""
        rs = [R(m.reading_form()) for m in self.sd.lookup(dform) if m.part_of_speech()[0] == pos0]
        return max(rs, key=lambda r: len(os.path.commonprefix([r, form])), default=None)

    def dictionary_forms(self, m):
        """(dictionary form, lemma reading, inflected reading) of each Sudachi entry of the text
        of m that inflects, and of m itself."""
        out = set()
        for x in [m] + list(self.sd.lookup(m.surface())):
            df, form = x.dictionary_form(), R(x.reading_form())
            if df == x.surface() or not form:
                continue
            lem = self.lemma_reading(df, x.part_of_speech()[0], form)
            if lem:
                out.add((df, lem, form))
        return out

    def lemmas(self, m, reading):
        """(dictionary form, lemma reading, inflected reading) for mapping a word read `reading`
        to its entry: the parsed word's own, if it inflects to that reading; else those of the
        other Sudachi entries of its text that do, modern before classical (良い is not 良し)."""
        own = [x for x in self._forms_of(m) if x[2] == reading]
        if own or (m.dictionary_form() == m.surface() and R(m.reading_form()) == reading):
            return set(own)
        out, classical = set(), set()
        for x in self.sd.lookup(m.surface()):
            df, form = x.dictionary_form(), R(x.reading_form())
            if df == x.surface() or form != reading:
                continue
            lem = self.lemma_reading(df, x.part_of_speech()[0], form)
            if lem:
                (classical if x.part_of_speech()[4].startswith("文語") else out).add((df, lem, form))
        return out or classical

    def _forms_of(self, m):
        df, form = m.dictionary_form(), R(m.reading_form())
        if df == m.surface() or not form:
            return []
        lem = self.lemma_reading(df, m.part_of_speech()[0], form)
        return [(df, lem, form)] if lem else []

    def inflected_jm(self, prefix, m):
        """Readings of JMdict entries for prefix + the dictionary form of m, inflected as m. A
        potential verb (隠せる) takes the readings of its verb (隠す)."""
        out = set()
        for df, lem, form in self.dictionary_forms(m):
            full = prefix + df
            for r in self.jm.get(full, ()):
                x = inflect(r, lem, form)
                if x:
                    out.add(x)
            if len(df) >= 2 and df.endswith("る") and df[-2] in E_TO_U:
                base = prefix + df[:-2] + E_TO_U[df[-2]]
                for r in self.jm.get(base, ()):
                    u = kata(E_TO_U[df[-2]])
                    if r.endswith(u):
                        x = inflect(r[:-1] + kata(df[-2]) + "ル", lem, form)
                        if x:
                            out.add(x)
        return out

    def word_readings(self, m):
        sf = m.surface()
        rs = {R(x.reading_form()) for x in self.sd.lookup(sf) if x.reading_form()} | {R(m.reading_form())}
        rs |= self.jm.get(sf, set())
        rs |= self.inflected_jm("", m)
        if sf[-1] in "はへ" and m.part_of_speech()[0] in ("助詞", "感動詞"):
            rs |= {r[:-1] + {"は": "ワ", "へ": "エ"}[sf[-1]] for r in rs}
        return {r for r in rs if r}

    @staticmethod
    def relaxed(m):
        """Names, numbers, counters and unknown words may be read kanji by kanji."""
        pos = m.part_of_speech()
        return m.is_oov() or pos[1] in ("固有名詞", "数詞") or pos[2] == "助数詞" or pos[3] == "助数詞"

    def pieces(self, ms):
        """(i, j, readings, by_char, grammar) of each piece; grammar: a merge that takes in a
        particle or an auxiliary."""
        out = []
        kanji_word = [any(is_kanji(c) for c in m.surface()) for m in ms]
        for i, m in enumerate(ms):
            rs = self.word_readings(m)
            sf = m.surface()
            by_char = self.relaxed(m) or not any(r != sf for r in rs)
            if self.relaxed(m):
                rs |= self.kd.name.get(sf, set())
            if len(sf) == 1 and is_kanji(sf) and ((i and kanji_word[i - 1]) or (i + 1 < len(ms) and kanji_word[i + 1])):
                by_char = True                      # 縦 + 桟, 海蝕 + 崖: a compound Sudachi lacks
            out.append((i, i + 1, frozenset(rs), by_char, False))
            for j in range(i + 2, min(len(ms), i + MERGE) + 1):
                text = "".join(x.surface() for x in ms[i:j])
                if len(text) > 16:
                    break
                rs = set(self.jm.get(text, ()))
                rs |= self.inflected_jm("".join(x.surface() for x in ms[i:j - 1]), ms[j - 1])
                if rs:
                    last = ms[j - 1]
                    df = "".join(x.surface() for x in ms[i:j - 1]) + last.dictionary_form()
                    grammar = (any(x.part_of_speech()[0] in GRAMMAR for x in ms[i:j])
                               or text in self.expressions or df in self.expressions)
                    out.append((i, j, frozenset(particles(text, rs)), False, grammar))
        return out

    def char_ends(self, surface, out, p):
        """Ends in out of surface read char by char from p."""
        P = len(out)
        ends = {p}
        for c in surface:
            nxt = set()
            for q in ends:
                if is_kanji(c):
                    rs = self.kd.char.get(c, set()) | self.kd.name.get(c, set())
                    rs |= {R(x.reading_form()) for x in self.sd.lookup(c) if x.reading_form()}
                elif c in "ヶヵ":
                    rs = set("カコガケ")
                elif is_kana(c):
                    rs = {R(c)}
                else:                               # digits, Latin: a few kana each
                    nxt |= set(range(q, min(P, q + 6) + 1))
                    continue
                nxt |= {q + len(r) for r in rs if out.startswith(r, q)}
                if c in "ーッっ":
                    nxt.add(q)
            ends = nxt
        return ends

    def _search(self, ms, out, allow_grammar):
        """The fewest pieces that spell out: {(i, p): (pieces, back)}."""
        n, P = len(ms), len(out)
        by_start = collections.defaultdict(list)
        for x in self.pieces(ms):
            if allow_grammar or not x[4]:
                by_start[x[0]].append(x)
        best = {(0, 0): (0, None)}
        for i in range(n):
            for p in sorted(q for (a, q) in list(best) if a == i):
                k = best[(i, p)][0]
                for _, j, rs, by_char, _ in by_start[i]:
                    sf = "".join(x.surface() for x in ms[i:j])
                    ends = {p + len(r): False for r in rs if out.startswith(r, p)}
                    if by_char:
                        for q in self.char_ends(sf, out, p):
                            ends.setdefault(q, True)
                    for q, bc in ends.items():
                        if (j, q) not in best or k + 1 < best[(j, q)][0]:
                            best[(j, q)] = (k + 1, (i, p, bc))
        return best

    def passes(self, sentence, reading):
        """None if some cut of the sentence spells the reading, any merge allowed, else why not."""
        out, _ = reading_chars(reading)
        if not out:
            return "empty"
        ms = self.parse(Text(sentence))
        return None if (len(ms), len(out)) in self._search(ms, out, True) else "does not align"

    def cut(self, sentence, reading):
        """(Text, words of the parse, pieces) of the reading, or None if no cut spells it."""
        t = Text(sentence)
        out, raw = reading_chars(reading)
        ms = self.parse(t)
        n, P = len(ms), len(out)
        best = self._search(ms, out, False)
        if (n, P) not in best:
            best = self._search(ms, out, True)
            if (n, P) not in best:
                return self.fine_cut(t, out, raw, ms)
        pieces, key = [], (n, P)
        while best[key][1]:
            i, p, bc = best[key][1]
            j, q = key
            b, e = ms[i].begin(), ms[j - 1].end()
            start, end = t.span(b, e)
            pieces.append(Piece(i, j, "".join(x.surface() for x in ms[i:j]), out[p:q], "".join(raw[p:q]),
                                bc, start, end))
            key = (i, p)
        return t, ms, pieces[::-1]

    def fine_cut(self, t, out, raw, ms):
        """The cut of a reading that Sudachi's parse cannot spell (木の間 is コノマ to Sudachi,
        キノアイダ to the reader). A piece is whole words of the parse, or lies inside 1 word: any
        word of Sudachi or JMdict there, a kanji by its KANJIDIC2 readings, a word after a kanji
        with rendaku. The fewest pieces win; a piece inside a word is a Stub of the Sudachi entry
        that fits it best. None if even so no cut spells it."""
        s, n, P = t.norm, len(t.norm), len(out)
        word_at, starts, ends_at = {}, {}, {}
        for k, m in enumerate(ms):
            for c in range(m.begin(), m.end()):
                word_at[c] = k
            starts[m.begin()] = k
            ends_at[m.end()] = k
        best = {(0, 0): (0, None)}
        for i in range(n):
            for p in sorted(q for (a, q) in list(best) if a == i):
                k = best[(i, p)][0]
                if is_punct(s[i]):
                    if (i + 1, p) not in best or k < best[(i + 1, p)][0]:
                        best[(i + 1, p)] = (k, (i, p, None))
                    continue
                for j in range(i + 1, min(n, i + 16) + 1):
                    span = s[i:j]
                    if any(is_punct(c) for c in span):
                        break
                    whole = i in starts and j in ends_at
                    if not whole and word_at.get(i) != word_at.get(j - 1):
                        continue
                    entries = list(self.sd.lookup(span))
                    if whole and starts[i] == ends_at[j]:
                        entries.append(ms[starts[i]])
                    rs = {R(x.reading_form()) for x in entries if x.reading_form()} | self.jm.get(span, set())
                    for x in entries:
                        rs |= self.inflected_jm("", x)
                    if j == i + 1:
                        c = s[i]
                        if is_kanji(c):
                            rs |= self.kd.char.get(c, set()) | self.kd.name.get(c, set())
                        elif is_kana(c):
                            rs.add(R(c))
                    if i and is_kanji(s[i - 1]) and is_kanji(s[i]):
                        rs |= {v for r in rs for v in self.kd.variants(r)}
                    rs = particles(span, rs)
                    ends = {p + len(r) for r in rs if r and out.startswith(r, p)}
                    if not any(is_kana(c) or is_kanji(c) for c in span) and j == i + 1:
                        jj = i
                        while jj < n and not (is_kana(s[jj]) or is_kanji(s[jj]) or is_punct(s[jj])):
                            jj += 1
                        for q in range(p, min(P, p + 4 * (jj - i) + 6) + 1):
                            if (jj, q) not in best or k + 1 < best[(jj, q)][0]:
                                best[(jj, q)] = (k + 1, (i, p, ""))
                    if s[i] in "ーッっ" and j == i + 1:
                        ends.add(p)
                    for q in ends:
                        if (j, q) not in best or k + 1 < best[(j, q)][0]:
                            best[(j, q)] = (k + 1, (i, p, span))
        if (n, P) not in best:
            return None
        pieces, key = [], (n, P)
        while best[key][1]:
            i, p, span = best[key][1]
            j, q = key
            if span is not None:
                pieces.append((i, j, p, q))
            key = (i, p)
        stubs, out_pieces = [], []
        for k, (i, j, p, q) in enumerate(reversed(pieces)):
            span = s[i:j]
            if i in starts and j in ends_at and starts[i] == ends_at[j]:
                stubs.append(ms[starts[i]])         # a word of the parse, as it is
                fit = True
            else:
                entries = list(self.sd.lookup(span))
                fit = [x for x in entries if R(x.reading_form()) == out[p:q]]
                stubs.append(Stub(span, (fit or entries or [None])[0], out[p:q], i, j))
            start, end = t.span(i, j)
            out_pieces.append(Piece(k, k + 1, span, out[p:q], "".join(raw[p:q]), not fit, start, end))
        return t, stubs, out_pieces

    def split(self, m, reading):
        """The parts of a word (Sudachi's modes B, then A) that spell its reading: [(morpheme,
        reading)], or [] if it has no parts or they do not spell it."""
        for mode in (SplitMode.B, SplitMode.A):
            parts = list(m.split(mode))
            if len(parts) < 2:
                continue
            ends = {0: []}
            for x in parts:
                nxt = {}
                rs = self.word_readings(x)
                rs |= {v for r in rs for v in self.kd.variants(r)}       # rendaku, ッ at the join
                for p, path in ends.items():
                    for r in rs:
                        if reading.startswith(r, p) and p + len(r) not in nxt:
                            nxt[p + len(r)] = path + [(x, r)]
                ends = nxt
            if len(reading) in ends:
                return ends[len(reading)]
        return []
