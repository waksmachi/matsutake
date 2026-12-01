//! The prompts of the paid stages. A placeholder `{name}` is filled with [`fill`].

/// The prompt that reads a sentence in katakana: {text}.
pub const READING: &str = r#"次の日本語の文章について、文脈に合う読みを文全体にわたってカタカナで出力してください。
- 入力の内容を省略、要約、言い換えしないでください。
- 数字や英字も、文脈に合う読みへ変換してください。
- 助詞の「は」と「へ」は、発音どおり「ワ」と「エ」にしてください。
- 読み以外の説明や注釈は出力しないでください。
例：
文章：今日は、晴れです。
読み：キョウワ、ハレデス。
文章：{text}
読み："#;

/// The prompt that translates a sentence into literal English: {sentence}, {names} (the rule of names, or nothing) and {genders} (a line of genders, or nothing).
pub const TRANSLATION: &str = r#"Translate this Japanese sentence into English for a learner who reads the two side by side and wants to see what the Japanese actually says.

- Stay as close to the Japanese as natural English allows. Keep the meanings of its words, its subject and object, its tense and negation, and how certain or polite it sounds where English can show it. Follow the Japanese order of ideas when English can.
- Add nothing the Japanese does not say, and leave nothing out. Where English needs a word that the Japanese leaves unsaid, such as a subject or object, supply the most likely one.
- Where a word-for-word rendering of an idiom, set phrase or proverb would mislead or make no sense, translate its meaning instead.
- Write English, not a gloss: no slashes, notes or alternatives.
{names}- Output only the translation, on one line.

Japanese: {sentence}
{genders}English:"#;

/// The rule of the translation prompt for a sentence with its proper names marked.
pub const NAMES_RULE: &str = r#"- Words between ［ and ］ are proper names: what a person, place, group or work is called. Translate each as a name, never as what its words mean: use its usual English form where it has one (［イギリス］ → Britain, ［日本］ → Japan, ［ジョン］ → John), and romanize it otherwise (［ひとり］ → Hitori). Leave out the brackets. Where English needs a pronoun for a person named in the sentence, use the one that fits the gender given for them.
"#;

/// The prompt that asks what a proper name is: {name} and {lines}.
pub const CAST: &str = r#"Below are lines from the Japanese subtitles of a show, each with the proper name ［{name}］ marked, and who says the line where the subtitles say.

{lines}

What is ［{name}］? Answer with one word: female or male, for a person or animal whose sex the lines or the name make clear; person, for a person whose sex they do not make clear; other, for anything else (a place, group, work, or product)."#;

/// The prompt that marks the proper names of a line: {before}, {line} and {after}.
pub const NAMES: &str = r#"Mark the proper names in a line of the Japanese subtitles of a show.

A proper name is what something is called, not what it is. It was given to one particular person, animal, group, place, organization, product or work, and it refers to that one bearer whatever its words might mean. Ordinary words describe or classify: they say what a thing is like, and would fit anything else like it, even when the line uses them about one thing.

The lines around it show who and what is being talked about.

Before:
{before}

Line:
{line}

After:
{after}

Output only the line, copied exactly, with each proper name in it between ［ and ］."#;

/// The prompt that chooses the entry of a homograph: {marked}, {reading}, {word}, {word_reading} and {candidates}.
pub const HOMOGRAPH: &str = r#"Sentence: {marked}
Reading: {reading}

Which dictionary entry is the marked word 【{word}】 ({word_reading}) in this sentence?
{candidates}

Answer with the number only. If no entry fits, answer 0."#;

/// The prompt that rewrites captions as sentences of written Japanese: {captions}, {first} and {last}.
pub const JOIN: &str = r#"Below are consecutive captions from the Japanese subtitles of a show, numbered. Each gives the seconds since the caption before it ended, and who speaks where the subtitles say; a caption with no name may be the same speaker or another.

{captions}

The captioner splits sentences across captions, and puts a space where written Japanese has 、 or 。 or nothing. Rewrite captions {first}–{last} as written Japanese, one line per utterance:
- Put on one line the captions that make up one sentence of one person. A caption that is grammatically unfinished, such as one that ends in 〜たら, 〜ので, 〜けど, 〜て or 〜と, or in a noun phrase that the next caption completes, goes on the line of the next caption. If the sentence of caption {last} runs on into the captions after it, finish it with them.
- Keep apart the captions of different people, and a caption that is whole by itself, or that trails off (…) with nothing that completes it.
- If another person cuts into the middle of a sentence with a caption that the sentence goes on without, such as a reaction or a retort, leave that caption out, and put the sentence's captions on one line as if it were not there. Never leave out a caption that the sentence points to or needs, such as what こう or これ refers to.
- Replace each full-width space (　) with 、 or 。 or nothing, as written Japanese has it, and end with 。 a line that ends with no mark. Change nothing else: keep every other character, ！, ？, …, and ～ among them.

Output only the lines, without their numbers."#;

/// The prompt with each `{name}` of `values` replaced; any other brace stays.
pub fn fill(prompt: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(prompt.len());
    let mut rest = prompt;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}').map(|j| (&after[..j], j)) {
            Some((name, j)) if values.iter().any(|(n, _)| *n == name) => {
                out.push_str(
                    values
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map(|(_, v)| *v)
                        .unwrap_or(""),
                );
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
