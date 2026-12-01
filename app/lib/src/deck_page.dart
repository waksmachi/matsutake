import 'package:flutter/material.dart';

import 'dictionary.dart';
import 'heatmap.dart';
import 'settings_screen.dart';
import 'rust/api.dart';
import 'rust/api.dart' as api show search;
import 'study_screen.dart' show studyNow;
import 'word_page.dart';

/// Opens the page of a deck. `onChanged` runs when the user changed the deck.
Future<void> openDeckPage(NavigatorState navigator, Deck deck) {
  return navigator.push(
    MaterialPageRoute<void>(builder: (context) => DeckPage(deck: deck)),
  );
}

/// The colour of a card in a deck: a faint square for a new card, the darkest shade for a known
/// card, and a shade by the chance of recall for a card the user studies.
Color progressColor(BuildContext context, DeckCard card) {
  final shades = heatShades(context);
  switch (card.progress) {
    case CardProgress.new_:
      return shades[0];
    case CardProgress.known:
      return shades[4];
    case CardProgress.learning || CardProgress.young || CardProgress.mature:
      final recall = card.retrievability ?? 0;
      return shades[recall >= 0.95
          ? 4
          : recall >= 0.9
          ? 3
          : recall >= 0.8
          ? 2
          : 1];
  }
}

/// The progress of a deck: a thin bar of its cards, new, learning, young, mature, and known, in
/// the shades of the heatmap, and a line of the counts.
class DeckProgress extends StatelessWidget {
  const DeckProgress({super.key, required this.stats});

  final DeckStats stats;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final shades = heatShades(context);
    final parts = [
      (stats.newCards, shades[0], 'new'),
      (stats.learning, shades[1], 'learning'),
      (stats.young, shades[2], 'young'),
      (stats.mature, shades[3], 'mature'),
      (stats.known, shades[4], 'known'),
    ];
    final recall = stats.retrievability;
    final line = [
      for (final (count, _, name) in parts)
        if (count > 0) '${grouped(count)} $name',
      if (stats.dueToday > 0) '${grouped(stats.dueToday)} due today',
      if (recall != null) '${(recall * 100).round()}% recall',
    ].join(' · ');
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(
          height: 4,
          child: Row(
            children: [
              for (final (count, color, _) in parts)
                if (count > 0)
                  Expanded(
                    flex: count,
                    child: ColoredBox(color: color),
                  ),
            ],
          ),
        ),
        const SizedBox(height: 4),
        Text(
          line,
          style: theme.textTheme.bodySmall?.copyWith(
            color: theme.colorScheme.onSurfaceVariant,
          ),
        ),
      ],
    );
  }
}

/// The page of a deck: its progress, and its cards. A built-in deck shows its cards as a grid of
/// small squares, coloured by the chance of recall; a deck the user made lists them, with a field
/// to search for words to add, and the menu of the app bar renames or deletes it. Each card opens
/// its word page.
class DeckPage extends StatefulWidget {
  const DeckPage({super.key, required this.deck});

  final Deck deck;

  @override
  State<DeckPage> createState() => _DeckPageState();
}

class _DeckPageState extends State<DeckPage> {
  late final UserStore _user = UserScope.of(context);
  late String _name = widget.deck.name;
  List<DeckCard>? _cards;
  DeckStats? _stats;

  bool get _own => widget.deck.source == DeckSource.app;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final now = studyNow();
    final cards = await deckCards(
      user: _user,
      deck: widget.deck.id,
      time: now.time,
      utcOffset: now.utcOffset,
    );
    final stats = await deckStats(
      user: _user,
      deck: widget.deck.id,
      time: now.time,
      utcOffset: now.utcOffset,
    );
    if (!mounted) return;
    setState(() {
      _cards = cards;
      _stats = stats;
    });
  }

  Future<void> _rename() async {
    final name = await askName(context, title: 'Rename deck', initial: _name);
    if (name == null) return;
    await renameDeck(user: _user, deck: widget.deck.id, name: name);
    setState(() => _name = name);
  }

  Future<void> _delete() async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Delete $_name?'),
        content: const Text('Its cards keep their reviews.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancel'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Delete'),
          ),
        ],
      ),
    );
    if (sure != true) return;
    await deleteDeck(user: _user, deck: widget.deck.id);
    if (mounted) Navigator.pop(context);
  }

  Future<void> _remove(DeckCard card) async {
    await removeFromDeck(user: _user, deck: widget.deck.id, key: card.key);
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    final cards = _cards;
    final stats = _stats;
    return Scaffold(
      appBar: AppBar(
        leading: const PageBackButton(),
        title: Text(_name),
        actions: [
          if (_own)
            PopupMenuButton<void Function()>(
              // Empty, so Flutter does not add its own.
              tooltip: '',
              icon: Icon(Icons.adaptive.more, semanticLabel: 'Show menu'),
              onSelected: (action) => action(),
              itemBuilder: (context) => [
                PopupMenuItem(value: _rename, child: const Text('Rename')),
                PopupMenuItem(value: _delete, child: const Text('Delete')),
              ],
            ),
          const SettingsButton(),
        ],
      ),
      body: cards == null || stats == null
          ? const SizedBox.expand()
          : ListView(
              padding: pagePadding,
              children: [
                DeckProgress(stats: stats),
                const SizedBox(height: 16),
                if (_own) ...[
                  _AddWords(deck: widget.deck, onAdded: _load),
                  const SizedBox(height: 16),
                  for (final card in cards)
                    _CardLine(card: card, onRemove: () => _remove(card)),
                ] else
                  _CardGrid(cards: cards),
              ],
            ),
    );
  }
}

/// Asks for the name of a deck, and gives it, or `null` if the user cancels.
Future<String?> askName(
  BuildContext context, {
  required String title,
  String initial = '',
}) {
  final text = TextEditingController(text: initial);
  return showDialog<String>(
    context: context,
    builder: (context) {
      void done() {
        final name = text.text.trim();
        if (name.isNotEmpty) Navigator.pop(context, name);
      }

      return AlertDialog(
        title: Text(title),
        content: TextField(
          controller: text,
          autofocus: true,
          onSubmitted: (_) => done(),
          decoration: const InputDecoration(hintText: 'Name'),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('Cancel'),
          ),
          TextButton(onPressed: done, child: const Text('OK')),
        ],
      );
    },
  );
}

/// The cards of a deck as a grid of small squares, in the order of the deck. A square's tooltip
/// gives its card, and a tap opens its word page.
class _CardGrid extends StatelessWidget {
  const _CardGrid({required this.cards});

  final List<DeckCard> cards;

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: 3,
      runSpacing: 3,
      children: [
        for (final card in cards)
          Tooltip(
            message: _name(card),
            waitDuration: const Duration(milliseconds: 200),
            child: GestureDetector(
              onTap: () => openWordPage(Navigator.of(context), card.key.wordId),
              child: SizedBox(
                width: 11,
                height: 11,
                child: ColoredBox(color: progressColor(context, card)),
              ),
            ),
          ),
      ],
    );
  }
}

String _name(DeckCard card) {
  final key = card.key;
  final name = key.spelling == key.reading
      ? key.spelling
      : '${key.spelling}＝${key.reading}';
  final recall = card.retrievability;
  final progress = switch (card.progress) {
    CardProgress.new_ => 'new',
    CardProgress.learning => 'learning',
    CardProgress.young => 'young',
    CardProgress.mature => 'mature',
    CardProgress.known => 'known',
  };
  return [
    name,
    progress,
    if (recall != null) '${(recall * 100).round()}% recall',
  ].join(' · ');
}

/// A card of a deck that the user made: its square, its name and progress, and a button that
/// removes it. A tap opens its word page.
class _CardLine extends StatelessWidget {
  const _CardLine({required this.card, required this.onRemove});

  final DeckCard card;
  final VoidCallback onRemove;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return InkWell(
      onTap: () => openWordPage(Navigator.of(context), card.key.wordId),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(
          children: [
            SizedBox(
              width: 11,
              height: 11,
              child: ColoredBox(color: progressColor(context, card)),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Text(_name(card), style: theme.textTheme.bodyMedium),
            ),
            IconButton(
              tooltip: 'Remove from the deck',
              icon: const Icon(Icons.close, size: 18),
              onPressed: onRemove,
            ),
          ],
        ),
      ),
    );
  }
}

/// A field that searches for words, and their results. A tap on a word lists its cards, each
/// with a button that adds it to the deck.
class _AddWords extends StatefulWidget {
  const _AddWords({required this.deck, required this.onAdded});

  final Deck deck;
  final VoidCallback onAdded;

  @override
  State<_AddWords> createState() => _AddWordsState();
}

class _AddWordsState extends State<_AddWords> {
  late final Dictionary _dictionary = DictionaryScope.of(context);
  late final UserStore _user = UserScope.of(context);
  final TextEditingController _text = TextEditingController();
  List<WordSummary> _results = const [];
  int _search = 0;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  Future<void> _find(String query) async {
    final number = ++_search;
    final found = query.trim().isEmpty
        ? const SearchResults(characters: [], words: [])
        : await api.search(
            dictionary: _dictionary,
            query: query.trim(),
            offset: 0,
            limit: 10,
          );
    if (mounted && number == _search) setState(() => _results = found.words);
  }

  Future<void> _pick(WordSummary word) async {
    final now = studyNow();
    final cards = await wordCards(
      user: _user,
      wordId: word.id,
      time: now.time,
      utcOffset: now.utcOffset,
    );
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (context) =>
          _AddCards(deck: widget.deck, cards: cards, onAdded: widget.onAdded),
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final muted = theme.textTheme.bodySmall?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        TextField(
          controller: _text,
          onChanged: _find,
          decoration: const InputDecoration(
            hintText: 'Search for words to add',
            prefixIcon: Icon(Icons.search),
            border: OutlineInputBorder(borderRadius: BorderRadius.zero),
          ),
        ),
        for (final word in _results)
          InkWell(
            onTap: () => _pick(word),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 6, horizontal: 4),
              child: Row(
                children: [
                  Text(word.headword, style: const TextStyle(fontSize: 16)),
                  if (word.reading != null) ...[
                    const SizedBox(width: 8),
                    Text(word.reading!),
                  ],
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(
                      word.gloss,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: muted,
                    ),
                  ),
                ],
              ),
            ),
          ),
      ],
    );
  }
}

/// The cards of a word, each with a button that adds it to the deck.
class _AddCards extends StatefulWidget {
  const _AddCards({
    required this.deck,
    required this.cards,
    required this.onAdded,
  });

  final Deck deck;
  final List<CardStatus> cards;
  final VoidCallback onAdded;

  @override
  State<_AddCards> createState() => _AddCardsState();
}

class _AddCardsState extends State<_AddCards> {
  late final UserStore _user = UserScope.of(context);
  final Set<int> _added = {};

  Future<void> _add(int index) async {
    await addToDeck(
      user: _user,
      deck: widget.deck.id,
      key: widget.cards[index].key,
    );
    setState(() => _added.add(index));
    widget.onAdded();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text('Add to ${widget.deck.name}'),
      content: SizedBox(
        width: 360,
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final (index, card) in widget.cards.indexed)
              if (card.inDictionary)
                ListTile(
                  dense: true,
                  title: Text(
                    card.key.spelling == card.key.reading
                        ? card.key.spelling
                        : '${card.key.spelling}＝${card.key.reading}',
                    style: const TextStyle(fontSize: 16),
                  ),
                  trailing: _added.contains(index)
                      ? const Text('Added')
                      : TextButton(
                          onPressed: () => _add(index),
                          child: const Text('Add'),
                        ),
                ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Done'),
        ),
      ],
    );
  }
}
