import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge.dart' show Int64List;

import 'deck_page.dart';
import 'dictionary.dart';
import 'heatmap.dart';
import 'pitch.dart';
import 'rust/api.dart';
import 'word_page.dart';

/// Opens the study screen.
void openStudyScreen(NavigatorState navigator) {
  navigator.push(
    MaterialPageRoute<void>(builder: (context) => const StudyScreen()),
  );
}

/// The time now, as the store reads it: unix time in seconds, and the offset of the time zone.
({int time, int utcOffset}) studyNow() {
  final now = DateTime.now();
  return (
    time: now.millisecondsSinceEpoch ~/ 1000,
    utcOffset: now.timeZoneOffset.inSeconds,
  );
}

/// The study screen: the decks, with the ones in focus first, and then the cards of the day.
class StudyScreen extends StatefulWidget {
  const StudyScreen({super.key});

  @override
  State<StudyScreen> createState() => _StudyScreenState();
}

class _StudyScreenState extends State<StudyScreen> {
  bool _studying = false;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(_studying ? 'Study' : 'Decks'),
        leading: _studying
            ? IconButton(
                tooltip: 'Decks',
                icon: const Icon(Icons.arrow_back),
                onPressed: () => setState(() => _studying = false),
              )
            : null,
      ),
      body: _studying
          ? const _Session()
          : _Decks(onStudy: () => setState(() => _studying = true)),
    );
  }
}

/// The decks, each a card that a tap puts in focus or out of it. The order of the list is the order
/// of the focus: new cards come from the first deck in focus, then the next. Dragging a deck by
/// its handle changes its place. A tap never moves a deck, so the list stays where the user put it.
class _Decks extends StatefulWidget {
  const _Decks({required this.onStudy});

  final VoidCallback onStudy;

  @override
  State<_Decks> createState() => _DecksState();
}

class _DecksState extends State<_Decks> {
  late final UserStore _user = UserScope.of(context);
  List<Deck>? _decks;
  QueueCounts? _counts;
  ReviewDays? _days;
  Map<int, DeckStats> _stats = const {};

  /// The ids of the decks in focus.
  final Set<int> _focus = {};

  @override
  void initState() {
    super.initState();
    _load();
  }

  /// Loads the decks and the counts. The first load takes the order of the store, those in focus
  /// first; later loads keep the order on screen.
  Future<void> _load() async {
    final now = studyNow();
    final found = await decks(user: _user);
    final counts = await queueCounts(
      user: _user,
      time: now.time,
      utcOffset: now.utcOffset,
    );
    final days = await reviewDays(
      user: _user,
      time: now.time,
      utcOffset: now.utcOffset,
      days: heatmapDays,
    );
    final stats = {
      for (final deck in found)
        deck.id: await deckStats(
          user: _user,
          deck: deck.id,
          time: now.time,
          utcOffset: now.utcOffset,
        ),
    };
    if (!mounted) return;
    final shown = [for (final deck in _decks ?? const <Deck>[]) deck.id];
    int place(Deck deck) {
      final index = shown.indexOf(deck.id);
      return index < 0 ? shown.length : index;
    }

    if (shown.isNotEmpty) {
      found.sort((a, b) => place(a).compareTo(place(b)));
    }
    setState(() {
      _decks = found;
      _counts = counts;
      _days = days;
      _stats = stats;
      _focus
        ..clear()
        ..addAll([
          for (final deck in found)
            if (deck.priority != null) deck.id,
        ]);
    });
  }

  /// Saves the focus: the decks in focus, in the order of the list.
  Future<void> _saveFocus() async {
    final decks = _decks!;
    await setFocus(
      user: _user,
      decks: Int64List.fromList([
        for (final deck in decks)
          if (_focus.contains(deck.id)) deck.id,
      ]),
    );
    await _load();
  }

  void _toggle(Deck deck) {
    setState(() {
      if (!_focus.remove(deck.id)) _focus.add(deck.id);
    });
    _saveFocus();
  }

  void _reorder(int from, int to) {
    final decks = [..._decks!];
    decks.insert(to, decks.removeAt(from));
    setState(() => _decks = decks);
    _saveFocus();
  }

  Future<void> _open(Deck deck) async {
    await openDeckPage(Navigator.of(context), deck);
    await _load();
  }

  /// Makes a deck, and opens it to add words.
  Future<void> _create() async {
    final name = await askName(context, title: 'New deck');
    if (name == null) return;
    final id = await createDeck(user: _user, name: name);
    await _load();
    final deck = _decks?.where((d) => d.id == id).firstOrNull;
    if (deck != null && mounted) await _open(deck);
  }

  Future<void> _setOrder(Deck deck, CardOrder order) async {
    await setCardOrder(user: _user, deck: deck.id, order: order);
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    final decks = _decks;
    final counts = _counts;
    final days = _days;
    if (decks == null || counts == null || days == null) {
      return const SizedBox.expand();
    }
    final total = counts.learning + counts.review + counts.newCards;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 20, 16, 16),
          child: Column(
            children: [
              _CountsText(counts: counts),
              const SizedBox(height: 12),
              FilledButton(
                onPressed: total == 0 ? null : widget.onStudy,
                child: const Text('Study'),
              ),
              const SizedBox(height: 20),
              ReviewHeatmap(days: days),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: ReorderableListView.builder(
            buildDefaultDragHandles: false,
            padding: const EdgeInsets.symmetric(vertical: 10),
            itemCount: decks.length,
            onReorderItem: _reorder,
            footer: Padding(
              padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
              child: Align(
                alignment: Alignment.centerLeft,
                child: TextButton.icon(
                  onPressed: _create,
                  icon: const Icon(Icons.add, size: 18),
                  label: const Text('New deck'),
                ),
              ),
            ),
            itemBuilder: (context, index) {
              final deck = decks[index];
              return _DeckCard(
                key: ValueKey(deck.id),
                deck: deck,
                stats: _stats[deck.id],
                index: index,
                focused: _focus.contains(deck.id),
                onTap: () => _toggle(deck),
                onOpen: () => _open(deck),
                onOrder: (order) => _setOrder(deck, order),
              );
            },
          ),
        ),
      ],
    );
  }
}

/// A deck: a rectangle with a muted border. In focus, it has a tint of the accent colour and a
/// slightly darker border; out of focus, its name is in a muted colour. The change of focus fades.
class _DeckCard extends StatelessWidget {
  const _DeckCard({
    super.key,
    required this.deck,
    required this.stats,
    required this.index,
    required this.focused,
    required this.onTap,
    required this.onOpen,
    required this.onOrder,
  });

  final Deck deck;
  final DeckStats? stats;

  /// Opens the page of the deck.
  final VoidCallback onOpen;

  /// The place of the deck in the list, for its drag handle.
  final int index;
  final bool focused;
  final VoidCallback onTap;
  final void Function(CardOrder order) onOrder;

  static const _duration = Duration(milliseconds: 150);

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final muted = colors.onSurfaceVariant;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 5),
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onTap,
          child: AnimatedContainer(
            duration: _duration,
            decoration: BoxDecoration(
              color: focused
                  ? colors.primary.withValues(alpha: 0.08)
                  : colors.surface,
              border: Border.all(
                color: focused ? colors.outline : colors.outlineVariant,
              ),
            ),
            padding: const EdgeInsets.fromLTRB(16, 12, 4, 12),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      AnimatedDefaultTextStyle(
                        duration: _duration,
                        style: theme.textTheme.titleMedium!.copyWith(
                          color: focused ? colors.onSurface : muted,
                        ),
                        child: Text(deck.name),
                      ),
                      Text(
                        '${grouped(deck.size)} cards',
                        style: theme.textTheme.bodyMedium?.copyWith(
                          color: muted,
                        ),
                      ),
                      if (stats case final stats?) ...[
                        const SizedBox(height: 6),
                        DeckProgress(stats: stats),
                      ],
                    ],
                  ),
                ),
                if (deck.source != DeckSource.builtin)
                  DropdownButton<CardOrder>(
                    value: deck.cardOrder,
                    underline: const SizedBox(),
                    onChanged: (order) {
                      if (order != null) onOrder(order);
                    },
                    items: const [
                      DropdownMenuItem(
                        value: CardOrder.natural,
                        child: Text('Deck order'),
                      ),
                      DropdownMenuItem(
                        value: CardOrder.frequency,
                        child: Text('Frequency order'),
                      ),
                    ],
                  ),
                IconButton(
                  tooltip: 'Open the deck',
                  icon: Icon(Icons.chevron_right, color: muted),
                  onPressed: onOpen,
                ),
                ReorderableDragStartListener(
                  index: index,
                  child: Padding(
                    padding: const EdgeInsets.all(8),
                    child: Icon(Icons.drag_handle, color: muted),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// The cards left today: new, learning, and review, each number bold.
class _CountsText extends StatelessWidget {
  const _CountsText({required this.counts});

  final QueueCounts counts;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final label = theme.textTheme.titleMedium?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    final number = TextStyle(
      color: theme.colorScheme.onSurface,
      fontWeight: FontWeight.w700,
    );
    InlineSpan count(int value, String name) => TextSpan(
      children: [
        TextSpan(text: '$value', style: number),
        TextSpan(text: ' $name'),
      ],
    );
    return Text.rich(
      TextSpan(
        style: label,
        children: [
          count(counts.newCards, 'new'),
          const TextSpan(text: '     '),
          count(counts.learning, 'learning'),
          const TextSpan(text: '     '),
          count(counts.review, 'to review'),
        ],
      ),
      textAlign: TextAlign.center,
    );
  }
}

/// The study session: the front of a card, then its back, then the answers. Space shows the back,
/// 1 is Again, 2 is Good, and U undoes the last answer.
class _Session extends StatefulWidget {
  const _Session();

  @override
  State<_Session> createState() => _SessionState();
}

class _SessionState extends State<_Session> {
  late final UserStore _user = UserScope.of(context);
  late final Dictionary _dictionary = DictionaryScope.of(context);
  final FocusNode _focus = FocusNode(debugLabel: 'study session');
  final Stopwatch _shown = Stopwatch();

  ReviewCard? _card;
  bool _loading = true;
  bool _revealed = false;
  bool _busy = false;
  Object? _error;

  @override
  void initState() {
    super.initState();
    _next();
  }

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  Future<void> _next() async {
    final now = studyNow();
    try {
      final card = await nextCard(
        user: _user,
        dictionary: _dictionary,
        time: now.time,
        utcOffset: now.utcOffset,
      );
      if (!mounted) return;
      setState(() {
        _card = card;
        _loading = false;
        _revealed = false;
        _error = null;
      });
      _shown
        ..reset()
        ..start();
      // A click on a button takes the focus; the keys of the session need it back.
      _focus.requestFocus();
    } on Object catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  void _reveal() {
    if (_card == null || _revealed) return;
    setState(() => _revealed = true);
  }

  Future<void> _answer(int rating) async {
    final card = _card;
    if (card == null || !_revealed || _busy) return;
    _busy = true;
    final now = studyNow();
    try {
      await answer(
        user: _user,
        key: card.key,
        deckId: card.deckId,
        rating: rating,
        sentenceBundle: card.sentence?.bundle,
        sentenceId: card.sentence?.id,
        durationMs: _shown.elapsedMilliseconds,
        time: now.time,
        utcOffset: now.utcOffset,
      );
      await _next();
    } finally {
      _busy = false;
    }
  }

  /// Marks the card known, and goes on to the next card. The snack bar can unmark it.
  Future<void> _markKnown() async {
    final card = _card;
    if (card == null || _busy) return;
    _busy = true;
    try {
      await markKnown(user: _user, key: card.key);
      if (mounted) {
        final key = card.key;
        final name = key.spelling == key.reading
            ? key.spelling
            : '${key.spelling}＝${key.reading}';
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Marked $name known'),
            action: SnackBarAction(
              label: 'Undo',
              onPressed: () async {
                await unmark(user: _user, key: key);
                await _next();
              },
            ),
          ),
        );
      }
      await _next();
    } finally {
      _busy = false;
    }
  }

  Future<void> _undo() async {
    if (_busy) return;
    _busy = true;
    try {
      final undone = await undo(user: _user);
      if (undone != null) await _next();
    } finally {
      _busy = false;
    }
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.space || key == LogicalKeyboardKey.enter) {
      _reveal();
    } else if (key == LogicalKeyboardKey.keyU) {
      _undo();
    } else if (_ratingKeys.containsKey(key)) {
      _answer(_ratingKeys[key]!);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  /// The keys of the answers, in their order on the screen: Again and Good. Hard and Easy have no
  /// key. The values are the ratings of the store: 1 Again and 3 Good.
  static final _ratingKeys = {
    LogicalKeyboardKey.digit1: _again,
    LogicalKeyboardKey.digit2: _good,
    LogicalKeyboardKey.numpad1: _again,
    LogicalKeyboardKey.numpad2: _good,
  };

  @override
  Widget build(BuildContext context) {
    final error = _error;
    if (error != null) return Center(child: Text('$error'));
    if (_loading) return const SizedBox.expand();
    final card = _card;
    final theme = Theme.of(context);
    return Focus(
      focusNode: _focus,
      autofocus: true,
      onKeyEvent: _onKey,
      child: card == null
          ? Center(
              child: Text(
                'No more cards today.',
                style: theme.textTheme.titleMedium,
              ),
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
                  child: Center(child: _CountsText(counts: card.counts)),
                ),
                Expanded(
                  child: SingleChildScrollView(
                    padding: pagePadding,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        if (_revealed && card.sentence != null)
                          _Annotated(sentence: card.sentence!)
                        else
                          _Front(card: card),
                        if (_revealed) ...[
                          const Divider(height: 32),
                          _Back(card: card),
                        ],
                      ],
                    ),
                  ),
                ),
                const Divider(height: 1),
                Padding(
                  padding: const EdgeInsets.all(12),
                  child: _revealed
                      ? _Answers(
                          card: card,
                          onAnswer: _answer,
                          onMarkKnown: _markKnown,
                        )
                      : Center(
                          child: FilledButton.tonal(
                            onPressed: _reveal,
                            child: const Text('Show answer  (Space)'),
                          ),
                        ),
                ),
              ],
            ),
    );
  }
}

/// The front of a card: a sentence with the spelling of the card, with no furigana, and the
/// spelling in the accent colour. A card with no sentence shows its spelling alone.
class _Front extends StatelessWidget {
  const _Front({required this.card});

  final ReviewCard card;

  static const double fontSize = 26;

  /// The height of a line of the sentence, as a share of [fontSize].
  static const double lineHeight = 1.5;

  /// The space above and below the sentence.
  static const double padding = 16;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final sentence = card.sentence;
    final start = sentence?.wordStart;
    final end = sentence?.wordEnd;
    if (sentence == null || start == null || end == null) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 24),
          child: Text(card.key.spelling, style: const TextStyle(fontSize: 40)),
        ),
      );
    }
    // The store counts characters as code points.
    final runes = sentence.text.runes.toList();
    String part(int from, int to) =>
        String.fromCharCodes(runes.sublist(from, to.clamp(from, runes.length)));
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: padding),
      child: Text.rich(
        TextSpan(
          style: const TextStyle(
            fontSize: fontSize,
            height: lineHeight,
            fontFeatures: [FontFeature.enable('palt')],
          ),
          children: [
            TextSpan(text: part(0, start)),
            TextSpan(
              text: part(start, end),
              style: TextStyle(color: colors.primary),
            ),
            TextSpan(text: part(end, runes.length)),
          ],
        ),
      ),
    );
  }
}

/// The sentence of a card once the answer shows, in place of the front: with furigana, at the
/// size of the front, and with its translation. The text stays where the front had it, and the
/// furigana go in the space above it.
class _Annotated extends StatelessWidget {
  const _Annotated({required this.sentence});

  final Sentence sentence;

  @override
  Widget build(BuildContext context) {
    const size = _Front.fontSize;
    // The front puts half its extra line height above the text; the furigana take the place of
    // that, and of part of the padding.
    final top =
        _Front.padding +
        size * (_Front.lineHeight - SentenceView.lineHeight) / 2 -
        SentenceView.kanaHeight(size);
    return Padding(
      padding: EdgeInsets.only(top: math.max(0, top), bottom: _Front.padding),
      child: SentenceView(sentence: sentence, fontSize: size),
    );
  }
}

/// The back of a card: the spelling with the reading and its pitch accent, then each sense of
/// the entry, and a link to its word page.
class _Back extends StatelessWidget {
  const _Back({required this.card});

  final ReviewCard card;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final word = card.word;
    final reading = word?.readings
        .where((r) => r.text == card.key.reading)
        .firstOrNull;
    final accent = reading?.accents.firstOrNull;
    final readingStyle = TextStyle(fontSize: formFontSize);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 16,
          crossAxisAlignment: WrapCrossAlignment.end,
          children: [
            if (card.key.spelling != card.key.reading)
              Text(card.key.spelling, style: const TextStyle(fontSize: 32)),
            if (reading != null && accent != null)
              PitchText(
                morae: reading.morae,
                downstep: accent.downstep,
                style: readingStyle,
              )
            else
              Text(card.key.reading, style: readingStyle),
          ],
        ),
        const SizedBox(height: 12),
        if (word == null)
          Text(
            'This card is no longer in the dictionary.',
            style: theme.textTheme.bodyMedium,
          )
        else ...[
          SenseList(senses: word.senses),
          Align(
            alignment: Alignment.centerLeft,
            child: TextButton.icon(
              onPressed: () => openWordPage(Navigator.of(context), word.id),
              iconAlignment: IconAlignment.end,
              icon: const Icon(Icons.arrow_forward, size: 18),
              label: const Text('Word page'),
            ),
          ),
        ],
      ],
    );
  }
}

/// The ratings of the store that the study screen gives.
const _again = 1;
const _good = 3;

/// The answers: Again and Good as 2 equal buttons, each with the interval that it gives. Hard and
/// Easy are not on the screen. Below the buttons, a small muted link, Skip, marks the card known,
/// if the dictionary still has it.
class _Answers extends StatelessWidget {
  const _Answers({
    required this.card,
    required this.onAnswer,
    required this.onMarkKnown,
  });

  final ReviewCard card;
  final void Function(int rating) onAnswer;

  /// Marks the card known: it leaves study.
  final VoidCallback onMarkKnown;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    Widget button(String label, int key, int rating, int seconds) => Expanded(
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 4),
        child: OutlinedButton(
          onPressed: () => onAnswer(rating),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Column(
              children: [Text(interval(seconds)), Text('$label  ($key)')],
            ),
          ),
        ),
      ),
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Row(
          children: [
            button('Again', 1, _again, card.intervals.again),
            button('Good', 2, _good, card.intervals.good),
          ],
        ),
        if (card.word != null) ...[
          const SizedBox(height: 4),
          TextButton(
            onPressed: onMarkKnown,
            style: TextButton.styleFrom(
              foregroundColor: theme.colorScheme.onSurfaceVariant,
              textStyle: theme.textTheme.bodySmall,
              visualDensity: VisualDensity.compact,
            ),
            child: const Text('Skip'),
          ),
        ],
      ],
    );
  }
}

/// A delay in a few characters: 10m, 3h, 4d, 2.5mo, or 1.2y.
String interval(int seconds) {
  const minute = 60, hour = 3600, day = 86400;
  if (seconds < hour) return '${(seconds / minute).round().clamp(1, 59)}m';
  if (seconds < day) return '${(seconds / hour).round()}h';
  final days = seconds / day;
  if (days < 30) return '${days.round()}d';
  if (days < 365) return '${(days / 30).toStringAsFixed(1)}mo';
  return '${(days / 365).toStringAsFixed(1)}y';
}
