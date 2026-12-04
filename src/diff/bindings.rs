//! 語の結び付きの入れ替わり: 誰が誰に何をしたか、どの項目にどの値が付くか。
//! 語と値の集まりは同じまま、結び付きだけが変わった書き換えは、語や値の増減の照合では見えない。
//! nanaism/yomiyasu（MIT）のdiffが3.3.0〜3.4.1で足した、入れ子の主語と話題ごとの入れ替わりの考え方を、形態素で実装した。

use std::collections::BTreeMap;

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
        ("に", "格助詞") => Some("に"),
        _ => None,
    }
}

/// 助詞のあとで最初に現れる述語（動詞、形容詞、サ変名詞＋する）の辞書形。
fn following_predicate(tokens: &[Morpheme]) -> Option<String> {
    tokens.iter().enumerate().find_map(|(index, token)| {
        let suru_noun = token.pos(0) == "名詞"
            && token.pos(2) == "サ変可能"
            && tokens
                .get(index + 1)
                .is_some_and(|next| next.dictionary_form() == "する");
        let predicate = (matches!(token.pos(0), "動詞" | "形容詞") && token.pos(1) != "非自立可能")
            || suru_noun;
        predicate.then(|| token.normalized().to_owned())
    })
}

fn noun_head(tokens: &[Morpheme]) -> Option<&Morpheme> {
    let head = tokens
        .iter()
        .rev()
        .find(|token| !matches!(token.pos(0), "接尾辞" | "補助記号"))?;
    (head.pos(0) == "名詞"
        && !matches!(head.pos(1), "数詞")
        && !crate::lint::FORMAL_NOUNS.contains(&head.surface.as_str()))
    .then_some(head)
}

/// 名詞ごとの役。同じ名詞が2回以上出る文は、どの役か決められないので外す。
fn roles(tokens: &[Morpheme]) -> BTreeMap<String, (String, Role)> {
    let mut found = BTreeMap::<String, Vec<(String, Role)>>::new();
    for (index, token) in tokens.iter().enumerate() {
        let Some(particle) = role_particle(token) else {
            continue;
        };
        let (Some(head), Some(predicate)) = (
            noun_head(&tokens[..index]),
            following_predicate(&tokens[index + 1..]),
        ) else {
            continue;
        };
        found
            .entry(head.normalized().to_owned())
            .or_default()
            .push((head.surface.clone(), (particle, predicate)));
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

/// 読点・句点で区切った句ごとの、主題（は・が）と値。主題か値のない句は外す。
fn topic_values(tokens: &[Morpheme]) -> Vec<(String, Vec<String>)> {
    let mut clauses = Vec::new();
    for clause in tokens.split(|token| matches!(token.surface.as_str(), "、" | "，" | "。")) {
        // 「Aプラン」「Bプラン」を分けるため、主題は助詞の前の名詞の並び全体で比べる。
        let topic = clause.iter().enumerate().find_map(|(index, token)| {
            if role_particle(token) != Some("が") {
                return None;
            }
            noun_head(&clause[..index])?;
            let phrase = clause[..index]
                .iter()
                .rev()
                .take_while(|token| matches!(token.pos(0), "名詞" | "接頭辞" | "接尾辞"))
                .collect::<Vec<_>>();
            Some(
                phrase
                    .iter()
                    .rev()
                    .map(|token| token.normalized())
                    .collect::<String>(),
            )
        });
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
pub(super) fn value_swap_findings(before: &Unit, after: &Unit, findings: &mut Vec<DiffFinding>) {
    let (before_clauses, after_clauses) =
        (topic_values(&before.tokens), topic_values(&after.tokens));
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
        &[before],
        &[after],
        format!(
            "{}に付く値が入れ替わっています。値の集まりは同じでも、どの項目の値かが原文と同じか確認してください。",
            moved.join("・")
        ),
    ));
}
