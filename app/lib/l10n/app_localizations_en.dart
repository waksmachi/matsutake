// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String openDictionaryFailed(String error) {
    return 'Couldn’t open the dictionary: $error';
  }

  @override
  String get openingDictionary => 'Opening the dictionary…';

  @override
  String get cancel => 'Cancel';

  @override
  String get save => 'Save';

  @override
  String get add => 'Add';

  @override
  String get remove => 'Remove';

  @override
  String apiKeyTitle(String service) {
    return '$service key';
  }

  @override
  String get jimakuKeyHint => 'Jimaku API key';

  @override
  String keyNotRead(String service, String detail) {
    return 'Couldn’t read your $service key: $detail';
  }

  @override
  String keyNotSaved(String service, String detail) {
    return 'Couldn’t save your $service key: $detail';
  }

  @override
  String keyNotRemoved(String service, String detail) {
    return 'Couldn’t remove your $service key: $detail';
  }

  @override
  String formOf(String base) {
    return 'form of $base';
  }

  @override
  String get characterLabel => 'character';

  @override
  String get searchHint => 'Search';

  @override
  String get searchDictionary => 'Search dictionary';

  @override
  String get study => 'Study';

  @override
  String get noWords => 'No words';

  @override
  String get noResults => 'No results';

  @override
  String matchesForm(String form) {
    return 'matches $form';
  }

  @override
  String get characterMissing => 'This character is not in the dictionary.';

  @override
  String get unranked => 'unranked';

  @override
  String get kanjiRankTooltip => 'Frequency rank (Tatoeba)';

  @override
  String get tabDictionary => 'Dictionary';

  @override
  String get tabCharacters => 'Characters';

  @override
  String get tabWords => 'Words';

  @override
  String get readingOn => 'On';

  @override
  String get readingKun => 'Kun';

  @override
  String get components => 'Components';

  @override
  String get wordMissing => 'This word is not in the dictionary.';

  @override
  String get back => 'Back';

  @override
  String get searchButton => 'Search';

  @override
  String get wordPage => 'Word page';

  @override
  String get wordRankTooltip => 'Frequency rank (Jiten dramas)';

  @override
  String get rankUncommon => 'uncommon';

  @override
  String get rankRare => 'rare';

  @override
  String onlyForms(String forms) {
    return 'only $forms';
  }

  @override
  String examplesFailed(String error) {
    return 'Couldn’t load examples: $error';
  }

  @override
  String get examples => 'Examples';

  @override
  String sentenceCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString sentences',
      one: '1 sentence',
    );
    return '$_temp0';
  }

  @override
  String get more => 'More';

  @override
  String countNew(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString new';
  }

  @override
  String countLearning(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString learning';
  }

  @override
  String countYoung(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString young';
  }

  @override
  String countMature(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString mature';
  }

  @override
  String dueToday(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString due today';
  }

  @override
  String recallPercent(int percent) {
    return '$percent% recall';
  }

  @override
  String get stateNew => 'new';

  @override
  String get stateLearning => 'learning';

  @override
  String get stateYoung => 'young';

  @override
  String get stateMature => 'mature';

  @override
  String get newDeck => 'New deck';

  @override
  String get renameDeck => 'Rename deck';

  @override
  String get rename => 'Rename';

  @override
  String get delete => 'Delete';

  @override
  String deleteNamed(String name) {
    return 'Delete $name?';
  }

  @override
  String get deckReviewsKept => 'Your reviews of its cards are kept.';

  @override
  String get showMenu => 'Show menu';

  @override
  String get name => 'Name';

  @override
  String get ok => 'OK';

  @override
  String get removeFromDeck => 'Remove from deck';

  @override
  String get searchWordsToAdd => 'Search for words to add';

  @override
  String addToDeck(String deck) {
    return 'Add to $deck';
  }

  @override
  String get added => 'Added';

  @override
  String get done => 'Done';

  @override
  String reviewCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString reviews',
      one: '1 review',
      zero: 'No reviews',
    );
    return '$_temp0';
  }

  @override
  String get today => 'Today';

  @override
  String strokeOrder(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Stroke order, $count strokes',
      one: 'Stroke order, 1 stroke',
    );
    return '$_temp0';
  }

  @override
  String get settings => 'Settings';

  @override
  String get newPerDay => 'New cards per day';

  @override
  String get reviewLimit => 'Review limit';

  @override
  String get reviewLimitNote =>
      'No new cards while more reviews than this are due.';

  @override
  String get desiredRetention => 'Desired retention';

  @override
  String get apiKeys => 'API keys';

  @override
  String get explain => 'Explain';

  @override
  String get model => 'Model';

  @override
  String modelsFailed(String error) {
    return 'Couldn’t load models: $error';
  }

  @override
  String get modelGone => 'No longer available.';

  @override
  String get reasoning => 'Reasoning';

  @override
  String get reasoningUnsupported => 'Not supported by this model.';

  @override
  String get effortDefault => 'Model default';

  @override
  String get effortNone => 'None';

  @override
  String get effortMinimal => 'Minimal';

  @override
  String get effortLow => 'Low';

  @override
  String get effortMedium => 'Medium';

  @override
  String get effortHigh => 'High';

  @override
  String get effortExtraHigh => 'Extra high';

  @override
  String modelPrices(String input, String output) {
    return 'Input $input/M · Output $output/M';
  }

  @override
  String get spendingSummary => 'Spending summary';

  @override
  String creditFailed(String error) {
    return 'Couldn’t load your credit: $error';
  }

  @override
  String get spent => 'Spent';

  @override
  String get credit => 'Credit';

  @override
  String explainChart(String explain) {
    return '$explain cost per day';
  }

  @override
  String get packColumn => 'Content pack';

  @override
  String get lastBuiltColumn => 'Last built';

  @override
  String get costColumn => 'Cost';

  @override
  String get deletedPack => 'Deleted pack';

  @override
  String get buildStopping => 'Stopping';

  @override
  String get buildDownloading => 'Downloading';

  @override
  String get buildStarting => 'Starting';

  @override
  String get stageJoining => 'Joining captions into sentences';

  @override
  String get stageFindingNames => 'Finding names';

  @override
  String get stageIdentifyingNames => 'Identifying names';

  @override
  String get stageReading => 'Reading sentences';

  @override
  String get stageCheckingReadings => 'Checking readings';

  @override
  String get stageReadingAgain => 'Reading hard sentences again';

  @override
  String get stageTranslating => 'Translating';

  @override
  String get stageFindingWords => 'Finding words';

  @override
  String get stageChoosingWords => 'Choosing between words spelled alike';

  @override
  String get stageDone => 'Done';

  @override
  String get packAlreadyOpen => 'You already have this content pack.';

  @override
  String get packCantOpen => 'This content pack can’t be opened.';

  @override
  String get packNeedsKey =>
      'Add an OpenRouter key in Settings to build content packs.';

  @override
  String get userDataNotOpen => 'Your study data isn’t open yet.';

  @override
  String get openRouterKeyMissing => 'Add an OpenRouter key in Settings first.';

  @override
  String modelUnavailable(String model) {
    return '$model is no longer available. Choose another model in Settings.';
  }

  @override
  String modelOutOfRoom(String model) {
    return '$model ran out of room before it could answer.';
  }

  @override
  String modelEmptyAnswer(String model) {
    return '$model returned an empty answer.';
  }

  @override
  String get newContentPack => 'New content pack';

  @override
  String get poster => 'Poster';

  @override
  String get close => 'Close';

  @override
  String get noSubtitleFiles => 'No subtitle files';

  @override
  String filesNotBuilt(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString files not built',
      one: '1 file not built',
    );
    return '$_temp0';
  }

  @override
  String get addFiles => 'Add files';

  @override
  String get edit => 'Edit';

  @override
  String removeFileCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Remove $countString files?',
      one: 'Remove 1 file?',
    );
    return '$_temp0';
  }

  @override
  String get enabled => 'Enabled';

  @override
  String get packSize => 'Size';

  @override
  String get packVersion => 'Version';

  @override
  String get packLicence => 'Licence';

  @override
  String get packSource => 'Source';

  @override
  String get stop => 'Stop';

  @override
  String get build => 'Build';

  @override
  String captionsNotBuilt(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString captions, not built',
      one: '1 caption, not built',
    );
    return '$_temp0';
  }

  @override
  String get fromJimaku => 'From Jimaku';

  @override
  String fromJimakuIn(String file) {
    return 'From Jimaku, in $file';
  }

  @override
  String get jimakuRateLimit => 'Waiting for Jimaku’s rate limit';

  @override
  String downloadedFiles(int done, int total) {
    return 'Downloaded $done of $total';
  }

  @override
  String downloadedBytes(String done, String total) {
    return '$done of $total';
  }

  @override
  String sizeKb(int size) {
    return '$size KB';
  }

  @override
  String sizeMb(String size) {
    return '$size MB';
  }

  @override
  String filesWithNoJapanese(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString files with no Japanese',
      one: '1 file with no Japanese',
    );
    return '$_temp0';
  }

  @override
  String filesInPack(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString files already in this pack',
      one: '1 file already in this pack',
    );
    return '$_temp0';
  }

  @override
  String duplicateEpisodes(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString duplicate episodes',
      one: '1 duplicate episode',
    );
    return '$_temp0';
  }

  @override
  String leftOut(String files) {
    return 'Left out: $files';
  }

  @override
  String get noSubtitleFilesFound => 'No subtitle files found.';

  @override
  String get untitled => 'Untitled';

  @override
  String addFileCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Add $countString files?',
      one: 'Add 1 file?',
    );
    return '$_temp0';
  }

  @override
  String get createPackQuestion => 'Create content pack?';

  @override
  String get addSubtitleFiles => 'Add subtitle files';

  @override
  String get next => 'Next';

  @override
  String get create => 'Create';

  @override
  String get fromSubtitleFiles => 'From subtitle files';

  @override
  String get openContentPack => 'Open a content pack';

  @override
  String get searchJimaku => 'Search Jimaku';

  @override
  String get nothingFound => 'Nothing found.';

  @override
  String get filter => 'Filter';

  @override
  String get noFilesForShow => 'No subtitle files for this show.';

  @override
  String fileCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString files',
      one: '1 file',
    );
    return '$_temp0';
  }

  @override
  String get decks => 'Decks';

  @override
  String get library => 'Library';

  @override
  String deckCards(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString cards',
      one: '1 card',
    );
    return '$_temp0';
  }

  @override
  String get deckOrder => 'As listed';

  @override
  String get frequencyOrder => 'Most common first';

  @override
  String countToReview(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString to review';
  }

  @override
  String markedKnown(String word) {
    return 'Marked $word known';
  }

  @override
  String get undo => 'Undo';

  @override
  String get noMoreCards => 'No more cards today.';

  @override
  String get showAnswer => 'Show answer';

  @override
  String get spaceKey => 'Space';

  @override
  String withShortcut(String label, String key) {
    return '$label  ($key)';
  }

  @override
  String get again => 'Again';

  @override
  String get good => 'Good';

  @override
  String get skip => 'Skip';

  @override
  String get flag => 'Flag';

  @override
  String get flagComment => 'Comment (optional)';

  @override
  String flaggedSentence(String word) {
    return 'Flagged the sentence of $word';
  }

  @override
  String get askFollowUp => 'Ask a follow-up';

  @override
  String get ask => 'Ask';

  @override
  String get cardMissing => 'This card is no longer in the dictionary.';

  @override
  String intervalMinutes(int count) {
    return '${count}m';
  }

  @override
  String intervalHours(int count) {
    return '${count}h';
  }

  @override
  String intervalDays(int count) {
    return '${count}d';
  }

  @override
  String intervalMonths(String count) {
    return '${count}mo';
  }

  @override
  String intervalYears(String count) {
    return '${count}y';
  }

  @override
  String internalError(String detail) {
    return 'Internal error: $detail';
  }

  @override
  String get stopped => 'Stopped.';

  @override
  String get otherVersion => 'This file is from another version of Matsutake.';

  @override
  String notAContentPack(String file) {
    return '$file is not a content pack.';
  }

  @override
  String get noSuchPack => 'This content pack no longer exists.';

  @override
  String get noSuchShow => 'This content pack has no such show.';

  @override
  String noJapaneseCaptions(String file) {
    return '$file has no Japanese captions.';
  }

  @override
  String tooManyCaptions(String file) {
    return '$file has too many captions.';
  }

  @override
  String notText(String file) {
    return '$file is not text in Unicode or Shift JIS.';
  }

  @override
  String badArchive(String file, String detail) {
    return 'Couldn’t read $file: $detail';
  }

  @override
  String unreachable(String service, String detail) {
    return 'Couldn’t reach $service: $detail';
  }

  @override
  String keyRefused(String service) {
    return '$service didn’t accept your key.';
  }

  @override
  String get noCredit => 'Your OpenRouter credit ran out.';

  @override
  String refused(String service, int status, String detail) {
    return '$service error $status: $detail';
  }

  @override
  String refusedNoDetail(String service, int status) {
    return '$service error $status';
  }

  @override
  String get noAnswer => 'OpenRouter gave no answer.';

  @override
  String get noCover => 'AniList has no poster of this show.';

  @override
  String downloadFailed(String detail) {
    return 'Couldn’t download the dictionary: $detail';
  }

  @override
  String badDownload(String detail) {
    return 'The downloaded dictionary is damaged: $detail';
  }

  @override
  String get goal => 'Goal';

  @override
  String get changeGoal => 'Change';

  @override
  String get chooseGoal => 'Choose';

  @override
  String get currentGoal => 'Current goal';

  @override
  String get unsetGoal => 'Unset';

  @override
  String get noGoal => 'No goal';

  @override
  String get noGoalHint => 'You’ll only review until you choose one.';

  @override
  String get goals => 'Goals';

  @override
  String get frequencyGoal => 'Most common words';

  @override
  String frequencyTop(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return 'Top $countString';
  }

  @override
  String frequencyAll(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return 'All $countString';
  }

  @override
  String get goalsPacks => 'Content packs';

  @override
  String get goalsNoPacks =>
      'No content packs yet. You can make one in the Library.';

  @override
  String get uniqueWords => 'Unique words';

  @override
  String get coverage => 'Coverage';

  @override
  String barPercent(int percent) {
    return '$percent%';
  }

  @override
  String packsNotInUse(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString more are turned off in the Library.',
      one: '1 more is turned off in the Library.',
    );
    return '$_temp0';
  }

  @override
  String stopUsingPack(String pack) {
    return 'Stop using $pack?';
  }

  @override
  String get stopUsingGoal =>
      'It’s your goal. You’ll only review until you choose another.';

  @override
  String get stopUsing => 'Stop using';

  @override
  String get progressNew => 'New';

  @override
  String get progressLearning => 'Learning';

  @override
  String get progressYoung => 'Young';

  @override
  String get progressMature => 'Mature';
}
