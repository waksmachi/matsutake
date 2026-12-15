import 'dart:io';
import 'dart:math' as math;

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'l10n.dart';
import 'api_keys.dart';
import 'dictionary.dart';
import 'packs.dart';
import 'rust/api.dart';

/// The opacity of the row of a pack that is off: that of Material's disabled content.
const _offOpacity = 0.38;

/// The cards of the content packs in the library, as the goals page has them: a rectangle with a
/// muted border, the pack's poster, its title, and its status. A tap opens its details.
class PackList extends StatelessWidget {
  const PackList({super.key, required this.packs});

  final ContentPacks packs;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: packs,
    builder: (context, _) => Column(
      children: [
        // The packs that are off come last, in their order.
        for (final item in [
          ...packs.items.where((item) => packs.isOn(item.id)),
          ...packs.items.where((item) => !packs.isOn(item.id)),
        ])
          // A pack that is off is greyed out, as a disabled card is, but still opens.
          Opacity(
            key: ValueKey(item.id),
            opacity: packs.isOn(item.id) ? 1 : _offOpacity,
            child: _PackCard(
              packs: packs,
              item: item,
              onTap: () =>
                  _show(context, (_) => PackDialog(packs: packs, id: item.id)),
            ),
          ),
      ],
    ),
  );
}

/// The card of a pack in the library.
class _PackCard extends StatelessWidget {
  const _PackCard({
    required this.packs,
    required this.item,
    required this.onTap,
  });

  final ContentPacks packs;
  final PackItem item;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Material(
        color: theme.colorScheme.surface,
        shape: Border.all(color: theme.colorScheme.outlineVariant),
        child: InkWell(
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
            child: Row(
              children: [
                PosterImage(packs: packs, id: item.id),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(item.title, style: theme.textTheme.titleMedium),
                      _PackStatus(packs: packs, item: item),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// The button below the packs that makes or opens a new one: as wide as their cards, its border,
/// its plus, and its label in the accent colour, so it stands out from the cards of the packs.
class NewPackTile extends StatelessWidget {
  const NewPackTile({super.key, required this.packs});

  final ContentPacks packs;

  @override
  Widget build(BuildContext context) {
    final accent = Theme.of(context).colorScheme.primary;
    return OutlinedButton.icon(
      onPressed: () => _show(context, (_) => AddSubtitlesDialog(packs: packs)),
      style: OutlinedButton.styleFrom(
        minimumSize: const Size.fromHeight(52),
        side: BorderSide(color: accent),
        foregroundColor: accent,
      ),
      icon: const Icon(Icons.add, size: 20),
      label: Text(context.l10n.newContentPack),
    );
  }
}

/// The poster of a pack in its row, or of its goal: the cover of its show, or an empty frame for a
/// pack with none.
class PosterImage extends StatelessWidget {
  const PosterImage({super.key, required this.packs, required this.id});

  static const double width = 40;

  /// AniList's covers are about 2:3.
  static const double height = 56;

  final ContentPacks packs;
  final String id;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: width,
    height: height,
    child: ClipRRect(
      borderRadius: BorderRadius.circular(4),
      child: ColoredBox(
        color: Theme.of(context).colorScheme.surfaceContainerHighest,
        child: ListenableBuilder(
          listenable: packs,
          builder: (context, _) => switch (packs.poster(id)) {
            final image? => Image(
              image: ResizeImage.resizeIfNeeded(
                (width * MediaQuery.devicePixelRatioOf(context)).round(),
                null,
                image,
              ),
              fit: BoxFit.cover,
              errorBuilder: (_, _, _) => const SizedBox.shrink(),
            ),
            null => const SizedBox.shrink(),
          },
        ),
      ),
    ),
  );
}

/// The posters of a pack's shows, of which a tap chooses the one that its row shows.
class _PosterChoice extends StatelessWidget {
  const _PosterChoice({required this.pack, required this.onChoose});

  final Pack pack;
  final void Function(int show) onChoose;

  static const double width = 60;
  static const double height = 90;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final shown =
        pack.posters.where((p) => p.anilistId == pack.poster).firstOrNull ??
        pack.posters.first;
    return SizedBox(
      height: height + 24,
      child: ListView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 12),
        children: [
          for (final poster in pack.posters)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4),
              child: Semantics(
                button: true,
                selected: poster == shown,
                label: context.l10n.poster,
                child: InkWell(
                  onTap: () => onChoose(poster.anilistId.toInt()),
                  borderRadius: BorderRadius.circular(6),
                  child: Container(
                    width: width,
                    height: height,
                    padding: const EdgeInsets.all(2),
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(
                        width: 2,
                        color: poster == shown
                            ? colors.primary
                            : Colors.transparent,
                      ),
                    ),
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(4),
                      child: Image.file(
                        File(poster.path),
                        fit: BoxFit.cover,
                        cacheWidth:
                            (width * MediaQuery.devicePixelRatioOf(context))
                                .round(),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

Future<T?> _show<T>(BuildContext context, WidgetBuilder builder) =>
    showDialog<T>(
      context: context,
      builder: (context) => Dialog(
        clipBehavior: Clip.antiAlias,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 600, maxHeight: 720),
          child: builder(context),
        ),
      ),
    );

TextStyle? _muted(BuildContext context) {
  final theme = Theme.of(context);
  return theme.textTheme.bodyMedium?.copyWith(
    color: theme.colorScheme.onSurfaceVariant,
  );
}

/// The name of the show in the name of a subtitle file: without its extension, its group, or its
/// episode and what follows.
@visibleForTesting
String showName(String file) {
  final name = file
      .replaceAll(RegExp(r'\.\w+$'), '')
      .replaceAll(RegExp(r'^\[[^\]]*\]\s*'), '');
  final show = name
      .replaceAll(
        RegExp(
          r'[\s._-]*(S\d+ ?E\d+|第\d+話| - \d+|\[\d+\]).*$',
          caseSensitive: false,
        ),
        '',
      )
      .trim();
  return show.isEmpty ? name : show;
}

/// What a pack holds, how its build goes, or why it stopped.
class _PackStatus extends StatelessWidget {
  const _PackStatus({required this.packs, required this.item});

  final ContentPacks packs;
  final PackItem item;

  @override
  Widget build(BuildContext context) {
    final muted = _muted(context);
    final build = item.build;
    if (build != null) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(build.label(context.l10n), style: muted),
          const SizedBox(height: 4),
          LinearProgressIndicator(value: build.fraction),
        ],
      );
    }
    final error = packs.error(item.id);
    final files = item.pack?.files;
    final waiting = files?.where((f) => f.sentences == null).length ?? 0;
    final size = packs.size(item.id);
    final l10n = context.l10n;
    final text = error != null
        ? errorText(l10n, error)
        : [
            if (size != null) l10n.sentenceCount(size),
            if (files != null && files.isEmpty) l10n.noSubtitleFiles,
            if (waiting > 0) l10n.filesNotBuilt(waiting),
          ].join(' · ');
    // With nothing to say, it takes no line, so the title is centred on the poster.
    if (text.isEmpty) return const SizedBox.shrink();
    return Text(
      text,
      style: error == null
          ? muted
          : muted?.copyWith(color: Theme.of(context).colorScheme.error),
    );
  }
}

/// The title of a dialog, with a way back or out.
class _Header extends StatelessWidget {
  const _Header(this.title, {this.onBack, this.busy = false, this.action});

  final String title;
  final VoidCallback? onBack;

  /// Whether the way back is closed for now.
  final bool busy;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(16, 12, 8, 4),
    child: Row(
      children: [
        if (onBack != null)
          IconButton(
            icon: Icon(Icons.arrow_back, semanticLabel: context.l10n.back),
            onPressed: busy ? null : onBack,
          ),
        Expanded(
          child: Text(
            title,
            style: Theme.of(context).textTheme.titleLarge,
            softWrap: false,
            overflow: TextOverflow.fade,
          ),
        ),
        ?action,
        IconButton(
          icon: Icon(Icons.close, semanticLabel: context.l10n.close),
          onPressed: () => Navigator.of(context).pop(),
        ),
      ],
    ),
  );
}

/// A pack: its subtitle files, which the user can add to and take from, or, for a pack that the app
/// did not make, what it says of itself.
class PackDialog extends StatefulWidget {
  const PackDialog({super.key, required this.packs, required this.id});

  final ContentPacks packs;
  final String id;

  @override
  State<PackDialog> createState() => _PackDialogState();
}

class _PackDialogState extends State<PackDialog> {
  Object? _error;

  /// Whether the pack's files can be added, marked for removal, and renamed.
  bool _editing = false;

  /// The files marked for removal, which Save removes.
  final Set<int> _removing = {};

  void _stopEditing() => setState(() {
    _editing = false;
    _removing.clear();
  });

  /// Asks whether to remove the marked files, and removes them.
  Future<void> _save() async {
    if (_removing.isEmpty) return _stopEditing();
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.removeFileCount(_removing.length)),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
          TextButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.remove),
          ),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    final files = [..._removing];
    await _guard(() async {
      await widget.packs.removeFiles(widget.id, files);
      if (mounted) _stopEditing();
    });
  }

  Future<void> _guard(Future<void> Function() action) async {
    setState(() => _error = null);
    try {
      await action();
    } on Object catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  Future<void> _add() => _show<void>(
    context,
    (_) => AddSubtitlesDialog(packs: widget.packs, packId: widget.id),
  );

  Future<void> _rename(String title) async {
    final name = await showDialog<String>(
      context: context,
      builder: (context) => _NameDialog(title),
    );
    if (name == null || name.isEmpty || name == title) return;
    await _guard(() => widget.packs.rename(widget.id, name));
  }

  Future<void> _delete(PackItem item) async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.deleteNamed(item.title)),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
          TextButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.delete),
          ),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    final navigator = Navigator.of(context);
    await _guard(() async {
      await widget.packs.delete(widget.id);
      if (mounted) navigator.pop();
    });
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.packs,
    builder: (context, _) {
      final item = widget.packs.item(widget.id);
      if (item == null) return const SizedBox.shrink();
      final pack = item.pack;
      return Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          _Header(
            item.title,
            action: pack == null || !_editing
                ? null
                : IconButton(
                    tooltip: context.l10n.rename,
                    icon: const Icon(Icons.edit_outlined),
                    onPressed: item.build == null
                        ? () => _rename(pack.title)
                        : null,
                  ),
          ),
          Flexible(
            child: ListView(
              shrinkWrap: true,
              children: pack == null
                  ? _about(context, item)
                  : _files(context, item, pack),
            ),
          ),
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: Text(
                errorText(context.l10n, error),
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ),
          Padding(
            padding: const EdgeInsets.all(8),
            child: Row(
              spacing: 8,
              children: [
                // Edit mode is for the pack's files, and its buttons take the room.
                if (!_editing) ?_use(item),
                const Spacer(),
                if (widget.packs.canDelete(item))
                  TextButton(
                    onPressed: item.build == null ? () => _delete(item) : null,
                    child: Text(context.l10n.delete),
                  ),
                if (pack != null && _editing) ...[
                  TextButton(
                    onPressed: _add,
                    child: Text(context.l10n.addFiles),
                  ),
                  TextButton(
                    onPressed: _stopEditing,
                    child: Text(context.l10n.cancel),
                  ),
                  FilledButton(
                    onPressed: item.build != null && _removing.isNotEmpty
                        ? null
                        : _save,
                    child: Text(context.l10n.save),
                  ),
                ] else if (pack != null)
                  TextButton(
                    onPressed: () => setState(() => _editing = true),
                    child: Text(context.l10n.edit),
                  ),
              ],
            ),
          ),
        ],
      );
    },
  );

  /// The checkbox that turns the pack's sentences on or off, once it has a bundle.
  Widget? _use(PackItem item) {
    if (item.bundle == null) return null;
    final on = widget.packs.isOn(item.id);
    void turn() => _guard(() async {
      final user = UserScope.of(context);
      // Only a pack whose sentences are in use can be a goal: its goal goes with them, once the
      // user agrees.
      if (on && !await _leaveGoal(user, item)) return;
      await widget.packs.turn(user, item.id, !on);
    });
    return InkWell(
      onTap: turn,
      borderRadius: BorderRadius.circular(20),
      child: Padding(
        padding: const EdgeInsetsDirectional.only(end: 12),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Checkbox(value: on, onChanged: (_) => turn()),
            Text(context.l10n.enabled),
          ],
        ),
      ),
    );
  }

  /// Asks before the sentences of a pack that is the goal stop being used, and if the user agrees,
  /// leaves them with no goal. Gives whether its sentences can stop.
  Future<bool> _leaveGoal(UserStore user, PackItem item) async {
    final all = await decks(user: user);
    final goal = all
        .where(
          (d) =>
              d.source == DeckSource.pack && d.sourceId == item.id && d.isGoal,
        )
        .firstOrNull;
    if (goal == null) return true;
    if (!mounted) return false;
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.stopUsingPack(item.title)),
        content: Text(context.l10n.stopUsingGoal),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(context.l10n.cancel),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(context.l10n.stopUsing),
          ),
        ],
      ),
    );
    if (sure != true) return false;
    await setGoal(user: user, deck: null);
    return true;
  }

  List<Widget> _about(BuildContext context, PackItem item) {
    final info = item.bundle!.info;
    final l10n = context.l10n;
    return [
      for (final (name, value) in [
        if (widget.packs.size(item.id) case final size?)
          (l10n.packSize, l10n.sentenceCount(size)),
        (l10n.packVersion, info.version),
        (l10n.packLicence, info.licence),
        (l10n.packSource, info.attribution),
      ])
        ListTile(
          title: Text(name),
          subtitle: Text(value, style: _muted(context)),
        ),
    ];
  }

  /// The button that marks the file `n` for removal, or takes the mark off.
  Widget _mark(int n, bool enabled) {
    final marked = _removing.contains(n);
    return IconButton(
      tooltip: marked ? context.l10n.undo : context.l10n.remove,
      icon: Icon(marked ? Icons.undo : Icons.remove_circle_outline),
      onPressed: enabled
          ? () =>
                setState(() => marked ? _removing.remove(n) : _removing.add(n))
          : null,
    );
  }

  List<Widget> _files(BuildContext context, PackItem item, Pack pack) {
    final build = item.build;
    final muted = _muted(context);
    final l10n = context.l10n;
    final unbuilt = pack.files.any((file) => file.sentences == null);
    return [
      ListTile(
        title: _PackStatus(packs: widget.packs, item: item),
        trailing: build != null
            ? TextButton(
                onPressed: build.stopping
                    ? null
                    : () => widget.packs.stop(widget.id),
                child: Text(l10n.stop),
              )
            : unbuilt || item.bundle == null && pack.files.isNotEmpty
            ? TextButton(
                onPressed: () => widget.packs.build(widget.id),
                child: Text(l10n.build),
              )
            : null,
      ),
      if (pack.posters.length > 1)
        _PosterChoice(
          pack: pack,
          onChoose: (show) =>
              _guard(() => widget.packs.choosePoster(widget.id, show)),
        ),
      const Divider(height: 1),
      for (final file in pack.files)
        ListTile(
          key: ValueKey(file.n),
          leading: SizedBox(width: 64, child: Text(file.label ?? '')),
          title: Text(
            file.name,
            style: _removing.contains(file.n.toInt())
                ? const TextStyle(decoration: TextDecoration.lineThrough)
                : null,
          ),
          subtitle: Text(
            [
              switch (file.sentences) {
                final n? => l10n.sentenceCount(n),
                null => l10n.captionsNotBuilt(file.captions),
              },
              if (file.jimakuEntry != null)
                file.jimakuFile == file.name || file.jimakuFile == null
                    ? l10n.fromJimaku
                    : l10n.fromJimakuIn(file.jimakuFile!),
            ].join(' · '),
            style: muted,
          ),
          trailing: _editing ? _mark(file.n.toInt(), build == null) : null,
        ),
    ];
  }
}

class _NameDialog extends StatefulWidget {
  const _NameDialog(this.name);

  final String name;

  @override
  State<_NameDialog> createState() => _NameDialogState();
}

class _NameDialogState extends State<_NameDialog> {
  late final TextEditingController _text = TextEditingController(
    text: widget.name,
  );

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    void save() => Navigator.of(context).pop(_text.text.trim());
    return AlertDialog(
      title: Text(context.l10n.name),
      content: SizedBox(
        width: 400,
        child: TextField(
          controller: _text,
          autofocus: true,
          onSubmitted: (_) => save(),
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

/// Picks items of a list: a click turns 1 on or off, and a click with Shift does the same to each
/// item from the one that was clicked last.
class RangePicker<T> {
  T? _last;

  void reset() => _last = null;

  /// Turns `item` of `items` on or off in `picked`.
  void pick(Set<T> picked, List<T> items, T item, {required bool on}) {
    final at = items.indexOf(item);
    final last = _last;
    var from = at;
    if (last != null && HardwareKeyboard.instance.isShiftPressed) {
      final i = items.indexOf(last);
      if (i >= 0) from = i;
    }
    final range = items.getRange(math.min(from, at), math.max(from, at) + 1);
    on ? picked.addAll(range) : picked.removeAll(range);
    _last = item;
  }
}

/// A file to choose, in 1 compact row.
class _FileRow extends StatelessWidget {
  const _FileRow({
    required this.name,
    required this.detail,
    required this.value,
    this.onChanged,
  });

  final String name;
  final String detail;
  final bool value;

  /// Null for a file that cannot be chosen.
  final void Function(bool on)? onChanged;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final onChanged = this.onChanged;
    return ListTileTheme.merge(
      minVerticalPadding: 2,
      minTileHeight: 32,
      horizontalTitleGap: 8,
      child: CheckboxListTile(
        dense: true,
        visualDensity: const VisualDensity(vertical: -4),
        materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
        controlAffinity: ListTileControlAffinity.leading,
        contentPadding: const EdgeInsets.symmetric(horizontal: 16),
        value: value,
        onChanged: onChanged == null ? null : (on) => onChanged(on ?? false),
        title: Text(
          name,
          style: theme.textTheme.bodyMedium?.copyWith(
            color: onChanged == null ? theme.disabledColor : null,
          ),
        ),
        secondary: Text(
          detail,
          style: theme.textTheme.bodySmall?.copyWith(
            color: theme.colorScheme.onSurfaceVariant,
          ),
        ),
      ),
    );
  }
}

/// A download of files of Jimaku, and how far it has come.
class _Download {
  _Download(this._sizes);

  final List<int> _sizes;
  final BuildCancel cancel = newBuildCancel();
  late List<DownloadState> states = List.filled(
    _sizes.length,
    DownloadState.queued,
  );
  int done = 0;
  bool stopped = false;

  int get _total => _sizes.fold(0, (sum, size) => sum + size);

  String label(AppLocalizations l10n) {
    if (states.contains(DownloadState.waiting) &&
        !states.contains(DownloadState.active)) {
      return l10n.jimakuRateLimit;
    }
    final files = states.where((s) => s == DownloadState.done).length;
    return [
      l10n.downloadedFiles(files, _sizes.length),
      l10n.downloadedBytes(_bytes(l10n, done), _bytes(l10n, _total)),
    ].join(' · ');
  }

  void stop() {
    stopped = true;
    cancelBuild(cancel: cancel);
  }
}

/// A bar with a segment for each file of a download, which shows whether it has started and whether
/// it is done.
class DownloadBar extends StatelessWidget {
  const DownloadBar(this.states, {super.key});

  final List<DownloadState> states;

  @override
  Widget build(BuildContext context) => CustomPaint(
    size: Size.infinite,
    painter: _DownloadPainter(states, Theme.of(context).colorScheme),
  );
}

class _DownloadPainter extends CustomPainter {
  const _DownloadPainter(this.states, this.colors);

  final List<DownloadState> states;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
    final gap = math.min(2.0, size.width / states.length / 4);
    final step = (size.width + gap) / states.length;
    for (final (i, state) in states.indexed) {
      final color = switch (state) {
        DownloadState.queued => colors.outlineVariant,
        DownloadState.active || DownloadState.waiting => Color.lerp(
          colors.outlineVariant,
          colors.primary,
          0.5,
        )!,
        DownloadState.done => colors.primary,
      };
      canvas.drawRect(
        Rect.fromLTWH(i * step, 0, step - gap, size.height),
        Paint()..color = color,
      );
    }
  }

  @override
  bool shouldRepaint(_DownloadPainter old) =>
      old.states != states || old.colors != colors;
}

String _bytes(AppLocalizations l10n, int n) => n < 1024 * 1024
    ? l10n.sizeKb((n / 1024).ceil())
    : l10n.sizeMb((n / 1024 / 1024).toStringAsFixed(1));

/// A file that the user picked.
typedef PickedFile = ({
  String name,
  String? path,
  Future<Uint8List> Function() read,
});

enum _Step { origin, search, entry, confirm }

/// Adds subtitle files to the pack `packId`, or makes a new pack: of subtitle files, or by opening a
/// pack file.
class AddSubtitlesDialog extends StatefulWidget {
  const AddSubtitlesDialog({
    super.key,
    required this.packs,
    this.packId,
    this.pickFiles = _pick,
  });

  final ContentPacks packs;

  /// The pack to add to, or null for a new one.
  final String? packId;

  /// Lets the user pick files with one of the extensions.
  final Future<List<PickedFile>> Function(List<String> extensions) pickFiles;

  static Future<List<PickedFile>> _pick(List<String> extensions) async {
    final files = await FilePicker.pickFiles(
      type: FileType.custom,
      allowedExtensions: extensions,
    );
    return [
      for (final file in files)
        (name: file.name, path: file.path, read: file.readAsBytes),
    ];
  }

  @override
  State<AddSubtitlesDialog> createState() => _AddSubtitlesDialogState();
}

class _AddSubtitlesDialogState extends State<AddSubtitlesDialog> {
  _Step _step = _Step.origin;
  bool _busy = false;
  Object? _error;

  // Jimaku
  final TextEditingController _query = TextEditingController();
  final TextEditingController _filter = TextEditingController();
  List<JimakuEntry>? _entries;

  /// The entry of the files, and its name if it is known.
  ({int id, String? name, int? anilist})? _entry;
  List<JimakuFile> _entryFiles = const [];
  final Set<JimakuFile> _chosen = {};

  /// The download of the chosen files, while it runs.
  _Download? _downloading;
  final RangePicker<JimakuFile> _chosenPicker = RangePicker();

  // Confirmation
  final TextEditingController _title = TextEditingController();

  /// The files to add, what they should cost, and which others are left out.
  List<SubtitleFile> _files = const [];
  String Function(AppLocalizations l10n)? _leftOut;

  Pack? get _pack => switch (widget.packId) {
    final id? => widget.packs.item(id)?.pack,
    null => null,
  };

  @override
  void dispose() {
    _downloading?.stop();
    _query.dispose();
    _filter.dispose();
    _title.dispose();
    super.dispose();
  }

  Future<void> _guard(Future<void> Function() action) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
    } on Object catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// The key, which the user is asked for if there is none.
  Future<String?> _key(ApiKey key) async {
    final kept = await key.read();
    if (kept != null || !mounted) return kept;
    return await askForKey(context, key) ? key.read() : null;
  }

  Future<void> _openPackFile() => _guard(() async {
    final picked = await widget.pickFiles(const ['db']);
    final path = picked.firstOrNull?.path;
    if (path == null) return;
    await widget.packs.open(path);
    if (mounted) Navigator.of(context).pop();
  });

  Future<void> _pickSubtitles() => _guard(() async {
    final picked = await widget.pickFiles(const ['srt', 'ass', 'ssa', 'zip']);
    if (picked.isEmpty) return;
    final files = <SubtitleFile>[];
    for (final file in picked) {
      files.addAll(
        await readSubtitles(name: file.name, bytes: await file.read()),
      );
    }
    _entry = null;
    await _confirm(files, title: showName(picked.first.name));
  });

  Future<void> _startJimaku() => _guard(() async {
    final key = await _key(ApiKey.jimaku);
    if (key == null || !mounted) return;
    setState(() => _step = _Step.search);
    final entry = _pack?.jimakuEntry;
    if (entry != null) {
      final show = _pack!.files
          .where((file) => file.jimakuEntry == entry)
          .firstOrNull
          ?.anilistId;
      await _loadEntry(entry.toInt(), null, show?.toInt());
    }
  });

  Future<void> _search() => _guard(() async {
    final key = await _key(ApiKey.jimaku);
    final query = _query.text.trim();
    if (key == null || query.isEmpty) return;
    final entries = await jimakuSearch(key: key, query: query);
    if (mounted) setState(() => _entries = entries);
  });

  Future<void> _loadEntry(int id, String? name, int? anilist) async {
    final key = await _key(ApiKey.jimaku);
    if (key == null) return;
    final files = await jimakuFiles(key: key, entry: id);
    if (!mounted) return;
    setState(() {
      _entry = (id: id, name: name, anilist: anilist);
      _entryFiles = files;
      _chosen.clear();
      _chosenPicker.reset();
      _filter.clear();
      _step = _Step.entry;
    });
  }

  Future<void> _download() => _guard(() async {
    final key = await _key(ApiKey.jimaku);
    if (key == null || !mounted) return;
    final chosen = _entryFiles.where(_chosen.contains).toList();
    final download = _Download([for (final file in chosen) file.size.toInt()]);
    setState(() => _downloading = download);
    List<SubtitleFile>? files;
    try {
      await for (final p in jimakuDownload(
        key: key,
        entry: _entry!.id,
        anilistId: _entry!.anilist,
        files: chosen,
        cancel: download.cancel,
      )) {
        files = p.files;
        if (!mounted) return;
        setState(() {
          download.done = p.done.toInt();
          download.states = p.states;
        });
      }
    } on Object {
      if (!download.stopped) rethrow;
    } finally {
      if (mounted) setState(() => _downloading = null);
    }
    if (files != null && mounted) {
      await _confirm(files, title: _entry!.name ?? '');
    }
  });

  /// Asks whether to add the files: those with Japanese captions that the pack does not have, and of
  /// each episode, the 1 with the most captions.
  Future<void> _confirm(
    List<SubtitleFile> files, {
    required String title,
  }) async {
    final what = await inspectSubtitles(files: files);
    if (!mounted) return;
    final order = [for (var i = 0; i < files.length; i++) i]
      ..sort((a, b) => what[b].captions.compareTo(what[a].captions));
    final had = {...?_pack?.files.map((file) => file.hash)};
    final labels = {...?_pack?.files.map((file) => file.label)}..remove(null);
    final hashes = <String>{};
    final added = <int>[];
    var silent = 0, old = 0, repeats = 0;
    for (final i in order) {
      final InspectedFile(:captions, :hash, :label) = what[i];
      if (captions == 0) {
        silent++;
      } else if (had.contains(hash)) {
        old++;
      } else if (!hashes.add(hash) || (label != null && !labels.add(label))) {
        repeats++;
      } else {
        added.add(i);
      }
    }
    added.sort((a, b) => files[a].name.compareTo(files[b].name));
    String? leftOut(AppLocalizations l10n) {
      final files = [
        if (silent > 0) l10n.filesWithNoJapanese(silent),
        if (old > 0) l10n.filesInPack(old),
        if (repeats > 0) l10n.duplicateEpisodes(repeats),
      ];
      return files.isEmpty ? null : l10n.leftOut(files.join(', '));
    }

    setState(() {
      _leftOut = silent + old + repeats == 0 ? null : (l10n) => leftOut(l10n)!;
      if (added.isEmpty) {
        _error = AppError(
          files.isEmpty ? (l10n) => l10n.noSubtitleFilesFound : _leftOut!,
        );
        return;
      }
      _files = [for (final i in added) files[i]];
      _title.text = title;
      _step = _Step.confirm;
    });
  }

  Future<void> _start() => _guard(() async {
    final untitled = context.l10n.untitled;
    if (await _key(ApiKey.openRouter) == null) return;
    final id = widget.packId;
    if (id != null) {
      await widget.packs.addFiles(id, _files);
    } else {
      final title = _title.text.trim();
      await widget.packs.create(
        title: title.isEmpty ? untitled : title,
        jimakuEntry: _entry?.id,
        files: _files,
      );
    }
    if (mounted) Navigator.of(context).pop();
  });

  VoidCallback? get _back => switch (_step) {
    _Step.origin => null,
    _Step.search => () => _go(_Step.origin),
    _Step.entry => () => _go(_Step.search),
    _Step.confirm => () => _go(_entry != null ? _Step.entry : _Step.origin),
  };

  void _go(_Step step) => setState(() {
    _step = step;
    _error = null;
  });

  @override
  Widget build(BuildContext context) => ConstrainedBox(
    constraints: BoxConstraints(
      maxWidth: _step == _Step.confirm ? 400 : double.infinity,
    ),
    child: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        _header(),
        SizedBox(
          height: 4,
          child: switch (_downloading) {
            final download? => DownloadBar(download.states),
            null when _busy => const LinearProgressIndicator(),
            null => null,
          },
        ),
        Flexible(
          child: ListView(
            shrinkWrap: true,
            padding: const EdgeInsets.symmetric(vertical: 8),
            children: switch (_step) {
              _Step.origin => _originStep(context),
              _Step.search => _searchStep(context),
              _Step.entry => _entryStep(context),
              _Step.confirm => _confirmStep(context),
            },
          ),
        ),
        if (_error case final error?)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
            child: Text(
              errorText(context.l10n, error),
              style: TextStyle(color: Theme.of(context).colorScheme.error),
            ),
          ),
        if (_step == _Step.entry || _step == _Step.confirm)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.end,
              spacing: 8,
              children: _step == _Step.entry
                  ? _entryActions(context)
                  : _confirmActions(context),
            ),
          ),
      ],
    ),
  );

  Widget _header() {
    final adds = widget.packId != null;
    final l10n = context.l10n;
    if (_step == _Step.confirm) {
      return _Header(
        adds ? l10n.addFileCount(_files.length) : l10n.createPackQuestion,
      );
    }
    return _Header(
      adds ? l10n.addSubtitleFiles : l10n.newContentPack,
      onBack: _back,
      busy: _busy,
    );
  }

  List<Widget> _entryActions(BuildContext context) => switch (_downloading) {
    final download? => [
      Expanded(
        child: Text(download.label(context.l10n), style: _muted(context)),
      ),
      TextButton(onPressed: download.stop, child: Text(context.l10n.cancel)),
    ],
    null => [
      FilledButton(
        onPressed: _busy || _chosen.isEmpty ? null : _download,
        child: Text(context.l10n.next),
      ),
    ],
  };

  List<Widget> _confirmActions(BuildContext context) => [
    TextButton(onPressed: _busy ? null : _back, child: Text(context.l10n.back)),
    FilledButton(
      onPressed: _busy ? null : _start,
      child: Text(
        widget.packId == null ? context.l10n.create : context.l10n.add,
      ),
    ),
  ];

  List<Widget> _originStep(BuildContext context) {
    Widget choice(IconData icon, String title, VoidCallback onTap) => ListTile(
      leading: Icon(icon),
      title: Text(title),
      onTap: _busy ? null : onTap,
    );
    return [
      choice(Icons.search, context.l10n.fromJimaku, _startJimaku),
      choice(
        Icons.subtitles_outlined,
        context.l10n.fromSubtitleFiles,
        _pickSubtitles,
      ),
      if (widget.packId == null)
        choice(Icons.folder_open, context.l10n.openContentPack, _openPackFile),
    ];
  }

  List<Widget> _searchStep(BuildContext context) => [
    Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16),
      child: TextField(
        controller: _query,
        textAlignVertical: TextAlignVertical.center,
        autofocus: true,
        decoration: InputDecoration(
          hintText: context.l10n.searchJimaku,
          prefixIcon: const Icon(Icons.search),
          isDense: true,
        ),
        onSubmitted: (_) => _search(),
      ),
    ),
    for (final entry in _entries ?? const <JimakuEntry>[])
      ListTile(
        dense: true,
        visualDensity: const VisualDensity(vertical: -3),
        title: Text(
          entry.englishName ?? entry.name,
          style: Theme.of(context).textTheme.bodyLarge,
        ),
        subtitle: Text(
          entry.japaneseName ?? entry.name,
          style: _muted(context),
        ),
        onTap: _busy
            ? null
            : () => _guard(
                () => _loadEntry(
                  entry.id.toInt(),
                  entry.englishName ?? entry.name,
                  entry.anilistId?.toInt(),
                ),
              ),
      ),
    if (_entries?.isEmpty ?? false)
      Padding(
        padding: const EdgeInsets.all(16),
        child: Text(context.l10n.nothingFound, style: _muted(context)),
      ),
  ];

  List<Widget> _entryStep(BuildContext context) {
    final filter = _filter.text.trim().toLowerCase();
    final shown = _entryFiles
        .where((f) => f.name.toLowerCase().contains(filter))
        .toList();
    return [
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
        child: TextField(
          controller: _filter,
          textAlignVertical: TextAlignVertical.center,
          decoration: InputDecoration(
            hintText: context.l10n.filter,
            prefixIcon: const Icon(Icons.filter_list),
            isDense: true,
          ),
          onChanged: (_) => setState(() {}),
        ),
      ),
      if (_entryFiles.isEmpty)
        Padding(
          padding: const EdgeInsets.all(16),
          child: Text(context.l10n.noFilesForShow, style: _muted(context)),
        ),
      for (final file in shown)
        _FileRow(
          name: file.name,
          detail: _bytes(context.l10n, file.size.toInt()),
          value: _chosen.contains(file),
          onChanged: _busy
              ? null
              : (on) => setState(
                  () => _chosenPicker.pick(_chosen, shown, file, on: on),
                ),
        ),
    ];
  }

  List<Widget> _confirmStep(BuildContext context) {
    final leftOut = _leftOut;
    return [
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: 16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 12,
          children: [
            if (widget.packId == null)
              TextField(
                controller: _title,
                decoration: InputDecoration(
                  labelText: context.l10n.name,
                  isDense: true,
                ),
                onSubmitted: (_) => _busy ? null : _start(),
              ),
            Text(context.l10n.fileCount(_files.length)),
            if (leftOut != null)
              Text(leftOut(context.l10n), style: _muted(context)),
          ],
        ),
      ),
    ];
  }
}
