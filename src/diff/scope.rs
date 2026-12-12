//! 適用範囲を決める語の変化: 全部を表す語と期限の語の消失、境目の言い方（含む・含まない）の入れ替わり。
//! nanaism/yomiyasu（MIT）のdiffが3.2.0で足した`quantifier`・`deadline`・`boundary`の考え方を実装した。

use std::sync::LazyLock;

use regex::Regex;

use super::units::Unit;
use super::{DiffFinding, DocumentValues, block_text, finding};
use crate::morphology::Morpheme;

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

/// 境目の言い方の数。`koeru_*`は「超える」の数（同じ動詞の形を変えただけの組を見分ける）。
#[derive(Default)]
struct Boundaries {
    strict: usize,
    inclusive: usize,
    koeru_strict: usize,
    koeru_inclusive: usize,
}

fn is_negative(token: &Morpheme) -> bool {
    match token.pos(0) {
        "助動詞" => matches!(token.dictionary_form(), "ない" | "ぬ" | "ず"),
        "形容詞" => matches!(token.dictionary_form(), "ない" | "無い"),
        _ => false,
    }
}

/// 動詞のあとの述語の続き（超えない、超えてはいけない、超えることはございません）の打ち消しの数。
/// 読点・句点か内容語で止める。「こと」「わけ」は続きとして読む。
fn negations_after(tokens: &[Morpheme]) -> usize {
    tokens
        .iter()
        .take_while(|token| match token.pos(0) {
            "助動詞" | "形容詞" => true,
            "助詞" => token.surface != "を",
            "動詞" => {
                token.pos(1) == "非自立可能"
                    || matches!(
                        token.dictionary_form(),
                        "ある" | "得る" | "ござる" | "いける" | "なる"
                    )
            }
            "名詞" => matches!(token.surface.as_str(), "こと" | "事" | "わけ" | "訳"),
            _ => false,
        })
        .filter(|token| is_negative(token))
        .count()
}

/// 境目の語に「に」「と」「で」が続き、すぐあとの述語に打ち消しがある形（未満にならないよう、
/// 以上でないと、未満に低下しない）。含む・含まないが言い方の中で裏返るので比べない。
fn negated_after_particle(tokens: &[Morpheme]) -> bool {
    tokens.first().is_some_and(|token| {
        matches!(token.surface.as_str(), "に" | "と" | "で")
            && matches!(token.pos(0), "助詞" | "助動詞")
    }) && tokens[1..]
        .iter()
        .take(4)
        .take_while(|token| token.pos(0) != "補助記号")
        .any(is_negative)
}

fn boundaries(units: &[&Unit]) -> Boundaries {
    let mut found = Boundaries::default();
    for unit in units {
        let tokens = &unit.tokens;
        for (index, token) in tokens.iter().enumerate() {
            let previous = index.checked_sub(1).map(|index| &tokens[index]);
            let rest = &tokens[index + 1..];
            // 期待・予想との比較（期待を超える → 期待以上）は境目ではない。
            let compared = |offset: usize| {
                index
                    .checked_sub(offset)
                    .map(|index| tokens[index].surface.as_str())
                    .is_some_and(|word| {
                        matches!(word, "期待" | "想像" | "予想" | "予測" | "想定" | "予定")
                    })
            };
            match token.dictionary_form() {
                "以上" | "以下" | "未満" if token.pos(0) == "名詞" => {
                    // 「以上の理由で」「以下のとおり」のように、量や名詞のあとでないものは数えない。
                    let after_quantity = previous
                        .is_some_and(|previous| matches!(previous.pos(0), "名詞" | "接尾辞"));
                    if !after_quantity || compared(1) || negated_after_particle(rest) {
                        continue;
                    }
                    if token.surface == "未満" {
                        found.strict += 1;
                    } else {
                        found.inclusive += 1;
                    }
                }
                // 「100件超」の数のあとの「超」。「超高速」の接頭の「超」は数えない。
                "超" if token.pos(0) == "接尾辞"
                    && previous.is_some_and(|previous| {
                        previous.pos(1) == "数詞" || previous.pos(2).starts_with("助数詞")
                    }) =>
                {
                    found.strict += 1;
                }
                "超える" | "越える" | "上回る" | "下回る" | "達する" if token.pos(0) == "動詞" =>
                {
                    if compared(2) {
                        continue;
                    }
                    let negated = negations_after(rest) % 2 == 1;
                    // 打ち消しと禁止の「超えない」「上回らない」は、その値を含む側に数える。
                    let strict = if token.dictionary_form() == "達する" {
                        negated
                    } else {
                        !negated
                    };
                    let koeru = matches!(token.dictionary_form(), "超える" | "越える");
                    match (strict, koeru) {
                        (true, true) => found.koeru_strict += 1,
                        (false, true) => found.koeru_inclusive += 1,
                        (true, false) => found.strict += 1,
                        (false, false) => found.inclusive += 1,
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// 境目の言い方が、含まない側（超える・未満・超）と含む側（以上・以下・達する）のあいだで入れ替わった箇所。
/// 「2秒を超えたら → 2秒以上なら」「18歳未満 → 18歳以下」「上限に達したら → 上限を超えたら」。
/// 前後に同じ数の「超える」があれば、動詞の形を変えただけ（超えられません → 超えるとエラー）とみなす。
pub(super) fn boundary_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let (old, new) = (boundaries(before), boundaries(after));
    let koeru = |found: &Boundaries| found.koeru_strict + found.koeru_inclusive;
    let same_verb = koeru(&old) > 0 && koeru(&old) == koeru(&new);
    let counts = |found: &Boundaries| {
        if same_verb {
            (found.strict, found.inclusive)
        } else {
            (
                found.strict + found.koeru_strict,
                found.inclusive + found.koeru_inclusive,
            )
        }
    };
    let ((old_strict, old_inclusive), (new_strict, new_inclusive)) = (counts(&old), counts(&new));
    let direction = if new_strict < old_strict && new_inclusive > old_inclusive {
        "境目の値を含まない言い方（超える・未満）が、含む言い方（以上・以下・達する）になりました"
    } else if new_strict > old_strict && new_inclusive < old_inclusive {
        "境目の値を含む言い方（以上・以下・達する）が、含まない言い方（超える・未満）になりました"
    } else {
        return;
    };
    findings.push(finding(
        "boundary_changed",
        "warn",
        before,
        after,
        format!(
            "{direction}。境目ちょうどの値が範囲に入るかどうかが原文と同じか確認してください。"
        ),
    ));
}
