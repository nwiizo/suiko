//! 適用範囲を決める語の消失: 全部を表す語と期限の語。
//! nanaism/yomiyasu（MIT）のdiffが3.2.0で足した`quantifier`と`deadline`の考え方を実装した。

use std::sync::LazyLock;

use regex::Regex;

use super::units::Unit;
use super::{DiffFinding, DocumentValues, block_text, finding};

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid scope regex")
}

// 全部を表す語の4つの集まり。同じ集まりの言い換え（全部→すべて）は消えたことにしない。
static QUANTIFIERS: LazyLock<[(&str, Regex); 4]> = LazyLock::new(|| {
    [
        ("すべて", regex(r"すべて|全て|全部|全件|全面")),
        ("全員", regex(r"全員")),
        ("一切", regex(r"一切(?:[^れ]|$)")),
        ("例外なく", regex(r"例外なく|もれなく|漏れなく")),
    ]
});

/// 全部を表す語が書き換えた文から消え、文書全体でも減った箇所。
/// 4つの集まりの語の合計が減っていない書き換え（漏れなく→すべて）と、
/// 「も」で項目を並べ直した書き換え（閲覧・更新のすべて→閲覧も更新も）は除く。
pub(super) fn quantifier_findings(
    before: &[&Unit],
    after: &[&Unit],
    document_values: &DocumentValues,
    findings: &mut Vec<DiffFinding>,
) {
    let (before_text, after_text) = (block_text(before), block_text(after));
    let count = |pattern: &Regex, text: &str| pattern.find_iter(text).count();
    let total = |text: &str| {
        QUANTIFIERS
            .iter()
            .map(|(_, pattern)| count(pattern, text))
            .sum::<usize>()
    };
    if total(&after_text) >= total(&before_text)
        || total(&document_values.text_after) >= total(&document_values.text_before)
        || after_text.matches('も').count() >= before_text.matches('も').count() + 2
    {
        return;
    }
    let lost = QUANTIFIERS
        .iter()
        .filter(|(_, pattern)| {
            count(pattern, &after_text) < count(pattern, &before_text)
                && count(pattern, &document_values.text_after)
                    < count(pattern, &document_values.text_before)
        })
        .map(|(label, _)| format!("「{label}」"))
        .collect::<Vec<_>>();
    if lost.is_empty() {
        return;
    }
    findings.push(finding(
        "quantifier_removed",
        "warn",
        before,
        after,
        format!(
            "全部を表す語（{}）が消えました。一部だけでよいと読める書き換えになっていないか、対象の範囲を確認してください。",
            lost.join("・")
        ),
    ));
}

// 期限の語。「までに」「以内」は「その時点より前ならいつでもよい」で、消すと「その時点ちょうど」と読める。
// 「参考までに」「これまでに」と、時の語のあとでない「以内」（5MB以内）、物の期限（有効期限）は数えない。
static DEADLINE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(参考|これ|今|いま)?までに(な)?|([日週月年間分秒])以内|より前に|(有効|賞味|消費|使用)?期限|必着",
    )
});
static DEADLINE_KEPT: LazyLock<Regex> =
    LazyLock::new(|| regex(r"まで|以内|期限|期日|締め?切|〆切|より前|以前|必着|前に"));

fn deadlines(text: &str) -> Vec<String> {
    DEADLINE
        .captures_iter(text)
        .filter(|captures| {
            let whole = &captures[0];
            if whole.ends_with("までに") || whole.ends_with("までにな") {
                captures.get(1).is_none() && captures.get(2).is_none()
            } else if whole.ends_with("期限") {
                captures.get(4).is_none()
            } else {
                true
            }
        })
        .map(|captures| captures[0].to_owned())
        .collect()
}

/// 期限の語（までに、以内、より前に、期限、必着）が消え、後の文に期限の言い方が残っていない箇所。
pub(super) fn deadline_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let (before_text, after_text) = (block_text(before), block_text(after));
    let lost = deadlines(&before_text);
    if lost.is_empty() || DEADLINE_KEPT.is_match(&after_text) {
        return;
    }
    findings.push(finding(
        "deadline_removed",
        "warn",
        before,
        after,
        format!(
            "期限の語（{}）が消えました。「その時点より前ならよい」が「その時点ちょうど」と読める書き換えになっていないか確認してください。",
            lost.iter()
                .map(|word| format!("「{word}」"))
                .collect::<Vec<_>>()
                .join("・")
        ),
    ));
}
