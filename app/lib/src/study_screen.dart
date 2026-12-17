import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:intl/intl.dart' show NumberFormat;

import 'l10n.dart';
import 'dictionary.dart';
import 'goals.dart';
import 'heatmap.dart';
import 'pitch.dart';
import 'rust/api.dart';
import 'explain.dart';
import 'settings_screen.dart';
import 'word_page.dart';

/// The observer of the app's routes, which tells [StudyHome] when the user comes back to it.
final RouteObserver<ModalRoute<void>> routeObserver = RouteObserver();

/// Opens a session of the cards of the day, on a screen of its own.
Future<void> openStudySession(NavigatorState navigator) => navigator.push(
  MaterialPageRoute<void>(
    // The session takes the focus, for its keys.
    builder: (context) => BackOnEscape(
      autofocus: false,
      child: Scaffold(
        appBar: AppBar(
          title: Text(context.l10n.study),
          leading: const PageBackButton(),
          actions: const [SettingsButton()],
        ),
        body: const _Session(),
      ),
    ),
  ),
);

/// The time now, as the store reads it: unix time in seconds, and the offset of the time zone.
({int time, int utcOffset}) studyNow() {
  final now = DateTime.now();
  return (
    time: now.millisecondsSinceEpoch ~/ 1000,
    utcOffset: now.timeZoneOffset.inSeconds,
  );
}

/// What the search screen shows with no query, centred: the cards left today and Study, which
/// opens a session, the goal box, which says what new cards come from, and the heatmap of the
/// reviews. The
/// content packs are in the library, a tab of the goals page.
///
/// It loads again each time the user comes back to it, as a session, a page, or the goals page may
/// change it.
class StudyHome extends StatefulWidget {
  const StudyHome({super.key});

  @override
  State<StudyHome> createState() => _StudyHomeState();
}

class _StudyHomeState extends State<StudyHome> with RouteAware {
  late final UserStore _user = UserScope.of(context);
  late final Dictionary _dictionary = DictionaryScope.of(context);
  QueueCounts? _counts;
  ReviewDays? _days;

  /// The goal, if the user has one. It loads with the counts.
  Deck? _goal;
  FrequencyProgress? _frequency;
  Map<int, DeckStats> _stats = const {};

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
  }

  @override
  void dispose() {
    routeObserver.unsubscribe(this);
    super.dispose();
  }

  @override
  void didPopNext() => _load();

  /// Loads the goals and the counts. The decks of the content packs are made first, as a pack
  /// that changed changes the cards of its goal, and so the new cards of the day.
  Future<void> _load() async {
    final goals = await loadGoals(
      _user,
      _dictionary,
      statsOf: (deck) => deck.isGoal,
    );
    final now = studyNow();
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
    if (!mounted) return;
    setState(() {
      _goal = goals.decks.where((deck) => deck.isGoal).firstOrNull;
      _frequency = goals.frequency;
      _stats = goals.stats;
      _counts = counts;
      _days = days;
    });
  }

  @override
  Widget build(BuildContext context) {
    final goal = _goal;
    final counts = _counts;
    final days = _days;
    if (counts == null || days == null) {
      return const SizedBox.expand();
    }
    final total = counts.learning + counts.review + counts.newCards;
    const padding = EdgeInsets.fromLTRB(16, 20, 16, 16);
    // Centred in the height below the search field; a window too short for it scrolls.
    return LayoutBuilder(
      builder: (context, constraints) => SingleChildScrollView(
        padding: padding,
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minWidth: math.max(0, constraints.maxWidth - padding.horizontal),
            minHeight: math.max(0, constraints.maxHeight - padding.vertical),
          ),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              _CountsText(counts: counts),
              const SizedBox(height: 14),
              const _Rule(),
              const SizedBox(height: 14),
              FilledButton(
                onPressed: total == 0
                    ? null
                    : () => openStudySession(Navigator.of(context)),
                child: Text(context.l10n.study),
              ),
              const SizedBox(height: 24),
              GoalBox(
                goal: goal,
                stats: goal == null ? null : _stats[goal.id],
                frequency: _frequency,
                onChange: () => openGoalsPage(Navigator.of(context)),
              ),
              const SizedBox(height: 20),
              ReviewHeatmap(days: days),
            ],
          ),
        ),
      ),
    );
  }
}

/// The rule between the counts and Study: two hairlines that fade out toward their ends, and
/// a small diamond of their colour between them.
class _Rule extends StatelessWidget {
  const _Rule();

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    Widget line(Alignment from) => Expanded(
      child: Container(
        height: 1,
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: from,
            end: -from,
            colors: [
              colors.outlineVariant.withValues(alpha: 0),
              colors.outlineVariant,
            ],
          ),
        ),
      ),
    );
    return SizedBox(
      width: 200,
      child: Row(
        children: [
          line(Alignment.centerLeft),
          const SizedBox(width: 8),
          Transform.rotate(
            angle: math.pi / 4,
            child: SizedBox.square(
              dimension: 5,
              child: ColoredBox(color: colors.outlineVariant),
            ),
          ),
          const SizedBox(width: 8),
          line(Alignment.centerRight),
        ],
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
    final bold = TextStyle(
      color: theme.colorScheme.onSurface,
      fontWeight: FontWeight.w700,
    );
    final l10n = context.l10n;
    final digits = NumberFormat.decimalPattern(l10n.localeName);
    // The number of each count is bold, wherever the copy puts it.
    InlineSpan count(int value, String Function(int count) text) {
      final line = text(value);
      final number = digits.format(value);
      final at = line.indexOf(number);
      if (at < 0) return TextSpan(text: line);
      return TextSpan(
        children: [
          TextSpan(text: line.substring(0, at)),
          TextSpan(text: number, style: bold),
          TextSpan(text: line.substring(at + number.length)),
        ],
      );
    }

    return Text.rich(
      TextSpan(
        style: label,
        children: [
          count(counts.newCards, l10n.countNew),
          const TextSpan(text: '     '),
          count(counts.learning, l10n.countLearning),
          const TextSpan(text: '     '),
          count(counts.review, l10n.countToReview),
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
  final GlobalKey<ScaffoldMessengerState> _messenger = GlobalKey();
  final Stopwatch _shown = Stopwatch();

  ReviewCard? _card;
  bool _loading = true;
  bool _revealed = false;

  /// Explain never takes the focus, which the keys of the session need.
  final FocusNode _explainFocus = FocusNode(canRequestFocus: false);
  bool _explaining = false;
  ExplainAnswer? _explanation;
  Object? _explainError;

  /// The conversation of Explain on this card: its prompt, the model's explanation, then each
  /// follow-up question and its answer.
  List<ExplainMessage> _conversation = const [];

  final TextEditingController _question = TextEditingController();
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
    _explainFocus.dispose();
    _question.dispose();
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
        _explaining = false;
        _explanation = null;
        _explainError = null;
        _conversation = const [];
      });
      _question.clear();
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

  /// Asks the model of Explain for the sense of the card's word in its sentence, and for an
  /// explanation of it.
  Future<void> _explain() async {
    final card = _card;
    final word = card?.word;
    final sentence = card?.sentence;
    if (card == null || word == null || sentence == null) return;
    setState(() {
      _explaining = true;
      _explainError = null;
    });
    try {
      final now = studyNow();
      final cards = await wordCards(
        user: _user,
        wordId: card.key.wordId,
        time: now.time,
        utcOffset: now.utcOffset,
      );
      final reviews =
          cards.where((c) => c.key == card.key).firstOrNull?.reviews ??
          const <ReviewEntry>[];
      final prompt = (
        role: 'user',
        content: explainPrompt(
          sentence: sentence,
          key: card.key,
          senses: word.senses,
          ratings: [for (final review in reviews) review.rating],
        ),
      );
      final reply = await askModel(
        [prompt],
        explainSettings(settings(user: _user)),
        user: _user,
      );
      if (mounted && identical(card, _card)) {
        setState(() {
          _explanation = parseExplainAnswer(reply);
          _conversation = [prompt, (role: 'assistant', content: reply)];
        });
      }
    } on Object catch (error) {
      if (mounted && identical(card, _card)) {
        setState(() => _explainError = error);
      }
    } finally {
      if (mounted && identical(card, _card)) {
        setState(() => _explaining = false);
      }
    }
  }

  /// Asks the model the follow-up question in the field, in the conversation of the explanation.
  Future<void> _askFollowUp() async {
    final card = _card;
    final text = _question.text.trim();
    if (card == null || text.isEmpty || _explaining || _conversation.isEmpty) {
      return;
    }
    final question = (role: 'user', content: text);
    setState(() {
      _explaining = true;
      _explainError = null;
    });
    try {
      final reply = await askModel(
        [..._conversation, question],
        explainSettings(settings(user: _user)),
        user: _user,
      );
      if (mounted && identical(card, _card)) {
        setState(() {
          _conversation = [
            ..._conversation,
            question,
            (role: 'assistant', content: reply),
          ];
        });
        _question.clear();
      }
    } on Object catch (error) {
      if (mounted && identical(card, _card)) {
        setState(() => _explainError = error);
      }
    } finally {
      if (mounted && identical(card, _card)) {
        setState(() => _explaining = false);
      }
    }
  }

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
        // The Undo of a card before is gone with it, so the snack bars do not queue.
        _messenger.currentState!
          ..hideCurrentSnackBar()
          ..showSnackBar(
            SnackBar(
              content: Text(context.l10n.markedKnown(name)),
              // A snack bar with an action stays until it is closed, unless it does not persist.
              persist: false,
              action: SnackBarAction(
                label: context.l10n.undo,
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

  /// Asks for a comment on the issue, such as a misparse or a grammar word, then flags the card's
  /// sentence, so that the card comes again with another, and prints the flag.
  Future<void> _flag() async {
    final card = _card;
    final sentence = card?.sentence;
    if (card == null || sentence == null || _busy) return;
    final comment = await showDialog<String>(
      context: context,
      builder: (context) => _FlagDialog(sentence: sentence),
    );
    if (comment == null) {
      _focus.requestFocus();
      return;
    }
    _busy = true;
    try {
      final key = card.key;
      await flagSentence(
        user: _user,
        key: key,
        bundle: sentence.bundle,
        sentenceId: sentence.id,
        comment: comment.isEmpty ? null : comment,
      );
      debugPrint(
        'FLAG: ${sentence.bundle} ${sentence.id} '
        '(${key.wordId}, "${key.spelling}") ${sentence.text}'
        '${comment.isEmpty ? '' : ' # $comment'}',
      );
      if (mounted) {
        _messenger.currentState!
          ..hideCurrentSnackBar()
          ..showSnackBar(
            SnackBar(
              content: Text(context.l10n.flaggedSentence(key.spelling)),
              persist: false,
              action: SnackBarAction(
                label: context.l10n.undo,
                onPressed: () async {
                  await unflagSentence(
                    user: _user,
                    key: key,
                    bundle: sentence.bundle,
                    sentenceId: sentence.id,
                  );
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
    // The keys typed in a field, such as the follow-up question, are the field's.
    if (event is KeyUpEvent || !node.hasPrimaryFocus) {
      return KeyEventResult.ignored;
    }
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
    if (error != null) {
      return Center(child: Text(errorText(context.l10n, error)));
    }
    if (_loading) return const SizedBox.expand();
    final card = _card;
    final theme = Theme.of(context);
    return Focus(
      focusNode: _focus,
      autofocus: true,
      onKeyEvent: _onKey,
      // A messenger and a scaffold of the session's own, so that a snack bar stands above the
      // answers, the scaffold's bottom bar, and covers no button.
      child: ScaffoldMessenger(
        key: _messenger,
        child: Scaffold(
          bottomNavigationBar: card == null
              ? null
              : Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    const Divider(height: 1),
                    Padding(
                      padding: const EdgeInsets.all(12),
                      child: _revealed
                          ? _Answers(
                              card: card,
                              onAnswer: _answer,
                              onMarkKnown: _markKnown,
                              onFlag: _flag,
                            )
                          : Center(
                              child: FilledButton.tonal(
                                onPressed: _reveal,
                                child: Text(
                                  context.l10n.withShortcut(
                                    context.l10n.showAnswer,
                                    context.l10n.spaceKey,
                                  ),
                                ),
                              ),
                            ),
                    ),
                  ],
                ),
          body: card == null
              ? Center(
                  child: Text(
                    context.l10n.noMoreCards,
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
                            if (_revealed && card.sentence != null) ...[
                              _Annotated(
                                sentence: card.sentence!,
                                explain: _ExplainButton(
                                  focusNode: _explainFocus,
                                  explaining:
                                      _explaining && _explanation == null,
                                  onPressed:
                                      card.word == null || _explanation != null
                                      ? null
                                      : _explain,
                                ),
                              ),
                              if (_explanation case final explanation?)
                                _Conversation(
                                  explanation: explanation.explanation,
                                  followUps: [
                                    for (
                                      var i = 2;
                                      i + 1 < _conversation.length;
                                      i += 2
                                    )
                                      (
                                        question: _conversation[i].content,
                                        answer: _conversation[i + 1].content,
                                      ),
                                  ],
                                  question: _question,
                                  asking: _explaining,
                                  onAsk: _askFollowUp,
                                  onDone: _focus.requestFocus,
                                ),
                              if (_explainError case final error?)
                                Padding(
                                  padding: const EdgeInsets.only(top: 8),
                                  child: Text(
                                    errorText(context.l10n, error),
                                    style: theme.textTheme.bodyMedium?.copyWith(
                                      color: theme.colorScheme.error,
                                    ),
                                  ),
                                ),
                            ] else
                              _Front(card: card),
                            if (_revealed) ...[
                              const Divider(height: 32),
                              _Back(card: card, explanation: _explanation),
                            ],
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
        ),
      ),
    );
  }
}

/// The front of a card: a sentence with the spelling of the card in the accent colour, and
/// furigana over its proper names alone. It stands where the back puts the sentence, as the same
/// view draws both. A card with no sentence shows its spelling alone.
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
    return _Annotated(
      sentence: sentence,
      front: true,
      // The back has Explain here; the front keeps its place, so the sentence stays put.
      explain: const Visibility.maintain(
        visible: false,
        child: _ExplainButton(explaining: false, onPressed: null),
      ),
    );
  }
}

class _Annotated extends StatelessWidget {
  const _Annotated({
    required this.sentence,
    required this.explain,
    this.front = false,
  });

  final Sentence sentence;

  /// Whether the sentence is the front's: furigana over its names alone.
  final bool front;

  /// Explain, at the right of the sentence.
  final Widget explain;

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
      child: _WithExplain(
        explain: explain,
        child: SentenceView(sentence: sentence, fontSize: size, front: front),
      ),
    );
  }
}

/// A sentence with Explain at its right.
class _WithExplain extends StatelessWidget {
  const _WithExplain({required this.child, required this.explain});

  final Widget child;
  final Widget explain;

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Expanded(child: child),
      explain,
    ],
  );
}

/// Explain: asks a model for the sense of the card's word in its sentence, and an explanation of
/// it. Its width stays the same while it waits.
class _ExplainButton extends StatelessWidget {
  const _ExplainButton({
    required this.explaining,
    required this.onPressed,
    this.focusNode,
  });

  final bool explaining;
  final VoidCallback? onPressed;
  final FocusNode? focusNode;

  @override
  Widget build(BuildContext context) => TextButton.icon(
    focusNode: focusNode,
    onPressed: explaining ? null : onPressed,
    icon: explaining
        ? const SizedBox.square(
            dimension: 18,
            child: Padding(
              padding: EdgeInsets.all(1),
              child: CircularProgressIndicator(strokeWidth: 2),
            ),
          )
        : const Icon(Icons.lightbulb_outline, size: 18),
    label: Text(context.l10n.explain),
  );
}

/// The conversation of Explain, under the sentence: the explanation, each follow-up question
/// and its answer, and the field of the next question.
class _Conversation extends StatelessWidget {
  const _Conversation({
    required this.explanation,
    required this.followUps,
    required this.question,
    required this.asking,
    required this.onAsk,
    required this.onDone,
  });

  final String explanation;

  /// The follow-up questions and their answers, in turn.
  final List<({String question, String answer})> followUps;
  final TextEditingController question;

  /// Whether a question waits for its answer.
  final bool asking;
  final VoidCallback onAsk;

  /// Gives the keys back to the session, on Escape or a tap outside the field.
  final VoidCallback onDone;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final questionStyle = theme.textTheme.bodyLarge?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
      fontStyle: FontStyle.italic,
    );
    return Container(
      padding: const EdgeInsets.only(left: 12),
      decoration: BoxDecoration(
        border: Border(
          left: BorderSide(color: theme.colorScheme.primary, width: 2),
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectableText(explanation, style: theme.textTheme.bodyLarge),
          for (final turn in followUps) ...[
            const SizedBox(height: 12),
            SelectableText(turn.question, style: questionStyle),
            const SizedBox(height: 4),
            SelectableText(turn.answer, style: theme.textTheme.bodyLarge),
          ],
          const SizedBox(height: 8),
          CallbackShortcuts(
            bindings: {
              const SingleActivator(LogicalKeyboardKey.escape): onDone,
            },
            child: TextField(
              controller: question,
              onTapOutside: (_) => onDone(),
              minLines: 1,
              maxLines: 4,
              textInputAction: TextInputAction.send,
              onSubmitted: (_) => onAsk(),
              decoration: InputDecoration(
                hintText: context.l10n.askFollowUp,
                isDense: true,
                suffixIcon: asking
                    ? const Padding(
                        padding: EdgeInsets.all(12),
                        child: SizedBox.square(
                          dimension: 18,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        ),
                      )
                    : IconButton(
                        icon: Icon(
                          Icons.send,
                          size: 18,
                          semanticLabel: context.l10n.ask,
                        ),
                        onPressed: onAsk,
                      ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// The back of a card: the spelling with the reading and its pitch accent, then each sense of
/// the entry, the one that Explain chose tinted, and a link to its word page.
class _Back extends StatelessWidget {
  const _Back({required this.card, this.explanation});

  final ReviewCard card;

  /// The explanation of the word in its sentence, if Explain gave one.
  final ExplainAnswer? explanation;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final word = card.word;
    final sense = explanation?.sense;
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
          Text(context.l10n.cardMissing, style: theme.textTheme.bodyMedium)
        else ...[
          SenseList(
            senses: word.senses,
            highlight: sense == null ? null : sense - 1,
          ),
          Align(
            alignment: Alignment.centerLeft,
            child: TextButton.icon(
              onPressed: () => openWordPage(Navigator.of(context), word.id),
              iconAlignment: IconAlignment.end,
              icon: const Icon(Icons.arrow_forward, size: 18),
              label: Text(context.l10n.wordPage),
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
/// if the dictionary still has it. Flag beside it flags the card's sentence with a comment on the
/// issue.
class _Answers extends StatelessWidget {
  const _Answers({
    required this.card,
    required this.onAnswer,
    required this.onMarkKnown,
    required this.onFlag,
  });

  final ReviewCard card;
  final void Function(int rating) onAnswer;

  /// Marks the card known: it leaves study.
  final VoidCallback onMarkKnown;

  /// Flags the card's sentence: the card comes again with another.
  final VoidCallback onFlag;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final l10n = context.l10n;
    Widget button(String label, int key, int rating, int seconds) => Expanded(
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 4),
        child: OutlinedButton(
          onPressed: () => onAnswer(rating),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Column(
              children: [
                Text(interval(l10n, seconds)),
                Text(l10n.withShortcut(label, '$key')),
              ],
            ),
          ),
        ),
      ),
    );
    Widget link(String label, VoidCallback onPressed) => TextButton(
      onPressed: onPressed,
      style: TextButton.styleFrom(
        foregroundColor: theme.colorScheme.onSurfaceVariant,
        textStyle: theme.textTheme.bodySmall,
        visualDensity: VisualDensity.compact,
      ),
      child: Text(label),
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Row(
          children: [
            button(l10n.again, 1, _again, card.intervals.again),
            button(l10n.good, 2, _good, card.intervals.good),
          ],
        ),
        if (card.word != null) ...[
          const SizedBox(height: 4),
          // A narrow screen puts the links on 2 lines.
          Wrap(
            alignment: WrapAlignment.center,
            children: [
              link(l10n.skip, onMarkKnown),
              if (card.sentence != null) link(l10n.flag, onFlag),
            ],
          ),
        ],
      ],
    );
  }
}

/// The sentence that Flag flags, and a field for the issue with it. It gives the comment, empty for
/// none, or `null` if cancelled.
class _FlagDialog extends StatefulWidget {
  const _FlagDialog({required this.sentence});

  final Sentence sentence;

  @override
  State<_FlagDialog> createState() => _FlagDialogState();
}

class _FlagDialogState extends State<_FlagDialog> {
  final TextEditingController _comment = TextEditingController();

  @override
  void dispose() {
    _comment.dispose();
    super.dispose();
  }

  void _flag() => Navigator.pop(context, _comment.text.trim());

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return AlertDialog(
      title: Text(l10n.flag),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(widget.sentence.text),
          const SizedBox(height: 12),
          TextField(
            controller: _comment,
            autofocus: true,
            decoration: InputDecoration(hintText: l10n.flagComment),
            onSubmitted: (_) => _flag(),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(l10n.cancel),
        ),
        FilledButton(onPressed: _flag, child: Text(l10n.flag)),
      ],
    );
  }
}

/// A delay in a few characters: 10m, 3h, 4d, 2.5mo, or 1.2y.
String interval(AppLocalizations l10n, int seconds) {
  const minute = 60, hour = 3600, day = 86400;
  if (seconds < hour) {
    return l10n.intervalMinutes((seconds / minute).round().clamp(1, 59));
  }
  if (seconds < day) return l10n.intervalHours((seconds / hour).round());
  final days = seconds / day;
  if (days < 30) return l10n.intervalDays(days.round());
  if (days < 365) return l10n.intervalMonths((days / 30).toStringAsFixed(1));
  return l10n.intervalYears((days / 365).toStringAsFixed(1));
}
