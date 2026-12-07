import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

import '../tool/l10n_csv.dart';

void main() {
  test('strings.csv has the copy of the ARB files', () {
    expect(
      File(csvPath).readAsStringSync(),
      stringsCsv(Directory(arbDir)),
      reason: 'Run `dart run tool/l10n_csv.dart` in app/.',
    );
  });
}
