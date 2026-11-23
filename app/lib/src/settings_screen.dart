import 'package:flutter/material.dart';

import 'dictionary.dart';
import 'rust/api.dart';
import 'explain.dart';
import 'study_screen.dart' show studyNow;
import 'usage_chart.dart';

/// Opens the settings in a dialog at the centre of the screen, over the screen grayed out. A tap
/// outside or Escape closes it.
void openSettings(BuildContext context) {
  showDialog<void>(
    context: context,
    builder: (context) => Dialog(
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 520, maxHeight: 720),
        child: const SettingsPanel(),
      ),
    ),
  );
}

/// The gear that opens the settings, at the right of the bar of every screen. It never takes the
/// focus, so the screen gets back what had it, such as the keys of a study session.
class SettingsButton extends StatefulWidget {
  const SettingsButton({super.key});

  @override
  State<SettingsButton> createState() => _SettingsButtonState();
}

class _SettingsButtonState extends State<SettingsButton> {
  final FocusNode _focus = FocusNode(canRequestFocus: false);

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => IconButton(
    focusNode: _focus,
    tooltip: 'Settings',
    icon: const Icon(Icons.settings_outlined),
    onPressed: () => openSettings(context),
  );
}

/// The settings of studying: the basics, the new cards of a day, the review limit, and the
/// retention that the schedule aims for; the content packs that give sentences; and Explain: the
/// OpenRouter key, the model, its reasoning, the cost cap of a request, and what the key spent. A
/// change applies at once. It sizes to its content, and scrolls in a smaller space.
class SettingsPanel extends StatefulWidget {
  const SettingsPanel({super.key});

  @override
  State<SettingsPanel> createState() => _SettingsPanelState();
}

class _SettingsPanelState extends State<SettingsPanel> {
  late final UserStore _user = UserScope.of(context);
  late Settings _settings = settings(user: _user);
  late final ContentPacks? _packs = DictionaryScope.packsOf(context);

  /// Whether a content pack is attaching or detaching, so its switches wait.
  bool _switching = false;

  /// Whether the secret store has an OpenRouter key, once it is read.
  bool? _hasKey;

  /// Why the secret store cannot be read or written, if it cannot.
  Object? _keyError;

  /// The models of OpenRouter, once they are fetched, and why they cannot be, if they cannot.
  List<OpenRouterModel>? _models;
  Object? _modelsError;

  /// The requests of Explain of the last days, from its log, once they are read.
  ExplainDays? _days;

  /// The credit left on the key, once it is fetched (null for a key with no limit), and why it
  /// cannot be, if it cannot.
  ({double? left})? _credit;
  Object? _creditError;

  @override
  void initState() {
    super.initState();
    _readKey();
  }

  Future<void> _readKey() async {
    try {
      final key = await readOpenRouterKey();
      if (mounted) setState(() => _hasKey = key != null);
      if (key != null) {
        _fetchModels();
        _fetchUsage();
        _fetchCredit();
      }
    } on Object catch (error) {
      if (mounted) setState(() => _keyError = error);
    }
  }

  Future<void> _fetchModels() async {
    try {
      final models = await openRouterModels();
      if (mounted) {
        setState(() {
          _models = models;
          _modelsError = null;
        });
      }
    } on Object catch (error) {
      if (mounted) setState(() => _modelsError = error);
    }
  }

  Future<void> _fetchUsage() async {
    final now = studyNow();
    final days = await explainDays(
      user: _user,
      time: now.time,
      utcOffset: now.utcOffset,
      days: usageDays,
    );
    if (mounted) setState(() => _days = days);
  }

  Future<void> _fetchCredit() async {
    try {
      final left = await openRouterCredit();
      if (mounted) {
        setState(() {
          _credit = (left: left);
          _creditError = null;
        });
      }
    } on Object catch (error) {
      if (mounted) setState(() => _creditError = error);
    }
  }

  Future<void> _chooseModel() async {
    final models = _models;
    if (models == null) return;
    final id = await showDialog<String>(
      context: context,
      builder: (context) =>
          _ModelDialog(models: models, current: _settings.explainModel),
    );
    if (id != null) await _set('explain_model', id);
  }

  Future<void> _writeKey(String key) async {
    try {
      await writeOpenRouterKey(key);
    } on Object catch (error) {
      if (mounted) setState(() => _keyError = error);
      return;
    }
    await _readKey();
  }

  Future<void> _addKey() async {
    final key = await showDialog<String>(
      context: context,
      builder: (context) => const _KeyDialog(),
    );
    if (key == null || key.isEmpty) return;
    await _writeKey(key);
  }

  Future<void> _removeKey() async {
    await _writeKey('');
    if (mounted) {
      setState(() {
        _models = null;
        _credit = null;
      });
    }
  }

  Future<void> _set(String key, String value) async {
    await setSetting(user: _user, key: key, value: value);
    if (mounted) setState(() => _settings = settings(user: _user));
  }

  Future<void> _turn(String id, bool on) async {
    final packs = _packs;
    if (packs == null) return;
    final off = {..._settings.bundlesOff};
    on ? off.remove(id) : off.add(id);
    setState(() => _switching = true);
    try {
      await packs.apply(off);
      await _set('bundles_off', off.join(' '));
    } finally {
      if (mounted) setState(() => _switching = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final packs = _packs?.all ?? const <ContentPack>[];
    final muted = theme.textTheme.bodyMedium?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    final model = _models
        ?.where((m) => m.id == _settings.explainModel)
        .firstOrNull;
    return ListView(
      shrinkWrap: true,
      padding: const EdgeInsets.only(bottom: 8),
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 16, 16, 8),
          child: Text('Settings', style: theme.textTheme.titleLarge),
        ),
        _NumberSetting(
          title: 'New cards per day',
          value: _settings.newPerDay,
          onChanged: (value) => _set('new_per_day', '$value'),
        ),
        _NumberSetting(
          title: 'Review limit',
          subtitle:
              'Stop adding new cards when more reviews than this are due.',
          value: _settings.reviewLimit,
          onChanged: (value) => _set('review_limit', '$value'),
        ),
        _NumberSetting(
          title: 'Desired retention',
          subtitle:
              'How likely you are to remember a card when it’s due (70–99%). '
              'Higher means more reviews.',
          suffix: '%',
          value: (_settings.desiredRetention * 100).round(),
          min: 70,
          max: 99,
          onChanged: (value) =>
              _set('desired_retention', (value / 100).toStringAsFixed(2)),
        ),
        if (packs.isNotEmpty) ...[
          const Divider(),
          ListTile(
            title: Text('Content packs', style: theme.textTheme.titleSmall),
            subtitle: Text('Where example sentences come from.', style: muted),
          ),
          for (final pack in packs)
            SwitchListTile(
              value: !_settings.bundlesOff.contains(pack.info.id),
              onChanged: _switching ? null : (on) => _turn(pack.info.id, on),
              title: Text(pack.info.title),
              subtitle: Text(pack.info.version, style: muted),
            ),
        ],
        const Divider(),
        ListTile(
          title: Text('Explain', style: theme.textTheme.titleSmall),
          subtitle: Text(
            'Ask an AI model about the word on a study card, using your OpenRouter '
            'account.',
            style: muted,
          ),
        ),
        ListTile(
          title: const Text('OpenRouter key'),
          subtitle: Text(
            _keyError == null
                ? 'Stored securely on this device.'
                : 'Couldn’t access secure storage: $_keyError',
            style: _keyError == null
                ? muted
                : muted?.copyWith(color: theme.colorScheme.error),
          ),
          trailing: switch (_hasKey) {
            null => null,
            true => TextButton(
              onPressed: _removeKey,
              child: const Text('Remove'),
            ),
            false => TextButton(onPressed: _addKey, child: const Text('Add')),
          },
        ),
        if (_hasKey ?? false) ...[
          ListTile(
            title: const Text('Model'),
            subtitle: Text(switch ((model, _modelsError)) {
              (final model?, _) => '${model.name} · ${_prices(model)}',
              (null, final error?) => 'Couldn’t load models: $error',
              (null, null) when _models != null =>
                '${_settings.explainModel} is no longer available.',
              _ => _settings.explainModel,
            }, style: muted),
            trailing: TextButton(
              onPressed: _models == null ? null : _chooseModel,
              child: const Text('Change'),
            ),
          ),
          ListTile(
            title: const Text('Reasoning'),
            subtitle: Text(
              model != null && !model.reasoning
                  ? 'Not supported by this model.'
                  : 'Higher levels give better answers but cost more.',
              style: muted,
            ),
            trailing: DropdownButton<String>(
              value: _settings.explainReasoning ?? '',
              onChanged: model != null && !model.reasoning
                  ? null
                  : (effort) => _set('explain_reasoning', effort ?? ''),
              items: [
                for (final (value, label) in _efforts)
                  DropdownMenuItem(value: value, child: Text(label)),
              ],
            ),
          ),
          _CostSetting(
            value: _settings.explainMaxCost,
            onChanged: (cost) => _set('explain_max_cost', '$cost'),
          ),
          ListTile(
            title: const Text('Usage'),
            subtitle: Text(switch ((_credit, _creditError)) {
              ((left: final left?), _) =>
                '${formatCost(left)} credit remaining',
              ((left: null), _) => 'No credit limit on this key',
              (null, final error?) => 'Couldn’t load the credit: $error',
              _ => 'Loading…',
            }, style: muted),
            trailing: IconButton(
              tooltip: 'Refresh',
              icon: const Icon(Icons.refresh),
              onPressed: () {
                _fetchUsage();
                _fetchCredit();
              },
            ),
          ),
          if (_days case final days?)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
              child: UsageChart(days: days),
            ),
        ],
      ],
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

/// Asks for an OpenRouter key, in a field that hides it. Gives the key, or nothing on Cancel.
class _KeyDialog extends StatefulWidget {
  const _KeyDialog();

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
      title: const Text('OpenRouter key'),
      content: SizedBox(
        width: 400,
        child: TextField(
          controller: _text,
          autofocus: true,
          obscureText: true,
          autocorrect: false,
          enableSuggestions: false,
          onSubmitted: (_) => save(),
          decoration: const InputDecoration(hintText: 'sk-or-…'),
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

/// The reasoning efforts of the settings, as their values and their names: the empty value is
/// the model's own effort.
const _efforts = [
  ('', 'Model default'),
  ('none', 'None'),
  ('minimal', 'Minimal'),
  ('low', 'Low'),
  ('medium', 'Medium'),
  ('high', 'High'),
  ('xhigh', 'Extra high'),
];

/// The prices of `model`, per million tokens of input and of output.
String _prices(OpenRouterModel model) =>
    'Input ${formatCost(model.promptPrice * 1e6)}/M · '
    'Output ${formatCost(model.completionPrice * 1e6)}/M';

/// The cost cap of a request of Explain, in US dollars, in a small field. The cap applies when
/// the field loses focus or the user presses Enter; a cap that is not a positive number goes
/// back to the setting.
class _CostSetting extends StatefulWidget {
  const _CostSetting({required this.value, required this.onChanged});

  final double value;
  final void Function(double value) onChanged;

  @override
  State<_CostSetting> createState() => _CostSettingState();
}

class _CostSettingState extends State<_CostSetting> {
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
  void didUpdateWidget(_CostSetting old) {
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
    final value = double.tryParse(_text.text.trim());
    if (value == null || !value.isFinite || value <= 0) {
      _text.text = '${widget.value}';
    } else if (value != widget.value) {
      widget.onChanged(value);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return ListTile(
      title: const Text('Max cost per request'),
      subtitle: Text(
        'Answers stop when they reach this limit.',
        style: theme.textTheme.bodyMedium?.copyWith(
          color: theme.colorScheme.onSurfaceVariant,
        ),
      ),
      trailing: SizedBox(
        width: 100,
        child: TextField(
          controller: _text,
          focusNode: _focus,
          textAlign: TextAlign.end,
          keyboardType: const TextInputType.numberWithOptions(decimal: true),
          onSubmitted: (_) => _apply(),
          decoration: const InputDecoration(
            isDense: true,
            prefixText: r'$',
            border: OutlineInputBorder(borderRadius: BorderRadius.zero),
          ),
        ),
      ),
    );
  }
}

/// Chooses a model of OpenRouter, among `models`, with a search of their names and ids. Gives
/// the id of the model, or nothing on Cancel.
class _ModelDialog extends StatefulWidget {
  const _ModelDialog({required this.models, required this.current});

  final List<OpenRouterModel> models;
  final String current;

  @override
  State<_ModelDialog> createState() => _ModelDialogState();
}

class _ModelDialogState extends State<_ModelDialog> {
  String _query = '';

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final query = _query.trim().toLowerCase();
    final models = [
      for (final model in widget.models)
        if (model.name.toLowerCase().contains(query) ||
            model.id.toLowerCase().contains(query))
          model,
    ];
    return AlertDialog(
      title: const Text('Model'),
      content: SizedBox(
        width: 560,
        height: 520,
        child: Column(
          children: [
            TextField(
              autofocus: true,
              onChanged: (text) => setState(() => _query = text),
              decoration: const InputDecoration(
                hintText: 'Search',
                prefixIcon: Icon(Icons.search),
                isDense: true,
              ),
            ),
            const SizedBox(height: 8),
            Expanded(
              child: ListView.builder(
                itemCount: models.length,
                itemBuilder: (context, index) {
                  final model = models[index];
                  return ListTile(
                    selected: model.id == widget.current,
                    title: Text(model.name),
                    subtitle: Text(
                      '${model.id}\n${_prices(model)}',
                      style: theme.textTheme.bodySmall,
                    ),
                    isThreeLine: true,
                    onTap: () => Navigator.of(context).pop(model.id),
                  );
                },
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
      ],
    );
  }
}
