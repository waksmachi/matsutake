import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import 'l10n.dart';

/// The user's keys of the services that the app calls on their account. Each is kept in the secret
/// store of the system: the Keychain on macOS and iOS, the Keystore on Android, DPAPI on Windows,
/// and libsecret on Linux. On macOS it is the login keychain, which needs no provisioning profile,
/// unlike the data protection keychain.
enum ApiKey {
  openRouter('openrouter_api_key', 'OpenRouter'),
  jimaku('jimaku_api_key', 'Jimaku');

  const ApiKey(this._name, this.service);

  final String _name;

  /// The name of the service.
  final String service;

  /// What the field of the key shows while it is empty.
  String hint(AppLocalizations l10n) => switch (this) {
    // The start of every OpenRouter key.
    openRouter => 'sk-or-',
    jimaku => l10n.jimakuKeyHint,
  };

  /// The options of the key's item on macOS, which find it whatever its label.
  static const _find = MacOsOptions(usesDataProtectionKeychain: false);

  /// The options of a new item: its label names it in the dialog that asks for the keychain's
  /// password, and in Keychain Access. The plugin also searches by label, so only a write gives
  /// it.
  MacOsOptions get _labelled => MacOsOptions(
    usesDataProtectionKeychain: false,
    label: 'Matsutake $service API key',
  );

  /// The key, if the user gave one.
  Future<String?> read() => _store(
    () => _storage.read(key: _name, mOptions: _find),
    (l10n, detail) => l10n.keyNotRead(service, detail),
  );

  /// Keeps `key`, or forgets the key if `key` is empty. The item is made anew, as one with
  /// another label would make the plugin add a second item, which the keychain refuses.
  Future<void> write(String key) => _store(
    () async {
      await _storage.delete(key: _name, mOptions: _find);
      if (key.isNotEmpty) {
        await _storage.write(key: _name, value: key, mOptions: _labelled);
      }
    },
    key.isEmpty
        ? (l10n, detail) => l10n.keyNotRemoved(service, detail)
        : (l10n, detail) => l10n.keyNotSaved(service, detail),
  );
}

/// Runs `action` on the secret store, and throws an error of the store as an [AppError] with
/// `message`.
Future<T> _store<T>(
  Future<T> Function() action,
  String Function(AppLocalizations l10n, String detail) message,
) async {
  try {
    return await action();
  } on PlatformException catch (error) {
    final detail = storeErrorDetail(error);
    throw AppError((l10n) => message(l10n, detail));
  }
}

/// What the secret store said of `error`, with its code: on macOS, the plugin's message is
/// "Code: -25299, Message: The specified item already exists in the keychain.", and its details
/// the code.
@visibleForTesting
String storeErrorDetail(PlatformException error) {
  final said = (error.message ?? error.code).replaceFirst(
    RegExp(r'^Code: -?\d+, Message: '),
    '',
  );
  final code = error.details;
  return code is int && !said.contains('$code') ? '$said ($code)' : said;
}

const _storage = FlutterSecureStorage();

/// Asks for a key, in a field that hides it, and keeps it. Gives whether there is a key now.
Future<bool> askForKey(BuildContext context, ApiKey key) async {
  final entered = await showDialog<String>(
    context: context,
    builder: (context) => _KeyDialog(apiKey: key),
  );
  if (entered == null || entered.isEmpty) return false;
  await key.write(entered);
  return true;
}

class _KeyDialog extends StatefulWidget {
  const _KeyDialog({required this.apiKey});

  final ApiKey apiKey;

  @override
  State<_KeyDialog> createState() => _KeyDialogState();
}

class _KeyDialogState extends State<_KeyDialog> {
  final TextEditingController _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    void save() => Navigator.of(context).pop(_text.text.trim());
    return AlertDialog(
      title: Text(context.l10n.apiKeyTitle(widget.apiKey.service)),
      content: SizedBox(
        width: 400,
        child: TextField(
          controller: _text,
          autofocus: true,
          obscureText: true,
          autocorrect: false,
          enableSuggestions: false,
          onSubmitted: (_) => save(),
          decoration: InputDecoration(
            hintText: widget.apiKey.hint(context.l10n),
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(context.l10n.cancel),
        ),
        TextButton(onPressed: save, child: Text(context.l10n.save)),
      ],
    );
  }
}

/// The row of a key in the settings: Add asks for it, and Remove forgets it.
class ApiKeyTile extends StatefulWidget {
  const ApiKeyTile({super.key, required this.apiKey, this.onChanged});

  final ApiKey apiKey;

  /// Hears whether there is a key, once it is read and at each change.
  final void Function(bool hasKey)? onChanged;

  @override
  State<ApiKeyTile> createState() => _ApiKeyTileState();
}

class _ApiKeyTileState extends State<ApiKeyTile> {
  bool? _hasKey;

  /// Why the secret store cannot be read or written, if it cannot.
  Object? _error;

  @override
  void initState() {
    super.initState();
    _guard(() async {});
  }

  Future<void> _guard(Future<void> Function() action) async {
    try {
      await action();
      final has = await widget.apiKey.read() != null;
      if (!mounted) return;
      if (has != _hasKey) widget.onChanged?.call(has);
      setState(() {
        _hasKey = has;
        _error = null;
      });
    } on Object catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final error = _error;
    return ListTile(
      title: Text(widget.apiKey.service),
      subtitle: error == null
          ? null
          : Text(
              errorText(context.l10n, error),
              style: theme.textTheme.bodyMedium?.copyWith(
                color: theme.colorScheme.error,
              ),
            ),
      trailing: switch (_hasKey) {
        null => null,
        true => TextButton(
          onPressed: () => _guard(() => widget.apiKey.write('')),
          child: Text(context.l10n.remove),
        ),
        false => TextButton(
          onPressed: () => _guard(() => askForKey(context, widget.apiKey)),
          child: Text(context.l10n.add),
        ),
      },
    );
  }
}
