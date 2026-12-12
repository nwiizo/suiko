//! 文の形と記号の規則: 主語も目的語もない動詞の並び、キャッチコピーの型、行末のコロン、ダッシュ。
//! nanaism/yomiyasu（MIT）のlintの`bare_verb_chain`・`copy_comma_noun`・`trailing_colon`・
//! `dash_insertion`・`dash_list_ending`の考え方を実装した（コードは写していない）。
//! どれも人の文章にも普通にある形なので、見直しのきっかけとしてinfoで示す。

use std::sync::LazyLock;

use regex::Regex;

use super::Finding;
use super::morph::TokenizedSentence;
use super::patterns::spanned_line_finding;
use crate::morphology::Morpheme;
use crate::text::{Sentence, is_heading, is_list_item, numbered_lines};

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid shape regex")
}

const PLAIN_VERB_ENDINGS: &[char] = &['う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む', 'る'];

static LEADING_MARKER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:#{1,6}\s+|[-*+]\s+|[0-9]+[.)]\s+)"));
static WORD_PART: LazyLock<Regex> = LazyLock::new(|| regex(r"^[一-龯々ぁ-ゖァ-ヴー]+$"));
// 「一つ」「二つ」の数と、「楽しく」の形容詞は動詞ではない。
static NOT_VERB: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:^[一二三四五六七八九十百千0-9０-９いくひとふたみよ]+つ|しく)か?$"));

/// 行頭の見出し・箇条書きの印を外した文と、外した長さ。
fn body(text: &str) -> (&str, usize) {
    let marker = LEADING_MARKER.find(text).map_or(0, |found| found.end());
    (&text[marker..], marker)
}

fn has_quotation(text: &str) -> bool {
    text.contains(['「', '『', '“', '"'])
}

/// 助詞の「を」と、後ろに平仮名が続かない「は」「が」「に」（漢字やカタカナの語が続く）。
fn has_case_particle(text: &str) -> bool {
    let chars = text.chars().collect::<Vec<_>>();
    chars.iter().enumerate().any(|(index, ch)| {
        *ch == 'を'
            || (matches!(ch, 'は' | 'が' | 'に')
                && chars
                    .get(index + 1)
                    .is_none_or(|next| !matches!(next, 'ぁ'..='ゖ')))
    })
}

fn plain_verb(part: &str, allow_question: bool) -> bool {
    let part = if allow_question {
        part.strip_suffix('か').unwrap_or(part)
    } else {
        part
    };
    WORD_PART.is_match(part)
        && part.ends_with(PLAIN_VERB_ENDINGS)
        && !part.ends_with("ます")
        && !part.ends_with("です")
        && !NOT_VERB.is_match(part)
}

/// 「書く、消す、また書く。」のように、主語も目的語もない動詞を読点で3つ以上並べて止める文。
fn bare_verb_chain(text: &str) -> bool {
    if text.chars().count() > 30 || has_case_particle(text) {
        return false;
    }
    let parts = text.split('、').map(str::trim).collect::<Vec<_>>();
    let Some((last, rest)) = parts.split_last() else {
        return false;
    };
    parts.len() >= 3 && rest.iter().all(|part| plain_verb(part, true)) && plain_verb(last, false)
}

fn is_mark(token: &Morpheme) -> bool {
    matches!(token.pos(0), "補助記号" | "記号" | "空白")
}

/// 読点で区切った句のどれかが形容詞で終わるか（「軽く、薄く、強く。」の連用形の並び）。
/// 表記では「書く」と「軽く」を分けられないため、品詞で見る。問いの「か」は句の終わりに数えない。
fn has_adjective_part(tokens: &[Morpheme]) -> bool {
    tokens.split(|token| token.surface == "、").any(|part| {
        part.iter()
            .rev()
            .find(|token| !is_mark(token) && !(token.surface == "か" && token.pos(0) == "助詞"))
            .is_some_and(|token| token.pos(0) == "形容詞")
    })
}

// 「全部」「みんな」のように、述語の主語や対象を後ろへ回した倒置で読点のあとに来る語。
const INVERTED_WORDS: &[&str] = &[
    "全部",
    "ぜんぶ",
    "すべて",
    "全て",
    "全員",
    "みんな",
    "皆",
    "一切",
];

/// 読点のあとが倒置した主語や対象か（「終わった、何もかも。」「来なかった、誰も。」）。
/// 代名詞・助詞を含む語と、全部を表す語は、キャッチコピーの名詞ではない。末尾の「を」は名詞の側に残す。
fn inverted_tail(tokens: &[Morpheme]) -> bool {
    let Some(comma) = tokens.iter().rposition(|token| token.surface == "、") else {
        return false;
    };
    let mut tail = tokens[comma + 1..]
        .iter()
        .filter(|token| !is_mark(token))
        .collect::<Vec<_>>();
    if tail
        .last()
        .is_some_and(|token| token.surface == "を" && token.pos(0) == "助詞")
    {
        tail.pop();
    }
    let word = tail
        .iter()
        .map(|token| token.surface.as_str())
        .collect::<String>();
    tail.iter()
        .any(|token| matches!(token.pos(0), "代名詞" | "助詞"))
        || INVERTED_WORDS.contains(&word.as_str())
}

static COPY_COMMA_NOUN: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|、)([^、]+?[ないたの])、([一-龯々〆ヵヶぁ-ゖァ-ヴーA-Za-z0-9０-９Ａ-Ｚａ-ｚ]{1,7})$",
    )
});
const COPY_NOT_MODIFIER: &[&str] = &[
    "はい",
    "いいえ",
    "いい",
    "また",
    "まあ",
    "あの",
    "その",
    "この",
    "どの",
    "あのね",
    "ええ",
    "いや",
    "おい",
    "なお",
    "ただ",
    "しかし",
    "ちなみ",
    "つまり",
    "さて",
    "では",
];
// 「い」で終わる名詞。ほかの「い」で終わる語は形容詞とみる（「疲れた、眠い。」）。
const COPY_I_NOUNS: &[&str] = &[
    "思い",
    "想い",
    "願い",
    "違い",
    "匂い",
    "出会い",
    "味わい",
    "祝い",
    "誓い",
    "迷い",
    "笑い",
    "住まい",
    "佇まい",
    "問い",
    "扱い",
    "装い",
    "幸い",
];
static COPY_NOUN_NOT: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?:[るたすだてでねよわかぞぜさうくぐつぬぶむずじ]|ない|ません|しい|たい)$|[はがにでの]")
});
static COPY_MODIFIER_PARTICLE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"を|[はがで]$|[はがで][^ぁ-ゖ]"));

/// 「静かに燃える、確かな情熱。」のように、修飾語と短い名詞の間に読点を打って名詞で止める文。
fn copy_comma_noun(text: &str) -> bool {
    if text.chars().count() > 19 {
        return false;
    }
    let Some(captures) = COPY_COMMA_NOUN.captures(text) else {
        return false;
    };
    let modifier = captures[1].trim();
    let noun = captures[2].strip_suffix('を').unwrap_or(&captures[2]);
    if noun.is_empty()
        || noun.chars().count() > 6
        || modifier.chars().count() < 2
        || COPY_NOT_MODIFIER.contains(&modifier)
        || COPY_MODIFIER_PARTICLE.is_match(modifier)
    {
        return false;
    }
    if noun.ends_with('い') && !COPY_I_NOUNS.contains(&noun) {
        return false;
    }
    !COPY_NOUN_NOT.is_match(noun)
}

pub(super) fn sentence_shape_findings(
    tokenized: &[TokenizedSentence],
    raw_lines: &[&str],
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for sentence in tokenized {
        if sentence.end_mark != Some('。') {
            continue;
        }
        let raw_line = raw_lines
            .get(sentence.line - 1)
            .copied()
            .unwrap_or_default();
        if raw_line.trim_start().starts_with(['>', '|']) {
            continue;
        }
        let (text, marker) = body(&sentence.text);
        if has_quotation(text) {
            continue;
        }
        let start = sentence.line_byte_start + marker;
        let end = sentence.line_byte_start + sentence.text.len();
        let (category, detail) = if bare_verb_chain(text) && !has_adjective_part(&sentence.tokens) {
            (
                "bare_verb_chain",
                "主語も目的語もない動詞を読点で並べて止めています。誰が何をするのかが前後から分かるか確認し、分からなければ対象や主語を原文と資料の範囲で書いてください。リズムを意図した語りや詩、スライドの見出しは残せます。",
            )
        } else if copy_comma_noun(text) && !inverted_tail(&sentence.tokens) {
            (
                "copy_comma_noun",
                "修飾語と短い名詞の間に読点を打って名詞で止める、キャッチコピーの型です。何がどうなのかを述語まで書けるか確認してください。宣伝文や見出しで意図した形は残せます。",
            )
        } else {
            continue;
        };
        findings.push(spanned_line_finding(
            raw_lines,
            sentence.line,
            start,
            end,
            category,
            "info",
            detail.to_owned(),
        ));
    }
    findings
}

const DASHES: &str = "—―─━";
static DASH_INSERTION: LazyLock<Regex> =
    LazyLock::new(|| regex(r"[—―─━]{1,2}[^—―─━。\n]{1,40}[—―─━]{1,2}"));
// 短い語を読点で3つ以上並べ、ダッシュで閉じる形（「速さ、軽さ、静けさ──。」）。
static DASH_LIST_ENDING: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:^|[。！？!?])\s*([^、。！？!?\s—―─━]{1,12}(?:、[ \t　]*[^、。！？!?\s—―─━]{1,12}){2,}[ \t　]*[—―─━]+)(?:[。．.]|$)",
    )
});
// 木構造やASCIIの図に使う罫線。これを含む行は図とみなす。
static DIAGRAM: LazyLock<Regex> = LazyLock::new(|| regex(r"[│┃├┣└┗┌┏┐┓┘┛┬┳┴┻┼╋╭╮╰╯]"));
static ATTRIBUTION: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"^\s*[—―─━]+\s*\S.{0,40}$|^(?:出典|引用元|著者|Source|Author)\s*[:：]")
});
/// 同じ文書に同じ指摘を出しすぎないよう、ダッシュの指摘は1文書あたりこの件数までにする。
const DASH_FINDING_LIMIT: usize = 3;

/// 漢字・カタカナ・英数字の語に両側を挟まれた1字のダッシュ。区間や範囲（東京―大阪間、1―3月）を表し、挿入ではない。
fn range_dash(line: &str, start: usize, end: usize) -> bool {
    let word = |ch: Option<char>| {
        ch.is_some_and(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '一'..='鿿' | '々' | 'ァ'..='ヶ' | 'ー' | '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
        })
    };
    line[start..end].chars().count() == 1
        && word(line[..start].chars().next_back())
        && word(line[end..].chars().next())
}

/// 補足をダッシュで挟んだ範囲。開きか閉じのダッシュが区間のダッシュなら、そのダッシュの後ろから探し直す。
fn dash_insertion(line: &str) -> Option<(usize, usize)> {
    let dash_run = |text: &str| {
        text.chars()
            .take_while(|ch| DASHES.contains(*ch))
            .map(char::len_utf8)
            .sum::<usize>()
    };
    let mut from = 0;
    while let Some(found) = DASH_INSERTION.find_at(line, from) {
        let open_end = found.start() + dash_run(&line[found.start()..]);
        let close_start = found.end()
            - line[..found.end()]
                .chars()
                .rev()
                .take_while(|ch| DASHES.contains(*ch))
                .map(char::len_utf8)
                .sum::<usize>();
        if range_dash(line, found.start(), open_end) {
            from = open_end;
        } else if range_dash(line, close_start, found.end()) {
            from = found.end();
        } else {
            return Some((found.start(), found.end()));
        }
    }
    None
}

/// 補足をダッシュで挟む書き方と、名詞の並びをダッシュで閉じる書き方。
/// 区切り線、図、出典の行、表、引用、見出しは見ない。
pub(super) fn dash_findings(masked: &str, raw_lines: &[&str]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (line_no, line) in numbered_lines(masked) {
        if findings.len() >= DASH_FINDING_LIMIT {
            break;
        }
        let trimmed = line.trim_start();
        if !line.contains(|ch| DASHES.contains(ch))
            || trimmed.starts_with(['>', '|'])
            || is_heading(line)
            || DIAGRAM.is_match(line)
            || ATTRIBUTION.is_match(trimmed)
            || trimmed
                .chars()
                .all(|ch| DASHES.contains(ch) || ch.is_whitespace() || !ch.is_alphanumeric())
        {
            continue;
        }
        let hit = if let Some(captures) = DASH_LIST_ENDING.captures(line) {
            let found = captures.get(1).expect("list group");
            Some((
                found.start(),
                found.end(),
                "dash_list_ending",
                "名詞を読点で並べて、末尾をダッシュで閉じています。何についての列挙かを述語で言い切れるか確認してください。述語が前後から分からないときは、推測で補わず書き手に確かめてください。",
            ))
        } else {
            dash_insertion(line).map(|(start, end)| (start, end, "dash_insertion",
                "補足や言い換えをダッシュで挟んでいます。読点・助詞・括弧でつなぐか、文を分けると読みやすいか確認してください。小説や随筆で文体として使っている場合は残せます。"))
        };
        if let Some((start, end, category, detail)) = hit {
            findings.push(spanned_line_finding(
                raw_lines,
                line_no,
                start,
                end,
                category,
                "info",
                detail.to_owned(),
            ));
        }
    }
    findings
}

/// 行末のコロンで終わり、次の行が箇条書き・表・コードではない段落の行。
/// 一覧やコードへつなぐ導入（`predicate_colon_lead`が見る形）と、見出し・箇条書きの項目は見ない。
pub(super) fn trailing_colon_findings(masked: &str, raw_lines: &[&str]) -> Vec<Finding> {
    let lines = masked.split('\n').collect::<Vec<_>>();
    let mut findings = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let content = line.trim_end();
        let trimmed = content.trim_start();
        if !(content.ends_with('：') || content.ends_with(':'))
            || trimmed.trim_end_matches([':', '：']).trim().is_empty()
            || trimmed.starts_with(['>', '|'])
            || trimmed.starts_with("http")
            || is_heading(line)
            || is_list_item(line)
            || trimmed.trim_end_matches([':', '：']).ends_with(':')
        {
            continue;
        }
        let next = lines[index + 1..]
            .iter()
            .find(|next| !next.trim().is_empty());
        let leads_block = next.is_none_or(|next| {
            // インデントしたコードは、行頭の空白を外す前に見る。
            let indented_code = next.starts_with("    ") || next.starts_with('\t');
            let next = next.trim_start();
            indented_code
                || is_list_item(next)
                || next.starts_with("```")
                || next.starts_with("~~~")
                || next.starts_with('|')
                || next.starts_with('>')
        });
        if leads_block {
            continue;
        }
        let colon = content.len() - content.chars().next_back().map_or(0, char::len_utf8);
        findings.push(spanned_line_finding(
            raw_lines,
            index + 1,
            colon,
            content.len(),
            "trailing_colon",
            "info",
            "行末にコロンを置き、次の段落の文へつないでいます。一覧や表への導入でなければ、句点で終える文にできるか確認してください。ラベルと値を対応させる書式なら残せます。".to_owned(),
        ));
    }
    findings
}

// 文末の打ち消し。「〜ではないか」の問いと推量は数えない。
static NEGATION_END: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?:ではない|ではありません|じゃない|わけではない|わけではありません|わけじゃない)(?:のです|んです|のだ)?$",
    )
});
const NEGATION_REPETITION_MIN: usize = 4;

/// 文末を打ち消しで終える文が文書に4文以上ある箇所。coji/natural-japanese（MIT）の
/// `negation_repetition`の条件を実装した。事実や注意としての打ち消しは残し、
/// 誰も言っていない思い込みを先回りして打ち消す文だけを直す。
pub(super) fn negation_repetition_findings(split: &[Sentence], raw_lines: &[&str]) -> Vec<Finding> {
    let hits = split
        .iter()
        .filter(|sentence| sentence.end_mark != Some('？') && sentence.end_mark != Some('?'))
        .filter_map(|sentence| {
            NEGATION_END
                .find(&sentence.text)
                .map(|found| (sentence, found.start(), found.end()))
        })
        .collect::<Vec<_>>();
    if hits.len() < NEGATION_REPETITION_MIN {
        return Vec::new();
    }
    let (first, start, end) = hits[0];
    let mut finding = spanned_line_finding(
        raw_lines,
        first.line,
        first.line_byte_start + start,
        first.line_byte_start + end,
        "negation_repetition",
        "info",
        format!(
            "文末を打ち消しで終える文が{}文あります。事実や注意としての打ち消し（必須ではありません）は残し、誰も言っていない思い込みを先回りして打ち消す文だけを、肯定の文に直せるか確認してください。",
            hits.len()
        ),
    );
    let mut lines = hits
        .iter()
        .map(|(sentence, ..)| sentence.line)
        .collect::<Vec<_>>();
    lines.dedup();
    finding.related_lines = Some(lines);
    vec![finding]
}
