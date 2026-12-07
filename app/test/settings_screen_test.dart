// The OpenRouter key and Explain of the settings with the real store: it needs the Rust library of
// jpdag-ffi, built with `cargo build -p jpdag_ffi`, the content.db of the assets, and the Tatoeba
// bundle. Without them, the test is skipped.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/dictionary.dart';
import 'package:matsutake/src/rust/api.dart';
import 'package:matsutake/src/rust/frb_generated.dart';
import 'package:matsutake/src/settings_screen.dart';
import 'package:matsutake/src/study_screen.dart' show studyNow;
import 'package:matsutake/src/usage_chart.dart';
import 'package:matsutake/src/api_keys.dart';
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
  _bundle,
].where((path) => !File(path).existsSync()).toList();

void main() {
  late Directory temp;
  late Dictionary dictionary;
  late UserStore user;
  late ContentPacks packs;

  setUpAll(() async {
    if (_missing.isNotEmpty) return;
    FlutterSecureStorage.setMockInitialValues({});
    await RustLib.init(externalLibrary: ExternalLibrary.open(_library));
    temp = Directory.systemTemp.createTempSync('matsutake-settings-');
    dictionary = await openDictionary(path: _content);
    final info = await attachBundle(dictionary: dictionary, path: _bundle);
    packs = ContentPacks(dictionary, [(path: _bundle, info: info)]);
    user = await openUser(
      path: '${temp.path}/user.db',
      contentPath: File(_content).absolute.path,
    );
  });

  tearDownAll(() {
    if (_missing.isEmpty) temp.deleteSync(recursive: true);
  });

  /// Lets the calls to the store finish, and draws the frames.
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 5; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
    }
  }

  Future<void> open(WidgetTester tester) async {
    tester.view.physicalSize = const Size(900, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      DictionaryScope(
        dictionary: dictionary,
        packs: packs,
        child: UserScope(
          user: user,
          child: const MaterialApp(
            localizationsDelegates: AppLocalizations.localizationsDelegates,
            supportedLocales: AppLocalizations.supportedLocales,
            home: Scaffold(body: SettingsPanel()),
          ),
        ),
      ),
    );
    await settle(tester);
  }

  testWidgets('the gear opens the settings in a dialog', (tester) async {
    tester.view.physicalSize = const Size(900, 1400);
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
            home: Scaffold(
              appBar: AppBar(actions: const [SettingsButton()]),
              body: const Text('Home'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.byType(SettingsButton));
    await settle(tester);
    expect(find.byType(SettingsPanel), findsOneWidget);
    // The screen under it stays.
    expect(find.text('Home'), findsOneWidget);
    // The dialog is at the centre; a tap at the corner is outside it.
    await tester.tapAt(const Offset(10, 1390));
    await settle(tester);
    expect(find.byType(SettingsPanel), findsNothing);
  }, skip: _missing.isNotEmpty);

  testWidgets('the usage gives what Explain cost, and what was spent in all', (
    tester,
  ) async {
    final now = studyNow();
    await tester.runAsync(
      () => logExplainRequest(
        user: user,
        time: now.time,
        model: 'openai/gpt-6.1-sol',
        cost: 0.02,
        promptTokens: 500,
        completionTokens: 1200,
      ),
    );
    await tester.runAsync(() => ApiKey.openRouter.write('sk-or-test'));
    await open(tester);
    expect(find.byType(UsageChart), findsOneWidget);
    // What the app spent in all is in a box beside the credit.
    expect(find.text('Spent'), findsOneWidget);
    expect(find.text('\$0.020'), findsOneWidget);
    expect(find.text('Explain cost per day'), findsOneWidget);
    await tester.runAsync(() => ApiKey.openRouter.write(''));
  }, skip: _missing.isNotEmpty);

  testWidgets('what each content pack cost is a table', (tester) async {
    final now = studyNow().time;
    await tester.runAsync(
      () => Process.run('sqlite3', [
        '${temp.path}/user.db',
        "INSERT INTO pack_request (requested_at, pack, cost) VALUES ($now, 'gone', 1.25)",
      ]),
    );
    await tester.runAsync(() => ApiKey.openRouter.write('sk-or-test'));
    await open(tester);
    final table = find.byType(Table);
    expect(table, findsOneWidget);
    for (final text in ['Content pack', 'Last built', 'Cost', 'Deleted pack']) {
      expect(
        find.descendant(of: table, matching: find.text(text)),
        findsOneWidget,
      );
    }
    expect(tester.getSize(table).height, greaterThan(40));
    await tester.runAsync(() => ApiKey.openRouter.write(''));
  }, skip: _missing.isNotEmpty);

  testWidgets('adds and removes the OpenRouter key', (tester) async {
    await open(tester);
    Finder button(String text) => find.descendant(
      of: find.widgetWithText(ApiKeyTile, 'OpenRouter'),
      matching: find.widgetWithText(TextButton, text),
    );
    await tester.tap(button('Add'));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.byType(TextField),
      ),
      ' sk-or-test ',
    );
    await tester.tap(find.widgetWithText(TextButton, 'Save'));
    await settle(tester);
    expect(await tester.runAsync(ApiKey.openRouter.read), 'sk-or-test');
    expect(button('Remove'), findsOneWidget);

    await tester.tap(button('Remove'));
    await settle(tester);
    expect(await tester.runAsync(ApiKey.openRouter.read), isNull);
    expect(button('Add'), findsOneWidget);
  }, skip: _missing.isNotEmpty);
}
