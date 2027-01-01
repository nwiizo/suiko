//! 文書の種類（`--doc-type`）による出し分け。nanaism/yomiyasu（MIT）の、種類ごとに外す規則・
//! 種類を限って当てる規則・種類によって出さない規則の考え方を、Suikoの規則名へ対応させた
//! （コードは写していない）。種類を指定しないときは呼ばず、これまでの出力を変えない。
//!
//! 外す規則は検出したあとで除き、規則ごとの件数を`skipped_by_doc_type`に残す。種類を限って
//! 当てる規則と、種類によって出さない規則は、外した件数に数えない。

use std::collections::BTreeMap;

use super::{Finding, LintReport, hollow, is_experimental_rule, slide_comma, work_traces};

/// 文書の種類の値、名前、`--genre`を省いたときに使う閾値のジャンル。
pub const DOC_TYPES: &[(&str, &str, &str)] = &[
    ("pr", "PR説明", "business"),
    ("article", "技術記事", "tech"),
    ("incident", "障害報告", "business"),
    ("proposal", "提案書", "business"),
    ("minutes", "議事録", "business"),
    ("manual", "マニュアル", "tech"),
    ("slides", "スライド", "tech"),
    ("essay", "エッセイ・小説", "essay"),
    ("formal", "公用文・規程・契約書・仕様書", "business"),
    ("promo", "紹介記事・宣伝文", "essay"),
    ("mail", "メール・チャット", "business"),
    ("paper", "論文・研究レポート", "tech"),
    ("script", "台詞・脚本", "essay"),
];

fn entry(doc_type: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    DOC_TYPES.iter().find(|(name, ..)| *name == doc_type)
}

pub fn doc_type_label(doc_type: &str) -> Option<&'static str> {
    entry(doc_type).map(|(_, label, _)| *label)
}

pub fn doc_type_genre(doc_type: &str) -> Option<&'static str> {
    entry(doc_type).map(|(.., genre)| *genre)
}

const EMOJI_RULES: [&str; 3] = ["heading_emoji", "bullet_emoji", "high_emoji_symbol_density"];

/// その種類で普通の書き方を指摘してしまう規則。yomiyasuの規則名からの対応はdocs/rule-families.md。
fn skipped_rules(doc_type: &str) -> Vec<&'static str> {
    match doc_type {
        "pr" | "incident" | "manual" => vec!["high_bullet_ratio"],
        "minutes" => vec![
            "bullet_bold_label",
            "high_bullet_ratio",
            "repeated_sentence_ending",
        ],
        "slides" => vec![
            "bare_verb_chain",
            "boilerplate_heading",
            "bullet_bold_label",
            "cleft_list_ending",
            "high_bullet_ratio",
        ],
        "essay" => vec!["bare_verb_chain", "metaphor_label"],
        "promo" => [
            &[
                "bare_verb_chain",
                "evaluation_fragment_run",
                "metaphor_label",
            ][..],
            &EMOJI_RULES,
        ]
        .concat(),
        // 返信・結びの決まり文句は、メールでは相手への挨拶として普通の形（`mail_reply_phrase`）。
        "mail" => [
            &EMOJI_RULES[..],
            &["boilerplate_closing", "forbidden_phrase", "work_trace"],
        ]
        .concat(),
        "script" => vec![
            "bare_verb_chain",
            "evaluation_fragment_run",
            "metaphor_label",
            "repeated_sentence_ending",
            "work_trace",
        ],
        _ => Vec::new(),
    }
}

/// mailで外すのは規則全体ではなく、返信・結びの決まり文句だけ。
/// `boilerplate_closing`の3つの型（いかがでしたでしょうか・ぜひ〜してください・参考になれば幸いです）と、
/// `forbidden_phrase`の「ご質問ありがとうございます」。
fn mail_reply_phrase(finding: &Finding, raw_lines: &[&str]) -> bool {
    match finding.category.as_str() {
        "boilerplate_closing" => true,
        "forbidden_phrase" => finding.span.is_some_and(|span| {
            raw_lines
                .get(span.start_line - 1)
                .and_then(|line| line.get(span.start_byte..span.end_byte))
                == Some("ご質問ありがとうございます")
        }),
        _ => false,
    }
}

/// 種類によって出さない規則と、種類を限って当てる規則。
fn reported(category: &str, doc_type: &str) -> bool {
    match category {
        // 宣伝文と台詞では、短い主題・主語・目的語のあとの間の読点を普通の書き方として出さない。
        "short_topic_comma" | "short_subject_comma" => !matches!(doc_type, "promo" | "script"),
        // 読み物では目的語の「を、」も拾わない。
        "short_object_comma" => !matches!(doc_type, "promo" | "script" | "essay"),
        // 体言止めで書く種類（スライド・議事録・宣伝文・台詞）。
        "te_nominal_stop" => !matches!(doc_type, "slides" | "minutes" | "promo" | "script"),
        "dialogue_period" => doc_type == "script",
        "essay_report_density" => doc_type == "essay",
        "slide_comma" => doc_type == "slides",
        _ => true,
    }
}

/// 文書の種類に合わせて指摘を足し引きし、件数と内訳を数え直す。`raw`は`analyze`に渡した本文。
pub fn apply_doc_type(report: &mut LintReport, raw: &str, doc_type: &str) {
    let (prepared, _) = crate::text::prepare_lint_text(raw);
    let raw_lines = prepared.split('\n').collect::<Vec<_>>();
    // 種類を限って当てる規則は、ジャンルによらずその種類のときだけ検出し直す。
    let mut added = match doc_type {
        "script" | "essay" => hollow::essay_findings(&prepared),
        "slides" => slide_comma::findings(&prepared, &report.findings),
        _ => Vec::new(),
    };
    if !report.stats.experimental {
        added.retain(|finding| !is_experimental_rule(&finding.category));
    }
    let findings = std::mem::take(&mut report.findings);
    let mut kept = findings
        .into_iter()
        .filter(|finding| {
            !matches!(
                finding.category.as_str(),
                "dialogue_period" | "essay_report_density"
            )
        })
        .chain(added)
        .filter(|finding| reported(&finding.category, doc_type))
        .collect::<Vec<_>>();
    // 宣伝文では、キャッチコピーの型が1回だけなら意図した形として出さない。
    if doc_type == "promo"
        && kept
            .iter()
            .filter(|finding| finding.category == "copy_comma_noun")
            .count()
            < 2
    {
        kept.retain(|finding| finding.category != "copy_comma_noun");
    }
    let partial = doc_type == "mail";
    let rules = skipped_rules(doc_type);
    let mut skipped = rules
        .iter()
        .map(|rule| ((*rule).to_owned(), 0))
        .collect::<BTreeMap<_, _>>();
    kept.retain(|finding| {
        // 作業の痕跡のうち、メールと台詞で外すのは相手への返事だけで、下書きのメモは残す。
        let skip = rules.contains(&finding.category.as_str())
            && if finding.category == "work_trace" {
                work_traces::is_reply(finding)
            } else {
                !partial
                    || EMOJI_RULES.contains(&finding.category.as_str())
                    || mail_reply_phrase(finding, &raw_lines)
            };
        if skip {
            *skipped.entry(finding.category.clone()).or_default() += 1;
        }
        !skip
    });
    kept.sort_by_key(|finding| finding.line);
    let mut by_category = BTreeMap::new();
    for finding in &kept {
        *by_category.entry(finding.category.clone()).or_default() += 1;
    }
    report.stats.total_findings = kept.len();
    report.stats.by_category = by_category;
    report.stats.doc_type = Some(doc_type.to_owned());
    report.stats.skipped_by_doc_type = Some(skipped);
    report.findings = kept;
}
