# bundler

Turns Japanese text into a sentence bundle for the app (`Docs/bundle-design.md`). A bundle holds
each sentence's furigana, its translations, and the JMdict entry of each of its words, with the
characters each word covers.

A model reads each sentence in katakana. The dictionary checks the reading, and a second model
reads again any sentence whose reading fails. The reading then picks the words of the sentence
from Sudachi's lattice.

## Setup

```
cd tools/bundler
/opt/homebrew/bin/python3.12 -m venv .venv
.venv/bin/pip install -r requirements.txt
mkdir -p sources && curl -L -o sources/JMnedict.xml.gz http://ftp.edrdg.org/pub/Nihongo/JMnedict.xml.gz
```

It reads `app/assets/content.db` (the output of the ingest crate) and the OpenRouter key in the
repository's `.env` (`OPENROUTER_API_KEY=`).

## Stages

Each stage reads and writes files in a work folder, so a stage can run again. The paid stages
send prompts through OpenRouter's Batch API. They wait for credit and resume where they stopped.

```
B=".venv/bin/python -m bundler"
$B prepare work/tatoeba --source tatoeba ../../crates/ingest/sources/tatoeba-2026-10-17
$B read    work/tatoeba --all --budget 9     # paid: the first model (GPT-6 Luna) reads
$B check   work/tatoeba                      # the dictionary checks each reading
$B reread  work/tatoeba --budget 3           # paid: the second model (GPT-6.1 Sol) reads the failures
$B check   work/tatoeba                      # checks the new readings; lists what still fails
#            review work/tatoeba/escalate.jsonl by hand into work/tatoeba/review.jsonl
$B link    work/tatoeba --index ../../crates/ingest/out/tatoeba.db
                                             # the words, furigana and homographs
$B choose  work/tatoeba                      # paid, small: Luna picks the entry of each homograph
$B build   work/tatoeba --id tatoeba --title "..." --version 2026-10-17 --licence "CC BY 2.0 FR" \
           --attribution "..." --url https://tatoeba.org --sentence-url "https://tatoeba.org/sentences/show/{id}" \
           --role core
```

`build --role` is `core` for a bundle of sentences of as many words as it can, such as Tatoeba,
and `supplementary` (the default) for one that a card takes its sentence from first, such as a
show's captions.

`read` skips sentences that come with a person's reading, unless `--all` is given. `--all` is
how the first model is measured against people.

## Input

`prepare` writes `sentences.jsonl` from a source, 1 sentence per line:

```json
{"id": 4707, "text": "二十歳になりました。", "author": null,
 "translations": [{"language": "eng", "text": "I turned twenty.", "author": "CK"}],
 "reading": "ハタチニナリマシタ。", "furigana": "[二十歳|はたち]になりました。"}
```

- `reading` and `furigana` are optional. They hold a person's reading (katakana) and furigana,
  which the models do not replace.
- Adapters: `tatoeba` reads an export of Tatoeba. It takes the sentences of the Japanese index
  (the Tanaka Corpus) that have an English translation, with any furigana a person wrote. `text`
  reads plain text, where a line break or 。！？ ends a sentence.
- Another source (.ass subtitles, epub) needs only an adapter in `bundler/adapters.py` that
  yields these rows. For epub, ruby can go in `reading`.

## How a sentence is read and linked

1. **Check** (`dictcheck.py`, `words.py`). A reading passes when both checks pass:
   - The reading must align with the sentence. Each run of kanji takes a reading that JMdict or
     KANJIDIC2 gives it, in the fewest pieces, with names from KANJIDIC2 and JMnedict as a second
     try.
   - Some cut of Sudachi's parse (mode C) must spell the reading. Each word may take any reading
     Sudachi or JMdict lists for it, and neighbouring words may merge into a JMdict entry
     (二十 + 日 = 二十日 ハツカ).
2. **Cut** (`words.py`). The reading picks the words: the cut with the fewest pieces.
   - A merge takes in no particle or auxiliary, and makes no JMdict expression.
   - If Sudachi's parse cannot spell the reading (木の間 is コノマ to Sudachi), any dictionary
     word inside one of Sudachi's words may serve.
3. **Entries** (`entries.py`).
   - A word with kanji names the entries of its text, or of its dictionary form, with that
     reading. Rare and search-only forms count last, and JMdict's part of speech must fit
     Sudachi's.
   - A word in kana goes by the entry the people of the Tanaka Corpus chose for the same word
     (`data/index_words.tsv`), else Sudachi's normalized form (いる: 居る), else the most
     frequent entry.
   - Particles and auxiliaries follow the table. An auxiliary the index does not link (ます, た)
     has no link.
   - A compound noun also links its parts (海外旅行: 海外, 旅行), and a compound JMdict lacks
     links only its parts.
   - The 105 written forms and readings that JMdict gives to several entries with the same part
     of speech (妻 つま: wife, gable, "my dear") go to a model (`choose`).
   - An entry that no sentence links this way takes the links of the Tatoeba index (`--index`,
     the old bundle), with their good-example marks. These are mostly words that Sudachi's
     dictionary cannot make one word: では is always で + は to Sudachi, and ために ため + に. A
     link of the index that partly overlaps a word or a name is left out.
4. **Furigana** (`furigana.py`). Each word's reading is shared out among its runs of kanji. Where
   JmdictFurigana splits a run, each kanji gets its own reading, as in `[場所|ば|しょ]`. A
   person's furigana is kept as it is.

## Files

| File | |
| --- | --- |
| `data/index_words.tsv` | The entries the Tanaka index gives the words of Sudachi's parse. `make_word_table.py OLD.db CONTENT.db` makes it from the bundle that the ingest crate's `tatoeba` binary builds. |
| `compare.py OLD.db NEW.db` | Compares a bundle's links with those of the old Tatoeba bundle, which people made. |
| `tests/` | `.venv/bin/python -m unittest discover tests` (needs content.db and JMnedict) |
