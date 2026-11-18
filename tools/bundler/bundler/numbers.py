"""Digits as kanji numerals, so that a number is checked like 三十 rather than read as anything.

`kanji_texts("7時30分")` gives the sentence with each run of digits written as a number (七時三十分)
and digit by digit (七時三零分), in every combination up to a limit.
"""
import itertools
import re
import unicodedata

DIGIT = "零一二三四五六七八九"                         # 零, not 〇: the checks read 〇 as anything
RUN = re.compile(r"\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d+(?:\.\d+)?")
LIMIT = 16


def as_number(n):
    """七千八百万 for 78000000, in groups of 4 digits."""
    if n == 0:
        return "零"
    out = ""
    for unit, size in (("兆", 10 ** 12), ("億", 10 ** 8), ("万", 10 ** 4), ("", 1)):
        g, n = divmod(n, size)
        if not g:
            continue
        s = ""
        for k, place in ((1000, "千"), (100, "百"), (10, "十")):
            d, g = divmod(g, k)
            if d:
                s += ("" if d == 1 else DIGIT[d]) + place
        s += DIGIT[g] if g else ""
        out += ("一" if s == "" else s) + unit
    return out


def by_digit(s):
    return "".join(DIGIT[int(c)] for c in s)


def readings(run):
    """The ways a run of digits may be written in kanji."""
    whole, _, frac = run.replace(",", "").partition(".")
    tail = "点" + by_digit(frac) if frac else ""
    out = [by_digit(whole) + tail]
    if len(whole) <= 16 and not (len(whole) > 1 and whole[0] == "0"):
        k = as_number(int(whole))
        out[:0] = [k + tail] + (["一" + k + tail] if k[0] in "千" else [])   # 1000: 千 or 一千
    return list(dict.fromkeys(out))


def kanji_texts(text):
    """The text with its digits in kanji: every combination of the ways to write each run, or the
    text itself if it has no digits."""
    t = "".join(unicodedata.normalize("NFKC", c) if c.isdigit() or c in "，．％" else c for c in text)
    t = t.replace("%", "パーセント")
    runs = list(RUN.finditer(t))
    if not runs:
        return [text]
    options = [readings(m.group()) for m in runs]
    combos = list(itertools.islice(itertools.product(*options), LIMIT))
    if len(combos) == LIMIT:                         # too many: all as numbers, or all digit by digit
        combos = [tuple(o[0] for o in options), tuple(o[-1] for o in options)]
    out = []
    for c in combos:
        s, last = "", 0
        for m, k in zip(runs, c):
            s += t[last:m.start()] + k
            last = m.end()
        out.append(s + t[last:])
    return list(dict.fromkeys(out))
