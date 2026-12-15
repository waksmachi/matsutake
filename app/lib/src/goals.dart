import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:intl/intl.dart' show NumberFormat;

import 'deck_page.dart';
import 'dictionary.dart';
import 'heatmap.dart';
import 'l10n.dart';
import 'library.dart';
import 'pack_dialogs.dart' show PosterImage;
import 'rust/api.dart';
import 'settings_screen.dart';
import 'study_screen.dart' show routeObserver, studyNow;
import 'word_page.dart' show BackOnEscape, PageBackButton;

/// The kinds of goal: each is a kind of deck, and the goals page has a section of each.
enum GoalKind {
  /// The most common words of Japanese: a built-in deck.
  frequency,

  /// The words of a content pack, the most frequent in it first.
  pack,

  /// A deck that the user made or imported.
  deck,
}

GoalKind goalKind(Deck deck) => switch (deck.source) {
  DeckSource.builtin => GoalKind.frequency,
  DeckSource.pack => GoalKind.pack,
  DeckSource.app || DeckSource.import_ || DeckSource.bundle => GoalKind.deck,
};

/// The name of a goal. The frequency deck's is the app's own copy.
String goalName(AppLocalizations l10n, Deck deck) =>
    deck.source == DeckSource.builtin ? l10n.frequencyGoal : deck.name;

IconData _icon(GoalKind kind) => switch (kind) {
  GoalKind.frequency => Icons.bar_chart,
  GoalKind.pack => Icons.movie_outlined,
  GoalKind.deck => Icons.style_outlined,
};

/// The line under the name of a goal: its number of cards. The frequency goal's is its milestone.
String _details(
  AppLocalizations l10n,
  Deck deck,
  FrequencyProgress? frequency,
) => deck.source == DeckSource.builtin && frequency != null
    ? milestoneName(l10n, frequency)
    : l10n.deckCards(deck.size);

/// The decks, the goal first, and the stats of each deck in `statsOf`, or of each deck if it is
/// null. The frequency deck, which has no end, has those of its milestone, which `frequency` gives.
/// The decks of the content packs are made first, or made again if their packs changed.
Future<
  ({List<Deck> decks, Map<int, DeckStats> stats, FrequencyProgress? frequency})
>
loadGoals(
  UserStore user,
  Dictionary dictionary, {
  bool Function(Deck deck)? statsOf,
}) async {
  try {
    await syncPackDecks(user: user, dictionary: dictionary);
  } on Object catch (error) {
    // A pack that cannot be read keeps the deck it had; the other goals still load.
    debugPrint('Cannot make the decks of the content packs: $error');
  }
  final now = studyNow();
  final found = await decks(user: user);
  FrequencyProgress? frequency;
  final stats = <int, DeckStats>{};
  for (final deck in found) {
    if (!(statsOf?.call(deck) ?? true)) continue;
    if (deck.source == DeckSource.builtin) {
      frequency = await frequencyProgress(
        user: user,
        time: now.time,
        utcOffset: now.utcOffset,
      );
      stats[deck.id] = frequency.stats;
    } else {
      stats[deck.id] = await deckStats(
        user: user,
        deck: deck.id,
        time: now.time,
        utcOffset: now.utcOffset,
      );
    }
  }
  return (decks: found, stats: stats, frequency: frequency);
}

/// The milestone of the frequency goal: Top 5,000, or All 160,529.
String milestoneName(AppLocalizations l10n, FrequencyProgress progress) =>
    progress.all
    ? l10n.frequencyAll(progress.top)
    : l10n.frequencyTop(progress.top);

/// The goal box of the study home: the goal, with Change, which opens the goals page, and the bar
/// of its progress, split into its parts, with their legend. It is as wide as the heatmap below
/// it, or as the room there is if that is less.
class GoalBox extends StatelessWidget {
  const GoalBox({
    super.key,
    required this.goal,
    required this.stats,
    required this.onChange,
    this.frequency,
  });

  /// The goal, or null if the user has none.
  final Deck? goal;
  final DeckStats? stats;
  final VoidCallback onChange;

  /// For the frequency goal, its milestone, whose stats are `stats`.
  final FrequencyProgress? frequency;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final l10n = context.l10n;
    final muted = theme.textTheme.bodySmall?.copyWith(
      color: colors.onSurfaceVariant,
    );
    final goal = this.goal;
    final stats = goal == null ? null : this.stats;
    // 4/5 as wide as the heatmap at its widest; on a narrow screen, such as a phone's, as wide
    // as the screen allows, for its legend to fit in one line.
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: heatmapMaxWidth * 4 / 5),
      child: Container(
        width: double.infinity,
        decoration: BoxDecoration(
          border: Border.all(color: colors.outlineVariant),
        ),
        padding: const EdgeInsets.fromLTRB(12, 0, 0, 10),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Expanded(
                  child: Text(
                    l10n.goal,
                    style: theme.textTheme.labelLarge?.copyWith(
                      color: colors.onSurfaceVariant,
                    ),
                  ),
                ),
                TextButton(
                  onPressed: onChange,
                  style: TextButton.styleFrom(
                    visualDensity: VisualDensity.compact,
                  ),
                  child: Text(goal == null ? l10n.chooseGoal : l10n.changeGoal),
                ),
              ],
            ),
            Padding(
              padding: const EdgeInsets.only(right: 12),
              child: goal == null
                  ? Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(l10n.noGoal, style: theme.textTheme.titleMedium),
                        const SizedBox(height: 2),
                        Text(l10n.noGoalHint, style: muted),
                      ],
                    )
                  : Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Row(
                          children: [
                            Icon(
                              _icon(goalKind(goal)),
                              size: 20,
                              color: colors.onSurfaceVariant,
                            ),
                            const SizedBox(width: 8),
                            Flexible(
                              child: Text(
                                goalName(l10n, goal),
                                style: theme.textTheme.titleMedium,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                          ],
                        ),
                        if (frequency case final frequency?
                            when goal.source == DeckSource.builtin) ...[
                          const SizedBox(height: 2),
                          Text(milestoneName(l10n, frequency), style: muted),
                        ],
                        if (stats != null) ...[
                          const SizedBox(height: 8),
                          GoalProgress(stats: stats, open: true),
                        ],
                      ],
                    ),
            ),
          ],
        ),
      ),
    );
  }
}

/// The progress of a goal: a bar of its cards, those the user has seen and those they have not.
/// Open, the part seen splits into mature, young, and learning, in the shades of the
/// heatmap, and a line below gives each colour, its name, and its number of cards.
///
/// A content pack's goal has 2 bars, each with its name before it and the share seen after it:
/// Unique words, of its cards, and Coverage, of the times that their words come in its sentences.
/// The legend is of both.
class GoalProgress extends StatelessWidget {
  const GoalProgress({super.key, required this.stats, this.open = false});

  final DeckStats stats;
  final bool open;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final shades = heatShades(context);
    final l10n = context.l10n;
    final seen = stats.learning + stats.young + stats.mature;
    // Mature first, from the start of the bar, then young and learning: the darkest first.
    final parts = [
      (l10n.progressMature, stats.mature, shades[4]),
      (l10n.progressYoung, stats.young, shades[2]),
      (l10n.progressLearning, stats.learning, shades[1]),
    ];
    final digits = NumberFormat.decimalPattern(l10n.localeName);
    final label = theme.textTheme.bodySmall?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    final figures = theme.textTheme.bodySmall?.copyWith(
      fontFeatures: const [FontFeature.tabularFigures()],
    );
    // A bar of counts by progress, in the order of `parts`, then new.
    Widget bar(List<int> counts, int newCount) {
      final done = counts.fold(0, (a, b) => a + b);
      final segments = [
        if (open)
          for (final (i, count) in counts.indexed) (count, parts[i].$3)
        else
          (done, shades[3]),
        (newCount, shades[0]),
      ];
      return SizedBox(
        height: 6,
        child: ColoredBox(
          color: shades[0],
          // Stretched, as a box with no child has no height of its own.
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final (count, color) in segments)
                if (count > 0)
                  Expanded(
                    flex: count,
                    child: ColoredBox(color: color),
                  ),
            ],
          ),
        ),
      );
    }

    final cards = bar([
      stats.mature,
      stats.young,
      stats.learning,
    ], stats.newCards);
    final occurrences = stats.occurrences;
    final seenOccurrences = occurrences == null
        ? 0
        : occurrences.learning + occurrences.young + occurrences.mature;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (occurrences == null)
          cards
        else
          Table(
            columnWidths: const {
              0: IntrinsicColumnWidth(),
              1: FlexColumnWidth(),
              2: IntrinsicColumnWidth(),
            },
            defaultVerticalAlignment: TableCellVerticalAlignment.middle,
            children: [
              for (final (name, bar, seen, all) in [
                (l10n.uniqueWords, cards, seen, seen + stats.newCards),
                (
                  l10n.coverage,
                  bar([
                    occurrences.mature,
                    occurrences.young,
                    occurrences.learning,
                  ], occurrences.newCards),
                  seenOccurrences,
                  seenOccurrences + occurrences.newCards,
                ),
              ])
                TableRow(
                  children: [
                    Padding(
                      padding: const EdgeInsets.fromLTRB(0, 2, 8, 2),
                      child: Text(name, style: label),
                    ),
                    bar,
                    Padding(
                      padding: const EdgeInsets.fromLTRB(8, 2, 0, 2),
                      child: Text(
                        // Rounded down, so that 100% is all of it.
                        l10n.barPercent(all == 0 ? 0 : seen * 100 ~/ all),
                        style: figures,
                        textAlign: TextAlign.end,
                      ),
                    ),
                  ],
                ),
            ],
          ),
        if (open)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            // In a line under the bar, from one edge of it to the other.
            child: Wrap(
              alignment: WrapAlignment.spaceBetween,
              spacing: 8,
              runSpacing: 6,
              children: [
                for (final (name, count, color) in [
                  ...parts,
                  (l10n.progressNew, stats.newCards, shades[0]),
                ])
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          SizedBox.square(
                            dimension: 8,
                            child: ColoredBox(color: color),
                          ),
                          const SizedBox(width: 5),
                          Text(name, style: label),
                        ],
                      ),
                      Padding(
                        padding: const EdgeInsets.only(left: 13),
                        child: Text(digits.format(count), style: figures),
                      ),
                    ],
                  ),
              ],
            ),
          ),
      ],
    );
  }
}

/// Opens the goals page.
Future<void> openGoalsPage(NavigatorState navigator) => navigator.push(
  MaterialPageRoute<void>(builder: (context) => const GoalsPage()),
);

/// The goals page, in 2 tabs. Goals: the goals, each with Choose, which makes it the goal and goes
/// back to the study home. Library: the content packs, where the user chooses the packs whose
/// sentences the cards use. Only a pack whose sentences are in use can be a goal.
class GoalsPage extends StatefulWidget {
  const GoalsPage({super.key});

  @override
  State<GoalsPage> createState() => _GoalsPageState();
}

class _GoalsPageState extends State<GoalsPage> with RouteAware {
  late final UserStore _user = UserScope.of(context);
  late final Dictionary _dictionary = DictionaryScope.of(context);
  ContentPacks? _packs;

  /// The packs and those whose sentences are in use, as the goals last loaded them. A build's
  /// progress changes the packs too, and needs no load.
  String _packState = '';
  List<Deck>? _decks;
  Map<int, DeckStats> _stats = const {};
  FrequencyProgress? _frequency;

  /// The id of the goal, if the user has one.
  int? _goal;

  /// The page's width at most: the sections stay readable in a wide window.
  static const double _maxWidth = 720;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (ModalRoute.of(context) case final route?) {
      routeObserver.subscribe(this, route);
    }
    final packs = DictionaryScope.packsOf(context);
    if (packs != _packs) {
      _packs?.removeListener(_packsChanged);
      _packs = packs?..addListener(_packsChanged);
      _packState = _stateOf(packs);
    }
  }

  @override
  void dispose() {
    routeObserver.unsubscribe(this);
    _packs?.removeListener(_packsChanged);
    super.dispose();
  }

  /// A deck page can delete its deck, and a pack's dialog can delete the pack.
  @override
  void didPopNext() => _load();

  static String _stateOf(ContentPacks? packs) => [
    for (final pack in packs?.all ?? const <ContentPack>[])
      '${pack.info.id} ${pack.info.version} ${packs!.isOn(pack.info.id)}',
  ].join('\n');

  /// A pack that was built, turned on or off, or deleted changes the goals.
  void _packsChanged() {
    final state = _stateOf(_packs);
    if (state == _packState) return;
    _packState = state;
    _load();
  }

  Future<void> _load() async {
    final data = await loadGoals(_user, _dictionary);
    if (!mounted) return;
    setState(() {
      _decks = data.decks;
      _stats = data.stats;
      _frequency = data.frequency;
      _goal = data.decks.where((deck) => deck.isGoal).firstOrNull?.id;
    });
  }

  /// Makes `deck` the goal, and goes back to the study home.
  /// Makes `deck` the goal, or with null leaves the user with none, and goes back to the study
  /// home.
  Future<void> _choose(Deck? deck) async {
    final navigator = Navigator.of(context);
    await setGoal(user: _user, deck: deck?.id);
    navigator.pop();
  }

  /// Opens the page of a deck the user made. The other goals open nothing: a pack opens in the
  /// Library.
  VoidCallback? _opener(Deck deck) => switch (goalKind(deck)) {
    GoalKind.deck => () => openDeckPage(Navigator.of(context), deck),
    GoalKind.frequency || GoalKind.pack => null,
  };

  /// Makes a deck, and opens it to add words. It is not the goal until the user chooses it.
  Future<void> _create() async {
    final name = await askName(context, title: context.l10n.newDeck);
    if (name == null) return;
    final id = await createDeck(user: _user, name: name);
    await _load();
    final deck = _decks?.where((d) => d.id == id).firstOrNull;
    if (deck != null && mounted) {
      await openDeckPage(Navigator.of(context), deck);
    }
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final decks = _decks;
    final packs = _packs;
    final goals = decks == null
        ? const SizedBox.expand()
        : LayoutBuilder(
            builder: (context, constraints) => CustomScrollView(
              slivers: [
                for (final sliver in _slivers(context, decks))
                  SliverPadding(
                    padding: EdgeInsets.symmetric(
                      horizontal: math.max(
                        16,
                        (constraints.maxWidth - _maxWidth) / 2,
                      ),
                    ),
                    sliver: sliver,
                  ),
                const SliverToBoxAdapter(child: SizedBox(height: 24)),
              ],
            ),
          );
    if (packs == null) {
      return BackOnEscape(
        child: Scaffold(
          appBar: AppBar(
            leading: const PageBackButton(),
            title: Text(l10n.goals),
            actions: const [SettingsButton()],
          ),
          body: goals,
        ),
      );
    }
    // The tabs are the title: Goals, then Library.
    return BackOnEscape(
      child: DefaultTabController(
        length: 2,
        child: Scaffold(
          appBar: AppBar(
            leading: const PageBackButton(),
            title: TabBar(
              isScrollable: true,
              tabAlignment: TabAlignment.start,
              dividerHeight: 0,
              tabs: [
                Tab(text: l10n.goals),
                Tab(text: l10n.library),
              ],
            ),
            actions: const [SettingsButton()],
          ),
          body: TabBarView(
            children: [
              goals,
              // The cards of the packs line up with those of the goals.
              LayoutBuilder(
                builder: (context, constraints) => Padding(
                  padding: EdgeInsets.symmetric(
                    horizontal: math.max(
                      16,
                      (constraints.maxWidth - _maxWidth) / 2,
                    ),
                  ),
                  child: Library(packs: packs),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  List<Widget> _slivers(BuildContext context, List<Deck> decks) {
    final l10n = context.l10n;
    final packs = _packs;
    // Only a pack whose sentences are in use can be a goal. Without the packs (in a test), each
    // pack's deck can.
    final inUse = packs == null
        ? null
        : {
            for (final pack in packs.all)
              if (packs.isOn(pack.info.id)) pack.info.id,
          };
    // The packs that could be goals once their sentences are in use. A core pack, such as
    // Tatoeba, never can.
    final unused = packs == null
        ? 0
        : packs.all
              .where(
                (pack) => !packs.isOn(pack.info.id) && pack.info.supplementary,
              )
              .length;
    List<Deck> of(GoalKind kind) => [
      for (final deck in decks)
        if (goalKind(deck) == kind &&
            (kind != GoalKind.pack ||
                inUse == null ||
                inUse.contains(deck.sourceId)))
          deck,
    ];
    Widget tile(Deck deck) => _GoalTile(
      key: ValueKey(deck.id),
      deck: deck,
      stats: _stats[deck.id],
      frequency: _frequency,
      chosen: _goal == deck.id,
      packs: packs,
      onChoose: () => _choose(deck),
      onUnset: () => _choose(null),
      onOpen: _opener(deck),
    );
    SliverToBoxAdapter section(String title) =>
        SliverToBoxAdapter(child: _SectionTitle(title));
    SliverList list(List<Widget> children) =>
        SliverList.list(children: children);

    final packGoals = of(GoalKind.pack);
    return [
      const SliverToBoxAdapter(child: SizedBox(height: 12)),
      list([for (final deck in of(GoalKind.frequency)) tile(deck)]),
      section(l10n.goalsPacks),
      if (packGoals.isEmpty && unused == 0)
        SliverToBoxAdapter(child: _Empty(l10n.goalsNoPacks))
      else
        list([
          for (final deck in packGoals) tile(deck),
          if (unused > 0) _Empty(l10n.packsNotInUse(unused)),
        ]),
      section(l10n.decks),
      list([
        for (final deck in of(GoalKind.deck)) tile(deck),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: _create,
            icon: const Icon(Icons.add, size: 18),
            label: Text(l10n.newDeck),
          ),
        ),
      ]),
    ];
  }
}

/// The title of a section of the goals page.
class _SectionTitle extends StatelessWidget {
  const _SectionTitle(this.title);

  final String title;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: 24, bottom: 8),
    child: Text(title, style: Theme.of(context).textTheme.titleSmall),
  );
}

/// What a section shows when it has no goal.
class _Empty extends StatelessWidget {
  const _Empty(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Text(
        text,
        style: theme.textTheme.bodyMedium?.copyWith(
          color: theme.colorScheme.onSurfaceVariant,
        ),
      ),
    );
  }
}

/// A goal: a rectangle with a muted border, its name, its number of cards or, for the frequency
/// goal, its milestone, and its progress. Choose makes it the goal; the goal has Current goal in
/// its place. A deck the user made also opens to its page; the other goals have no other action.
class _GoalTile extends StatelessWidget {
  const _GoalTile({
    super.key,
    required this.deck,
    required this.stats,
    required this.frequency,
    required this.chosen,
    required this.packs,
    required this.onChoose,
    required this.onUnset,
    required this.onOpen,
  });

  final Deck deck;
  final DeckStats? stats;

  /// The milestone of the frequency goal.
  final FrequencyProgress? frequency;

  /// Whether it is the goal.
  final bool chosen;

  /// The content packs, for the poster of a pack's goal.
  final ContentPacks? packs;
  final VoidCallback onChoose;

  /// Leaves the user with no goal, on the goal's card.
  final VoidCallback onUnset;

  /// Opens its details, if it has any.
  final VoidCallback? onOpen;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final l10n = context.l10n;
    final packs = this.packs;
    final pack = deck.source == DeckSource.pack ? deck.sourceId : null;
    final mutedSmall = theme.textTheme.bodySmall?.copyWith(
      color: colors.onSurfaceVariant,
    );
    final stats = this.stats;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Material(
        color: colors.surface,
        shape: Border.all(color: colors.outlineVariant),
        child: InkWell(
          onTap: onOpen,
          child: Padding(
            padding: const EdgeInsets.all(12),
            // As tall as its tallest part, so Choose can sit at the bottom.
            child: IntrinsicHeight(
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (pack != null && packs != null) ...[
                    Center(
                      child: PosterImage(packs: packs, id: pack),
                    ),
                    const SizedBox(width: 12),
                  ],
                  Expanded(
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Text(
                          goalName(l10n, deck),
                          style: theme.textTheme.titleMedium,
                        ),
                        if (stats != null) ...[
                          Text(
                            _details(l10n, deck, frequency),
                            style: mutedSmall,
                          ),
                          const SizedBox(height: 6),
                          GoalProgress(stats: stats),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(width: 12),
                  // At the bottom right of the card, with no margin of its own, so its edges are
                  // the card's padding away from the card's.
                  Align(
                    alignment: Alignment.bottomCenter,
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (chosen) ...[
                          Text(l10n.currentGoal, style: mutedSmall),
                          const SizedBox(height: 6),
                        ],
                        OutlinedButton(
                          onPressed: chosen ? onUnset : onChoose,
                          style: OutlinedButton.styleFrom(
                            visualDensity: VisualDensity.compact,
                            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                          ),
                          child: Text(
                            chosen ? l10n.unsetGoal : l10n.chooseGoal,
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
