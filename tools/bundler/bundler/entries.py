"""The JMdict entry of each piece of a cut.

A piece with kanji names the entries with its text (or the dictionary form of its last word) as a
written form, and its reading as a reading of that form. Forms that JMdict marks rare, irregular,
out-dated or search-only count only when no other form fits. Of a noun and the verb it comes from
(引っ越し), Sudachi's part of speech chooses, and the parts of speech of JMdict must fit Sudachi's.

Some written forms and readings belong to 2 or more entries even so: `homographs` lists them
from JMdict alone, by what tells their entries apart:

  name       all but 1 entry are names (楽天, Rakuten): the common word
  grammar    the entries share no part of speech (腰, noun or counter): Sudachi's part of speech
             and conjugation
  meaning    only the meaning tells them apart (妻, wife or gable): a model chooses

Where JMdict leaves 2 or more entries, the entry that the people of the Tanaka Corpus chose for
the same word of the parse wins, if it is one of them (data/index_words.tsv). A particle or an
auxiliary takes the entry of that table; an auxiliary that they did not link (ます, た) has no link. Another
piece in kana names its entry by Sudachi's normalized form (いる: 居る), else by its reading, the
most frequent in kana first. A word that no entry fits is cut into its parts (Sudachi's
modes B and A), and each part maps alone. Each compound noun also links its parts with kanji,
after itself (海外旅行: 海外, 旅行).
"""
import collections
import os
import sqlite3
import unicodedata

from .dictcheck import is_kana, is_kanji
from .words import R, particles, inflect

INDEX_WORDS = os.path.join(os.path.dirname(__file__), "..", "data", "index_words.tsv")
# A particle or an auxiliary is a homograph where the people of the index chose another entry
# for it this often: in this share of its links, and in this many links at least.
DISPUTED_SHARE = 0.03
DISPUTED_LINKS = 10
BAD_FORM = ("sK", "rK", "iK", "oK", "ik", "io")
BAD_READING = ("sk", "ok", "ik")
NAMES = {"company", "organization", "person", "place", "product", "work", "given", "surname",
         "unclass", "ship", "serv", "group", "ev", "doc", "char", "fict", "leg", "myth", "dei", "obj"}
FIT = {"名詞": ("n", "ctr", "num", "pn", "adj-no", "vs"), "代名詞": ("pn", "n"), "動詞": ("v",),
       "形容詞": ("adj-i", "adj-ix"), "形状詞": ("adj-na", "adj-t", "adj-no", "n"), "副詞": ("adv",),
       "助詞": ("prt", "conj"), "助動詞": ("aux", "cop"), "接頭辞": ("pref",),
       "接尾辞": ("suf", "n-suf", "ctr"), "連体詞": ("adj-pn",), "感動詞": ("int",), "接続詞": ("conj",)}
CONJ = (("五段", "v5"), ("上一段", "v1"), ("下一段", "v1"), ("カ行変格", "vk"), ("サ行変格", "vs-"))


Link = collections.namedtuple("Link", "word_id how start end text reading candidates")
# how: "1 entry", "frequency" (several, the most frequent), "homograph" (a model chooses among
# candidates), "part" (a part of a compound), or for no entry: "name", "none"


class Entries:
    def __init__(self, content_db, lexicon):
        self.lx = lexicon
        con = sqlite3.connect(f"file:{content_db}?mode=ro", uri=True)
        q = lambda s, *a: con.execute(s, a).fetchall()
        self.con = con
        bad_f = {f for (f,) in q(f"select wt.written_form_id from written_form_tag wt join tag t on t.id = wt.tag_id "
                                 f"where t.name in ({','.join('?' * len(BAD_FORM))})", *BAD_FORM)}
        bad_r = {r for (r,) in q(f"select rt.reading_id from reading_tag rt join tag t on t.id = rt.tag_id "
                                 f"where t.category = 're_inf' and t.name in ({','.join('?' * len(BAD_READING))})",
                                 *BAD_READING)}
        restr = collections.defaultdict(set)
        for r, f in q("select reading_id, written_form_id from reading_restriction"):
            restr[r].add(f)
        readings = collections.defaultdict(list)
        self.by_reading = collections.defaultdict(set)      # R(reading) -> entries
        self.katakana = collections.defaultdict(set)        # a reading spelled in katakana -> entries
        for rid, wid, text, nk in q("select id, word_id, text, no_kanji from reading"):
            readings[wid].append((rid, R(text), nk, rid in bad_r))
            self.by_reading[R(text)].add(wid)
            if all("ァ" <= c <= "ヺ" or c == "ー" for c in text):
                self.katakana[text].add(wid)
        # (written form, R(reading)) -> {entry: whether the form or the reading is marked}
        self.form = collections.defaultdict(dict)
        self.has_form = set()
        for fid, wid, text in q("select id, word_id, text from written_form"):
            self.has_form.add(wid)
            t = unicodedata.normalize("NFKC", text)
            for rid, r, nk, bad in readings[wid]:
                if nk or (restr[rid] and fid not in restr[rid]):
                    continue
                marked = fid in bad_f or bad
                prev = self.form[(t, r)].get(wid)
                self.form[(t, r)][wid] = marked if prev is None else (prev and marked)
        self.pos = collections.defaultdict(set)
        tags = collections.defaultdict(lambda: collections.defaultdict(set))
        for wid, sid, cat, name in q("select s.word_id, s.id, t.category, t.name from sense s "
                                     "join sense_tag st on st.sense_id = s.id join tag t on t.id = st.tag_id"):
            tags[wid][sid].add((cat, name))
            if cat == "pos" and name not in ("vt", "vi"):
                self.pos[wid].add(name)
        self.uk = {w for w, ss in tags.items() if any(("misc", "uk") in t for t in ss.values())}
        self.name = {w for w, ss in tags.items()
                     if ss and all(any(c == "misc" and n in NAMES for c, n in t) for t in ss.values())}
        self.rank = {}
        for wid, rank in q("select w.word_id, min(f.rank) from written_form w join written_form_frequency f "
                           "on f.written_form_id = w.id group by w.word_id"):
            self.rank[wid] = rank
        self.kana_rank = collections.defaultdict(dict)       # entry -> R(reading) -> rank in kana
        for wid, text, rank in q("select r.word_id, r.text, f.rank from reading r join reading_frequency f "
                                 "on f.reading_id = r.id"):
            self.kana_rank[wid][R(text)] = rank
            self.rank[wid] = min(rank, self.rank.get(wid, rank))
        self.homographs = self._homographs()
        self.index = {}                         # (text, dictionary form, pos, sub) -> (entry, share linked)
        self.disputed = {}                      # (text, dictionary form, pos, sub) -> [other entries]
        with open(INDEX_WORDS) as f:
            for line in f:
                if line.startswith("#") or not line.strip():
                    continue
                text, df, p0, p1, w, n, share, total, others = line.rstrip("\n").split("\t")
                self.index[(text, df, p0, p1)] = (int(w), int(n) / int(total))
                others = {int(o): int(k) for o, k in (x.split(":") for x in others.split(",") if x)}
                if text != "*":                 # a line of all the texts of an auxiliary mixes words
                    found = disputed(int(n), others)
                    if found:
                        self.disputed[(text, df, p0, p1)] = found

    def _homographs(self):
        """(form, R(reading)) -> "name", "grammar" or "meaning", for the forms and readings of 2
        or more entries that no mark sets apart."""
        out = {}
        for key, ws in self.form.items():
            live = [w for w, marked in ws.items() if not marked]
            if len(live) < 2:
                continue
            common = [w for w in live if w not in self.name]
            if len(common) < 2:
                out[key] = "name"
                continue
            ps = [self.pos[w] for w in common]
            shared = any(ps[i] & ps[j] for i in range(len(ps)) for j in range(i + 1, len(ps)))
            out[key] = "meaning" if shared else "grammar"
        return out

    def fits(self, wid, m, strict=False):
        """Whether the parts of speech of the entry fit Sudachi's for m. Strict: the conjugation
        too (伏せる godan or ichidan), and a counter for a counter."""
        pos = m.part_of_speech()
        tags = self.pos.get(wid, set())
        want = FIT.get(pos[0], ())
        if strict and (pos[2] == "助数詞" or pos[3] == "助数詞"):
            want = ("ctr",)
        if not any(t == p or t.startswith(p) for t in tags for p in want):
            return False
        if strict and pos[0] == "動詞":
            for jp, tag in CONJ:
                if pos[4].startswith(jp):
                    return any(t.startswith(tag) for t in tags)
        return True

    def _by_form(self, text, match):
        """{entry: marked} with written form text and a reading r with match(r)."""
        out = {}
        for (t, r), ws in self._forms_of(text):
            if match(r):
                for w, marked in ws.items():
                    out[w] = marked if w not in out else (out[w] and marked)
        return out

    def _forms_of(self, text):
        if not hasattr(self, "_index"):
            self._index = collections.defaultdict(list)
            for (t, r), ws in self.form.items():
                self._index[t].append(((t, r), ws))
        return self._index.get(text, ())

    def kanji(self, ms, piece):
        """(entries, how, kind of homograph) of a piece with kanji."""
        text, reading = piece.text, piece.reading
        last = ms[piece.j - 1]
        prefix = "".join(x.surface() for x in ms[piece.i:piece.j - 1])
        ok = lambda r: r == reading or (("は" in text or "へ" in text) and reading in particles(text, {r}))
        by_text = self._by_form(text, ok)
        by_lemma = {}
        lemma_keys = []
        for df, lem, form in self.lx.lemmas(last, reading[len(reading) - len(R(last.reading_form())):]
                                            if piece.j - piece.i > 1 else reading):
            for base, potential in ((prefix + df, False), (prefix + _u(df), True)):
                if potential and not _u(df):
                    continue
                def match(r, lem=lem, form=form, potential=potential, df=df):
                    if potential:
                        u = _kata(_u(df)[-1])
                        if not r.endswith(u):
                            return False
                        r = r[:-1] + _kata(df[-2]) + "ル"
                    return inflect(r, lem, form) == reading
                found = self._by_form(base, match)
                for w, marked in found.items():
                    if w not in by_text:
                        by_lemma[w] = marked if w not in by_lemma else (by_lemma[w] and marked)
                if found:
                    lemma_keys += [(base, r) for (t, r), _ in self._forms_of(base) if match(r)]
        if not by_text and not by_lemma and piece.start is not None:
            # rendaku or ッ at the join of a compound that Sudachi cut (用心 + 深さ, ブカサ)
            variant = lambda r: reading in self.lx.kd.variants(r)
            by_text = self._by_form(text, variant)
        both = set(by_text) | set(by_lemma)
        meaning = any(self.homographs.get(k) == "meaning" for k in [(text, reading)] + lemma_keys)
        w = self.index_entry(last) if piece.j - piece.i == 1 and len(both) > 1 and not meaning else None
        if w in both:
            return {w}, "index", None               # as the people of the Tanaka Corpus chose
        if by_text and by_lemma:                    # a noun and its verb: Sudachi's pos chooses
            cands = by_lemma if last.part_of_speech()[0] in ("動詞", "形容詞") else by_text
            keys = lemma_keys if cands is by_lemma else [(text, reading)]
        else:
            cands = {**by_text, **by_lemma}
            keys = [(text, reading)] + lemma_keys
        live = {w for w, marked in cands.items() if not marked} or set(cands)
        e = {w for w in live if self.fits(w, last)} or live
        if len(e) < 2:
            return e, "1 entry" if e else None, None
        kind = next((self.homographs[k] for k in keys if k in self.homographs), None)
        if kind == "name" or kind is None:
            common = {w for w in e if w not in self.name}
            if len(common) == 1:
                return common, "1 entry", None
            e = common or e
        strict = {w for w in e if self.fits(w, last, strict=True)}
        if len(strict) == 1:
            return strict, "1 entry", None
        e = strict or e
        if kind == "meaning":
            return e, "homograph", kind
        return e, "frequency", kind

    def index_entry(self, m):
        """The entry that the Tanaka index gives the word m, if the table has one."""
        pos = m.part_of_speech()
        hit = self.index.get((m.surface(), m.dictionary_form(), pos[0], pos[1]))
        return hit[0] if hit else None

    def kana(self, m, reading):
        """(entries, how) of a word in kana. A particle or an auxiliary takes the entry of the
        table of function words; an auxiliary that the table lacks has none ("auxiliary")."""
        pos = m.part_of_speech()
        if pos[0] in ("助詞", "助動詞"):
            key = (m.surface(), m.dictionary_form(), pos[0], pos[1])
            hit = self.index.get(key)
            if not hit and pos[0] == "助動詞":
                hit = self.index.get(("*", m.dictionary_form(), pos[0], pos[1]))
            unlinked = pos[0] == "助動詞" and (not hit or hit[1] < 0.1)
            if key in self.disputed:                # people chose between entries: a model chooses
                # An auxiliary that the index does not link keeps no link if none of the others fits.
                return set(self.disputed[key]) | (set() if unlinked or not hit else {hit[0]}), "homograph"
            if unlinked:
                return set(), "auxiliary"           # the index does not link it: ます, た
            if hit:
                return {hit[0]}, "index"
        forms = {R(m.surface())}
        if m.dictionary_form() != m.surface():
            forms.add(R(m.dictionary_form()))
        cands = set().union(*(self.by_reading.get(f, set()) for f in forms))
        w = self.index_entry(m)
        if w in cands:
            return {w}, "index"
        katakana = all("ァ" <= c <= "ヺ" or c == "ー" for c in m.surface())
        if katakana:                                # a loanword: an entry spelled in katakana
            spelled = self.katakana.get(m.surface(), set())
            if spelled:
                cands = spelled
        nf = m.normalized_form()
        if any(is_kanji(c) for c in nf) and pos[0] not in ("助詞", "助動詞") and not katakana:
            lem = next((R(x.reading_form()) for x in self.lx.sd.lookup(m.dictionary_form())
                        if x.normalized_form() == nf), R(m.reading_form()))
            found = self._by_form(nf, lambda r: r == lem)
            e = {w for w in found if self.fits(w, m)} or set(found)
            if len(e) == 1:
                return e, "1 entry"
        kana_words = {w for w in cands if w not in self.has_form or w in self.uk
                      or any(f in self.kana_rank.get(w, {}) for f in forms)}
        if katakana:
            kana_words = cands                      # loanwords have no kanji form anyway
        fit = {w for w in cands if self.fits(w, m)}
        e = (fit & kana_words) or fit or kana_words
        if len(e) < 2:
            return e, "1 entry" if e else None
        best = min(e, key=lambda w: (min((self.kana_rank[w].get(f, 10**9) for f in forms), default=10**9),
                                     self.rank.get(w, 10**9), w))
        return {best}, "frequency"

    def links(self, t, ms, pieces):
        """The links of a cut of the Text t: [Link], in order, each compound followed by its
        parts."""
        out = []
        for p in pieces:
            text = p.text
            if not any(is_kana(c) or is_kanji(c) for c in text):
                continue                            # digits, Latin
            m = ms[p.i]
            lead = len(text) - len(text.lstrip("0123456789.,"))
            if lead and lead < len(text):           # 24時間, 1つ: the counter after the digits
                sfx = text[lead:]
                found = self._by_form(sfx, lambda r: any(p.reading.endswith(v) for v in {r} | self.lx.kd.variants(r))) \
                    if any(is_kanji(c) for c in sfx) \
                    else {w: False for r in {p.reading[-k:] for k in range(1, len(p.reading))}
                          for w in self.by_reading.get(r, ()) if R(sfx) == r}
                e = {w for w in found if self.fits(w, m) or "ctr" in self.pos.get(w, ())} or set(found)
                if e:
                    start, end = t.span(m.begin() + lead, ms[p.j - 1].end())
                    word = min(e, key=lambda w: ("ctr" not in self.pos.get(w, ()), self.rank.get(w, 10**9), w))
                    out.append(Link(word, "counter after digits", start, end, sfx, None, None))
                continue
            if any(is_kanji(c) for c in text):
                e, how, kind = self.kanji(ms, p)
            elif p.j - p.i == 1:
                e, how = self.kana(m, p.reading)
                if how == "auxiliary":
                    out.append(Link(None, how, p.start, p.end, text, p.reading, None))
                    continue
            else:
                e = set(self.by_reading.get(p.reading, ()))
                how = "1 entry" if len(e) == 1 else None
            if how and e:
                cands = sorted(e)
                word = cands[0] if len(cands) == 1 else min(cands, key=lambda w: (self.rank.get(w, 10**9), w))
                out.append(Link(word, how, p.start, p.end, text, p.reading, cands if how == "homograph" else None))
                if p.j - p.i == 1 and m.part_of_speech()[0] == "名詞":
                    out += self._parts(t, ms, p, nested=True)
                continue
            parts = self._parts(t, ms, p, nested=False) if p.j - p.i == 1 else []
            if parts:
                out += parts
            else:
                name = self.lx.relaxed(m) or m.part_of_speech()[1] == "固有名詞"
                out.append(Link(None, "name" if name else "none", p.start, p.end, text, p.reading, None))
        return out

    def _parts(self, t, ms, p, nested):
        """Links of the parts of a word: those that map to 1 entry, or by frequency."""
        m = ms[p.i]
        split = self.lx.split(m, p.reading)
        if not split:
            return []
        out = []
        for x, r in split:
            sub_text = x.surface()
            if not any(is_kanji(c) for c in sub_text) and (nested or not any(is_kana(c) for c in sub_text)):
                continue                            # a compound links the parts with kanji
            start, end = t.span(x.begin(), x.end())
            if any(is_kanji(c) for c in sub_text):
                from .words import Piece
                sub = Piece(0, 1, sub_text, r, "", False, start, end)
                e, how, kind = self.kanji([x], sub)
                if how == "homograph":
                    continue                        # a part is no place to ask a model
            else:
                e, how = self.kana(x, r)
                if how == "homograph":
                    continue                        # a part is no place to ask a model
            if how and how != "auxiliary" and e:
                word = min(e, key=lambda w: (self.rank.get(w, 10**9), w))
                out.append(Link(word, "part" if nested else how, start, end, sub_text, r, None))
        return out


def disputed(top, others):
    """The entries other than the index's choice that people chose often enough to make the word
    a homograph: top links to the index's choice, others {entry: links} to the rest."""
    total = top + sum(others.values())
    return sorted(w for w, n in others.items() if n >= DISPUTED_LINKS and n / total >= DISPUTED_SHARE)


def _u(df):
    """The verb of a potential form in hiragana (隠せる: 隠す), or ''."""
    if len(df) >= 2 and df.endswith("る"):
        from .words import E_TO_U
        if df[-2] in E_TO_U:
            return df[:-2] + E_TO_U[df[-2]]
    return ""


def _kata(c):
    return "".join(chr(ord(x) + 0x60) if "ぁ" <= x <= "ゖ" else x for x in c)
