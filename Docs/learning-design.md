# Learning: word lists, focus, and FSRS reviews

## 1. Summary

The app tracks the user's knowledge of the textual representations of each word in content.db, 
derived from a Free Spaced Repetition review log. We denote the review primitive (consisting 
of the written form of a particular word) a "card." Cards are organized into "decks" for the
purpose of specifying a study plan. Study sessions are driven by the FSRS algorithm, which 
interleaves new cards drawn from the user's decks with scheduled reviews of previously seen
cards.

Decks may be constructed from scratch within the app or imported from external sources.

Before study, the review tab displays a list of the user's decks. Each deck displays the user's
progress on the contained cards. The user selects the deck(s) they want to focus on.

During study, flashcards are displayed to the user. The front of the flashcard contains a 
dynamically chosen example sentence with the word under review highlighted. The back of the
flashcard shows the sentence with furigana, its translation, and the word's dictionary entry.
The user then marks how difficult the review was, which is used as input to the FSRS algorithm.


## 2. Scope

This design covers:

- `user.db`, which stores the user's data, and `jpdag::user`, the module that owns it
- cards, decks, focus, and the daily review queue
- scheduling with FSRS
- the review screen and the decks screen
- importing decks, including their review history

`Docs/future-work.md` lists what this design leaves out.

## 3. Terms

| Term | Meaning |
| --- | --- |
| Card | The unit the user reviews: one spelling of one JMdict entry, read one way (section 4) |
| Spelling | How a word is written: a written form such as 独り, or the word in kana, such as ひとり |
| Deck | An ordered set of cards: built in, shipped in a bundle, made in the app, or imported |
| Focus | The decks that new cards come from, in priority order |
| Mark | A flag the user sets on a card: known or ignored. Marked cards are never reviewed. |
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
- A mark applies to one card: marking 一人＝ひとり known leaves 独り＝ひとり to learn.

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
  source       TEXT NOT NULL,                         -- builtin, bundle, app, or import
  source_id    TEXT,                                  -- jiten-dr-2k, or the deck's id in a bundle
  version      TEXT,
  card_order   TEXT NOT NULL CHECK (card_order IN ('natural', 'frequency'))
) STRICT;

CREATE TABLE deck_item (
  deck_id      INTEGER NOT NULL REFERENCES deck(id),
  position     INTEGER NOT NULL,
  word_id      INTEGER,                               -- NULL if the item resolves to no card
  spelling     TEXT,
  reading      TEXT,
  text         TEXT NOT NULL,                         -- the item as its source wrote it
  PRIMARY KEY (deck_id, position)
) STRICT, WITHOUT ROWID;

CREATE TABLE focus (
  deck_id      INTEGER PRIMARY KEY REFERENCES deck(id),
  priority     INTEGER NOT NULL UNIQUE                -- 1 is the first deck
) STRICT;

CREATE TABLE mark (
  word_id      INTEGER NOT NULL,
  spelling     TEXT NOT NULL,
  reading      TEXT NOT NULL,
  kind         TEXT NOT NULL CHECK (kind IN ('known', 'ignored')),
  marked_at    INTEGER NOT NULL,
  PRIMARY KEY (word_id, spelling, reading)
) STRICT, WITHOUT ROWID;

CREATE TABLE setting (
  key          TEXT PRIMARY KEY,
  value        TEXT NOT NULL
) STRICT;
```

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

## 6. Decks and focus

| Source | Decks | Cards |
| --- | --- | --- |
| Built in | jiten-dr-2k, jiten-dr-5k | The first 2,000 or 5,000 cards by rank (section 6.1). 日本＝にほん (about 650) comes long before 日本＝にっぽん (about 34,000). A query generates them, so they have no `deck_item` rows. |
| Bundle | Kaishi 1.5k, and other decks shipped as content | Bundle schema 2 adds `deck` and `deck_item` tables. `ingest` builds Kaishi into a bundle. |
| Made in the app | Decks the user puts together | `deck_item` rows, added from word pages |
| Imported | `.apkg` decks (section 10) and text files | `deck_item` rows, each resolved to a JMdict entry |

Each deck is ordered either in its natural order or by frequency (`deck.card_order`).

**New cards.** Each day's new cards come from the focused decks in priority order: every new card
of the first deck, in that deck's order, then those of the second, and so on. Cards that already
exist or are marked are skipped, so a card in two decks is introduced once, from the
higher-priority deck.

**Items with no entry.** Imported decks and Jiten identify a word by spelling and reading, not by
entry. When two entries share a spelling and reading, as with 元＝もと, the item goes to the more
frequent entry, and the decks screen lets the user reassign it.

**Leaving focus.** A deck out of focus contributes no new cards, but its existing cards stay in
the review queue.

### 6.1 Ranks of spellings and readings

Jiten ranks written forms, not readings. Subtitles show text, not pronunciation, so Jiten gives
every reading of an entry the rank of its written form: 一人 is 619 both as ひとり and as
いちにん. `ingest` computes a separate rank for each card by combining Jiten with the Corpus of
Everyday Japanese Conversation (CEJC) from NINJAL, which records how people actually pronounced
each word.

1. **Frequency of a written form.** Jiten publishes ranks, not counts, so `ingest` estimates a
   form's frequency as 1 / rank (Zipf's law). If a Jiten download includes raw counts, use those
   instead.
2. **Share of each reading.** For a written form with k possible readings:
   `share(reading) = (count(reading) + 1/k) / (total + 1)`, where `count` is how many times CEJC
   heard the entry with that reading and `total` is the sum over all k readings. CEJC's spellings
   follow its transcribers' conventions (it writes 今日 as きょう 1,511 times and as 今日 twice),
   so the counts are per entry, and every written form of an entry gets the same split.
   - A reading CEJC hears often keeps its share: 日本 is にほん 966 times, にっぽん 18.
   - A reading CEJC never heard gets a small share, not zero: 一人＝いちにん ends up rare, not
     missing.
   - An entry CEJC can't count splits evenly. CEJC segments text into short units, so it never
     counts multi-unit words like その他 (counted as その + 他). It is also too small (2.4 million
     words) to say much about rare words.
3. **Frequency of a card** is its form's frequency times its reading's share. Kana spellings use
   Jiten's kana rank (㋕), as they do now.
4. **Ranks.** `ingest` sorts all cards by frequency, and a card's rank is its position. Ties share
   a rank, as in Jiten. Ranks are positions in one list again, so `COMMON_RANK` and `RARE_RANK`
   keep their meaning.

A form's readings add up to the form's frequency, so nothing is counted twice. The trade-off is
the entries CEJC can't count: their even split moves その他＝そのほか from 6,114 to roughly 12,000.

| Form (Jiten rank) | CEJC | Rank before step 4 |
| --- | --- | --- |
| 日本 (636) | にほん 966, にっぽん 18 | にほん about 650, にっぽん about 34,000 |
| 一人 (619) | ひとり 992, いちにん 0 | ひとり about 620, いちにん about 1,200,000 |
| その他 (6,114) | not counted | そのほか and そのた about 12,000 each |

The ranks go in a new `content.db` table keyed by written form and reading. A word's overall rank
(`jpdag::dictionary`), which orders search results, becomes the best rank among its cards. It
barely moves, because the usual reading keeps most of the form's frequency: 日本＝にほん goes from
636 to about 650.

**CEJC's licence.** CEJC's word lists are CC BY-NC-ND 3.0. `content.db` contains none of CEJC's
counts, only the ranks computed from them. Frequencies are facts, so the ranks are most likely
not an adaptation of the lists, but only NINJAL can confirm that. The use stays non-commercial as
long as the app and its dictionary are free and no paid service, such as sync, sells CEJC-derived
data. Ask NINJAL before launching a paid service. `ingest` can also build without CEJC, in which
case each form's readings split evenly.

## 7. Scheduling

The `fsrs` crate (FSRS-6) computes a card's next state for each rating. `next_states` takes the
card's memory state, the desired retention, and the days since its last review.

- **New cards** go through the learning steps. Again sends a card back to the first step, and Good
  moves it on one step. Easy, or Good on the last step, graduates it to a review card with an FSRS
  interval. Learning cards come back the same day, minutes later.
- **Review cards** get the FSRS interval for their rating. Again sends a card to relearning and
  counts a lapse.
- **Fuzz.** Intervals vary randomly by a few percent, so cards learned together don't
  stay bunched.
- **Parameters.** The FSRS-6 defaults apply until the user has about 1,000 reviews. The app then
  offers to fit parameters to the user's history. Fitting lives in the same crate but depends on
  `burn`; check what that adds to the app's size before starting.

## 8. The daily queue

Each day's queue, in order:

1. Due learning and relearning cards, since their steps are minutes long.
2. Review cards due before the next rollover, most overdue (lowest retrievability) first.
3. New cards, up to `new_per_day` minus those already introduced today. If more than
   `review_limit` reviews are due today, no new cards are shown: a backlog pauses new words, never
   reviews.

A learning card rejoins the queue when its step ends. The session ends when nothing is due before
the next rollover.

**Undo** deletes the last `review` row and restores the card from its `before` column.

## 9. The review screen

**Front.** An example sentence that uses the card's spelling, without furigana, with the word
highlighted in the accent colour. The user recalls the word's reading and meaning in context.

**Back.**

- the sentence with furigana, the word highlighted as on the word page
- the translation, and the sentence's source in small, faint text
- a compact entry: the reading with its pitch accent, then every sense, in JMdict order
- a link to the word page

**Choosing a sentence.** A sentence must use the card's exact spelling and reading. A sentence
with 一人＝ひとり never stands in for 独り＝ひとり, and one that writes とり is never used for
トリ. From phase 3, the bundle builder records the spelling and reading of each word in each
sentence (`sentence_word.spelling` and `sentence_word.reading`, bundle schema 2), using the
word's text and furigana. Until then, the app matches the sentence text against the spelling: the
text must start with the spelling up to its last kanji (行った matches 行く by 行), and a kana
spelling must match text that starts with the same kana in the same script. Among matching
sentences, the app prefers, in order:

1. one not shown in the card's last 5 reviews
2. one a person marked as a good example of the word
3. the one with the most words the user knows (mature review cards, or marked known), so the rest
   of the sentence is readable

A card with no matching sentence shows its spelling alone. Tatoeba has sentences for 94.5% of
the 2,000 most frequent words, 91.6% of the top 5,000, and 84.3% of the top 10,000. Those figures
count any spelling of a word; a rare spelling such as 独り has fewer.

**Answers.** Again, Hard, Good, and Easy, each labelled with the interval it would give. Keys:
Space shows the back, 1–4 rate the card, and U undoes.

## 10. Imports

**Text files.** One word per line, optionally followed by a tab and a reading. Each item resolves
to a JMdict entry the same way `tatoeba` resolves the Tatoeba index: by written form, then by
reading to choose between entries, then by frequency. The decks screen lists items that resolve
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

## 11. The decks screen

For each deck:

- a bar of its cards by state: unseen, learning, young, mature, and known or ignored
- the number of cards due today, and their average retrievability
- a focus switch, and a handle to drag the deck to its priority
- its order: natural or frequency

Opening a deck shows a grid of its cards, coloured by retrievability. Each card links to its word
page, which lists every card of the word (each spelling and reading) with its state, due date,
interval, and review history.

## 12. Architecture

```
app/ (review screen, decks screen)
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
| `decks()`, `deck_stats(deck)`, `deck_cards(deck)` | Data for the decks screen |
| `create_deck(name)`, `add_to_deck(deck, card)`, `remove_from_deck(deck, card)` | Decks made in the app |
| `set_focus(decks)`, `set_card_order(deck, order)` | Focus and ordering |
| `mark(card, kind)`, `unmark(card)` | Marks |
| `import_text(path)`, `import_apkg(path, fields, history)` | Imports |
| `settings()`, `set_setting(key, value)` | Settings |

## 13. Phases

1. **Reviews:** ranks of spellings and readings (section 6.1), `user.db`, `jpdag::user`,
   scheduling, the daily queue, the built-in decks, focus, and the review screen.
2. **Knowledge:** the decks screen, decks made in the app, marks, and card status on the word page.
3. **Imports:** bundle schema 2 (decks, and the spelling and reading of sentence words), Kaishi as
   a bundle, text files, and `.apkg` decks with their history.
4. **Tuning:** fitting FSRS parameters, and choosing readable sentences.
