# Plan: a benchmark of decision models for readings

## 1. Summary

This plan tests the cheap decision models of OpenRouter on 1 task. A model gets a Japanese
sentence, a word of the sentence, and the readings that JMdict gives that word. It says which
reading the sentence uses.

The gold readings come from the Joyo Kanji Yomi Benchmark: Parakeet Edition (JKYB-Parakeet), which
accepts more than 1 reading where context allows it.

A decision model cannot write text. It picks among options that the request names, and it gives a
probability for each. So the task is multiple choice over JMdict's candidate readings.

Senses are out of scope. JKYB-Parakeet names no senses, and no other source gives a sense gold
that can be trusted: the sense numbers of the Tatoeba index follow JMdict as it was when people
indexed each sentence.

## 2. What the benchmark answers

- Which decision model and which prompt read words in context most accurately, for the cost.
- How well each model's probabilities are calibrated, so that a label above a threshold can be
  trusted.
- Whether a model beats the baseline that `content.db` already gives: the reading with the best
  frequency rank.

The use in matsutake is a check of the furigana of the Tatoeba bundle. Tatoeba makes 74% of them
automatically, and they have errors, such as せい for 生 in 生の魚 (`Docs/bundle-design.md`). A model
that reads well could flag or correct them.

It does not measure full-sentence G2P. Its scores are not comparable to the published JKYB-Parakeet
scores of G2P systems, because the word and its candidates are given.

## 3. Data

### 3.1 JKYB-Parakeet

| Item | Value |
| --- | --- |
| Dataset | `Parakeet-Inc/joyo-kanji-yomi-benchmark-parakeet` on Hugging Face, 1 file `data/common_kanji_source.jsonl` |
| Evaluator | `Parakeet-Inc/Joyo-Kanji-Yomi-Benchmark-Parakeet-Edition` on GitHub (Python, uv) |
| Base | SB Intuitions' Joyo Kanji Yomi Benchmark, from the Sarashina2.2-TTS paper (arXiv 2606.25369) |
| Licence | MIT |
| Rows | 13,536: 3 sentences for each of 4,512 kanji-reading pairs of the Joyo table and its appendix |
| Categories | 7,056 on readings, 6,108 kun readings, 372 appendix words (jukujikun, ateji) |

Each row has the sentence (`text`), the sentence with 1 target tagged (`tagged_text`, as
`チームの結束を<固>める`), the katakana reading of the sentence (`yomi`, `tagged_yomi`), and the
acceptable readings of the target: `readings.natural`, and `readings.marginal` for readings that
dictionaries allow but the context makes unusual (ガンキョウ for 眼鏡). 75 rows have more than 1
natural reading (ショウ and ドウ for 憧 in 憧憬), and 55 have a marginal reading.

Things to know:

- **The tag is 1 kanji, not a word.** The tag is the smallest span of the target: `<固>める`,
  `<売>れない`. An appendix word is tagged whole: `<眼鏡>`. Nothing names a JMdict entry.
- **The readings are orthographic kana**, except that the particles は and へ are ワ and エ. The
  evaluator normalizes both sides before comparing: it applies NFKC, folds ヂヅヲヰヱ, turns ー
  into the preceding vowel, ウ after an o-row kana into オ, and イ after an e-row kana into エ.
- **Readings outside the tag were standardized**, not annotated: 私 is always ワタシ, 明日 is
  アシタ, 日本 is ニホン, 良い is ヨイ. Only the tag has alternatives.
- **Some sentences are LLM-generated** (`source` = `added_llm`). The analysis splits scores by
  `source`.

### 3.2 Matching the rows to JMdict

A prototype matched the rows to `content.db` (built from JMdict and JmdictFurigana). For each row
it:

1. Finds every written form of JMdict that covers the tagged characters in the sentence. The form
   of a verb or an i-adjective also matches when only its last kana differs from the sentence, so
   that 固める matches 固めて and 住む matches 住んで. Other words must match whole: otherwise 何か
   and 何て match 何本.
2. For each (written form, reading) pair, takes the kana of each character from `furigana`. A
   pair with no furigana counts only if it is the whole tag; JmdictFurigana has no split for
   どきょう of 読経. A furigana part that crosses the tag rules the pair out.
3. Keeps the pairs whose kana for the tag is a natural reading, and whose kana before and after
   the tag agree with `yomi`. The context check is waived for rows with 2 or more natural
   readings, since `yomi` spells only 1 of them. It allows rendaku at the start of the tag, as
   ビキ for 匹 in 三匹.
4. Takes the longest written form that passes. Its span is the word of the item.
5. The candidates of the item are **every** (entry, reading) pair at that span, whether or not
   it passes. The gold is the set of pairs that pass.

The gold reading picks the span in step 4, but the candidates in step 5 do not depend on it, so a
wrong candidate is never dropped because it disagrees with the gold. An early version kept only
the forms that passed, which leaked the answer.

Results of the prototype:

| | Rows |
| --- | ---: |
| Matched | 13,486 (99.6%) |
| by a whole written form | 11,831 |
| by an inflected form | 1,655 |
| Not matched | 50 |
| With 2 or more distinct candidate readings | 3,007 |
| of them, with at least 1 wrong candidate | 2,525 |
| With 2 or more candidate entries | 2,164 |

The 50 unmatched rows are compounds or names that JMdict lacks, such as 美媛, 窯炉, 岳都, and 久米島.
They leave the benchmark.

**Most rows have nothing to decide.** 10,479 matched rows have 1 candidate reading. 482 more have
only right candidates, such as あみあげ and あみあげる for 編み上げ. They leave the benchmark too. The
test is the 2,525 rows with at least 1 wrong candidate: 1,707 kun, 605 on, and 213 appendix, from
1,430 kanji-reading pairs. Most have 2 to 4 options. The 99th percentile has 10, and the largest
has 16. On these rows, the frequency rank of `card_frequency` already picks a gold reading for
87.8%. That is the bar.

Kinds of span that the prototype gives, and that the implementation should keep:

- expressions of JMdict as the word: 門戸を開く, 身の程を知れ, 形だけ. The longest match prefers them.
- 2 readings of 1 entry that are the same in kana: もみじ and モミジ of 紅葉. The options merge
  readings with the same normalized kana, and the gold is a set.

### 3.3 Item sets

| Set | Items | Use |
| --- | ---: | --- |
| Dev | 500 | chooses the models and the prompts; holds the 220 items of the filter (section 4.1); left out of the final scores |
| Test | 2,025 | the rest of the 2,525 rows |

The 3 sentences of a kanji-reading pair go to the same set.

## 4. Models

OpenRouter serves decision models through its Decisions API, which is in alpha:
`POST https://openrouter.ai/api/alpha/decisions`. Chat-completion SDKs do not work with it. The
live list is `GET /api/v1/models?output_modalities=decisions`. On 2026-10-28 it had 30 entries:
24 models, 5 aliases (`~…-latest`), and 1 `:free` copy. Every model costs $0.15 or less per
million input tokens, and output is free.

| Model id | Input, $/M tokens | Context |
| --- | ---: | ---: |
| `respan/span-01-lite` | 0 | not listed |
| `perplexity/pplx-decider-flash-v1.2` (4B) | 0.01 | 262k |
| `respan/span-02` | 0.01 | 131k |
| `liquid/d1` | 0.02 | 65k |
| `liquid/d1.1` | 0.02 | 65k |
| `perplexity/pplx-decider-v1.2` (27B, open weights) | 0.02 | 262k |
| `inception/mercury-decide` | 0.02 | 65k |
| `respan/span-01` | 0.02 | not listed |
| `cloudflare/clef-flash` | 0.038 | 24k |
| `scaledown/classify-1` | 0.04 | 1M |
| `nace-ai/drex-v1.5` | 0.04 | 131k |
| `liquid/d1-ultra` | 0.042 | 32k |
| `typesafe/jev-1.13` | 0.042 | 262k |
| `typesafe/jev-1.14` | 0.042 | 262k |
| `microsoft/microsoft-decision-1` | 0.042 | 32k |
| `cloudflare/clef` | 0.042 | 65k |
| `togethercomputer/tev1-4b-experimental` | 0.042 | 32k |
| `jaredpalmer/kev-4b` | 0.042 | 8k |
| `upstage/solar-decide-flash` | 0.05 | 524k |
| `upstage/solar-decide` | 0.05 | 524k |
| `nace-ai/drex-v2.0` | 0.06 | 131k |
| `nace-ai/drex-max` | 0.06 | 262k |
| `openai/gpt-6-luna-decisions` | 0.10 | 1.05M |
| `cloudflare/clef-omni` | 0.15 | 65k |

Jev 1.13 and 1.14 rank first and second on OpenRouter's decision rankings, and Decider V1.2 is
third. `typesafe/jev-router` is not in the list: it is a chat-completions router that picks a
chat model, not a decision model.

Notes on fit:

- Respan's Span-01 and Span-01 Lite accept only `noul` questions, with a state of chat messages.
  They cannot take the choice question.
- ScaleDown's Classify-1 rejects a state object with other fields. It takes the state as 1 string.
- Tev1 4B Experimental takes 2 to 24 options. The largest item has 16, so every item fits.
- No vendor publishes scores in Japanese. The filter of section 4.1 is the first evidence.

### 4.1 The filter

On 2026-10-28, a filter ran variant P1 and the shuffled variant P2 on 200 dev items, 1 sentence
from each of 200 kanji-reading pairs, for the 22 models that take a choice question. All 8,800
requests succeeded, for under $0.10. On these items, the frequency rank is right for 163, and the
gold reading is the first option for 116 in JMdict order and for 89 after the shuffle.

| Model | P1 | P2 | P2, 95% interval | Frequency misses it gets | Against frequency, P2 | Picks the first option, P2 | $ per 1,000 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `openai/gpt-6-luna-decisions` | 186 | 182 | 86–94% | 32 of 37 | +32 −13 | 102 | 0.020 |
| `nace-ai/drex-max` | 170 | 173 | 81–91% | 31 | +31 −21 | 84 | 0.010 |
| `perplexity/pplx-decider-v1.2` | 173 | 172 | 81–90% | 31 | +31 −22 | 88 | 0.003 |
| `typesafe/jev-1.14` | 168 | 171 | 80–90% | 29 | +29 −21 | 91 | 0.017 |
| `typesafe/jev-1.13` | 170 | 169 | 79–89% | 29 | +29 −23 | 84 | 0.017 |
| `cloudflare/clef` | 163 | 164 | 76–87% | 29 | +29 −28 | 93 | 0.011 |
| `nace-ai/drex-v2.0` | 166 | 163 | 76–86% | 28 | +28 −28 | 82 | 0.006 |
| `scaledown/classify-1` | 164 | 161 | 74–85% | 28 | +28 −30 | 108 | 0.014 |
| `upstage/solar-decide` | 159 | 161 | 74–85% | 26 | +26 −28 | 96 | 0.021 |
| `microsoft/microsoft-decision-1` | 157 | 157 | 72–84% | 26 | +26 −32 | 94 | 0.004 |
| `inception/mercury-decide` | 161 | 156 | 72–83% | 29 | +29 −36 | 97 | 0.003 |
| `perplexity/pplx-decider-flash-v1.2` | 150 | 152 | 70–81% | 24 | +24 −35 | 69 | 0.002 |
| `cloudflare/clef-omni` | 151 | 151 | 69–81% | 27 | +27 −39 | 85 | 0.032 |
| `nace-ai/drex-v1.5` | 156 | 150 | 69–80% | 27 | +27 −40 | 94 | 0.004 |
| `cloudflare/clef-flash` | 148 | 147 | 67–79% | 27 | +27 −43 | 91 | 0.005 |
| `liquid/d1-ultra` | 145 | 146 | 66–79% | 31 | +31 −48 | 118 | 0.005 |
| `togethercomputer/tev1-4b-experimental` | 145 | 144 | 65–78% | 27 | +27 −46 | 105 | 0.007 |
| `upstage/solar-decide-flash` | 146 | 143 | 65–77% | 22 | +22 −42 | 100 | 0.021 |
| `respan/span-02` | 145 | 140 | 63–76% | 29 | +29 −52 | 120 | 0.002 |
| `liquid/d1` | 141 | 139 | 63–75% | 28 | +28 −52 | 121 | 0.002 |
| `liquid/d1.1` | 141 | 137 | 62–75% | 28 | +28 −54 | 117 | 0.002 |
| `jaredpalmer/kev-4b` | 151 | 134 | 60–73% | 25 | +25 −54 | 87 | 0.004 |

"Against frequency" counts the items that the model gets and the frequency rank misses, then the
reverse. What it shows:

- **Only GPT-6 Luna Decisions beats the frequency rank** by more than chance (exact paired test,
  p = 0.007). Drex Max, Decider V1.2, and the 2 Jevs are ahead by 6 to 10 items, which is not
  significant on 200 (p = 0.2 to 0.5).
- **The models and the frequency rank fail on different items.** The top 5 get 29 to 32 of the 37
  items that frequency misses, and lose 13 to 23 that it gets. A combination may beat both (variant
  P8).
- **Liquid's d1 models and Span-02 lean on the first option.** They pick it 117 to 121 times after
  the shuffle, where gold is first 89 times.
- **Kev 4B depends on order.** It drops from 151 to 134 when the options are shuffled.

The models that go on are the 7 whose interval reaches GPT-6 Luna's lower bound of 86%:

| Kept | Why |
| --- | --- |
| `openai/gpt-6-luna-decisions` | the best, and the only one ahead of frequency |
| `nace-ai/drex-max` | the best probabilities after Luna (mean −log P(gold) 0.35) |
| `perplexity/pplx-decider-v1.2` | as good as Drex Max at a third of the price |
| `typesafe/jev-1.14`, `typesafe/jev-1.13` | the most used decision models; 1.14 is the current build |
| `cloudflare/clef`, `nace-ai/drex-v2.0` | at the edge; the dev sweep decides |

The other 15 are cut. Their intervals end below 86%, and each loses to frequency on the same
items.

### 4.2 The dev sweep

On 2026-10-29, the 7 kept models ran variants P1 to P7 on the 500 dev items, and P1 a second
time. All 28,000 requests succeeded, for $0.39. On these items, the frequency rank is right for
419 (83.8%), a random option for 42.4%, and the gold reading is the first option in JMdict order
for 302.

| Model | P1 | Best variant alone | P2, shuffled | Best with frequency (P8) | Labelled at 98% accuracy, P1 | P1 repeat, same choice | $ per 1,000, P1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `openai/gpt-6-luna-decisions` | 95.0% | P1 95.0% | 93.6% | 95.2% | 82% | 500 | 0.020 |
| `perplexity/pplx-decider-v1.2` | 87.2% | P5 89.6% | 86.6% | 93.0% | 55% | 500 | 0.003 |
| `nace-ai/drex-max` | 85.8% | P7 86.8% | 86.0% | 92.2% | 42% | 494 | 0.010 |
| `typesafe/jev-1.14` | 85.0% | P7 85.6% | 83.6% | 92.4% | 51% | 486 | 0.017 |
| `typesafe/jev-1.13` | 82.8% | P5 84.4% | 83.2% | 91.4% | 36% | 488 | 0.017 |
| `nace-ai/drex-v2.0` | 82.2% | P1 82.2% | 80.8% | 89.8% | 36% | 500 | 0.006 |
| `cloudflare/clef` | 81.0% | P3 82.4% | 81.6% | 89.2% | 16% | 496 | 0.013 |

"Best with frequency" is the best of 2 rules, each tuned by 5-fold cross-validation over pairs: a
frequency prior multiplied into the model's probabilities, and a fallback to the frequency pick
below a threshold. It is the best over the 7 variants, so it flatters by about 1 point.

What it shows:

- **GPT-6 Luna Decisions is the only model that reads well alone.** It beats the frequency rank
  on 69 items and loses on 13 (p < 0.001). It gives the same answer on every repeat. At a
  threshold, it labels 82% of the items with 98% accuracy, and 88% with P5.
- **Alone, the others are no better than the frequency rank.** Only Decider V1.2 with P5 is ahead
  by more than chance (89.6%, p = 0.005).
- **With the frequency rank, the others reach 89% to 93%.** They fix the items that frequency
  gets wrong, and frequency fixes theirs. Luna gains nothing from it.
- **Glosses matter.** P4, kana with no glosses, is worse than P1 for all 7 models, by 1.4 to 7.4
  points.
- **Yes/no per reading does not work.** P6 is worse than P1 for all 7, by 2 to 7 points, and its
  probabilities are the worst calibrated.
- **The other changes are within noise.** P5, the richer descriptions, helps 5 models (Decider
  most, +18 −6) but costs Drex v2.0 7 points and Luna 0.6. Japanese instructions (P7) and opaque
  names (P3) help some models and hurt others by 1 to 4 points. Shuffling (P2) moves each model
  by 1.4 points at most. Averaging P1 and P2 moves each by under 1 point.
- **Jev, Drex Max, and Clef are not deterministic.** They change the choice on 4 to 14 of 500
  repeats.

The full run takes P1, P5, and P2: the reference, the best on average after it, and the shuffled
order, so that every score has an order-free counterpart. P8 is scored on each.

### 4.3 GPT-6 Luna Decisions on the test set

On 2026-10-29, GPT-6 Luna Decisions ran P1, P2, and P5 on the 2,025 test items. All 6,075 requests
succeeded, for $0.13. The frequency rank is right for 88.7% of these items.

| Variant | Accuracy | 95% interval, by pair | Against frequency | Threshold from dev for 98% | Labelled on test, at |
| --- | ---: | ---: | ---: | ---: | ---: |
| P1 | 95.1% | 93.9–96.2% | +194 −66 | 0.89 | 79.9%, at 99.1% |
| P2, shuffled | 94.8% | 93.7–95.9% | +195 −72 | 0.92 | 75.7%, at 99.0% |
| P5, richer descriptions | 95.9% | 94.8–96.8% | +196 −52 | 0.76 | 89.4%, at 98.5% |

- The scores on test match the scores on dev (95.0% for P1), so the dev sweep did not overfit.
- With P1, on readings are the hardest (90.2%), then appendix words (95.8%) and kun readings
  (96.8%).
- The 11 rows with 2 natural readings score 45% to 55%, too few to read much into.
- Many errors are rare on readings of compounds: ほっせき for 発赤, ほっき for 発起, ふつぎょう for
  払暁. Some are faults of the matcher, not of the model: the matcher fails on 勝手 and 日和見 and
  falls back to 勝 and 日和, whose candidates do not include the right word.

Facts of the API that shape the prompts:

- A request has a `state` (a string, an object, or an array) and named `questions`. A `choice`
  question has `instructions` and `criteria`, a map from option name to a description. A `noul`
  question gives the probability that a condition holds.
- The answer to a `choice` gives the option, a probability for each option, and a `confidence`.
  The response gives the exact build (`model`) and the cost (`usage.cost`).
- TypeSafe's limits page says that Jev leans toward the first option, and that it reads questions
  literally. JMdict lists the most common reading of an entry first, so order is a confound. The
  prompts control for it (variant P2).
- `supported_parameters` is empty: there is no temperature or seed. Each variant runs once, and
  a repeat of the dev set measures how stable the answers are.
- There is no control of reasoning. The 7 kept models accept `reasoning: {"effort": "high"}` and
  `reasoning_effort: "high"` and ignore them. On 20 items, the choices and the token counts stayed
  the same, and the probabilities moved no more than between 2 plain runs. The plain runs agree on
  the choice for 138 of 140 requests. Jev and Drex Max move their probabilities on about half of
  the items, and GPT-6 Luna, Decider V1.2, and Drex v2.0 not at all.

## 5. Prompt variants

**P1, the reference.** The state names the sentence with the word marked, the word, and its
dictionary form. 1 choice question names the readings by their kana, each described by the first
glosses of its entry. The options are in JMdict order, and the instructions are in English.

```json
{
  "model": "typesafe/jev-1.14-20261014",
  "state": {
    "sentence": "手のひらのような形をした【紅葉】の葉を拾った。",
    "word": "紅葉",
    "dictionary_form": "紅葉"
  },
  "questions": {
    "reading": {
      "type": "choice",
      "instructions": "The reading of the word in 【】 in this sentence",
      "criteria": {
        "こうよう": "leaves turning red (in autumn); red leaves; autumn colours",
        "もみじ": "maple (tree); red leaves (of autumn); venison"
      }
    }
  }
}
```

The other variants each change 1 thing from P1:

| Variant | Change | What it tests |
| --- | --- | --- |
| P2 | Options shuffled with a fixed seed per item; the dev set also runs reversed | The bias toward the first option, which JMdict order hides |
| P3 | Option names `a`, `b`, `c`, with the kana moved into the description | Whether the model reads the kana of the names |
| P4 | Options with no description, only kana | Reading from knowledge, not from glosses |
| P5 | Each description as an object: glosses, part of speech, `misc` tags (uk, arch, col, …) | Whether the tags help, such as a reading marked archaic |
| P6 | 1 `noul` question per reading, "the word in 【】 is read this way"; the highest wins in code | Options judged one at a time, with no position to favour |
| P7 | Instructions in Japanese: 「【】の語のこの文での読み」 | The language of the instructions |
| P8 | No new request: the model's probabilities combined in code with the frequency rank, as a prior or as a fallback below a threshold | Whether the model and the frequency rank cover each other's misses (section 4.1) |

P1 and the 2 best other variants, judged on the dev set, go to the full run. P8 needs only the
answers of another variant, so it is scored for each.

## 6. Metrics and baselines

**Accuracy.** The accuracy is the share of items whose chosen reading is in the gold set. The
relaxed accuracy also accepts marginal readings, as in the JKYB-Parakeet evaluator. Both are
reported by category and by `source`.

**Probabilities.** For each model, the plan reports the Brier score, the expected calibration
error, and accuracy against coverage: the share of items a model can label at 95% and 98%
accuracy by thresholding its probability.

**Bias and cost.** The rate at which each model picks the first option, from P1 against P2. The
agreement between 2 runs of the dev set. The cost and the latency (p50 and p95) per 1,000 items,
and the error rate.

**Baselines.** A random candidate, which gets 43.0% of the 2,525 items as an expectation. The best
frequency rank in `card_frequency`, which gets 87.8%.

**Uncertainty.** The test set has 2,025 items, which gives a 95% interval of about ±1.4 points near
90%. The 3 sentences of a kanji-reading pair share a word, so the intervals come from a bootstrap
over pairs, and 2 models are compared on the same items with a paired test.

## 7. Running

**Phase 0: setup.** Done. The key is `OPENROUTER_API_KEY` in `.env`, which git ignores. Pin each
model to its `canonical_slug`, not an alias, and store the `model` of each response.

**Phase 1: probe and filter.** Done (section 4.1). A request has 440 to 600 input tokens, and
costs $0.002 to $0.03 per 1,000 requests.

**Phase 2: data.** Port the matcher of section 3.2. Write the dev and test sets as JSONL: the
item, its candidates with entry ids, and the gold.

**Phase 3: dev sweep.** Done (section 4.2): 28,000 requests, $0.39.

**Phase 4: full run.** 2,025 items × P1, P2, and P5 × 7 models, 42,525 requests, about $0.60 at the
costs of the sweep.

**Phase 5: report.** A leaderboard, calibration curves, the coverage at 98%, and the errors
grouped by kind: the wrong entry, a wrong reading of the right entry, and a marginal reading.

**Cost.** At the filter's mean cost of the 7 models, about $0.012 per 1,000 requests, both phases
together cost under $1. P6 asks 1 question per reading. If a provider bills the state once per
question, P6 costs a few times as much, which is still under $5.

**Throughput.** The rate limits of the API are not published. A client with a concurrency limit
per model and backoff on 429, 502, and 529 handles them. Requests are logged as JSONL keyed by
(model, variant, item), so a run that stops resumes from where it stopped.

**Where the code goes.** Python with uv in `tools/reading-bench/`, like the JKYB-Parakeet
evaluator. The data and the results stay out of git.

## 8. Risks and open questions

- **Contamination.** JKYB-Parakeet has been public since August 2026, and models built since then
  may have seen it.
- **The word is given.** The benchmark gives the span and the candidates. That fits Tatoeba, whose
  index gives the words, but not raw text. A later variant could offer the entries of every span
  around the tag and score the choice of span too.
- **The aliases move.** Pinning fixes the builds of a run. A rerun on a new build is a new row in
  the results, not a replacement.

## 9. Free-response mode

A chat model writes the reading of the whole sentence in katakana, with no list of candidates.
The prompt is Parakeet's own LLM prompt, word for word, and each model runs at its default
settings, as in Parakeet's comparison of 75 systems. The JKYB-Parakeet evaluator scores the
output, so the scores line up with Parakeet's published table. The evaluator turns hiragana into
katakana and drops spaces and punctuation, so those quirks of some models cost nothing.

### 9.1 Sample

The preliminary run uses 500 rows, 1 per kanji-reading pair:

| Stratum | Rows in the benchmark | Share | Rows sampled |
| --- | ---: | ---: | ---: |
| Ambiguous: JMdict offers at least 1 wrong reading (the dev and test items) | 2,525 | 18.65% | 300, from test |
| Other | 11,011 | 81.35% | 200 |

A random 500 rows would hold about 5 errors for a model near 99%, too few to separate models. So
the sample is weighted toward the ambiguous rows. Each stratum gets its own score, and the
weighted sum estimates the score on all 13,536 rows. Sudachi checks the design: on the sample it
scores 91.7% ambiguous and 98.0% other, an estimate of 96.8% (95% CI 95.0–98.7%), against its true
97.38%. Comparisons between models on the same rows are much tighter than that interval.

### 9.2 Models

All run through OpenRouter's Batch API at half the live price, except where noted.

| Model | Batch $/M in, out | Why |
| --- | --- | --- |
| `google/gemini-4-argon` | 1.00, 5.00 | Google's new flagship; the price doubles on 2026-12-01 |
| `google/gemini-3.8-flash` | 0.375, 1.875 | Gemini 3.6 Flash scored 99.14% in Parakeet's table |
| `google/gemini-3.1-pro-preview` | 1.00, 6.00 | Anchor: 99.75% in Parakeet's table; Argon's predecessor |
| `openai/gpt-6.1-sol` | 1.00, 5.00 | Argon's price; GPT-5.6 Sol scored 99.61% |
| `openai/gpt-6.1-terra` | 0.50, 2.50 | GPT-5.6 Terra scored 98.96% |
| `openai/gpt-6-luna` | 0.05, 0.25 | The chat model behind the best decision model |
| `openai/gpt-5.6-luna` | 0.10, 0.60 | Anchor: 98.90% in Parakeet's table |
| `anthropic/claude-sonnet-5.5` | 1.00, 5.00 | Argon's price; Sonnet 5 scored 98.01% |
| `anthropic/claude-haiku-5.5` | 0.05, 0.25 | Luna's price; Haiku 4.5 scored only 88.30% |
| `deepseek/deepseek-v4.1-flash` | 0.05, 0.15 | The cheapest; Nejumi 0.816 |

The two anchors test the harness: their scores should match Parakeet's within the interval.
GLM-5.3 Flash is left out because its batch price is higher than its live price.

### 9.3 Cost

A probe sent 3 ambiguous sentences to each model on the live API, for $0.05, to measure the
tokens. Most models reason little at their defaults. Argon and Sonnet reported no reasoning at all.
Argon reasons about 270 tokens at high effort, while Sonnet still does not reason.

| Model | Setting | Tokens out | 500 rows | With twice the output |
| --- | --- | ---: | ---: | ---: |
| Gemini 4 Argon | default | 23 | $0.14 | $0.20 |
| Gemini 4 Argon | high | 296 | $0.82 | $1.56 |
| Gemini 3.8 Flash | default | 219 | $0.23 | $0.44 |
| Gemini 3.8 Flash | high | 535 | $0.53 | $1.03 |
| Gemini 3.1 Pro | default | 339 | $1.09 | $2.10 |
| GPT-6.1 Sol | default | 57 | $0.22 | $0.37 |
| GPT-6.1 Sol | high | 103 | $0.34 | $0.60 |
| GPT-6.1 Terra | default | 82 | $0.14 | $0.25 |
| GPT-6 Luna | default | 256 | $0.04 | $0.07 |
| GPT-6 Luna | high | 195 | $0.03 | $0.05 |
| GPT-5.6 Luna | default | 137 | $0.05 | $0.09 |
| Claude Sonnet 5.5 | default | 35 | $0.19 | $0.28 |
| Claude Haiku 5.5 | default | 383 | $0.05 | $0.10 |
| DeepSeek V4.1 Flash | default | 881 | $0.07 | $0.14 |
| **All 14 batches** | | | **about $3.95** | **about $7.30** |

The 10 defaults alone cost about $2.25, and Gemini 3.1 Pro is half of that. Output tokens are
capped at 3,000 per request, against a probe peak near 1,100. OpenRouter checks a batch's estimated
cost against the credit balance at submission. At the cap, the worst case is about $7.60 for Argon
and $9 for Gemini 3.1 Pro, against a balance of about $8 on 2026-10-29. A top-up of about $10, or
submitting the expensive batches one at a time, avoids a refusal.

### 9.4 Running

- `fr_run.py probe` sends live requests and logs tokens and cost.
- `fr_run.py submit` sends 1 batch per model and setting; `fetch` polls it and writes predictions.
- `fr_launch.sh` submits all 14 batches and skips any already sent.
- `score_fr.py` reports both strata and the weighted estimate from the evaluator's per-row output.

Batches finish within 24 hours, with a median of about 7 minutes in OpenRouter's beta. Results come
back out of order and are matched by request ID. Cost is reported per batch.

A word-level task, the reading of the marked word on the 500 dev items, can follow on the same
machinery. Its scores would compare directly with the decision models.

## Sources

- JKYB-Parakeet: dataset `https://huggingface.co/datasets/Parakeet-Inc/joyo-kanji-yomi-benchmark-parakeet`,
  evaluator `https://github.com/Parakeet-Inc/Joyo-Kanji-Yomi-Benchmark-Parakeet-Edition`
- The original benchmark: `https://arxiv.org/abs/2606.25369` (Sarashina2.2-TTS)
- OpenRouter decision models: `https://openrouter.ai/rankings/decisions`, the Decisions API
  reference `https://openrouter.ai/docs/api/api-reference/alphadecisions/submit-a-decisions-request`,
  and the decisions skill `https://github.com/OpenRouterTeam/skills/tree/main/skills/openrouter-decisions`
- Jev's limits: `https://docs.typesafe.ai/model-jaggedness/jev-1.13.md`
- Koriyama, "Benchmarking Large Language Models for Grapheme-to-Phoneme Conversion: A Japanese
  Case Study", `https://arxiv.org/abs/2606.22009`
- Nejumi Leaderboard 4, as summarized by Qualiteg on 2026-10-22: `https://journal.qualiteg.com/llm-ranking-2026/`
- JP-TL-Bench: `https://github.com/shisa-ai/jp-tl-bench`
- Claude Haiku 5.5 benchmarks: `https://emergent.sh/learn/claude-haiku-5-5-benchmarks`
- Parakeet's comparison of 75 systems, with its LLM prompt: `https://zenn.dev/parakeet_tech/articles/936532be817118`
- OpenRouter Batch API: `https://openrouter.ai/docs/batch-quickstart`
- Gemini 4 Argon pricing: `https://openrouter.ai/google/gemini-4-argon:batch`
