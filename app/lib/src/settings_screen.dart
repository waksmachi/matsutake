import 'package:flutter/material.dart';

import 'l10n.dart';
import 'api_keys.dart';
import 'dictionary.dart';
import 'explain.dart';
import 'heatmap.dart' show shortDate;
import 'rust/api.dart';
import 'study_screen.dart' show studyNow;
import 'usage_chart.dart';

/// Opens the settings in a dialog at the centre of the screen, over the screen grayed out. A tap
/// outside or Escape closes it. The future completes when it closes.
Future<void> openSettings(BuildContext context) => showDialog<void>(
  context: context,
  builder: (context) => Dialog(
    clipBehavior: Clip.antiAlias,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 520, maxHeight: 720),
      child: const SettingsPanel(),
    ),
  ),
);

/// The gear that opens the settings, at the right of the bar of every screen. It never takes the
/// focus, so the screen gets back what had it, such as the keys of a study session. `onClosed`
/// runs when the settings close.
class SettingsButton extends StatefulWidget {
  const SettingsButton({super.key, this.onClosed});

  final VoidCallback? onClosed;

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
    icon: Icon(Icons.settings_outlined, semanticLabel: context.l10n.settings),
    onPressed: () async {
      await openSettings(context);
      widget.onClosed?.call();
    },
  );
}

/// The settings of studying: the new cards of a day, the review limit, and the retention that the
/// schedule aims for; the keys of OpenRouter and Jimaku; and Explain: the model, its reasoning, and what the key spent. A change applies at once. It sizes to its content, and scrolls in a smaller space.
class SettingsPanel extends StatefulWidget {
  const SettingsPanel({super.key});

  @override
  State<SettingsPanel> createState() => _SettingsPanelState();
}

class _SettingsPanelState extends State<SettingsPanel> {
  late final UserStore _user = UserScope.of(context);
  late Settings _settings = settings(user: _user);

  /// Whether there is an OpenRouter key.
  bool _hasKey = false;

  /// The models of OpenRouter, once they are fetched, and why they cannot be, if they cannot.
  List<OpenRouterModel>? _models;
  Object? _modelsError;

  /// The requests of Explain of the last days, from its log, once they are read.
  ExplainDays? _days;

  /// What the app has spent in all, and what each content pack's builds cost, once they are read.
  double? _spent;
  List<PackCost>? _packCosts;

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
    final spentInAll = await spent(user: _user);
    final costs = await packCosts(user: _user);
    if (mounted) {
      setState(() {
        _days = days;
        _spent = spentInAll;
        _packCosts = costs;
      });
    }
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

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final l10n = context.l10n;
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
          child: Text(l10n.settings, style: theme.textTheme.titleLarge),
        ),
        _NumberSetting(
          title: l10n.newPerDay,
          value: _settings.newPerDay,
          onChanged: (value) => _set('new_per_day', '$value'),
        ),
        _NumberSetting(
          title: l10n.reviewLimit,
          subtitle: l10n.reviewLimitNote,
          value: _settings.reviewLimit,
          onChanged: (value) => _set('review_limit', '$value'),
        ),
        _NumberSetting(
          title: l10n.desiredRetention,
          suffix: '%',
          value: (_settings.desiredRetention * 100).round(),
          min: 70,
          max: 99,
          onChanged: (value) =>
              _set('desired_retention', (value / 100).toStringAsFixed(2)),
        ),
        const Divider(),
        _Section(l10n.apiKeys),
        ApiKeyTile(apiKey: ApiKey.openRouter, onChanged: _onKey),
        const ApiKeyTile(apiKey: ApiKey.jimaku),
        if (_hasKey) ...[
          const Divider(),
          _Section(l10n.explain, feature: l10n.explain),
          ListTile(
            title: Text(l10n.model),
            subtitle: switch (_modelsError) {
              final error? => Text(
                l10n.modelsFailed(errorText(l10n, error)),
                style: muted,
              ),
              null when _models != null && model == null => Text(
                l10n.modelGone,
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
            title: Text(l10n.reasoning),
            subtitle: model != null && !model.reasoning
                ? Text(l10n.reasoningUnsupported, style: muted)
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
                  for (final (value, label) in _efforts(l10n))
                    DropdownMenuItem(value: value, child: Text(label)),
                ],
              ),
            ),
          ),
          const Divider(),
          _Section(l10n.spendingSummary),
          // Boxes with one gap between them, that end where the rows of the settings do.
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 24, 8),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 12,
              children: [
                Row(
                  spacing: 12,
                  children: [
                    Expanded(
                      child: _Figure(
                        label: l10n.spent,
                        value: _spent == null ? null : formatCost(_spent!),
                      ),
                    ),
                    Expanded(
                      child: _Figure(
                        label: l10n.credit,
                        value: _credit == null
                            ? null
                            : '\$${_credit!.toStringAsFixed(2)}',
                      ),
                    ),
                  ],
                ),
                if (_creditError case final error?)
                  Text(l10n.creditFailed(errorText(l10n, error)), style: muted),
                if (_days case final days?)
                  _Box(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: 12,
                      children: [
                        Text.rich(
                          featureText(
                            l10n.explainChart(l10n.explain),
                            l10n.explain,
                          ),
                          style: theme.textTheme.titleSmall,
                        ),
                        UsageChart(days: days),
                      ],
                    ),
                  ),
                if (_packCosts case final costs? when costs.isNotEmpty)
                  _Box(child: _PackCosts(costs: costs)),
              ],
            ),
          ),
        ],
      ],
    );
  }
}

/// A table of what the builds of each content pack cost, the pack built last first, with the date of
/// its last build. A pack that was deleted keeps its row.
class _PackCosts extends StatelessWidget {
  const _PackCosts({required this.costs});

  final List<PackCost> costs;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final l10n = context.l10n;
    final packs = DictionaryScope.packsOf(context);
    final body = theme.textTheme.bodyMedium;
    final muted = body?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final head = theme.textTheme.labelMedium?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    // Digits of one width, so that the costs line up.
    const figures = [FontFeature.tabularFigures()];
    // The last column, of costs, ends at the edge of the table.
    Widget cell(String text, TextStyle? style, {bool end = false}) => Padding(
      padding: EdgeInsetsDirectional.only(top: 8, bottom: 8, end: end ? 0 : 16),
      child: Text(
        text,
        textAlign: end ? TextAlign.end : TextAlign.start,
        style: end ? style?.copyWith(fontFeatures: figures) : style,
      ),
    );
    return Table(
      columnWidths: const {
        0: FlexColumnWidth(),
        1: IntrinsicColumnWidth(),
        2: IntrinsicColumnWidth(),
      },
      defaultVerticalAlignment: TableCellVerticalAlignment.middle,
      border: TableBorder(
        horizontalInside: BorderSide(color: theme.colorScheme.outlineVariant),
      ),
      children: [
        TableRow(
          children: [
            cell(l10n.packColumn, head),
            cell(l10n.lastBuiltColumn, head),
            cell(l10n.costColumn, head, end: true),
          ],
        ),
        for (final cost in costs)
          TableRow(
            children: [
              cell(packs?.item(cost.pack)?.title ?? l10n.deletedPack, body),
              cell(
                shortDate(
                  l10n,
                  DateTime.fromMillisecondsSinceEpoch(cost.last.toInt() * 1000),
                ),
                muted,
              ),
              cell(formatCost(cost.cost), body, end: true),
            ],
          ),
      ],
    );
  }
}

/// A figure of the spending summary in a box: what it is, and its value once it is known.
class _Figure extends StatelessWidget {
  const _Figure({required this.label, required this.value});

  final String label;
  final String? value;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return _Box(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: 4,
        children: [
          Text(
            label,
            style: theme.textTheme.labelMedium?.copyWith(
              color: theme.colorScheme.onSurfaceVariant,
            ),
          ),
          Text(
            value ?? '',
            style: theme.textTheme.titleLarge?.copyWith(
              fontFeatures: const [FontFeature.tabularFigures()],
            ),
          ),
        ],
      ),
    );
  }
}

/// A box of the spending summary: an outline, square as the cards of the app are, around `child`.
class _Box extends StatelessWidget {
  const _Box({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
    decoration: BoxDecoration(
      border: Border.all(color: Theme.of(context).colorScheme.outlineVariant),
    ),
    child: child,
  );
}

/// The title of a section of the settings.
class _Section extends StatelessWidget {
  const _Section(this.title, {this.feature});

  final String title;

  /// The name of a feature in the title, which is in italics.
  final String? feature;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(16, 8, 16, 4),
    child: Text.rich(
      featureText(title, feature ?? ''),
      style: Theme.of(context).textTheme.titleSmall,
    ),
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
List<(String, String)> _efforts(AppLocalizations l10n) => [
  ('', l10n.effortDefault),
  ('none', l10n.effortNone),
  ('minimal', l10n.effortMinimal),
  ('low', l10n.effortLow),
  ('medium', l10n.effortMedium),
  ('high', l10n.effortHigh),
  ('xhigh', l10n.effortExtraHigh),
];

/// The prices of `model`, per million tokens of input and of output.
String _prices(AppLocalizations l10n, OpenRouterModel model) =>
    l10n.modelPrices(
      formatCost(model.promptPrice * 1e6),
      formatCost(model.completionPrice * 1e6),
    );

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
      title: Text(context.l10n.model),
      content: SizedBox(
        width: 560,
        height: 520,
        child: Column(
          children: [
            TextField(
              autofocus: true,
              onChanged: (text) => setState(() => _query = text),
              decoration: InputDecoration(
                hintText: context.l10n.searchHint,
                prefixIcon: const Icon(Icons.search),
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
                      '${model.id}\n${_prices(context.l10n, model)}',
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
          child: Text(context.l10n.cancel),
        ),
      ],
    );
  }
}
