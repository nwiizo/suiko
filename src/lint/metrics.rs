//! 文書統計（リズム、n-gram、語彙多様性、具体性、段落、読者観測値）。文末の観測は`sentence_endings`。

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::{Value, json};

use crate::Error;
use crate::morphology::{Morpheme, Morphology};
use crate::text::{numbered_lines, sentences};

use super::Finding;
use super::morph::{CONTENT_POS, TokenizedSentence, mora_length, significant_tokens};

const ABSTRACT_NOUNS: &[&str] = &[
    "側面",
    "観点",
    "重要性",
    "可能性",
    "あり方",
    "存在",
    "意味",
    "本質",
    "価値",
    "意義",
    "課題",
    "問題",
    "要素",
    "要因",
    "背景",
    "傾向",
    "姿勢",
    "視点",
    "概念",
    "特徴",
    "性質",
    "状況",
    "状態",
    "変化",
];

const EXAMPLE_MARKERS: &[&str] = &[
    "たとえば",
    "例えば",
    "実際に",
    "実際には",
    "具体的には",
    "具体例として",
    "一例として",
    "先日",
    "昨日",
    "現に",
    "実例として",
];

const PARAGRAPH_CONJUNCTIONS: &[&str] = &[
    "しかし",
    "また",
    "そして",
    "そのため",
    "さらに",
    "つまり",
    "一方",
    "一方で",
    "このように",
    "なぜなら",
    "したがって",
    "ただし",
];

pub(super) fn mean_and_stdev(values: &[f64]) -> Option<(f64, f64)> {
    if values.is_empty() {
        return None;
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / values.len() as f64;
    Some((mean, variance.sqrt()))
}

/// 文の長さのリズム（burstiness、隣り合う文の長さの相関）。文末の観測値と指摘は
/// `sentence_endings::analysis`の結果を受け取り、同じ統計の中にまとめる。
pub(super) fn rhythm_analysis(
    tokenized: &[TokenizedSentence],
    ending_findings: Vec<Finding>,
    ending_stats: Value,
) -> (Vec<Finding>, Value) {
    let mut findings = ending_findings;
    if tokenized.len() < 6 {
        return (findings, json!({"sentence_endings": ending_stats}));
    }
    let lengths = tokenized
        .iter()
        .map(|sentence| mora_length(&sentence.tokens) as f64)
        .collect::<Vec<_>>();
    let (mean, stdev) = mean_and_stdev(&lengths).expect("non-empty lengths");
    let burstiness = if stdev + mean == 0.0 {
        0.0
    } else {
        (stdev - mean) / (stdev + mean)
    };
    let xs = &lengths[..lengths.len() - 1];
    let ys = &lengths[1..];
    let autocorrelation = if xs.len() >= 4 {
        let (x_mean, x_stdev) = mean_and_stdev(xs).expect("non-empty x series");
        let (y_mean, y_stdev) = mean_and_stdev(ys).expect("non-empty y series");
        if x_stdev > 0.0 && y_stdev > 0.0 {
            let covariance = xs
                .iter()
                .zip(ys)
                .map(|(x, y)| (x - x_mean) * (y - y_mean))
                .sum::<f64>()
                / xs.len() as f64;
            Some(covariance / (x_stdev * y_stdev))
        } else {
            None
        }
    } else {
        None
    };
    if burstiness < -0.24 {
        findings.push(Finding::new(
            tokenized[0].line,
            "low_burstiness",
            format!(
                "burstiness={burstiness:.3} (モーラ近似長 平均={mean:.1}, 標準偏差={stdev:.1})"
            ),
            "warn",
            "burstiness が閾値(-0.24)未満。文の長短のメリハリが乏しく機械的なリズムの疑い",
        ));
    }
    if autocorrelation.is_some_and(|value| value > 0.6) {
        findings.push(Finding::new(
            tokenized[0].line,
            "high_length_autocorrelation",
            format!("lag-1 自己相関={:.3}", autocorrelation.unwrap_or_default()),
            "info",
            "隣接する文の長さが強く相関（閾値0.6超）。文長パターンが単調に繰り返されている疑い",
        ));
    }
    (
        findings,
        json!({
            "mora_mean": mean,
            "mora_stdev": stdev,
            "burstiness": burstiness,
            "length_autocorrelation_lag1": autocorrelation,
            "sentence_endings": ending_stats,
        }),
    )
}

pub(super) fn ngram_analysis(
    tokenized: &[TokenizedSentence],
    raw_lines: &[&str],
    genre: Option<&str>,
    repeated_sentence_lead: Option<usize>,
) -> (Vec<Finding>, Value) {
    let lead_threshold = repeated_sentence_lead.unwrap_or(match genre {
        Some("essay") => 5,
        Some("tech" | "business") => 7,
        _ => 6,
    });
    let mut findings = Vec::new();
    let leads = tokenized
        .iter()
        .filter_map(|sentence| {
            let tokens = significant_tokens(&sentence.tokens);
            if tokens.len() < 2 {
                return None;
            }
            // URLだけの行は文ではない。「https」「:」を、項目名とコロンの定型として数えない。
            if matches!(tokens[0].surface.as_str(), "http" | "https") && tokens[1].surface == ":" {
                return None;
            }
            let lead = format!("{}{}", tokens[0].surface, tokens[1].surface);
            // 「確認待ちが」のような名詞主題の反復は本文の題材そのもので、
            // 「ただ、」「ここで」のような接続詞・副詞・指示語の反復とは読み直す
            // 価値が違う。「今回は」のような副詞可能の名詞は後者に含める。
            // 数詞で始まる行（「9.9%」「2020年」）は、図表から残った数値や年次の列で、
            // 書き出しの癖ではない。名詞主題と同じく報告しない。
            let noun_topic = (tokens[0].pos(0) == "名詞"
                && (matches!(tokens[0].pos(1), "普通名詞" | "固有名詞")
                    && tokens[0].pos(2) != "副詞可能"
                    || tokens[0].pos(1) == "数詞"))
                || (tokens[0]
                    .surface
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic())
                    && tokens[0]
                        .surface
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')));
            Some((sentence, lead, noun_topic))
        })
        .collect::<Vec<_>>();
    let mut lead_counts = BTreeMap::<String, usize>::new();
    for (_, lead, _) in &leads {
        *lead_counts.entry(lead.clone()).or_default() += 1;
    }
    // 同じ反復キーは文書単位で1件に集約し、全対象行はrelated_linesで示す。
    let mut reported = BTreeSet::new();
    for (sentence, lead, noun_topic) in &leads {
        let count = lead_counts[lead];
        if count < lead_threshold || !reported.insert(lead.clone()) {
            continue;
        }
        let occurrences = leads
            .iter()
            .filter(|(_, candidate, _)| candidate == lead)
            .collect::<Vec<_>>();
        let lines = occurrences
            .iter()
            .map(|(sentence, _, _)| sentence.line)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let related = lines
            .iter()
            .map(|line| format!("L{line}"))
            .collect::<Vec<_>>()
            .join(", ");
        // 文頭3有意トークン内のコロン、またはQ./A.のような短いマーカー+区切りが
        // 過半数なら、用語集やFAQのような定型フィールドのラベルとみなす。
        let label_like = occurrences
            .iter()
            .filter(|(sentence, _, _)| {
                let tokens = significant_tokens(&sentence.tokens);
                let colon_in_head = tokens
                    .iter()
                    .take(3)
                    .any(|token| matches!(token.surface.as_str(), "：" | ":"));
                let short_marker = tokens.len() >= 2
                    && tokens[0].surface.chars().count() <= 2
                    && tokens[0]
                        .surface
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric())
                    && matches!(tokens[1].surface.as_str(), "." | "．" | ")" | "）");
                colon_in_head || short_marker
            })
            .count()
            * 2
            >= count;
        // 名詞主題の反復は報告しない。定型フィールドのラベルは名詞でも構造として示す。
        if *noun_topic && !label_like {
            continue;
        }
        let qualifier = if label_like {
            "ラベル+コロンの定型フィールドとみられ、意図的な構造なら言い換えの対象にしない"
        } else {
            "人間の意図的な反復技法との区別がつかないため参考情報として提示"
        };
        let example = sentence.raw_text.chars().take(20).collect::<String>();
        let mut finding = Finding::new(
            sentence.line,
            "repeated_sentence_lead",
            lead.clone(),
            "info",
            format!(
                "文頭2形態素「{lead}」が{count}回反復（閾値{lead_threshold}回以上）。文書単位の集約finding。{qualifier}。初出の文頭: 「{example}」。対応箇所: {related}"
            ),
        );
        let lead_tokens = significant_tokens(&sentence.tokens);
        if lead_tokens.len() >= 2 {
            finding.span = sentence.span(
                raw_lines,
                lead_tokens[0].byte_start,
                lead_tokens[1].byte_end,
            );
        }
        finding.related_lines = Some(lines);
        findings.push(finding);
    }

    let pos_ngrams = tokenized
        .iter()
        .filter_map(|sentence| {
            let tokens = significant_tokens(&sentence.tokens);
            if tokens.len() < 4 {
                return None;
            }
            Some((
                sentence,
                tokens[..4]
                    .iter()
                    .map(|token| token.pos(0).to_owned())
                    .collect::<Vec<_>>(),
            ))
        })
        .collect::<Vec<_>>();
    let mut ordered_counts = Vec::<(Vec<String>, usize)>::new();
    for (_, sequence) in &pos_ngrams {
        if let Some((_, count)) = ordered_counts
            .iter_mut()
            .find(|(candidate, _)| candidate == sequence)
        {
            *count += 1;
        } else {
            ordered_counts.push((sequence.clone(), 1));
        }
    }
    let top = ordered_counts
        .iter()
        .max_by_key(|(_, count)| *count)
        .cloned();
    let mut top_text: Option<String> = None;
    let mut top_ratio: Option<f64> = None;
    if pos_ngrams.len() >= 6
        && let Some((top_sequence, top_count)) = top
    {
        let ratio = top_count as f64 / pos_ngrams.len() as f64;
        top_text = Some(top_sequence.join("/"));
        top_ratio = Some(ratio);
        if ratio >= 0.4 {
            let lines = pos_ngrams
                .iter()
                .filter(|(_, sequence)| sequence == &top_sequence)
                .map(|(sentence, _)| sentence.line)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let related = lines
                .iter()
                .map(|line| format!("L{line}"))
                .collect::<Vec<_>>()
                .join(", ");
            for (sentence, sequence) in &pos_ngrams {
                if sequence != &top_sequence {
                    continue;
                }
                let mut finding = Finding::new(
                    sentence.line,
                    "repeated_syntax_template",
                    sentence.raw_text.chars().take(20).collect::<String>(),
                    "info",
                    format!(
                        "文頭品詞4-gram「{}」が全文の{:.1}%で一致（閾値40%以上）。構文テンプレートの使い回しの疑い。対応箇所: {related}",
                        top_sequence.join("/"),
                        ratio * 100.0
                    ),
                );
                let template_tokens = significant_tokens(&sentence.tokens);
                if template_tokens.len() >= 4 {
                    finding.span = sentence.span(
                        raw_lines,
                        template_tokens[0].byte_start,
                        template_tokens[3].byte_end,
                    );
                }
                finding.related_lines = Some(lines.clone());
                findings.push(finding);
            }
        }
    }
    (
        findings,
        json!({"lead_pos_4gram_top": top_text, "lead_pos_4gram_ratio": top_ratio}),
    )
}

fn mtld(tokens: &[String], threshold: f64) -> Option<f64> {
    if tokens.len() < 20 {
        return None;
    }
    fn direction(tokens: impl Iterator<Item = String>, length: usize, threshold: f64) -> f64 {
        let mut factor_count = 0.0;
        let mut types = BTreeSet::new();
        let mut token_count = 0;
        for token in tokens {
            types.insert(token);
            token_count += 1;
            if types.len() as f64 / token_count as f64 <= threshold {
                factor_count += 1.0;
                types.clear();
                token_count = 0;
            }
        }
        if token_count > 0 {
            let ttr = types.len() as f64 / token_count as f64;
            if ttr < 1.0 {
                factor_count += ((1.0 - ttr) / (1.0 - threshold)).min(1.0);
            }
        }
        if factor_count > 0.0 {
            length as f64 / factor_count
        } else {
            length as f64
        }
    }
    let forward = direction(tokens.iter().cloned(), tokens.len(), threshold);
    let backward = direction(tokens.iter().rev().cloned(), tokens.len(), threshold);
    Some((forward + backward) / 2.0)
}

pub(super) fn lexical_diversity_analysis(
    tokenized: &[TokenizedSentence],
    ttr_threshold: f64,
    mtld_threshold: f64,
) -> (Vec<Finding>, Value) {
    let content = tokenized
        .iter()
        .flat_map(|sentence| sentence.tokens.iter())
        .filter(|token| CONTENT_POS.contains(&token.pos(0)))
        .map(|token| token.dictionary_form().to_owned())
        .collect::<Vec<_>>();
    let doc_chars = tokenized
        .iter()
        .map(|sentence| sentence.raw_text.chars().count())
        .sum::<usize>();
    if doc_chars < 4000 {
        return (
            Vec::new(),
            json!({
                "ttr": Value::Null,
                "mtld": Value::Null,
                "content_token_count": content.len(),
                "doc_char_count": doc_chars,
                "skipped_too_short": true,
            }),
        );
    }
    let unique = content.iter().collect::<BTreeSet<_>>().len();
    let ttr = if content.is_empty() {
        None
    } else {
        Some(unique as f64 / content.len() as f64)
    };
    let mtld_value = mtld(&content, 0.72);
    let mut findings = Vec::new();
    if ttr.is_some_and(|value| value < ttr_threshold) {
        findings.push(Finding::new(
            tokenized.first().map_or(1, |sentence| sentence.line),
            "low_lexical_diversity_ttr",
            format!(
                "TTR={:.3} (内容語 {} 語中 {unique} 種類)",
                ttr.unwrap_or_default(),
                content.len()
            ),
            "info",
            format!(
                "TTR(Type-Token Ratio)が閾値{ttr_threshold:.2}未満。同じ語彙の使い回しが多い疑い"
            ),
        ));
    }
    if mtld_value.is_some_and(|value| value < mtld_threshold) {
        findings.push(Finding::new(
            tokenized.first().map_or(1, |sentence| sentence.line),
            "low_lexical_diversity_mtld",
            format!("MTLD={:.1}", mtld_value.unwrap_or_default()),
            "info",
            format!("MTLD が閾値{mtld_threshold:.1}未満。文章長で正規化した語彙多様性が低い疑い"),
        ));
    }
    (
        findings,
        json!({
            "ttr": ttr,
            "mtld": mtld_value,
            "content_token_count": content.len(),
            "doc_char_count": doc_chars,
            "skipped_too_short": false,
        }),
    )
}

pub(super) fn paragraphs(text: &str) -> Vec<Vec<(usize, &str)>> {
    let mut output = Vec::new();
    let mut current = Vec::new();
    for (line_no, line) in numbered_lines(text) {
        if line.trim().is_empty() {
            if !current.is_empty() {
                output.push(std::mem::take(&mut current));
            }
        } else {
            current.push((line_no, line));
        }
    }
    if !current.is_empty() {
        output.push(current);
    }
    output
}

pub(super) fn low_specificity_analysis(
    masked: &str,
    raw: &str,
    morphology: &Morphology,
    score_threshold: f64,
) -> Result<(Vec<Finding>, Value), Error> {
    let raw_lines = raw.split('\n').collect::<Vec<_>>();
    let numeric = Regex::new(
        r"[0-9０-９]+(年代|年間|世紀|年|月|日|時間|時|分|秒|人|円|%|％|kg|km|cm|mm|g|m|回|件|個|つ|割|倍|台|社|名|冊|本|杯|軒)?",
    )
    .expect("valid numeric quantity regex");
    let mut findings = Vec::new();
    let mut evaluated = 0;
    let mut fired = 0;
    let mut observations = Vec::new();
    for paragraph in paragraphs(masked) {
        let first_line = paragraph[0].0;
        let text = paragraph
            .iter()
            .map(|(_, line)| *line)
            .collect::<Vec<_>>()
            .join("\n");
        if text.chars().count() < 80 {
            continue;
        }
        let mut tokens = Vec::new();
        for (_, line) in &paragraph {
            tokens.extend(morphology.tokenize(line)?);
        }
        let content = tokens
            .iter()
            .filter(|token| CONTENT_POS.contains(&token.pos(0)))
            .collect::<Vec<_>>();
        if content.len() < 15 {
            continue;
        }
        evaluated += 1;
        let proper = content
            .iter()
            .filter(|token| token.pos(0) == "名詞" && token.pos(1) == "固有名詞")
            .count();
        let abstract_count = content
            .iter()
            .filter(|token| {
                token.pos(0) == "名詞" && ABSTRACT_NOUNS.contains(&token.dictionary_form())
            })
            .count();
        let numeric_count = numeric.find_iter(&text).count();
        let has_example = EXAMPLE_MARKERS.iter().any(|marker| text.contains(marker));
        let count = content.len() as f64;
        let proper_density = proper as f64 / count;
        let numeric_density = numeric_count as f64 / count;
        let abstract_ratio = abstract_count as f64 / count;
        let score = proper_density + numeric_density + if has_example { 0.1 } else { 0.0 }
            - abstract_ratio * 1.5;
        let distance = score - score_threshold;
        let near_threshold = distance.abs() <= 0.01;
        observations.push(
            json!({"line": first_line, "score": score, "threshold": score_threshold,
            "distance": distance, "near_threshold": near_threshold}),
        );
        if score < score_threshold {
            fired += 1;
            let excerpt = raw_lines
                .get(first_line - 1)
                .copied()
                .unwrap_or(paragraph[0].1)
                .trim()
                .chars()
                .take(40)
                .collect::<String>();
            findings.push(Finding::new(
                first_line,
                "low_specificity",
                excerpt,
                "info",
                format!(
                    "段落の具体性スコア={score:.3}（閾値{score_threshold:.3}、差{distance:+.3}）。固有名詞密度={proper_density:.3}, 数値密度={numeric_density:.3}, 抽象名詞率={abstract_ratio:.3}, 例示マーカー={}。{}",
                    if has_example { "あり" } else { "なし" },
                    if near_threshold {
                        "境界付近の値です。縮約などで語数が変わるだけでも判定が変わるため、この値だけで素材不足と判断せず、前後の内容を読み比べてください。"
                    } else {
                        "固有名詞・数値・実例が少ない段落です。必要な説明が欠けている場合に限り、原文や資料から情報を補えるか確認してください。"
                    }
                ),
            ));
        }
    }
    Ok((
        findings,
        json!({"paragraphs_evaluated": evaluated, "paragraphs_fired": fired, "paragraphs": observations}),
    ))
}

pub(super) struct ParagraphAnalysis {
    pub(super) findings: Vec<Finding>,
    pub(super) total: usize,
    pub(super) conjunction_count: usize,
    pub(super) conjunction_ratio: f64,
    pub(super) sentence_counts: Vec<usize>,
    pub(super) sentence_count_cv: Option<f64>,
}

pub(super) fn analyze_paragraphs(masked: &str, raw: &str) -> ParagraphAnalysis {
    let raw_lines = raw.split('\n').collect::<Vec<_>>();
    let groups = paragraphs(masked);
    let total = groups.len();
    let sentence_counts = groups
        .iter()
        .map(|group| {
            let text = group
                .iter()
                .map(|(_, line)| *line)
                .collect::<Vec<_>>()
                .join("\n");
            sentences(&text).len()
        })
        .collect::<Vec<_>>();
    let conjunctions = groups
        .iter()
        .filter_map(|group| {
            let (line_no, line) = group[0];
            let trimmed = line.trim();
            PARAGRAPH_CONJUNCTIONS
                .iter()
                .find(|conjunction| trimmed.starts_with(**conjunction))
                .map(|conjunction| (line_no, *conjunction))
        })
        .collect::<Vec<_>>();
    let conjunction_ratio = if total == 0 {
        0.0
    } else {
        conjunctions.len() as f64 / total as f64
    };
    let mut findings = Vec::new();
    if total >= 3 && conjunction_ratio >= 0.3 {
        let lines = conjunctions
            .iter()
            .map(|(line, _)| *line)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let related = lines
            .iter()
            .map(|line| format!("L{line}"))
            .collect::<Vec<_>>()
            .join(", ");
        for (line, conjunction) in &conjunctions {
            let excerpt = raw_lines
                .get(line - 1)
                .copied()
                .unwrap_or_default()
                .chars()
                .take(40)
                .collect::<String>();
            let mut finding = Finding::new(
                *line,
                "paragraph_lead_conjunction",
                excerpt,
                "info",
                format!(
                    "段落頭が接続詞「{conjunction}」で始まる（文書全体の段落頭接続詞率={:.1}%、閾値30%以上で警告）。対応箇所: {related}",
                    conjunction_ratio * 100.0
                ),
            );
            finding.related_lines = Some(lines.clone());
            findings.push(finding);
        }
    }
    let sentence_count_cv = if sentence_counts.len() >= 4 {
        let values = sentence_counts
            .iter()
            .map(|count| *count as f64)
            .collect::<Vec<_>>();
        mean_and_stdev(&values).map(|(mean, stdev)| if mean == 0.0 { 0.0 } else { stdev / mean })
    } else {
        None
    };
    if sentence_count_cv.is_some_and(|cv| cv < 0.15) {
        findings.push(Finding::new(
            1,
            "uniform_paragraph_structure",
            format!(
                "段落数={}, 各段落の文数={sentence_counts:?}",
                sentence_counts.len()
            ),
            "info",
            format!(
                "段落あたり文数の変動係数={:.3}（閾値0.15未満）。どの段落もほぼ同じ文数=定型段落の疑い",
                sentence_count_cv.unwrap_or_default()
            ),
        ));
    }
    ParagraphAnalysis {
        findings,
        total,
        conjunction_count: conjunctions.len(),
        conjunction_ratio,
        sentence_counts,
        sentence_count_cv,
    }
}

/// 文頭が接続詞で始まる文の割合。日本語のAI生成文は文ごとに接続詞を
/// 置く傾向が報告されているため、まず観測値として出し、コーパスで
/// 人間/AIの分離力を確認してからfinding化を判断する。
pub(super) fn conjunction_observations(tokenized: &[TokenizedSentence]) -> Value {
    if tokenized.is_empty() {
        return json!({
            "sentence_lead_conjunction_count": 0,
            "sentence_lead_conjunction_ratio": Value::Null,
        });
    }
    let count = tokenized
        .iter()
        .filter(|sentence| {
            PARAGRAPH_CONJUNCTIONS
                .iter()
                .any(|conjunction| sentence.text.starts_with(conjunction))
        })
        .count();
    json!({
        "sentence_lead_conjunction_count": count,
        "sentence_lead_conjunction_ratio": count as f64 / tokenized.len() as f64,
    })
}

/// 読者別難易度スコアは校正データが揃うまで実装しない。判定に使える
/// 観測値（文長、品詞比率、文字種比率の近似）だけをmeasurementsへ出す。
/// 文字種は語種（漢語/和語/外来語）の辞書的判定ではなく表層の近似。
pub(super) fn readability_observations(tokenized: &[TokenizedSentence]) -> Value {
    let tokens = tokenized
        .iter()
        .flat_map(|sentence| sentence.tokens.iter())
        .filter(|token| !matches!(token.pos(0), "記号" | "補助記号" | "空白"))
        .collect::<Vec<_>>();
    if tokens.is_empty() || tokenized.is_empty() {
        return json!({"skipped_empty": true});
    }
    let total = tokens.len() as f64;
    let ratio_of = |predicate: &dyn Fn(&&&Morpheme) -> bool| {
        tokens.iter().filter(|token| predicate(token)).count() as f64 / total
    };
    let mean_sentence_chars = tokenized
        .iter()
        .map(|sentence| sentence.raw_text.chars().count())
        .sum::<usize>() as f64
        / tokenized.len() as f64;
    json!({
        "skipped_empty": false,
        "mean_sentence_chars": mean_sentence_chars,
        "verb_token_ratio": ratio_of(&|token| token.pos(0) == "動詞"),
        "particle_token_ratio": ratio_of(&|token| token.pos(0) == "助詞"),
        "script_kanji_token_ratio": ratio_of(&|token| script(&token.surface) == "kanji"),
        "script_hiragana_token_ratio": ratio_of(&|token| script(&token.surface) == "hiragana"),
        "script_katakana_token_ratio": ratio_of(&|token| script(&token.surface) == "katakana"),
        "script_ascii_token_ratio": ratio_of(&|token| script(&token.surface) == "ascii"),
    })
}

fn script(surface: &str) -> &'static str {
    let mut kanji = false;
    let mut hiragana = false;
    let mut katakana = false;
    let mut ascii = false;
    let mut other = false;
    for ch in surface.chars() {
        match ch {
            '一'..='\u{9FFF}' | '々' => kanji = true,
            'ぁ'..='ゖ' => hiragana = true,
            'ァ'..='ヶ' | 'ー' => katakana = true,
            _ if ch.is_ascii() => ascii = true,
            _ => other = true,
        }
    }
    match (kanji, hiragana, katakana, ascii, other) {
        (true, false, false, false, false) => "kanji",
        (false, true, false, false, false) => "hiragana",
        (false, false, true, false, false) => "katakana",
        (false, false, false, true, false) => "ascii",
        _ => "mixed_or_other",
    }
}
