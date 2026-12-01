# bundler

Turns Japanese text into a sentence bundle for the app (`Docs/bundle-design.md`): from the
command line, and in the app, where it makes content packs of subtitles (`src/pack.rs`). A bundle holds
each sentence's furigana, its translations, and the JMdict entry of each of its words, with the
characters each word covers.

A model reads each sentence in katakana. The dictionary checks the reading, and a second model
reads again any sentence whose reading fails. The reading then picks the words of the sentence
from Sudachi's lattice.

## Setup

```
cargo build --release -p bundler
target/release/bundler data tools/bundler/sources   # SudachiDict full, 131 MB
```

It reads `app/assets/content.db` (the output of the ingest crate), and the OpenRouter key and the
Jimaku key in the repository's `.env` (`OPENROUTER_API_KEY=`, `JIMAKU_API_KEY=`). Its work folders
and data are in `tools/bundler/work` and `tools/bundler/sources`, which git ignores.

The parse is SudachiDict full 20261015 through sudachi.rs 0.7.0, with SudachiPy's configuration
(`resources/sudachi`): the release on GitHub, whose hash `src/data.rs` checks; the archive on the
CDN holds another build.

## Stages

Each stage reads and writes files in a work folder, so a stage can run again. The paid stages
send prompts through OpenRouter's Batch API. They wait for credit and resume where they stopped.

```
B="target/release/bundler"
$B prepare tools/bundler/work/tatoeba --source tatoeba crates/ingest/sources/tatoeba-2026-10-17
$B read    tools/bundler/work/tatoeba --all --budget 9     # paid: the first model (GPT-6 Luna) reads
$B check   tools/bundler/work/tatoeba                      # the dictionary checks each reading
$B reread  tools/bundler/work/tatoeba --budget 3           # paid: the second model (GPT-6.1 Sol) reads the failures
$B check   tools/bundler/work/tatoeba                      # checks the new readings; lists what still fails
#            review escalate.jsonl by hand into review.jsonl
$B link    tools/bundler/work/tatoeba                      # the words, furigana and homographs
$B choose  tools/bundler/work/tatoeba                      # paid, small: Luna picks the entry of each homograph
$B build   tools/bundler/work/tatoeba --id tatoeba --title "..." --version 2026-10-17 --licence "CC BY 2.0 FR" \
           --attribution "..." --url https://tatoeba.org --sentence-url "https://tatoeba.org/sentences/show/{id}" \
           --role core
```

A show's captions (`--source srt`) go through `join` before `read`, and `names` before `check`:

```
$B jimaku  1234 'S01E\d+' # the .srt files of a Jimaku entry, into tools/bundler/sources/jimaku/1234
$B prepare tools/bundler/work/show-s1 --source srt tools/bundler/sources/jimaku/1234
                                          # the captions (captions.jsonl)
$B join    tools/bundler/work/show-s1 --min-words 2
                                          # paid, live: Luna makes them sentences (sentences.jsonl)
$B read    tools/bundler/work/show-s1     # paid
$B names   tools/bundler/work/show-s1     # paid: the proper names, which the check lets be read in any way
$B check   tools/bundler/work/show-s1
```

The captioner splits a sentence across captions, and puts a space where written Japanese has 、
or 。 or nothing. `join` has the model rewrite each episode's captions, 30 at a time with 5 on
either side for context, as one line per sentence of one person, with 、 and 。 for the spaces.
A caption that another person cuts into a sentence with, such as a reaction, is left out. An
answer counts only as far as its lines are the captions with nothing else changed (a … between
joined captions may go). The caption where it goes wrong stays as it is, and the next window
starts after it. A sentence keeps the id, speaker and start of its first caption, and the end of
its last. Then repeats and sentences of fewer than `--min-words` content words go. Sung captions
(♪) stay as they are.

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
- Another source (epub) needs only an adapter in `src/adapters.rs` that
  yields these rows. For epub, ruby can go in `reading`.

## How a sentence is read and linked

1. **Check** (`src/dictcheck.rs`, `src/words.rs`). A reading passes when both checks pass:
   - The reading must align with the sentence. Each run of kanji takes a reading that JMdict or
     KANJIDIC2 gives it, in the fewest pieces. A reading that fails is tried again with the name
     readings of KANJIDIC2, and then with the kanji of the names that `names` marked read in any way.
   - Some cut of Sudachi's parse (mode C) must spell the reading. Each word may take any reading
     Sudachi or JMdict lists for it, and neighbouring words may merge into a JMdict entry
     (二十 + 日 = 二十日 ハツカ). If none does, a marked name may be a piece with any reading.
   - Nothing checks the reading of a marked name: names have readings that no dictionary lists.
2. **Cut** (`src/words.rs`). The reading picks the words: the cut with the fewest pieces.
   - A merge takes in no particle or auxiliary, and makes no JMdict expression.
   - If Sudachi's parse cannot spell the reading (木の間 is コノマ to Sudachi), any dictionary
     word inside one of Sudachi's words may serve.
3. **Entries** (`src/entries.rs`).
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
   - An entry that no sentence links this way takes the links of the Tatoeba index
     (`index.jsonl`, which `prepare` writes), with their good-example marks. These are mostly words that Sudachi's
     dictionary cannot make one word: では is always で + は to Sudachi, and ために ため + に. A
     link of the index that partly overlaps a word or a name is left out.
4. **Furigana** (`src/furigana.rs`). Each word's reading is shared out among its runs of kanji. Where
   JmdictFurigana splits a run, each kanji gets its own reading, as in `[場所|ば|しょ]`. A
   person's furigana is kept as it is.

## Files

| File | |
| --- | --- |
| `data/index_words.tsv` | The entries the Tanaka index gives the words of Sudachi's parse, from the links of the index (export 2026-10-17). The script that counted them is gone. The library holds the table. |
| `resources/sudachi/` | SudachiPy's configuration and resources, which the library holds and writes beside the dictionary. |
| `tests/cases.rs` | The cases that shaped the check, the cut, the entries and the furigana: `cargo test -p bundler` (they need content.db and the data of `bundler data`). |

## In the app

`src/pack.rs` makes the content packs of the app: a pack has subtitle files (.srt, .ass), from
Jimaku or the user's own, which can be added and removed. It runs the stages above on the files
that are not done, each through the live API with the user's OpenRouter key, and builds the bundle
from what each file came to. It differs from the command line in 2 ways: no one reviews the
readings that both models fail, so their sentences are left out; and every stage is live. A failed
request stops a build with its reason, and the next build goes on from there. `bundler pack` does
the same from the command line.

`src/ass.rs` reads .ass files: the Japanese styles of a file of several languages, by their share
of kana, and the rows of a caption from television joined again, without its ruby.
