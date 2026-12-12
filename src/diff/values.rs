//! 変えてはいけない値の照合: 数値、識別子、引用、出典。

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::units::{URL, Unit};
use super::{
    DiffFinding, DocumentValues, block_raw, block_text, distinct, finding, item_change,
    multiset_diff,
};
use crate::text::inline_code_ranges;

// 数値。桁区切りと全角・半角の違いは同じ値として扱い、約・最大・以上などの修飾を含めて比べる。
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:[<>＜＞≦≧≤≥]=?[ \t]*)?",
        r"(?:約|およそ|おおよそ|最大|最小|最低|最高|最長|最短|少なくとも|せいぜい|合計|延べ)?",
        // 「3時間」は期間。「15時30分」は時と分を一つの値として照合する。
        r"(?:[0-9０-９]+[ \t　]*時間|",
        r"(?:午[前後])?[0-9０-９]{1,2}[ \t　]*時(?:[ \t　]*[0-9０-９]{1,2}[ \t　]*分)?|",
        r"[-−－+＋]?[0-9０-９][0-9０-９,，]*(?:[.．][0-9０-９]+)*",
        r"(?:[万億兆])?",
        r"(?:[ \t]*(?:[%％‰]|[A-Za-z]{1,4}|週間|時間|日間|年間|か月|カ月|ヶ月|ヵ月|回目|件目|番目|文字|ページ|か所|カ所|ヶ所|箇所|段階|種類|世代|件|回|人|名|日|年|月|週|分|秒|倍|割|円|個|つ|本|枚|台|行|桁|字|語|頁|章|節|点|社|番|位|歳|度|期))?",
        r")(?:以上|以下|未満|以内|前後|程度|ほど|弱|強|超|以降|以前)?",
    ))
    .expect("valid number regex")
});
static KANJI_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[一二三四五六七八九十百千]+(?:つ|回|件|人|名|日|年|か月|カ月|ヶ月|週間|時間|秒|倍|割|番目|段階|種類|点|社|本|枚|行|文字|字|個|台)",
    )
    .expect("valid kanji number regex")
});
// 曜日は値として比べる（「金曜」→「土曜」）。「金曜日」「金曜」「3日(金)」は同じ値。
static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([月火水木金土日])曜|[0-9０-９]日[（(]([月火水木金土日])(?:・祝)?[）)]")
        .expect("valid weekday regex")
});

fn normalize_number(text: &str) -> String {
    text.chars()
        .filter(|ch| !matches!(ch, ',' | '，' | ' ' | '　' | '\t'))
        .map(|ch| match ch {
            '０'..='９' => char::from_u32(ch as u32 - '０' as u32 + '0' as u32).unwrap_or(ch),
            '．' => '.',
            '％' => '%',
            '−' | '－' => '-',
            '＋' => '+',
            '＜' => '<',
            '＞' => '>',
            '≦' => '≤',
            '≧' => '≥',
            other => other,
        })
        .collect::<String>()
        .replace("<=", "≤")
        .replace(">=", "≥")
}

/// 期間を表す「間」を外した値（「30日間」→「30日」）。
fn without_period(value: &str) -> String {
    [("日間", "日"), ("年間", "年"), ("週間", "週")]
        .iter()
        .find_map(|(long, short)| {
            value
                .strip_suffix(long)
                .map(|head| format!("{head}{short}"))
        })
        .unwrap_or_else(|| value.to_owned())
}

// 「午前・午後＋時」。24時制に直しただけの書き換えを、値の変化として数えない。
static TWELVE_HOUR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(午前|午後)[ \t　]*([0-9０-９]{1,2})[ \t　]*時").expect("valid twelve-hour regex")
});

/// 「午後3時」を「15時」、「午前9時」を「9時」にそろえる。午前・午後の12時は推測で換算しない。
fn twenty_four_hour(text: &str) -> std::borrow::Cow<'_, str> {
    TWELVE_HOUR.replace_all(text, |captures: &regex::Captures| {
        let hour = normalize_number(&captures[2]).parse::<u32>().ok();
        match (&captures[1], hour) {
            ("午後", Some(hour @ 0..=11)) => format!("{}時", hour + 12),
            ("午前", Some(hour @ 0..=11)) => format!("{hour}時"),
            _ => format!("{}{}時", &captures[1], &captures[2]),
        }
    })
}

/// 数値として照合できる「午前」「午後」は資料照合の名詞に重ねて数えない。
pub(crate) fn is_clock_period(text: &str, token: &crate::morphology::Morpheme) -> bool {
    matches!(token.surface.as_str(), "午前" | "午後")
        && TWELVE_HOUR
            .find(&text[token.byte_start..])
            .is_some_and(|time| time.start() == 0)
}

// 「5時半」。「17時30分」と書き直しただけの推敲を、30分が増えた変化として数えない。「1時間半」は期間なので外れる。
static HALF_HOUR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([0-9０-９]{1,2})[ \t　]*時[ \t　]*半").expect("valid half-hour regex")
});

fn half_hours(text: &str) -> std::borrow::Cow<'_, str> {
    HALF_HOUR.replace_all(text, "${1}時30分")
}

// 「18:00」「9:30」の時刻を時・分の表記にする。「18:00:00」と比（16:9）は外す。
static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|[^0-9０-９:：])([0-9０-９]{1,2})[:：]([0-9０-９]{2})")
        .expect("valid clock regex")
});

fn clock_hours(text: &str) -> std::borrow::Cow<'_, str> {
    CLOCK.replace_all(text, |captures: &regex::Captures| {
        let end = captures.get(0).map_or(text.len(), |found| found.end());
        if text[end..].starts_with(|ch: char| {
            ch.is_ascii_digit() || ('０'..='９').contains(&ch) || matches!(ch, ':' | '：')
        }) {
            return captures[0].to_owned();
        }
        format!("{}{}時{}分", &captures[1], &captures[2], &captures[3])
    })
}

// 数字のすぐ前（空白1つまで）の「▲」「△」は会計の負の符号。上げ下げ・評価・箇条の記号は
// 比較の単位を作るときに別の字へ替えてある（`neutralize_marks`）。▲3月、▲7六歩 は符号に読まない。
static TRIANGLE_SIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[▲△][ \t]?([0-9０-９][0-9０-９,，.．]*)(.?)").expect("valid triangle sign regex")
});

fn triangle_signs(text: &str) -> std::borrow::Cow<'_, str> {
    TRIANGLE_SIGN.replace_all(text, |captures: &regex::Captures| {
        let next = &captures[2];
        let not_sign = matches!(next, "年" | "月" | "/" | "／")
            || next
                .chars()
                .next()
                .is_some_and(|ch| "一二三四五六七八九".contains(ch));
        if not_sign {
            captures[0].to_owned()
        } else {
            format!("-{}{next}", &captures[1])
        }
    })
}

/// 上げ下げの記号（▼▽のある段落）、評価の記号（○◎◯△×✕に数が続く行と、評価の○のある段落の△）、
/// 行頭の箇条の▲を、符号に読まない字に替える。字の長さを変えないので、位置の対応は崩れない。
pub(super) fn neutralize_marks(lines: &mut [String]) {
    const NEUTRAL: &str = "◇";
    let rating_row = |line: &str| {
        let chars = line.chars().collect::<Vec<_>>();
        chars
            .windows(2)
            .filter(|pair| {
                "○◎◯△×✕".contains(pair[0])
                    && (pair[1].is_ascii_digit() || ('０'..='９').contains(&pair[1]))
            })
            .count()
            >= 2
    };
    let rating_circle = |line: &str| {
        let body = line
            .trim_start()
            .trim_start_matches(['-', '*', '+', '|', ' ']);
        let chars = body.chars().collect::<Vec<_>>();
        chars.iter().enumerate().any(|(index, ch)| {
            if !"○◎◯〇".contains(*ch) {
                return false;
            }
            // 伏せ字の○○と、行頭で語の前に置いた箇条の○は数えない。
            let previous = index.checked_sub(1).map(|index| chars[index]);
            let next = chars.get(index + 1).copied();
            let masked = previous.is_some_and(|ch| "○◎◯〇".contains(ch))
                || next.is_some_and(|ch| "○◎◯〇".contains(ch));
            let bullet = index == 0 && next.is_some_and(char::is_whitespace);
            !masked
                && !bullet
                && next.is_none_or(|ch| {
                    ch.is_ascii_digit()
                        || ('０'..='９').contains(&ch)
                        || ch.is_whitespace()
                        || matches!(ch, '|' | ':' | '：')
                })
        })
    };
    let mut start = 0;
    while start < lines.len() {
        let mut end = start;
        while end < lines.len() && !lines[end].trim().is_empty() {
            end += 1;
        }
        let paragraph = &mut lines[start..end];
        let arrows = paragraph.iter().any(|line| line.contains(['▼', '▽']));
        let circles = paragraph.iter().any(|line| rating_circle(line));
        for line in paragraph.iter_mut() {
            if arrows {
                *line = line.replace(['▲', '△'], NEUTRAL);
                continue;
            }
            if circles || rating_row(line) {
                *line = line.replace('△', NEUTRAL);
            }
            // 行頭の▲は箇条の記号。▲と数と単位だけの行は符号に読む。
            let body = line.trim_start();
            if let Some(rest) = body.strip_prefix('▲')
                && !rest
                    .trim()
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_digit() || ('０'..='９').contains(&ch))
            {
                let offset = line.len() - body.len();
                line.replace_range(offset..offset + '▲'.len_utf8(), NEUTRAL);
            }
        }
        start = end + 1;
    }
}

/// 伏せ字（＊●〇○×■□の2字以上、半角の「*」の並び）か数字のすぐあとの「-」は、区切りで符号ではない。
fn separator_before(head: &str) -> bool {
    let mut previous = head.chars().rev();
    match previous.next() {
        Some(ch) if ch.is_ascii_digit() || ('０'..='９').contains(&ch) => true,
        Some(ch) if "＊*●〇○×■□".contains(ch) => {
            previous.next().is_some_and(|ch| "＊*●〇○×■□".contains(ch))
        }
        _ => false,
    }
}

/// 午前・午後、「半」、「18:00」を時・分の表記にそろえた本文。
fn unified_times(text: &str) -> String {
    half_hours(&twenty_four_hour(&clock_hours(text))).into_owned()
}

pub(crate) fn numbers(text: &str) -> Vec<String> {
    let text = unified_times(text);
    let text = triangle_signs(&text);
    let text = text.as_ref();
    let mut found = Vec::new();
    for found_match in NUMBER.find_iter(text) {
        let head = &text[..found_match.start()];
        let mut value = found_match.as_str();
        // 「090-1234」「090-****-5678」の「-」は区切り。符号を外した数として比べる。
        if value.starts_with(['-', '−', '－']) && separator_before(head) {
            value = &value[value.chars().next().map_or(0, char::len_utf8)..];
        }
        // 「p<0.05」の「p」のように、比較の記号の前の英字は識別子の一部ではない。
        let starts_with_sign = value.starts_with(['<', '>', '＜', '＞', '≦', '≧', '≤', '≥']);
        let preceded_by_ascii = !starts_with_sign
            && value.len() == found_match.as_str().len()
            && head
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '.');
        // 脚注・引用番号の [1] や [^2] は引用の印として別に比べる。
        let bracketed = (head.ends_with('[') || head.ends_with("[^"))
            && text[found_match.end()..].starts_with(']');
        if !preceded_by_ascii && !bracketed {
            found.push(number_value(value));
        }
    }
    found.extend(
        KANJI_NUMBER
            .find_iter(text)
            .map(|found_match| found_match.as_str().to_owned()),
    );
    found.extend(WEEKDAY.captures_iter(text).filter_map(|captures| {
        captures
            .get(1)
            .or_else(|| captures.get(2))
            .map(|day| format!("{}曜", day.as_str()))
    }));
    found
}

/// 文ごとに重ねずに数えた値。同じ文の中の繰り返しは1つ、別の文の同じ値は別に数える。
fn per_unit_numbers(units: &[&Unit]) -> Vec<String> {
    units
        .iter()
        .flat_map(|unit| distinct(numbers(&unit.text)))
        .collect()
}

/// 別々の文にあった同じ値のうち、対応した文の組の中で消えた値。
/// 「定例会議は午後2時に始まります。製品説明会は午後2時に始まります。」の片方から時刻を消すと、
/// 値の種類だけを比べる照合では、残った14時が両方の文の値を打ち消してしまう。
/// 1つの文にまとめた書き換え（受付は午後2時、開始も午後2時です。→ 受付と開始は14時です。）は、
/// 組の中で値が残るので数えない。
fn dropped_in_pairs(
    before: &[&Unit],
    after: &[&Unit],
    pairs: &[UnitPair<'_>],
    lost: &[String],
) -> Vec<String> {
    let (unit_lost, _) = multiset_diff(&per_unit_numbers(before), &per_unit_numbers(after));
    let mut dropped = Vec::new();
    for value in distinct(unit_lost) {
        if lost.contains(&value) {
            continue;
        }
        let in_pair = pairs.iter().any(|(old, new)| {
            numbers(&old.text).contains(&value)
                && !new.iter().any(|unit| numbers(&unit.text).contains(&value))
        });
        if in_pair {
            dropped.push(value);
        }
    }
    dropped
}

/// 対応した文の組。変更前の文と、それに対応づけた変更後の文（分割なら複数）。
pub(super) type UnitPair<'a> = (&'a Unit, Vec<&'a Unit>);

pub(super) fn number_findings(
    before: &[&Unit],
    after: &[&Unit],
    pairs: &[UnitPair<'_>],
    document_values: &DocumentValues,
    findings: &mut Vec<DiffFinding>,
) {
    let (before_text, after_text) = (block_text(before), block_text(after));
    let (mut lost, added) = multiset_diff(
        &distinct(numbers(&before_text)),
        &distinct(numbers(&after_text)),
    );
    let dropped = dropped_in_pairs(before, after, pairs, &lost);
    lost.extend(dropped);
    findings.extend(time_role_finding(before, after));
    // 文書全体で同じ値の数が減っていなければ、別の文へ移した値とみなす。変えていない文に
    // 同じ値が残っていても（会議は午後2時 を消し、別の文の14時が残る）、文書全体で減った値は消えた値として示す。
    // 増えた値は、変更前の文書のどこかにあれば、既にある値を繰り返しただけとみなす。
    let count = |values: &BTreeMap<String, usize>, value: &str| {
        values.get(value).copied().unwrap_or_default()
    };
    let mut lost = lost
        .into_iter()
        .filter(|value| {
            count(&document_values.numbers_after, value)
                < count(&document_values.numbers_before, value)
        })
        .collect::<Vec<_>>();
    let mut added = added
        .into_iter()
        .filter(|value| count(&document_values.numbers_before, value) == 0)
        .collect::<Vec<_>>();
    drop_restated_pairs(&mut lost, &mut added, &before_text, &after_text);
    // 「30日」→「30日間」のように「間」の有無だけが違う場合は、同じ期間の言い換えが多いので info にする。
    // 「3日」は日付とも読めるため、同じ値とはみなさない。
    let periods = |values: &[String]| {
        let mut keys = values
            .iter()
            .map(|value| without_period(value))
            .collect::<Vec<_>>();
        keys.sort();
        keys
    };
    let period_only = !lost.is_empty() && periods(&lost) == periods(&added);
    // 複数行の変更でも、消えた値と増えた値が一組の文に対応するならその行を示す。
    let source = (before.len() > 1 && !lost.is_empty() && !added.is_empty())
        .then(|| {
            pairs.iter().find(|(old, new)| {
                let old_values = numbers(&old.text);
                let new_values = per_unit_numbers(new);
                lost.iter()
                    .all(|v| old_values.contains(v) && !new_values.contains(v))
                    && added
                        .iter()
                        .all(|v| new_values.contains(v) && !old_values.contains(v))
            })
        })
        .flatten();
    let (before, after) = source.map_or((before, after), |(old, new)| {
        (std::slice::from_ref(old), new.as_slice())
    });
    findings.extend(item_change(
        "number_changed",
        if period_only { "info" } else { "warn" },
        before,
        after,
        &lost,
        &added,
        |lost, added| {
            let note = if period_only {
                "期間を表す「間」の有無だけが違います。日付と期間を読み違えないか確認してください。"
            } else {
                "約・最大・以上などの修飾を含めて、値と範囲が原文と同じか確認してください。"
            };
            format!("数値や単位の表現が変わりました。消えた値: {lost} / 増えた値: {added}。{note}")
        },
    ));
}

// 時刻。午前・午後と「:」をそろえた本文で、「3時間」「14時点」のような期間や時点の語は外す。
static TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?P<prefix>^|[^0-9０-９.．])(?P<hour>[0-9０-９]{1,2})[ \t　]*時",
        r"(?:[ \t　]*(?P<minute>[0-9０-９]{1,2})[ \t　]*分)?(?P<other>間|点|代|期)?",
    ))
    .expect("valid time regex")
});
// 表示に使う、原文のままの時刻。
static RAW_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:午[前後][ \t　]*)?[0-9０-９]{1,2}(?:[ \t　]*時(?:[ \t　]*(?:[0-9０-９]{1,2}[ \t　]*分|半))?|[:：][0-9０-９]{2})",
    )
    .expect("valid raw time regex")
});
// 時刻の役目を1語で決める語。語は字の並びで見る（始まります、開始、締め切ります）。
const START_WORDS: &[&str] = &["始ま", "開始", "開場", "スタート"];
const END_WORDS: &[&str] = &["終わ", "終了", "締切", "締め切", "〆切", "期限", "閉店"];
// 時刻のすぐあとの「から」「まで」。役目の手がかりとしては弱いので、停止や否定のない文でだけ数える。
static WEAK_ROLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"時(?:[0-9０-９]{1,2}分)?(?:頃|ごろ)?(から|まで)").expect("valid weak role regex")
});
const STOP_WORDS: &[&str] = &["停止", "中止", "休止", "休業", "閉鎖", "不可"];

/// 「約」「以降」などの範囲は残し、時刻だけを始まり・終わりの照合と同じ形にする。
fn number_value(value: &str) -> String {
    let value = normalize_number(value);
    if !value.contains('時') || value.contains("時間") {
        return value;
    }
    TIME.replace(&value, |c: &regex::Captures| {
        format!("{}{}", &c["prefix"], time_value(c))
    })
    .into_owned()
}

/// 時刻の先頭のゼロと正時の「00分」を省く。「09:05」「9時5分」は同じ値。
fn time_value(captures: &regex::Captures<'_>) -> String {
    let component = |digits: &str| {
        let value = normalize_number(digits);
        value
            .strip_prefix('0')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or(value)
    };
    let hour = component(&captures["hour"]);
    match captures.name("minute").map(|m| component(m.as_str())) {
        Some(minute) if minute != "0" => format!("{hour}時{minute}分"),
        _ => format!("{hour}時"),
    }
}

fn times(text: &str) -> Vec<String> {
    let text = unified_times(text);
    TIME.captures_iter(&text)
        .filter(|captures| captures.name("other").is_none())
        .map(|captures| time_value(&captures))
        .collect()
}

/// 時刻が始まりか終わりか（役目、強い語で決まったか）。始まりと終わりの両方の手がかりがある文は決めない。
fn time_role(unit: &Unit) -> Option<(&'static str, bool)> {
    let has = |words: &[&str]| words.iter().any(|word| unit.text.contains(word));
    let decide = |start: bool, end: bool| match (start, end) {
        (true, false) => Some("始まり"),
        (false, true) => Some("終わり"),
        _ => None,
    };
    let (start, end) = (has(START_WORDS), has(END_WORDS));
    if start || end {
        return decide(start, end).map(|role| (role, true));
    }
    // 「午後5時から受付を停止します」「15時から使えません」の「から」は始まりの時刻ではない。
    let negated = unit.tokens.iter().any(|token| {
        matches!(token.pos(0), "助動詞" | "形容詞")
            && matches!(token.dictionary_form(), "ない" | "無い" | "ぬ" | "ず")
    });
    if negated || has(STOP_WORDS) {
        return None;
    }
    let text = unified_times(&unit.text);
    let weak = WEAK_ROLE
        .captures_iter(&text)
        .map(|captures| captures[1].to_owned())
        .collect::<Vec<_>>();
    decide(
        weak.iter().any(|word| word == "から"),
        weak.iter().any(|word| word == "まで"),
    )
    .map(|role| (role, false))
}

/// 時刻が1つずつの書き換えで、24時制で同じ値のまま、始まりの時刻が終わりの時刻に（またはその逆に）
/// 変わったもの（会議は午後2時に始まります。→ 会議の資料の締切は14時です。）。
/// 弱い手がかり（から・まで）どうしの食い違いは言い換えのことが多いので、片方が強い語で決まったときだけ示す。
fn time_role_finding(before: &[&Unit], after: &[&Unit]) -> Option<DiffFinding> {
    fn single<'a>(units: &[&'a Unit]) -> Option<(&'a Unit, String)> {
        let mut found = units
            .iter()
            .flat_map(|unit| times(&unit.text).into_iter().map(move |time| (*unit, time)));
        match (found.next(), found.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }
    let ((old_unit, old_time), (new_unit, new_time)) = (single(before)?, single(after)?);
    if old_time != new_time {
        return None;
    }
    let ((old_role, old_strong), (new_role, new_strong)) =
        (time_role(old_unit)?, time_role(new_unit)?);
    if old_role == new_role || !(old_strong || new_strong) {
        return None;
    }
    let raw = |unit: &Unit| {
        RAW_TIME
            .find(&unit.text)
            .map_or_else(|| old_time.clone(), |found| found.as_str().to_owned())
    };
    Some(finding(
        "number_changed",
        "warn",
        &[old_unit],
        &[new_unit],
        format!(
            "時刻「{}」が「{old_role}」の時刻から、「{}」の「{new_role}」の時刻に変わりました。値が同じでも、始まりと終わりのどちらの時刻かが原文と同じか確認してください。",
            raw(old_unit),
            raw(new_unit)
        ),
    ))
}

// 符号を語で言い換えたとみなす、負の向きの語（▲3% → 3%減、▲120万円 → 120万円の赤字）。
static NEGATIVE_DIRECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"減|下落|低下|下が|下回|赤字|不足|割引|値引|マイナス|損失|目減り")
        .expect("valid negative direction regex")
});
// 境目の語。同じ向きの「以上」と「超」、「以下」と「未満」の行き来は境目の検査（boundary_changed）で示す。
const BOUNDARY_QUALIFIERS: [(&str, &str); 4] = [
    ("以上", "下限"),
    ("超", "下限"),
    ("以下", "上限"),
    ("未満", "上限"),
];
// 数のすぐあとの境目の動詞（2秒を超えたら、8GBを超えない、上限に達する）。
// 打ち消しと禁止の「超えない」「超えてはいけない」は、その値を含む上限として読む。
static BOUNDARY_VERB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:を|が|に|も)?(?:",
        r"(?P<upper>(?:超え|越え)(?:ない|ず|ぬ|ません|ては(?:いけ|なら|だめ|駄目)|られな|られません|ること(?:の|は|が)?(?:な|あり(?:得|え|ません)|ございません))|下回)",
        r"|(?P<lower>超え|越え|超す|上回|達))",
    ))
    .expect("valid boundary verb regex")
});

fn boundary_side(value: &str) -> (&str, Option<&'static str>) {
    BOUNDARY_QUALIFIERS
        .iter()
        .find_map(|(word, side)| value.strip_suffix(word).map(|base| (base, Some(*side))))
        .unwrap_or((value, None))
}

/// 値の変化ではない言い直しを、消えた値と増えた値の組から外す。
/// - 境目の語だけが違う同じ値（18歳未満 → 18歳以下、2秒を超えたら → 2秒以上なら、8GBを超えない → 8GB以下）。
///   向きの逆転（以上 → 以下）は値の変化として残す。
/// - ▲・△の符号を負の向きの語で言い直した値（▲3% → 3%減）。
fn drop_restated_pairs(
    lost: &mut Vec<String>,
    added: &mut Vec<String>,
    before_text: &str,
    after_text: &str,
) {
    // 値のすぐあとの境目の動詞が示す向き。
    let verb_side = |text: &str, value: &str| {
        let text = normalize_number(text);
        text.match_indices(value).find_map(|(index, _)| {
            BOUNDARY_VERB
                .captures(&text[index + value.len()..])
                .map(|captures| {
                    if captures.name("upper").is_some() {
                        "上限"
                    } else {
                        "下限"
                    }
                })
        })
    };
    let negative_words = |text: &str| NEGATIVE_DIRECTION.find_iter(text).count();
    let restated = |old: &str, new: &str| {
        let ((old_base, old_side), (new_base, new_side)) = (boundary_side(old), boundary_side(new));
        let boundary = old_base == new_base
            && match (old_side, new_side) {
                (Some(old_side), Some(new_side)) => old_side == new_side,
                (None, Some(new_side)) => verb_side(before_text, old) == Some(new_side),
                (Some(old_side), None) => verb_side(after_text, new) == Some(old_side),
                (None, None) => false,
            };
        let sign = |signed: &str, plain: &str, signed_text: &str, plain_text: &str| {
            signed.strip_prefix('-') == Some(plain)
                && negative_words(plain_text) > negative_words(signed_text)
        };
        boundary
            || sign(old, new, before_text, after_text)
            || sign(new, old, after_text, before_text)
    };
    let mut index = 0;
    while index < lost.len() {
        if let Some(position) = added.iter().position(|new| restated(&lost[index], new)) {
            lost.remove(index);
            added.remove(position);
        } else {
            index += 1;
        }
    }
}

// 識別子。コード片、URL、英数字の語を大文字小文字を区別して比べる。
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z_][A-Za-z0-9_]*(?:[.\-/:+][A-Za-z0-9_]+)*").expect("valid identifier regex")
});

pub(super) fn identifiers(raw: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut remaining = raw.to_owned();
    for range in inline_code_ranges(raw) {
        found.push(raw[range.clone()].trim_matches('`').to_owned());
        remaining.replace_range(range.clone(), &" ".repeat(range.len()));
    }
    remaining = URL
        .replace_all(&remaining, |captures: &regex::Captures<'_>| {
            found.push(captures[0].to_owned());
            " ".repeat(captures[0].len())
        })
        .into_owned();
    // 英語の普通の単語（Markdown、Python）は内容語として比べ、ここでは略語・バージョン・
    // フラグ・ファイル名のように数字や記号を含む語と大文字だけの語を見る。
    found.extend(
        IDENTIFIER
            .find_iter(&remaining)
            .map(|found| found.as_str())
            .filter(|identifier| {
                identifier.chars().count() >= 2
                    && (identifier.chars().any(|ch| !ch.is_ascii_alphabetic())
                        || identifier.chars().all(|ch| ch.is_ascii_uppercase())
                        || identifier.chars().skip(1).any(|ch| ch.is_ascii_uppercase()))
            })
            .map(str::to_owned),
    );
    found
}

pub(super) fn identifier_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let (lost, added) = multiset_diff(
        &identifiers(&block_raw(before)),
        &identifiers(&block_raw(after)),
    );
    findings.extend(item_change("identifier_changed", "warn", before, after, &lost, &added, |lost, added| {
        format!(
            "コード片・URL・英数字の語が変わりました。消えた語: {lost} / 増えた語: {added}。名前、フラグ、バージョンを書き換えていないか確認してください。"
        )
    }));
}

// 引用符の中身。引用を外しただけで本文に同じ文字列が残る場合は数えない。
static QUOTATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"「([^「」\n]+)」|『([^『』\n]+)』").expect("valid quotation regex")
});

fn quotations(raw: &str) -> Vec<String> {
    QUOTATION
        .captures_iter(raw)
        .filter_map(|captures| captures.get(1).or_else(|| captures.get(2)))
        .map(|found| crate::text::without_emphasis(found.as_str()))
        .collect()
}

pub(super) fn quotation_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let before_raw = crate::text::without_emphasis(&block_raw(before));
    let after_raw = crate::text::without_emphasis(&block_raw(after));
    let (lost, added) = multiset_diff(&quotations(&before_raw), &quotations(&after_raw));
    let lost = lost
        .into_iter()
        .filter(|quote| !after_raw.contains(quote.as_str()))
        .collect::<Vec<_>>();
    let added = added
        .into_iter()
        .filter(|quote| !before_raw.contains(quote.as_str()))
        .collect::<Vec<_>>();
    findings.extend(item_change("quotation_changed", "warn", before, after, &lost, &added, |lost, added| {
        format!(
            "かぎ括弧の中身が変わりました。消えた引用: {lost} / 増えた引用: {added}。発言や用語の引用なら、原文のまま残してください。"
        )
    }));
}

// 引用の印。脚注・番号・著者と年の括弧・注番号。
static CITATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\[\^?[0-9A-Za-z_\-]{1,12}\]|",
        r"[（(][^（）()0-9\n]{1,30}[,，、 ] ?(?:et al\.?,? ?)?[0-9]{4}[a-z]?[）)]|",
        r"[注※][0-9０-９]+",
    ))
    .expect("valid citation regex")
});

fn citations(raw: &str) -> Vec<String> {
    CITATION
        .find_iter(raw)
        .filter(|found| {
            !found.as_str().starts_with('[') || !raw[found.end()..].starts_with(['(', ':', '（'])
        })
        .map(|found| found.as_str().to_owned())
        .collect()
}

pub(super) fn citation_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let (lost, added) = multiset_diff(
        &citations(&block_raw(before)),
        &citations(&block_raw(after)),
    );
    findings.extend(item_change("citation_changed", "warn", before, after, &lost, &added, |lost, added| {
        format!(
            "引用や注の印が変わりました。消えた印: {lost} / 増えた印: {added}。出典の対応が崩れていないか確認してください。"
        )
    }));
}
