import 'package:flutter/material.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';

/// The user's keys of the services that the app calls on their account. Each is kept in the secret
/// store of the system: the Keychain on macOS and iOS, the Keystore on Android, DPAPI on Windows,
/// and libsecret on Linux. On macOS it is the login keychain, which needs no provisioning profile,
/// unlike the data protection keychain.
enum ApiKey {
  openRouter('openrouter_api_key', 'OpenRouter', 'sk-or-'),
  jimaku('jimaku_api_key', 'Jimaku', 'Jimaku API key');

  const ApiKey(this._name, this.service, this.hint);

  final String _name;

  /// The name of the service.
  final String service;

  /// What the field of the key shows while it is empty.
  final String hint;

  /// The key, if the user gave one.
  Future<String?> read() => _storage.read(key: _name);

  /// Keeps `key`, or forgets the key if `key` is empty.
  Future<void> write(String key) => key.isEmpty
      ? _storage.delete(key: _name)
      : _storage.write(key: _name, value: key);
}

const _storage = FlutterSecureStorage(
  mOptions: MacOsOptions(usesDataProtectionKeychain: false),
);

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
      title: Text('${widget.apiKey.service} key'),
      content: SizedBox(
        width: 400,
        child: TextField(
          controller: _text,
          autofocus: true,
          obscureText: true,
          autocorrect: false,
          enableSuggestions: false,
          onSubmitted: (_) => save(),
          decoration: InputDecoration(hintText: widget.apiKey.hint),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        TextButton(onPressed: save, child: const Text('Save')),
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
              'Couldn’t access secure storage: $error',
              style: theme.textTheme.bodyMedium?.copyWith(
                color: theme.colorScheme.error,
              ),
            ),
      trailing: switch (_hasKey) {
        null => null,
        true => TextButton(
          onPressed: () => _guard(() => widget.apiKey.write('')),
          child: const Text('Remove'),
        ),
        false => TextButton(
          onPressed: () => _guard(() => askForKey(context, widget.apiKey)),
          child: const Text('Add'),
        ),
      },
    );
  }
}
