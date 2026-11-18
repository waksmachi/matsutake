"""Furigana in the format of the bundle, `[場所|ば|しょ]とかある？`, from the pieces of a cut.

The reading of a piece is shared out among its runs of kanji by its kana: 食べ タベ gives 食 た. A
run takes a reading for each kanji where JmdictFurigana splits that run and reading so
(場所 ばしょ: ば, しょ), else 1 reading for the run (今日 きょう). Text that is not kanji has no
furigana. A piece whose kana do not match its reading takes 1 reading for all of its text.
"""
import collections
import re
import sqlite3
import unicodedata

from .dictcheck import is_kana, is_kanji, norm
from .words import R


def hiragana(s):
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in s)


class Furigana:
    def __init__(self, content_db):
        """split[(run, R(reading))]: the kana of each kanji, from JmdictFurigana."""
        self.split = {}
        con = sqlite3.connect(f"file:{content_db}?mode=ro", uri=True)
        segs = collections.defaultdict(list)
        for fid, rid, text, start, length, kana in con.execute(
                "select f.written_form_id, f.reading_id, w.text, f.start, f.length, f.kana "
                "from furigana f join written_form w on w.id = f.written_form_id "
                "order by f.written_form_id, f.reading_id, f.position"):
            segs[(fid, rid, text)].append((start, length, kana))
        for (_, _, text), ss in segs.items():
            text = unicodedata.normalize("NFKC", text)
            i = 0
            while i < len(text):
                if not is_kanji(text[i]):
                    i += 1
                    continue
                j = i
                while j < len(text) and is_kanji(text[j]):
                    j += 1
                inside = [s for s in ss if s[0] >= i and s[0] + s[1] <= j]
                if j - i > 1 and len(inside) == j - i and all(s[1] == 1 for s in inside):
                    kana = [s[2] for s in sorted(inside)]
                    self.split.setdefault((text[i:j], R("".join(kana))), [len(k) for k in kana])
                i = j

    def piece(self, text, orig, reading, raw):
        """Furigana of 1 piece: text (normalized) and orig (its characters in the sentence, as
        many), reading (as R spells it) and raw (the reader's characters, as many)."""
        if not any(is_kanji(c) for c in text):
            return orig
        if len(orig) != len(text):                  # NFKC changed the length: 1 reading for all
            return f"[{orig}|{hiragana(raw)}]"
        parts, runs, i = [], [], 0
        while i < len(text):
            c = text[i]
            if is_kanji(c):
                j = i
                while j < len(text) and is_kanji(text[j]):
                    j += 1
                parts.append("(.+?)" if j < len(text) else "(.+)")
                runs.append((i, j))
                i = j
            elif is_kana(c):
                n = norm(c)
                if c == "ー":
                    parts.append(".")
                elif c in "はへ":
                    parts.append({"は": "[ハワ]", "へ": "[ヘエ]"}[c])
                elif c in "ッっ":
                    parts.append("ッ?")
                else:
                    parts.append(re.escape(n))
                i += 1
            else:                                   # digits, Latin: their reading, no furigana
                j = i
                while j < len(text) and not (is_kanji(text[j]) or is_kana(text[j])):
                    j += 1
                parts.append("(?:.*?)" if j < len(text) else "(?:.*)")
                i = j
        m = re.fullmatch("".join(parts), reading)
        if not m:
            return f"[{orig}|{hiragana(raw)}]"
        out, last = [], 0
        for (a, b), g in zip(runs, range(1, len(runs) + 1)):
            out.append(orig[last:a])
            s, e = m.span(g)
            kana = raw[s:e]
            lengths = self.split.get((text[a:b], R(kana))) if b - a > 1 else None
            if lengths and sum(lengths) == len(kana):
                pieces, k = [], 0
                for n in lengths:
                    pieces.append(hiragana(kana[k:k + n]))
                    k += n
                out.append(f"[{orig[a:b]}|{'|'.join(pieces)}]")
            else:
                out.append(f"[{orig[a:b]}|{hiragana(kana)}]")
            last = b
        out.append(orig[last:])
        return "".join(out)

    def sentence(self, text, pieces):
        """Furigana of a sentence (its text as it is) from the pieces of its cut."""
        out, last = [], 0
        for p in pieces:
            out.append(text[last:p.start])
            orig = text[p.start:p.end]
            out.append(self.piece(p.text, orig, p.reading, p.raw))
            last = p.end
        out.append(text[last:])
        return "".join(out)
