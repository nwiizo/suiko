//! 区切りの族: スライドの見出しと1行の箇条の、間を作るだけの読点（`slide_comma`）。
//! nanaism/yomiyasu（MIT）の`slide_comma`（2.4.0の1行の型と、3.4.0の見出しの読点）の条件を
//! 実装した（コードは写していない）。`--doc-type slides`のときだけ`doc_type`から呼ぶ。
//!
//! - `#`で始まる見出し（文書の題を除く）は、カギ括弧・引用符・コード・リンク・英数字の識別子の中と、
//!   数字の区切りの「，」を除く読点を全部候補にする。
//! - 文書の題と、続きの行のない60字以下の箇条・段落の行は、間を作るだけの形（文頭のつなぎの語、
//!   決まった「〜ば」、時や場面の句、短い主題・主語、目的語の「を」）のあとの読点だけを候補にする。
//! - 短い主題・主語・目的語の読点の規則（`short_topic_comma`など）が指した読点には重ねない。

use std::sync::LazyLock;

use regex::Regex;

use super::Finding;
use super::patterns::spanned_line_finding;
use crate::text::{heading, inline_code_ranges, is_list_item, mask_html_comments, protected_lines};

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid slide comma regex")
}

/// 1行の型で見る行の上限（行頭の印を除いた字数）。
const LINE_MAX: usize = 60;
/// 伏せた字（引用・コード・リンク・識別子の中）。文頭や名詞の終わりと取り違えないよう、空白にしない。
const HIDDEN: char = '＿';
const CLAUSE_MARKS: &[char] = &['、', '。', '！', '？', '!', '?'];
const SENTENCE_MARKS: &[char] = &['。', '！', '？', '!', '?'];

const CONNECTIVES: &[&str] = &[
    "だから",
    "それでも",
    "それで",
    "そして",
    "しかし",
    "しかも",
    "ただし",
    "ただ",
    "つまり",
    "まず",
    "次に",
    "最後に",
    "実は",
    "結局",
    "そこで",
    "さらに",
    "また",
    "一方で",
    "一方",
    "なので",
    "すると",
    "ところが",
    "とはいえ",
    "もちろん",
    "むしろ",
    "要するに",
    "ちなみに",
    "そのうえ",
    "だけど",
    "でも",
];
/// 文頭の決まった「〜ば」。「上司に言えば」のような条件は、前に置ける語を限って除く。
const SAYINGS: &[&str] = &[
    "言われてみれば",
    "言ってみれば",
    "考えてみれば",
    "振り返れば",
    "言えば",
    "いえば",
    "思えば",
];
const SAYING_LEADS: &[&str] = &["簡単に", "一言で", "今", "いま", "あとから", "後から"];
/// 6字以上の時や場面の句の終わり。「その夜、」「翌朝、」のような短い句は数えない。
const SCENE_ENDS: &[&str] = &[
    "のうちに",
    "うちに",
    "までに",
    "のあとで",
    "あとで",
    "の後で",
    "後で",
    "のちに",
    "たびに",
];
/// ひらがなで終わる人の語。主語の「が」の前に置ける。
const PERSON_WORDS: &[&str] = &[
    "たち",
    "さん",
    "さま",
    "ちゃん",
    "くん",
    "彼ら",
    "僕ら",
    "私ら",
    "みんな",
    "わたし",
    "ぼく",
    "誰も",
    "誰か",
    "皆さん",
    "どなたか",
];
/// 主題のあとの「が」のうち、あるかないかや数を言う述語の主語（担当者が、とは読まない）。
const EXISTENCE_AFTER_GA: &[&str] = &[
    "、",
    "ない",
    "なく",
    "ある",
    "あり",
    "多い",
    "少ない",
    "少なく",
    "いる",
    "いない",
];
/// 主題の「は」「も」「には」の前にあると、条件・逆接・目的の読点になる語尾。
const CONDITION_ENDS: &[&str] = &["とき", "場合", "際", "時"];

static LEAD: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^[ \t　]*(?:#{1,6}[ 　]+)?(?:(?:[-*+]|\d+[.)]|[（(]\d+[)）]|\d+．|[①-⑳]|[・■□●○◆◇▪▶►✅✔☑])[ 　]*)*(?:\[[ xX]\][ 　]*)?(?:【[^】]{1,12}】[ 　]*)?",
    )
});
static LABEL: LazyLock<Regex> = LazyLock::new(|| regex(r"^[^、。！？!?：:]{1,12}[：:][ 　]*"));
static LINK: LazyLock<Regex> = LazyLock::new(|| regex(r"\[([^\]\n]*)\]\([^)\n]*\)"));
static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"「[^「」\n]*」|『[^『』\n]*』|“[^”\n]*”|"[^"\n]*"|‘[^’\n]*’"#));
static IDENTIFIER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"[A-Za-z0-9]+(?:[_./\\][A-Za-z0-9]+)+[_./]?|[a-z]+[A-Z][A-Za-z0-9]*"));
static HTML_TAG: LazyLock<Regex> =
    LazyLock::new(|| regex(r"</?[A-Za-z][A-Za-z0-9-]*(?:\s[^>\n]*)?/?>"));
// 主題の読点のあとに、読点で区切った並びが続く形（〜のは、A、B、C）。
static LIST_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"^[ 　]*[^、。！？!?]{1,15}(?:、[^、。！？!?]{1,15})+(?:[。！？!?]|$)")
});
// 主題の読点のあとに「〜て〜した名詞を」が続く形（店長は、慌てて逃げた客を）。読点が掛かり先を決める。
static TE_ATTRIBUTIVE_OBJECT: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^[^、，,。！？!?]{1,8}?[てで][^、，,。！？!?]{1,10}?(?:[るたうくすつぬむぶぐ]|ない|ている|ていた|された|される|できる|した|する|った|んだ|いた|えた|れた|せた|きた|だった|ような)[一-龥々〆ヵヶァ-ヴー]{1,8}を",
    )
});
static NEXT_OBJECT: LazyLock<Regex> = LazyLock::new(|| regex(r"^[ 　]*[^、。！？!?]{1,12}を、"));
static NEXT_SUBJECT: LazyLock<Regex> = LazyLock::new(|| regex(r"^[ 　]*[^、。！？!?]{1,12}が、"));

/// 1行を、伏せた字を`HIDDEN`にした文字列にする。`bytes`は各字の元の行でのbyte位置。
struct Scan {
    chars: Vec<char>,
    bytes: Vec<usize>,
}

impl Scan {
    fn new(line: &str) -> Self {
        let mut hidden = vec![false; line.len()];
        let mut hide = |range: std::ops::Range<usize>| hidden[range].fill(true);
        for range in inline_code_ranges(line) {
            hide(range);
        }
        for found in HTML_TAG.find_iter(line) {
            hide(found.range());
        }
        for found in LINK.find_iter(line) {
            hide(found.range());
        }
        for found in IDENTIFIER.find_iter(line) {
            hide(found.range());
        }
        // カギ括弧と引用符は、閉じの字だけを見える字に残す（「」が名詞の終わりになる）。
        for found in QUOTED.find_iter(line) {
            let close = found.as_str().chars().next_back().map_or(0, char::len_utf8);
            hide(found.start()..found.end() - close);
        }
        let mut chars = Vec::new();
        let mut bytes = Vec::new();
        let mut iter = line.char_indices().peekable();
        while let Some((byte, ch)) = iter.next() {
            // 太字の記号は外す。
            if ch == '*' && iter.peek().is_some_and(|(_, next)| *next == '*') && !hidden[byte] {
                iter.next();
                continue;
            }
            chars.push(if hidden[byte] { HIDDEN } else { ch });
            bytes.push(byte);
        }
        Self { chars, bytes }
    }

    /// 行頭の見出しの#・箇条の印・【】・「結論：」のようなラベルを外した、本文の始まりの字の位置。
    fn lead(&self) -> usize {
        let text = self.chars.iter().collect::<String>();
        let mut end = LEAD.find(&text).map_or(0, |found| found.end());
        if let Some(label) = LABEL.find(&text[end..]) {
            let after = text[end + label.end()..].chars().next();
            let colon_digit = text[end..end + label.end()]
                .trim_end_matches([' ', '　'])
                .ends_with([':', '：'])
                && after.is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, '０'..='９'));
            if !colon_digit {
                end += label.end();
            }
        }
        text[..end].chars().count()
    }
}

fn noun_end(ch: char) -> bool {
    matches!(ch, '一'..='鿿' | '々' | 'ァ'..='ヴ' | 'ー' | '０'..='９' | '」' | '）' | HIDDEN)
        || ch.is_ascii_alphanumeric()
}

fn text_of(chars: &[char]) -> String {
    chars.iter().collect()
}

fn ends_with_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.ends_with(word))
}

/// 主題の読点のあとに別の主語（担当者が、部長は）が続くか。主題と主語を読み分ける読点なので残す。
fn actor_after(rest: &[char]) -> bool {
    let text = text_of(rest);
    let body = text.trim_start_matches([' ', '　']);
    let chars = body.chars().collect::<Vec<_>>();
    for end in 1..=chars.len().min(20) {
        if CLAUSE_MARKS.contains(&chars[end - 1]) {
            break;
        }
        let head = text_of(&chars[..end]);
        let word_end =
            noun_end(chars[end - 1]) || PERSON_WORDS.iter().any(|word| head.ends_with(word));
        if !word_end || end - 1 > 18 {
            continue;
        }
        let mut next = end;
        if chars.get(next).is_some_and(|ch| matches!(ch, ' ' | '　')) {
            next += 1;
        }
        let after = text_of(&chars[(next + 1).min(chars.len())..]);
        match chars.get(next) {
            Some('が')
                if !EXISTENCE_AFTER_GA
                    .iter()
                    .any(|word| after.starts_with(word))
                    && !(after.starts_with("多く") && !after.starts_with("多くの")) =>
            {
                return true;
            }
            Some('は') if !after.starts_with('、') => return true,
            _ => {}
        }
    }
    false
}

/// 主題（〜では、〜は、〜も、〜には）の句か。条件・逆接・目的の形は除く。
fn topic(segment: &str) -> bool {
    let chars = segment.chars().count();
    if CONNECTIVES.contains(&segment) {
        return false;
    }
    if let Some(head) = segment.strip_suffix("には") {
        let length = head.chars().count();
        return (1..=15).contains(&length)
            && !head.ends_with("ため")
            && !head.ends_with(['う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む', 'る'])
            && !ends_with_any(head, CONDITION_ENDS);
    }
    if let Some(head) = segment.strip_suffix('は') {
        return (1..=15).contains(&(chars - 1))
            && !head.ends_with(['て', 'に'])
            && !head.ends_with("以上")
            && !ends_with_any(head, CONDITION_ENDS);
    }
    if let Some(head) = segment.strip_suffix('も') {
        return (1..=15).contains(&(chars - 1))
            && !head.ends_with(['て', 'で', 'ど', 'ら', 'つ', 'と'])
            && !ends_with_any(head, CONDITION_ENDS);
    }
    false
}

/// 文頭から10字以内の主語（名詞＋が）か。
fn subject(segment: &str) -> bool {
    let Some(head) = segment.strip_suffix('が') else {
        return false;
    };
    let head = head.strip_suffix([' ', '　']).unwrap_or(head);
    let length = head.chars().count();
    head.chars()
        .next_back()
        .is_some_and(|ch| noun_end(ch) && length <= 10)
        || PERSON_WORDS.iter().any(|word| {
            head.strip_suffix(word)
                .is_some_and(|rest| rest.chars().count() <= 9)
        })
}

fn saying(segment: &str) -> bool {
    SAYINGS.iter().any(|word| {
        segment.strip_suffix(word).is_some_and(|lead| {
            lead.is_empty()
                || SAYING_LEADS.contains(&lead)
                || lead.strip_suffix('で').is_some_and(|word| {
                    (1..=6).contains(&word.chars().count()) && !word.contains(HIDDEN)
                })
        })
    })
}

fn scene(segment: &str) -> bool {
    segment == "その日のうちに"
        || SCENE_ENDS.iter().any(|end| {
            segment
                .strip_suffix(end)
                .is_some_and(|head| (3..=10).contains(&head.chars().count()))
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Opening,
    Topic,
    Subject,
    Object,
}

/// 1行の型の候補。本文の字の位置で、(句の始まり, 読点の次, 型)。
fn line_hits(body: &[char]) -> Vec<(usize, usize, Shape)> {
    let mut hits = Vec::new();
    let mut start = 0;
    while start < body.len() {
        while start < body.len() && matches!(body[start], ' ' | '　') {
            start += 1;
        }
        let clause_end = body[start..]
            .iter()
            .position(|ch| CLAUSE_MARKS.contains(ch))
            .map(|offset| start + offset);
        if let Some(comma) = clause_end.filter(|&index| body[index] == '、') {
            let segment = text_of(&body[start..comma]);
            let rest = &body[comma + 1..];
            let shape =
                if CONNECTIVES.contains(&segment.as_str()) || saying(&segment) || scene(&segment) {
                    Some(Shape::Opening)
                } else if topic(&segment) {
                    let rest_text = text_of(rest);
                    (!actor_after(rest)
                        && !LIST_AFTER.is_match(&rest_text)
                        && !TE_ATTRIBUTIVE_OBJECT
                            .is_match(rest_text.trim_start_matches([' ', '　'])))
                    .then_some(Shape::Topic)
                } else if subject(&segment) {
                    (!NEXT_SUBJECT.is_match(&text_of(rest))).then_some(Shape::Subject)
                } else {
                    None
                };
            if let Some(shape) = shape {
                hits.push((start, comma + 1, shape));
            }
        }
        // 次の文の始まりへ進む。
        match body[start..]
            .iter()
            .position(|ch| SENTENCE_MARKS.contains(ch))
        {
            Some(offset) => start += offset + 1,
            None => break,
        }
    }
    // 目的語の「を、」は文中のどこでも見る。「Aを、Bを、」の並びは除く。
    for index in 1..body.len() {
        if body[index] != '、' || body[index - 1] != 'を' {
            continue;
        }
        let begin = body[..index - 1]
            .iter()
            .rposition(|ch| CLAUSE_MARKS.contains(ch) || matches!(ch, '：' | ':'))
            .map_or(0, |mark| mark + 1);
        let begin = begin
            + body[begin..]
                .iter()
                .take_while(|ch| matches!(ch, ' ' | '　'))
                .count();
        let previous_object = begin >= 2 && body[begin - 1] == '、' && body[begin - 2] == 'を';
        if previous_object
            || NEXT_OBJECT.is_match(&text_of(&body[index + 1..]))
            || hits.iter().any(|(_, end, _)| *end == index + 1)
        {
            continue;
        }
        hits.push((begin, index + 1, Shape::Object));
    }
    hits.sort_by_key(|(_, end, _)| *end);
    hits
}

/// 見出しの読点の候補。数字の区切りの「，」（１２，０００）は数えない。
fn heading_hits(body: &[char]) -> Vec<(usize, usize, Shape)> {
    let digit =
        |ch: Option<&char>| ch.is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, '０'..='９'));
    let mut hits = Vec::new();
    let mut previous = None;
    for (index, ch) in body.iter().enumerate() {
        let comma = match ch {
            '、' => true,
            '，' => {
                let separator = digit(index.checked_sub(1).and_then(|before| body.get(before)))
                    && (1..=3).all(|offset| digit(body.get(index + offset)))
                    && !digit(body.get(index + 4));
                !separator
            }
            _ => false,
        };
        if !comma {
            continue;
        }
        let mark = body[..index]
            .iter()
            .rposition(|ch| CLAUSE_MARKS.contains(ch) || matches!(ch, '：' | ':'))
            .map(|mark| mark + 1);
        let begin = mark.max(previous).unwrap_or(0);
        let begin = begin
            + body[begin..index]
                .iter()
                .take_while(|ch| matches!(ch, ' ' | '　' | '#'))
                .count();
        previous = Some(index + 1);
        hits.push((begin, index + 1, Shape::Opening));
    }
    hits
}

/// 当たった言い方を元の行から切り出す。リンクは文字だけにし、太字の記号を外す。
fn hit_text(
    line: &str,
    scan: &Scan,
    lead: usize,
    (begin, end, _): (usize, usize, Shape),
) -> String {
    let start = scan.bytes[lead + begin];
    let stop = scan.bytes[lead + end - 1] + '、'.len_utf8();
    let text = LINK.replace_all(&line[start..stop.min(line.len())], "$1");
    text.replace("**", "").trim().to_owned()
}

/// 文書の題の行（0始まり）。最初の見出しが`# `で、`# `の見出しがそれ1つだけのとき。
fn title_line(lines: &[&str], skip: &[bool]) -> Option<usize> {
    let headings = lines
        .iter()
        .enumerate()
        .filter(|(index, line)| !skip[*index] && !line.trim_start().starts_with('>'))
        .filter_map(|(index, line)| heading(line).map(|(level, _)| (index, level)))
        .collect::<Vec<_>>();
    let (first, level) = *headings.first()?;
    let top = headings.iter().filter(|(_, level)| *level == 1).count();
    (level == 1 && top == 1).then_some(first)
}

fn bullet(line: &str) -> bool {
    let trimmed = line.trim_start();
    is_list_item(line)
        || trimmed.starts_with([
            '・', '■', '□', '●', '○', '◆', '◇', '▪', '▶', '►', '✅', '✔', '☑',
        ])
        || trimmed.starts_with(|ch| matches!(ch, '①'..='⑳'))
        || trimmed
            .strip_prefix(['(', '（'])
            .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_digit()))
}

/// 箇条か段落の行（見出し・表・引用・インデントしたコードの行ではない）。
fn prose_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let indented_code = (line.starts_with("    ") || line.starts_with('\t')) && !is_list_item(line);
    !trimmed.is_empty()
        && heading(line).is_none()
        && !trimmed.starts_with(['|', '>'])
        && !indented_code
}

pub(super) fn findings(raw: &str, existing: &[Finding]) -> Vec<Finding> {
    let visible = mask_html_comments(raw);
    let lines = visible.split('\n').collect::<Vec<_>>();
    let raw_lines = raw.split('\n').collect::<Vec<_>>();
    let skip = protected_lines(&lines);
    let title = title_line(&lines, &skip);
    // 短い主題・主語・目的語の読点の規則が指した読点（規則名と、行内のbyte位置）。
    let pause = |line_no: usize| {
        existing
            .iter()
            .filter(|finding| {
                matches!(
                    finding.category.as_str(),
                    "short_topic_comma" | "short_subject_comma" | "short_object_comma"
                )
            })
            .filter_map(|finding| finding.span.map(|span| (finding.category.as_str(), span)))
            .filter(|(_, span)| span.start_line == line_no)
            .collect::<Vec<_>>()
    };
    let mut findings = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if skip[index] || !line.contains(['、', '，']) || line.trim_start().starts_with('>') {
            continue;
        }
        let line_no = index + 1;
        let is_heading = heading(line).is_some();
        let all_commas = is_heading && Some(index) != title;
        if !is_heading {
            if !prose_line(line) {
                continue;
            }
            let continues = |other: Option<&&str>| {
                other.is_some_and(|other| prose_line(other) && !bullet(other))
            };
            if !bullet(line) && index > 0 && prose_line(lines[index - 1]) {
                continue;
            }
            if continues(lines.get(index + 1)) {
                continue;
            }
        }
        let scan = Scan::new(line);
        let lead = scan.lead();
        let mut body = &scan.chars[lead..];
        while body.last().is_some_and(|ch| ch.is_whitespace()) {
            body = &body[..body.len() - 1];
        }
        if body.is_empty() || !all_commas && body.len() > LINE_MAX {
            continue;
        }
        let candidates = if all_commas {
            heading_hits(body)
        } else {
            line_hits(body)
        };
        // 主題・主語の読点の規則が出た行では主題と主語を重ねず、同じ読点はどの規則とも重ねない。
        let reported = pause(line_no);
        let heads = reported
            .iter()
            .any(|(category, _)| *category != "short_object_comma");
        let reported = reported
            .iter()
            .map(|(_, span)| span.start_byte)
            .collect::<Vec<_>>();
        let hits = candidates
            .into_iter()
            .filter(|(_, end, shape)| {
                !(heads && matches!(shape, Shape::Topic | Shape::Subject))
                    && !reported.contains(&scan.bytes[lead + end - 1])
            })
            .collect::<Vec<_>>();
        let (Some(first), Some(last)) = (hits.first(), hits.last()) else {
            continue;
        };
        let mut phrases = Vec::new();
        for hit in &hits {
            let phrase = format!("「{}」", hit_text(raw_lines[index], &scan, lead, *hit));
            if !phrases.contains(&phrase) {
                phrases.push(phrase);
            }
        }
        let detail = if all_commas {
            format!(
                "スライドの見出しに読点があります（{}）。並べた語は「・」でつなぐか、語順を変えて読点なしで読めるか確認してください。条件・逆接・理由を表す語は残し、読点だけを外せます。依頼で見出しの形が決まっているときは残せます。",
                phrases.concat()
            )
        } else {
            format!(
                "スライドの見出しや1行の箇条で、間を作るだけの読点です（{}）。一目で読む行なので、外しても読み違えないか確認してください。逆接・条件・理由・名詞の並びの読点と、外すと掛かり先が変わる読点は残せます。",
                phrases.concat()
            )
        };
        let start = scan.bytes[lead + first.0];
        let end = scan.bytes[lead + last.1 - 1] + '、'.len_utf8();
        findings.push(spanned_line_finding(
            &raw_lines,
            line_no,
            start,
            end,
            "slide_comma",
            "info",
            detail,
        ));
    }
    findings
}
