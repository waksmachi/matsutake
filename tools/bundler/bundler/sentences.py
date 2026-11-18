"""The input of the bundler: 1 sentence per line of a JSONL file.

    {"id": 4707, "text": "二十歳になりました。", "author": null,
     "translations": [{"language": "eng", "text": "...", "author": "..."}],
     "reading": "ハタチニナリマシタ。", "furigana": "[二十歳|はたち]になりました。"}

`id` is an integer, unique in the file: the id of the sentence in its source, or its line number.
`reading` (katakana, optional) is a reading that a person made, which the models do not replace;
`furigana` (optional) is a person's furigana in the format of the bundle, kept as it is. An
adapter writes this file from a source: `tatoeba` from an export of Tatoeba, `text` from plain
text.
"""
import json
import re
import unicodedata


def write(path, rows):
    with open(path, "w") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")


def read(path):
    with open(path) as f:
        return [json.loads(line) for line in f if line.strip()]


def furigana_reading(furigana):
    """The katakana reading that furigana in the format of the bundle spell, as
    `[場所|ば|しょ]とかある？` gives バショトカアル？, or None for text in another format."""
    out, rest = [], furigana
    while rest:
        i = rest.find("[")
        if i < 0:
            out.append(rest)
            break
        out.append(rest[:i])
        j = rest.find("]", i)
        if j < 0:
            return None
        fields = rest[i + 1:j].split("|")
        if len(fields) < 2 or not fields[0]:
            return None
        out.append("".join(fields[1:]))
        rest = rest[j + 1:]
    return katakana("".join(out))


def furigana_text(furigana):
    """The text that furigana in the format of the bundle spell, or None."""
    out, rest = [], furigana
    while rest:
        i = rest.find("[")
        if i < 0:
            out.append(rest)
            break
        out.append(rest[:i])
        j = rest.find("]", i)
        if j < 0:
            return None
        out.append(rest[i + 1:j].split("|")[0])
        rest = rest[j + 1:]
    return "".join(out)


def katakana(s):
    return "".join(chr(ord(c) + 0x60) if "ぁ" <= c <= "ゖ" else c for c in s)


SENTENCE_END = re.compile(r"(?<=[。！？!?])\s*|\n+")


def split_text(text):
    """Plain text as sentences: a line break or 。！？ ends a sentence; blank pieces drop."""
    out = []
    for piece in SENTENCE_END.split(unicodedata.normalize("NFC", text)):
        piece = piece.strip()
        if piece:
            out.append(piece)
    return out
