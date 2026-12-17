# Learning: word lists, the goal, and FSRS reviews

## 1. Summary

The app tracks the user's knowledge of the textual representations of each word in content.db, 
derived from a Free Spaced Repetition review log. We denote the review primitive (consisting 
of the written form of a particular word) a "card." Cards are organized into "decks" for the
purpose of specifying a study plan. Study sessions are driven by the FSRS algorithm, which 
interleaves new cards drawn from the user's decks with scheduled reviews of previously seen
cards.

Decks may be constructed from scratch within the app or imported from external sources.

Before study, the study tab displays a list of the user's decks. Each deck displays the user's
progress on the contained cards. The user selects the deck they want to focus on: their goal.

During study, flashcards are displayed to the user. The front of the flashcard contains a 
dynamically chosen example sentence with the word under review highlighted. The back of the
flashcard shows the sentence with furigana, its translation, and the word's dictionary entry.
The user then marks how difficult the review was, which is used as input to the FSRS algorithm.


## 2. Scope

This design covers:

- `user.db`, which stores the user's data, and `jpdag::user`, the module that owns it
- cards, decks, the goal, and the daily review queue
- scheduling with FSRS
- the study screen and the goals page
- importing decks, including their review history

`Docs/future-work.md` lists what this design leaves out.

## 3. Terms

| Term | Meaning |
| --- | --- |
| Card | The unit the user reviews: one spelling of one JMdict entry, read one way (section 4) |
| Spelling | How a word is written: a written form such as 独り, or the word in kana, such as ひとり |
| Deck | An ordered set of cards: built in, shipped in a bundle, made in the app, or imported |
| Goal | The deck that new cards come from, or none |
| Known | A mark the user sets on a card. A known card is never reviewed: it is the only way out of review. Its progress is mature, in every count of progress, as the mark does not show that the user knows the word. |
| New card | A card the user hasn't seen yet |
| Learning card | A card in its first steps, shown again later the same day |
| Review card | A card with an interval of a day or more |
| Relearning card | A review card the user forgot, back in steps for the day |
| Young, mature | A review card with an interval under 21 days, or of 21 days or more |
| Retrievability | FSRS's estimate of the chance the user would recall a card right now |
| Day | The time from one rollover to the next. Rollover is 04:00 local time by default. |

## 4. Cards

A card is the triple (entry, spelling, reading). Decks that contain the same card share its
reviews.

| Entry | Possible cards |
| --- | --- |
| 一人・１人・独り, read ひとり or いちにん | 一人＝ひとり, １人＝ひとり, 独り＝ひとり, 一人＝いちにん, １人＝いちにん, ひとり, いちにん |
| 鳥, read とり or トリ | 鳥＝とり, とり, トリ |

- Pairs follow JMdict's reading restrictions (`re_restr`, `re_nokanji`): トリ never reads 鳥.
- Each reading is also a kana spelling. Text is kept as JMdict writes it, so とり and トリ are
  different cards.
- A card exists once a deck contains it. Search-only spellings (`sK`, `sk`) never become cards.
- Homographs are separate cards: 元＝もと is "origin" (1260670) and "former" (2219590).
- The key is `ent_seq` plus text, not row ids, which change when JMdict does. A card whose key
  leaves JMdict stays in `user.db`, shown as missing.
- A card covers every sense of its entry, and its back lists them all.
- A mark applies to one card: marking 一人＝ひとり known leaves 独り＝ひとり to learn. Marking a card
  that the user studies keeps its reviews, and unmarking it puts it back where it left off.

## 5. `user.db`

`user.db` lives in the application support directory, next to `content.db`. `jpdag::user` opens
it read-write, applies schema migrations with `rusqlite_migration`, and attaches `content.db`
read-only, so a single query can join both. The only data copied from `content.db` are card keys.

```sql
CREATE TABLE card (
  word_id      INTEGER NOT NULL,                      -- JMdict ent_seq
  spelling     TEXT NOT NULL,                         -- a written form or a reading, as JMdict
                                                      -- writes it
  reading      TEXT NOT NULL,                         -- as JMdict writes it
  state        TEXT NOT NULL CHECK (state IN ('learning', 'review', 'relearning')),
  step         INTEGER NOT NULL,                      -- the current step, for learning cards
  stability    REAL NOT NULL,                         -- FSRS, in days
  difficulty   REAL NOT NULL,                         -- FSRS, from 1 to 10
  due          INTEGER NOT NULL,                      -- unix time, in seconds
  last_review  INTEGER NOT NULL,
  reps         INTEGER NOT NULL,
  lapses       INTEGER NOT NULL,
  introduced   INTEGER NOT NULL,                      -- time of the first review
  deck_id      INTEGER REFERENCES deck(id),           -- the deck that introduced it
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE TABLE review (
  id           INTEGER PRIMARY KEY,
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  reviewed_at  INTEGER NOT NULL,                      -- unix time, in seconds
  rating       INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 4),
  kind         TEXT NOT NULL CHECK (kind IN ('learn', 'review', 'relearn', 'imported')),
  duration_ms  INTEGER,                               -- from showing the front to answering
  bundle       TEXT,                                  -- the sentence shown, if any
  sentence_id  INTEGER,
  before       TEXT                                   -- the card row before the review, as JSON,
                                                      -- for undo; NULL for a new card
) STRICT;

CREATE TABLE deck (
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL,
  source       TEXT NOT NULL,                         -- builtin, bundle, app, import, or pack
  source_id    TEXT,                                  -- frequency, the deck's id in a bundle,
                                                      -- or the id of the bundle of a pack
  version      TEXT,                                  -- for a pack, what its words came from
  card_order   TEXT NOT NULL CHECK (card_order IN ('natural', 'frequency'))
) STRICT;

CREATE TABLE deck_item (
  deck_id      INTEGER NOT NULL REFERENCES deck(id),
  position     INTEGER NOT NULL,
  word_id      INTEGER,                               -- NULL if the item resolves to no card
  spelling     TEXT,
  reading      TEXT,
  text         TEXT NOT NULL,                         -- the item as its source wrote it
  weight       INTEGER,                               -- for a pack, the times the card comes
  PRIMARY KEY (deck_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE goal (
  id           INTEGER PRIMARY KEY CHECK (id = 1),    -- one row at most
  deck_id      INTEGER NOT NULL REFERENCES deck(id) ON DELETE CASCADE
) STRICT;

CREATE TABLE mark (                                   -- the cards the user knows
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  source       TEXT NOT NULL CHECK (source IN ('user', 'grammar')),
                                                      -- the user, or the grammar words
  marked_at    INTEGER NOT NULL,
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE TABLE grammar_flag (                           -- entries flagged as grammar in a debug build
  word_id      INTEGER NOT NULL,                      -- the entry
  spelling     TEXT NOT NULL,                         -- the spelling flagged, as FILLERS has one
  flagged_at   INTEGER NOT NULL,
  PRIMARY KEY (word_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE sentence_flag (                          -- the sentences that the user flagged
  bundle       TEXT NOT NULL,
  sentence_id  INTEGER NOT NULL,
  word_id      INTEGER NOT NULL,                      -- the card
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  flagged_at   INTEGER NOT NULL,
  comment      TEXT,                                  -- the issue, as the user wrote it
  PRIMARY KEY (bundle, sentence_id, word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE TABLE setting (
  key          TEXT PRIMARY KEY,
  value        TEXT NOT NULL
) STRICT;
```

`jpdag::user` holds these statements as its first migration, with indexes for the queue.

`review` is the source of truth. `card` caches its result and can be rebuilt from it. Fitting
FSRS parameters reads it (section 7), and imports add to it (section 10).

| Setting | Default |
| --- | --- |
| `new_per_day` | 20 |
| `review_limit` | 200: no new cards on a day with more reviews due than this |
| `desired_retention` | 0.9 |
| `learning_steps` | 1 minute, then 10 minutes |
| `relearning_steps` | 10 minutes |
| `rollover_hour` | 4 |
| `fsrs_parameters` | the FSRS-6 defaults, until the user fits their own |

## 6. Decks and the goal

| Source | Decks | Cards |
| --- | --- | --- |
| Built in | frequency | Every ranked card (section 6.1), 160,529 of them, in the order of its rank, with no end. The grammar words (section 6.2) are left out. 日本＝にほん (about 650) comes long before 日本＝にっぽん (about 34,000). A query generates it, so it has no `deck_item` rows: each card has its own rank, so the rank is its position, and the index of the ranks finds the next new card without reading the others. Its size is the number of ranked cards less the grammar words among them, and the count of its new cards stops at the new cards left for the day. Migration 8 made it of the decks of the first 2,000 and 5,000 cards, jiten-dr-2k and jiten-dr-5k: a goal of either, and the cards that either introduced, went to it. Its progress is that of its milestone (`User::frequency_progress`): the first of the top 1,000, 2,000, 5,000, 10,000, 20,000, and 50,000 cards by rank, or of every card, that has a card the user has not seen, less the grammar words among them. |
| Bundle | Kaishi 1.5k, and other decks shipped as content | Bundle schema 2 adds `deck` and `deck_item` tables. `ingest` builds Kaishi into a bundle. |
| Made in the app | Decks the user puts together | `deck_item` rows, added from word pages |
| Imported | `.apkg` decks (section 10) and text files | `deck_item` rows, each resolved to a JMdict entry |
| Content pack | The words of a supplementary bundle, such as the subtitles of a show | `deck_item` rows that `User::sync_pack_decks` makes from the bundle (section 6.3) |

Each deck is ordered either in its natural order or by frequency (`deck.card_order`). A new
`user.db` has the frequency deck as its goal.

**New cards.** Each day's new cards come from the goal, in its order. Cards that already exist or
are marked are skipped, so a card in two decks is introduced once. When the goal has no new card
left, or the user has no goal, no new card comes until the user chooses another. The goal was
once a list of decks in priority order; migration 7 keeps the first of each user's list.

**Items with no entry.** Imported decks and Jiten identify a word by spelling and reading, not by
entry. When two entries share a spelling and reading, as with 元＝もと, the item goes to the more
frequent entry, and the deck page will let the user reassign it.

**Another goal.** A deck that is no longer the goal contributes no new cards, but its existing
cards stay in the review queue. Deleting the goal's deck leaves the user with no goal.

### 6.1 Ranks of spellings and readings

Jiten ranks written forms, not readings. Subtitles show text, not pronunciation, so Jiten gives
every reading of an entry the rank of its written form: 一人 is 619 both as ひとり and as
いちにん. `ingest` splits that rank between the readings with Tatoeba's furigana. Tatoeba's
furigana come from MeCab, and people have corrected 108,266 of its 249,037 Japanese sentences.
Only the corrected ones count: the automatic ones read 日本 as にっぽん 951 times and as にほん 175
times.

1. **Frequency of a written form.** Jiten publishes ranks, not counts, so `ingest` estimates a
   form's frequency as 1 / rank (Zipf's law).
2. **Count of each reading.** For each word that Tatoeba's index links to a JMdict entry, the
   corrected furigana over the word give its reading. The counts are per entry, so every written
   form of an entry gets the same split.
3. **Share of each reading.** For a written form with k possible readings:
   `share(reading) = (count(reading) + prior(reading)) / (total + 1)`, where `total` is the sum of
   the counts of the k readings. The first reading in JMdict's order has the prior 0.95, and the
   others split 0.05. A total under 3 counts as 0, so the shares are the priors.
4. **Frequency of a card** is its form's frequency times its reading's share. Kana spellings use
   Jiten's kana rank (㋕).
5. **Ranks.** `ingest` sorts all cards by frequency, and a card's rank is its position. Ties share
   a rank, as in Jiten. Ranks are positions in one list again, so `COMMON_RANK` and `RARE_RANK`
   keep their meaning.

A form's readings add up to the form's frequency, so nothing is counted twice.

| Form (Jiten rank) | Corrected furigana | Card ranks |
| --- | --- | --- |
| 日本 (636) | にほん 174, にっぽん 57 | にほん 795, にっぽん 2,479 |
| 一人 (619) | ひとり 67 | ひとり 589, いちにん 62,029 |
| 一度 | いちど 18 | いちど 399, ひとたび 154,595 |
| その他 (6,114) | none | そのほか 6,128, そのた 96,685 |

Tatoeba splits 503 of the 5,601 ranked forms with 2 or more readings. The others give their first
reading most of their frequency. The first reading is usually the common one, but
a second reading that is also common, such as そのた, ends up rare.

The ranks are in the `content.db` table `card_frequency`, keyed by entry, spelling, and reading.
A word's overall rank (`jpdag::dictionary`), which orders search results, is the best rank among
its cards. It barely moves, because the usual reading keeps most of the form's frequency.

**Speech corpora.** CEJC (NINJAL's Corpus of Everyday Japanese Conversation) was tried and
dropped. It records spoken forms, so 言う came out as ゆう and 大丈夫 as だいじょぶ. Its short units
never count words such as 一度 or その他. After Tatoeba, it decided 39 forms of Jiten's top 5,000:
it agreed with JMdict's first reading in 35, and was wrong in 3 of the other 4. Its licence is
also non-commercial.

### 6.2 Grammar words

A word of vocabulary (a noun, a verb, an adjective, most adverbs) has senses close to each other,
so each sentence of its card teaches the same thing. A grammar word does many jobs, each in a
construction of its own: なんて is "such a thing as", "to think that…!", and, as 何て, "what". One
sentence of it teaches little about the next, so a card of it gets answers that mean nothing.

The grammar entries are those whose every sense is a particle, an auxiliary, a copula, or a
conjunction (JMdict's `prt`, `aux`, `aux-v`, `aux-adj`, `cop`, `conj`), and one sense at least is
not a conjunction alone (`jpdag::user::GRAMMAR_ENTRIES`). A sense can be an adverb or an
interjection too, as なんて and とか are. The verbs that also help other verbs (する, ある, いる)
have senses of their own, so they stay vocabulary; so do the conjunctions alone (しかし, そして),
which each have 1 meaning. With the basics, 14 words in nearly every sentence that the rule does not
all catch (`jpdag::user::BASICS`: は, が, を, に, で, と, も, の, へ, か, よ, ね, だ, です; の and よ
have a sense of another kind), the grammar entries are 63 cards of Jiten's top 2,000.

A card spelled with 1 kana is grammar too, whatever its entry: な, や, わ, and さ are particles with
an interjection sense, え and あ are interjections, お and ご are prefixes. What 1 kana means is in
its sentence, and the bundler cannot tell it from a stutter (わ…私) or a part of another word
(かなあ, いいや). The rule goes by the card, so あっ and はい stay.

The fillers are grammar too (`jpdag::user::FILLERS`): the interjections of the top 5,000 that are a
sound and no word, as hesitations (えっと, あの), reactions (えっ, ほら, うわっ), laughs (ハハハ),
pain (痛っ), and calls (おーい, こら). What they mean is in the voice. JMdict tags them as it tags
the interjections with a meaning to learn (はい, ありがとう, 頑張って), so the 54 fillers were read
and chosen one by one. With them, the grammar words are 130 cards of the top 2,000, and 187 of the
top 5,000.

Each open of `user.db` marks their cards known (source `grammar`): each card of a grammar entry,
or of 1 kana, that content.db ranks, that a deck has, or that the user studied. It does so again
at every open, as a new content.db can change the entries, and removes the marks of a card that is
no longer grammar; a mark the user set stays. So decks never introduce them, and sentence scoring
counts them as familiar (section 9). No deck has them, nor do its stats (`DeckRow::items`): the
card counts, the coverage of a pack, and the progress of a milestone are of words the user
studied or marked, and a user does not know a part of every text by being new. A deck the user
made leaves out a grammar word added to it. The learner meets them in the sentences, where a tap and
Explain give their use.

An entry flagged as grammar (`User::flag_grammar`, table `grammar_flag`, migration 9) is a grammar
word at once, as a filler's is. Study flagged entries in a debug build before its Flag link took a
comment (section 9); study no longer does, and the rows of `grammar_flag` are candidates for
`FILLERS`: moved into it, they are grammar in every build, and the rows can go.

### 6.3 The decks of content packs

A content pack's deck (`deck.source` `pack`, `source_id` the id of its bundle) has the cards of the
words of the pack's sentences, the most frequent in them first, so the user understands most of
the pack soonest. Each `sentence_word` row is 1 occurrence. It counts for the card of its word whose
spelling the text of the sentence has, as a card's sentence matches its spelling (a conjugated verb
matches its dictionary form), the best ranked if several do. An occurrence whose text matches no
card, or whose characters the bundle did not find, counts for the word's best ranked card. Cards
with as many occurrences go by rank. `deck_item.weight` keeps each card's occurrences, and the
deck's coverage is the share of all of them whose cards the user studies or knows
(`DeckStats::occurrences`, the occurrences by the progress of their cards). The grammar words
are left out of it, as of every deck (section 6.2), so a new user covers none of a pack.

The study home makes each supplementary bundle's deck the first time it sees the bundle, and again
when the bundle changes: `deck.version` keeps its version and its numbers of sentences and of words,
as a pack that the app builds again on the same day keeps its version. A deck made again keeps its
id, and stays the goal if it was. A core bundle, such as Tatoeba, has sentences of every word, so
it has no deck. Only a pack whose sentences are in use can be the goal: turning off the pack that
is the goal leaves the user with none, once they agree. A pack that is turned off keeps its deck;
a deleted pack's deck goes, and the goal with it if it was.

## 7. Scheduling

The `fsrs` crate (FSRS-6) computes a card's next state for each rating. `next_states` takes the
card's memory state, the desired retention, and the days since its last review.

- **New cards** go through the learning steps. Again sends a card back to the first step, Hard
  repeats the step (on the first step, it waits halfway to the second), and Good moves it on one
  step. Easy, or Good on the last step, graduates it to a review card with an FSRS
  interval. Learning cards come back the same day, minutes later.
- **Review cards** get the FSRS interval for their rating. Again sends a card to relearning and
  counts a lapse.
- **Fuzz.** Intervals vary randomly by a few percent, so cards learned together don't
  stay bunched.
- **Parameters.** The FSRS-6 defaults apply until the user has about 1,000 reviews. The app then
  offers to fit parameters to the user's history. Fitting lives in the same crate (`fsrs` 6.6),
  which no longer depends on `burn`.

## 8. The daily queue

Each day's queue:

1. Due learning and relearning cards come first, since their steps are minutes long.
2. Then review cards due before the next rollover, most overdue (lowest retrievability) first,
   with new cards spread evenly among them.
3. New cards number up to `new_per_day` minus those already introduced today. If more than
   `review_limit` reviews are due today, no new cards are shown: a backlog pauses new words, never
   reviews.

**Spreading new cards.** The next card is new when the share of today's new cards already
introduced is behind the share of today's reviews already answered; on a tie, a review comes, so
the day starts with one. Each share counts what is done today over what is done plus what is
left. With 100 reviews and 20 new cards, a new card comes after every 5 reviews. The rule needs
no state of its own: it reads the day's `review` rows and the cards introduced today, so it holds
across sessions and after undo.

A learning card rejoins the queue when its step ends. The session ends when nothing is due before
the next rollover.

**Undo** deletes the last `review` row and restores the card from its `before` column.

## 9. The study screen

**Front.** An example sentence that uses the card's spelling, without furigana, with the word
highlighted in the accent colour. The user recalls the word's reading and meaning in context.

**Back.**

- the sentence with furigana takes the place of the front's sentence, at the same size and in the
  same place, so only the furigana appear above it; the word is highlighted as on the word page
- the translation, and the sentence's source in small, faint text
- a compact entry: the reading with its pitch accent, then every sense, in JMdict order
- a link to the word page

**Choosing a sentence.** A sentence must use the card's exact spelling and reading. A sentence
with 一人＝ひとり never stands in for 独り＝ひとり, and one that writes とり is never used for
トリ. From phase 3, the bundle builder records the spelling and reading of each word in each
sentence (`sentence_word.spelling` and `sentence_word.reading`, bundle schema 4), using the
word's text and furigana. Until then, the app matches the sentence text against the spelling: the
text must start with the spelling up to its last kanji (行った matches 行く by 行), and a kana
spelling must match text that starts with the same kana in the same script.

The card shows a matching sentence, at random among those whose cost for the user (below) is
within the card's budget: twice the cost of the card's own word. A rare word has a bigger budget,
as it has fewer sentences and the user meets it later. Within the budget, the card takes the first
of these that has a sentence: those not shown in its last 5 reviews from a supplementary bundle,
those not shown in its last 5 reviews, those from a supplementary bundle, and all of them. So a
sentence shown lately comes again before one over the budget. If no sentence is within the
budget, the card shows one of the cheapest.

Study has a muted Flag link beside Skip. A dialog shows the sentence and asks for an
optional comment on the issue, such as a misparse or a grammar word, then the link flags the
sentence for the card (`User::flag_sentence`, table `sentence_flag`, migrations 10 to 12), and
prints the bundle, the sentence id, the card, the text and the comment, for fixing the bundle or
`FILLERS`. A flagged sentence is never the card's,
so the card comes again with another, or with none; a snack bar's Undo unflags it.

A bundle is **core** or **supplementary** (`bundle.role`, bundle schema 2). A core bundle, such
as Tatoeba, has sentences of as many words as it can; a supplementary one, such as the captions of
a show, has the sentences that the user chose to study with, so a card takes them first.

**The cost of a sentence.** A sentence costs what its unseen words cost. Its words are the
other words it links to (its `sentence_word` rows), leaving out the card's own word. Particles
and the copula count as words.

- A word is **familiar** if the user has a card of its entry, in any spelling, reading, or state,
  or marked one known, as the grammar words are (section 6.2). It costs nothing.
- A word is **unseen** if the user has no card of its entry and no mark. It costs log2(rank + 1),
  from the word's rank (its best card rank); a word with no rank costs as rank 200,000.

So each unseen word adds to the cost, and a rare one adds more: rank 100 costs about 6.7, rank
20,000 about 14.3. Two common unseen words can cost less than one rare one. Familiar words add
nothing, so a long sentence of familiar words costs no more than a short one. For a new card, a
sentence with no unseen word but the card's own has one new thing to learn (i+1).

With the user's words after a first week, けど (rank 35, budget 10.4) has 7 of its 318 sentences
within budget, such as 話があるんだけど。; 猫 (rank 2,088, budget 22) has 38 of 291, such as
私は猫が好きだ。 and 好奇心が猫を殺した。.

A card with no matching sentence shows its spelling alone. Tatoeba has sentences for 94.5% of
the 2,000 most frequent words, 91.6% of the top 5,000, and 84.3% of the top 10,000. Those figures
count any spelling of a word; a rare spelling such as 独り has fewer.

**Answers.** Two buttons, Again and Good, each labelled with the interval it would give. Hard and
Easy are not on the screen; the scheduler keeps them for imported histories. A card the user
knows at once is skipped (marked known) instead. Keys: Space shows the back and does nothing else,
1 is Again, 2 is Good, and U undoes.

## 10. Imports

**Text files.** One word per line, optionally followed by a tab and a reading. Each item resolves
to a JMdict entry the same way `tatoeba` resolves the Tatoeba index: by written form, then by
reading to choose between entries, then by frequency. The deck page will list items that resolve
to no entry or to several, and the user picks.

**`.apkg` decks.** An `.apkg` file is a zip containing the collection, a SQLite database:
`collection.anki2`, or the zstd-compressed `collection.anki21b` in newer versions. The user picks
which note fields hold the word and the reading. The import then:

1. reads the deck's notes in card order
2. resolves each note to a card as for a text file: the note's spelling and reading, in the most
   frequent entry that allows that pair
3. creates a deck of those cards, in the same order
4. if the user agrees, imports each resolved card's review history (`revlog`) as `review` rows of
   kind `imported`, and derives the card's FSRS state from that history (the crate can compute a
   memory state from a review history). If two notes resolve to the same card, their histories
   merge.

## 11. The goals

The study home shows the goal in a box, with a bar of its cards by state, or for the frequency
goal those of its milestone, and a legend of the states; its Change button opens the goals page (`Docs/app-design.md`). Below the box, a
calendar heatmap of the review log: the last 26 weeks, a column for each week from Sunday to
Saturday, and a square for each day in shades of green, darker for more reviews. Each answer is 1
review, and a day starts at the rollover hour.

The Goals tab of the goals page lists the decks by kind: frequency (built in), content packs whose
sentences are in use, and decks the user made. Choose makes a deck the goal and goes back to the
study home; Unset, on the goal's card, leaves the user with no goal. Its other tab is the library of content packs. For each deck:

- its number of cards, or for the frequency deck its milestone, and a bar of its cards seen and
  unseen
- for a content pack, 2 bars: its unique words seen, and its coverage
- a tap that opens its details: a pack's dialog, or the page of a deck the user made, which
  chooses its order, natural or frequency

Below the decks, "New deck" makes an empty deck and opens it.

Opening a pack's deck shows a grid of its cards, coloured by retrievability: a faint square for a
new card, the darkest shade for a card marked known, which is mature and has no retrievability. Opening a deck the user made lists its cards, each
with a button that removes it, under a field that searches for words: a word lists its cards, each
with a button that adds it. Its menu renames or deletes the deck; a deleted deck's cards keep their
reviews. Each card links to its word page.

Once a study card's answer shows, a muted "Skip" link below the answers marks it known; a snack
bar can undo it.

**To do: reviewing a deck, and unmarking cards.** Beyond that snack bar, nothing in the app
unmarks a known card. The deck page will let the user review the contents of a deck: its cards,
and where the user is with each. Unmarking will happen there. Its design is open.

## 12. Architecture

```
app/ (study screen, goals page)
  │
  ▼
crates/jpdag-ffi
  │
  ▼
crates/jpdag
  ├── dictionary   content.db, read-only, and the bundles
  └── user         user.db, read-write; content.db attached read-only
```

| Call | Returns or does |
| --- | --- |
| `open_user(path, dictionary)` | Opens the user's store |
| `queue_counts()` | The number of learning, review, and new cards left today |
| `next_card()` | The next card in the queue, with its sentence, its entry, and the interval each rating would give |
| `answer(card, rating, sentence, duration)` | Records a review and returns the next card |
| `undo()` | Undoes the last review |
| `decks()`, `deck_stats(deck)`, `deck_cards(deck)`, `frequency_progress()` | Data for the goal box and the goals page |
| `review_days(days)` | The reviews of each of the last days, for the heatmap |
| `create_deck(name)`, `rename_deck(deck, name)`, `delete_deck(deck)`, `add_to_deck(deck, card)`, `remove_from_deck(deck, card)` | Decks made in the app |
| `word_cards(word)` | The cards of a word with their status, for its word page |
| `set_goal(deck)`, `set_card_order(deck, order)` | The goal, or none, and ordering |
| `sync_pack_decks(dictionary)`, `forget_pack_deck(bundle)` | The decks of the content packs (section 6.3) |
| `mark_known(card)`, `unmark(card)` | Known cards |
| `import_text(path)`, `import_apkg(path, fields, history)` | Imports |
| `settings()`, `set_setting(key, value)` | Settings |

## 13. Phases

1. **Reviews:** ranks of spellings and readings (section 6.1), `user.db`, `jpdag::user`,
   scheduling, the daily queue, the built-in decks, the goal, and the study screen.
2. **Knowledge:** the decks screen, decks made in the app, known cards and the basics, and
   scoring sentences by the words the user knows (section 9).
3. **Imports:** bundle schema 2 (decks, and the spelling and reading of sentence words), Kaishi as
   a bundle, text files, and `.apkg` decks with their history.
4. **Tuning:** fitting FSRS parameters.
