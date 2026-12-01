import 'package:flutter/material.dart';

import 'api_keys.dart';
import 'dictionary.dart';
import 'explain.dart';
import 'pack_dialogs.dart';
import 'rust/api.dart';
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
    icon: const Icon(Icons.settings_outlined, semanticLabel: 'Settings'),
    onPressed: () => openSettings(context),
  );
}

/// The settings of studying: the new cards of a day, the review limit, and the retention that the
/// schedule aims for; the content packs that give sentences; the keys of OpenRouter and Jimaku; and
/// Explain: the model, its reasoning, and what the key spent. A change applies at once. It sizes to its content, and scrolls in a smaller space.
class SettingsPanel extends StatefulWidget {
  const SettingsPanel({super.key});

  @override
  State<SettingsPanel> createState() => _SettingsPanelState();
}

class _SettingsPanelState extends State<SettingsPanel> {
  late final UserStore _user = UserScope.of(context);
  late Settings _settings = settings(user: _user);
  late final ContentPacks? _packs = DictionaryScope.packsOf(context);

  /// Whether there is an OpenRouter key.
  bool _hasKey = false;

  /// The models of OpenRouter, once they are fetched, and why they cannot be, if they cannot.
  List<OpenRouterModel>? _models;
  Object? _modelsError;

  /// The requests of Explain of the last days, from its log, once they are read.
  ExplainDays? _days;

  /// The credit left, once it is fetched, and why it cannot be, if it cannot.
  double? _credit;
  Object? _creditError;

  void _onKey(bool hasKey) {
    setState(() {
      _hasKey = hasKey;
      if (!hasKey) {
        _models = null;
        _credit = null;
      }
    });
    if (hasKey) {
      _fetchModels();
      _fetchUsage();
      _fetchCredit();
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
          _credit = left;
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

  Future<void> _set(String key, String value) async {
    await setSetting(user: _user, key: key, value: value);
    if (mounted) setState(() => _settings = settings(user: _user));
  }

  Future<void> _turn(String id, bool on) async {
    final off = {..._settings.bundlesOff};
    on ? off.remove(id) : off.add(id);
    await _set('bundles_off', off.join(' '));
    await _packs?.apply(off);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final packs = _packs;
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
          subtitle: 'No new cards while more reviews than this are due.',
          value: _settings.reviewLimit,
          onChanged: (value) => _set('review_limit', '$value'),
        ),
        _NumberSetting(
          title: 'Desired retention',
          suffix: '%',
          value: (_settings.desiredRetention * 100).round(),
          min: 70,
          max: 99,
          onChanged: (value) =>
              _set('desired_retention', (value / 100).toStringAsFixed(2)),
        ),
        if (packs != null) ...[
          const Divider(),
          const _Section('Content packs'),
          PackList(packs: packs, onTurn: _turn),
        ],
        const Divider(),
        const _Section('API keys'),
        ApiKeyTile(apiKey: ApiKey.openRouter, onChanged: _onKey),
        const ApiKeyTile(apiKey: ApiKey.jimaku),
        if (_hasKey) ...[
          const Divider(),
          const _Section('Explain'),
          ListTile(
            title: const Text('Model'),
            subtitle: switch (_modelsError) {
              final error? => Text(
                'Couldn’t load models: $error',
                style: muted,
              ),
              null when _models != null && model == null => Text(
                'No longer available.',
                style: muted,
              ),
              _ => null,
            },
            trailing: _Choice(
              // The id is no name, so it waits for the models.
              model?.name ??
                  (_models == null && _modelsError == null
                      ? ''
                      : _settings.explainModel),
              onTap: _models == null ? null : _chooseModel,
            ),
          ),
          ListTile(
            title: const Text('Reasoning'),
            subtitle: model != null && !model.reasoning
                ? Text('Not supported by this model.', style: muted)
                : null,
            trailing: DropdownButtonHideUnderline(
              child: DropdownButton<String>(
                value: _settings.explainReasoning ?? '',
                alignment: AlignmentDirectional.centerEnd,
                style: theme.textTheme.bodyLarge,
                focusColor: Colors.transparent,
                onChanged: model != null && !model.reasoning
                    ? null
                    : (effort) => _set('explain_reasoning', effort ?? ''),
                items: [
                  for (final (value, label) in _efforts)
                    DropdownMenuItem(value: value, child: Text(label)),
                ],
              ),
            ),
          ),
          ListTile(
            title: const Text('OpenRouter credit'),
            subtitle: switch (_creditError) {
              final error? => Text('Couldn’t load it: $error', style: muted),
              null => null,
            },
            trailing: switch (_credit) {
              final credit? => Text(
                '\$${credit.toStringAsFixed(2)}',
                style: theme.textTheme.bodyLarge,
              ),
              null => null,
            },
          ),
          if (_days case final days?)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 24, 8),
              child: UsageChart(days: days),
            ),
        ],
      ],
    );
  }
}

/// The title of a section of the settings.
class _Section extends StatelessWidget {
  const _Section(this.title);

  final String title;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(16, 8, 16, 4),
    child: Text(title, style: Theme.of(context).textTheme.titleSmall),
  );
}

/// A value that a tap changes, as a dropdown button shows one.
class _Choice extends StatelessWidget {
  const _Choice(this.value, {this.onTap});

  final String value;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return InkWell(
      onTap: onTap,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 300),
            child: Text(
              value,
              style: theme.textTheme.bodyLarge,
              softWrap: false,
              overflow: TextOverflow.fade,
            ),
          ),
          Icon(
            Icons.arrow_drop_down,
            color: onTap == null
                ? theme.disabledColor
                : theme.colorScheme.onSurfaceVariant,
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
