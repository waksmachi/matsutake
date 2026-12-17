# App: dictionary search and pages

## 1. Summary

`app/` is a Flutter frontend for the dictionary component of `jpdag`: a search screen that finds
words and characters, and is for study while there is no query, and a page for each word and kanji that links to its kanji and components.
The app has 1 layout for desktop and mobile: a header, then tabs.

## 2. Scope

This design covers:

- `jpdag-ffi`: the bridge from Dart to `jpdag`
- `app/`: the Flutter project, its layout and pages, its font, and how it ships `content.db`

`Docs/future-work.md` lists the work that this design leaves out.

## 3. Architecture

```
app/ (Flutter, Dart)
  │  typed calls, for example dictionary.word(id: 1163940)
  ▼
crates/jpdag-ffi (flutter_rust_bridge)
  │  converts jpdag's types to Dart-friendly types
  ▼
crates/jpdag (dictionary and user modules)
  │  SQL over rusqlite
  ▼
content.db (read-only), the sentence bundles (read-only), and user.db (read-write)
```

| Part | Holds |
| --- | --- |
| `jpdag::dictionary` | API: queries and display rules, for example which written form is the headword |
| `jpdag::user` | API: the user's cards, reviews, decks, and settings, and the daily queue (`Docs/learning-design.md`) |
| `jpdag-ffi` | 1 function for each API call, and structs that mirror the API's types. No logic. |
| `app/` | The layout, pages, navigation, and first-launch copy of `content.db` |

## 4. `jpdag-ffi`

`crates/jpdag-ffi` is a `cdylib` and `staticlib` crate with 1 module, `api`, that
`flutter_rust_bridge` reads. Its package name is `jpdag_ffi`, with no hyphen, because Cargokit makes
the file name of the library from the package name:

| Function | Calls |
| --- | --- |
| `open_dictionary(path: String) -> Result<Dictionary>` | `jpdag::Dictionary::open` |
| `search(dictionary, query, offset, limit)` | `Dictionary::search` |
| `word(dictionary, id)` | `Dictionary::word` |
| `character(dictionary, character: String, word_limit)` | `Dictionary::character` |
| `attach_bundle(dictionary, path)`, `detach_bundle(dictionary, id)`, `bundles(dictionary)` | `Dictionary::attach_bundle`, `Dictionary::detach_bundle`, `Dictionary::bundles` |
| `open_user(path, content_path) -> Result<UserStore>` | `jpdag::User::open` |
| `queue_counts(user, time, utc_offset)` | `User::queue_counts` |
| `next_card(user, dictionary, time, utc_offset)` | `User::next_card` |
| `answer(user, key, deck_id, rating, sentence_bundle, sentence_id, duration_ms, time, utc_offset)` | `User::answer` |
| `undo(user)` | `User::undo` |
| `review_days(user, time, utc_offset, days)` | `User::review_days` |
| `mark_known(user, key)`, `unmark(user, key)` | `User::mark_known`, `User::unmark` |
| `word_cards(user, word_id, time, utc_offset)` | `User::word_cards` |
| `create_deck`, `rename_deck`, `delete_deck`, `add_to_deck`, `remove_from_deck` | The same calls of `User` |
| `deck_cards(user, deck, time, utc_offset)`, `deck_stats(user, deck, time, utc_offset)` | `User::deck_cards`, `User::deck_stats` |
| `frequency_progress(user, time, utc_offset)` | `User::frequency_progress` |
| `decks(user)`, `set_goal(user, deck)`, `set_card_order(user, deck, order)` | `User::decks`, `User::set_goal`, `User::set_card_order` |
| `sync_pack_decks(user, dictionary)`, `forget_pack_deck(user, bundle)` | `User::sync_pack_decks`, `User::forget_pack_deck` |
| `settings(user)`, `set_setting(user, key, value)` | `User::settings`, `User::set_setting` |

`UserStore` is opaque too. The calls of the store take the time from Dart: `time` is unix time in
seconds, and `utc_offset` the seconds of the user's time zone east of UTC, which set when the day
of the user starts.

- `Dictionary` is an opaque type: Dart holds a handle, not the data. It wraps `jpdag::Dictionary`
  in a `Mutex`, because 1 SQLite connection serves 1 thread at a time.
- The bridge gives each `jpdag` type a Dart-friendly twin: a `char` becomes a `String` of 1
  character, and `u32` stays an integer. `Stroke.path` becomes a `Float64List`. `From`
  conversions do the mapping.
- `flutter_rust_bridge` runs each call on a Rust thread pool, and Dart awaits a `Future`.
- Each call that can fail gives a `CoreError`, which Dart throws: its `kind`, such as `NoJapanese`
  or `Unreachable`, and the values that its message names (`subject`, `service`, `status`, and
  `detail`). It has no English: the app names each kind in its own copy (section 5.5). `error.rs`
  makes it from the errors of `jpdag` and `bundler`, which have a variant for each error that a
  user can meet; the messages of those variants are for the command line of the bundler. An error
  that the user cannot act on, such as one of SQLite, is `Internal`, with its English in `detail`.

The generated files are committed: the Rust side (`crates/jpdag-ffi/src/frb_generated.rs`) and the
Dart side (`app/lib/src/rust/`). `flutter_rust_bridge_codegen generate` rewrites them after a change
to `api`. The codegen, the Rust crate `flutter_rust_bridge`, and the Dart package
`flutter_rust_bridge` must have the same version: 2.13.0.

## 5. The Flutter app

### 5.1 Files

```
app/
  pubspec.yaml
  flutter_rust_bridge.yaml    the codegen settings: rust_root is ../crates/jpdag-ffi
  rust_builder/               the Cargokit plugin that compiles jpdag-ffi during flutter build
  assets/content.db           the output of ingest, which git ignores
  assets/bundles/             the sentence bundles that ship, such as tatoeba.db, which git ignores
  assets/fonts/               the 2 fonts and their licences (section 5.4)
  tool/subset_fallback.sh     makes the fallback font from Plangothic P1
  tool/l10n_csv.dart          exports the UI copy as lib/l10n/strings.csv (section 5.5)
  l10n.yaml                   the settings of `flutter gen-l10n`
  lib/l10n/app_en.arb         the UI copy: each message, with a description for translators
  lib/l10n/app_localizations*.dart  the class AppLocalizations, which gen-l10n makes from the ARB
                              files
  lib/l10n/strings.csv        the UI copy as a table, for reading and auditing
  lib/src/l10n.dart           `context.l10n`, and the errors whose message is UI copy
  lib/main.dart               opens the dictionary and the user's store, and shows the search
                              screen
  lib/src/dictionary.dart     the first-launch copy of content.db and the bundles, their
                              attachment, and user.db
  lib/src/study_screen.dart   the study of the search screen (the counts, Study, the goal box, and
                              the heatmap), and the screen of a study session
  lib/src/goals.dart          the goal box, and the goals page with its tabs, Goals and Library
  lib/src/library.dart        the library of content packs, a tab of the goals page
  lib/src/heatmap.dart        the calendar heatmap of the reviews
  lib/src/deck_page.dart      the page of a deck, and the progress bar of a deck
  lib/src/settings_screen.dart  the settings of studying, the API keys, and Explain
  lib/src/packs.dart          the content packs: the bundles, the packs that the app makes, and
                              their builds
  lib/src/pack_dialogs.dart   the list of content packs, a pack's dialog, and the one that makes a
                              pack or adds files to it
  lib/src/api_keys.dart       the keys of OpenRouter and Jimaku in the secret store of the system
  lib/src/explain.dart        Explain: the models, the prompt, the request, and its log
  lib/src/usage_chart.dart    the chart of what Explain cost each day of the last 30 days
  lib/src/search_screen.dart  the search screen, and the search session that its instances share
  lib/src/word_page.dart      the word page, and the header and tabs of each page
  lib/src/kanji_page.dart
  lib/src/stroke_chart.dart   the stroke order chart of the header of a kanji page
  lib/src/character_link.dart
  lib/src/rust/               the generated bindings
  android/                    the Android runner
  ios/                        the iOS runner
  linux/                      the Linux desktop runner
  macos/                      the macOS desktop runner
```

Dart packages: `flutter_rust_bridge`, `path_provider` (the directory for the copy of `content.db`),
`flutter_localizations` and `intl` (the UI copy, and the dates and numbers of its locale), and the
local `rust_builder` plugin. The app uses Flutter's own `Navigator` and `StatefulWidget`, not
a state or routing package.

### 5.2 Screens and pages

The app has 4 kinds of screen: **the search screen**, which is also where study starts, **a page**
for a word, a kanji, or a deck, **a study session**, and **the settings**. The search screen is the
first screen. A page goes on top of the screen that opens it, and the back
arrow of a page walks back through the pages, to the search screen. A page uses the full width of
the window.

**The search screen**

The search field is at the top, and the results fill the screen below it. With no query, the
screen below the field is for study (below). Typing takes its place with the results, and an empty
field brings it back.

A row opens its page on top of the search screen. When the user comes back from it, by the back
arrow or the search icon, the field is empty and the screen is for study again: a search is done
once its page is open. Closing the settings, opened from the search screen, empties the field too.
A page has a search icon in its top bar, which goes back to the search
screen, gives its field focus, and closes all pages. So the history of pages starts again with the
next page that the user opens.

*When the search runs*

- The search runs on each change of the text, with no delay.
- Each search has a number. When a result arrives, the app discards it if a later search has
  started.
- The search also runs on the text that an input method is still composing.

*The rows*

- **Character rows** come first: 1 row for each character of `SearchResults.characters`, with the
  character and the label "character". A character row opens the page of the character. The row of
  a mutant has the label "form of 水", and opens the page of the base.
- **Word rows** follow: the headword, the reading, and the gloss.
  - A summary with `furigana` shows the headword with its furigana, and not the reading.
  - A summary with no `reading` shows the headword alone.
  - A summary with a `matched_form` shows it after the reading, for example "matches 鳥渡".
- A word row opens the word page, also for a word that is 1 kanji, such as 私. The character row
  of the same query opens the kanji page, and the forms of the word page link to it.
- A query with characters but no words shows the character rows, then "No words". A query with
  neither shows "No results".

*More results*

- The app asks for 50 words at a time. When the user scrolls to within 10 rows of the end, or moves
  the selection there with the Down key, the app asks for the next 50 and adds them to the list.
- A page with fewer than 50 words is the last, and the app asks for no more. There is no "show
  more" button and no count.
- A new query starts again at the first page, at the top of the list.

*The keyboard*

- When results arrive for a new query, the first row is selected.
- The Up and Down keys move the selection, and Enter opens the selected row. If the results of the
  text are not yet in the list, Enter waits for them, so that it does not open a row of the query
  before.
- While an input method is composing, Enter belongs to the input method: it commits the text and
  does not open a row. The next Enter opens the selected row.
- When the search field gets focus, the app selects the whole query.

*After the user picks a row*

- The page of the row opens, and the field loses focus. The query stays in the session.

**A page**

Each page has a top bar with the back arrow and the search icon. Escape goes back too, on a page of
a word, a kanji, or a deck, and in a study session, unless a field or a dialog takes it first (the
follow-up question of Explain gives the keys back to the session). A kanji page then has a header, a
row of tabs, and the content of the selected tab under them, in 1 scroll: the page scrolls as a
whole, and nothing in a tab scrolls by itself. Scrolling down takes the header, then the row of
tabs, off the top, as any other part of the page; the row of tabs does not stay at the top bar. So a
tall header, such as the stroke order chart of 鬱, leaves room on a short window as soon as the page
scrolls. The wheel scrolls the page wherever the pointer is. The content of each tab, and of each
sub-tab, is a sliver of the page (`CustomScrollView`), so a list of thousands of chips builds only
the chips in view. A tap on a tab changes the content; a swipe does not, because a swipe across the
page would compete with the scroll. A tab with nothing in it is hidden: a kanji that is not a word
has no Dictionary tab, and a kanji in no other word has no Words tab. A page with no tab is the
header alone, which scrolls.

**Word page**

The page has no header and no tabs: the written forms show the word. Under the top bar are the
**readings** with their written forms, a line, then the **senses**, with no section headings.

On the line of the first reading, after it and its pitch accents, is the **frequency rank** of
the word (`Word.rank`), small and in a muted colour (`outline`), after a chart icon: 675 for 綺麗.
It takes the space that the reading leaves, so it adds no line. Past `COMMON_RANK` (20,000) the
ranks are noise, so a rank shows as "uncommon" up to `RARE_RANK` (50,000), and as "rare" past it.
A word that Jiten does not rank shows "unranked". Its tooltip is headed
"Frequency rank (Jiten dramas)", then gives the rank of each written form that has one, then of
each reading, each group in order of frequency: 奇麗 7,364, 綺麗 9,122, きれい 675, キレイ 3,490.

- The readings, in order, each on its own line. The written forms that a reading reads are on the
  next line, indented by 1 em, in brackets, with ・ between 2 forms: つちくれ, then 【土塊・土くれ】
  below it. A long list wraps, each line starts under the first form, and a line does not start
  with ・ or 】. A reading of no form, such as トリ of 鳥, has no line of forms, and no note. The
  brackets and ・ are in the colour of a divider (`outlineVariant`). The forms have no furigana.
  Each kanji of a written form is a character link.
- The pitch accent of each reading (`Reading.accents`), drawn on the reading itself: a line over
  the morae of high pitch, and a short tick down after the mora where the pitch falls. The tick
  is halfway between the ink of the 2 kana, not at the edge of their boxes, because a kana such as
  ょ has more space on 1 side of its box. `tool/kana_ink.py` reads the edges of the ink of each
  kana from Noto Sans CJK JP into `lib/src/kana_ink.dart`. A fall at the end of the reading is a
  little after the ink of the last kana. はし as 箸
  (1) has the line over は, and as 橋 (2) over し, each with a tick after it. With no fall (0), as
  端, the line runs on past the last mora with no tick, because the pitch stays high on a particle.
  So a reading with no fall looks different from a reading with no accent. The line is in the
  colour of a divider (`outlineVariant`), as the brackets and the ・ of the written forms are.
  - A reading with 2 or more accents shows the reading once for each, in order, with ・ between
    them in the colour of a divider: ちょっと (1) ・ ちょっと (0). A line does not start with ・.
  - An accent of some parts of speech has their `pos` tag names after it in small, light text,
    with ", " between them, and their descriptions as the tooltip: ちょいと adv ・ ちょいと adv, int.
  - A reading with no accent in `content.db` is plain text, with no note. Search rows and the
    tooltips of the Words tab show no accent.
- The tags of the readings and forms: a superscript number for each tag at the top right of the
  reading or form (after the first accent of a reading), such as 鳥渡¹˒², and below the last line
  of forms, a legend with the description of each number: "¹ rarely used kanji form". A number
  stands for 1 tag wherever it is, and the numbers go in the order that the tags first appear.
  The tooltip of a superscript gives its lines of the legend.
- The senses, numbered. Each sense has its tags as small, low labels (the description is the
  tooltip) on a row just above its glosses, so the glosses of all senses start in 1 column. A
  label has no fill, a thin outline in the colour of a divider (`outlineVariant`), and sharp
  corners. Then
  the glosses joined with "; " (a `lit` gloss in quotes, an `expl` gloss in italics), the note, and
  the restrictions. A part-of-speech tag shows only when it differs from the tags of the sense
  before.

**Kanji page**

- **The header** has 2 rows.
  - The first row has the character, large, with its **frequency rank** (`Kanji.rank`) under it,
    as the word page shows the rank of a word: small, muted, after a chart icon, with the tooltip
    "Frequency rank (Tatoeba)". A kanji that no sentence of Tatoeba has shows "unranked". The
    page shows no stroke count: the chart has a cell for each stroke.
  - Beside them, the **stroke order chart**: a cell for each stroke, in 1 grid of dotted lines in
    `outlineVariant`, each cell with a fainter dotted cross at its centre.
    - The cell of a stroke shows the strokes before it in the colour of the text, the stroke in
      vermilion with a dot at its start, and the strokes after it faintly, so that the learner sees
      where it goes in the whole.
    - The cells fill rows, the stroke order reading left to right, then down. A row has 6 cells in
      a compact window, narrower than 600 points (the compact window class of Material), such as
      that of a phone, and 10 in a wider one, such as that of a desktop. On a phone, 語 (14
      strokes) is 3 rows and 鬱 (29) is 5; on a desktop, 語 is 2 rows and 鬱 is 3. A kanji of
      fewer strokes than a row has 1 row of its strokes alone.
    - A cell is 56 points. If the page has no room for a row, the cells shrink so that it keeps its
      columns, down to 40 points, in steps of 4 points so that the dots of the lines of 2 cells
      meet: a phone of 390 points gives 44. Past that, a row takes as many columns as fit.
    - A stroke is as wide as KanjiVG draws it (3 units of its box of 109), and 1.5 points at
      least.
  - The second row, across the page, has the readings, the components, and the meanings:
    - A line with the label "On" and the first 3 on readings, and a line with the label "Kun" and
      the first 3 kun readings, each in the order of `Kanji.readings` (the readings of common words
      first), with a `VerticalDivider` between 2
      readings. A line with no reading is hidden.
    - A kun reading shows its okurigana in a lighter colour, without the `.`, and keeps the `-` of a
      prefix or a suffix.
    - A line with the label "Components" and the components of the kanji, each a character link,
      with a `VerticalDivider` between 2 components. A kanji with no component data has no line. The
      labels are 1 column, so the 3 lines start at the same place.
    - The first 5 meanings, with a `VerticalDivider` between 2 meanings. A long list
      wraps between meanings, and a line does not start with a divider.
  - A character that KanjiVG does not cover has no strokes: its first row is the character with
    its rank alone.
  - The cells come from KanjiVG, and the large character of the header from the font, so their
    shapes can differ a little. For 93 characters, the number of strokes of KanjiVG is not the
    stroke count of KANJIDIC2 (`Docs/ingest-design.md`, section 6.7).
- **Dictionary**: when the kanji is also a word, the entry of each word, 1 after the other, with a line
  between them, the most frequent word first (方 as ほう, then かた). The words with the kanji as
  a later written form follow: 路 has じ and ち, then みち (道・途・路・径). There is nothing to expand or
  collapse. An entry is short. A "Word page →" link at the right of its first reading opens the word page, which has the whole of the word: the
  frequency, the example sentences, and what the word page gains later.
  - An entry shows its readings with their written forms, as the word page does, then all its
    senses. Each kanji of a form is a character link. The kanji of the page, or a mutant of it,
    does not open the page again: under the pointer it turns a muted colour (`outline`), and the
    pointer stays an arrow.
- **Characters**: the kanji that contain the kanji, as chips, from `Kanji.used_in` and `Kanji.forms`.
  A chip is the character alone, square, larger than the text of a word chip. A tap opens its
  kanji page; a mutant opens the page of its base, with the tooltip "form of 人", as a character
  link does. The sub-tabs, as in Words, are the kanji itself and then each of its forms, each with
  its count: "人 45" holds the kanji with the component 人, and "亻 201" those with 亻. A sub-tab
  with no kanji is hidden, and the tab is hidden when all are. The chips keep the order of jpdag,
  the most frequent kanji first, and the tab builds only the chips in view.
- **Words**: the other words that contain the kanji, as chips. A chip shows the written form that
  contains the kanji. Its tooltip has the headword with its furigana (or with the reading after it,
  for a headword with no furigana), then the gloss, then in a muted colour the frequency rank of
  the word, as the word page labels it: "Frequency rank (Jiten dramas)  18,601" for 鳥居. A tap
  opens the page of the word. The
  sub-tabs "私…", "…私", and "…私…" hold the 3 lists of `KanjiWords`, each with its count. The page
  asks for all words of the kanji, and the tab builds only the chips in view. The chips keep the
  order of `KanjiWords`, in which kana do not count in the length of a word: 鳥かご comes with the
  words of 1 kanji. Words of the same length come in order of frequency, so 鳥肌 and 鳥居 come
  before rare words. Each run of words with the same whole length is 1 grid, whose columns fit the
  words. A line in the colour of a divider separates the words of each number of kanji, and the
  number is in a narrow column at the left of its words, small and light, level with their first
  row.

**Furigana**

Furigana are the kana of each part of a headword, above that part, in the word rows of the search
and the tooltips of the Words tab. They are half the size of the headword, and 10 points at least.
A part with no kana, such as okurigana, has an empty line above it, so that all parts line up.

**Character links**

A character link is a character in the text that opens its kanji page. It looks like the text
around it, with no chip and no underline. Under the pointer, it turns vermilion and the pointer is
a hand. A mutant has no page, so its link opens the page of its base, and its tooltip says "form of
人".

Each link opens a new page on top of the page, so the back arrow walks back through the chain, for
example 語 → 吾 → 口.

**The settings**

The gear at the right of the bar of every screen opens the settings in a dialog at the centre, over
the screen grayed out; a tap outside or Escape closes it. The gear never takes the focus, so a study session
keeps its keys. The settings are small fields for the new cards of a day, the review limit, and the desired retention in percent. Below them, the
API keys and Explain.

**API keys**: OpenRouter, for Explain and for building packs, and Jimaku. Add asks for a key in a
hidden field, and Remove forgets it. A key is kept in the secret store of the system (the Keychain
on macOS and iOS, the Keystore on Android, DPAPI on Windows, libsecret on Linux), never in a file
of the app. On macOS, an item's label names the key, as "Matsutake Jimaku API key", which is
what the system's dialog that asks for the keychain's password shows. The plugin searches by label
too, so a key is read and deleted without one, and saving a key deletes the item and adds it anew
with its label. Only the app that made an item of the login keychain can delete it, and the app is
the same only while its signature is: so every build is signed with one Apple Development
certificate (`DEVELOPMENT_TEAM` in macos/Runner/Configs/AppInfo.xcconfig). An error of the store says which key and what it was doing, with what the system
said and its code: "Couldn’t save your Jimaku key: The specified item already exists in the
keychain. (-25299)".

**Explain**, with an OpenRouter key:

- **Model** (`explain_model`, GPT-6.1 Sol by default): a list of OpenRouter's models that give text,
  with a search and their prices a million tokens of input and of output.
- **Reasoning** (`explain_reasoning`): the model's default, or an effort from None to Extra high,
  for a model that takes one.
- **Spending summary**, a section of its own:
  - Each part is in a box of its own, square, with a gap of 12 between boxes.
  - 2 boxes side by side, Spent and Credit, each with its label above its figure: what the app has
    spent in all, Explain and the builds of content packs; and the balance of the account
    (`/credits`), or what is left of the key's own limit (`/key`), if that is less.
  - Explain cost per day: a bar chart of what Explain cost each of the last 30 days, from its log, with no total, and
    each day's date and cost in a bar's tooltip. It shows no number of requests. Every response of
    OpenRouter goes in the log (`explain_request` in `user.db`: the time, the model, the cost,
    and the tokens), an empty answer too, as OpenRouter charges for it. Days start at the rollover
    hour, as the review heatmap's do.
  - A table of what the builds of each content pack cost, with the columns Content pack, Last built,
    and Cost: the pack built last first, a line between rows, and the costs at the end, in digits of
    one width. A build logs each response of a model (`pack_request` in `user.db`: the time,
    the pack, and the cost), so a pack that is deleted keeps its row, as Deleted pack. A build's
    spending is a few dollars at once and Explain's a few cents a day, so the 2 are not on 1 chart.

A change applies at once; a number out of range goes back to the setting.

**Study**

Below the search field, while there is no query, is the study home (`StudyHome`), centred across
and down the space below the field: the cards left today, then a rule, then the Study button, then the goal box,
then the heatmap. The numbers are bold, in the colour of the text. The rule is 200 px wide: two hairlines that fade
out toward their ends, with a small diamond of their colour between them. The goal box says what new
cards come from (section "The goal", below). The calendar heatmap shows the
reviews of the last 26 weeks (`lib/src/heatmap.dart`): a column for each week, Sunday at the top,
and a square for each day. A thin line in the colour of a day with no review runs between the
months in the gaps between the squares, a staircase where a month starts within a week, so the
squares keep their spacing. Above the squares, the line goes on 30° off the vertical, leaning
right, and the name of the month stands on it, so the line underlines the name. A day with no
review is a faint square, and the others take 4 shades of green, which set off the vermilion of
the app, by their share of the busiest day. A square's tooltip gives its count and its date. The
squares are 11 px with a 5 px gap, and shrink to fit a narrower window, such as a phone's; the
last week has no gap after it, so the heatmap's edges are those of its squares. The goal box is
centred above it, 4/5 as wide as the heatmap at its widest (329 px), and narrower only
where the screen is, so that its legend fits in one line on a phone. The study
home scrolls from the top where the window is too short for it. The content packs are not on it: they are in
the library, a tab of the goals page, so a user with a goal opens the app and studies.
Study opens the session on a screen of
its own, titled Study, whose back arrow goes back to the search screen. The goal and the counts
load again each time the user comes back to them, from a session, a page, or a dialog (a
`RouteObserver` of the app).

**The goal** is the deck that new cards come from, or none (`Docs/learning-design.md`, section
6). There are 3 kinds of goal:

- **Frequency**: the built-in deck, Most common words: every ranked card, the most common
  first, with no end. A bar of all its cards would be nearly all new, so it shows its milestone
  instead (`frequency_progress`): the first of the top 1,000, 2,000, 5,000, 10,000, 20,000, and
  50,000 words, or of every word, that has a word the user has not seen, as "Top 5,000" or
  "All 160,529", and the bar of the words of that milestone. Once the user has seen them
  all, the next milestone takes its place. The grammar words of a milestone are left out, as
  they are of every deck and its stats (`Docs/learning-design.md`, section 6.2).
- **Content pack**: the words of the sentences of a content pack, the most frequent in it first.
  Each pack whose bundle is supplementary has one; Tatoeba, a core bundle, has none.
- **Deck**: a deck that the user made.

The goal box is a rectangle with a muted border. Its title, Goal, is at the left of a Change
button, which opens the goals page. Below them are the goal's icon, in the muted colour of text,
and name, then, for the frequency goal, its milestone, then its progress bar (`GoalProgress`,
open): its cards mature, young, and learning, from the darkest green to the lightest, then
the new ones, in the colour of a day with no review. A card the user marked known counts as
mature: no part claims that the user knows a word. A legend in a line below the bar, from one
edge of it to the other, gives each part's colour, in a square before its name, and its number of cards below the name,
the new ones last. A content pack's goal has 2 bars instead of 1, each with its name before it and
the share of it seen after it, rounded down: Unique words, of its cards, each counted once, and
Coverage, of the times that their words come in the pack's sentences (`Occurrences`), the
measure of how much of the pack the user can follow. Common words come far more often than the
rest, and the pack teaches them first, so Coverage runs well ahead: 3% of Bocchi the Rock!'s
words can cover 49% of what is said, with no grammar word counted. The colours of the legend are those of both bars, and its
numbers are of the cards. With no goal, the box says No goal, and "You'll only review until you choose
one.", and its button is Choose.

The goals page has 2 tabs, which take the place of its title: **Goals**, which it opens to, and
**Library** (below). Each tab is 720 px wide at most, centred. The Goals tab says what the user
learns; the Library tab, where the sentences of the cards come from. A content pack can be both,
so each tab has its own control of it, named for what it does: a pack's goal is set in the Goals
tab, and the use of its sentences in its dialog in the Library. The Goals tab has the frequency
goal, then the sections Content packs and Decks, with no line of explanation: the cards and their
buttons say what they do. Each goal is a card: a rectangle with a muted border, its name, and for
a goal, its number of cards, or the frequency goal's milestone, and its progress bar, closed: the
cards seen, in green, and the new ones; a pack has its 2 bars, closed. At the bottom right of each, 12 px from the card's edges,
as the card's other parts are, is Choose, a compact outlined button with no margin of its own,
which makes it the goal and goes back to the study home. The goal's card has Unset there
instead, the same button, which leaves the user with no goal and goes back to the study home, and
Current goal above it, in muted text. A tap elsewhere on a deck's
card opens the page of the deck. The cards of the frequency goal and of the packs have no other
action: a pack opens in the Library. The user also has no goal when the deck or the pack of their
goal goes. A pack's goal shows the pack's poster. Only
a pack whose sentences are in use can be a goal: the others are left out, and a line below the
packs' goals says how many more are turned off in the Library. Tatoeba, which can never be a goal,
does not count. The goals load again when a pack is built, deleted, or turned on or off. New deck
below the decks makes an empty one and opens it. With no pack of their own, the section of the
packs says "No content packs yet. You can make one in the Library."

**The library** is the list of content packs, as cards, as the goals are: each is a rectangle with a
muted border, with a pack's poster, its title, and its number of sentences, and a tap anywhere on it
opens it. The card has no chevron. The cards line up with those of the Goals tab, 720 px wide at
most. The card of a pack that is off is greyed out, but still opens, and the packs that are off
come last. A card has no control of its own: its dialog has them. A pack that is building shows its
stage and a progress bar instead, and one whose build failed shows why; this card is the only place
a build shows. There is no limit to the number of packs. Right below them, and scrolling with them,
New content pack makes a pack: an outlined button as wide as the cards and 52 px high, its border,
its plus, and its label in the accent colour, so it stands out from the cards of the packs:

- **From Jimaku**: a search, an entry, and a choice of its files, with a filter, as an entry often
  has several versions of each episode. A click with Shift chooses a range. Up
  to 6 files download at a time. A bar has a segment for each file, which shows whether it has not
  started, downloads, or is done, with the files and bytes so far below, and Cancel goes back to
  the choice.
- **From subtitle files**: a file picker for .srt, .ass, .ssa, or .zip.
- **Open a content pack**: a sentence bundle (.db), which the app checks and copies to the folder
  of bundles.

Subtitle files from either place go to the same confirmation: the name of the pack, and how many
files. It shows no price. It has no list, as the choice is made by then. A
file with no Japanese captions and one that the pack already has are left out, and of the files of
an episode, all but the one with the most captions. It says how many. A key that is missing is asked for when it is needed.

A pack with a bundle has a checkbox, Enabled, at the left of the buttons at the bottom of its
dialog, that turns its sentences on or off (the setting `bundles_off` keeps the ids of those that
are off). Unchecking it for the pack that is the goal asks first ("Stop using Bocchi the Rock!?
It's your goal. You'll only review until you choose another."), with Cancel and Stop using; Stop using leaves the
user with no goal. Edit mode hides the checkbox: its buttons take the
room, and it is for the pack's files. A pack that the app makes lists its subtitle files, with where on Jimaku each came from
and how many sentences it came to. Edit, beside Delete, turns on edit mode, in which the pack can be
renamed and files added and marked for removal: a marked file is struck through, and its button
undoes the mark. Nothing is removed until Save, which asks to confirm; Cancel takes the marks off.
Add files asks where they come from, as New content pack does, without Open a content pack. The
pack can be deleted in either mode; a pack shows no price, and neither does the
confirmation of its deletion. Each
file is a unit (`bundler::pack`): adding one costs only its own sentences, removing one costs
nothing, and what it came to is kept, so it can come back for nothing. The ids of the other
sentences do not change. The bundle is built again after each change and takes the place of the
last one. A pack that came as a .db file shows its version, licence, and source, and can be
deleted, unless it comes with the app.

A pack's posters are the covers on AniList of the shows of its files: each subtitle file from
Jimaku keeps the show of its entry (`anilist` of its source in `pack.json`), so a pack of 2 seasons
can have 2. They download when files are added, as the pack is made or later, into its folder
(`posters/N`, N the show); AniList needs no key. One whose download failed is left out. The row of
the pack shows the poster that the user chose (`poster` in `pack.json`), or the first; with more
than one, the pack's dialog shows them all above the files, and a tap chooses. A pack that comes
with the app has its poster in the assets (`app/assets/posters`, by the id of its bundle):
Tatoeba's is its logo (`webroot/img/tatoeba.svg` of Tatoeba's code, AGPL-3.0), centred in a
transparent 460×690 frame, so the theme shows around it. Any other pack, made from files or opened
as a .db file, has an empty frame instead.

A build goes on while the dialogs are closed, and Stop stops it. One that the app quit in goes on at
the next launch (the file `building` of its folder). A pack has 1 build at a time, also across a hot
restart or two copies of the app (the file `lock`). A request that fails (no network,
no credit, a key that is refused) stops it too, with the reason. Every answer is kept, so Build
goes on from where it stopped. The first build downloads SudachiDict full (from its release on
GitHub, whose hash the app checks), 131 MB, 315 MB unpacked, into `build-data`
of the application support directory. The packs are in `packs` there, 1 folder each: the file list
is not in the bundle, so a bundle that is given to someone else is as any other.

The page of a pack's deck shows its cards as a grid of small squares, in the order of the deck, in
the shades of the heatmap by their chance of recall. The frequency deck has no page: its grid would
be the whole dictionary. The page of a deck the user made or imported has a segmented button of
the order of its new cards, As listed or Most common first. The page of a deck the user made lists
its cards, each with a button that removes it, under a field that searches for words; a tap on a word
opens a dialog of its cards, each with a button that adds it. The menu of its app bar renames or
deletes the deck. A tap on a card opens its word page.

Study shows the cards of the day. The front of a card is a sentence with the spelling of the card
in the accent colour, and furigana over its proper names alone (`sentence_name` of the bundle), or
the spelling alone if no sentence has it. The front keeps the room of the other furigana empty, and
its words are no links. On the back, the sentence with all its furigana replaces it, drawn by the
same view at the same size, so its text stays in the same place, then come its translation and its source, as on the word page, then the spelling, the reading with its pitch accent, the senses of the entry, and a link to the word
page. 2 equal buttons answer, Again and Good, each with the interval it gives. Hard and Easy are not
on the screen. At the right of the sentence, "Explain" sends the sentence with the word
marked, its translation, the senses of the entry, and the user's answers on the card to the model of
the settings, through the live API of OpenRouter. The model names the sense that the sentence
uses, which the list of senses tints, or says that the marked text is another word written the
same way (a sentence that the bundle linked wrong), and names it, and explains what is likely to confuse the user about this
use of the word, under the sentence. A field under it asks follow-up
questions: each sends the whole conversation, and its answer comes under it. The conversation
ends with the card. The keys typed in the field are the field's; Escape or a tap outside it gives
them back to the session. The front keeps the button's place empty, so the sentence does not move when the back
shows. The button never takes the focus, so the keys still work. Space shows the back, 1 is Again, 2 is Good, and U undoes the last answer. Below
the buttons, a small muted "Skip" link marks the card known, which takes it out of study; a snack bar can undo it. The
session has a scaffold and a messenger of its own, whose bottom bar is the answers, so a snack bar stands above them and
covers no button. A
"Flag" link beside it flags the card's sentence with a comment on the issue, such as a misparse or a grammar word
(`Docs/learning-design.md`, section 9). The session
takes the focus back after each card, so the keys work after a click on a button. When no card is due before the next day, the
screen says so.

### 5.3 Shipping `content.db`

`content.db` is an asset. SQLite cannot open a file inside the asset bundle, so on the first launch
the app copies the asset to its application support directory, and opens the copy. Later launches
open the copy. If the copy has another schema version than the build reads, from an earlier version
of the app, the app replaces it with the asset. So it does with a copy of a bundled sentence
bundle: a copy that does not attach for its schema version gives way to the asset. A rebuilt bundle
of the same schema version is not new to the app; a copy of it goes when the user deletes it.

`user.db` sits beside the copy. It is the user's own data, so the app never replaces it: `jpdag`
brings its schema up to date with migrations.

**Tooltips**

A tooltip opens up and to the right of its source: its bottom left corner is just past the top
right corner of the source (`tooltipAboveRight`). A tooltip below its source would cover the text
under it, and catch the pointer as it moves down the page. Up and to the right, the pointer can
leave the source in each direction, and reach the other sources around it. A tooltip with no room
above goes below, and a tooltip with no room at the right moves left as far as it must. The
tooltip of the study button keeps the default place, below the button, at the top of the page.

A button whose icon is common has no tooltip: back, search, settings, close, the menu of a deck, and the
send icon of a follow-up. Its icon has a semantic label in its
place, for screen readers. A tooltip stays where the icon could mean something else, such as Study,
Rename and Remove.

**Shapes**

Buttons and cards are rectangles, with no rounded corners, and their outlines are muted
(`outlineVariant`). The app theme sets this for each kind of button.

**Colours**

The theme comes from the seed #8D6E63, a brown, with 1 accent in its place: `primary` is
vermilion, #B8341F on the light background and #FF6F4F on the dark one, each with a contrast of
4.5:1 or more. The accent marks what is selected or live: the selected tab, the focused search
field, the links of the entries of a kanji page, and the word in an example sentence. A character
link turns `primary` under the pointer. Reference
content, such as the pitch accent lines, is never vermilion, so it does not look like a link.

### 5.4 Fonts

The app ships its own fonts and draws all text with them, so a kanji has its Japanese shape on
each device, and a rare component does not show as an empty box.

- **Main font: Noto Sans CJK JP** (SIL Open Font License 1.1), in the weights Regular and Bold. It
  is the default `fontFamily` of the theme. It is not Noto Sans JP, the smaller font of that name
  on Google Fonts. The app ships a subset of each weight, about 4.5 MB in place of 17 MB:
  `tool/subset_main_font.py` keeps the glyphs of each character of each text column of
  `content.db`, of printable ASCII and Latin-1, of the hiragana, katakana, CJK punctuation, and
  fullwidth forms that a query can hold, and of the strings of `lib/`. It keeps all layout
  features. Its arguments are the full fonts, from `Sans/OTF/Japanese` of
  github.com/notofonts/noto-cjk.
- **Fallback font: `fallback.ttf`**, the first entry of `fontFamilyFallback`. It holds only the
  characters of `content.db` that the main font lacks. `tool/subset_fallback.sh` makes it from
  Plangothic P1 (SIL Open Font License 1.1) with `pyftsubset` of fontTools.
- The text style of the theme has the locale `ja`. The locale of the app stays English.
- The font files and the licence of each font are in `assets/fonts/`, in the repository. The app
  adds the licences to the `LicenseRegistry` of Flutter.

When the test of section 7 finds a character with no glyph, a developer runs
`tool/subset_main_font.py` with the full fonts, and then `tool/subset_fallback.sh` with the
characters that the main font does not have. 15 characters of the glosses and forms are in no font
of the app: Latin letters with marks, such as č and ṣ, and the symbols ϕ, ≒, and ⌀. The system
draws them with a font of its own.

### 5.5 UI copy

Each word of the UI is in `lib/l10n/app_en.arb`, the source of the copy, and none is in the code.
Each message has a key, its English text, and a description of where it shows, for a translator. A
count is an ICU plural, such as `{count, plural, =1{1 file} other{{count} files}}`, and a value in
the text is a placeholder, so a locale can put it where its grammar wants it. `flutter gen-l10n`
makes the class `AppLocalizations` from the ARB files, with a getter or a method for each message;
`flutter pub get` and each build run it. A widget gets the copy of its locale with `context.l10n`.
For another locale, a translator adds `app_<locale>.arb` with the same keys.

Code with no context, such as `packs.dart` and `explain.dart`, throws an `AppError`, whose message
is a function of the copy; the screen that shows it gives it the copy of its locale with
`errorText`. It gives the copy of a `CoreError` of the Rust crates too (section 4). The text that a
service or the system said, such as the reason of a refusal, is shown as it is, in a placeholder.
The stage of a pack's build is an enum (`BuildStage`), and the app names each stage in its copy. Dates
are formatted by `intl` in the locale of the copy, such as Wed, Nov 18.

Where text names a feature of the app, such as the heading Explain or "Explain cost per day", the
name is in italics (`featureText`). The name is its own message, which a message that names it
takes as a placeholder, so each locale names the feature the same way.

Some text is not copy, and stays in the code: the names of services (OpenRouter, Jimaku), the label
of the keys in the keychain, which names them in Keychain Access, the prompt of Explain, and the glosses of
the dictionary.

`tool/l10n_csv.dart` exports the copy as `lib/l10n/strings.csv`: a row for each message, with its
key, its description, its placeholders, and its text in each locale. A developer runs it after a
change of an ARB file (`dart run tool/l10n_csv.dart` in `app/`), and the test of section 7 fails
until then.

## 6. Build and run

```
cargo run --release -p ingest --bin ingest -- --jmdict crates/ingest/sources/JMdict_e.gz \
  --kanjivg crates/ingest/sources/kanjivg-20250816.xml.gz \
  --kanjidic crates/ingest/sources/kanjidic2.xml.gz \
  --furigana crates/ingest/sources/JmdictFurigana-2026-09-25.txt \
  --accents crates/ingest/sources/kanjium-accents-685d4d7.txt \
  --frequency crates/ingest/sources/jiten-drama.zip \
  --tatoeba crates/ingest/sources/tatoeba-2026-10-17 --out app/assets
cd app
fvm flutter run -d linux    # or: -d macos, or an iOS or Android device
```

`fvm` runs the Flutter version that `.fvmrc` pins. `flutter run` compiles `jpdag-ffi` through
Cargokit. Cargokit builds with the `stable` toolchain of rustup, and installs it if it is missing.
The macOS and iOS builds also need Xcode and CocoaPods, and the iOS build needs the iOS platform of
Xcode. The Android build needs the Android SDK and NDK. `ingest` also writes `build-report.txt` into
`app/assets`, so `pubspec.yaml` lists `assets/content.db` alone, and `.gitignore` ignores the
report.

To type Japanese into the Linux build under WSL, the WSL distribution needs an input method, for
example fcitx5 with Mozc. Pasting works without one.

## 7. Tests and CI

The logic lives in `jpdag`, so its Rust tests cover it (`Docs/jpdag-dictionary-design.md`,
section 8, and the tests of `jpdag::user`). The behaviour of the search dropdown (the paging, the selection, and the Enter key of an
input method) has no test in this version.

**Each character has a glyph.** `app/test/font_coverage_test.dart` checks the fonts of the app
against the `content.db` in `app/assets/`:

| Test | Condition |
| --- | --- |
| `each character has a glyph` | For each `character` row, and each character of each text column, the character map of Noto Sans CJK JP Regular or of `fallback.ttf` holds the code point, unless it is 1 of the 15 characters that the system draws. The Bold weight holds each code point that the Regular weight holds. The message of a failure lists each character with no glyph, with its code point. |
| `fallback font has no unused glyph` | Each code point of `fallback.ttf` is a character of `content.db` that Noto Sans CJK JP lacks |

The test reads `content.db` with the Dart package `sqlite3`, a development dependency, and
reads the character map (the `cmap` table) of each font file with a small reader in
`app/test/support/`. If `app/assets/content.db` does not exist, the test is skipped with a message.
The test compares code points, and does not draw text.

**Study works with the real store.** `app/test/study_screen_test.dart` loads the Rust
library from `target/debug` (built with `cargo build -p jpdag_ffi`), opens `app/assets/content.db`,
the Tatoeba bundle if it is there, and a new `user.db`. It shows the goal box and its legend, studies on the screen of a session, shows the back
with Space, answers Good with 3, and undoes with U, and checks the counts after each. With the
Tatoeba bundle, it opens the Library tab of the goals page, shows Tatoeba's poster there, and opens
the pack to turn it off and on with its checkbox. Change opens the goals page, where a tap on
another goal makes it the goal, and the box then shows it; a tap on the goal leaves none, and the
box says so and no new card is left. The search
screen shows the study home with no query, the results with one, and the study home again once
the field is empty. Without the library or `content.db`, the test is
skipped.

**The CSV has the copy.** `app/test/l10n_csv_test.dart` checks that `lib/l10n/strings.csv` is what
`tool/l10n_csv.dart` makes from the ARB files.

### CI

CI gets a third job, `app`. It uses the data that the builds ship (see Releases), not the
`content.db` of the `build-checks` job of `ingest`:

1. Run `tool/fetch_data.sh`, which downloads `content.db` and `tatoeba.db` into `app/assets/`.
2. Install the pinned Flutter with fvm.
3. Run `flutter_rust_bridge_codegen generate`, and report an error if the generated files change.
4. Run `flutter analyze`.
5. Build the Rust library of `jpdag-ffi`, for the test of study.
6. Run `flutter test`.

The workflow also runs each Monday on the new data of the sources.

### Releases

**The builds ship pinned data.** `content.db` and `tatoeba.db` are too large for git, and the
bundler's paid stages make `tatoeba.db`, so no workflow builds them. A GitHub release of the data
holds them, gzipped: `data-2026-12-15`. `tool/publish_data.sh <tag>` makes such a release from the
files in `app/assets/`. `tool/fetch_data.sh` downloads the release that it names, checks the SHA-256
of each file, and puts them in `app/assets/`. New data is a new release of the data, and a new tag
and new checksums in `fetch_data.sh`.

**A tag `v*` publishes a release.** `.github/workflows/release.yml` builds the app on Linux, macOS
and Windows, each on its own runner, with the data of `fetch_data.sh`, and the version of the tag.
It publishes the builds as the release of the tag:

| File | Contents |
| --- | --- |
| `matsutake-linux-x64.tar.gz` | the bundle folder of the Linux build, named `matsutake` |
| `matsutake-macos.zip` | `Matsutake.app`, for Apple silicon and Intel |
| `matsutake-windows-x64.zip` | the Windows build, with the DLLs of the Visual C++ runtime |

The builds are not signed. macOS quarantines the app of a download, and Windows SmartScreen warns
of it. A manual run of the workflow builds the files as artifacts of the run, and publishes nothing.

A copy of `content.db` or of a shipped bundle is replaced only when its schema version changes
(`openBundledDictionary`), so new data of the same schema reaches only new installs.
