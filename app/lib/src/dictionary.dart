import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:path_provider/path_provider.dart';

import 'rust/api.dart';

const _asset = 'assets/content.db';
const _fileName = 'content.db';

/// The user's store: the cards, the reviews, and the decks. Unlike `content.db`, it is the user's
/// own data, so the app never replaces it.
const _userFileName = 'user.db';

/// The folder of the sentence bundles that ship with the app. The app copies each to the folder
/// of bundles. The folder can be empty: a build of the app needs no bundle.
const _bundleAssets = 'assets/bundles/';

/// The folder of sentence bundles, in the application support directory. The app attaches each
/// `.db` file of it that the user has not turned off, so a bundle that a user adds there joins the
/// dictionary on the next launch.
const _bundleFolder = 'bundles';

/// The dictionary of the app, its sentence bundles, and the user's store.
typedef AppData = ({Dictionary dictionary, ContentPacks packs, UserStore user});

/// Opens the dictionary of the app with the sentence bundles that the user has not turned off,
/// and the user's store.
Future<AppData> openAppData() async {
  final packs = await openBundledDictionary();
  final directory = await getApplicationSupportDirectory();
  final user = await openUser(
    path: '${directory.path}/$_userFileName',
    contentPath: '${directory.path}/$_fileName',
  );
  final off = settings(user: user).bundlesOff.toSet();
  if (off.isNotEmpty) await packs.apply(off);
  return (dictionary: packs.dictionary, packs: packs, user: user);
}

/// Opens the dictionary of the app, with all its sentence bundles.
///
/// SQLite cannot open a file inside the asset bundle. So on the first launch, this function copies
/// `content.db` and the bundled sentence bundles to the application support directory. Each launch
/// opens those copies. A copy of `content.db` or of a bundled sentence bundle of another schema
/// version, from an earlier version of the app, is replaced by the asset.
Future<ContentPacks> openBundledDictionary() async {
  final directory = await getApplicationSupportDirectory();
  final file = File('${directory.path}/$_fileName');
  await _copyAsset(_asset, file);
  Dictionary dictionary;
  try {
    dictionary = await openDictionary(path: file.path);
  } on Object catch (error) {
    if (!'$error'.contains('schema version')) rethrow;
    debugPrint('Replacing content.db: $error');
    await file.delete();
    await _copyAsset(_asset, file);
    dictionary = await openDictionary(path: file.path);
  }

  final bundles = Directory('${directory.path}/$_bundleFolder');
  final manifest = await AssetManifest.loadFromAssetBundle(rootBundle);
  // The asset of each copy, by the name of its file.
  final assets = <String, String>{};
  for (final asset in manifest.listAssets()) {
    if (asset.startsWith(_bundleAssets) && asset.endsWith('.db')) {
      final name = asset.split('/').last;
      assets[name] = asset;
      await _copyAsset(asset, File('${bundles.path}/$name'));
    }
  }
  final packs = <ContentPack>[];
  if (!await bundles.exists()) {
    return ContentPacks(dictionary, packs);
  }
  final files =
      bundles
          .listSync()
          .whereType<File>()
          .where((file) => file.path.endsWith('.db'))
          .toList()
        ..sort((a, b) => a.path.compareTo(b.path));
  for (final bundle in files) {
    try {
      BundleInfo info;
      try {
        info = await attachBundle(dictionary: dictionary, path: bundle.path);
      } on Object catch (error) {
        final asset = assets[bundle.path.split('/').last];
        if (asset == null || !'$error'.contains('schema version')) rethrow;
        // A copy of an earlier version of the app: the asset replaces it.
        debugPrint('Replacing ${bundle.path}: $error');
        await bundle.delete();
        await _copyAsset(asset, bundle);
        info = await attachBundle(dictionary: dictionary, path: bundle.path);
      }
      debugPrint('Attached the bundle ${info.id} (${info.version})');
      packs.add((path: bundle.path, info: info));
    } on Object catch (error) {
      // A file that is not a bundle, or a bundle of the user's of another version, stays out;
      // the others still load.
      debugPrint('Cannot attach ${bundle.path}: $error');
    }
  }
  return ContentPacks(dictionary, packs);
}

/// A sentence bundle in the folder of bundles, and its description.
typedef ContentPack = ({String path, BundleInfo info});

/// The sentence bundles in the folder of bundles, which the settings turn on and off.
class ContentPacks {
  ContentPacks(this.dictionary, this.all);

  final Dictionary dictionary;

  /// Each bundle that attached at launch, in the order of attachment.
  final List<ContentPack> all;

  /// Attaches the bundles of [all] whose ids are not in `off`, and detaches the others. The
  /// bundles stay in the order of [all], which orders the sentences of a word.
  Future<void> apply(Set<String> off) async {
    for (final info in await bundles(dictionary: dictionary)) {
      await detachBundle(dictionary: dictionary, id: info.id);
    }
    for (final pack in all) {
      if (off.contains(pack.info.id)) continue;
      try {
        await attachBundle(dictionary: dictionary, path: pack.path);
      } on Object catch (error) {
        debugPrint('Cannot attach ${pack.path}: $error');
      }
    }
  }
}

/// Copies the asset `asset` to `file`, unless `file` exists.
Future<void> _copyAsset(String asset, File file) async {
  if (await file.exists()) {
    return;
  }
  await file.parent.create(recursive: true);
  final data = await rootBundle.load(asset);
  // A copy that stops halfway must not leave the file, so the copy has another name until it is
  // complete.
  final partial = File('${file.path}.tmp');
  await partial.writeAsBytes(
    data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes),
    flush: true,
  );
  await partial.rename(file.path);
}

/// Gives the user's store to the pages below it.
class UserScope extends InheritedWidget {
  const UserScope({super.key, required this.user, required super.child});

  final UserStore user;

  static UserStore of(BuildContext context) {
    final scope = context.getInheritedWidgetOfExactType<UserScope>();
    assert(scope != null, 'No UserScope above this widget');
    return scope!.user;
  }

  @override
  bool updateShouldNotify(UserScope oldWidget) => user != oldWidget.user;
}

/// Gives the dictionary to the pages below it.
class DictionaryScope extends InheritedWidget {
  const DictionaryScope({
    super.key,
    required this.dictionary,
    this.packs,
    required super.child,
  });

  final Dictionary dictionary;

  /// The sentence bundles that the settings turn on and off, if the dictionary has them.
  final ContentPacks? packs;

  /// The dictionary of the nearest scope. A caller can use it in `initState`, because the
  /// dictionary of a scope does not change.
  static Dictionary of(BuildContext context) {
    final scope = context.getInheritedWidgetOfExactType<DictionaryScope>();
    assert(scope != null, 'No DictionaryScope above this widget');
    return scope!.dictionary;
  }

  /// The content packs of the nearest scope, if it has them.
  static ContentPacks? packsOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<DictionaryScope>()?.packs;

  @override
  bool updateShouldNotify(DictionaryScope oldWidget) =>
      dictionary != oldWidget.dictionary;
}
