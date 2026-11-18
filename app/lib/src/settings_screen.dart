import 'package:flutter/material.dart';

import 'dictionary.dart';
import 'rust/api.dart';

/// Opens the settings.
void openSettingsScreen(NavigatorState navigator) {
  navigator.push(
    MaterialPageRoute<void>(builder: (context) => const SettingsScreen()),
  );
}

/// The settings of studying: the basics, the new cards of a day, the review limit, and the
/// retention that the schedule aims for. A change applies at once.
class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key});

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  late final UserStore _user = UserScope.of(context);
  late Settings _settings = settings(user: _user);

  Future<void> _set(String key, String value) async {
    await setSetting(user: _user, key: key, value: value);
    if (mounted) setState(() => _settings = settings(user: _user));
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final muted = theme.textTheme.bodyMedium?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    return Scaffold(
      appBar: AppBar(title: const Text('Settings')),
      body: ListView(
        padding: const EdgeInsets.symmetric(vertical: 8),
        children: [
          CheckboxListTile(
            value: _settings.skipBasics,
            onChanged: (on) => _set('skip_basics', on ?? false ? '1' : '0'),
            title: const Text('Skip the basics'),
            subtitle: Text(
              'Mark は が を に で と も の へ か よ ね だ です known: they leave '
              'study, and count as words you know in sentences.',
              style: muted,
            ),
          ),
          const Divider(),
          _NumberSetting(
            title: 'New cards a day',
            value: _settings.newPerDay,
            onChanged: (value) => _set('new_per_day', '$value'),
          ),
          _NumberSetting(
            title: 'Review limit',
            subtitle: 'No new cards on a day with more reviews due than this.',
            value: _settings.reviewLimit,
            onChanged: (value) => _set('review_limit', '$value'),
          ),
          _NumberSetting(
            title: 'Desired retention',
            subtitle: 'The chance of recall that the schedule aims for, from 70 to 99%.',
            suffix: '%',
            value: (_settings.desiredRetention * 100).round(),
            min: 70,
            max: 99,
            onChanged: (value) =>
                _set('desired_retention', (value / 100).toStringAsFixed(2)),
          ),
        ],
      ),
    );
  }
}

/// A setting that is a whole number, in a small field. The number applies when the field loses
/// focus or the user presses Enter; a number out of range goes back to the setting.
class _NumberSetting extends StatefulWidget {
  const _NumberSetting({
    required this.title,
    required this.value,
    required this.onChanged,
    this.subtitle,
    this.suffix,
    this.min = 0,
    this.max = 9999,
  });

  final String title;
  final String? subtitle;
  final String? suffix;
  final int value;
  final int min;
  final int max;
  final void Function(int value) onChanged;

  @override
  State<_NumberSetting> createState() => _NumberSettingState();
}

class _NumberSettingState extends State<_NumberSetting> {
  late final TextEditingController _text = TextEditingController(
    text: '${widget.value}',
  );
  final FocusNode _focus = FocusNode();

  @override
  void initState() {
    super.initState();
    _focus.addListener(() {
      if (!_focus.hasFocus) _apply();
    });
  }

  @override
  void didUpdateWidget(_NumberSetting old) {
    super.didUpdateWidget(old);
    if (!_focus.hasFocus) _text.text = '${widget.value}';
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _apply() {
    final value = int.tryParse(_text.text.trim());
    if (value == null || value < widget.min || value > widget.max) {
      _text.text = '${widget.value}';
    } else if (value != widget.value) {
      widget.onChanged(value);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final subtitle = widget.subtitle;
    return ListTile(
      title: Text(widget.title),
      subtitle: subtitle == null
          ? null
          : Text(
              subtitle,
              style: theme.textTheme.bodyMedium?.copyWith(
                color: theme.colorScheme.onSurfaceVariant,
              ),
            ),
      trailing: SizedBox(
        width: 80,
        child: TextField(
          controller: _text,
          focusNode: _focus,
          textAlign: TextAlign.end,
          keyboardType: TextInputType.number,
          onSubmitted: (_) => _apply(),
          decoration: InputDecoration(
            isDense: true,
            suffixText: widget.suffix,
            border: const OutlineInputBorder(borderRadius: BorderRadius.zero),
          ),
        ),
      ),
    );
  }
}
