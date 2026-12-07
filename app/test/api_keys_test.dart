import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:matsutake/src/api_keys.dart';

void main() {
  test('an error of the keychain says what the system said, with its code', () {
    expect(
      storeErrorDetail(
        PlatformException(
          code: 'Unexpected security result code',
          message: 'Code: -25299, Message: The specified item already exists in the keychain.',
          details: -25299,
        ),
      ),
      'The specified item already exists in the keychain. (-25299)',
    );
    expect(
      storeErrorDetail(
        PlatformException(
          code: 'Unexpected security result code',
          message: 'Unknown security result code: -1',
          details: -1,
        ),
      ),
      'Unknown security result code: -1',
    );
  });
}
