"""Adapters: a source into the sentences of `sentences.py`.

  tatoeba DIR   an export of Tatoeba (fetch-tatoeba.sh of the ingest crate): the sentences of the
                Japanese index, which comes from the Tanaka Corpus, that have an English
                translation, with the furigana that a person wrote
  text FILE     plain text: a line break or 。！？ ends a sentence
  srt PATH      Japanese closed captions (.srt), a file or a folder of them: each caption is a
                sentence, split where a （speaker） label or a （sound） starts
"""
import csv
import glob
import os
import re
import sys

from .sentences import furigana_reading, furigana_text, split_text

csv.field_size_limit(sys.maxsize)


def _tsv(path):
    with open(path, newline="") as f:
        for row in csv.reader(f, delimiter="\t", quoting=csv.QUOTE_NONE):
            yield row


def _author(name):
    return name if name and name != "\\N" else None


def tatoeba(folder, counts):
    """The sentences of the Japanese index with an English translation, oldest translation
    first, and the furigana that a person wrote when they spell the sentence."""
    japanese = {}
    for f in _tsv(os.path.join(folder, "jpn_sentences_detailed.tsv")):
        if len(f) >= 4:
            japanese[int(f[0])] = (f[2], _author(f[3]))
    indexed = sorted({int(f[0]) for f in _tsv(os.path.join(folder, "jpn_indices.csv")) if f})
    links = {}
    for f in _tsv(os.path.join(folder, "jpn-eng_links.tsv")):
        if len(f) >= 2:
            links.setdefault(int(f[0]), set()).add(int(f[1]))
    wanted = set().union(*links.values()) if links else set()
    english = {}
    for f in _tsv(os.path.join(folder, "eng_sentences_detailed.tsv")):
        if len(f) >= 4 and int(f[0]) in wanted:
            english[int(f[0])] = (f[2], _author(f[3]))
    human = {}
    for f in _tsv(os.path.join(folder, "jpn_transcriptions.tsv")):
        if len(f) >= 5 and f[2] == "Hrkt" and _author(f[3]):
            human[int(f[0])] = f[4]
    counts["index lines"] = len(indexed)
    for sid in indexed:
        if sid not in japanese:
            counts["deleted sentences"] += 1
            continue
        text, author = japanese[sid]
        tr = [english[e] for e in sorted(links.get(sid, ())) if e in english]
        if not tr:
            counts["no English translation"] += 1
            continue
        row = dict(id=sid, text=text, author=author,
                   translations=[dict(language="eng", text=t, author=a) for t, a in tr])
        fg = human.get(sid)
        if fg and furigana_text(fg) == text and furigana_reading(fg):
            row["reading"] = furigana_reading(fg)
            row["furigana"] = fg
            counts["furigana by a person"] += 1
        elif fg:
            counts["furigana by a person that do not spell the sentence"] += 1
        counts["sentences"] += 1
        yield row


def text(path, counts):
    with open(path) as f:
        for n, s in enumerate(split_text(f.read()), 1):
            counts["sentences"] += 1
            yield dict(id=n, text=s, author=None, translations=[])


TIME = re.compile(r"(\d+:\d+:\d+[,.]\d+)\s*-->\s*(\d+:\d+:\d+[,.]\d+)")
OVERRIDE = re.compile(r"\{\\[^}]*\}")                       # {\an8}: where the caption sits
TAG = re.compile(r"（(?:[^（）(]|\([^)]*\))*）")              # （はなこ）, （花子(はなこ)）, （ドアが開く音）
RUBY = re.compile(r"([㐀-鿿々〆ヶA-Za-zＡ-Ｚａ-ｚ]*)\(([^)]*)\)")
JAPANESE = re.compile(r"[ぁ-ゖァ-ヺ㐀-鿿々]")
SPACE = re.compile(r"\s+")


def _episode(name, n):
    m = re.search(r"S\d+E(\d+)|[Ee]p?(\d+)|第(\d+)話|\[(\d+)\]| - (\d+)", name)
    return int(next(g for g in m.groups() if g)) if m else n


def _join(s):
    """Line breaks and runs of spaces as 1 full-width space, or a half-width one next to a
    Latin word."""
    s = SPACE.sub("　", s.strip())
    return re.sub(r"(?<=[A-Za-z])　|　(?=[A-Za-z])", " ", s)


def caption_pieces(text):
    """The sentences of 1 caption, each as (text, ruby, sung, speaker): the text without its
    labels, sounds, ruby or ♪, the ruby as [kanji before it, reading], and the （label） just
    before it."""
    text = OVERRIDE.sub("", text)
    out = []
    pieces = TAG.split(text)
    tags = [None] + [RUBY.sub(r"\1", m.group()[1:-1]) for m in TAG.finditer(text)]
    for piece, speaker in zip(pieces, tags):
        piece = "\n".join(line.strip() for line in piece.split("\n"))
        sung = "♪" in piece
        piece = piece.replace("♪", "")
        ruby = [[m.group(1), m.group(2)] for m in RUBY.finditer(piece)]
        piece = _join(RUBY.sub(r"\1", piece))
        if piece:
            out.append((piece, ruby, sung, speaker))
    return out


def srt(path, counts):
    files = sorted(glob.glob(os.path.join(path, "*.srt"))) if os.path.isdir(path) else [path]
    seen = set()
    for n, f in enumerate(files, 1):
        episode = _episode(os.path.basename(f), n)
        with open(f, encoding="utf-8-sig") as fh:
            blocks = fh.read().replace("\r\n", "\n").strip().split("\n\n")
        for block in blocks:
            lines = block.split("\n")
            t = next((TIME.search(l) for l in lines[:2] if TIME.search(l)), None)
            if not t:
                continue
            counts["captions"] += 1
            body = "\n".join(lines[lines.index(t.string) + 1:])
            cue = int(lines[0]) if lines[0].strip().isdigit() else counts["captions"]
            for part, (s, ruby, sung, speaker) in enumerate(caption_pieces(body)):
                if not JAPANESE.search(s):
                    counts["pieces with no Japanese (♪～, …)"] += 1
                    continue
                if "×" in s:
                    counts["censored (×××)"] += 1
                    continue
                if s in seen:
                    counts["repeats of an earlier sentence"] += 1
                    continue
                seen.add(s)
                row = dict(id=episode * 100000 + cue * 10 + part, text=s, author=None, translations=[],
                           episode=episode, start=t.group(1), end=t.group(2))
                if speaker:
                    row["speaker"] = speaker
                if ruby:
                    row["ruby"] = ruby
                    counts["with ruby by the captioner"] += 1
                if sung:
                    row["sung"] = True
                    counts["sung (♪)"] += 1
                counts["sentences"] += 1
                yield row


ADAPTERS = {"tatoeba": tatoeba, "text": text, "srt": srt}

NOT_CONTENT = {"補助記号", "空白", "記号", "感動詞", "助詞", "助動詞", "接頭辞", "接尾辞"}


def content_words(tokenizer, text):
    """The number of words in the text that are not particles, auxiliaries, interjections,
    affixes or symbols."""
    from sudachipy import SplitMode
    return sum(m.part_of_speech()[0] not in NOT_CONTENT for m in tokenizer.tokenize(text, SplitMode.C))


def at_least(rows, n, counts):
    """The rows whose text has at least n content words."""
    from sudachipy import Dictionary
    tok = Dictionary(dict="full").tokenizer()
    for r in rows:
        if content_words(tok, r["text"]) < n:
            counts[f"fewer than {n} content words"] += 1
            counts["sentences"] -= 1
            continue
        yield r
