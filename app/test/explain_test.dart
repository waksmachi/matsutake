import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/rust/api.dart';
import 'package:matsutake/src/explain.dart';

void main() {
  test('marks the word of a sentence by its characters', () {
    expect(markWord('いやー、暑いね', 0, 3), '【いやー】、暑いね');
    expect(markWord('猫が好き', 2, 4), '猫が【好き】');
    expect(markWord('猫が好き', null, null), '猫が好き');
    expect(markWord('猫', 0, 5), '猫');
  });

  test('fills the prompt with the sentence, the senses, and the answers', () {
    const sentence = Sentence(
      bundle: 'tatoeba',
      id: 75512,
      text: '「いやー、今日も暑いね」',
      furigana: [],
      translations: [
        Translation(language: 'eng', text: '"Man, it\'s hot again today."'),
      ],
      checked: false,
      wordStart: 1,
      wordEnd: 4,
      words: [],
      names: [],
    );
    const senses = [
      Sense(
        glosses: [
          Gloss(text: 'oh'),
          Gloss(text: 'well'),
        ],
        tags: [Tag(category: 'pos', name: 'int', description: 'interjection')],
        writtenForms: [],
        readings: [],
      ),
      Sense(
        glosses: [Gloss(text: 'no')],
        tags: [],
        writtenForms: [],
        readings: [],
      ),
    ];
    final prompt = explainPrompt(
      sentence: sentence,
      key: const CardKey(wordId: 2830360, spelling: 'いや', reading: 'いや'),
      senses: senses,
      ratings: [1, 3, 1],
    );
    expect(prompt, contains('Sentence: 「【いやー】、今日も暑いね」\n'));
    expect(prompt, contains('Translation: "Man, it\'s hot again today."\n'));
    expect(prompt, contains('Word: いや (いや)\n'));
    expect(prompt, contains('\n1. (interjection) oh; well\n2. no\n'));
    expect(prompt, contains('oldest first: Again, Good, Again\n'));
    expect(prompt, endsWith('then write the explanation in English.'));
  });

  test('reads a model of the list of OpenRouter', () {
    final model = OpenRouterModel.fromJson({
      'id': 'openai/gpt-6.1-sol',
      'name': 'GPT-6.1 Sol',
      'pricing': {
        'prompt': '0.000002',
        'completion': '0.00001',
        'internal_reasoning': '0.000012',
      },
      'supported_parameters': ['max_tokens', 'reasoning'],
    })!;
    expect(model.promptPrice, 0.000002);
    // Reasoning is output: the higher of the 2 prices bounds it.
    expect(model.completionPrice, 0.000012);
    expect(model.reasoning, isTrue);
    expect(OpenRouterModel.fromJson({'id': 'x', 'pricing': {}}), isNull);
  });

  test('asks no provider for more than the listed prices', () {
    const model = OpenRouterModel(
      id: 'm',
      name: 'M',
      promptPrice: 0.000002,
      completionPrice: 0.00001,
    );
    const messages = [(role: 'user', content: 'Hi')];
    final body = explainRequest(model, messages, (
      model: 'm',
      reasoning: 'low',
    ));
    expect((body['provider'] as Map)['max_price'], {
      'prompt': closeTo(2, 1e-9),
      'completion': closeTo(10, 1e-9),
      'request': 0,
    });
    // The model takes no reasoning effort, so the request gives none.
    expect(body.containsKey('reasoning'), isFalse);
    const reasoning = OpenRouterModel(
      id: 'm',
      name: 'M',
      promptPrice: 0,
      completionPrice: 0,
      reasoning: true,
    );
    expect(
      explainRequest(reasoning, messages, (
        model: 'm',
        reasoning: 'low',
      ))['reasoning'],
      {'effort': 'low'},
    );
  });

  test(
    'the credit is the balance, or what is left of the limit of the key',
    () {
      const credits = {'total_credits': 50, 'total_usage': 48.5};
      expect(spendable(credits, {'limit_remaining': 51.5}), 1.5);
      expect(spendable(credits, {'limit_remaining': 0.25}), 0.25);
      expect(spendable(credits, {'limit_remaining': null}), 1.5);
      expect(spendable({'total_credits': 1, 'total_usage': 2}, {}), 0);
    },
  );

  test('writes costs with 2 significant digits under a dollar', () {
    expect(formatCost(0.0042), r'$0.0042');
    expect(formatCost(0.123), r'$0.12');
    expect(formatCost(0.05), r'$0.050');
    expect(formatCost(2), r'$2.00');
    expect(formatCost(0), r'$0.00');
  });

  test('reads the sense and the explanation of an answer', () {
    expect(parseExplainAnswer('Sense: 2\n\nIt means no here.'), (
      sense: 2,
      explanation: 'It means no here.',
    ));
    expect(parseExplainAnswer('**Sense: 1**\nA filler.'), (
      sense: 1,
      explanation: 'A filler.',
    ));
    expect(parseExplainAnswer('It is a filler.'), (
      sense: null,
      explanation: 'It is a filler.',
    ));
    // The marked text is another word: no sense, and the explanation says which.
    expect(parseExplainAnswer('Sense: none\nHere なんて is 何て, "what".'), (
      sense: null,
      explanation: 'Here なんて is 何て, "what".',
    ));
  });
}
