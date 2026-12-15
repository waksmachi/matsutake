# Ingest: JMdict, components, kanji details, reading counts, pitch accents, and frequency

This document describes the design of the `ingest` crate. `ingest` populates `content.db`, the
database of the app, from free public data sources.

## 1. Summary

`content.db` holds a graph of words and characters. The graph has 3 kinds of link:

- A written form of a word links to its kanji. 語学 links to 語 and 学.
- A character links to its direct components. 語 links to 言 and 吾. 吾 links to 五 and 口.
- A mutant links to its base. 亻 is the form of 人 on the left side of a kanji, so 亻 links
  to 人.

The `ingest` crate builds the graph in stages.

1. *JMdict* gives the words, with their written forms, readings, senses, glosses, and tags.
2. *KanjiVG* gives the component tree of each character, and its strokes in the order of writing.
3. `data/mutants.tsv`, a list in this repository, gives the mutant mapping.
4. *KANJIDIC2* gives the details of each character of the graph: its meanings and its readings.
   KANJIDIC2 adds no character to the graph.
5. *JmdictFurigana* gives the part of the reading of each word that belongs to each kanji. From
   it, ingest counts the words that read each character with each of its KANJIDIC2 readings.
6. *Kanjium* gives the pitch accents of each reading.
7. *Jiten* gives the frequency rank of each word in Japanese TV dramas, written in each of its
   written forms and in kana.
8. *Tatoeba* gives the frequency rank of each kanji: ingest counts the kanji of its Japanese
   sentences. Its furigana that people checked give how often each word is read each way, so
   ingest splits the rank of a written form between its readings, and ranks each card of the
   reviews.
9. Graph is written from memory into `content.db`.

## 2. Scope

This design covers 28 tables in 5 groups.

The graph:

| Table | Content |
| --- | --- |
| `word` | 1 row for each JMdict entry |
| `written_form_kanji` | Kanji of each written form |
| `character` | Each character that the other tables refer to |
| `character_component` | Direct components of each character |
| `mutant` | Base of each mutant |

The details of each character, from KANJIDIC2, KanjiVG, and Tatoeba:

| Table | Content |
| --- | --- |
| `character_meaning` | English meanings of each character (KANJIDIC2 `<meaning>`) |
| `character_reading` | On readings and kun readings of each character (KANJIDIC2 `<reading>`), with the number of words that use each reading (from JmdictFurigana) |
| `character_nanori` | Readings of each character that occur only in names (KANJIDIC2 `<nanori>`) |
| `character_stroke` | The strokes of each character in the order of writing, from KanjiVG: the path of each, and the direct component that draws it |
| `character_frequency` | The frequency rank of each kanji in the Japanese sentences of Tatoeba, and its count |

The structure of each JMdict entry:

| Table | Content |
| --- | --- |
| `written_form` | 1 row for each `<k_ele>` |
| `reading` | 1 row for each `<r_ele>` |
| `reading_restriction` | Written forms that a reading applies to (`<re_restr>`) |
| `sense` | 1 row for each `<sense>`, with its note (`<s_inf>`) |
| `gloss` | English glosses of each sense (`<gloss>`) |
| `sense_written_form` | Written forms that a sense applies to (`<stagk>`) |
| `sense_reading` | Readings that a sense applies to (`<stagr>`) |
| `furigana` | The part of a reading that belongs to each kanji of a written form, from JmdictFurigana |
| `accent` | The pitch accents of each reading, from Kanjium |
| `accent_tag` | The parts of speech that an accent belongs to, as `pos` tags |
| `written_form_frequency` | The frequency rank of the word written in each written form, from Jiten |
| `reading_frequency` | The frequency rank of the word written in kana as each reading, from Jiten |
| `card_frequency` | The frequency rank of each card: a spelling and a reading of a word, from Jiten and Tatoeba |

The JMdict tags:

| Table | Content |
| --- | --- |
| `tag` | 1 row for each tag, with its category and its description |
| `written_form_tag` | `<ke_inf>` tags of each written form |
| `reading_tag` | `<re_inf>` tags of each reading |
| `sense_tag` | `<pos>`, `<field>`, `<misc>`, and `<dial>` tags of each sense |

The provenance of the data:

| Table | Content |
| --- | --- |
| `source` | 1 row for each source, with its version, its licence, and its attribution text |

`Docs/future-work.md` lists the work that this design leaves out.

## 3. Terms

| Term | Meaning |
| --- | --- |
| Character | 1 code point after normalization. `character.id` is the code point. |
| Normalization | Function `jpdag::normalize`, which the pipeline applies to each code point from a source (section 6.1) |
| Written form | A spelling of a JMdict entry that is not kana alone. Each `<keb>` element gives 1 written form. Most written forms contain kanji, but some do not, for example ＵＦＯ and ビタミンＢ６. |
| Reading | A written form of a JMdict entry in kana. Each `<reb>` element gives 1 reading. |
| Sense | 1 meaning of a JMdict entry. Each `<sense>` element gives 1 sense. |
| Gloss | An English word or phrase for 1 sense, for example "a little". Each `<gloss>` element gives 1 gloss. A sense has 0 or more glosses. |
| Sense note | A free-text note about the use of 1 sense, for example "before a verb in negative form". The `<s_inf>` element gives the note. |
| Tag | A JMdict entity, for example `uk`, in 1 of 6 categories: `ke_inf`, `re_inf`, `pos`, `field`, `misc`, or `dial` |
| Group | A `<g>` element of KanjiVG. A group holds the strokes of 1 part of a character. |
| Stroke | A `<path>` element of KanjiVG: 1 stroke of the brush, as SVG path data in a box of 109 × 109 |
| KanjiVG entry | A `<kanji>` element of KanjiVG that stage 3 keeps. A KanjiVG entry describes 1 character. |
| Direct component | A component at the highest level of the groups of a character (section 6.4). 言 and 吾 are the direct components of 語. |
| KanjiVG component | A character that is a direct component of 1 or more KanjiVG entries |
| Mutant | A variant of a kanji that occurs as a component, for example 氵 |
| Base | Kanji of a mutant, for example 水 for 氵 |
| Uncovered character | A character with no KanjiVG entry, because KanjiVG does not cover it. An uncovered character has no `character_component` rows. |
| KANJIDIC2 entry | A `<character>` element of KANJIDIC2 that stage 6 keeps. A KANJIDIC2 entry describes 1 character. |
| Meaning | An English word or phrase for 1 character, for example "language" for 語. Each `<meaning>` element with no `m_lang` attribute gives 1 meaning. |
| On reading | A reading of a character that comes from Chinese, in katakana, for example ゴ for 語 |
| Kun reading | A native Japanese reading of a character, in hiragana, for example かた.る for 語. A `.` comes before the okurigana, and a `-` marks a prefix or a suffix. |
| Nanori | A reading of a character that occurs only in names, for example のぶ for 信, as in 信長 (のぶなが) |
| Mora | A unit of the rhythm of a reading. Each kana is 1 mora, except a small ゃ, ゅ, ょ, ぁ, ぃ, ぅ, ぇ, ぉ, or ゎ, which joins the kana before it: きょう is 2 morae, きょ and う. A small っ, ん, and ー are each 1 mora. `jpdag::kana::morae` splits a reading into its morae. |
| Frequency rank | The place of a word in a list of words in order of use: rank 1 is the most frequent. Jiten counts a word in 1 written form, or in kana, so a word can have a rank for each written form and for each reading: 一寸 is rank 47988 as 一寸, and rank 46 as ちょっと. A kanji has a rank among the kanji of the sentences of Tatoeba. |
| Common | A written form or a reading that JMdict marks with a priority element (`<ke_pri>` or `<re_pri>`), such as `spec1` or `news1` |
| Pitch accent | The pattern of high and low pitch of a reading in Tokyo Japanese. Its downstep gives it: the number of morae before the pitch falls, or 0 if it does not fall in the word. はし is 2 as 橋, 1 as 箸, and 0 as 端. A reading can have more than 1 accent. |

## 4. Datasources

| Source | File | Publisher | Licence | Use |
| --- | --- | --- | --- | --- |
| JMdict | `JMdict_e.gz` | EDRDG | CC BY-SA 4.0 | Entries, written forms, readings, senses, and tags |
| KanjiVG | `kanjivg-YYYYMMDD.xml.gz`, from the GitHub release | KanjiVG project | CC BY-SA 3.0 | Components and strokes of each character |
| KANJIDIC2 | `kanjidic2.xml.gz` | EDRDG | CC BY-SA 4.0 | Meanings and readings of each character, and the stroke count that the build report compares with KanjiVG |
| JmdictFurigana | `JmdictFurigana-YYYY-MM-DD.txt`, from the GitHub release | Doublevil | CC BY-SA, the licence of JMdict | The kanji of each written form that each part of its reading belongs to |
| Kanjium | `kanjium-accents-COMMIT.txt`, `data/source_files/raw/accents.txt` at a commit of the GitHub repository | Uros O. (mifunetoshiro) | CC BY-SA 4.0 | The pitch accents of each written form and reading |
| Jiten | `jiten-drama.zip`, the Yomitan frequency dictionary of the drama list of jiten.moe | Jiten | CC BY-SA 4.0 | The frequency rank of each word in the subtitles of Japanese TV dramas |
| Tatoeba | `tatoeba-YYYY-MM-DD/`: `jpn_sentences_detailed.tsv`, `jpn_indices.csv`, and `jpn_transcriptions.tsv` of a weekly export | Tatoeba | CC BY 2.0 FR | The count of each kanji in the Japanese sentences, and the readings of the words in the furigana that people checked |

The `fetch.sh` script downloads the sources into `crates/ingest/sources/`. The script sets the
KanjiVG release, for example r20250816. JMdict and KANJIDIC2 have no releases, so the script
downloads the current files. EDRDG publishes a new file of each on most days. JmdictFurigana has a
release each month. The script downloads the latest release, and names the file with the date of
its tag, for example `JmdictFurigana-2026-09-25.txt`, because the file holds no version. Kanjium
has no releases, so the script sets a commit, the last change of `accents.txt` (685d4d7, of
2024-06-16), and names the file with it, for example `kanjium-accents-685d4d7.txt`. Jiten
regenerates its lists each month. The script downloads the current drama list, and the `index.json`
of the zip gives its date.

`fetch-tatoeba.sh` downloads the exports of Tatoeba into `crates/ingest/sources/tatoeba-YYYY-MM-DD/`,
named by the date of the export, for `ingest` and for the sentence bundle of
`Docs/bundle-design.md`. `ingest` reads the Japanese sentences, the index, and the furigana.
Tatoeba publishes no kanji frequency list, so stage 10 counts the kanji itself.

Jiten counts the words of the subtitles of about 3,000 Japanese TV dramas. Its other lists, of
novels, games, and all media together, rank the vocabulary of written fiction higher, and the
drama list is the nearest to everyday speech. Words that no drama uses have no rank. Past rank
16000 or so, many words share a rank, because they occur a few times each: the ranks of rare words
are noise.

`data/mutants.tsv` is not a download. The first 19 rows of the file come from `japanese-radicals.csv`
of Kanji alive (CC BY 4.0), and the file's header credits Kanji alive (section 6.5).

`content.db` is a derivative of JMdict, KanjiVG, KANJIDIC2, JmdictFurigana, Kanjium, and Jiten, so
CC BY-SA applies to it. Its kanji ranks, and the readings that split the ranks of its cards, come
from Tatoeba, under CC BY 2.0 FR. The `source` table
holds the attribution that each licence asks for, so the app can show it.

The `ingest` binary reads local files only and has no network code. The arguments of the binary give
the path of each source file and the output directory. So the tests run offline, and a build uses
exactly the files that the arguments give.

## 5. Output schema

`jpdag::schema` holds these statements and `SCHEMA_VERSION`, the value of `PRAGMA user_version`.

```sql
CREATE TABLE word (
  id INTEGER PRIMARY KEY                                    -- JMdict ent_seq
) STRICT;

CREATE TABLE character (
  id INTEGER PRIMARY KEY                                    -- code point after normalization
) STRICT;

CREATE TABLE character_meaning (
  character_id INTEGER NOT NULL REFERENCES character(id),
  position     INTEGER NOT NULL,
  text         TEXT NOT NULL,
  PRIMARY KEY (character_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE character_reading (
  character_id INTEGER NOT NULL REFERENCES character(id),
  position     INTEGER NOT NULL,
  type         TEXT NOT NULL CHECK (type IN ('on', 'kun')),
  text         TEXT NOT NULL,
  word_count   INTEGER NOT NULL,                            -- words that use the reading
  common_word_count INTEGER NOT NULL,                       -- of those, the words with a rank
                                                            -- up to COMMON_RANK
  PRIMARY KEY (character_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE character_nanori (                             -- readings that occur only in names
  character_id INTEGER NOT NULL REFERENCES character(id),
  position     INTEGER NOT NULL,
  text         TEXT NOT NULL,
  PRIMARY KEY (character_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE character_component (
  character_id INTEGER NOT NULL REFERENCES character(id),
  component_id INTEGER NOT NULL REFERENCES character(id),
  PRIMARY KEY (character_id, component_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE character_stroke (                             -- the strokes of KanjiVG, in order
  character_id INTEGER NOT NULL REFERENCES character(id),
  position     INTEGER NOT NULL,                            -- the number of the stroke, from 1
  path         TEXT NOT NULL,                               -- SVG path data: M, then C, absolute,
                                                            -- in the 109 × 109 box of KanjiVG
  component_id INTEGER REFERENCES character(id),            -- the direct component that draws it
  PRIMARY KEY (character_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE written_form_kanji (
  written_form_id INTEGER NOT NULL REFERENCES written_form(id),
  kanji_id      INTEGER NOT NULL REFERENCES character(id),
  PRIMARY KEY (written_form_id, kanji_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE mutant (
  mutant_id INTEGER NOT NULL REFERENCES character(id),
  base_id   INTEGER NOT NULL REFERENCES character(id),
  PRIMARY KEY (mutant_id, base_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE written_form (
  id       INTEGER PRIMARY KEY,
  word_id  INTEGER NOT NULL REFERENCES word(id),
  position INTEGER NOT NULL,
  text     TEXT NOT NULL,
  UNIQUE (word_id, position)
) STRICT;

CREATE TABLE reading (
  id       INTEGER PRIMARY KEY,
  word_id  INTEGER NOT NULL REFERENCES word(id),
  position INTEGER NOT NULL,
  text     TEXT NOT NULL,
  no_kanji INTEGER NOT NULL CHECK (no_kanji IN (0, 1)),
  UNIQUE (word_id, position)
) STRICT;

CREATE TABLE reading_restriction (
  reading_id    INTEGER NOT NULL REFERENCES reading(id),
  written_form_id INTEGER NOT NULL REFERENCES written_form(id),
  PRIMARY KEY (reading_id, written_form_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE sense (
  id       INTEGER PRIMARY KEY,
  word_id  INTEGER NOT NULL REFERENCES word(id),
  position INTEGER NOT NULL,
  note     TEXT,
  UNIQUE (word_id, position)
) STRICT;

CREATE TABLE gloss (
  sense_id INTEGER NOT NULL REFERENCES sense(id),
  position INTEGER NOT NULL,
  text     TEXT NOT NULL,
  type     TEXT,
  PRIMARY KEY (sense_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE sense_written_form (
  sense_id      INTEGER NOT NULL REFERENCES sense(id),
  written_form_id INTEGER NOT NULL REFERENCES written_form(id),
  PRIMARY KEY (sense_id, written_form_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE sense_reading (
  sense_id   INTEGER NOT NULL REFERENCES sense(id),
  reading_id INTEGER NOT NULL REFERENCES reading(id),
  PRIMARY KEY (sense_id, reading_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE furigana (
  written_form_id INTEGER NOT NULL REFERENCES written_form(id),
  reading_id      INTEGER NOT NULL REFERENCES reading(id),
  position        INTEGER NOT NULL,
  start           INTEGER NOT NULL,                         -- index of the first character
  length          INTEGER NOT NULL,                         -- number of characters
  kana            TEXT NOT NULL,
  PRIMARY KEY (written_form_id, reading_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE accent (
  id         INTEGER PRIMARY KEY,
  reading_id INTEGER NOT NULL REFERENCES reading(id),
  position   INTEGER NOT NULL,
  downstep   INTEGER NOT NULL,                              -- morae before the fall in pitch,
                                                            -- or 0 for no fall
  UNIQUE (reading_id, position)
) STRICT;

CREATE TABLE accent_tag (
  accent_id INTEGER NOT NULL REFERENCES accent(id),
  tag_id    INTEGER NOT NULL REFERENCES tag(id),
  PRIMARY KEY (accent_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE written_form_frequency (
  written_form_id INTEGER PRIMARY KEY REFERENCES written_form(id),
  rank            INTEGER NOT NULL                          -- of the word in this written form
) STRICT;

CREATE TABLE reading_frequency (
  reading_id INTEGER PRIMARY KEY REFERENCES reading(id),
  rank       INTEGER NOT NULL                               -- of the word in kana, as this reading
) STRICT;

CREATE TABLE character_frequency (
  character_id INTEGER PRIMARY KEY REFERENCES character(id),
  rank         INTEGER NOT NULL,                            -- among the kanji of the sentences
                                                            -- of Tatoeba
  count        INTEGER NOT NULL                             -- of the kanji in those sentences
) STRICT;

CREATE TABLE card_frequency (                               -- the ranks of the cards of the
                                                            -- reviews: Docs/learning-design.md
  word_id  INTEGER NOT NULL REFERENCES word(id),
  spelling TEXT NOT NULL,                                   -- a written form, or a reading
  reading  TEXT NOT NULL,
  rank     INTEGER NOT NULL,                                -- among all the cards
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE TABLE tag (
  id          INTEGER PRIMARY KEY,
  category    TEXT NOT NULL,
  name        TEXT NOT NULL,
  description TEXT,
  UNIQUE (category, name)
) STRICT;

CREATE TABLE written_form_tag (
  written_form_id INTEGER NOT NULL REFERENCES written_form(id),
  tag_id        INTEGER NOT NULL REFERENCES tag(id),
  PRIMARY KEY (written_form_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE reading_tag (
  reading_id INTEGER NOT NULL REFERENCES reading(id),
  tag_id     INTEGER NOT NULL REFERENCES tag(id),
  PRIMARY KEY (reading_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE sense_tag (
  sense_id INTEGER NOT NULL REFERENCES sense(id),
  tag_id   INTEGER NOT NULL REFERENCES tag(id),
  PRIMARY KEY (sense_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE source (
  name        TEXT PRIMARY KEY,                             -- JMdict, KanjiVG, Kanji alive, KANJIDIC2,
                                                            -- JmdictFurigana, Kanjium, Jiten, or
                                                            -- Tatoeba
  version     TEXT,                                         -- the file's date, or a commit
  licence     TEXT NOT NULL,
  attribution TEXT NOT NULL
) STRICT;

CREATE INDEX written_form_text                  ON written_form(text);
CREATE INDEX reading_text                     ON reading(text);
CREATE INDEX written_form_kanji_kanji_id        ON written_form_kanji(kanji_id);
CREATE INDEX character_component_component_id ON character_component(component_id);
CREATE INDEX mutant_base_id                   ON mutant(base_id);
CREATE INDEX written_form_tag_tag_id            ON written_form_tag(tag_id);
CREATE INDEX reading_tag_tag_id               ON reading_tag(tag_id);
CREATE INDEX sense_tag_tag_id                 ON sense_tag(tag_id);
CREATE INDEX card_frequency_rank              ON card_frequency(rank);
```

The primary key of a table serves lookups in the direction of its first column. The indexes serve
the other direction: a word by its written form, the words that use a kanji, the characters that
contain a component, the mutants of a base, the written forms, readings, or senses with a tag, and
the cards in the order of their ranks.

`word` is represented by its JMdict `ent_seq`, and `character` is its code point.

`character_stroke` holds the strokes of each character that has a KanjiVG entry with strokes, so a
character with no rows is an uncovered character. `component_id` is NULL for a stroke that no
group of a direct component holds. No query reads it yet: it is there so that the app can show the
strokes of each component.

`content.db` does not record whether a character has a KANJIDIC2 entry: a character with no entry,
and a character whose entry has no meaning and no reading, look the same. `character_reading` has
no index on `text`.

This schema is `SCHEMA_VERSION` 11. Version 10 had no `character_stroke`, version 9 had no
`character_nanori`, version 8 had no
`card_frequency`, version 7 had no
`character_frequency`, version 6 had no
`character_reading.common_word_count`,
version 5 had no `written_form_frequency` and `reading_frequency`, version 4 had no `accent` and
`accent_tag`, version 3 had no `furigana`, version 2 had no `character_reading.word_count`, and
version 1 had no KANJIDIC2 tables.

Stage 2 gives the ids of `written_form`, `reading`, `sense`, and `tag` in the order of the word id and
the position, so 2 builds from the same files give the same ids. The ids change when JMdict changes.
For a reference that lasts across builds, the app must store the word id and the position, not the
id.

### Character identity

Normalization merges code points that are the same character. A mutant and its base look
different, so they stay 2 characters, and `mutant` links them. ⻖ and ⻏ look identical, but they
are 2 characters with 2 bases: ⻖ is the left form of 阜, as in 院, and ⻏ is the right form of 邑,
as in 部. KanjiVG names the right one in each kanji, so they also stay 2 characters.

| Code points | merged? |
| --- | --- |
| 亻 (U+4EBB) and 人 (U+4EBA) | No |
| ⻞ (U+2EDE) and 飠 (U+98E0) | No |
| ⻖ (U+2ED6), ⻏ (U+2ECF), and 阝 (U+961D) | No |
| ⺨ (U+2EA8) and 犭 (U+72AD) | Yes |

## 6. Pipeline

```
  JMdict_e.gz            kanjivg-*.xml.gz        data/mutants.tsv
       │                        │                       │
       ▼                        ▼                       ▼
  1 Parse JMdict          3 Parse KanjiVG ─────► 4 Read the mutants
       │                        │                       │
       ▼                        │                       │
  2 Build the word rows         │                       │
       │    │                   ▼                       │
       │    └─────────► 5 Complete the  ◄───────────────┘
       │                  character set
       │                        │
       │                        ▼
       │                6 Read KANJIDIC2 ◄────── kanjidic2.xml.gz
       │                        │
       │                        ▼
       ├──────────────► 7 Read the furigana ◄─── JmdictFurigana-*.txt
       │                        │
       │                        ▼
       ├──────────────► 8 Read the accents ◄──── kanjium-accents-*.txt
       │                        │
       │                        ▼
       ├──────────────► 9 Read the ranks ◄────── jiten-drama.zip
       │                        │
       │                        ▼
       │                10 Count the kanji ◄──── tatoeba-*/
       │                        │
       │                        ▼
       ├──────────────► 11 Rank the cards ◄───── tatoeba-*/
       │                        │
       │                        ▼
       └──────────────► 12 Write content.db
```

| Stage | Input | Output |
| --- | --- | --- |
| 1. Parse JMdict | `JMdict_e.gz` | Each entry, with its written forms, readings, senses, and tags |
| 2. Build the word rows | Stage 1 | Rows of `word`, `written_form_kanji`, the entry tables, and the tag tables |
| 3. Parse KanjiVG | `kanjivg-*.xml.gz` | Direct components and strokes of each KanjiVG entry |
| 4. Read the mutants | `data/mutants.tsv`, and the KanjiVG components of stage 3 | Candidate `mutant` rows |
| 5. Complete the character set | Stages 2, 3, and 4 | `character`, `character_component`, and `mutant` rows |
| 6. Read KANJIDIC2 | `kanjidic2.xml.gz`, and the character set of stage 5 | `character_meaning`, `character_reading`, and `character_nanori` rows |
| 7. Read the furigana | `JmdictFurigana-*.txt`, and the rows of stages 2 and 6 | `furigana` rows, and `character_reading.word_count` of each reading |
| 8. Read the accents | `kanjium-accents-*.txt`, and the rows of stage 2 | `accent` and `accent_tag` rows, and the `pos` tags that no sense has |
| 9. Read the ranks | `jiten-drama.zip`, and the rows of stage 2 | `written_form_frequency` and `reading_frequency` rows |
| 10. Count the kanji | `tatoeba-*/jpn_sentences_detailed.tsv`, and the character set of stage 5 | `character_frequency` rows |
| 11. Rank the cards | `tatoeba-*/jpn_indices.csv` and `jpn_transcriptions.tsv`, and the rows of stages 2 and 9 | `card_frequency` rows |
| 12. Write `content.db` | Stages 1 to 11 | `character_reading.common_word_count`, `character_stroke` rows of the character set, and `content.db` |

### 6.1 Normalization

Sources can write a particular character with different code points. For example, a source can write
the mouth radical as ⼝ (U+2F1D) or as 口 (U+53E3). Without normalization, these code points give 2
`character` rows for 1 character.

`jpdag::normalize` normalizes 1 code point, and gives 1 or more code points:

1. Apply [Normalization Form KC](https://www.unicode.org/reports/tr15/) (NFKC) to the code point.
2. If the From column of the table below holds the result, replace the result with the To value.

| From | To |
| --- | --- |
| ⺨ (U+2EA8) | 犭 (U+72AD) |
| ⺉ (U+2E89) | 刂 (U+5202) |
| ⺡ (U+2EA1) | 氵 (U+6C35) |

NFKC merges the Kangxi radicals and most compatibility ideographs with their unified ideographs. NFKC
does not change most code points of the CJK Radicals Supplement block. The table merges the 3 code
points of that block that are the same character as a unified ideograph. Each To value is a unified
ideograph. ⻖ and ⻏ are not in the table (section 5, Character identity).

The result can have more than 1 code point. For example, normalization gives 平成 for ㍻ (U+337B).

### 6.2 Stage 1: Parse JMdict

1. Read `JMdict_e.gz` as a stream of XML events.
2. Read each entity declaration of the DTD, and keep its name and its text.
3. For each `<entry>`, keep the `<ent_seq>` value.
4. For each `<k_ele>`, keep the `<keb>` text and the `<ke_inf>` tags. Keep whether the element
   holds a `<ke_pri>`: whether the written form is common.
5. For each `<r_ele>`, keep the `<reb>` text, the `<re_inf>` tags, and the `<re_restr>` texts. Keep
   whether the element holds `<re_nokanji/>`, and whether it holds a `<re_pri>`.
6. For each `<sense>`, keep the `<stagk>` and `<stagr>` texts. Keep the `<pos>`,
   `<field>`, `<misc>`, and `<dial>` tags. Keep the text of each `<gloss>`, and its `g_type` value.
   Keep the text of each `<s_inf>`.
7. Discard all other elements.

Stage 1 keeps the written forms, readings, senses, and glosses of an entry in file order.

JMdict writes each tag as an entity reference, for example `&uk;`. The document type definition (DTD)
gives a text for each entity, for example "word usually written using kana alone". The parser keeps
the name of the entity as the tag, and keeps the text as the description of the tag. So `&uk;`
becomes the tag `uk`, with the description "word usually written using kana alone". An entity that
the DTD does not declare also keeps its name, and its tag has no description.

Stage 1 also reads the file's version: the date in the comment `<!-- JMdict created:
YYYY-MM-DD -->`. If the file has no such comment, the version is NULL, and the build report says
so.

A parse error gives the line number in the decompressed file.

### 6.3 Stage 2: Build the word rows

Stage 2 turns each entry of stage 1 into rows. Each JMdict entry gives 1 `word` row.

#### Entry rows

1. For each written form of the entry, add 1 `written_form` row with its position.
2. For each reading of the entry, add 1 `reading` row with its position.
3. For each sense of the entry, add 1 `sense` row with its position and its note.
4. For each gloss of a sense, add 1 `gloss` row with its position in the sense and its `g_type`
   value.
5. For each `<re_restr>` text, add 1 `reading_restriction` row. The row links the reading to the
   written form of the same entry with that text.
6. For each `<stagk>` text, add 1 `sense_written_form` row in the same way.
7. For each `<stagr>` text, add 1 `sense_reading` row in the same way.
8. If a `<re_restr>`, `<stagk>`, or `<stagr>` text names no form of its entry, skip the restriction.
9. If a sense has no `<pos>` tag, give the sense the `<pos>` tags of the previous sense.
10. For each tag, add 1 `written_form_tag`, `reading_tag`, or `sense_tag` row.
11. Keep the ids of the common written forms and readings for stage 9. No table holds them.

The `g_type` value marks a gloss that is not a plain translation: `lit` (literal), `fig`
(figurative), `expl` (an explanation), or `tm` (a trademark). Most glosses have no `g_type`, so
`gloss.type` is NULL. The DTD lets a sense have no gloss, for a sense that is only a cross-reference.

`sense.note` is the text of the `<s_inf>` of the sense, or NULL if the sense has no `<s_inf>`. The
DTD lets a sense have more than 1 `<s_inf>`. In that case, `sense.note` joins the texts with "; ".

A restriction that names no form is an error in the source. Step 8 skips it, and the build report
lists it, so 1 error in a daily JMdict file does not stop the build. The reading or sense of a
skipped restriction then has no restriction for that form.

Step 9 applies a rule of the DTD: the `<pos>` tags of an earlier sense apply to the later senses,
until a sense gives new `<pos>` tags.

The category of a tag is the element that holds the tag. Each pair of category and name gives 1 `tag`
row, and the DTD gives its description. The name `ik` occurs in 2 elements, so `ik` gives 2 `tag`
rows.

#### Kanji links

The `written_form_kanji` rows link each written form to its kanji. For each written form, do these steps:

1. Normalize each code point of the written form.
2. Keep each code point with the Unicode property `Unified_Ideograph`.
3. Remove duplicate code points.
4. Add 1 `written_form_kanji` row for each code point in the result.

A written form without kanji, for example ＵＦＯ, gets no `written_form_kanji` rows. Stage 2 links
every other written form, including a form with the tag `iK`, `oK`, `rK`, or `sK`, and the
forms of a word whose senses have the tag `uk`. So ちょっと links to 鳥 and 渡 through its rare form 鳥渡. A
query that needs only the usual written forms filters the written forms. For example, the query can
take only the written form at position 1, exclude the forms with those 4 tags in `written_form_tag`, or
exclude the words whose first sense has `uk` in `sense_tag`. JMdict almost always lists the usual kanji
form first.

Step 2 removes kana, Latin letters, and marks. 々, 〆, and ヶ have no `Unified_Ideograph` property, so
人々 gives only 人, and 〆切 gives only 切. The ranges of the property come from
`PropList-18.0.0.txt`.

| Written form | `written_form_kanji` rows |
| --- | --- |
| 取り扱い | 取, 扱 |
| 一ヶ月 | 一, 月 |
| Tシャツ | None |
| 𠮟る (U+20B9F) | U+20B9F |
| U+FA19, a compatibility ideograph | 神 (U+795E), after normalization |
| 﨑 (U+FA11), a unified ideograph in the compatibility block | U+FA11 |

### 6.4 Stage 3: Parse KanjiVG

KanjiVG draws each character as a tree of groups. The top group is the `<g>` element directly inside
a `<kanji>` element. Each group can name its part in a `kvg:element` attribute. This tree shows the
groups of 語:

```
語                    the top group
├── 言                a direct component of 語
│   └── 口            not visited
└── 吾                a direct component of 語
    ├── 五            not visited
    └── 口            not visited
```

Stage 3 walks down from the top group. On each path, the first group that names 1 character, other
than the character of the entry, gives a direct component. The walk stops there. The direct
components of 吾 come from the KanjiVG entry of 吾, not from the groups inside 語. So each character
has 1 set of direct components.

1. Read `kanjivg-YYYYMMDD.xml.gz` as a stream of XML events.
2. Take each `<kanji>` element whose `id` ends with the code point, for example `kvg:kanji_08a9e`.
3. Ignore each `<kanji>` element whose `id` has a suffix after the code point, for example
   `kvg:kanji_08a9e-Kaisho`.
4. Read the code point from the hexadecimal digits of the `id`.
5. If normalization changes the code point, ignore the `<kanji>` element.
6. Visit the child groups of the top group.
7. If a group has a `kvg:element` attribute, normalize the value.
8. If the result is 1 character, and not the character of the entry, record the result as a direct
   component.
9. If a group gives a direct component, do not visit the child groups of that group.
10. If a group gives no direct component, visit the child groups of that group.
11. Remove duplicate direct components.

Step 3 ignores the variant styles of a character, such as Kaisho, because the standard entry gives
the components. Step 5 ignores the entries of code points that `character` never holds. The KanjiVG
entry of the normalized code point gives the components of that character.

The parser reads `kvg:element` and ignores `kvg:original`. `kvg:element` names the shape as drawn,
and `kvg:original` names the kanji that the shape comes from. A group with `kvg:element="亻"` and
`kvg:original="人"` gives the direct component 亻. The link from 亻 to 人 comes from
`mutant` (stage 4).

KanjiVG gives some components without a code point. KanjiVG then uses a Chinese Document Processing
(CDP) code, for example `CDP-8BD0`, or an ideographic description sequence, for example `⿱日隹`. A
group with such a component gives no direct component, so the parser visits its child groups. The
build report lists these groups.

**Strokes.** Each `<path>` element of a KanjiVG entry is 1 stroke, at any depth of the groups.
KanjiVG writes the strokes in the order of writing, and ends the `id` of each with `-s` and its
number, as in `kvg:08a9e-s1`. These are the first 2 strokes of 語:

```xml
<g id="kvg:08a9e-g1" kvg:element="言" kvg:position="left" kvg:radical="general">
  <path id="kvg:08a9e-s1" kvg:type="㇔" d="M26,15.25c2.82,1.41,7.29,5.8,8,8"/>
  <path id="kvg:08a9e-s2" kvg:type="㇐" d="M12.37,32.97c1.25,0.28,2.88,0.66,4.36,0.53c7.02-0.59,…"/>
```

1. Number the `<path>` elements of the entry in file order, from 1.
2. If the `id` of a stroke does not end with `-s` and its number, list the stroke in the build
   report. The number of the file order stays.
3. Read the `d` attribute with `jpdag::stroke::parse_path`. KanjiVG writes 1 `M` or `m`, then `C`,
   `c`, `S`, and `s` commands. The function gives absolute coordinates, and makes each `S` or `s`
   a `C` whose first control point is the reflection of the last control point of the curve
   before.
4. If the path has another command, such as a line or `z`, a second move, or no curve, stop the
   build, with the line number.
5. Write the path again with `jpdag::stroke::format_path`: `M`, then a `C` for each curve, each
   number rounded to 2 decimals. The first stroke of 語 becomes `M26,15.25 C28.82,16.66
   33.29,21.05 34,23.25`.
6. The component of the stroke is the direct component of the group that holds it, at any depth:
   the second stroke of 語 is in the group 言, and the fifth in 口 inside 言, so both have the
   component 言. A stroke that no group of a direct component holds has none.

The path keeps SVG syntax, so a developer can paste it into an SVG file, and the dictionary reads it
with the same function. Absolute coordinates with `C` alone make each stroke a start point and a
list of curves, which the app draws with no SVG parser. Stage 12 writes the strokes of the
characters of the character set. The KanjiVG release r20250816 gives strokes to 5,619 of them,
and to 3,008 of the 3,017 kanji with a rank; 68,483 strokes in all.

Stage 3 also reads the file's version: the date in the header comment "This file was generated
on YYYY-MM-DD". If the file has no such comment, the version is NULL, and the build report says so.

### 6.5 Stage 4: Read the mutants

`data/mutants.tsv` lists the mutants and their bases. A person keeps the list. Each line has 2
columns, separated by a tab: the mutant and base. A line that starts with `#` is a comment. The
file is `crates/ingest/data/mutants.tsv`. The binary includes the file when it compiles, so the file
is not an argument of the binary, and the integration test uses the same list.

1. Read `data/mutants.tsv`.
2. Normalize the mutant and base of each line.
3. If a column does not give exactly 1 character, stop the build.
4. If the mutant and base are the same character, stop the build.
5. If 2 lines give the same mutant, stop the build.
6. If a mutant is not a KanjiVG component, list the mutant in the build report.
7. Add each line as a stage 4 row.

Steps 3 to 5 stop the build, because an error in the list is an error in this repository, not in a
source. Step 5 means that a mutant has exactly 1 base, so a link to a mutant can go to its base.
Kanji alive gives 阝 for 2 radicals. The list has ⻖ for the left form of 阜 and ⻏ for the right
form of 邑, the code points that KanjiVG uses.

The first 19 rows come from `japanese-radicals.csv` of Kanji alive:

| Mutant | Base | Mutant | Base | Mutant | Base |
| --- | --- | --- | --- | --- | --- |
| 亻 | 人 | 氵 | 水 | 扌 | 手 |
| 忄 | 心 | ⺗ | 心 | ⺌ | 小 |
| 飠 | 食 | 刂 | 刀 | 犭 | 犬 |
| 灬 | 火 | ⺤ | 爪 | 耂 | 老 |
| 礻 | 示 | 衤 | 衣 | ⻌ | 辵 |
| 攵 | 攴 | 艹 | 艸 | ⻖ | 阜 |
| ⻏ | 邑 | | | | |

The other 4 rows are additions:

| Mutant | Base | Reason |
| --- | --- | --- |
| ⻞ | 食 | Kanji alive gives 飠 as a form of 食, but not ⻞. KanjiVG uses both. |
| 罒 | 网 | Kanji alive writes the net top as ⺫ (U+2EAB), the code point of the eye radical. |
| 氺 | 水 | Kanji alive gives 氺 with no position. |
| 覀 | 西 | Kanji alive gives the west top as ⻃ with no position, and with the base 襾. KANJIDIC2 gives 覀 as a variant of 西, and the list follows KANJIDIC2. |

Some bases occur in few words. For example, 艸 occurs in 4 JMdict entries, and 辵 occurs in 1. The
list keeps these rows, because `mutant` records the base that each mutant comes from.

### 6.6 Stage 5: Complete the character set

Stage 5 finds each character that `content.db` needs. The set starts with the kanji of the words.
Then the set grows with the components of each character and the base of each mutant, until
no new character joins. Each character in the set gives 1 `character` row. Each direct component of a
character gives 1 `character_component` row.

1. Add each kanji of the stage 2 rows to the character set.
2. Take a character from the set that stage 5 did not examine.
3. If the character has a KanjiVG entry, add each direct component of the character to the set.
4. If the character is the mutant of a stage 4 row, add the base of the row to the set.
5. Repeat steps 2 to 4 until stage 5 examines each character in the set.
6. Discard each stage 4 row whose mutant is not in the set.

Step 4 adds 人 to the set when 亻 is in the set, also if no word uses 人. Step 6 keeps only the
mutants that the graph uses.

An uncovered character has a `character` row and no `character_component` rows. For example, 𠮟 is
the kanji of a word, and 𠂉 is a component of 毎. KanjiVG has no entry for either character, so both
are uncovered characters.

### 6.7 Stage 6: Read KANJIDIC2

KANJIDIC2 has 1 `<character>` element for each kanji of 3 Japanese standards (JIS X 0208, 0212, and
0213). Stage 6 keeps the entries of the characters that stage 5 found, and gives each of those
characters its details. This element shows the parts of the entry of 語 that stage 6 reads:

```xml
<character>
  <literal>語</literal>
  <reading_meaning>
    <rmgroup>
      <reading r_type="pinyin">yu3</reading>
      <reading r_type="ja_on">ゴ</reading>
      <reading r_type="ja_kun">かた.る</reading>
      <reading r_type="ja_kun">かた.らう</reading>
      <meaning>word</meaning>
      <meaning>speech</meaning>
      <meaning>language</meaning>
      <meaning m_lang="fr">mot</meaning>
    </rmgroup>
  </reading_meaning>
</character>
```

1. Read `kanjidic2.xml.gz` as a stream of XML events.
2. For each `<character>`, read the `<literal>` text.
3. If the literal, as the file writes it, is not a character of the character set of stage 5,
   ignore the element.
4. Keep the text of each `<reading>` whose `r_type` is `ja_on` or `ja_kun`, with the type `on` or
   `kun`.
5. Keep the text of each `<meaning>` that has no `m_lang` attribute.
6. Keep the text of each `<nanori>`.
7. Keep the number of the first `<stroke_count>`. The next ones of an entry are common miscounts.
8. Discard all other elements.
9. If 2 elements give the same character, stop the build.

Stage 6 keeps the readings of an entry in file order, with 1 sequence of positions for the on
readings and the kun readings together. It keeps the meanings and the nanori in file order. Each
reading gives 1 `character_reading` row, each meaning gives 1 `character_meaning` row, and each
nanori gives 1 `character_nanori` row.

Step 3 means that KANJIDIC2 adds no character. The words and their components decide the character
set. A character that only KANJIDIC2 knows would have a page that no word and no component links
to.

Step 3 does not normalize the literal. The character set holds normalized code points only, so the
entry of a compatibility ideograph, for example U+FA19, matches no character, and step 3 ignores
it. Normalization replaces U+FA19 with 神, and 神 has its own entry. If step 3 normalized the
literal, 2 entries would give 神.

**Stroke count.** No table holds the stroke count of KANJIDIC2: the kanji page counts the strokes
of KanjiVG, which it draws. The build report lists each character whose number of KanjiVG strokes
is not its KANJIDIC2 stroke count, as a check of the 2 sources: 93 characters with r20250816, 43 of
them with a rank, such as 僅 (13 and 12) and 噌 (15 and 14).

**Kun readings.** Stage 6 keeps the text as KANJIDIC2 writes it, with the `.` and the `-`, for
example かた.る and なま-. The dictionary decides how to show these marks.

**Nanori.** The nanori are readings of the kanji in names, for example のぶ for 信, as in 信長
(のぶなが). They let a check of a reading accept a name that no dictionary lists, kanji by kanji.
They have a table of their own, and not the type `nanori` in `character_reading`: the kanji page
lists the rows of `character_reading` as the readings of the kanji, and its word counts count
words, which never read a kanji with a reading of names only. 1,279 kanji of the character set have
nanori.

**Meanings.** KANJIDIC2 also gives meanings in French, Spanish, and Portuguese. The app is in
English, as its JMdict file is, so step 5 keeps the English meanings only. Some characters have an
entry with no English meaning, and some have an entry with no on reading and no kun reading. Such a
character has no rows in that table.

**Mutants.** KANJIDIC2 has an entry for most of the mutants, because they are in JIS X 0212. Its
meaning is often the name of the radical, for example "radical number 9" for 亻, and not a meaning
that helps a learner. Stage 6 keeps these meanings as they are. The dictionary can show the meaning
of the base in their place, through `mutant`.

**What stage 6 discards:**

| Element | Content | Reason |
| --- | --- | --- |
| `<freq>` | Rank of a character in a count of newspaper text | No list uses it |
| `<grade>` | School list that holds a character: the year of elementary school, the other Jōyō kanji, or the kanji for names | No page shows it |
| `<jlpt>` | Level of the Japanese Language Proficiency Test | The levels are those of the test before 2010, which had 4 levels and not 5 |
| `<rad_name>` | Name of a radical, for example りっしんべん for 忄 | Needs a place on the mutant page |
| `<radical>`, `<variant>`, `<dic_number>`, `<query_code>`, `<codepoint>` | Radical number, variants, and references to printed dictionaries | No page shows them |
| `<reading>` of another `r_type` | Readings in Chinese, Korean, and Vietnamese | Not Japanese |

Stage 6 also reads the file's version: the text of `<date_of_creation>` in the `<header>` element.
If the file has no such element, the version is NULL, and the build report says so.

A parse error gives the line number in the decompressed file.

### 6.8 Stage 7: Read the furigana

A kanji page lists the readings of the kanji in order of use. KANJIDIC2 gives the readings, but not
how many words use each. JmdictFurigana gives, for each written form and reading of a JMdict entry,
the part of the reading that belongs to each kanji:

```
語学|ごがく|0:ご;1:がく
語る|かたる|0:かた
今日|きょう|0-1:きょう
```

Each line holds the written form, the reading, and the parts: the index of a character in the
written form (or a range of characters), then its kana. Stage 7 keeps the parts of each written
form and reading, so the app can show furigana. For each KANJIDIC2 reading of each character, it
also counts the words that read the character with that reading.

1. Read `JmdictFurigana-*.txt` line by line. A line that does not have 3 fields, or a part outside
   its written form, stops the build, with its line number.
2. Find the written forms and readings of the words with that written form and that reading. If
   there is none, count the line in the build report, and skip it.
3. Give each written form and reading 1 `furigana` row for each part, in order: the index of its
   first character, its number of characters, and its kana. A written form and a reading that
   already have rows keep the rows of their first line.
4. For each part of 1 character: normalize the character, and take its KANJIDIC2 readings. Skip a
   part for a range of characters, such as 今日, because it reads no single kanji.
5. Compare the kana of the part with each reading (below). If no reading matches, count the part
   in the build report.
6. If more than 1 kun reading matches, take the reading whose okurigana share the most kana with
   the text after the character in the written form. A tie goes to the first reading.
7. Add the words of the line to the words of the reading.

`word_count` is the number of different words of a reading. A word that reads the character with
the same reading in 2 written forms counts once. Stage 12 also counts the words of each reading
whose frequency rank is up to `jpdag::schema::COMMON_RANK`, as
`character_reading.common_word_count`, so that a reading of many rare compounds comes after a
reading of fewer, common words. The rank of a word is the best rank of its cards (stage 11), as
`jpdag::dictionary` says.

**The comparison.** An on reading becomes hiragana. A kun reading loses its okurigana, the text
after the `.`, because the furigana do not cover okurigana: かた.る becomes かた. The `-` of a
prefix or a suffix goes. The kana of the part match the reading if they equal it, or equal it with
the sound changes of a compound:

- a voiced first kana (rendaku): ぼん for ほん in 三本, and ぱ or ば for は
- a small っ for a last つ, ち, く, or き (sokuon): がっ for がく in 学校

Other sound changes, and the readings that KANJIDIC2 does not list, match no reading. The file name
gives the version of JmdictFurigana. If the name has no date, the version is NULL, and the build
report says so.

### 6.9 Stage 8: Read the accents

Kanjium gives the pitch accents of each written form and reading:

```
橋	はし	2
１０月	じゅうがつ	4,0
２つ	ふたつ	(副)0,(名)3
ああ		0
```

Each line holds the written form, the reading, and the accents, with a tab between them. A word in
kana alone has its kana as the written form, and no reading. Each accent is its downstep. 2 or more
accents are variants, in order. A part of speech in brackets holds for each accent after it, up to
the next part of speech: ２つ is 0 as an adverb (副), and 3 as a noun (名). `(名;形動)` gives 2 parts
of speech. Kanjium writes 5 parts of speech, and stage 8 gives each the JMdict `pos` tag of the same
part of speech:

| Kanjium | `pos` tag |
| --- | --- |
| 名 | `n` |
| 副 | `adv` |
| 形動 | `adj-na` |
| 代 | `pn` |
| 感 | `int` |

1. Read `kanjium-accents-*.txt` line by line. A line that does not have 3 fields, an accent that is
   not a number, or an unknown part of speech stops the build, with its line number.
2. Skip an accent whose downstep is greater than the number of morae of its reading, and count it
   in the build report. An accent with the downstep of an earlier accent of the line joins it, with
   the parts of speech of both: `(副)0,1,(感)1` gives 0 as an adverb, and 1 as an adverb and an
   interjection. If either has no part of speech, the joined accent has none, because it belongs
   to each part of speech. A written form and a reading that repeat keep the accents of their
   first line.
3. For each reading, take the written forms that it reads, in position order: each written form of
   its word, or the written forms of its `<re_restr>` restrictions. A reading with `<re_nokanji/>`
   reads none.
4. The first written form with a line gives the accents of the reading. A later written form adds
   only the accents with a downstep that the reading does not have: 十月 gives じゅうがつ 4, and
   １０月 adds 0, so じゅうがつ has 4 and 0.
5. A reading that reads no written form takes the accents of the line with its kana and no
   reading. A reading that reads a written form never takes such a line: the line of a word in kana
   alone, such as はし, is not the accent of 橋 or 箸.
6. A reading with no accents takes the accents of the first reading of its word that is the same in
   hiragana: チョット takes the accents of ちょっと. The 2 readings are the same word with the same
   sound, so they have the same accent. Count these readings in the build report.
7. Give each accent of each reading 1 `accent` row, with its position, and 1 `accent_tag` row for
   each of its parts of speech. If no sense uses a `pos` tag, add the tag, with its description
   from the JMdict DTD.
8. Count the lines that give no reading an accent in the build report.

Kanjium does not name a JMdict entry, only a written form and a reading. 2 entries with the same
written form and reading get the same accents, though their accents can differ. A reading that has
no line, and no reading of its word to take accents from, has no `accent` rows: stage 8 does not
compute an accent from the accents of the parts of a word. The file name gives the version of
Kanjium. If the name has no commit, the version is NULL, and the build report says so.

### 6.10 Stage 9: Read the ranks

The drama list of Jiten is a Yomitan frequency dictionary: a zip with `index.json` and
`term_meta_bank_1.json`. Each entry of the bank is a term and a rank:

```
["方",       "freq", {"reading": "ほう",     "frequency": {"value": 206,   "displayValue": "206"}}]
["一寸",     "freq", {"reading": "ちょっと", "frequency": {"value": 47988, "displayValue": "47988"}}]
["一寸",     "freq", {"reading": "ちょっと", "frequency": {"value": 46,    "displayValue": "46㋕"}}]
["ちょっと", "freq", {"value": 46, "displayValue": "46㋕"}]
```

An entry with a reading is a written form and a reading of 1 word. Its rank is the rank of the word
in that written form, or with the mark ㋕, the rank of the word in kana as that reading: 一寸 is
rank 47988 as 一寸, and rank 46 as ちょっと. Jiten gives the written form 1 rank, so its entries
with each reading of the word give the same rank. An entry with no reading is a reading in kana.
Jiten gives it to the first word that has it, from the most frequent word, and it writes each
reading in kana once. The entries do not name the JMdict entry.

1. Read `index.json`. Its revision, such as `Jiten (Drama) 26-10-09`, gives the version
   2026-10-09.
2. Read each `term_meta_bank_N.json` in the order of N. A bank that is not a list of entries stops
   the build.
3. For an entry with a reading: find the words with that written form and that reading. If there is
   none, count the entry in the build report, and skip it. If there is 1, give the rank to its
   written form, or with the mark ㋕, to its reading.
4. For an entry with no reading: if an entry with a reading gave the same rank to a reading with
   that text, the entry is the same word in kana. Skip it.
5. Else, find the words in kana alone with that reading, or if there are none, all words with that
   reading. If there is 1, give the rank to its reading.
6. If step 3 or 5 finds 2 or more words, give the rank to the only 1 whose written form (for a rank
   with no mark) or reading (for a rank with ㋕) is common. Jiten counts from the most frequent
   word, and JMdict marks the frequent words as common: は is the particle (`spec1`) and "yes" in
   kana alone, and the particle has the rank. If no word, or 2 or more words, are common, count the
   entry in the build report, and skip it.
7. A written form or a reading with 2 or more ranks keeps the smallest.

The ranks of the list are the ranks of Jiten: rank 1 is the most frequent, and words that occur
the same number of times share a rank. Stage 9 does not cut the list: the dictionary decides how to
use the ranks of rare words. The file gives the version of Jiten. If `index.json` has no revision,
the version is NULL, and the build report says so.

### 6.11 Stage 10: Count the kanji

`jpn_sentences_detailed.tsv` holds 1 Japanese sentence on each line: its id, the language, the
text, the author, and 2 dates, separated by tabs.

1. Normalize the text of each sentence (section 6.1).
2. Count each kanji of the text, each time that it occurs. A kanji is a code point of the CJK
   Unified Ideographs blocks: U+4E00 to U+9FFF, U+3400 to U+4DBF, and U+20000 to U+3FFFF. 々 and
   〆 stand for kanji, but are not kanji.
3. Rank the kanji by their count: rank 1 is the most frequent. Kanji with the same count share the
   rank of the first of them, as the ranks of Jiten do.
4. Give a `character_frequency` row to each kanji of the character set of stage 5. A kanji of the
   sentences that is not in the set keeps its place in the ranks, and the build report lists it.

The name of the folder gives the version, the date of the export: `tatoeba-2026-10-17` gives
2026-10-17. If the name has no date, the version is NULL, and the build report says so.

The export of 2026-10-17 has 248,939 sentences and 1,187,289 kanji. 3,017 kanji of the character
set have a rank, from 彼 (1), 私 (2), and 女 (3) to the 357 kanji that occur once (2663). Most of
the sentences come from the Tanaka Corpus, sentences that students wrote, so its ranks favour 彼
and 私.

### 6.12 Stage 11: Rank the cards

A card of the reviews is a spelling and a reading of 1 word: a written form with 1 of its readings,
or a reading in kana (`Docs/learning-design.md`, section 4). Jiten ranks written forms, not
readings, and gives each reading of a form the rank of the form: 一人 is 619 as ひとり and as
いちにん. The furigana of Tatoeba say how each word is read: MeCab made them, and people corrected
108,266 of the 249,037 sentences. Only the corrected ones count, because the automatic ones read
日本 as にっぽん 951 times and as にほん 175 times. The code that reads the index is in
`crates/jpdag/src/tatoeba_index.rs`, which the bundler shares.

1. Read the furigana of `jpn_transcriptions.tsv` that have a user, so a person checked them, and
   that spell their sentence.
2. For each of those sentences, find each word of its line of `jpn_indices.csv`: its JMdict entry,
   as the bundle of `Docs/bundle-design.md` finds it, but with the ranks of stage 9, and its
   characters in the sentence.
3. Read the furigana over the characters of the word. Text with no furigana reads as itself. A run
   of kanji with 1 reading that crosses the edge of the word gives no reading.
4. Count the reading of the entry that it is: the same text, then the same text in hiragana, then,
   for an inflected word (行った of 行く), the reading that it starts with, but for its last kana.
5. Give each written form with a Jiten rank, and not search-only (`sK`), the frequency 1 / rank.
6. Split it between the readings of the form: the readings of its word that are not `no_kanji`,
   not search-only (`sk`), and not limited to other forms. For k readings, a reading has the share
   (count + prior) / (total + 1), where total is the sum of the counts of the k readings. The
   first reading, in JMdict's order, has the prior 0.95, and the others split 0.05. A total under
   3 counts as 0.
7. Give each reading whose kana rank counts for its word (as `jpdag::dictionary` says) a card of
   its own, with the frequency 1 / kana rank.
8. Rank the cards by frequency: rank 1 is the most frequent. Cards of the same frequency share the
   rank of the first of them.

With the export of 2026-10-17, the corrected furigana of 38,496 sentences of the index give
248,939 readings, 160,529 cards have a rank, and Tatoeba splits 503 of the 5,601 written forms with
a rank and 2 or more readings. `Docs/learning-design.md` (section 6.1) says why a speech corpus is
not used.

### 6.13 Stage 12: Write `content.db`

Stage 12 writes a new file and replaces `content.db` only after all checks pass. A failed build thus
leaves the previous `content.db` unchanged.

1. Open `content.db.tmp` in the output directory.
2. Create the 28 tables and the indexes with the statements of `jpdag::schema`.
3. Set `PRAGMA user_version` to `SCHEMA_VERSION`.
4. Insert all rows in 1 transaction.
5. Run `PRAGMA foreign_key_check`.
6. If the check returns a row, stop the build.
7. Run `VACUUM`.
8. Rename `content.db.tmp` to `content.db`.

The foreign keys are off during the insert. Step 5 checks all rows at the end, and the error gives
the number of rows that fail. A failed build deletes `content.db.tmp`.

Stage 12 writes 1 `source` row for JMdict, KanjiVG, Kanji alive, KANJIDIC2, JmdictFurigana,
Kanjium, Jiten, and Tatoeba. The code holds the licence and the attribution text of each source.
The versions of JMdict, KanjiVG, KANJIDIC2, JmdictFurigana, Kanjium, Jiten, and Tatoeba come from
stages 1, 3, 6, 7, 8, 9, and 10. The version of Kanji alive is NULL, because `data/mutants.tsv`
holds its data.

The `rusqlite` crate compiles its own SQLite, so `ingest` and the app use the same SQLite version.

## 7. Build report

The binary prints the build report and writes it to `build-report.txt` in the output directory. The
report shows what the sources gave and what the pipeline discarded:

- version of each source
- number of rows in each table
- number of characters with a KanjiVG entry, and the number of uncovered characters
- each kanji of a word with no KanjiVG entry
- each direct component with no KanjiVG entry
- each JMdict tag that the DTD does not declare
- each `<re_restr>`, `<stagk>`, or `<stagr>` restriction that stage 2 skips, with the `ent_seq` of
  its entry
- each KanjiVG group whose `kvg:element` value does not give exactly 1 code point after normalization
- number of characters with strokes
- each KanjiVG stroke whose `id` does not end with `-s` and its number
- each character whose number of KanjiVG strokes is not its KANJIDIC2 stroke count, with both
- each `mutant` row
- each mutant in `data/mutants.tsv` that is not a KanjiVG component
- number of characters with a KANJIDIC2 entry, and the number of KANJIDIC2 entries that stage 6
  ignores
- each character with no KANJIDIC2 entry, in 3 lists: the kanji of a word, the mutants, and the
  other components
- each character with a KANJIDIC2 entry and no English meaning
- number of characters with a nanori
- number of JmdictFurigana lines, and the number of lines that are not a written form and a
  reading of 1 word
- number of parts of 1 kanji whose kana are none of its KANJIDIC2 readings
- number of KANJIDIC2 readings that 1 or more words use
- number of Kanjium lines, the number of lines that give no reading an accent, and the number of
  accents after the last mora of their reading
- number of readings with an accent, and the number of readings that take the accents of another
  reading of their word
- number of Jiten entries, the number of entries that are no word, the number of entries of 2 or
  more words that go to the 1 common word, and the number that go to no word
- number of words with a rank
- number of Tatoeba sentences and of the kanji in them, the number of kanji with a rank, and each
  kanji of the sentences that is not in the character set
- number of sentences of the Tatoeba index with checked furigana, and of the words that they give
  a reading, the number of cards with a rank, and the number of written forms with a rank and 2 or
  more readings, and of those that Tatoeba splits
- size of `content.db`

## 8. Tests and CI

The tests have 3 levels:

| Level | Location | Data | Runs in |
| --- | --- | --- | --- |
| Unit tests | A `#[cfg(test)]` module in each source file | Inline fixtures | `cargo test --workspace` |
| Integration test | `tests/pipeline.rs` | `tests/fixtures/` | `cargo test --workspace` |
| Build checks | `tests/build_checks.rs` | A full build from `sources/` | CI, after a full build |

No unit test and no integration test reads `sources/` or uses the network. Appendix A lists the test
cases.

### Build checks

The build checks test properties of the real data that the fixtures cannot show. The checks are
ignored tests, so `cargo test` does not run them. To run the checks after a full build, use:

```
cargo test -p ingest --test build_checks -- --ignored
```

| Check | Condition |
| --- | --- |
| `foreign_keys_hold` | `PRAGMA foreign_key_check` returns no rows |
| `golden_component_edges_exist` | `content.db` holds each `character_component` row in `tests/golden_edges.tsv`, for example 語 → 言, 語 → 吾, 吾 → 五, 吾 → 口, 休 → 亻, and 休 → 木 |
| `one_word_for_each_jmdict_entry` | Number of `word` rows equals the number of JMdict entries |
| `components_make_no_cycle` | `character_component` rows make no cycle |
| `expected_mutants_exist` | `mutant` holds 亻 → 人, 氵 → 水, 忄 → 心, ⺗ → 心, ⻞ → 食, and 艹 → 艸 |
| `one_row_for_each_jmdict_element` | Numbers of `written_form`, `reading`, `sense`, and `gloss` rows equal the numbers of `<k_ele>`, `<r_ele>`, `<sense>`, and `<gloss>` elements in JMdict |
| `each_word_has_a_reading_and_a_sense` | Each `word` row has 1 or more `reading` rows and 1 or more `sense` rows |
| `sources_have_versions` | `source` holds JMdict, KanjiVG, Kanji alive, KANJIDIC2, JmdictFurigana, Kanjium, Jiten, and Tatoeba, and the rows of all but Kanji alive have a version |
| `cards_have_ranks_by_their_readings` | 日本＝にほん and 一人＝ひとり are in the top 1,000, ahead of 日本＝にっぽん and far ahead of 一人＝いちにん; 言う＝いう is ahead of 言う＝ゆう; 一度＝いちど is far ahead of 一度＝ひとたび; きれい in kana is ahead of 綺麗; and no search-only form has a card |
| `kanji_have_frequency_ranks` | 人, 日, and 一 are in the top 20, 道 has a better rank than 径, and 2,500 or more kanji have a rank |
| `kanji_have_their_nanori_apart` | 信 has the nanori のぶ, which is not 1 of its readings |
| `kanji_have_their_strokes` | 語 has 14 strokes whose paths `jpdag::stroke::parse_path` reads, the first 7 with the component 言 and the last 7 with 吾, and 3,000 or more kanji with a rank have strokes |
| `golden_character_details_exist` | 語 has the meanings word, speech, and language in that order, the on reading ゴ, and the kun readings かた.る and かた.らう |
| `mutants_keep_their_radical_meanings` | 氵 has the meaning water, and ⻞, which has no KANJIDIC2 entry, has no meaning and no reading |
| `readings_have_word_counts` | More words use ゴ of 語 than かた.る, かた.る has a count, and ガク of 学 has a count of 100 or more |
| `words_have_frequency_ranks` | The particles は, が, を, and に, in kana alone, are in the top 10. 方 as ほう has a better rank than 方 as かた. ちょっと of 一寸 has a rank of 100 or better in kana, and a worse rank as 一寸. |
| `readings_have_accents` | はし has the accent 2 as 橋, 1 as 箸, and 0 as 端. トリ of 鳥 has the accents of とり. ちょいと of 一寸 has 0 with `adv`, and 1 with `adv` and `int`. |

### CI

`.github/workflows/ci.yml` has 2 jobs:

| Job | Steps |
| --- | --- |
| `test` | `cargo fmt --check`, `cargo clippy`, and `cargo test --workspace` |
| `build-checks` | `fetch.sh`, `fetch-tatoeba.sh`, a full build, and the build checks |

The workflow runs on each pull request, on each push to `main`, and each Monday. The Monday run
checks new source data. The `build-checks` job keeps the sources in the cache for 1 day,
so the job downloads the sources 1 time each day at most. The job adds the build report to the job
summary, and uploads `build-report.txt` and `content.db` as an artifact. The app checks and the
releases do not use that `content.db`, but the pinned one of `app/tool/fetch_data.sh`.

## Appendix A. Test cases

Each row gives the name of the test function of the case.

### `jpdag::normalize` (`crates/jpdag/src/normalize.rs`)

| Test | Input | Expected result |
| --- | --- | --- |
| `kangxi_radical_becomes_unified_ideograph` | ⼝ (U+2F1D) | 口 (U+53E3) |
| `compatibility_ideograph_becomes_unified_ideograph` | 塚 (U+FA10) | 塚 (U+585A) |
| `radical_eat_two_is_unchanged` | ⻞ (U+2EDE) | ⻞ (U+2EDE) |
| `square_era_name_gives_two_code_points` | ㍻ (U+337B) | 平成 |
| `radical_simplified_walk_is_unchanged` | ⻌ (U+2ECC) | ⻌ (U+2ECC) |
| `person_radical_ideograph_is_unchanged` | 亻 (U+4EBB) | 亻 (U+4EBB) |
| `radical_mound_and_radical_city_are_unchanged` | ⻖ (U+2ED6) and ⻏ (U+2ECF) | ⻖ (U+2ED6) and ⻏ (U+2ECF) |
| `radical_dog_merges_with_its_ideograph` | ⺨ (U+2EA8) | 犭 (U+72AD) |
| `radical_small_is_unchanged` | ⺌ (U+2E8C) | ⺌ (U+2E8C) |

### `jpdag::stroke` (`crates/jpdag/src/stroke.rs`)

| Test | Input | Expected result |
| --- | --- | --- |
| `absolute_curve` | `M26,15.25C28.82,16.66,33.29,21.05,34,23.25` | The start point and 6 numbers |
| `relative_curves_add_up` | `m` and 2 `c` curves | Absolute coordinates, each from the end of the curve before |
| `numbers_without_separators` | `c7.02-0.59,17.78-1.75.5.5` | A sign or a second `.` starts a number |
| `relative_move_starts_at_the_origin` | `m1,2…` | Start point (1, 2) |
| `smooth_curve_reflects_the_last_control_point` | `S` and `s` after a `C` | First control point reflected about the current point; `S` and `s` give the same points |
| `smooth_curve_first_uses_the_current_point` | `S` after the move | First control point is the current point |
| `commands_repeat` | 12 numbers after 1 `c` | 2 curves |
| `rejects_other_paths` | An empty path, a move alone, a curve first, `L`, an implicit line, a missing number, 2 moves, and `z` | An error for each |
| `format_rounds_to_2_decimals` | 0.1 + 0.2, -0.001, and 3.456 | `0.3`, `0`, and `3.46`, with no trailing zeros |
| `formatted_path_parses_to_the_same_points` | A KanjiVG path, written and read again | The same text |

### `jmdict.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `keeps_the_parts_of_an_entry_in_order` | An entry with 2 written forms, each with tags | `ent_seq`, the 2 written forms in order, and the tags of each written form |
| `entity_reference_gives_its_name_as_the_tag` | `<misc>&uk;</misc>` in the first sense | Tag `uk`, not the DTD text |
| `entry_without_written_forms` | An entry with no `<k_ele>` | An empty list of written forms |
| `tag_belongs_to_its_own_sense` | `uk` in the second sense only | Tag `uk` on the second sense only |
| `reads_gzip_input` | Entry of `keeps_the_parts_of_an_entry_in_order`, compressed with gzip | Same result |
| `unclosed_element_error_gives_the_line` | XML with an unclosed element | An error that gives the line number |
| `undeclared_entity_keeps_its_name` | An entity name that the DTD does not declare | Name, kept as the tag |
| `readings_keep_restrictions_no_kanji_and_tags` | An entry with 3 readings: 1 with `<re_restr>`, 1 with `<re_nokanji/>`, and 1 with a `<re_inf>` tag | Readings in order, the restriction text, the no-kanji flag, and the tag |
| `sense_keeps_restrictions_and_tags_by_category` | A sense with `<stagk>`, `<stagr>`, `<pos>`, `<field>`, `<misc>`, and `<dial>` | 2 restriction texts, and the tags of each category |
| `dtd_gives_the_entity_descriptions` | A DTD that declares `uk` as "word usually written using kana alone" | Tag `uk` with that description |
| `glosses_keep_their_order_and_type` | A sense with 2 `<gloss>` elements, the second with `g_type="lit"` | 2 gloss texts in order, and the type `lit` for the second gloss only |
| `sense_keeps_its_note` | A sense with `<s_inf>before a verb in negative form</s_inf>` | Note text of the sense |
| `creation_comment_gives_the_version` | Comment `<!-- JMdict created: 2026-09-28 -->` | Version 2026-09-28 |
| `no_creation_comment_gives_no_version` | A file with no creation comment | No version, and the build report says so |
| `priority_marks_a_common_form` | `<ke_pri>spec1</ke_pri>` on 1 of 2 written forms, and `<re_pri>ichi1</re_pri>` on 1 of 2 readings | Only those are common |

### `words.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `ids_follow_the_word_id_and_the_position` | 2 entries, each with 2 written forms, 2 readings, and 2 senses | Rows in order of word id and position, with the positions 1 and 2 |
| `reading_restriction_links_the_named_written_form` | A reading whose `<re_restr>` names the second written form | 1 `reading_restriction` row to the second written form |
| `sense_restrictions_link_the_named_forms` | A sense with 1 `<stagk>` and 1 `<stagr>` | 1 `sense_written_form` row and 1 `sense_reading` row |
| `restriction_that_names_no_form_is_skipped` | A `<re_restr>` text that names no written form of the entry | No `reading_restriction` row, and the build report lists the restriction with the `ent_seq` |
| `sense_without_pos_takes_the_previous_pos` | A second sense with no `<pos>` | `sense_tag` rows of the second sense hold the `<pos>` tags of the first sense |
| `same_name_in_two_categories_gives_two_tags` | Name `ik` in a `<ke_inf>` and in a `<re_inf>` | 2 `tag` rows, with the categories `ke_inf` and `re_inf` |
| `undeclared_entity_gives_a_tag_without_description` | An entity that the DTD does not declare | A `tag` row with no description, and the build report lists the tag |
| `glosses_get_positions_in_their_sense` | 2 senses: the first with 3 glosses, the second with no gloss | 3 `gloss` rows with the positions 1 to 3 for the first sense, and a `sense` row with no `gloss` rows for the second |
| `sense_notes_are_joined` | A sense with 1 `<s_inf>`, a sense with 2 `<s_inf>`, and a sense with none | `sense.note` is the text, the 2 texts joined with "; ", and NULL |

### `kanji_links.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `each_written_form_links_to_its_kanji` | Written forms 一寸 and 鳥渡 | 一 and 寸 link to 一寸, and 鳥 and 渡 link to 鳥渡 |
| `tags_do_not_filter_the_links` | A written form with the tag `rK` | Kanji of the form. Tags do not filter the links. |
| `uk_does_not_filter_the_links` | A word with `uk` in the first sense | Kanji of each written form. `uk` does not filter the links. |
| `iteration_mark_is_not_a_kanji` | 人々 | 人 |
| `small_ke_is_not_a_kanji` | 一ヶ月 | 一, 月 |
| `okurigana_are_not_kanji` | 取り扱い | 取, 扱 |
| `form_without_kanji_gives_no_links` | Tシャツ | No `written_form_kanji` rows |
| `shime_mark_is_not_a_kanji` | 〆切 | 切 |
| `kanji_of_a_supplementary_plane` | 𠮟る (U+20B9F) | U+20B9F |
| `compatibility_ideograph_links_its_unified_ideograph` | U+FA19, a compatibility ideograph | U+795E (神) |
| `unified_ideograph_in_the_compatibility_block_is_kept` | 﨑 (U+FA11), a unified ideograph in the compatibility block | U+FA11 |
| `repeated_kanji_links_once` | A written form with the same kanji 2 times | 1 `written_form_kanji` row |

### `kanjivg.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `records_direct_components_only` | 語, with the components 五 and 口 inside the group of 吾 | Direct components 言 and 吾 only |
| `group_without_element_passes_to_its_children` | A group without `kvg:element` that holds 2 groups with `kvg:element` | `kvg:element` values of the 2 inner groups are direct components |
| `split_component_gives_one_component` | 2 groups with the same `kvg:element`, and the `kvg:part` values 1 and 2 | 1 direct component |
| `character_is_not_its_own_component` | A top group whose `kvg:element` is the kanji of the entry | Kanji is not a direct component of itself |
| `variant_style_entry_is_ignored` | `id="kvg:kanji_08a9e-Kaisho"` | No KanjiVG entry |
| `uses_element_not_original` | `kvg:element="亻"` with `kvg:original="人"` | Direct component 亻 |
| `element_is_normalized` | `kvg:element="⼝"` (U+2F1D) | Direct component 口 (U+53E3) |
| `entry_of_a_supplementary_plane` | `id="kvg:kanji_20b9f"` | Code point U+20B9F |
| `cdp_code_is_reported_and_its_children_visited` | `kvg:element="CDP-8BD0"` | Child groups give the direct components, and the build report lists the group |
| `nested_group_that_names_the_entry_is_skipped` | A nested group whose `kvg:element` gives the kanji of the entry after normalization | Child groups give the direct components |
| `radical_eat_two_is_a_component` | `kvg:element="⻞"` | Direct component ⻞ |
| `entry_that_normalization_changes_is_ignored` | `<kanji>` element of ⺨ | No KanjiVG entry |
| `generated_comment_gives_the_version` | Comment "This file was generated on 2025-08-16 from the most recent KanjiVG data." | Version 2025-08-16 |
| `strokes_come_in_file_order_in_absolute_coordinates` | 休 with 5 strokes, with `c`, `C`, `s`, and `m`, some in nested groups | 5 strokes in file order, in absolute coordinates with `M` and `C` |
| `stroke_names_the_direct_component_that_holds_it` | The same 休, with a stroke in a group with no element inside 木, and a stroke in the top group | Components 亻, 亻, 木, 木, and none |
| `entry_with_no_stroke_has_no_strokes` | An entry with groups and no `<path>` | Components, and no strokes |
| `stroke_out_of_number_is_reported` | A stroke whose `id` ends with `-s7` in position 2 | The stroke keeps position 2, and the build report lists it |
| `path_that_is_not_a_curve_stops_the_build` | A path with `L` | Build fails, and the error gives the line number |

### `mutants.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `reads_a_row` | A line with a mutant and a base | 1 stage 4 row |
| `skips_comments_and_blank_lines` | A line that starts with `#` | No row |
| `column_with_two_characters_fails` | A line whose first column has 2 characters | Build fails, and the error gives the line number |
| `mutant_equal_to_its_base_fails` | A line whose mutant and base are the same character after normalization | Build fails |
| `duplicate_row_fails` | 2 lines with the same mutant and base | Build fails |
| `mutant_with_two_bases_fails` | 2 lines with the same mutant and 2 bases | Build fails, and the error gives the line number |
| `mound_and_city_are_two_mutants` | Lines ⻖ → 阜 and ⻏ → 邑 | Rows ⻖ → 阜 and ⻏ → 邑 |
| `mutant_that_is_not_a_kanjivg_component_is_reported` | A mutant that is not a KanjiVG component | 1 stage 4 row, and the build report lists the mutant |

### `components.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `kanji_with_an_entry_gets_its_components` | A kanji of a word with a KanjiVG entry | Direct components of the KanjiVG entry |
| `component_without_an_entry_is_uncovered` | A KanjiVG entry with a direct component P, where P has no KanjiVG entry | Direct components of the entry. P is an uncovered character, and the build report lists P. |
| `kanji_without_an_entry_is_uncovered` | A kanji of a word with no KanjiVG entry | An uncovered character that the build report lists |
| `components_of_a_component_join_the_set` | A direct component with a KanjiVG entry | Direct components of that component are in the set |
| `base_of_a_mutant_joins_the_set` | A character in the set that is the mutant of a stage 4 row | Base is in the set |
| `mutant_outside_the_set_gives_no_row` | A stage 4 row whose mutant is not in the set | No `mutant` row |

### `kanjidic.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `keeps_the_details_of_an_entry` | Entry of 語 from section 6.7, with its `<stroke_count>` | 3 readings, 3 meanings, and the stroke count 14 |
| `readings_keep_their_order_and_type` | `ja_on` ゴ, then `ja_kun` かた.る and かた.らう | Positions 1 to 3, with the types `on`, `kun`, and `kun`, and the text with its `.` |
| `other_reading_types_are_discarded` | Readings of the types `pinyin`, `korean_r`, `korean_h`, and `vietnam` | No readings |
| `meanings_of_other_languages_are_discarded` | A `<meaning>` with `m_lang="fr"` between 2 English meanings | 2 English meanings, with the positions 1 and 2 |
| `entry_without_readings_and_meanings` | An entry with a `<literal>` only | No readings and no meanings |
| `first_stroke_count_is_kept` | 2 `<stroke_count>` elements, 14 and 13 | Stroke count 14 |
| `nanori_are_kept_apart_from_the_readings` | An entry of 生 with the on reading セイ and the nanori あさ and いく | 1 reading, セイ, and the nanori あさ and いく, as 2 `character_nanori` rows |
| `character_outside_the_set_is_ignored` | An entry whose literal is not in the character set | No entry, and the build report counts it |
| `literal_is_not_normalized` | Entry of U+FA19, a compatibility ideograph, with 神 in the set | No entry for U+FA19, and no details for 神 from it |
| `entry_of_a_supplementary_plane` | Entry of 𠮟 (U+20B9F) | Details of U+20B9F |
| `meaning_text_is_unescaped` | `<meaning>left &amp; right</meaning>` | Meaning "left & right" |
| `duplicate_entry_fails` | 2 entries with the same literal | Build fails, and the error gives the line number |
| `creation_date_gives_the_version` | `<date_of_creation>2026-10-01</date_of_creation>` | Version 2026-10-01 |
| `no_creation_date_gives_no_version` | A file with no `<header>` | No version, and the build report says so |
| `reads_gzip_input` | Entry of `keeps_the_details_of_an_entry`, compressed with gzip | Same result |

### `furigana.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `counts_the_words_of_each_reading` | Furigana of 語学, 語る, and 英語, and the readings ゴ and かた.る of 語 | ゴ has 2 words, and かた.る has 1 |
| `line_of_no_word_is_counted_and_skipped` | A line whose written form and reading are not a word | The report counts the line, and no reading has a word |
| `voiced_first_kana_and_small_tsu_match` | がっ of 学 in 学校, and ぼん of 本 in 三本 | ガク of 学 and ホン of 本 each have 1 word |
| `okurigana_decide_between_kun_readings` | 生かす and 生きる, with the kun readings い.きる and い.かす of 生 | Each reading has 1 word |
| `irregular_reading_is_reported` | 今日 as きょう (a range), 今日 as こんにち, and ひ of 日 in 日向 when 日 has only ニチ | コン and ニチ each have 1 word. The range is skipped, and the report counts 1 part with no reading. |
| `a_word_counts_once_for_each_reading` | 2 lines that give the same word the same reading | The reading has 1 word |
| `common_words_of_a_reading_are_counted` | 語学 and 英語 with ゴ of 語, and 英語 common | ゴ has 1 common word |
| `parts_become_furigana_rows` | Furigana of 語る, and 2 lines of 今日 with the range `0-1:きょう` | 1 row for 語る with かた over 1 character, and 1 row for 今日 with きょう over 2 characters. The second line of 今日 gives no rows. |
| `part_outside_the_form_fails` | A part for a character that the written form does not have | Build fails, and the error gives the line number |
| `version_comes_from_the_file_name` | `JmdictFurigana-2026-09-25.txt`, and `JmdictFurigana.txt` | Version 2026-09-25, and no version |

### `accents.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `each_reading_gets_the_accents_of_its_form` | 橋 はし 2, and 箸 はし 1 | The reading of 橋 has 2, and the reading of 箸 has 1 |
| `variants_keep_their_order` | １０月 じゅうがつ 4,0 | 4 at position 1, and 0 at position 2 |
| `later_forms_add_only_new_downsteps` | 十月 じゅうがつ 4, and １０月 じゅうがつ 4,0, with 十月 as the first written form | 4, then 0 |
| `parts_of_speech_become_pos_tags` | 二つ ふたつ (副)1,0,(名)3, with a tag `n` and no tag `adv` | 1 and 0 have the new tag `adv`, with its description from the DTD, and 3 has `n` |
| `several_parts_of_speech_share_an_accent` | (名;副)1 | 1 accent with the tags `n` and `adv` |
| `accents_of_the_same_downstep_join` | ちょいと (副)0,1,(感)1, and ふたつ 3,(名)3 | ちょいと has 0 with `adv`, and 1 with `adv` and `int`. ふたつ has 3 with no tag. |
| `unknown_part_of_speech_fails` | (動)1 on line 2 | Build fails, and the error gives the line number |
| `kana_line_gives_the_accents_of_a_reading_of_no_form` | ああ with no reading, a word ああ with no written form, and 嗚呼 ああ | Only the word with no written form has the accent |
| `reading_reads_only_its_restricted_forms` | 一寸 ちょと, when ちょと reads only 鳥渡 | No accent, and the report counts the line |
| `katakana_reading_shares_the_accents_of_its_hiragana` | 鳥 とり 0, and トリ with `<re_nokanji/>` | Both readings have 0, and the report counts 1 shared reading |
| `accent_past_the_end_is_counted_and_skipped` | 言論機関 げんろんきかん 8,7 | 7 only, and the report counts 1 accent |
| `line_of_no_word_is_counted` | 端 はし, and はし with no reading, when the only word is 橋 | No accent, and the report counts 2 lines |
| `line_of_2_fields_fails` | A line with no accents | Build fails, and the error gives the line number |
| `version_comes_from_the_file_name` | `kanjium-accents-685d4d7.txt`, and `accents.txt` | Version 685d4d7, and no version |

### `frequency.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `plain_rank_goes_to_the_written_form` | 方 ほう 206 and 方 かた 292, 2 words | Each written form 方 has the rank of its word, and the version is 2026-10-09 |
| `kana_rank_goes_to_the_reading` | 一寸 with ちょっと 46㋕, ちょいと 6639㋕, and 47988 with each reading | ちょっと has 46, ちょいと has 6639, and 一寸 has 47988 |
| `best_rank_wins` | 2 entries of 明日 あした, 300 and 100 | 明日 has 100 |
| `kana_alone_that_a_pair_ranks_is_skipped` | ちょっと 46㋕ with no reading, and 一寸 ちょっと 46㋕, with a word ちょっと in kana alone | Only the reading of 一寸 has 46 |
| `kana_alone_goes_to_the_word_in_kana_alone` | は 2㋕, with 葉 は and a word は in kana alone | The word in kana alone has 2 |
| `kana_alone_goes_to_the_only_word_with_the_reading` | やすみ 80㋕, with 休み やすみ | The reading of 休み has 80 |
| `kana_alone_of_2_words_goes_to_the_common_word` | は 2㋕, with 2 words は in kana alone, 1 common | The common word has 2 |
| `pair_of_2_words_goes_to_the_word_with_the_common_form` | 一寸 ちょっと 9 and 4㋕, with 2 words, the written form of 1 common | Its written form has 9. No reading is common, so 4 goes to no word. |
| `entries_of_2_words_are_counted_and_skipped` | 一寸 ちょっと of 2 words, and はし in kana alone of 2 words, none common | No rank, and the report counts 2 entries |
| `entries_of_no_word_are_counted` | 語学 ごがく and はずだ | The report counts 2 entries |
| `version_comes_from_the_revision` | `Jiten (Drama) 26-10-09`, and `Jiten (Drama)` | Version 2026-10-09, and the revision as it is |
| `kana_ranks_count_for_words_in_kana_and_for_readings_of_1_word` | 一寸 47988 and ちょっと 46㋕ with `uk`, 休み 80, 慣れる 948 and なれる 402㋕ with no `uk` and a word 馴れる, and 綺麗 7364 and きれい 675㋕ | The kana ranks of ちょっと (46) and きれい (675) count, and that of なれる does not |
| `reads_the_banks_of_a_zip_in_order` | A zip with `term_meta_bank_2.json`, `index.json`, `term_meta_bank_1.json`, and a stylesheet | The index, and the banks in the order 1, 2 |

### `kanji_frequency.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `ranks_by_count_and_ties_share_a_rank` | 3 sentences with 日 3 times, 本 twice, and 読, 山, and 川 once, and 々 | 日 1, 本 2, and 山, 川, and 読 3. 々 is not counted. |
| `a_kanji_outside_the_set_keeps_its_place_in_the_ranks` | 犬犬猫, with 猫 alone in the set | 猫 has rank 2, and the report lists 犬 |
| `counts_a_compatibility_ideograph_as_its_unified_kanji` | U+F9DC and 隆 | 隆 has the count 2 |
| `reads_the_version_from_the_folder` | `tatoeba-2026-10-17`, and `other` | 2026-10-17, and no version |

### `tatoeba_readings.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `a_word_reads_its_parts` | `[明日|あした]は[行|い]った。` | 明日 reads あした, 行った reads いった, and 明 alone reads nothing |
| `a_reading_matches_its_entry` | 行く with いく and ゆく; 鳥 with とり and トリ | いく for 行く and 行った, none for おこなった; トリ for トリ, とり for 鳥 |
| `counts_the_checked_furigana_alone` | 日本 and 行く, with checked furigana にほん and automatic furigana にっぽん | にほん and いく count once, and にっぽん not at all |

### `card_frequency.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `tatoeba_splits_the_frequency_of_a_form_between_its_readings` | 日本 636 with にほん 174 and にっぽん 57, and 二 1000 | にほん 1, 二 2, and にっぽん 3 |
| `tatoeba_can_rank_a_later_reading_first` | 其の他 6114 with そのた 26 | そのた 1, and そのほか 2 |
| `with_too_few_counts_the_first_reading_takes_most` | 一度 800 with ひとたび 2, and 二 8000 | いちど 1, 二 2, and ひとたび 3 |
| `a_form_has_the_readings_that_jmdict_allows` | 鳥 with トリ `no_kanji`, and 一人・独り with いちにん limited to 一人 | 鳥＝とり, トリ in kana, and 独り＝ひとり; no 鳥＝トリ, and no 独り＝いちにん |
| `search_only_spellings_have_no_cards` | 禽 `sK`, and てう `sk` | Only 鳥＝とり has a card |
| `a_kana_spelling_has_its_kana_rank_and_a_word_its_best_rank` | 綺麗 7364 and きれい 675㋕ | きれい in kana 1, 綺麗＝きれい 2, and the word has rank 1 |

### `db.rs`

| Test | Input | Expected result |
| --- | --- | --- |
| `empty_build_creates_the_schema` | A build with no rows | 28 tables and the indexes of section 5. `PRAGMA user_version` equals `SCHEMA_VERSION`. |
| `rows_round_trip` | A small set of rows | Same rows in each table |
| `foreign_key_violation_fails_the_build` | A `written_form_kanji` row whose `kanji_id` has no `character` row | Build fails, and no `content.db` exists |
| `failed_build_keeps_the_previous_db` | A failure after the insert, with a previous `content.db` | Previous `content.db` is unchanged, and no `content.db.tmp` exists |

### Integration test (`tests/pipeline.rs`)

| Test | Input | Expected result |
| --- | --- | --- |
| `fixture_rows_equal_expected` | Fixture sources in `tests/fixtures/` | Rows of the 28 tables equal the rows in `tests/fixtures/expected.tsv` |
| `two_runs_give_the_same_rows` | 2 runs on the same fixtures | Same rows in each table |
| `report_counts_match_the_fixtures` | Fixture sources | Counts in the build report that match the fixtures |

The fixtures hold:

- 1 JMdict entry for each case of `kanji_links.rs`
- JMdict entries with readings, senses, glosses, restrictions, and tags of each category, for the
  cases of `words.rs`
- KanjiVG entries of 語, 吾, and 休. Each stroke is 1 curve in relative coordinates. The strokes of
  語 end their ids with `-s2`, `-s4`, and `-s5`, which the build report lists, and 休 has a third
  stroke outside its components, with an `s` curve. All 3 have fewer strokes than their KANJIDIC2
  stroke counts, which the build report lists.
- 1 KanjiVG entry with a direct component that has no KanjiVG entry
- 1 KanjiVG entry with the direct component ⻞
- 1 kanji of a word with no KanjiVG entry
- KANJIDIC2 entries of 語, 吾, and 休, 1 entry of a character that is not in the character set, and
  1 entry of a compatibility ideograph. The other characters of the fixtures have no entry. 吾 has
  2 nanori.
- JmdictFurigana lines for the JMdict entries 語る, 語り, 休み, and 吾人, and 1 line, 語学, that is
  not a word of the fixtures
- Kanjium lines for the readings of 一寸 and 鳥渡 (one with the parts of speech 副 and 感), a line
  of ちょっと with no reading for the entry in kana alone, lines of 明日, 手, and 語る, and 1 line,
  語学, that is not a word of the fixtures. チョット has no line and takes the accents of ちょっと.
- the Jiten drama list in `jiten-drama/`, as the files of the zip. The test zips them. Its entries
  give ranks to written forms and readings of 鳥渡, 明日, 語る, and 休み, with 1 entry of 一寸 that
  is 2 words, 1 entry in kana that an entry with a reading already ranks, and 2 entries that are no
  word.
- 3 Japanese sentences of Tatoeba in `tatoeba-2026-10-17/`, with 日 3 times, 休 twice, and 人, 明,
  and 月 once, and 曜 and 猫, which are not in the character set
