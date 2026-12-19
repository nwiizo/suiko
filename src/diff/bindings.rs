//! 語の結び付きの入れ替わり: 誰が誰に何をしたか、どの項目にどの値が付くか。
//! 語と値の集まりは同じまま、結び付きだけが変わった書き換えは、語や値の増減の照合では見えない。
//! nanaism/yomiyasu（MIT）のdiffが3.3.0〜3.4.1で足した、入れ子の主語と話題ごとの入れ替わりの考え方を、形態素で実装した。

use std::collections::BTreeMap;

use super::negation::{negated_lemmas, negations_in};
use super::units::Unit;
use super::values::numbers;
use super::{DiffFinding, finding};
use crate::morphology::Morpheme;

/// 助詞の役と、その句が掛かる最初の述語。
type Role = (&'static str, String);

fn role_particle(token: &Morpheme) -> Option<&'static str> {
    if token.pos(0) != "助詞" {
        return None;
    }
    match (token.surface.as_str(), token.pos(1)) {
        // 主題の「は」と主語の「が」は、書き換えで行き来しやすいので同じ役とみなす。
        ("が", "格助詞") | ("は", "係助詞") => Some("が"),
        ("を", "格助詞") => Some("を"),
        ("に" | "へ", "格助詞") => Some("に"),
        _ => None,
    }
}

/// 述語（動詞、形容詞、サ変名詞＋する）か。
fn is_predicate(tokens: &[Morpheme], index: usize) -> bool {
    let token = &tokens[index];
    let suru_noun = token.pos(0) == "名詞"
        && token.pos(2) == "サ変可能"
        && tokens
            .get(index + 1)
            .is_some_and(|next| next.dictionary_form() == "する");
    // 「歩くのを見た」の「見る」は非自立可能でも、目的語を取る本動詞。
    let takes_object = index > 0 && tokens[index - 1].surface == "を";
    (matches!(token.pos(0), "動詞" | "形容詞") && (token.pos(1) != "非自立可能" || takes_object))
        || suru_noun
}

/// 助詞のあとで最初に現れる述語の辞書形。
fn following_predicate(tokens: &[Morpheme]) -> Option<String> {
    (0..tokens.len())
        .find(|index| is_predicate(tokens, *index))
        .map(|index| tokens[index].normalized().to_owned())
}

/// 主語（が・は）が掛かる述語の辞書形。あいだに別の主語があれば、その主語の述語を飛ばす。
/// 「部長が新人が発言することをやめさせた」の「部長」は「発言」でなく「やめる」に掛かる。
/// 「AすることとBすることを」のように並べた節も、節ごとの主語と述語を組にして飛ばす。
fn subject_predicate(tokens: &[Morpheme]) -> Option<String> {
    let mut nested = 0usize;
    for index in 0..tokens.len() {
        if role_particle(&tokens[index]) == Some("が") && noun_head(&tokens[..index]).is_some() {
            nested += 1;
        } else if is_predicate(tokens, index) {
            if nested == 0 {
                return Some(tokens[index].normalized().to_owned());
            }
            nested -= 1;
        }
    }
    None
}

fn noun_head(tokens: &[Morpheme]) -> Option<usize> {
    let index = tokens
        .iter()
        .rposition(|token| !matches!(token.pos(0), "接尾辞" | "補助記号"))?;
    let head = &tokens[index];
    (head.pos(0) == "名詞"
        && !matches!(head.pos(1), "数詞")
        && !crate::lint::FORMAL_NOUNS.contains(&head.surface.as_str()))
    .then_some(index)
}

/// 名詞ごとの役。同じ名詞が2回以上出る文は、どの役か決められないので外す。
fn roles(tokens: &[Morpheme]) -> BTreeMap<String, (String, Role)> {
    let mut found = BTreeMap::<String, Vec<(String, Role)>>::new();
    for (index, token) in tokens.iter().enumerate() {
        let Some(particle) = role_particle(token) else {
            continue;
        };
        let predicate = if particle == "が" {
            subject_predicate(&tokens[index + 1..])
        } else {
            following_predicate(&tokens[index + 1..])
        };
        let (Some(head), Some(predicate)) = (noun_head(&tokens[..index]), predicate) else {
            continue;
        };
        // 「開発チーム」と「運用チーム」が末尾の「チーム」だけで同一にならないようにする。
        let prefix = tokens[..head]
            .iter()
            .rev()
            .take_while(|part| matches!(part.pos(0), "名詞" | "接頭辞"))
            .count();
        let phrase = &tokens[head - prefix..=head];
        let form = phrase.iter().map(Morpheme::normalized).collect::<String>();
        let surface = phrase
            .iter()
            .map(|part| part.surface.as_str())
            .collect::<String>();
        found
            .entry(form)
            .or_default()
            .push((surface, (particle, predicate)));
    }
    found
        .into_iter()
        .filter_map(|(form, mut uses)| (uses.len() == 1).then(|| (form, uses.remove(0))))
        .collect()
}

/// 「田中さんが佐藤さんに説明した」→「佐藤さんが田中さんに説明した」、
/// 「部長が承認した案を課長が修正した」→「課長が承認した案を部長が修正した」のように、
/// 2つの名詞の役（助詞と掛かる述語）だけが入れ替わった文。
pub(super) fn role_swap_findings(before: &Unit, after: &Unit, findings: &mut Vec<DiffFinding>) {
    // 受身や使役への変更では「が」「に」と実際の動作主の対応が変わり得る。
    let voice = |unit: &Unit| {
        let mut verbs = 0;
        let mut markers = Vec::new();
        for token in &unit.tokens {
            match (token.pos(0), token.dictionary_form()) {
                ("動詞", _) => verbs += 1,
                ("助動詞", "れる" | "られる") => markers.push((verbs, "受身・可能")),
                ("助動詞", "せる" | "させる") => markers.push((verbs, "使役")),
                _ => {}
            }
        }
        markers
    };
    if !crate::markup::quotation_ranges(&before.text).is_empty()
        || !crate::markup::quotation_ranges(&after.text).is_empty()
        || voice(before) != voice(after)
    {
        return;
    }
    let (before_roles, after_roles) = (roles(&before.tokens), roles(&after.tokens));
    let shared = before_roles
        .keys()
        .filter(|form| after_roles.contains_key(*form))
        .collect::<Vec<_>>();
    let swapped = shared.iter().enumerate().find_map(|(index, left)| {
        let (left_surface, left_before) = &before_roles[*left];
        let left_after = &after_roles[*left].1;
        shared[index + 1..].iter().find_map(|right| {
            let (right_surface, right_before) = &before_roles[*right];
            let right_after = &after_roles[*right].1;
            (left_before != right_before
                && left_before == right_after
                && right_before == left_after)
                .then(|| (left_surface.clone(), right_surface.clone()))
        })
    });
    if let Some((left, right)) = swapped {
        findings.push(finding(
            "role_swapped",
            "warn",
            &[before],
            &[after],
            format!(
                "「{left}」と「{right}」の役（誰が・誰に・何を、どの動作の主か）が入れ替わっています。動作の向きと担当が原文と同じか確認してください。"
            ),
        ));
    }
}

/// 話題（「〜は」「〜では」「〜には」）と、次の話題までの中身。
struct Topic<'a> {
    topic: String,
    unit: &'a Unit,
    body: &'a [Morpheme],
}

/// 文の並びを話題ごとに分ける。話題の語は「の」でつないだ名詞の並び全体（初日の受付）で比べる。
/// 中身が句読点だけの話題（今週は、本番では〜）は、どの中身とも組にしない。
fn topics<'a>(units: &[&'a Unit]) -> Vec<Topic<'a>> {
    let mut found = Vec::new();
    for unit in units {
        let tokens = &unit.tokens;
        let mut marks = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            if token.surface != "は" || token.pos(1) != "係助詞" {
                continue;
            }
            let mut end = index;
            if end > 0
                && matches!(tokens[end - 1].surface.as_str(), "で" | "に" | "へ")
                && tokens[end - 1].pos(1) == "格助詞"
            {
                end -= 1;
            }
            let mut start = end;
            while start > 0 {
                let previous = &tokens[start - 1];
                let joins = matches!(previous.pos(0), "名詞" | "接頭辞" | "接尾辞")
                    || (previous.surface == "の"
                        && previous.pos(1) == "格助詞"
                        && start >= 2
                        && matches!(tokens[start - 2].pos(0), "名詞" | "接尾辞"));
                if !joins {
                    break;
                }
                start -= 1;
            }
            let phrase = &tokens[start..end];
            if phrase.iter().any(|token| {
                token.pos(0) == "名詞"
                    && !crate::lint::FORMAL_NOUNS.contains(&token.surface.as_str())
            }) {
                let topic = phrase
                    .iter()
                    .map(|token| token.surface.as_str())
                    .collect::<String>();
                marks.push((start, index, topic));
            }
        }
        for (position, (_, index, topic)) in marks.iter().enumerate() {
            let end = marks
                .get(position + 1)
                .map_or(tokens.len(), |(start, _, _)| *start);
            let body = &tokens[index + 1..end];
            if body.iter().any(|token| token.pos(0) != "補助記号") {
                found.push(Topic {
                    topic: topic.clone(),
                    unit,
                    body,
                });
            }
        }
    }
    found
}

/// 前後の両方に1度だけ出る話題の、前後の組。
fn shared_topics<'a, 'b>(
    before: &'b [Topic<'a>],
    after: &'b [Topic<'a>],
) -> Vec<(&'b Topic<'a>, &'b Topic<'a>)> {
    let once = |topics: &'b [Topic<'a>], name: &str| {
        let mut matching = topics.iter().filter(|topic| topic.topic == name);
        match (matching.next(), matching.next()) {
            (Some(topic), None) => Some(topic),
            _ => None,
        }
    };
    before
        .iter()
        .filter_map(|old| {
            once(before, &old.topic)?;
            once(after, &old.topic).map(|new| (old, new))
        })
        .collect()
}

// 人を表す敬称。敬称だけの言い換え（さん → 様）は同じ人とみなす。
const HONORIFICS: &[&str] = &[
    "さん",
    "様",
    "さま",
    "氏",
    "先生",
    "くん",
    "君",
    "ちゃん",
    "殿",
];

/// 中身にある人（敬称の前の名詞の並び）の名前。
fn persons(body: &[Morpheme]) -> Vec<String> {
    let mut found = Vec::new();
    for (index, token) in body.iter().enumerate() {
        if !HONORIFICS.contains(&token.surface.as_str())
            || !matches!(token.pos(0), "接尾辞" | "名詞")
        {
            continue;
        }
        let start = body[..index]
            .iter()
            .rposition(|token| token.pos(0) != "名詞")
            .map_or(0, |position| position + 1);
        if start < index {
            found.push(
                body[start..index]
                    .iter()
                    .map(|token| token.surface.as_str())
                    .collect(),
            );
        }
    }
    found
}

/// 同じ人か。名字とフルネームの言い換え（田中 → 田中太郎）も同じ人とみなす。
fn same_person(left: &str, right: &str) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

fn lines_with(findings: &[DiffFinding], categories: &[&str]) -> Vec<usize> {
    findings
        .iter()
        .filter(|finding| categories.contains(&finding.category.as_str()))
        .filter_map(|finding| finding.before_line)
        .collect()
}

fn topic_units<'a>(pairs: &[(&Topic<'a>, &Topic<'a>)], before: bool) -> Vec<&'a Unit> {
    let mut units = Vec::<&Unit>::new();
    for (old, new) in pairs {
        let unit = if before { old.unit } else { new.unit };
        if !units.iter().any(|known| std::ptr::eq(*known, unit)) {
            units.push(unit);
        }
    }
    units
}

/// 「初日の受付は田中さん、二日目は鈴木さん」→「初日の受付は鈴木さん、二日目は田中さん」のように、
/// 話題と組だった人が別の話題と組になった書き換え（2人の入れ替わりと3人以上の巡り）。
/// 文を分けた・まとめた書き換えも、同じ変更の領域の中で話題ごとに比べる。
pub(super) fn person_swap_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let (old_topics, new_topics) = (topics(before), topics(after));
    let pairs = shared_topics(&old_topics, &new_topics)
        .into_iter()
        .map(|(old, new)| (old, new, persons(old.body), persons(new.body)))
        .filter(|(_, _, old, new)| !old.is_empty() && !new.is_empty())
        .collect::<Vec<_>>();
    // 話題ごとに、外れた人と加わった人。両方にいる人（午前も午後も田中さん）は比べない。
    let missing = |people: &[String], others: &[String]| {
        people
            .iter()
            .filter(|name| !others.iter().any(|other| same_person(name, other)))
            .cloned()
            .collect::<Vec<_>>()
    };
    let changed = pairs
        .iter()
        .map(|(old, new, before_people, after_people)| {
            (
                old,
                new,
                before_people,
                after_people,
                missing(before_people, after_people),
                missing(after_people, before_people),
            )
        })
        .filter(|(_, _, _, _, removed, added)| !removed.is_empty() || !added.is_empty())
        .collect::<Vec<_>>();
    let gather = |added_side: bool| {
        changed
            .iter()
            .flat_map(|(_, _, _, _, removed, added)| {
                if added_side {
                    added.clone()
                } else {
                    removed.clone()
                }
            })
            .collect::<Vec<_>>()
    };
    let (removed, added) = (gather(false), gather(true));
    // 2つの話題から同じ人が外れた書き換えは、どの話題の人か決められない。
    let ambiguous = removed.iter().enumerate().any(|(index, left)| {
        removed[index + 1..]
            .iter()
            .any(|right| same_person(left, right))
    });
    let same_people = removed.len() == added.len()
        && removed
            .iter()
            .all(|name| added.iter().any(|other| same_person(name, other)));
    if changed.len() < 2 || ambiguous || !same_people {
        return;
    }
    let topic_pairs = changed
        .iter()
        .map(|(old, new, ..)| (**old, **new))
        .collect::<Vec<_>>();
    let (old_units, new_units) = (
        topic_units(&topic_pairs, true),
        topic_units(&topic_pairs, false),
    );
    // 「が」「を」や役の入れ替わりとして全部の文に出ていれば重ねない。
    let reported = lines_with(findings, &["role_swapped", "subject_object_swapped"]);
    if old_units.iter().all(|unit| reported.contains(&unit.line)) {
        return;
    }
    let detail = changed
        .iter()
        .map(|(old, _, before_people, after_people, ..)| {
            format!(
                "「{}」は{}→{}",
                old.topic,
                before_people.join("・"),
                after_people.join("・")
            )
        })
        .collect::<Vec<_>>()
        .join("、");
    findings.push(finding(
        "person_swapped",
        "warn",
        &old_units,
        &new_units,
        format!(
            "話題ごとの人の組み合わせが変わりました（{detail}）。担当や役割の割り当てが原文と同じか確認してください。"
        ),
    ));
}

/// 「本番では旧版を使わず、検証では新版を使う」→「本番では旧版を使う。検証では新版を使わない」のように、
/// ある話題の中身から否定が消え、別の話題の中身に否定が増えた書き換え。
/// 否定の位置を保った文の分割・結合と、話題の順の入れ替えは示さない。
pub(super) fn negation_move_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    let (old_topics, new_topics) = (topics(before), topics(after));
    let negated = |topic: &Topic| negations_in(topic.unit, topic.body) % 2 == 1;
    let pairs = shared_topics(&old_topics, &new_topics);
    let lost = pairs
        .iter()
        .filter(|(old, new)| negated(old) && !negated(new))
        .collect::<Vec<_>>();
    let gained = pairs
        .iter()
        .filter(|(old, new)| !negated(old) && negated(new))
        .collect::<Vec<_>>();
    // 話題から消えた否定の語が、比べた話題の外（分けた文など）に打ち消したまま残っていれば、
    // 否定は移っていない（本流の処理を止めずに、を別の文に分けた）。
    let mut elsewhere = after
        .iter()
        .flat_map(|unit| negated_lemmas(unit, &unit.tokens))
        .collect::<Vec<_>>();
    for (_, new) in &pairs {
        for word in negated_lemmas(new.unit, new.body) {
            if let Some(position) = elsewhere.iter().position(|known| *known == word) {
                elsewhere.remove(position);
            }
        }
    }
    let lost = lost
        .into_iter()
        .filter(|(old, _)| {
            let words = negated_lemmas(old.unit, old.body);
            words.is_empty() || !words.iter().all(|word| elsewhere.contains(word))
        })
        .collect::<Vec<_>>();
    let (Some(lost_pair), Some(gained_pair)) = (lost.first(), gained.first()) else {
        return;
    };
    let topic_pairs = [**lost_pair, **gained_pair];
    let (old_units, new_units) = (
        topic_units(&topic_pairs, true),
        topic_units(&topic_pairs, false),
    );
    let reported = lines_with(findings, &["negation_changed"]);
    if old_units.iter().all(|unit| reported.contains(&unit.line)) {
        return;
    }
    findings.push(finding(
        "negation_moved",
        "warn",
        &old_units,
        &new_units,
        format!(
            "否定が「{}」の話題から「{}」の話題へ移りました。どの場合に何をしないのかが原文と同じか確認してください。",
            lost_pair.0.topic, gained_pair.0.topic
        ),
    ));
}

/// 名前の語の形。英数字の語は表層のまま比べる（Team を チーム、A を a と読み替えない）。
fn name_form(token: &Morpheme) -> &str {
    if token.surface.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        &token.surface
    } else {
        token.normalized()
    }
}

/// 句の項目の名前。主題の助詞（は・が）か時間割の「：」の前にある名詞の並び全体で、
/// 「の」でつないだ名詞（保護者のみなさん）、空白でつないだ英数字の名前（Team A）、
/// 太字の記号を外したあとの空白（**小学生**は）も名前に含める。
/// 名前の取り方が狭いと、2つの項目が同じ名前（みなさん）になるか名前が取れず、入れ替えを見分けられない。
fn item_name(clause: &[Morpheme], marker: usize) -> Option<String> {
    let colon = matches!(clause[marker].surface.as_str(), "：" | ":");
    if !colon && role_particle(&clause[marker]) != Some("が") {
        return None;
    }
    let blank = |token: &Morpheme| token.pos(0) == "空白" || token.surface.trim().is_empty();
    let name_part =
        |token: &Morpheme| matches!(token.pos(0), "名詞" | "接頭辞" | "接尾辞" | "代名詞");
    let mut end = marker;
    while end > 0 && blank(&clause[end - 1]) {
        end -= 1;
    }
    noun_head(&clause[..end])?;
    let mut start = end;
    while start > 0 {
        let previous = &clause[start - 1];
        let between = |offset: usize| start >= offset && name_part(&clause[start - offset]);
        let joins = name_part(previous)
            || (blank(previous) && between(2))
            || (previous.surface == "の" && previous.pos(1) == "格助詞" && between(2));
        if !joins {
            break;
        }
        start -= 1;
    }
    let phrase = clause[start..end]
        .iter()
        .filter(|token| !blank(token))
        .collect::<Vec<_>>();
    // 「午後3時：受付」のように時刻を名前に取った時間割は、値と名前を分けられない。
    if colon && phrase.iter().any(|token| token.pos(1) == "数詞") {
        return None;
    }
    let name = phrase
        .iter()
        .map(|token| name_form(token))
        .collect::<Vec<_>>();
    // 英数字の語どうしの空白は名前の一部（Team A）として残す。
    let mut joined = String::new();
    for (index, part) in name.iter().enumerate() {
        let ascii = |text: &str| text.chars().all(|ch| ch.is_ascii_alphanumeric());
        if index > 0 && ascii(part) && ascii(name[index - 1]) {
            joined.push(' ');
        }
        joined.push_str(part);
    }
    Some(joined)
}

/// 読点・句点で区切った句ごとの、項目の名前と値。名前か値のない句は外す。
fn topic_values(tokens: &[Morpheme]) -> Vec<(String, Vec<String>)> {
    let mut clauses = Vec::new();
    for clause in tokens.split(|token| matches!(token.surface.as_str(), "、" | "，" | "。")) {
        // 「Aプラン」「Bプラン」を分けるため、名前は助詞の前の名詞の並び全体で比べる。
        let topic = (0..clause.len()).find_map(|index| item_name(clause, index));
        let text = clause
            .iter()
            .map(|token| token.surface.as_str())
            .collect::<String>();
        let mut values = numbers(&text);
        values.sort();
        if let Some(topic) = topic
            && !values.is_empty()
        {
            clauses.push((topic, values));
        }
    }
    clauses
}

/// 「小学生は午後3時から、中学生は午後6時から」→「小学生は18時から、中学生は15時から」のように、
/// 項目と値の集まりは同じまま、どの項目にどの値が付くかが変わった文。
/// 文を分けた・まとめた書き換え（会議は午後3時です。懇親会は午後6時です。→ 会議は18時、懇親会は15時です。）は、
/// 領域の文をまとめて渡す。
pub(super) fn value_swap_findings(
    before: &[&Unit],
    after: &[&Unit],
    findings: &mut Vec<DiffFinding>,
) {
    // 文の組ごとの照合で示した入れ替えを、領域全体の照合で重ねて示さない。
    let reported = lines_with(findings, &["value_swapped"]);
    if before.len() + after.len() > 2 && before.iter().any(|unit| reported.contains(&unit.line)) {
        return;
    }
    let clauses = |units: &[&Unit]| {
        units
            .iter()
            .flat_map(|unit| topic_values(&unit.tokens))
            .collect::<Vec<_>>()
    };
    let (before_clauses, after_clauses) = (clauses(before), clauses(after));
    if before_clauses.len() < 2 {
        return;
    }
    fn as_map(clauses: &[(String, Vec<String>)]) -> Option<BTreeMap<&str, &[String]>> {
        let mut map = BTreeMap::new();
        for (topic, values) in clauses {
            // 同じ主題が2回出る文は、どちらの値か決められない。
            if map.insert(topic.as_str(), values.as_slice()).is_some() {
                return None;
            }
        }
        Some(map)
    }
    fn all_values<'a>(map: &BTreeMap<&str, &'a [String]>) -> Vec<&'a String> {
        let mut values = map
            .values()
            .flat_map(|values| values.iter())
            .collect::<Vec<_>>();
        values.sort();
        values
    }
    let (Some(before_map), Some(after_map)) = (as_map(&before_clauses), as_map(&after_clauses))
    else {
        return;
    };
    // 項目の集まりと値の集まりが同じときだけ見る。値そのものの増減はnumber_changedが示す。
    if before_map.keys().ne(after_map.keys()) || all_values(&before_map) != all_values(&after_map) {
        return;
    }
    let moved = before_map
        .iter()
        .filter(|(topic, values)| after_map[*topic] != **values)
        .map(|(topic, _)| format!("「{topic}」"))
        .collect::<Vec<_>>();
    if moved.len() < 2 {
        return;
    }
    findings.push(finding(
        "value_swapped",
        "warn",
        before,
        after,
        format!(
            "{}に付く値が入れ替わっています。値の集まりは同じでも、どの項目の値かが原文と同じか確認してください。",
            moved.join("・")
        ),
    ));
}
