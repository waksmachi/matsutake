// The study screen with the real store: it needs the Rust library of jpdag-ffi, built with
// `cargo build -p jpdag_ffi`, and the content.db of the assets. Without them, the test is
// skipped. The Tatoeba bundle gives the cards their sentences, if it is there, and is the content
// pack of the library.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/dictionary.dart';
import 'package:matsutake/src/heatmap.dart';
import 'package:matsutake/src/search_screen.dart';
import 'package:matsutake/src/study_screen.dart';
import 'package:matsutake/src/word_page.dart' show PageBackButton;
import 'package:matsutake/src/rust/api.dart';
import 'package:matsutake/src/rust/frb_generated.dart';
import 'package:matsutake/src/l10n.dart';

final _library = Platform.isMacOS
    ? '../target/debug/libjpdag_ffi.dylib'
    : Platform.isWindows
    ? '../target/debug/jpdag_ffi.dll'
    : '../target/debug/libjpdag_ffi.so';
const _content = 'assets/content.db';
const _bundle = 'assets/bundles/tatoeba.db';

final _missing = [
  _library,
  _content,
].where((path) => !File(path).existsSync()).toList();

void main() {
  late Directory temp;
  late Dictionary dictionary;
  late UserStore user;
  ContentPacks? packs;

  setUpAll(() async {
    if (_missing.isNotEmpty) return;
    await RustLib.init(externalLibrary: ExternalLibrary.open(_library));
    temp = Directory.systemTemp.createTempSync('matsutake-study-');
    dictionary = await openDictionary(path: _content);
    if (File(_bundle).existsSync()) {
      final info = await attachBundle(dictionary: dictionary, path: _bundle);
      packs = ContentPacks(dictionary, [(path: _bundle, info: info)]);
    }
    user = await openUser(
      path: '${temp.path}/user.db',
      contentPath: File(_content).absolute.path,
    );
  });

  tearDownAll(() {
    if (_missing.isEmpty) temp.deleteSync(recursive: true);
  });

  /// Lets the calls to the store finish, and draws the frames, until `until` finds a widget, or
  /// for half a second with no `until`. A debug build of the library can take a few seconds.
  Future<void> settle(WidgetTester tester, [Finder? until]) async {
    for (var i = 0; i < (until == null ? 5 : 100); i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
      if (until != null && until.evaluate().isNotEmpty) return;
    }
  }

  testWidgets('studies the first cards of the built-in deck', (tester) async {
    tester.view.physicalSize = const Size(900, 1400);
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      DictionaryScope(
        dictionary: dictionary,
        child: UserScope(
          user: user,
          child: MaterialApp(
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            navigatorObservers: [routeObserver],
            home: const Scaffold(body: StudyHome()),
          ),
        ),
      ),
    );
    await settle(tester, find.text('Jiten dramas 2k'));
    expect(find.text('Jiten dramas 2k'), findsOneWidget);
    expect(find.byType(ReviewHeatmap), findsOneWidget);
    expect(find.textContaining('20 new', findRichText: true), findsOneWidget);

    await tester.tap(find.text('Study'));
    await settle(tester, find.text('Show answer  (Space)'));
    expect(find.text('Show answer  (Space)'), findsOneWidget);
    // する is the most frequent card that is not a grammar word, which the settings skip.
    final first = await tester.runAsync(
      () => nextCard(
        user: user,
        dictionary: dictionary,
        time: DateTime.now().millisecondsSinceEpoch ~/ 1000,
        utcOffset: 0,
      ),
    );
    expect(first?.key.spelling, 'する');

    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await settle(tester);
    expect(find.text('Good  (2)'), findsOneWidget);
    expect(find.textContaining('Easy'), findsNothing);
    expect(find.text('10m'), findsOneWidget);

    await tester.sendKeyEvent(LogicalKeyboardKey.digit2);
    await settle(tester, find.textContaining('19 new', findRichText: true));
    expect(find.text('Show answer  (Space)'), findsOneWidget);
    expect(find.textContaining('19 new', findRichText: true), findsOneWidget);
    expect(
      find.textContaining('1 learning', findRichText: true),
      findsOneWidget,
    );

    // Skip marks the card known: it leaves study, and the snack bar says so.
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await settle(tester, find.text('Skip'));
    await tester.ensureVisible(find.text('Skip'));
    await tester.pump();
    await tester.tap(find.text('Skip'));
    await settle(tester, find.textContaining('Marked ', findRichText: true));
    // The snack bar shows in each scaffold: the session's, and the one of the screen under it.
    expect(find.textContaining('Marked ', findRichText: true), findsWidgets);
    // The next card comes.
    await settle(tester, find.text('Show answer  (Space)'));
    await settle(tester);
    await tester.runAsync(() async {
      final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      final cards = await wordCards(
        user: user,
        wordId: 1005340,
        time: now,
        utcOffset: 0,
      );
      // さん is the second card, after する.
      expect(cards.any((c) => c.known), isTrue);
    });

    // U undoes the answer, and the first card comes back.
    await tester.sendKeyEvent(LogicalKeyboardKey.keyU);
    await settle(tester, find.textContaining('20 new', findRichText: true));
    expect(find.textContaining('20 new', findRichText: true), findsOneWidget);

    // Escape leaves the session.
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester, find.text('Jiten dramas 2k'));
    expect(find.text('Show answer  (Space)'), findsNothing);
    expect(find.byType(StudyHome), findsOneWidget);
  }, skip: _missing.isNotEmpty);

  /// Shows the study screen, with the library, in a window of `width` logical pixels.
  Future<void> openWithLibrary(WidgetTester tester, double width) async {
    tester.view.physicalSize = Size(width, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      DictionaryScope(
        dictionary: dictionary,
        packs: packs,
        child: UserScope(
          user: user,
          child: MaterialApp(
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            navigatorObservers: [routeObserver],
            home: const Scaffold(body: StudyHome()),
          ),
        ),
      ),
    );
    await settle(tester, find.text('Jiten dramas 2k'));
  }

  testWidgets(
    'a pack of the library opens to a checkbox that turns it off and on',
    (tester) async {
      await openWithLibrary(tester, 1000);
      expect(find.text('Decks'), findsOneWidget);
      expect(find.text('Library'), findsOneWidget);
      expect(find.text('Jiten dramas 2k'), findsOneWidget);
      // Tatoeba's poster comes with the app.
      await settle(tester);
      final poster = find.descendant(
        of: find.widgetWithText(ListTile, packs!.all.single.info.title),
        matching: find.byType(Image),
      );
      expect(
        (tester.widget<Image>(poster).image as ResizeImage).imageProvider,
        const AssetImage('assets/posters/tatoeba.png'),
      );
      // The row has no switch: the pack's dialog has a checkbox.
      expect(find.byType(Switch), findsNothing);
      await tester.tap(find.text(packs!.all.single.info.title));
      await settle(tester);
      // The row of a pack that is off is greyed out.
      double rowOpacity() => tester
          .widget<Opacity>(
            find
                .ancestor(
                  of: find.widgetWithText(
                    ListTile,
                    packs!.all.single.info.title,
                  ),
                  matching: find.byType(Opacity),
                )
                .first,
          )
          .opacity;
      expect(rowOpacity(), 1);
      final use = find.text('Enabled');
      bool on() => tester.widget<Checkbox>(find.byType(Checkbox)).value!;
      expect(on(), isTrue);

      await tester.tap(use);
      await settle(tester);
      expect(on(), isFalse);
      expect(rowOpacity(), lessThan(1));
      expect(
        await tester.runAsync(() => bundles(dictionary: dictionary)),
        isEmpty,
      );
      expect(settings(user: user).bundlesOff, ['tatoeba']);

      await tester.tap(use);
      await settle(tester);
      expect(on(), isTrue);
      expect(
        await tester.runAsync(() => bundles(dictionary: dictionary)),
        hasLength(1),
      );
      expect(settings(user: user).bundlesOff, isEmpty);
    },
    skip: _missing.isNotEmpty || !File(_bundle).existsSync(),
  );

  testWidgets('the search screen is for study until there is a query', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(900, 1400);
    addTearDown(tester.view.reset);
    final session = SearchSession(dictionary);
    await tester.pumpWidget(
      DictionaryScope(
        dictionary: dictionary,
        child: UserScope(
          user: user,
          child: SearchScope(
            session: session,
            child: const MaterialApp(
              localizationsDelegates: AppLocalizations.localizationsDelegates,
              supportedLocales: AppLocalizations.supportedLocales,
              home: SearchScreen(),
            ),
          ),
        ),
      ),
    );
    await settle(tester, find.byType(ReviewHeatmap));
    expect(find.byType(StudyHome), findsOneWidget);

    await tester.enterText(find.byType(TextField), 'neko');
    await settle(tester, find.text('猫'));
    expect(find.byType(StudyHome), findsNothing);
    expect(find.text('猫'), findsWidgets);

    await tester.enterText(find.byType(TextField), '');
    await settle(tester, find.byType(StudyHome));
    expect(find.byType(StudyHome), findsOneWidget);

    // Escape closes the results.
    await tester.enterText(find.byType(TextField), 'neko');
    await settle(tester, find.text('猫'));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester, find.byType(StudyHome));
    expect(session.text.text, isEmpty);
    expect(find.byType(StudyHome), findsOneWidget);

    // Back from the page of a result, the field is empty and the screen is for study.
    await tester.enterText(find.byType(TextField), 'neko');
    await settle(tester, find.text('猫'));
    await tester.tap(find.text('猫').first);
    await settle(tester, find.byType(PageBackButton));
    await tester.tap(find.byType(PageBackButton));
    await settle(tester, find.byType(StudyHome));
    expect(session.text.text, isEmpty);
    expect(find.byType(StudyHome), findsOneWidget);

    // Escape goes back from the page too.
    await tester.enterText(find.byType(TextField), 'neko');
    await settle(tester, find.text('猫'));
    await tester.tap(find.text('猫').first);
    await settle(tester, find.byType(PageBackButton));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester, find.byType(StudyHome));
    expect(find.byType(PageBackButton), findsNothing);
    expect(session.text.text, isEmpty);
  }, skip: _missing.isNotEmpty);
}
