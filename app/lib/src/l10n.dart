import 'package:flutter/widgets.dart';

import '../l10n/app_localizations.dart';
import 'rust/api.dart';

export '../l10n/app_localizations.dart';

/// The UI copy, in lib/l10n/app_en.arb, for the locale of the context.
extension L10nContext on BuildContext {
  AppLocalizations get l10n => AppLocalizations.of(this);
}

/// `text` with each mention of `feature`, the name of a feature of the app such as Explain, in
/// italics.
TextSpan featureText(String text, String feature) {
  if (feature.isEmpty) return TextSpan(text: text);
  final parts = text.split(feature);
  return TextSpan(
    children: [
      for (var i = 0; i < parts.length; i++) ...[
        if (i > 0)
          TextSpan(
            text: feature,
            style: const TextStyle(fontStyle: FontStyle.italic),
          ),
        if (parts[i].isNotEmpty) TextSpan(text: parts[i]),
      ],
    ],
  );
}

/// An error that code with no context throws, whose message is UI copy: the screen that shows it
/// gives it the copy of its locale.
class AppError implements Exception {
  const AppError(this.message);

  final String Function(AppLocalizations l10n) message;

  @override
  String toString() => message(lookupAppLocalizations(const Locale('en')));
}

/// `error` as a line of text for the user, in the locale of `l10n`: an [AppError] of the app, or a
/// [CoreError] of the Rust crates.
String errorText(AppLocalizations l10n, Object error) => switch (error) {
  AppError() => error.message(l10n),
  CoreError() => _coreErrorText(l10n, error),
  _ => '$error',
};

String _coreErrorText(AppLocalizations l10n, CoreError error) {
  final subject = error.subject ?? '';
  final service = error.service ?? '';
  final detail = error.detail ?? '';
  // A file is named without its folder.
  final file = subject.split(RegExp(r'[/\\]')).last;
  return switch (error.kind) {
    CoreErrorKind.internal => l10n.internalError(detail),
    CoreErrorKind.cancelled => l10n.stopped,
    CoreErrorKind.schemaVersion => l10n.otherVersion,
    CoreErrorKind.notABundle => l10n.notAContentPack(file),
    CoreErrorKind.duplicateBundle => l10n.packAlreadyOpen,
    CoreErrorKind.noPack => l10n.noSuchPack,
    CoreErrorKind.noShow => l10n.noSuchShow,
    CoreErrorKind.noJapanese => l10n.noJapaneseCaptions(file),
    CoreErrorKind.tooManyCaptions => l10n.tooManyCaptions(file),
    CoreErrorKind.notText => l10n.notText(file),
    CoreErrorKind.badArchive => l10n.badArchive(file, detail),
    CoreErrorKind.unreachable => l10n.unreachable(service, detail),
    CoreErrorKind.keyRefused => l10n.keyRefused(service),
    CoreErrorKind.noCredit => l10n.noCredit,
    CoreErrorKind.refused when detail.trim().isEmpty => l10n.refusedNoDetail(
      service,
      error.status ?? 0,
    ),
    CoreErrorKind.refused => l10n.refused(service, error.status ?? 0, detail),
    CoreErrorKind.noAnswer => l10n.noAnswer,
    CoreErrorKind.noCover => l10n.noCover,
    CoreErrorKind.downloadFailed => l10n.downloadFailed(detail),
    CoreErrorKind.badDownload => l10n.badDownload(detail),
  };
}
