// Exports the UI copy of lib/l10n as lib/l10n/strings.csv, a row for each message: its key, its
// description, its placeholders, and its text in each locale, English first. The ARB files are the
// source; the CSV is for reading and auditing the copy. Run from app/:
//
//   dart run tool/l10n_csv.dart
//
// test/l10n_csv_test.dart fails while the CSV is behind the ARB files.

import 'dart:convert';
import 'dart:io';

const arbDir = 'lib/l10n';
const csvPath = 'lib/l10n/strings.csv';

void main() {
  File(csvPath).writeAsStringSync(stringsCsv(Directory(arbDir)));
  stdout.writeln('Wrote $csvPath');
}

/// The CSV of the ARB files of `dir`, in the order of the messages of app_en.arb.
String stringsCsv(Directory dir) {
  Map<String, Object?> read(File file) =>
      jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
  final english = read(File('${dir.path}/app_en.arb'));
  final others = {
    for (final file in dir.listSync().whereType<File>())
      if (RegExp(r'app_(\w+)\.arb$').firstMatch(file.path)?.group(1)
          case final locale? when locale != 'en')
        locale: read(file),
  };
  final locales = others.keys.toList()..sort();
  final rows = [
    ['key', 'description', 'placeholders', 'en', ...locales],
    for (final key in english.keys.where((key) => !key.startsWith('@')))
      [
        key,
        _meta(english, key)['description'] as String? ?? '',
        [...?(_meta(english, key)['placeholders'] as Map?)?.keys].join(' '),
        english[key] as String,
        for (final locale in locales) others[locale]![key] as String? ?? '',
      ],
  ];
  return [for (final row in rows) '${row.map(_field).join(',')}\n'].join();
}

Map<String, Object?> _meta(Map<String, Object?> arb, String key) =>
    arb['@$key'] as Map<String, Object?>? ?? const {};

/// `text` as a field of a CSV (RFC 4180): in quotes if it has a comma, a quote or a line break.
String _field(String text) => text.contains(RegExp('[",\n\r]'))
    ? '"${text.replaceAll('"', '""')}"'
    : text;
