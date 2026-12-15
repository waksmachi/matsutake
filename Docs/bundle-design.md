# Sentence bundles: example sentences beside the dictionary

A sentence bundle is a SQLite database of example sentences: their text, furigana, translations,
and the JMdict words they use. The dictionary attaches bundles to `content.db`, so sentences ship
and update apart from the dictionary, and a user can add bundles of their own. The first bundle is
built from Tatoeba.

## 1. Attaching bundles

`jpdag::Dictionary::attach_bundle` opens a bundle on a connection of its own, beside that of
`content.db`, so there is no limit to how many a dictionary attaches. Each bundle keeps its own
`sentence`, `translation`, and `sentence_word`. So `Dictionary::sentences` runs its query once in
each bundle, and merges the results in Rust. A sentence is known by its bundle and its id in the
bundle; the words of all bundles are JMdict ids, the ids of `word` in `content.db`.

A bundle can come from a user, so the dictionary trusts it as little as it can:

- The connection of each bundle is read-only.
- `trusted_schema` is off, so the views and triggers of a file cannot call functions with side
  effects.
- A bundle must have `application_id` 0x4D545342 ("MTSB") and `user_version` 3
  (`jpdag::schema::BUNDLE_APPLICATION_ID` and `BUNDLE_SCHEMA_VERSION`), and 1 `bundle` row whose
  `id` no attached bundle has. Otherwise `attach_bundle` gives an error.
- A bundle is on another connection than `content.db`, so it cannot shadow a table of it.

## 2. Tables

`jpdag::schema::CREATE_BUNDLE_TABLES` holds the schema.

| Table | Content |
| --- | --- |
| `bundle` | 1 row: the id, title, version, licence, attribution, and URL of the bundle; `sentence_url`, the page of a sentence with `{id}` for its id; and `role`, `core` or `supplementary` (section 4) |
| `sentence` | The text of each sentence, its author, and its furigana |
| `translation` | The translations of each sentence, in order: language (ISO 639-3), text, author |
| `sentence_word` | The words of each sentence, keyed by word: the JMdict id, the position of the word in the sentence, the sense if known, the characters of the sentence that the word covers if known, and `checked`, whether a person marked the sentence as a good example of the word |
| `sentence_name` | The proper names of each sentence: the characters of the sentence that each covers |

`sentence.furigana` is the text of the sentence with brackets, in the format of Tatoeba:
`[場所|ば|しょ]とかある？`. A bracket holds a run of kanji, then the reading of each kanji, or 1
reading for the whole run. `jpdag::dictionary::furigana_parts` reads it. The dictionary ignores
furigana that do not spell the sentence.

`sentence_word` is keyed by word, because the dictionary looks sentences up by word, and indexed
by sentence, for the words of a sentence. A word that a sentence uses twice gives its first place.

`Dictionary::sentences` gives a page of the sentences of a word, the shorter first, across all
bundles; `checked` does not change the order. Each bundle gives its first `offset + limit`
sentences in that order, and the page is the `limit` after the first `offset` of the merged
list, so pages do not overlap. `Dictionary::sentence_count` gives the number of sentences of a word
over all the pages and bundles. Each sentence comes with its words: the characters
of each, and its summary, as the search gives it, for a link and its tooltip. A word that overlaps
the word before it is left out.

## 3. The Tatoeba bundle

`crates/ingest/fetch-tatoeba.sh` downloads 5 exports of Tatoeba into
`sources/tatoeba-YYYY-MM-DD/`, named by the date of the export: the Japanese sentences, their
furigana, the Japanese index, the links from Japanese to English, and the English sentences. The
bundler builds the bundle, with the commands of `crates/bundler/README.md`. Copy the `bundle.db` of
its work folder to `app/assets/bundles/tatoeba.db`. The builds of the app ship it from a release of the
data (`app/tool/publish_data.sh`, `Docs/app-design.md`).

The bundle holds the sentences of the Japanese index of Tatoeba, which comes from the Tanaka
Corpus, that have at least 1 English translation: a sentence with no English is no example for a
learner. The bundler keeps the furigana that a person wrote, and 2 models read the other sentences,
checked against JMdict and SudachiDict; the automatic furigana of Tatoeba have errors, such as せい
for 生 in 生の魚, and do not count. The reading of a sentence picks its words, and each word its entry.
No link has a sense. A literal English translation by a model comes first, before those of Tatoeba.

An entry that no sentence links this way takes the links of the index, which people wrote. These are
mostly words that Sudachi's dictionary cannot make 1 word, such as では and ために. The bundler reads
the index itself (`jpdag::tatoeba_index`). Each line of the index lists the words of a sentence as
`headword(reading)[sense]{form}~`: the reading or an entry id (`#2028930`) only where the headword
alone is not enough, the sense number, the form in the sentence, and `~` for a good example. The
entry of each word in `content.db` is:

1. An entry id names its entry.
2. A kana headword names the entries with that reading and no written form, if there are any; a
   headword with kanji names the entries with that written form. A reading keeps the entries that
   have it.
3. Of several entries, the one whose first written form (or first reading, for a word in kana) is
   the headword: だ is the copula.
4. Of several still, the most frequent, by the word rank of `content.db`. A kana headword takes
   the better of its word rank and the rank of that reading in kana: の is the particle, which is
   rank 1 in kana, not 野.

A word with no entry, or with entries that the rules cannot tell apart, has no link. A link that
partly overlaps a word of the bundler, or overlaps a name, is left out.

The characters of a word are where its form is in the sentence, from the end of the word before.
A form can hold the words after the word: 27,510 forms of the index do, as 私{私の}, 有名{有名な},
and 勉強{勉強する}. A form that starts with its headword (or its reading) and goes on ends with the
word if the headword ends in a character that is not kana, since such a word does not inflect, or
if what follows is の. A headword in kana keeps its whole form otherwise, since the rest can be its
inflection: だ{だった} is だ in the past.

The build of the export of 2026-10-17 has 147,182 sentences and 1,493,939 links to words, 80,886 of
them from the index. It leaves out 1,425 sentences with no English translation: Tatoeba has none for
them, in English or in any other language. A person read 26% of the sentences.

Nothing checks that the index is right: the bundle trusts its people. The index uses the entries of
JMdict as they were when people indexed each sentence.

The bundle is CC BY 2.0 FR, as Tatoeba is. Each sentence keeps its owner on Tatoeba, but the app
does not show it: an owner is often not the author, since people adopt the sentences of the Tanaka
Corpus, which have none, and 3 owners hold 72% of the sentences that have one. The app shows the title
of the bundle and the id of each sentence, and the attribution of the bundle credits Tatoeba, the
Tanaka Corpus, and the models.

## 4. In the app

`openBundledDictionary` copies each `.db` file of `assets/bundles/` to `bundles/` in the
application support directory on the first launch, and attaches each `.db` file of that folder in name order. A
file that fails to attach is left out, and the others load. The word page shows the sentences
under the senses, with their number under the heading "Examples" in a muted colour (`outline`),
such as "433 sentences" for みち, and 10 sentences at a time: a "More" button after them loads the next 10, while there are
more. Each sentence has furigana, the word of the page in the accent colour, the first translation,
and its source: the title of its bundle, and its id if the sentence has a page of its own. Each other word of a sentence is a link to its word page: it
turns the accent colour under the pointer, and its tooltip has its headword and gloss, as the word
chips of a kanji page do. The sentence wraps between words.

The text of a sentence is the size of the written forms, and its furigana half of it. Both use
proportional widths (the OpenType feature `palt`), which take the space at the sides of kana and
punctuation away; kanji keep their full width.

The furigana of a sentence do not spread its text. A run of kanji
with furigana in 1 word is 1 piece, with its kana over the whole run: べんきょう over 勉強. A piece
is as wide as its text, and its kana overhang the plain text around it when they are wider. They
start with the text at the start of the sentence, and stay half a kana away from the kana of the
next piece; a piece spreads its text only when the plain text around it is too narrow, and 2 words
with furigana that touch, such as 窮鼠 and 猫, have a small space between them. The entries of a kanji page have no
sentences: each links to its word page.

A review card shows 1 sentence of its word that has its spelling (`Dictionary::card_sentence`):
the word of the sentence, at the characters that the bundle gives, must start with the spelling up
to its last character that is not kana, so 行った has 行く. A spelling in kana must start the same,
but for its last kana, and the word must be in kana, so とり is not in 鳥, nor in トリ. Each bundle
gives the 400 shortest sentences of the word. A sentence costs the sum of log2(rank + 1) over its
other words that the user has no card of and has not marked known; a word with no rank costs as rank
200,000.

The choice is among the sentences that cost at most twice what the card's own word costs. It takes
the first of these that has a sentence: those of a supplementary bundle that the last 5 reviews of
the card did not show; those that they did not show; those of a supplementary bundle; all of them.
If no sentence is within that budget, the choice is among the cheapest. The card and its number of
reviews choose among them, so each review can show another sentence. Section 9 of
`Docs/learning-design.md` gives the reasons.
