import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';

import 'l10n.dart';
import 'api_keys.dart';
import 'rust/api.dart';

/// A sentence bundle in the folder of bundles, and its description.
typedef ContentPack = ({String path, BundleInfo info});

/// The folders of the content packs.
typedef PackFolders = ({
  /// The packs that the app makes, each with its subtitle files.
  String packs,

  /// The sentence bundles.
  String bundles,
  String contentDb,

  /// The dictionaries that a build needs, which the first one downloads.
  String data,
});

/// The name of the file at `path`.
String fileName(String path) => path.split(RegExp(r'[/\\]')).last;

/// The build of a pack: how far it has come, or why it stopped.
class PackBuild {
  PackBuild._(this.cancel);

  final BuildCancel cancel;
  DownloadProgress? download;
  BuildProgress? progress;

  /// Whether the user stopped it, so it ends once the requests on their way are done.
  bool stopping = false;

  /// What it does now, for a line of text.
  String label(AppLocalizations l10n) {
    if (stopping) return l10n.buildStopping;
    if (download != null) return l10n.buildDownloading;
    return switch (progress?.stage) {
      null => l10n.buildStarting,
      BuildStage.joining => l10n.stageJoining,
      BuildStage.findingNames => l10n.stageFindingNames,
      BuildStage.identifyingNames => l10n.stageIdentifyingNames,
      BuildStage.reading => l10n.stageReading,
      BuildStage.checkingReadings => l10n.stageCheckingReadings,
      BuildStage.readingAgain => l10n.stageReadingAgain,
      BuildStage.translating => l10n.stageTranslating,
      BuildStage.findingWords => l10n.stageFindingWords,
      BuildStage.choosingWords => l10n.stageChoosingWords,
      BuildStage.done => l10n.stageDone,
    };
  }

  /// How far the stage has come, from 0 to 1, or null if it cannot be known.
  double? get fraction {
    final (done, total) = switch ((download, progress)) {
      (final d?, _) => (d.done, d.total),
      (_, final p?) => (p.done, p.total),
      _ => (0, 0),
    };
    return total <= 1 ? null : done / total;
  }
}

/// A row of the list of content packs: a bundle, a pack that the app makes, or both.
class PackItem {
  const PackItem({required this.id, this.bundle, this.pack, this.build});

  final String id;

  /// The bundle, once there is one.
  final ContentPack? bundle;

  /// The pack and its subtitle files, if the app makes it.
  final Pack? pack;

  /// The build that runs, if one does.
  final PackBuild? build;

  String get title => pack?.title ?? bundle!.info.title;
}

/// The content packs: the sentence bundles in the folder of bundles, which the settings turn on and
/// off, and the packs that the app makes of subtitle files. A build goes on while the user does
/// something else.
class ContentPacks extends ChangeNotifier {
  ContentPacks(
    this.dictionary,
    this.all, {
    this.folders,
    this.shipped = const {},
  });

  final Dictionary dictionary;

  /// Each bundle that is there, on or off, in the order of attachment.
  final List<ContentPack> all;

  /// The folders, or null if packs cannot change (in a test).
  final PackFolders? folders;

  /// The names of the bundle files that come with the app, which it copies again at each launch.
  final Set<String> shipped;

  /// The user's store, where a build logs what each of its requests cost. Builds need it.
  UserStore? user;

  List<Pack> _made = const [];
  final Map<String, PackBuild> _builds = {};
  final Map<String, Object> _errors = {};
  final Map<String, int> _sizes = {};

  /// The posters that come with the app, by the id of their bundle.
  static const _shippedPosters = {'tatoeba': 'assets/posters/tatoeba.png'};
  Set<String> _off = {};

  /// The last change of the bundles, so that changes come one after another.
  Future<void> _last = Future.value();

  Future<T> _inTurn<T>(Future<T> Function() change) {
    final result = _last.then((_) => change());
    _last = result.then((_) {}, onError: (_) {});
    return result;
  }

  /// The rows of the list: the bundles, then the packs that have none yet.
  List<PackItem> get items {
    final made = {for (final pack in _made) pack.id: pack};
    final ids = {for (final pack in all) pack.info.id};
    return [
      for (final bundle in all)
        PackItem(
          id: bundle.info.id,
          bundle: bundle,
          pack: made[bundle.info.id],
          build: _builds[bundle.info.id],
        ),
      for (final pack in _made)
        if (!ids.contains(pack.id))
          PackItem(id: pack.id, pack: pack, build: _builds[pack.id]),
    ];
  }

  /// Whether the pack can be deleted: the app copies one that comes with it again.
  bool canDelete(PackItem item) =>
      item.bundle == null || !shipped.contains(fileName(item.bundle!.path));

  PackItem? item(String id) => items.where((item) => item.id == id).firstOrNull;

  /// Whether the pack `id` gives sentences.
  bool isOn(String id) => !_off.contains(id);

  /// Turns the sentences of the pack `id` on or off, and keeps the choice in the user's settings.
  Future<void> turn(UserStore user, String id, bool on) async {
    final off = {...settings(user: user).bundlesOff};
    on ? off.remove(id) : off.add(id);
    await setSetting(user: user, key: 'bundles_off', value: off.join(' '));
    await apply(off);
  }

  /// Why the last build of the pack `id` stopped, if it failed.
  Object? error(String id) => _errors[id];

  /// The number of sentences of a bundle, once it was attached.
  int? size(String id) => _sizes[id];

  /// The poster of a pack: one that comes with the app, or for a pack that the app makes, the cover
  /// of the show that it shows. Null if it has none.
  ImageProvider? poster(String id) {
    if (_shippedPosters[id] case final asset?) return AssetImage(asset);
    final pack = _made.where((pack) => pack.id == id).firstOrNull;
    final posters = pack?.posters ?? const <PackPoster>[];
    if (posters.isEmpty) return null;
    final shown = posters.where((p) => p.anilistId == pack!.poster).firstOrNull;
    return FileImage(File((shown ?? posters.first).path));
  }

  /// Downloads the posters of the shows of a pack's files that it has none of. One that fails is
  /// left out.
  Future<void> _fetchPosters(String id) async {
    try {
      _put(await fetchPackPosters(root: folders!.packs, id: id));
    } on Object catch (error) {
      debugPrint('No posters of $id: $error');
    }
  }

  /// Makes a pack show the poster of `show`, one of the shows of its files.
  Future<void> choosePoster(String id, int show) async {
    _put(await choosePackPoster(root: folders!.packs, id: id, anilistId: show));
  }

  /// Whether a build runs.
  bool get building => _builds.isNotEmpty;

  /// Reads the packs that the app makes, and the sizes of the bundles.
  Future<void> load() async {
    final folders = this.folders;
    if (folders != null) _made = await packs(root: folders.packs);
    await _readSizes();
    notifyListeners();
  }

  Future<void> _readSizes() async {
    for (final pack in all) {
      final size = await bundleSize(dictionary: dictionary, id: pack.info.id);
      if (size != null) _sizes[pack.info.id] = size;
    }
  }

  /// Attaches the bundles of [all] whose ids are not in `off`, and detaches the others. The
  /// bundles stay in the order of [all], which orders the sentences of a word.
  Future<void> apply(Set<String> off) => _inTurn(() async {
    _off = {...off};
    await _attachAll();
    notifyListeners();
  });

  Future<void> _attachAll() async {
    for (final info in await bundles(dictionary: dictionary)) {
      await detachBundle(dictionary: dictionary, id: info.id);
    }
    for (final pack in all) {
      if (_off.contains(pack.info.id)) continue;
      try {
        await attachBundle(dictionary: dictionary, path: pack.path);
      } on Object catch (error) {
        debugPrint('Cannot attach ${pack.path}: $error');
      }
    }
  }

  Future<void> _detach(String id) async {
    final attached = await bundles(dictionary: dictionary);
    if (attached.any((info) => info.id == id)) {
      await detachBundle(dictionary: dictionary, id: id);
    }
  }

  /// Copies the pack file at `path` to the folder of bundles. A file that is no pack, or a pack that
  /// is there already, gives an error.
  Future<void> open(String path) => _inTurn(() async {
    final folders = this.folders!;
    final info = await readBundle(path: path);
    if (all.any((pack) => pack.info.id == info.id) ||
        _made.any((pack) => pack.id == info.id)) {
      throw AppError((l10n) => l10n.packAlreadyOpen);
    }
    if (!RegExp(r'^[A-Za-z0-9._-]+$').hasMatch(info.id)) {
      throw AppError((l10n) => l10n.packCantOpen);
    }
    final copy = '${folders.bundles}/opened-${info.id}.db';
    await Directory(folders.bundles).create(recursive: true);
    await File(path).copy('$copy.tmp');
    await File('$copy.tmp').rename(copy);
    await attachBundle(dictionary: dictionary, path: copy);
    all.add((path: copy, info: info));
    await _readSizes();
    notifyListeners();
  });

  /// Makes a pack of the subtitle files, and starts to build it.
  Future<void> create({
    required String title,
    required int? jimakuEntry,
    required List<SubtitleFile> files,
  }) async {
    final pack = await createPack(
      root: folders!.packs,
      title: title,
      jimakuEntry: jimakuEntry,
      files: files,
      now: _now(),
    );
    _put(pack);
    unawaited(_fetchPosters(pack.id));
    unawaited(build(pack.id));
  }

  /// Adds the subtitle files to a pack, and starts to build it.
  Future<void> addFiles(String id, List<SubtitleFile> files) async {
    _put(await addPackFiles(root: folders!.packs, id: id, files: files));
    unawaited(_fetchPosters(id));
    unawaited(build(id));
  }

  /// Takes the subtitle files `files` out of a pack.
  Future<void> removeFiles(String id, List<int> files) async {
    for (final n in files) {
      _put(await removePackFile(root: folders!.packs, id: id, n: n));
    }
    await _rebuild(id);
  }

  Future<void> rename(String id, String title) async {
    _put(await renamePack(root: folders!.packs, id: id, title: title));
    await _rebuild(id);
  }

  /// Deletes a pack that the app makes or that the user opened.
  Future<void> delete(String id) => _inTurn(() async {
    if (_builds.containsKey(id)) return;
    final item = this.item(id);
    if (item == null) return;
    await _detach(id);
    final path = item.bundle?.path;
    if (path != null && !shipped.contains(fileName(path))) {
      await File(path).delete();
    }
    if (item.pack != null) await deletePack(root: folders!.packs, id: id);
    // Its goal goes with it.
    if (user case final user?) await forgetPackDeck(user: user, bundle: id);
    all.removeWhere((pack) => pack.info.id == id);
    _made = [..._made.where((pack) => pack.id != id)];
    _errors.remove(id);
    _sizes.remove(id);
    notifyListeners();
  });

  void _put(Pack pack) {
    final at = _made.indexWhere((p) => p.id == pack.id);
    _made = [..._made];
    at < 0 ? _made.add(pack) : _made[at] = pack;
    notifyListeners();
  }

  Future<void> _reread() async {
    _made = await packs(root: folders!.packs);
    notifyListeners();
  }

  /// Builds the bundle of the files of a pack that are done, and puts it in place of the last one.
  Future<void> _rebuild(String id) => _inTurn(() async {
    final folders = this.folders!;
    final count = await buildPack(root: folders.packs, id: id, now: _now());
    final at = all.indexWhere((pack) => pack.info.id == id);
    await _detach(id);
    final path = await installPack(
      root: folders.packs,
      id: id,
      bundles: folders.bundles,
    );
    if (count == 0) {
      if (at >= 0) all.removeAt(at);
      _sizes.remove(id);
    } else {
      final info = await attachBundle(dictionary: dictionary, path: path);
      at < 0
          ? all.add((path: path, info: info))
          : all[at] = (path: path, info: info);
      _sizes[id] = count;
      // The order of attachment is that of the list.
      await _attachAll();
    }
    notifyListeners();
  });

  /// Does the files of a pack that are not done, and builds its bundle.
  Future<void> build(String id) async {
    final folders = this.folders!;
    if (_builds.containsKey(id)) return;
    final cancel = newBuildCancel();
    final build = _builds[id] = PackBuild._(cancel);
    _errors.remove(id);
    notifyListeners();
    final mark = _mark(id);
    try {
      mark.createSync();
      // Files can be added while a build runs, so it runs until none is left.
      while (_pending(id)) {
        final key = await ApiKey.openRouter.read();
        if (key == null) {
          throw AppError((l10n) => l10n.packNeedsKey);
        }
        if (!buildDataReady(dir: folders.data)) {
          await for (final d in downloadBuildData(
            dir: folders.data,
            cancel: cancel,
          )) {
            build.download = d;
            notifyListeners();
          }
        }
        final user = this.user;
        if (user == null) throw AppError((l10n) => l10n.userDataNotOpen);
        await for (final p in runPack(
          user: user,
          root: folders.packs,
          id: id,
          contentDb: folders.contentDb,
          dataDir: folders.data,
          apiKey: key,
          cancel: cancel,
        )) {
          build.download = null;
          build.progress = p;
          notifyListeners();
        }
        await _reread();
      }
      await _rebuild(id);
    } on Object catch (error) {
      if (!build.stopping) _errors[id] = error;
    } finally {
      if (mark.existsSync()) mark.deleteSync();
      _builds.remove(id);
      await _reread();
    }
  }

  /// The file that is there while the pack `id` builds, so a build that the app quit in goes on at
  /// the next launch.
  File _mark(String id) => File('${folders!.packs}/$id/building');

  /// Goes on with the builds that the app quit in.
  void resume() {
    if (folders == null) return;
    for (final pack in _made) {
      if (_mark(pack.id).existsSync()) unawaited(build(pack.id));
    }
  }

  bool _pending(String id) => _made
      .where((pack) => pack.id == id)
      .any((pack) => pack.files.any((file) => file.sentences == null));

  /// Stops the build of a pack. It can go on later from where it stopped.
  void stop(String id) {
    final build = _builds[id];
    if (build == null) return;
    build.stopping = true;
    // It stays stopped if the app quits before it has.
    final mark = _mark(id);
    if (mark.existsSync()) mark.deleteSync();
    cancelBuild(cancel: build.cancel);
    notifyListeners();
  }

  static int _now() => DateTime.now().millisecondsSinceEpoch ~/ 1000;
}
