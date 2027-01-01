# Third-party notices

Some calibration fixtures and writing references are adapted from material
distributed under the following license.

```text
MIT License

Copyright (c) 2026 coji

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Rust dependencies retain their respective licenses. See `Cargo.lock` for the
exact dependency graph.

## Revision guidance

Some editorial examples and revision guidance adapt material by nanaism,
distributed under the following license. The skill bundle retains the same
notice in `licenses/nanaism-MIT.txt`. No external checking program is bundled.

The v0.4.3 rules `repeated_sentence_ending` and `negated_contrast`, and the
widened `short_topic_comma`/`short_object_comma`/`short_subject_comma`, adapt
conditions from yomiyasu 3.0.0 `scripts/yomiyasu_lint.py` by nanaism: the
counted sentence-ending forms, skipping sentences shorter than four characters
and endings inside closing brackets, the 「AではなくB、Cでもある」 exception, and
the 「〜的には」 connective. The detection is Suiko's own morphological
implementation; no code is copied.

v0.4.4 reimplements further ideas from yomiyasu 3.4.1 (`3979c75`)
without copying code. From `scripts/yomiyasu_lint.py`: the conditions of
`bare_verb_chain`, `copy_comma_noun` (including its word lists of modifiers
and nouns to skip), `trailing_colon`, `dash_insertion`, and `dash_list_ending`;
the 「版」 and 「回帰」 entries of `translated_term`; several `meta_filler` phrases;
and the 「多岐にわたる」「が求められている」 forms of `ai_phrase` (as
`stock_expression`). From `scripts/yomiyasu_diff.py`: the comparisons of
quantifier and deadline words (`quantifier`, `deadline`), the 「AかB」→「AとB」
choice change, the 24-hour time normalization, and the role and value swaps of
the nested-subject and topic checks (`role_swapped`, `value_swapped`).

It also reimplements, without copying code: the `--doc-type` values and the
per-type tables of rules to skip, restrict, and turn off; the conditions of
`slide_comma`; and, from `scripts/yomiyasu_diff.py` and `docs/tools.md`, the
matching and non-matching forms of the topic checks (`person_swapped`,
`negation_moved`), the boundary wording (`boundary_changed`), the obligation
strength (`obligation_changed`), the addressee and scope of guarantees
(`promise_added`), the ▲/△ sign, masked numbers, and minute-zero times.

From yomiyasu 3.5.0 and 3.5.1 (`f0b626f`), it reimplements, without copying
code, the cases fixed in `scripts/yomiyasu_diff.py` and checked in
`tests/test_v350_meridiem.py` and `tests/test_v350_guarantee.py`: item names
with wider shapes for time swaps, swaps across merged or split sentences,
start and end roles of times, a time lost from one of two sentences, 「半」 as
thirty minutes, continuity and no-cost assurances as guarantees with one-to-one
matching, and the customer-to-user change of the guarantee target.
From yomiyasu 3.6.0 and 3.6.1 (`c39bffb`), the `term` entries of
`suiko terms --calques` reimplement, without copying code, the conditions of
the type 4 and type 5 `calque` checks in `scripts/yomiyasu_lint.py` (the
single-kanji words and the multi-kanji terms, their shapes, context words,
and exclusions). `tests/fixtures/upstream/yomiyasu-calque-terms.tsv` holds
example sentences taken from yomiyasu's tests under its MIT license. The
request check in `src/diff/requests.rs` reimplements the 3.6.1 conditions
(issue #110) for question-form requests restated with the requested action
negated, without copying code. The `inflated_role_word` rule follows the
"role words" entry of `references/slop-catalog.md` and the `正本`, `台帳`,
and `ゲート` entries of `scripts/yomiyasu_lint.py` (the words and their literal
exclusions); it reads words from Sudachi morphemes and does not copy code.
`outline --paragraphs --review` follows the coverage check of
`skills/critical-thinking/scripts/coverage.py` in coji/natural-japanese.

`outline --paragraphs` and `terms --calques` adapt the units and word shapes
of `paragraphs.py` and `calques.py` in coji/natural-japanese
(`skills/natural-japanese/scripts/`), under the coji license above. The
`diff --rev` option follows the `--git` usage of its `newfacts.py`.

```text
MIT License

Copyright (c) 2026 nanaism

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## sudachi.rs and SudachiDict

Morphological analysis uses [sudachi.rs](https://github.com/WorksApplications/sudachi.rs)
(v0.7.0, Apache License 2.0). Because upstream is not published on crates.io,
this repository redistributes it unmodified (apart from resource include paths)
as the [suiko-sudachi](https://crates.io/crates/suiko-sudachi) crate under the
Apache License 2.0, with the upstream LICENSE and provenance recorded in
`crates/suiko-sudachi/README.md`. The redistribution will be deprecated in
favor of the official crate once upstream publishes one.

The binary embeds the SudachiDict system dictionary at build time:

- dictionary: SudachiDict 20260723.1 `core`, V1 format (`system.dic`)
- source: https://github.com/WorksApplications/SudachiDict
  (official PyPI wheel `sudachidict_core-20260723.1-py3-none-any.whl`,
  extracted as ZIP without running Python; lexicon contents unchanged from 20260723)
- license: Apache License 2.0
- SHA-256 (wheel):
  `2b711055dca03423869e491eca0ddbe3e17c4d7418ed738fd7c75d4e0eb9e4b1`
- SHA-256 (`system.dic`):
  `b2d8c0c3ece5b5244c3db66c5be9e36dd1f7d73f6e7e6ce68c4ef2ee8640c95b`

SudachiDict's LEGAL notice states that parts of its lexicon and connection
matrix derive from UniDic (Copyright (c) 2011-2013, The UniDic Consortium),
distributed under a BSD-style license. Other entries derive from NEologd.
The full upstream notices (`LEGAL` from the SudachiDict v20260723.1 tag and
`LICENSE-2.0.txt` from the wheel) are included in `data/sudachidict/` in the
source crate and `sudachidict/` in binary release archives. The wheel does not
include `LEGAL`, so it is retained separately. The dictionary is fetched and
verified by `build.rs`.

## AI-generated evaluation documents

`eval/corpus/ai-tech-001.md`, `eval/corpus/ai-essay-001.md`, and
`eval/corpus/ai-business-001.md` were generated by Claude (`claude-fable-5`)
on 2026-08-18 for calibration and are MIT-licensed parts of this repository.
Generation records are in `eval/README.md`.

## Aozora Bunko evaluation text

The evaluation corpus includes a prepared copy of `堕落論` by 坂口安吾,
based on Aozora Bunko card No. 42620:

- work: `堕落論`
- author: 坂口安吾
- source text: `42620_ruby_21051.zip`, last updated 2012-05-19
- source book: `坂口安吾全集14`, ちくま文庫、筑摩書房
- input: 砂場清隆
- proofreading: 高柳典子

The work is out of copyright. Aozora Bunko's file handling standard permits
copying, redistribution, format conversion, and removal or conversion of ruby
and annotation markup for out-of-copyright works. Aozora Bunko asks users to
retain provenance and to describe changes.

For Suiko, the source was decoded from CP932 to UTF-8, line endings were
normalized to LF, the notation guide and bibliographic footer were removed,
and ruby readings, ruby range markers, and input annotations were removed.
Source paragraphs were separated by blank lines so Suiko can analyze them as
plain-text paragraphs. The wording and paragraph boundaries were retained.

Source and terms:

- https://www.aozora.gr.jp/cards/001095/card42620.html
- https://www.aozora.gr.jp/guide/kijyunn.html


## natural-japanese (corpus manifest and fetch tooling)

`eval/sources.toml` seeds its entries from `corpus/sources.json` of
[coji/natural-japanese](https://github.com/coji/natural-japanese) at commit
`0f1cc1c5a4e2aa7590598c88a15c213a60d9545a`, and `src/evaluation/fetch.rs` is
an adaptation of `corpus/fetch.py` from the same commit (changes: TOML input,
SHA-256 lock recording, output paths). natural-japanese is MIT-licensed:

> Copyright (c) 2025 coji
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to
> deal in the Software without restriction, subject to the conditions of the
> MIT License. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.

The full license text is in the upstream repository's `LICENSE` file.

Later, at commit `840bd400cbcb64c8b64d492a144da54fc05776c5`, three detection
ideas were reimplemented in Rust (no code copied): the parenthesized-sentence
pattern of `sentence_in_paren`, the 「調べ」「測り」 entries of
`wago_nominalization` (added to `renyo_noun`), and the comparison of
`scripts/newfacts.py` (added to `diff` as `proper_noun_added`). The next
release also reimplements the condition of `negation_repetition` (sentences
ending in negation, four or more per document) from the same commit.

## Aozora Bunko evaluation texts (via natural-japanese)

`eval/corpus/aozora/` contains twelve out-of-copyright essays, copied from
`corpus/human/aozora/` of coji/natural-japanese at the commit above, which
prepared them from Aozora Bunko XHTML by removing ruby and input annotations.
Each file keeps its provenance header (author, work, card URL, license).
Aozora Bunko's file handling standard permits copying, redistribution, format
conversion, and removal of ruby/annotation markup for out-of-copyright works.

Works and cards:

- `terada-jiji-zakkan.txt`: 時事雑感 by 寺田寅彦 — https://www.aozora.gr.jp/cards/000042/card2458.html
- `terada-jishin-zakkan.txt`: 地震雑感 by 寺田寅彦 — https://www.aozora.gr.jp/cards/000042/card43077.html
- `terada-denen-zakkan.txt`: 田園雑感 by 寺田寅彦 — https://www.aozora.gr.jp/cards/000042/card2441.html
- `terada-zuihitsu-nan.txt`: 随筆難 by 寺田寅彦 — https://www.aozora.gr.jp/cards/000042/card4361.html
- `terada-radio-zakkan.txt`: ラジオ雑感 by 寺田寅彦 — https://www.aozora.gr.jp/cards/000042/card42231.html
- `terada-eiga-zakkan1.txt`: 映画雑感（Ⅰ） by 寺田寅彦 — https://www.aozora.gr.jp/cards/000042/card2467.html
- `nakajima-kyoka-shi-no-bunsho.txt`: 鏡花氏の文章 by 中島敦 — https://www.aozora.gr.jp/cards/000119/card24441.html
- `nakajima-rogiki.txt`: 狼疾記 by 中島敦 — https://www.aozora.gr.jp/cards/000119/card42301.html
- `sakaguchi-seishun-ron.txt`: 青春論 by 坂口安吾 — https://www.aozora.gr.jp/cards/001095/card42624.html
- `sakaguchi-kyogo-ron.txt`: 敬語論 by 坂口安吾 — https://www.aozora.gr.jp/cards/001095/card42841.html
- `sakaguchi-kyou-no-kanso.txt`: 今日の感想 by 坂口安吾 — https://www.aozora.gr.jp/cards/001095/card45737.html
- `kishida-haha-no-hanashi.txt`: 母の話 by 岸田國士 — https://www.aozora.gr.jp/cards/000338/card46819.html

Terms: https://www.aozora.gr.jp/guide/kijyunn.html

## textlint-rule-preset-ai-words-ja (rule design reference)

The configurable morphological rules and the experimental short-topic comma
check were informed by [p1ass/textlint-rule-preset-ai-words-ja](https://github.com/p1ass/textlint-rule-preset-ai-words-ja)
v1.2.0, commit `4de09b3467c48519595e941cf460ed4820a7be75`. Suiko implements
its own Sudachi matching and validation; it does not bundle the upstream word
list or execute the textlint package at runtime. The upstream license follows.

```text
MIT License

Copyright (c) 2026 p1ass

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## nekoruri-writing-style (test examples)

`tests/morphological_conditions.rs` uses two example sentences from the `oks`
of the `l1-verbose-can` and `l2-claim-preview` rules in
[nekoruri/nekoruri-writing-style](https://github.com/nekoruri/nekoruri-writing-style)
v0.2.0, commit `7f3d908`, `skills/nekoruri-writing-style/scripts/rules.json`.
The `work_trace` rule follows the classification of draft work traces in
`references/layer2-readability.md` (chat replies, restated prompt conditions,
undefined working labels, and draft memos), and the `hits` and `oks` examples
of `[[word_rules]]` follow the idea of its `self-test` command. Suiko writes
its own conditions and examples and does not bundle the upstream rule file. The upstream license follows.

```text
MIT License

Copyright (c) 2026 NAKAYAMA Masahiro <aki@nekoruri.jp>

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
