"""Writes data/index_words.tsv: the JMdict entry that the people who made the Japanese index of
Tatoeba (the Tanaka Corpus) chose for each word of Sudachi's parse.

Each word of the index that the old bundle links at exact characters is matched to the word of
Sudachi's parse (mode C) at exactly those characters; an auxiliary also matches a
word of the index that starts with it and is read as its dictionary form, as the index spans
だった for だっ (but not ですか for です). For each (text, dictionary form, part of
speech, subcategory) of the parse, the entry chosen most often, if it is chosen 3 times or more
and in 80% of the links or more, and the other entries that people chose, with how often. Lines
with text * give the same for each dictionary form of an
auxiliary, over all its texts (でし for です). The bundler takes an entry of the table only among
the entries that fit the text and reading of a word, and for a particle or an auxiliary. An
auxiliary has a link only where the index links it in 10% of its places or more: not ます, た.

usage: .venv/bin/python make_word_table.py OLD_BUNDLE.db CONTENT.db
       (OUT=path to write elsewhere, EXCLUDE=file of sentence ids to leave out, for a held-out test)
"""
import collections
import sqlite3
import sys
import unicodedata

from sudachipy import Dictionary, SplitMode

import os
OUT = os.environ.get("OUT", "data/index_words.tsv")
EXCLUDE = {int(x) for x in open(os.environ["EXCLUDE"])} if os.environ.get("EXCLUDE") else set()
old = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
content = sqlite3.connect(f"file:{sys.argv[2]}?mode=ro", uri=True)
kata = lambda s: "".join(chr(ord(c) + 0x60) if "ぁ" <= c <= "ゖ" else c for c in s)
readings = collections.defaultdict(set)
for w, r in content.execute("select word_id, text from reading"):
    readings[w].add(kata(r))
tok = Dictionary(dict="full").tokenizer()
links = collections.defaultdict(dict)
starts = collections.defaultdict(dict)
for sid, wid, s, e in old.execute("select sentence_id, word_id, start, end from sentence_word where start is not null"):
    links[sid][(s, e)] = wid
    starts[sid].setdefault(s, wid)
c = collections.defaultdict(collections.Counter)
for sid, text in old.execute("select id, text from sentence"):
    if sid in EXCLUDE:
        continue
    norm = unicodedata.normalize("NFKC", text)
    if len(norm) != len(text):
        continue                                    # keep the offsets simple: same length only
    for m in tok.tokenize(norm, SplitMode.C):
        pos = m.part_of_speech()
        w = links[sid].get((m.begin(), m.end()))
        if w is None and pos[0] == "助動詞":
            # だった for だっ: the index spans the inflection; not ですか for です
            w = starts[sid].get(m.begin())
            if w is not None and kata(m.dictionary_form()) not in readings[w]:
                w = None
        c[(m.surface(), m.dictionary_form(), pos[0], pos[1])][w] += 1
        if pos[0] == "助動詞":
            c[("*", m.dictionary_form(), pos[0], pos[1])][w] += 1
rows = 0
with open(OUT, "w") as f:
    f.write("# text, dictionary form, part of speech, subcategory, JMdict entry, links to it, share of the\n"
            "# links, words of the parse (linked or not), the other entries chosen as entry:links: the entries\n"
            "# that the Japanese index of Tatoeba (Tanaka Corpus) gives the words of Sudachi's parse, from\n"
            "# the old bundle of the ingest crate (export 2026-10-17); make_word_table.py\n")
    for key, cnt in sorted(c.items(), key=lambda kv: (-sum(kv[1].values()), kv[0])):
        linked = {w: n for w, n in cnt.items() if w is not None}
        if not linked:
            continue
        w, n = max(linked.items(), key=lambda x: (x[1], -x[0]))
        share = n / sum(linked.values())
        if n >= 3 and share >= 0.8:
            others = ",".join(f"{o}:{k}" for o, k in sorted(linked.items(), key=lambda x: (-x[1], x[0])) if o != w)
            f.write("\t".join([*key, str(w), str(n), f"{share:.2f}", str(sum(cnt.values())), others]) + "\n")
            rows += 1
print(rows, "rows")
