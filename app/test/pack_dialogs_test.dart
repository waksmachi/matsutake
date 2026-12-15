// The content packs that the app makes, with the real library of jpdag-ffi, built with
// `cargo build -p jpdag_ffi`, and the content.db of the assets. Without them, the tests are skipped.
// No test asks a model anything: the dictionary in the folder of dictionaries is none, so a build
// stops before its first request.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/api_keys.dart';
import 'package:matsutake/src/dictionary.dart' show UserScope;
import 'package:matsutake/src/pack_dialogs.dart';
import 'package:matsutake/src/packs.dart';
import 'package:matsutake/src/rust/api.dart';
import 'package:matsutake/src/rust/frb_generated.dart';
import 'package:matsutake/src/l10n.dart';

final _library = Platform.isMacOS
    ? '../target/debug/libjpdag_ffi.dylib'
    : Platform.isWindows
    ? '../target/debug/jpdag_ffi.dll'
    : '../target/debug/libjpdag_ffi.so';
const _content = 'assets/content.db';

final _missing = [
  _library,
  _content,
].where((path) => !File(path).existsSync()).toList();

String _srt(String text) => '1\n00:00:01,000 --> 00:00:02,000\n$text\n';

PickedFile _file(String name, String text) => (
  name: name,
  path: null,
  read: () async => Uint8List.fromList(utf8.encode(text)),
);

void main() {
  late Directory temp;
  late ContentPacks packs;

  setUpAll(() async {
    if (_missing.isNotEmpty) return;
    await RustLib.init(externalLibrary: ExternalLibrary.open(_library));
  });

  setUp(() async {
    if (_missing.isNotEmpty) return;
    FlutterSecureStorage.setMockInitialValues({
      'openrouter_api_key': 'sk-or-test',
    });
    temp = Directory.systemTemp.createTempSync('matsutake-packs-');
    final data = Directory('${temp.path}/data')..createSync();
    File('${data.path}/system_full.dic').writeAsStringSync('no dictionary');
    packs = ContentPacks(
      await openDictionary(path: _content),
      [],
      folders: (
        packs: '${temp.path}/packs',
        bundles: '${temp.path}/bundles',
        contentDb: File(_content).absolute.path,
        data: data.path,
      ),
    );
    packs.user = await openUser(
      path: '${temp.path}/user.db',
      contentPath: File(_content).absolute.path,
    );
    await packs.load();
  });

  tearDown(() {
    if (_missing.isEmpty) temp.deleteSync(recursive: true);
  });

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 20; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 300));
    }
  }

  Future<void> show(WidgetTester tester, Widget child) async {
    tester.view.physicalSize = const Size(800, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final navigator = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        key: UniqueKey(),
        navigatorKey: navigator,
        home: const Scaffold(),
      ),
    );
    showDialog<void>(
      context: navigator.currentContext!,
      builder: (_) => Dialog(child: child),
    );
    await settle(tester);
  }

  /// Does the files of a pack as a build would: each has the sentence of its number.
  Future<void> finish(String id) async {
    final folder = Directory('${temp.path}/packs/$id');
    final file = File('${folder.path}/pack.json');
    final json = jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
    Directory('${folder.path}/finished').createSync();
    for (final f in (json['files']! as List).cast<Map<String, Object?>>()) {
      final n = f['n']! as int;
      f['sentences'] = 1;
      File('${folder.path}/finished/$n.jsonl').writeAsStringSync(
        '${jsonEncode({
          'id': n * 100000,
          'text': '猫$nが好き。',
          'furigana': null,
          'author': null,
          'translations': <Object>[],
          'words': [
            [1467640, 0, 1, false],
          ],
          'names': <Object>[],
        })}\n',
      );
    }
    file.writeAsStringSync(jsonEncode(json));
    await packs.load();
    await packs.build(id);
  }

  Future<String> make(List<String> names) async {
    final pack = await createPack(
      root: packs.folders!.packs,
      title: 'Show',
      files: [
        for (final name in names)
          SubtitleFile(name: name, text: _srt('$nameの猫')),
      ],
      now: 1,
    );
    await packs.load();
    return pack.id;
  }

  test('the name of a show comes from the name of a file', () {
    expect(showName('Show S01E01.srt'), 'Show');
    expect(showName('ある・ばん・ぐみ！.S01E02.#2.はじまり.srt'), 'ある・ばん・ぐみ！');
    expect(
      showName('[Group] Some Show! - 07 (1080p) [D9AC].ass'),
      'Some Show!',
    );
    expect(showName('[Fan-Studio] SOME SHOW! [02][Ma10p].ass'), 'SOME SHOW!');
    expect(showName('Season 1.zip'), 'Season 1');
  });

  testWidgets(
    'a pack is made of picked files, and a build that fails says why',
    (tester) async {
      await show(
        tester,
        AddSubtitlesDialog(
          packs: packs,
          pickFiles: (extensions) async {
            expect(extensions, containsAll(['srt', 'ass', 'zip']));
            return [
              _file('Show S01E01.srt', _srt('猫が好き')),
              _file(
                'Show S01E01 (other).srt',
                '${_srt('猫が好きだ')}\n${_srt('犬も好きだ')}',
              ),
              _file(
                'Show S01E02.ass',
                '[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,A,,0,0,0,,犬もいる',
              ),
              _file('English.srt', _srt('I like cats')),
            ];
          },
        ),
      );
      await tester.tap(find.text('From subtitle files'));
      await settle(tester);
      // Of each episode, the file with the most captions is added, and no file with no Japanese.
      expect(find.text('Create content pack?'), findsOneWidget);
      expect(find.byType(CheckboxListTile), findsNothing);
      expect(find.text('2 files'), findsOneWidget);
      expect(
        find.text('Left out: 1 file with no Japanese, 1 duplicate episode'),
        findsOneWidget,
      );
      await tester.enterText(find.byType(TextField), 'My show');
      await tester.tap(find.widgetWithText(FilledButton, 'Create'));
      await settle(tester);

      final item = packs.items.single;
      expect(item.title, 'My show');
      expect(item.pack!.files.map((f) => f.name), [
        'Show S01E01 (other).srt',
        'Show S01E02.ass',
      ]);
      expect(packs.building, isFalse);
      await show(tester, PackDialog(packs: packs, id: item.id));
      final error = packs.error(item.id);
      expect(error, isNotNull);
      expect(find.text(errorText(_en, error!)), findsOneWidget);
      expect(find.widgetWithText(TextButton, 'Build'), findsOneWidget);
    },
    skip: _missing.isNotEmpty,
  );

  testWidgets('each file of a download is a segment that shows its state', (
    tester,
  ) async {
    await tester.pumpWidget(
      const Align(
        child: SizedBox(
          width: 304,
          height: 4,
          child: DownloadBar([
            DownloadState.done,
            DownloadState.active,
            DownloadState.queued,
          ]),
        ),
      ),
    );
    final colors = ThemeData.fallback().colorScheme;
    expect(
      find.byType(DownloadBar),
      paints
        ..rect(rect: const Rect.fromLTWH(0, 0, 100, 4), color: colors.primary)
        ..rect(rect: const Rect.fromLTWH(102, 0, 100, 4))
        ..rect(
          rect: const Rect.fromLTWH(204, 0, 100, 4),
          color: colors.outlineVariant,
        ),
    );
  });

  testWidgets('a click with Shift turns a range of files on or off', (
    tester,
  ) async {
    final picker = RangePicker<int>();
    final items = [1, 2, 3, 5, 6];
    final on = {...items};
    void pick(int item) => picker.pick(on, items, item, on: !on.contains(item));
    Future<void> shiftPick(int item) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
      pick(item);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    }

    pick(2);
    expect(on, {1, 3, 5, 6});
    // Off, as the file that was clicked.
    await shiftPick(5);
    expect(on, {1, 6});
    // Upwards, and on.
    await shiftPick(3);
    expect(on, {1, 3, 5, 6});
  });

  testWidgets('files that a pack has, or that are no use, are not added', (
    tester,
  ) async {
    final id = (await tester.runAsync(() => make(['1.srt'])))!;
    Future<void> add(List<PickedFile> files) =>
        show(
          tester,
          AddSubtitlesDialog(
            packs: packs,
            packId: id,
            pickFiles: (_) async => files,
          ),
        ).then((_) async {
          await tester.tap(find.text('From subtitle files'));
          await settle(tester);
        });
    await add([_file('1.srt', _srt('1.srtの猫')), _file('2.srt', _srt('cat'))]);
    expect(
      find.text(
        'Left out: 1 file with no Japanese, 1 file already in this pack',
      ),
      findsOneWidget,
    );
    expect(find.widgetWithText(FilledButton, 'Add'), findsNothing);

    await add([_file('1.srt', _srt('1.srtの猫')), _file('3.srt', _srt('犬'))]);
    expect(find.text('Add 1 file?'), findsOneWidget);
    expect(find.text('Left out: 1 file already in this pack'), findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await settle(tester);
    expect(packs.items.single.pack!.files.map((f) => f.name), [
      '1.srt',
      '3.srt',
    ]);
  }, skip: _missing.isNotEmpty);

  testWidgets('without an OpenRouter key, the dialog asks for it', (
    tester,
  ) async {
    await tester.runAsync(() => ApiKey.openRouter.write(''));
    await show(
      tester,
      AddSubtitlesDialog(
        packs: packs,
        pickFiles: (_) async => [_file('1.srt', _srt('猫'))],
      ),
    );
    await tester.tap(find.text('From subtitle files'));
    await settle(tester);
    await tester.tap(find.widgetWithText(FilledButton, 'Create'));
    await settle(tester);
    expect(find.text('OpenRouter key'), findsOneWidget);
    await tester.tap(find.widgetWithText(TextButton, 'Cancel'));
    await settle(tester);
    expect(packs.items, isEmpty);
  }, skip: _missing.isNotEmpty);

  testWidgets(
    'files are removed from a pack and added to it, and it is deleted',
    (tester) async {
      final id = (await tester.runAsync(() => make(['1.srt', '2.srt'])))!;
      await tester.runAsync(() => finish(id));
      expect(packs.error(id), isNull);
      expect(packs.size(id), 2);
      Future<List<String>> texts() async => [
        for (final s in await sentences(
          dictionary: packs.dictionary,
          wordId: 1467640,
          offset: 0,
          limit: 9,
        ))
          s.text,
      ];
      expect(await tester.runAsync(texts), ['猫1が好き。', '猫2が好き。']);

      await show(tester, PackDialog(packs: packs, id: id));
      // Files are removed only in edit mode, once Save is confirmed.
      expect(find.byTooltip('Remove'), findsNothing);
      await tester.tap(find.widgetWithText(TextButton, 'Edit'));
      await settle(tester);
      await tester.tap(find.byTooltip('Remove').first);
      await settle(tester);
      await tester.tap(find.byTooltip('Undo'));
      await settle(tester);
      await tester.tap(find.byTooltip('Remove').first);
      await settle(tester);
      expect(await tester.runAsync(texts), hasLength(2));
      await tester.tap(find.widgetWithText(FilledButton, 'Save'));
      await settle(tester);
      expect(find.text('Remove 1 file?'), findsOneWidget);
      await tester.tap(find.widgetWithText(TextButton, 'Remove'));
      await settle(tester);
      expect(await tester.runAsync(texts), ['猫2が好き。']);
      expect(find.byTooltip('Remove'), findsNothing);
      expect(find.text('1.srt'), findsNothing);

      // The file that was removed comes back with no build.
      await tester.runAsync(
        () => packs.addFiles(id, [
          SubtitleFile(name: '1.srt', text: _srt('1.srtの猫')),
        ]),
      );
      await settle(tester);
      expect(packs.error(id), isNull);
      expect(await tester.runAsync(texts), hasLength(2));

      await tester.tap(find.widgetWithText(TextButton, 'Edit'));
      await settle(tester);
      await tester.tap(find.byTooltip('Remove').first);
      await tester.tap(find.byTooltip('Remove').last);
      await settle(tester);
      await tester.tap(find.widgetWithText(FilledButton, 'Save'));
      await settle(tester);
      expect(find.text('Remove 2 files?'), findsOneWidget);
      await tester.tap(find.widgetWithText(TextButton, 'Remove'));
      await settle(tester);
      expect(packs.items.single.bundle, isNull);
      expect(await tester.runAsync(texts), isEmpty);

      await tester.tap(find.widgetWithText(TextButton, 'Delete'));
      await settle(tester);
      await tester.tap(find.widgetWithText(TextButton, 'Delete').last);
      await settle(tester);
      expect(packs.items, isEmpty);
      expect(Directory('${temp.path}/packs/$id').existsSync(), isFalse);
    },
    skip: _missing.isNotEmpty,
  );

  testWidgets('a build that the app quit in goes on at the next launch', (
    tester,
  ) async {
    final id = (await tester.runAsync(() => make(['1.srt'])))!;
    final mark = File('${temp.path}/packs/$id/building');
    packs.resume();
    expect(packs.building, isFalse);

    mark.createSync();
    packs.resume();
    expect(packs.item(id)!.build, isNotNull);
    await settle(tester);
    // It stopped with an error, as the dictionary is none, so it does not go on again.
    expect(packs.error(id), isNotNull);
    expect(mark.existsSync(), isFalse);
  }, skip: _missing.isNotEmpty);

  testWidgets('the packs that are off come last in the list', (tester) async {
    final first = (await tester.runAsync(() => make(['1.srt'])))!;
    final second = (await tester.runAsync(() => make(['2.srt'])))!;
    await show(tester, PackList(packs: packs));
    double top(String id) => tester.getTopLeft(find.byKey(ValueKey(id))).dy;
    expect(top(first), lessThan(top(second)));

    await tester.runAsync(() => packs.apply({first}));
    await settle(tester);
    expect(top(first), greaterThan(top(second)));
  }, skip: _missing.isNotEmpty);

  testWidgets('a pack that is off stays off when it is built again', (
    tester,
  ) async {
    final id = (await tester.runAsync(() => make(['1.srt', '2.srt'])))!;
    await tester.runAsync(() => finish(id));
    await tester.runAsync(() => packs.apply({id}));
    await tester.runAsync(() => packs.removeFiles(id, [1]));
    expect(
      await tester.runAsync(() => bundles(dictionary: packs.dictionary)),
      isEmpty,
    );
    expect(packs.size(id), 1);
  }, skip: _missing.isNotEmpty);

  testWidgets('a pack file is opened once, and another file is refused', (
    tester,
  ) async {
    final id = (await tester.runAsync(() => make(['1.srt'])))!;
    await tester.runAsync(() => finish(id));
    final db = File('${temp.path}/shared.db');
    await tester.runAsync(
      () => File('${temp.path}/bundles/$id.db').copy(db.path),
    );
    await tester.runAsync(() => packs.delete(id));

    Future<Object?> open(String path) async {
      try {
        await packs.open(path);
        return null;
      } on Object catch (error) {
        return errorText(_en, error);
      }
    }

    expect(await tester.runAsync(() => open(db.path)), isNull);
    expect(packs.items.single.pack, isNull);
    expect(
      await tester.runAsync(() => open(db.path)),
      contains('already have'),
    );
    expect(
      await tester.runAsync(() => open(File(_content).absolute.path)),
      'content.db is not a content pack.',
    );
    expect(packs.items, hasLength(1));
    await tester.runAsync(() => packs.delete(id));
    expect(packs.items, isEmpty);
    expect(Directory('${temp.path}/bundles').listSync(), isEmpty);
  }, skip: _missing.isNotEmpty);

  testWidgets(
    'a pack that is the goal asks before its sentences stop, and its goal goes with them',
    (tester) async {
      final id = (await tester.runAsync(() => make(['1.srt'])))!;
      await tester.runAsync(() => finish(id));
      final user = packs.user!;
      Future<String?> goal() async =>
          (await tester.runAsync(() => decks(user: user)))!
              .where((deck) => deck.isGoal)
              .firstOrNull
              ?.sourceId;
      await tester.runAsync(() async {
        await syncPackDecks(user: user, dictionary: packs.dictionary);
        final all = await decks(user: user);
        await setGoal(
          user: user,
          deck: all.firstWhere((d) => d.sourceId == id).id,
        );
      });
      await show(
        tester,
        UserScope(
          user: user,
          child: PackDialog(packs: packs, id: id),
        ),
      );
      bool on() => tester.widget<Checkbox>(find.byType(Checkbox)).value!;
      expect(on(), isTrue);

      // Cancel keeps the goal.
      await tester.tap(find.text('Enabled'));
      await settle(tester);
      expect(find.text('Stop using Show?'), findsOneWidget);
      expect(
        find.text(
          'It’s your goal. You’ll only review until you choose another.',
        ),
        findsOneWidget,
      );
      await tester.tap(find.text('Cancel'));
      await settle(tester);
      expect(on(), isTrue);
      expect(await goal(), id);

      await tester.tap(find.text('Enabled'));
      await settle(tester);
      await tester.tap(find.text('Stop using'));
      await settle(tester);
      expect(on(), isFalse);
      expect(await goal(), isNull);

      // A pack that is no goal stops at once, and starts again.
      await tester.tap(find.text('Enabled'));
      await settle(tester);
      expect(on(), isTrue);
      await tester.tap(find.text('Enabled'));
      await settle(tester);
      expect(find.text('Stop using Show?'), findsNothing);
      expect(on(), isFalse);

      // A deleted pack's deck goes with it.
      await tester.runAsync(() => packs.apply({}));
      await tester.runAsync(
        () => syncPackDecks(user: user, dictionary: packs.dictionary),
      );
      await tester.runAsync(() => packs.delete(id));
      final left = await tester.runAsync(() => decks(user: user));
      expect(left!.where((d) => d.source == DeckSource.pack), isEmpty);
    },
    skip: _missing.isNotEmpty,
  );
}

final _en = lookupAppLocalizations(const Locale('en'));
