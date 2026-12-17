import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[Locale('en')];

  /// Shown full screen when the dictionary can’t be opened at launch.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t open the dictionary: {error}'**
  String openDictionaryFailed(String error);

  /// Shown full screen while the dictionary opens at launch; the first launch copies it, which takes a moment.
  ///
  /// In en, this message translates to:
  /// **'Opening the dictionary…'**
  String get openingDictionary;

  /// A button that closes a dialog and changes nothing.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// A button that keeps what was typed in a dialog.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get save;

  /// A button that adds something: an API key, or a card to a deck.
  ///
  /// In en, this message translates to:
  /// **'Add'**
  String get add;

  /// A button that removes something: an API key, or a file from a content pack. In a content pack’s dialog, it marks the file, which Save removes.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get remove;

  /// The title of the dialog that asks for an API key.
  ///
  /// In en, this message translates to:
  /// **'{service} key'**
  String apiKeyTitle(String service);

  /// What the empty field of the Jimaku key shows.
  ///
  /// In en, this message translates to:
  /// **'Jimaku API key'**
  String get jimakuKeyHint;

  /// An error when the system’s secret store, such as the keychain of macOS, could not read the user’s API key of a service: Jimaku or OpenRouter. detail is what the store said, with its code.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t read your {service} key: {detail}'**
  String keyNotRead(String service, String detail);

  /// An error when the system’s secret store, such as the keychain of macOS, could not keep the user’s API key of a service: Jimaku or OpenRouter. detail is what the store said, with its code.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t save your {service} key: {detail}'**
  String keyNotSaved(String service, String detail);

  /// An error when the system’s secret store, such as the keychain of macOS, could not delete the user’s API key of a service: Jimaku or OpenRouter. detail is what the store said, with its code.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t remove your {service} key: {detail}'**
  String keyNotRemoved(String service, String detail);

  /// The label of a character that is a form of another (a radical’s variant, as 亻 of 人), on its search row and its tooltip.
  ///
  /// In en, this message translates to:
  /// **'form of {base}'**
  String formOf(String base);

  /// The label of a character’s row in the search results.
  ///
  /// In en, this message translates to:
  /// **'character'**
  String get characterLabel;

  /// What an empty search field shows, such as that of the models.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get searchHint;

  /// What the empty search field of the dictionary shows.
  ///
  /// In en, this message translates to:
  /// **'Search dictionary'**
  String get searchDictionary;

  /// The tooltip of the button that opens the study screen, and the title and button that start studying.
  ///
  /// In en, this message translates to:
  /// **'Study'**
  String get study;

  /// After the search results, when the query matched characters but no words.
  ///
  /// In en, this message translates to:
  /// **'No words'**
  String get noWords;

  /// Shown when the query matched nothing.
  ///
  /// In en, this message translates to:
  /// **'No results'**
  String get noResults;

  /// After a search result’s reading: the written form of the word that the query matched.
  ///
  /// In en, this message translates to:
  /// **'matches {form}'**
  String matchesForm(String form);

  /// The kanji page of a character that the dictionary doesn’t have.
  ///
  /// In en, this message translates to:
  /// **'This character is not in the dictionary.'**
  String get characterMissing;

  /// In place of a frequency rank, for a kanji or word that has none.
  ///
  /// In en, this message translates to:
  /// **'unranked'**
  String get unranked;

  /// The tooltip of a kanji’s frequency rank: its rank by how often it appears in the Tatoeba sentences.
  ///
  /// In en, this message translates to:
  /// **'Frequency rank (Tatoeba)'**
  String get kanjiRankTooltip;

  /// The tab of a kanji page with the dictionary entries of the kanji as a word.
  ///
  /// In en, this message translates to:
  /// **'Dictionary'**
  String get tabDictionary;

  /// The tab of a kanji page with the kanji that contain it.
  ///
  /// In en, this message translates to:
  /// **'Characters'**
  String get tabCharacters;

  /// The tab of a kanji page with the words written with it.
  ///
  /// In en, this message translates to:
  /// **'Words'**
  String get tabWords;

  /// The label of a kanji’s on’yomi (Chinese-derived) readings.
  ///
  /// In en, this message translates to:
  /// **'On'**
  String get readingOn;

  /// The label of a kanji’s kun’yomi (native Japanese) readings.
  ///
  /// In en, this message translates to:
  /// **'Kun'**
  String get readingKun;

  /// The label of the parts that a kanji is made of.
  ///
  /// In en, this message translates to:
  /// **'Components'**
  String get components;

  /// The page of a word that the dictionary doesn’t have.
  ///
  /// In en, this message translates to:
  /// **'This word is not in the dictionary.'**
  String get wordMissing;

  /// The label of the back button, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get back;

  /// The label of the button that goes back to the search screen, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get searchButton;

  /// A button that opens the page of the word.
  ///
  /// In en, this message translates to:
  /// **'Word page'**
  String get wordPage;

  /// The title of a word’s frequency rank: its rank by how often it appears in the subtitles of dramas, from Jiten.
  ///
  /// In en, this message translates to:
  /// **'Frequency rank (Jiten dramas)'**
  String get wordRankTooltip;

  /// In place of a word’s frequency rank, for a word past the common ranks.
  ///
  /// In en, this message translates to:
  /// **'uncommon'**
  String get rankUncommon;

  /// In place of a word’s frequency rank, for a word past the uncommon ranks.
  ///
  /// In en, this message translates to:
  /// **'rare'**
  String get rankRare;

  /// After a sense of a word: it applies only to these written forms or readings.
  ///
  /// In en, this message translates to:
  /// **'only {forms}'**
  String onlyForms(String forms);

  /// Shown when the example sentences of a word can’t be loaded.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t load examples: {error}'**
  String examplesFailed(String error);

  /// The title of a word’s example sentences.
  ///
  /// In en, this message translates to:
  /// **'Examples'**
  String get examples;

  /// A number of sentences: of a word’s examples, or of a content pack.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 sentence} other{{count} sentences}}'**
  String sentenceCount(int count);

  /// A button that loads more example sentences.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get more;

  /// On a deck’s line of counts: its cards not studied yet. Also the cards left today on the study screen.
  ///
  /// In en, this message translates to:
  /// **'{count} new'**
  String countNew(int count);

  /// On a deck’s line of counts: its cards in their first steps. Also the cards left today on the study screen.
  ///
  /// In en, this message translates to:
  /// **'{count} learning'**
  String countLearning(int count);

  /// On a deck’s line of counts: its cards reviewed with an interval under 21 days.
  ///
  /// In en, this message translates to:
  /// **'{count} young'**
  String countYoung(int count);

  /// On a deck’s line of counts: its cards reviewed with an interval of 21 days or more, and those the user marked known.
  ///
  /// In en, this message translates to:
  /// **'{count} mature'**
  String countMature(int count);

  /// On a deck’s line of counts: its cards to review today.
  ///
  /// In en, this message translates to:
  /// **'{count} due today'**
  String dueToday(int count);

  /// The chance of recalling a card, or the mean chance of a deck’s cards.
  ///
  /// In en, this message translates to:
  /// **'{percent}% recall'**
  String recallPercent(int percent);

  /// The state of a card not studied yet.
  ///
  /// In en, this message translates to:
  /// **'new'**
  String get stateNew;

  /// The state of a card in its first steps.
  ///
  /// In en, this message translates to:
  /// **'learning'**
  String get stateLearning;

  /// The state of a card reviewed with an interval under 21 days.
  ///
  /// In en, this message translates to:
  /// **'young'**
  String get stateYoung;

  /// The state of a card reviewed with an interval of 21 days or more, or marked known.
  ///
  /// In en, this message translates to:
  /// **'mature'**
  String get stateMature;

  /// The button that makes a deck, and the title of the dialog that names it.
  ///
  /// In en, this message translates to:
  /// **'New deck'**
  String get newDeck;

  /// The title of the dialog that renames a deck.
  ///
  /// In en, this message translates to:
  /// **'Rename deck'**
  String get renameDeck;

  /// A menu item or button that renames a deck or a content pack.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get rename;

  /// A menu item or button that deletes a deck or a content pack.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get delete;

  /// The title of the dialog that confirms the deletion of a deck or a content pack.
  ///
  /// In en, this message translates to:
  /// **'Delete {name}?'**
  String deleteNamed(String name);

  /// In the dialog that confirms the deletion of a deck.
  ///
  /// In en, this message translates to:
  /// **'Your reviews of its cards are kept.'**
  String get deckReviewsKept;

  /// The label of a deck page’s menu button, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Show menu'**
  String get showMenu;

  /// The field of a name: of a deck or a content pack.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get name;

  /// A button that confirms a dialog.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get ok;

  /// The tooltip of the button that removes a card from a deck.
  ///
  /// In en, this message translates to:
  /// **'Remove from deck'**
  String get removeFromDeck;

  /// What the empty search field of a deck page shows.
  ///
  /// In en, this message translates to:
  /// **'Search for words to add'**
  String get searchWordsToAdd;

  /// The title of the dialog that lists a word’s cards to add to a deck.
  ///
  /// In en, this message translates to:
  /// **'Add to {deck}'**
  String addToDeck(String deck);

  /// In place of the Add button of a card that was added to a deck.
  ///
  /// In en, this message translates to:
  /// **'Added'**
  String get added;

  /// A button that closes a dialog when the user is finished.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get done;

  /// The reviews of a day, in the tooltip of its square of the heatmap.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =0{No reviews} =1{1 review} other{{count} reviews}}'**
  String reviewCount(int count);

  /// Under the last bar of the chart of what Explain cost each day.
  ///
  /// In en, this message translates to:
  /// **'Today'**
  String get today;

  /// The label of a kanji’s stroke order chart, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Stroke order, 1 stroke} other{Stroke order, {count} strokes}}'**
  String strokeOrder(int count);

  /// The title of the settings, and the label of the button that opens them, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get settings;

  /// A setting: the most new cards that a day’s study shows.
  ///
  /// In en, this message translates to:
  /// **'New cards per day'**
  String get newPerDay;

  /// A setting: the number of due reviews over which a day’s study shows no new cards.
  ///
  /// In en, this message translates to:
  /// **'Review limit'**
  String get reviewLimit;

  /// Under the Review limit setting.
  ///
  /// In en, this message translates to:
  /// **'No new cards while more reviews than this are due.'**
  String get reviewLimitNote;

  /// A setting: the chance of recalling a card that the reviews aim at. It is a percent.
  ///
  /// In en, this message translates to:
  /// **'Desired retention'**
  String get desiredRetention;

  /// The heading of the settings of the user’s keys for online services.
  ///
  /// In en, this message translates to:
  /// **'API keys'**
  String get apiKeys;

  /// The name of the feature that asks an AI model to explain a card: a heading of the settings, and the button on the study screen. Where text names the feature, it is in italics.
  ///
  /// In en, this message translates to:
  /// **'Explain'**
  String get explain;

  /// The setting of the AI model that Explain uses, and the title of the dialog that chooses it.
  ///
  /// In en, this message translates to:
  /// **'Model'**
  String get model;

  /// Under the Model setting when the list of OpenRouter’s models could not be loaded.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t load models: {error}'**
  String modelsFailed(String error);

  /// Under the Model setting when OpenRouter no longer offers the chosen model.
  ///
  /// In en, this message translates to:
  /// **'No longer available.'**
  String get modelGone;

  /// The setting of how much the AI model of Explain reasons before it answers.
  ///
  /// In en, this message translates to:
  /// **'Reasoning'**
  String get reasoning;

  /// Under the Reasoning setting when the chosen model does not reason.
  ///
  /// In en, this message translates to:
  /// **'Not supported by this model.'**
  String get reasoningUnsupported;

  /// A choice of the Reasoning setting: the model’s own effort.
  ///
  /// In en, this message translates to:
  /// **'Model default'**
  String get effortDefault;

  /// A choice of the Reasoning setting.
  ///
  /// In en, this message translates to:
  /// **'None'**
  String get effortNone;

  /// A choice of the Reasoning setting.
  ///
  /// In en, this message translates to:
  /// **'Minimal'**
  String get effortMinimal;

  /// A choice of the Reasoning setting.
  ///
  /// In en, this message translates to:
  /// **'Low'**
  String get effortLow;

  /// A choice of the Reasoning setting.
  ///
  /// In en, this message translates to:
  /// **'Medium'**
  String get effortMedium;

  /// A choice of the Reasoning setting.
  ///
  /// In en, this message translates to:
  /// **'High'**
  String get effortHigh;

  /// A choice of the Reasoning setting.
  ///
  /// In en, this message translates to:
  /// **'Extra high'**
  String get effortExtraHigh;

  /// The prices of an AI model in US dollars, per million tokens of input and of output.
  ///
  /// In en, this message translates to:
  /// **'Input {input}/M · Output {output}/M'**
  String modelPrices(String input, String output);

  /// The heading of the settings that show what the user spent on AI models, and their credit at OpenRouter.
  ///
  /// In en, this message translates to:
  /// **'Spending summary'**
  String get spendingSummary;

  /// Under the boxes of the spending summary when the credit at OpenRouter could not be loaded.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t load your credit: {error}'**
  String creditFailed(String error);

  /// The label of the box of what the user spent on Explain and on content packs in all, in US dollars.
  ///
  /// In en, this message translates to:
  /// **'Spent'**
  String get spent;

  /// The label of the box of what is left of the user’s credit at OpenRouter, in US dollars.
  ///
  /// In en, this message translates to:
  /// **'Credit'**
  String get credit;

  /// The title of the bar chart of what Explain cost each of the last 30 days. explain is the name of the feature, which is in italics.
  ///
  /// In en, this message translates to:
  /// **'{explain} cost per day'**
  String explainChart(String explain);

  /// The heading of the column of titles in the table of what each content pack cost to build.
  ///
  /// In en, this message translates to:
  /// **'Content pack'**
  String get packColumn;

  /// The heading of the column of dates in the table of what each content pack cost to build: when the pack was last built.
  ///
  /// In en, this message translates to:
  /// **'Last built'**
  String get lastBuiltColumn;

  /// The heading of the column of costs, in US dollars, in the table of what each content pack cost to build.
  ///
  /// In en, this message translates to:
  /// **'Cost'**
  String get costColumn;

  /// In the table of what each content pack cost, in place of the title of a pack that was deleted.
  ///
  /// In en, this message translates to:
  /// **'Deleted pack'**
  String get deletedPack;

  /// What a content pack’s build does after the user stopped it, until the requests on their way are done.
  ///
  /// In en, this message translates to:
  /// **'Stopping'**
  String get buildStopping;

  /// What a content pack’s build does while it downloads the dictionaries that builds need.
  ///
  /// In en, this message translates to:
  /// **'Downloading'**
  String get buildDownloading;

  /// What a content pack’s build does before its first stage.
  ///
  /// In en, this message translates to:
  /// **'Starting'**
  String get buildStarting;

  /// A stage of a content pack’s build.
  ///
  /// In en, this message translates to:
  /// **'Joining captions into sentences'**
  String get stageJoining;

  /// A stage of a content pack’s build: an AI model marks the names of people and places.
  ///
  /// In en, this message translates to:
  /// **'Finding names'**
  String get stageFindingNames;

  /// A stage of a content pack’s build: an AI model says who each name is.
  ///
  /// In en, this message translates to:
  /// **'Identifying names'**
  String get stageIdentifyingNames;

  /// A stage of a content pack’s build: an AI model gives the readings of the sentences.
  ///
  /// In en, this message translates to:
  /// **'Reading sentences'**
  String get stageReading;

  /// A stage of a content pack’s build: the readings are checked against the dictionary.
  ///
  /// In en, this message translates to:
  /// **'Checking readings'**
  String get stageCheckingReadings;

  /// A stage of a content pack’s build: a stronger AI model reads the sentences whose readings failed the check.
  ///
  /// In en, this message translates to:
  /// **'Reading hard sentences again'**
  String get stageReadingAgain;

  /// A stage of a content pack’s build: an AI model translates the sentences.
  ///
  /// In en, this message translates to:
  /// **'Translating'**
  String get stageTranslating;

  /// A stage of a content pack’s build: the words of each sentence are found in the dictionary.
  ///
  /// In en, this message translates to:
  /// **'Finding words'**
  String get stageFindingWords;

  /// A stage of a content pack’s build: an AI model chooses between dictionary words with the same spelling.
  ///
  /// In en, this message translates to:
  /// **'Choosing between words spelled alike'**
  String get stageChoosingWords;

  /// The last stage of a content pack’s build.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get stageDone;

  /// An error when the user opens a content pack file that is in the library already.
  ///
  /// In en, this message translates to:
  /// **'You already have this content pack.'**
  String get packAlreadyOpen;

  /// An error when the user opens a file that is no content pack the app can use.
  ///
  /// In en, this message translates to:
  /// **'This content pack can’t be opened.'**
  String get packCantOpen;

  /// An error of a content pack’s build when the user has no OpenRouter key.
  ///
  /// In en, this message translates to:
  /// **'Add an OpenRouter key in Settings to build content packs.'**
  String get packNeedsKey;

  /// An error of a content pack’s build that starts before the user’s data is open.
  ///
  /// In en, this message translates to:
  /// **'Your study data isn’t open yet.'**
  String get userDataNotOpen;

  /// An error of Explain when the user has no OpenRouter key.
  ///
  /// In en, this message translates to:
  /// **'Add an OpenRouter key in Settings first.'**
  String get openRouterKeyMissing;

  /// An error of Explain when OpenRouter no longer offers the chosen model. model is its id.
  ///
  /// In en, this message translates to:
  /// **'{model} is no longer available. Choose another model in Settings.'**
  String modelUnavailable(String model);

  /// An error of Explain when the AI model reached its length limit before it answered.
  ///
  /// In en, this message translates to:
  /// **'{model} ran out of room before it could answer.'**
  String modelOutOfRoom(String model);

  /// An error of Explain when the AI model’s answer was empty.
  ///
  /// In en, this message translates to:
  /// **'{model} returned an empty answer.'**
  String modelEmptyAnswer(String model);

  /// The button at the foot of the library that makes a content pack, and the title of its dialog.
  ///
  /// In en, this message translates to:
  /// **'New content pack'**
  String get newContentPack;

  /// The label of a show’s poster that the user can choose for a content pack, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Poster'**
  String get poster;

  /// The label of a dialog’s close button, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get close;

  /// The status of a content pack that has no subtitle files.
  ///
  /// In en, this message translates to:
  /// **'No subtitle files'**
  String get noSubtitleFiles;

  /// The status of a content pack with subtitle files that were not built yet.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file not built} other{{count} files not built}}'**
  String filesNotBuilt(int count);

  /// A button of a content pack’s dialog: adds subtitle files, from Jimaku, a site of subtitles, or from the computer, which a dialog asks.
  ///
  /// In en, this message translates to:
  /// **'Add files'**
  String get addFiles;

  /// A button of a content pack’s dialog: lets the user add files, mark files for removal, and rename the pack.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get edit;

  /// The title of the dialog that confirms the removal of the files that the user marked in a content pack.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Remove 1 file?} other{Remove {count} files?}}'**
  String removeFileCount(int count);

  /// The checkbox in a content pack’s dialog that turns the use of its sentences on or off. Only a pack that is enabled can be a goal.
  ///
  /// In en, this message translates to:
  /// **'Enabled'**
  String get enabled;

  /// A line of a content pack’s dialog: the number of its sentences.
  ///
  /// In en, this message translates to:
  /// **'Size'**
  String get packSize;

  /// A line of a content pack’s dialog.
  ///
  /// In en, this message translates to:
  /// **'Version'**
  String get packVersion;

  /// A line of a content pack’s dialog: the licence of its sentences.
  ///
  /// In en, this message translates to:
  /// **'Licence'**
  String get packLicence;

  /// A line of a content pack’s dialog: where its sentences come from.
  ///
  /// In en, this message translates to:
  /// **'Source'**
  String get packSource;

  /// A button that stops a content pack’s build.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get stop;

  /// A button that builds a content pack’s new subtitle files.
  ///
  /// In en, this message translates to:
  /// **'Build'**
  String get build;

  /// Under a subtitle file of a content pack that was not built yet.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 caption, not built} other{{count} captions, not built}}'**
  String captionsNotBuilt(int count);

  /// Under a subtitle file of a content pack that came from Jimaku, a site of subtitles. Also the choice that adds files from Jimaku.
  ///
  /// In en, this message translates to:
  /// **'From Jimaku'**
  String get fromJimaku;

  /// Under a subtitle file of a content pack that came from Jimaku in an archive. file is the archive’s name.
  ///
  /// In en, this message translates to:
  /// **'From Jimaku, in {file}'**
  String fromJimakuIn(String file);

  /// The status of a download from Jimaku while Jimaku asks the app to wait.
  ///
  /// In en, this message translates to:
  /// **'Waiting for Jimaku’s rate limit'**
  String get jimakuRateLimit;

  /// The status of a download from Jimaku: the files done and all the files.
  ///
  /// In en, this message translates to:
  /// **'Downloaded {done} of {total}'**
  String downloadedFiles(int done, int total);

  /// The status of a download from Jimaku: the size done and the whole size, such as 120 KB of 2.4 MB.
  ///
  /// In en, this message translates to:
  /// **'{done} of {total}'**
  String downloadedBytes(String done, String total);

  /// A size in kilobytes.
  ///
  /// In en, this message translates to:
  /// **'{size} KB'**
  String sizeKb(int size);

  /// A size in megabytes, such as 2.4.
  ///
  /// In en, this message translates to:
  /// **'{size} MB'**
  String sizeMb(String size);

  /// Subtitle files left out of a content pack because they have no Japanese captions.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file with no Japanese} other{{count} files with no Japanese}}'**
  String filesWithNoJapanese(int count);

  /// Subtitle files left out of a content pack because it has them already.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file already in this pack} other{{count} files already in this pack}}'**
  String filesInPack(int count);

  /// Subtitle files left out of a content pack because another file has the same episode.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 duplicate episode} other{{count} duplicate episodes}}'**
  String duplicateEpisodes(int count);

  /// The subtitle files left out of a content pack, such as: 2 files with no Japanese, 1 duplicate episode.
  ///
  /// In en, this message translates to:
  /// **'Left out: {files}'**
  String leftOut(String files);

  /// An error when the files that the user chose hold no subtitle files.
  ///
  /// In en, this message translates to:
  /// **'No subtitle files found.'**
  String get noSubtitleFilesFound;

  /// The title of a content pack that the user gave no name.
  ///
  /// In en, this message translates to:
  /// **'Untitled'**
  String get untitled;

  /// The title of the dialog that confirms the subtitle files to add to a content pack.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Add 1 file?} other{Add {count} files?}}'**
  String addFileCount(int count);

  /// The title of the dialog that confirms a new content pack.
  ///
  /// In en, this message translates to:
  /// **'Create content pack?'**
  String get createPackQuestion;

  /// The title of the dialog that adds subtitle files to a content pack.
  ///
  /// In en, this message translates to:
  /// **'Add subtitle files'**
  String get addSubtitleFiles;

  /// A button that goes on to the next step of a dialog.
  ///
  /// In en, this message translates to:
  /// **'Next'**
  String get next;

  /// The button that makes a new content pack.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get create;

  /// A choice of the new content pack dialog: subtitle files from the computer.
  ///
  /// In en, this message translates to:
  /// **'From subtitle files'**
  String get fromSubtitleFiles;

  /// A choice of the new content pack dialog: a content pack file from the computer.
  ///
  /// In en, this message translates to:
  /// **'Open a content pack'**
  String get openContentPack;

  /// What the empty search field of Jimaku, a site of subtitles, shows.
  ///
  /// In en, this message translates to:
  /// **'Search Jimaku'**
  String get searchJimaku;

  /// When a search of Jimaku finds no show.
  ///
  /// In en, this message translates to:
  /// **'Nothing found.'**
  String get nothingFound;

  /// What the empty field that filters a show’s subtitle files shows.
  ///
  /// In en, this message translates to:
  /// **'Filter'**
  String get filter;

  /// When Jimaku has no subtitle files for the chosen show.
  ///
  /// In en, this message translates to:
  /// **'No subtitle files for this show.'**
  String get noFilesForShow;

  /// A number of subtitle files.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file} other{{count} files}}'**
  String fileCount(int count);

  /// The title of the section of the decks the user made, on the goals page.
  ///
  /// In en, this message translates to:
  /// **'Decks'**
  String get decks;

  /// The tab of the goals page with the content packs.
  ///
  /// In en, this message translates to:
  /// **'Library'**
  String get library;

  /// The number of cards of a deck.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 card} other{{count} cards}}'**
  String deckCards(int count);

  /// On the page of a deck the user made or imported, a choice of the order of its new cards: the order of the deck.
  ///
  /// In en, this message translates to:
  /// **'As listed'**
  String get deckOrder;

  /// On the page of a deck the user made or imported, a choice of the order of its new cards: the most frequent words first.
  ///
  /// In en, this message translates to:
  /// **'Most common first'**
  String get frequencyOrder;

  /// On the study home: the cards to review today. Its number is bold.
  ///
  /// In en, this message translates to:
  /// **'{count} to review'**
  String countToReview(int count);

  /// A message after the user marked a card’s word known: it leaves study.
  ///
  /// In en, this message translates to:
  /// **'Marked {word} known'**
  String markedKnown(String word);

  /// The action of a message that undoes what it tells of; or a button that takes the mark off a file of a content pack that was marked for removal.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get undo;

  /// The study screen when there is no card left to study today.
  ///
  /// In en, this message translates to:
  /// **'No more cards today.'**
  String get noMoreCards;

  /// The button that shows the back of a card.
  ///
  /// In en, this message translates to:
  /// **'Show answer'**
  String get showAnswer;

  /// The name of the space bar, as a keyboard shortcut.
  ///
  /// In en, this message translates to:
  /// **'Space'**
  String get spaceKey;

  /// A button’s label with its keyboard shortcut, such as: Show answer  (Space).
  ///
  /// In en, this message translates to:
  /// **'{label}  ({key})'**
  String withShortcut(String label, String key);

  /// The answer to a card that the user did not recall.
  ///
  /// In en, this message translates to:
  /// **'Again'**
  String get again;

  /// The answer to a card that the user recalled.
  ///
  /// In en, this message translates to:
  /// **'Good'**
  String get good;

  /// The button that marks a card’s word known, so that it leaves study.
  ///
  /// In en, this message translates to:
  /// **'Skip'**
  String get skip;

  /// The button that flags a card’s sentence with a comment on its issue, such as a word read wrong; also the title and the confirming button of the dialog that asks for the comment.
  ///
  /// In en, this message translates to:
  /// **'Flag'**
  String get flag;

  /// The hint of the field for what is wrong with a flagged sentence.
  ///
  /// In en, this message translates to:
  /// **'Comment (optional)'**
  String get flagComment;

  /// A message after the user flagged a card’s sentence: the card comes again with another sentence.
  ///
  /// In en, this message translates to:
  /// **'Flagged the sentence of {word}'**
  String flaggedSentence(String word);

  /// What the empty field of a follow-up question to Explain shows.
  ///
  /// In en, this message translates to:
  /// **'Ask a follow-up'**
  String get askFollowUp;

  /// The label of the button that sends a follow-up question to Explain, for screen readers.
  ///
  /// In en, this message translates to:
  /// **'Ask'**
  String get ask;

  /// The back of a card whose word left the dictionary.
  ///
  /// In en, this message translates to:
  /// **'This card is no longer in the dictionary.'**
  String get cardMissing;

  /// The interval until a card’s next review, in minutes, in few characters.
  ///
  /// In en, this message translates to:
  /// **'{count}m'**
  String intervalMinutes(int count);

  /// The interval until a card’s next review, in hours, in few characters.
  ///
  /// In en, this message translates to:
  /// **'{count}h'**
  String intervalHours(int count);

  /// The interval until a card’s next review, in days, in few characters.
  ///
  /// In en, this message translates to:
  /// **'{count}d'**
  String intervalDays(int count);

  /// The interval until a card’s next review, in months, such as 2.5, in few characters.
  ///
  /// In en, this message translates to:
  /// **'{count}mo'**
  String intervalMonths(String count);

  /// The interval until a card’s next review, in years, such as 1.2, in few characters.
  ///
  /// In en, this message translates to:
  /// **'{count}y'**
  String intervalYears(String count);

  /// An error that the user cannot act on, such as one of the database or of the file system. detail is what it is, in English, for a developer.
  ///
  /// In en, this message translates to:
  /// **'Internal error: {detail}'**
  String internalError(String detail);

  /// An error of a task that the user stopped.
  ///
  /// In en, this message translates to:
  /// **'Stopped.'**
  String get stopped;

  /// An error when a dictionary, a content pack, or the user’s data was made by another version of the app.
  ///
  /// In en, this message translates to:
  /// **'This file is from another version of Matsutake.'**
  String get otherVersion;

  /// An error when the user opens a file that is no content pack.
  ///
  /// In en, this message translates to:
  /// **'{file} is not a content pack.'**
  String notAContentPack(String file);

  /// An error when the user acts on a content pack that was deleted.
  ///
  /// In en, this message translates to:
  /// **'This content pack no longer exists.'**
  String get noSuchPack;

  /// An error when the user chooses the poster of a show that a content pack no longer has.
  ///
  /// In en, this message translates to:
  /// **'This content pack has no such show.'**
  String get noSuchShow;

  /// An error when a subtitle file added to a content pack has no Japanese.
  ///
  /// In en, this message translates to:
  /// **'{file} has no Japanese captions.'**
  String noJapaneseCaptions(String file);

  /// An error when a subtitle file added to a content pack is too long.
  ///
  /// In en, this message translates to:
  /// **'{file} has too many captions.'**
  String tooManyCaptions(String file);

  /// An error when a subtitle file is not text, or is in an encoding that the app does not read.
  ///
  /// In en, this message translates to:
  /// **'{file} is not text in Unicode or Shift JIS.'**
  String notText(String file);

  /// An error when an archive of subtitle files cannot be read. detail is what the system said.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t read {file}: {detail}'**
  String badArchive(String file, String detail);

  /// An error when there was no connection to a service: Jimaku, OpenRouter, or AniList. detail is what the system said.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t reach {service}: {detail}'**
  String unreachable(String service, String detail);

  /// An error when a service, Jimaku or OpenRouter, refused the user’s API key.
  ///
  /// In en, this message translates to:
  /// **'{service} didn’t accept your key.'**
  String keyRefused(String service);

  /// An error when the user has no credit left at OpenRouter.
  ///
  /// In en, this message translates to:
  /// **'Your OpenRouter credit ran out.'**
  String get noCredit;

  /// An error when a service refused a request. status is its HTTP status, and detail what the service said, cut short.
  ///
  /// In en, this message translates to:
  /// **'{service} error {status}: {detail}'**
  String refused(String service, int status, String detail);

  /// An error when a service refused a request and said nothing. status is its HTTP status.
  ///
  /// In en, this message translates to:
  /// **'{service} error {status}'**
  String refusedNoDetail(String service, int status);

  /// An error when OpenRouter answered a request with nothing.
  ///
  /// In en, this message translates to:
  /// **'OpenRouter gave no answer.'**
  String get noAnswer;

  /// An error when AniList has no poster of a content pack’s show.
  ///
  /// In en, this message translates to:
  /// **'AniList has no poster of this show.'**
  String get noCover;

  /// An error when the dictionary that content pack builds need could not be downloaded. detail is what the system said.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t download the dictionary: {detail}'**
  String downloadFailed(String detail);

  /// An error when the dictionary that content pack builds need was not what was expected. detail says how, for a developer.
  ///
  /// In en, this message translates to:
  /// **'The downloaded dictionary is damaged: {detail}'**
  String badDownload(String detail);

  /// The title of the box on the study home that says what new cards come from: the goal.
  ///
  /// In en, this message translates to:
  /// **'Goal'**
  String get goal;

  /// The button of the goal box that opens the goals page, to choose the goal.
  ///
  /// In en, this message translates to:
  /// **'Change'**
  String get changeGoal;

  /// The button of the goal box when the user has no goal: it opens the goals page. Also the button of each goal on the goals page, which makes it the goal and goes back to the study home.
  ///
  /// In en, this message translates to:
  /// **'Choose'**
  String get chooseGoal;

  /// On the goals page, in place of the Choose button of the goal the user has.
  ///
  /// In en, this message translates to:
  /// **'Current goal'**
  String get currentGoal;

  /// The button on the card of the goal, on the goals page, that leaves the user with no goal.
  ///
  /// In en, this message translates to:
  /// **'Unset'**
  String get unsetGoal;

  /// In the goal box when no goal is on.
  ///
  /// In en, this message translates to:
  /// **'No goal'**
  String get noGoal;

  /// In the goal box when the user has no goal, under “No goal”: Study brings reviews but no new cards.
  ///
  /// In en, this message translates to:
  /// **'You’ll only review until you choose one.'**
  String get noGoalHint;

  /// The tab of the goals page where the user chooses the goal; without content packs (in a test), the title of the page.
  ///
  /// In en, this message translates to:
  /// **'Goals'**
  String get goals;

  /// The name of the frequency goal: every word of Japanese, the most common first, with no end.
  ///
  /// In en, this message translates to:
  /// **'Most common words'**
  String get frequencyGoal;

  /// Under the name of the frequency goal: its milestone, the most common words up to count, which its bar shows.
  ///
  /// In en, this message translates to:
  /// **'Top {count}'**
  String frequencyTop(int count);

  /// Under the name of the frequency goal: its last milestone, every word, which its bar shows.
  ///
  /// In en, this message translates to:
  /// **'All {count}'**
  String frequencyAll(int count);

  /// The title of the section of the goals of the words of content packs, on the goals page.
  ///
  /// In en, this message translates to:
  /// **'Content packs'**
  String get goalsPacks;

  /// In place of the content pack goals, when the user has no content pack of their own.
  ///
  /// In en, this message translates to:
  /// **'No content packs yet. You can make one in the Library.'**
  String get goalsNoPacks;

  /// Beside the first bar of a content pack’s goal: its words that the user studies or knows, each word counted once.
  ///
  /// In en, this message translates to:
  /// **'Unique words'**
  String get uniqueWords;

  /// Beside the second bar of a content pack’s goal: the words of its sentences that the user studies or knows, each counted as many times as it comes.
  ///
  /// In en, this message translates to:
  /// **'Coverage'**
  String get coverage;

  /// At the end of a bar of a content pack’s goal: the share of the bar that the user studies or knows.
  ///
  /// In en, this message translates to:
  /// **'{percent}%'**
  String barPercent(int percent);

  /// Below the content packs on the goals page: the packs whose sentences are off, which can't be goals until they're on.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 more is turned off in the Library.} other{{count} more are turned off in the Library.}}'**
  String packsNotInUse(int count);

  /// The title of the dialog that asks before the sentences of a content pack that is the goal stop being used.
  ///
  /// In en, this message translates to:
  /// **'Stop using {pack}?'**
  String stopUsingPack(String pack);

  /// In the dialog that asks before the sentences of a content pack that is the goal stop being used.
  ///
  /// In en, this message translates to:
  /// **'It’s your goal. You’ll only review until you choose another.'**
  String get stopUsingGoal;

  /// The button of the dialog that stops the use of a content pack’s sentences, and so its goal.
  ///
  /// In en, this message translates to:
  /// **'Stop using'**
  String get stopUsing;

  /// In the legend of a goal’s progress bar: the cards the user has not seen.
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get progressNew;

  /// In the legend of a goal’s progress bar: the cards in their first steps, or relearning.
  ///
  /// In en, this message translates to:
  /// **'Learning'**
  String get progressLearning;

  /// In the legend of a goal’s progress bar: the cards reviewed with an interval under 21 days.
  ///
  /// In en, this message translates to:
  /// **'Young'**
  String get progressYoung;

  /// In the legend of a goal’s progress bar: the cards reviewed with an interval of 21 days or more, and those the user marked known.
  ///
  /// In en, this message translates to:
  /// **'Mature'**
  String get progressMature;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
