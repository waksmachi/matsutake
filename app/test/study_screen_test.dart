// The study screen with the real store: it needs the Rust library of jpdag-ffi, built with
// `cargo build -p jpdag_ffi`, and the content.db of the assets. Without them, the test is
// skipped. The Tatoeba bundle gives the cards their sentences, if it is there.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/dictionary.dart';
import 'package:matsutake/src/heatmap.dart';
import 'package:matsutake/src/study_screen.dart';
import 'package:matsutake/src/rust/api.dart';
import 'package:matsutake/src/rust/frb_generated.dart';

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

  setUpAll(() async {
    if (_missing.isNotEmpty) return;
    await RustLib.init(externalLibrary: ExternalLibrary.open(_library));
    temp = Directory.systemTemp.createTempSync('matsutake-study-');
    dictionary = await openDictionary(path: _content);
    if (File(_bundle).existsSync()) {
      await attachBundle(dictionary: dictionary, path: _bundle);
    }
    user = await openUser(
      path: '${temp.path}/user.db',
      contentPath: File(_content).absolute.path,
    );
  });

  tearDownAll(() {
    if (_missing.isEmpty) temp.deleteSync(recursive: true);
  });

  /// Lets the calls to the store finish, and draws the next frame.
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 5; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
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
          child: const MaterialApp(home: StudyScreen()),
        ),
      ),
    );
    await settle(tester);
    expect(find.text('Jiten dramas 2k'), findsOneWidget);
    expect(find.byType(ReviewHeatmap), findsOneWidget);
    expect(find.textContaining('20 new', findRichText: true), findsOneWidget);

    await tester.tap(find.text('Study'));
    await settle(tester);
    expect(find.text('Show answer  (Space)'), findsOneWidget);
    // は is the most frequent card.
    expect(find.textContaining('は', findRichText: true), findsWidgets);

    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await settle(tester);
    expect(find.text('Good  (2)'), findsOneWidget);
    expect(find.textContaining('Easy · '), findsOneWidget);
    expect(find.text('10m'), findsOneWidget);

    await tester.sendKeyEvent(LogicalKeyboardKey.digit2);
    await settle(tester);
    expect(find.text('Show answer  (Space)'), findsOneWidget);
    expect(find.textContaining('19 new', findRichText: true), findsOneWidget);
    expect(
      find.textContaining('1 learning', findRichText: true),
      findsOneWidget,
    );

    // U undoes the answer, and the first card comes back.
    await tester.sendKeyEvent(LogicalKeyboardKey.keyU);
    await settle(tester);
    expect(find.textContaining('20 new', findRichText: true), findsOneWidget);
  }, skip: _missing.isNotEmpty);
}
