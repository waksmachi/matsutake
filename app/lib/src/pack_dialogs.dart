import 'dart:io';
import 'dart:math' as math;

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'api_keys.dart';
import 'explain.dart' show formatCost;
import 'packs.dart';
import 'rust/api.dart';

/// The list of content packs in the settings. A pack opens to its details, and the last row makes
/// or opens a new one.
class PackList extends StatelessWidget {
  const PackList({super.key, required this.packs, required this.onTurn});

  final ContentPacks packs;

  /// Turns a pack on or off.
  final void Function(String id, bool on) onTurn;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: packs,
    builder: (context, _) => Column(
      children: [
        for (final item in packs.items)
          ListTile(
            key: ValueKey(item.id),
            leading: _Poster(packs: packs, id: item.id),
            title: Text(item.title),
            subtitle: _PackStatus(packs: packs, item: item),
            trailing: item.bundle == null
                ? const _Trailing(Icon(Icons.chevron_right))
                : _Trailing(
                    Switch(
                      value: packs.isOn(item.id),
                      onChanged: (on) => onTurn(item.id, on),
                    ),
                  ),
            onTap: () =>
                _show(context, (_) => PackDialog(packs: packs, id: item.id)),
          ),
        if (packs.folders != null)
          ListTile(
            leading: const SizedBox(width: _Poster.width),
            title: const Text('New content pack'),
            textColor: Theme.of(context).colorScheme.primary,
            iconColor: Theme.of(context).colorScheme.primary,
            trailing: const _Trailing(Icon(Icons.add)),
            onTap: () =>
                _show(context, (_) => AddSubtitlesDialog(packs: packs)),
          ),
      ],
    ),
  );
}

/// The poster of a pack in its row: the cover of its show, or an empty frame for a pack with none.
class _Poster extends StatelessWidget {
  const _Poster({required this.packs, required this.id});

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
        child: FutureBuilder(
          future: packs.poster(id),
          builder: (context, snapshot) => switch (snapshot.data) {
            final path? => Image.file(
              File(path),
              fit: BoxFit.cover,
              cacheWidth: (width * MediaQuery.devicePixelRatioOf(context))
                  .round(),
              errorBuilder: (_, _, _) => const SizedBox.shrink(),
            ),
            null => const SizedBox.shrink(),
          },
        ),
      ),
    ),
  );
}

/// The end of a row of the list, as wide as a switch, so that the icons are in line with the switches.
class _Trailing extends StatelessWidget {
  const _Trailing(this.child);

  final Widget child;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: 60,
    child: Center(widthFactor: 1, heightFactor: 1, child: child),
  );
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

String _count(int n, String thing) {
  final digits = '$n'.replaceAllMapped(
    RegExp(r'(?<=\d)(?=(\d{3})+$)'),
    (_) => ',',
  );
  return '$digits ${n == 1 ? thing : '${thing}s'}';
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
          Text(build.label, style: muted),
          const SizedBox(height: 4),
          LinearProgressIndicator(value: build.fraction),
        ],
      );
    }
    final error = packs.error(item.id);
    final files = item.pack?.files;
    final waiting = files?.where((f) => f.sentences == null).length ?? 0;
    final size = packs.size(item.id);
    return Text(
      error ??
          [
            if (files != null && files.isNotEmpty) _count(files.length, 'file'),
            if (size != null) _count(size, 'sentence'),
            if (files != null && files.isEmpty) 'No subtitle files',
            if (waiting > 0) '$waiting not built',
          ].join(' · '),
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
            icon: const Icon(Icons.arrow_back, semanticLabel: 'Back'),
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
          icon: const Icon(Icons.close, semanticLabel: 'Close'),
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
  String? _error;

  Future<void> _guard(Future<void> Function() action) async {
    setState(() => _error = null);
    try {
      await action();
    } on Object catch (error) {
      if (mounted) setState(() => _error = errorText(error));
    }
  }

  Future<void> _add(SubtitleOrigin origin) => _show<void>(
    context,
    (_) => AddSubtitlesDialog(
      packs: widget.packs,
      packId: widget.id,
      origin: origin,
    ),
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
    final cost = item.pack?.cost ?? 0;
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Delete ${item.title}?'),
        content: cost < 0.005
            ? null
            : Text('Rebuilding it would cost about ${formatCost(cost)}.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          TextButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Delete'),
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
            action: pack == null
                ? null
                : IconButton(
                    tooltip: 'Rename',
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
                error,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ),
          Padding(
            padding: const EdgeInsets.all(8),
            child: OverflowBar(
              alignment: MainAxisAlignment.end,
              overflowAlignment: OverflowBarAlignment.end,
              spacing: 8,
              children: [
                if (widget.packs.canDelete(item))
                  TextButton(
                    onPressed: item.build == null ? () => _delete(item) : null,
                    child: const Text('Delete'),
                  ),
                if (pack != null) ...[
                  TextButton(
                    onPressed: () => _add(SubtitleOrigin.files),
                    child: const Text('Add files'),
                  ),
                  TextButton(
                    onPressed: () => _add(SubtitleOrigin.jimaku),
                    child: const Text('Add from Jimaku'),
                  ),
                ],
              ],
            ),
          ),
        ],
      );
    },
  );

  List<Widget> _about(BuildContext context, PackItem item) {
    final info = item.bundle!.info;
    return [
      for (final (name, value) in [
        if (widget.packs.size(item.id) case final size?)
          ('Size', _count(size, 'sentence')),
        ('Version', info.version),
        ('Licence', info.licence),
        ('Source', info.attribution),
      ])
        ListTile(
          title: Text(name),
          subtitle: Text(value, style: _muted(context)),
        ),
    ];
  }

  List<Widget> _files(BuildContext context, PackItem item, Pack pack) {
    final build = item.build;
    final muted = _muted(context);
    final unbuilt = pack.files.any((file) => file.sentences == null);
    return [
      ListTile(
        title: _PackStatus(packs: widget.packs, item: item),
        subtitle: Text(
          '${formatCost(build?.progress?.cost ?? pack.cost)} spent',
          style: muted,
        ),
        trailing: build != null
            ? TextButton(
                onPressed: build.stopping
                    ? null
                    : () => widget.packs.stop(widget.id),
                child: const Text('Stop'),
              )
            : unbuilt || item.bundle == null && pack.files.isNotEmpty
            ? TextButton(
                onPressed: () => widget.packs.build(widget.id),
                child: const Text('Build'),
              )
            : null,
      ),
      const Divider(height: 1),
      for (final file in pack.files)
        ListTile(
          key: ValueKey(file.n),
          leading: SizedBox(width: 64, child: Text(file.label ?? '')),
          title: Text(file.name),
          subtitle: Text(
            [
              switch (file.sentences) {
                final n? => _count(n, 'sentence'),
                null => '${_count(file.captions, 'caption')}, not built',
              },
              if (file.jimakuEntry case final entry?)
                file.jimakuFile == file.name || file.jimakuFile == null
                    ? 'Jimaku $entry'
                    : 'Jimaku $entry, ${file.jimakuFile}',
            ].join(' · '),
            style: muted,
          ),
          trailing: IconButton(
            tooltip: 'Remove',
            icon: const Icon(Icons.remove_circle_outline),
            onPressed: build == null
                ? () => _guard(
                    () => widget.packs.removeFile(widget.id, file.n.toInt()),
                  )
                : null,
          ),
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
      title: const Text('Name'),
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
          child: const Text('Cancel'),
        ),
        TextButton(onPressed: save, child: const Text('Save')),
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

  String get label {
    if (states.contains(DownloadState.waiting) &&
        !states.contains(DownloadState.active)) {
      return 'Waiting for Jimaku’s rate limit';
    }
    final files = states.where((s) => s == DownloadState.done).length;
    return [
      'Downloaded $files of ${_sizes.length}',
      '${_bytes(done)} of ${_bytes(_total)}',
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

String _bytes(int n) => n < 1024 * 1024
    ? '${(n / 1024).ceil()} KB'
    : '${(n / 1024 / 1024).toStringAsFixed(1)} MB';

/// A file that the user picked.
typedef PickedFile = ({
  String name,
  String? path,
  Future<Uint8List> Function() read,
});

/// Where subtitle files come from.
enum SubtitleOrigin { jimaku, files }

enum _Step { origin, search, entry, confirm }

/// Adds subtitle files to the pack `packId`, or makes a new pack: of subtitle files, or by opening a
/// pack file.
class AddSubtitlesDialog extends StatefulWidget {
  const AddSubtitlesDialog({
    super.key,
    required this.packs,
    this.packId,
    this.origin,
    this.pickFiles = _pick,
  });

  final ContentPacks packs;

  /// The pack to add to, or null for a new one.
  final String? packId;

  /// Where the files come from, or null to ask.
  final SubtitleOrigin? origin;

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
  late _Step _step = widget.origin == SubtitleOrigin.jimaku
      ? _Step.search
      : _Step.origin;
  bool _busy = false;
  String? _error;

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
  double _cost = 0;
  String? _leftOut;

  Pack? get _pack => switch (widget.packId) {
    final id? => widget.packs.item(id)?.pack,
    null => null,
  };

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (widget.origin == SubtitleOrigin.files) _pickSubtitles();
      if (widget.origin == SubtitleOrigin.jimaku) _startJimaku();
    });
  }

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
      if (mounted) setState(() => _error = errorText(error));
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
    if (picked.isEmpty) {
      if (widget.origin == SubtitleOrigin.files && mounted) {
        Navigator.of(context).pop();
      }
      return;
    }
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
    if (!mounted) return;
    if (key == null) {
      if (widget.origin != null) Navigator.of(context).pop();
      return;
    }
    setState(() => _step = _Step.search);
    final entry = _pack?.jimakuEntry;
    if (entry != null) await _loadEntry(entry.toInt(), null, null);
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
    final leftOut = [
      if (silent > 0) '${_count(silent, 'file')} with no Japanese',
      if (old > 0) '${_count(old, 'file')} already in this pack',
      if (repeats > 0) _count(repeats, 'duplicate episode'),
    ].join(', ');
    setState(() {
      _leftOut = leftOut.isEmpty ? null : 'Left out: $leftOut';
      if (added.isEmpty) {
        _error = files.isEmpty
            ? 'There are no subtitle files in it.'
            : _leftOut;
        return;
      }
      _files = [for (final i in added) files[i]];
      _cost = added.fold(0, (sum, i) => sum + what[i].estimate);
      _title.text = title;
      _step = _Step.confirm;
    });
  }

  Future<void> _start() => _guard(() async {
    if (await _key(ApiKey.openRouter) == null) return;
    final id = widget.packId;
    if (id != null) {
      await widget.packs.addFiles(id, _files);
    } else {
      final title = _title.text.trim();
      await widget.packs.create(
        title: title.isEmpty ? 'Untitled' : title,
        jimakuEntry: _entry?.id,
        anilistId: _entry?.anilist,
        files: _files,
      );
    }
    if (mounted) Navigator.of(context).pop();
  });

  VoidCallback? get _back => switch (_step) {
    _Step.origin => null,
    _Step.search => widget.origin == null ? () => _go(_Step.origin) : null,
    _Step.entry => () => _go(_Step.search),
    _Step.confirm =>
      _entry != null
          ? () => _go(_Step.entry)
          : widget.origin == null
          ? () => _go(_Step.origin)
          : null,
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
              error,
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
    if (_step == _Step.confirm) {
      return _Header(
        adds ? 'Add ${_count(_files.length, 'file')}?' : 'Create content pack?',
      );
    }
    return _Header(
      adds ? 'Add subtitle files' : 'New content pack',
      onBack: _back,
      busy: _busy,
    );
  }

  List<Widget> _entryActions(BuildContext context) => switch (_downloading) {
    final download? => [
      Expanded(child: Text(download.label, style: _muted(context))),
      TextButton(onPressed: download.stop, child: const Text('Cancel')),
    ],
    null => [
      FilledButton(
        onPressed: _busy || _chosen.isEmpty ? null : _download,
        child: const Text('Next'),
      ),
    ],
  };

  List<Widget> _confirmActions(BuildContext context) => [
    if (_back case final back?)
      TextButton(onPressed: _busy ? null : back, child: const Text('Back'))
    else
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
    FilledButton(
      onPressed: _busy ? null : _start,
      child: Text(widget.packId == null ? 'Create' : 'Add'),
    ),
  ];

  List<Widget> _originStep(BuildContext context) {
    if (widget.origin != null) return const [];
    Widget choice(IconData icon, String title, VoidCallback onTap) => ListTile(
      leading: Icon(icon),
      title: Text(title),
      onTap: _busy ? null : onTap,
    );
    return [
      choice(Icons.search, 'From Jimaku', _startJimaku),
      choice(Icons.subtitles_outlined, 'From subtitle files', _pickSubtitles),
      choice(Icons.folder_open, 'Open a content pack', _openPackFile),
    ];
  }

  List<Widget> _searchStep(BuildContext context) => [
    Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16),
      child: TextField(
        controller: _query,
        textAlignVertical: TextAlignVertical.center,
        autofocus: true,
        decoration: const InputDecoration(
          hintText: 'Search Jimaku',
          prefixIcon: Icon(Icons.search),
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
        child: Text('Nothing found.', style: _muted(context)),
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
          decoration: const InputDecoration(
            hintText: 'Filter',
            prefixIcon: Icon(Icons.filter_list),
            isDense: true,
          ),
          onChanged: (_) => setState(() {}),
        ),
      ),
      if (_entryFiles.isEmpty)
        Padding(
          padding: const EdgeInsets.all(16),
          child: Text(
            'This entry has no .srt, .ass, or .zip files.',
            style: _muted(context),
          ),
        ),
      for (final file in shown)
        _FileRow(
          name: file.name,
          detail: _bytes(file.size.toInt()),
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
                decoration: const InputDecoration(
                  labelText: 'Name',
                  isDense: true,
                ),
                onSubmitted: (_) => _busy ? null : _start(),
              ),
            Text(
              widget.packId == null
                  ? '${_count(_files.length, 'file')} · about ${formatCost(_cost)}'
                  : 'About ${formatCost(_cost)}',
            ),
            if (leftOut != null) Text(leftOut, style: _muted(context)),
          ],
        ),
      ),
    ];
  }
}
