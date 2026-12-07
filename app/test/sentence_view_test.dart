import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/rust/api.dart';
import 'package:matsutake/src/word_page.dart';
import 'package:matsutake/src/l10n.dart';

void main() {
  const sentence = Sentence(
    bundle: 'show-s1',
    id: 1,
    text: '田中さんの猫',
    furigana: [
      FuriganaPart(text: '田中', kana: 'たなか'),
      FuriganaPart(text: 'さんの'),
      FuriganaPart(text: '猫', kana: 'ねこ'),
    ],
    translations: [Translation(language: 'eng', text: 'Tanaka’s cat')],
    checked: false,
    wordStart: 5,
    wordEnd: 6,
    words: [],
    names: [NameSpan(start: 0, end: 2)],
  );

  bool kanaShown(WidgetTester tester, String kana) => tester
      .widget<Visibility>(
        find.ancestor(of: find.text(kana), matching: find.byType(Visibility)),
      )
      .visible;

  testWidgets('the front shows the furigana of the names alone', (
    tester,
  ) async {
    await tester.pumpWidget(
      const MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(body: SentenceView(sentence: sentence, front: true)),
      ),
    );
    expect(kanaShown(tester, 'たなか'), isTrue);
    // The furigana of 猫 keep their room, unseen.
    expect(kanaShown(tester, 'ねこ'), isFalse);
    // The front asks for the meaning: no translation, no source.
    expect(find.text('Tanaka’s cat'), findsNothing);
    expect(find.text('show-s1'), findsNothing);
  });

  testWidgets('the back shows all the furigana', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(body: SentenceView(sentence: sentence)),
      ),
    );
    expect(kanaShown(tester, 'たなか'), isTrue);
    expect(kanaShown(tester, 'ねこ'), isTrue);
    expect(find.text('Tanaka’s cat'), findsOneWidget);
  });
}
