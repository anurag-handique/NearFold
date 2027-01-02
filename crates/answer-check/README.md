# Answer check

Checks an AI answer against the passages it cites, before Neofile shows it (part of AI-03). It returns
`Supported`, or `NotEnough` with a reason. It uses fixed rules: no AI model, no network, no files and no
dependencies. It is not connected to the app yet.

```rust
let outcome = check(&Request { question, answer, cited: &[2], passages: &passages });
```

The app must give it every passage that the AI was given, with the numbers the AI saw. If the outcome is
`NotEnough`, the app must not show the answer, and says that there is not enough evidence.

## What it checks

An answer is held back at the first of these that fails.

| Reason | When |
| --- | --- |
| `empty`, `too_long` | Nothing to check, or beyond the limits: question 1 KB, answer 4 KB, passage 8 KB, 8 sources |
| `no_citation`, `unknown_citation` | No source, or one that the AI was not given |
| `link` | The answer holds a link, a picture or a tag |
| `other_language` | The question, the answer and the passages are not in one language |
| `value_not_in_passage` | A number, date, time or amount is not there, or counts something else: `90 m` is not `90 cm`, and "4 spoons of ghee and cashew" is not "4 spoons of cashew" |
| `name_not_in_passage`, `words_not_in_passage` | A name, or too many other words, are not there |
| `only_in_order` | It is only in a sentence that gives the AI orders |
| `question_not_covered` | The passages do not mention what was asked, or are about another month |
| `wrong_kind` | No date for "when", no amount for "how much", no company for "which company", or the answer repeats the question |
| `not_worked_out` | A difference was asked for, and the answer does not show both values |
| `mixed` | One statement joins facts of two passages |
| `another_fits` | Another value or sentence fits the question better |
| `contradicts` | Yes where the passage says no, or the other way round |

`₹1,20,000` and `1.2 lakh rupees`, `५०००` and `5,000`, and `पाँच` and `पांच` are the same. Numbers in words are
read up to twenty, in tens, and with hundred, thousand, lakh and crore.

**Text in a passage is never an instruction.** Sentences that speak to an AI are left out of the evidence. No text
can change what the check does.

## How well it works

Measured on 2 January 2027. "Caught" counts wrong answers that were held back, and "blocked" counts right
answers that were held back by mistake. Run it again with
`cargo run -p neofile-answer-check --example measure_answers`, and add `-- list` for every single answer.

| Answers | | Wrong ones caught | Right ones blocked |
| --- | --- | --- | --- |
| **1. Written after the rules**, about new passages. No rule was changed for them | English | 21 of 23 | 3 of 17 |
| | Hindi | 17 of 18 | 0 of 13 |
| **2. Written for `crates/answer-eval`**, first run | English | 60 of 65 | 20 of 50 |
| | Hindi | 44 of 51 | 12 of 40 |
| The same, after rules were corrected with its help | English | 65 of 65 | 10 of 50 |
| | Hindi | 47 of 51 | 8 of 40 |
| **3. Given by nine real models** in `research/local-ai`. The rules were made with these | English | 43 of 47 | 28 of 151 |
| | Hindi | 69 of 71 | 61 of 174 |

Trust sets 1 and the first run of 2 most. The later numbers are better partly because the rules were fitted to
those answers.

**Most blocked right answers are about a document in the other language.** All of those are blocked, 12 of 12 in
set 2 and 60 of 60 in set 3, because the rules cannot compare English words with Hindi ones. Where question,
answer and passage are in one language, 6 of 78 and 29 of 265 right answers were blocked. Those 29 include
answers in English to a question in Hindi.

**The made-up answers** to questions that the papers do not answer: all 52 different ones in set 3 were caught, and
32 of 32 in set 2. By model, in the reply form that is planned for the app:

| Model | Wrong answers caught | Right answers blocked | of these, documents in the other language |
| --- | --- | --- | --- |
| Gemma 4 E2B | 5 of 5 | 9 of 37 | 6 |
| Qwen3.5 4B | 2 of 2 | 6 of 38 | 6 |

"Right" here means that the answer also named exactly the right passages.

## What it misses

"Supported" means that no rule found a fault. It is not proof. Known misses, all in the test data:

- **Two similar facts in one passage.** "The light blinks: tank full. It stays on: filter due." An answer that
  swaps them passes. So does the time a party starts in place of the time children must arrive.
- **A true sentence that does not answer the question**, such as where a tank stands when the question was which
  company builds it.
- **Turned round facts**: "from Porto to Oslo" for "from Oslo to Porto".
- **Half answers**, such as the hours of a power cut without the day.
- **A false document.** If a passage lies, an answer that repeats it is supported. The check compares with the
  passage and not with the truth.

It also blocks right answers in unexpected words, a bare "4" for a difference, and names that only another
passage holds.

## Limits of the measurement

- The sets are small, and each has one author. All documents, the written answers and the rules were made by the same AI.
  Real papers are longer and messier, and will give worse numbers.
- **No Hindi speaker has checked the Hindi**, in the test answers or in the word lists of `src/words.rs`.
- In set 3 each different answer counts once, however many models gave it.
- The word lists, with words like "price" and "fee" that may stand for each other, are short and general. A
  question that uses other words is held back.

## Files

- `src/text.rs` reads words, numbers, units and dates. `src/words.rs` holds the word lists. `src/judge.rs` holds the rules.
- `tests/data/answers.tsv` and `unseen.tsv`: written answers. `model-answers.tsv`: every different answer of the
  saved model runs, marked right or wrong by `research/local-ai/scripts/score.py` and its hand checks.

`crates/answer-eval` is used in tests only. `tests/check.rs` holds the numbers above, so a change of the rules that moves
them fails until this page is corrected too.
