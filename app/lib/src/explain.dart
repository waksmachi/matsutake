import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import 'rust/api.dart';

/// Explain: a model of OpenRouter, of the user's choice, explains the word of a study card in its
/// sentence, through the live API.
const _api = 'https://openrouter.ai/api/v1';

/// The fewest output tokens that a request can have room for, under the cost cap: fewer leave no
/// room for an answer.
const minAnswerTokens = 256;

/// The tokens of a message besides its text, at most: its role and the marks around it.
const _messageTokens = 16;

const _keyName = 'openrouter_api_key';

/// The secret store of the system: the Keychain on macOS and iOS, the Keystore on Android, DPAPI
/// on Windows, and libsecret on Linux. On macOS it is the login keychain, which needs no
/// provisioning profile, unlike the data protection keychain.
const _storage = FlutterSecureStorage(
  mOptions: MacOsOptions(usesDataProtectionKeychain: false),
);

/// The user's OpenRouter key, if they gave one.
Future<String?> readOpenRouterKey() => _storage.read(key: _keyName);

/// Keeps `key` as the user's OpenRouter key, or forgets the key if `key` is empty.
Future<void> writeOpenRouterKey(String key) => key.isEmpty
    ? _storage.delete(key: _keyName)
    : _storage.write(key: _keyName, value: key);

/// An answer of the model: the number of the sense, from 1, if it gave one, and its explanation.
typedef ExplainAnswer = ({int? sense, String explanation});

/// A message of a conversation with the model: `user` for the learner's, `assistant` for the
/// model's.
typedef ExplainMessage = ({String role, String content});

/// A request to OpenRouter that gave no answer.
class ExplainError implements Exception {
  const ExplainError(this.message);

  final String message;

  @override
  String toString() => message;
}

/// A model of OpenRouter, with its prices in US dollars.
class OpenRouterModel {
  const OpenRouterModel({
    required this.id,
    required this.name,
    required this.promptPrice,
    required this.completionPrice,
    this.requestPrice = 0,
    this.cacheWritePrice = 0,
    this.reasoning = false,
    this.maxCompletionTokens,
  });

  /// The model of `json`, an item of OpenRouter's list of models, or null if it gives no prices.
  static OpenRouterModel? fromJson(Map<String, Object?> json) {
    final pricing = json['pricing'];
    if (pricing is! Map) return null;
    double? price(String name) => double.tryParse('${pricing[name] ?? ''}');
    final prompt = price('prompt');
    final completion = price('completion');
    if (prompt == null || completion == null || prompt < 0 || completion < 0) {
      return null;
    }
    final parameters = json['supported_parameters'];
    final top = json['top_provider'];
    return OpenRouterModel(
      id: json['id'] as String,
      name: json['name'] as String? ?? json['id'] as String,
      promptPrice: prompt,
      // Reasoning is output, and can have a price of its own.
      completionPrice: [
        completion,
        price('internal_reasoning') ?? 0,
      ].reduce((a, b) => a > b ? a : b),
      requestPrice: price('request') ?? 0,
      cacheWritePrice: price('input_cache_write') ?? 0,
      reasoning: parameters is List && parameters.contains('reasoning'),
      maxCompletionTokens: top is Map
          ? top['max_completion_tokens'] as int?
          : null,
    );
  }

  final String id;
  final String name;

  /// The price of a token of input.
  final double promptPrice;

  /// The price of a token of input that the provider writes to its cache, which can be more.
  final double cacheWritePrice;

  /// The price of a token of output, reasoning among them.
  final double completionPrice;

  /// The price of a request, besides its tokens.
  final double requestPrice;

  /// Whether the model takes a reasoning effort.
  final bool reasoning;

  /// The most output tokens that its provider gives, if it says.
  final int? maxCompletionTokens;
}

/// The models of OpenRouter that take text and give text, by name, fetched once a run of the app.
Future<List<OpenRouterModel>> openRouterModels() =>
    _models ??= _fetchModels()
      ..catchError((Object _) {
        // A failed fetch is not kept, so the next call tries again.
        _models = null;
        return const <OpenRouterModel>[];
      });

Future<List<OpenRouterModel>>? _models;

Future<List<OpenRouterModel>> _fetchModels() async {
  final json = await _get('/models?output_modalities=text');
  final models = [
    for (final item
        in (json['data'] as List? ?? const [])
            .whereType<Map<String, Object?>>())
      ?OpenRouterModel.fromJson(item),
  ]..sort((a, b) => a.name.toLowerCase().compareTo(b.name.toLowerCase()));
  return models;
}

/// The model `id` of OpenRouter.
Future<OpenRouterModel> openRouterModel(String id) async {
  final model = (await openRouterModels()).where((m) => m.id == id).firstOrNull;
  if (model == null) {
    throw ExplainError(
      '$id is no longer available. Choose another model in Settings.',
    );
  }
  return model;
}

/// The settings of Explain.
typedef ExplainSettings = ({String model, String? reasoning, double maxCost});

/// The settings of Explain in `settings`.
ExplainSettings explainSettings(Settings settings) => (
  model: settings.explainModel,
  reasoning: settings.explainReasoning,
  maxCost: settings.explainMaxCost,
);

/// The most output tokens that a request of `messages` to `model` can ask for, so that it costs
/// `maxCost` at most. A token is a byte of UTF-8 at least, so the input counts as many tokens as
/// it has bytes, each at the higher of the prices of input and of a cache write.
int maxAnswerTokens(
  OpenRouterModel model,
  List<ExplainMessage> messages,
  double maxCost,
) {
  final inputTokens = messages.fold(
    0,
    (sum, m) => sum + utf8.encode(m.content).length + _messageTokens,
  );
  final inputPrice = math.max(model.promptPrice, model.cacheWritePrice);
  final left = maxCost - model.requestPrice - inputTokens * inputPrice;
  if (left <= 0) return 0;
  final tokens = model.completionPrice == 0
      ? 1 << 30
      : (left / model.completionPrice).floor();
  final most = model.maxCompletionTokens;
  return most != null && most < tokens ? most : tokens;
}

/// The names of the ratings of a review.
const _ratings = {1: 'Again', 2: 'Hard', 3: 'Good', 4: 'Easy'};

/// `text` with its code points `start..end`, as the store counts characters, between 【 and 】.
String markWord(String text, int? start, int? end) {
  if (start == null || end == null) return text;
  final runes = text.runes.toList();
  if (start < 0 || end > runes.length || start >= end) return text;
  return '${String.fromCharCodes(runes.sublist(0, start))}【'
      '${String.fromCharCodes(runes.sublist(start, end))}】'
      '${String.fromCharCodes(runes.sublist(end))}';
}

/// The prompt that asks about the card `key` in `sentence`, with the senses of its word and the
/// user's `ratings` of the card, oldest first.
String explainPrompt({
  required Sentence sentence,
  required CardKey key,
  required List<Sense> senses,
  required List<int> ratings,
}) {
  final translation = sentence.translations.firstOrNull?.text ?? '(none)';
  final senseLines = [
    for (final (index, sense) in senses.indexed)
      '${index + 1}. ${[for (final tag in sense.tags)
        if (tag.category == 'pos') '(${tag.description ?? tag.name})', sense.glosses.map((gloss) => gloss.text).join('; ')].join(' ')}',
  ];
  final answers = ratings.isEmpty
      ? 'none yet'
      : ratings.map((rating) => _ratings[rating] ?? '$rating').join(', ');
  return [
    'A learner of Japanese is reviewing a flashcard of a word, shown in a sentence. '
        'They want help with how the word is used here.',
    '',
    'Sentence: ${markWord(sentence.text, sentence.wordStart, sentence.wordEnd)}',
    'Translation: $translation',
    'Word: ${key.spelling} (${key.reading})',
    '',
    'The senses of the word in JMdict:',
    ...senseLines,
    '',
    "The learner's answers on this card, oldest first: $answers",
    '',
    'Say which sense the word has in this sentence. If the marked text is not this word '
        'here, but a different word written the same way, say so instead: name the word it '
        'is and what it means. Then infer what is likely to confuse the learner about this '
        'use of the word, and give the context that makes it clear. Be brief.',
    '',
    'Start with a line "Sense: N", or "Sense: none" if the marked text is not this word, '
        'then write the explanation in English.',
  ].join('\n');
}

/// The sense and the explanation of the model's `text`, which starts with a line "Sense: N", or
/// "Sense: none" for a sentence whose marked text is another word: then it has no sense.
ExplainAnswer parseExplainAnswer(String text) {
  final match = RegExp(
    r'^\W*Sense\W*(\d+|none)\b[^\n]*\n?',
    caseSensitive: false,
  ).firstMatch(text.trimLeft());
  if (match == null) return (sense: null, explanation: text.trim());
  return (
    sense: int.tryParse(match.group(1)!),
    explanation: text.trimLeft().substring(match.end).trim(),
  );
}

/// The body of a request of `messages` to `model`, with `settings`: the output has room for
/// `maxTokens`, and no provider of the model can charge more than its listed prices.
Map<String, Object?> explainRequest(
  OpenRouterModel model,
  List<ExplainMessage> messages,
  ExplainSettings settings,
  int maxTokens,
) => {
  'model': model.id,
  'messages': [
    for (final message in messages)
      {'role': message.role, 'content': message.content},
  ],
  'max_tokens': maxTokens,
  if (settings.reasoning case final effort? when model.reasoning)
    'reasoning': {'effort': effort},
  'provider': {
    // In US dollars a million tokens, and a request.
    'max_price': {
      'prompt': model.promptPrice * 1e6,
      'completion': model.completionPrice * 1e6,
      'request': model.requestPrice,
    },
  },
};

/// Sends the conversation `messages` to the model of `settings`, and gives its answer to the last
/// one. The request costs `settings.maxCost` at most.
///
/// Each response of OpenRouter goes in the log of `user`, with what it cost, an empty answer too,
/// as OpenRouter charges for it.
Future<String> askModel(
  List<ExplainMessage> messages,
  ExplainSettings settings, {
  required UserStore user,
}) async {
  final model = await openRouterModel(settings.model);
  final maxTokens = maxAnswerTokens(model, messages, settings.maxCost);
  if (maxTokens < minAnswerTokens) {
    throw ExplainError(
      'The max cost per request (${formatCost(settings.maxCost)}) is too low for '
      '${model.name}. Raise it in Settings or choose a cheaper model.',
    );
  }
  final json = await _post(
    '/chat/completions',
    explainRequest(model, messages, settings, maxTokens),
  );
  final choice = (json['choices'] as List).first as Map;
  final content = (choice['message'] as Map?)?['content'] as String? ?? '';
  final usage = json['usage'] as Map?;
  await logExplainRequest(
    user: user,
    time: DateTime.now().millisecondsSinceEpoch ~/ 1000,
    model: model.id,
    cost: (usage?['cost'] as num?)?.toDouble(),
    promptTokens: usage?['prompt_tokens'] as int?,
    completionTokens: usage?['completion_tokens'] as int?,
  );
  if (content.trim().isEmpty) {
    throw ExplainError(
      choice['finish_reason'] == 'length'
          ? '${model.name} hit the max cost before it could answer.'
          : '${model.name} returned an empty answer.',
    );
  }
  return content.trim();
}

/// The credit left on the user's OpenRouter key, in US dollars, or null if the key has no limit.
Future<double?> openRouterCredit() async {
  final data = (await _get('/key'))['data'] as Map? ?? const {};
  return (data['limit_remaining'] as num?)?.toDouble();
}

/// `cost` in US dollars, with 2 significant digits under a dollar: $0.0042.
String formatCost(double cost) {
  if (cost <= 0 || cost >= 1) return '\$${cost.toStringAsFixed(2)}';
  final digits = (-math.log(cost) / math.ln10).floor() + 2;
  return '\$${cost.toStringAsFixed(math.max(2, digits))}';
}

/// The JSON of a GET of `path` of the API, with the user's key.
Future<Map<String, Object?>> _get(String path) => _send('GET', path, null);

/// The JSON of a POST of `body` to `path` of the API, with the user's key.
Future<Map<String, Object?>> _post(String path, Map<String, Object?> body) =>
    _send('POST', path, body);

Future<Map<String, Object?>> _send(
  String method,
  String path,
  Map<String, Object?>? body,
) async {
  final key = await readOpenRouterKey();
  if (key == null) {
    throw const ExplainError('Add an OpenRouter key in Settings first.');
  }
  final client = HttpClient();
  try {
    final request = await client.openUrl(method, Uri.parse('$_api$path'));
    request.headers.set(HttpHeaders.authorizationHeader, 'Bearer $key');
    if (body != null) {
      request.headers.contentType = ContentType.json;
      request.add(utf8.encode(jsonEncode(body)));
    }
    final response = await request.close().timeout(const Duration(minutes: 2));
    final text = await response.transform(utf8.decoder).join();
    if (response.statusCode != HttpStatus.ok) {
      final excerpt = text.length > 300 ? '${text.substring(0, 300)}…' : text;
      throw ExplainError('OpenRouter error ${response.statusCode}: $excerpt');
    }
    return jsonDecode(text) as Map<String, Object?>;
  } on SocketException catch (error) {
    throw ExplainError('Couldn’t reach OpenRouter: ${error.message}');
  } finally {
    client.close();
  }
}
