//! 語の族: 原文・記録・確認を、正式な文書や制度の語（正本・台帳・ゲート）で大きく呼ぶ言い回し
//! （`inflated_role_word`）。
//!
//! 仮説: 「設定ファイルを正本にする」「判断台帳に書く」「CIのゲートで止める」は、参照するファイル・
//! 記録・確認という役割を、法律文書・会計・設備の語で呼び、元にない唯一性や強制力を足す。
//! 文字列ではなく形態素で語を取るのは、Sudachiが「住民基本台帳」「ナビゲート」「ゲートウェイ」を
//! 1語として返し、「不正本文」を「不正／本文」に分けるので、複合語の一部を巻き込まないため。
//! 正式な文書・会計や行政の台帳・設備や回路のゲートは、前の語と同じ文の語で除く。
//! 「正本」の指摘文は、nuits_jpさんの「なぜ正本という表現は好ましくないか」（Zenn、2026-12-24）に従い、
//! 言い換えの語ではなく、対象の名前と、編集・生成・食い違いの扱いを書くよう求める。
//! 「契約」（決まりを契約と呼ぶ形）は、設計の「契約による設計」やデータの契約と形で区別できないので扱わない。

use crate::morphology::Morpheme;

use super::Finding;
use super::morph::{TokenizedSentence, contains_any};

/// 正本を正式な文書の区別として使う文脈（判決の正本、契約書の正本と副本）。
const OFFICIAL_DOCUMENT_WORDS: &[&str] = &[
    "副本",
    "謄本",
    "抄本",
    "原本",
    "判決",
    "契約書",
    "登記",
    "戸籍",
    "公正証書",
    "証書",
    "送達",
    "裁判所",
    "訴状",
    "調書",
    "署名",
    "押印",
    "条約",
    "写し",
];

/// 台帳を会計・行政・資産の帳簿として使う前の語（固定資産台帳、顧客台帳）。
const LEDGER_OWNERS: &[&str] = &[
    "資産",
    "会計",
    "課税",
    "土地",
    "家屋",
    "備品",
    "登記",
    "顧客",
    "会員",
    "社員",
    "職員",
    "在庫",
    "売掛",
    "買掛",
    "株主",
    "取引",
    "物品",
    "契約",
    "車両",
    "機器",
    "設備",
    "図書",
    "物件",
    "地番",
    "名寄せ",
];

/// 台帳を帳簿として使う文脈の語。
const LEDGER_CONTEXT_WORDS: &[&str] = &[
    "経理",
    "会計",
    "簿記",
    "仕訳",
    "勘定",
    "税務",
    "役所",
    "自治体",
    "行政",
    "住民",
    "登記",
    "資産",
    "固定資産",
    "在庫",
    "棚卸",
    "備品",
    "売上",
    "請求",
    "顧客",
    "取引先",
];

/// 判断・作業の記録を指す台帳の、前の語や同じ文の語（判断台帳、理由を台帳に書く）。
const DECISION_RECORD_WORDS: &[&str] = &[
    "判断", "成果", "指摘", "決定", "判定", "修正", "推敲", "課題", "方針", "理由", "残す", "直す",
    "周回", "検出", "finding",
];

/// 設備・回路・競技のゲートを作る前後の語（搭乗ゲート、論理ゲート、ゲート電極）。
const LITERAL_GATE_NEIGHBORS: &[&str] = &[
    "搭乗",
    "改札",
    "入場",
    "出口",
    "正面",
    "駐車",
    "料金",
    "自動",
    "電動",
    "論理",
    "量子",
    "品質",
    "ステージ",
    "フェーズ",
    "電極",
    "電圧",
    "酸化",
    "絶縁",
    "イン",
    "NAND",
    "AND",
    "OR",
    "NOR",
    "XOR",
    "NOT",
];

/// 設備・回路・競技としてのゲートの文脈。
const LITERAL_GATE_CONTEXT_WORDS: &[&str] = &[
    "空港",
    "駅",
    "改札",
    "駐車場",
    "回路",
    "トランジスタ",
    "半導体",
    "競馬",
    "出走",
    "ダム",
    "水門",
    "門扉",
    "会場",
    "遊園地",
    "通行",
];

/// 確かめる役割の語ごとの、指摘の本文。
fn role_word_detail(tokens: &[Morpheme], index: usize) -> Option<&'static str> {
    let token = &tokens[index];
    if token.pos(0) != "名詞" {
        return None;
    }
    let previous = index.checked_sub(1).map(|previous| &tokens[previous]);
    let next = tokens.get(index + 1);
    let neighbor_in = |words: &[&str]| {
        previous
            .into_iter()
            .chain(next)
            .any(|neighbor| words.contains(&neighbor.dictionary_form()))
    };
    match token.surface.as_str() {
        "正本" if !contains_any(tokens, OFFICIAL_DOCUMENT_WORDS) => Some(
            "文書やファイルを「正本」と呼ぶと、どれを指すかと、その扱いの決まりが文から消えます。判決や契約書の正本でなければ、対象をファイル名や文書名で書き、何を直接編集するか、何をそこから生成するか、食い違ったときにどちらを直すかを書けるか確認してください。決まっていない点は未決定と書きます。「原文」「参照元」へ言い換えるだけでは、同じ情報が欠けたままです",
        ),
        "台帳"
            if !previous
                .is_some_and(|previous| LEDGER_OWNERS.contains(&previous.dictionary_form()))
                && !contains_any(tokens, LEDGER_CONTEXT_WORDS)
                && contains_any(tokens, DECISION_RECORD_WORDS) =>
        {
            Some(
                "判断や作業の記録を「台帳」と呼んでいます。会計・行政・資産の台帳でなければ、「記録」「一覧」「表」など実際の形の語で書けるか確認してください",
            )
        }
        "ゲート"
            if !neighbor_in(LITERAL_GATE_NEIGHBORS)
                && !previous.is_some_and(|previous| previous.pos(1) == "数詞")
                && !contains_any(tokens, LITERAL_GATE_CONTEXT_WORDS) =>
        {
            Some(
                "確認の手順を「ゲート」と呼んでいます。品質ゲートのように工程を止める基準として決まった名前でなければ、「確認」「チェック」「合否の基準」など、何をどう確かめるかを書けるか確認してください",
            )
        }
        _ => None,
    }
}

fn in_quote(sentence: &TokenizedSentence, start: usize, end: usize) -> bool {
    crate::markup::quotation_ranges(&sentence.text)
        .iter()
        .any(|range| range.start < end && start < range.end)
}

// nwiizo-coding-style: 語の採否は原稿全体で一度決めるので、語ごとに最初の箇所へ対応行をまとめる。
pub(super) fn findings<'a>(
    sentences: impl IntoIterator<Item = &'a TokenizedSentence>,
    raw_lines: &[&str],
) -> Vec<Finding> {
    // 段落と見出し・箇条書きを合わせて受け取るので、最初の箇所が文書の先頭側になるよう並べ直す。
    let mut sentences = sentences.into_iter().collect::<Vec<_>>();
    sentences.sort_by_key(|sentence| (sentence.line, sentence.line_byte_start));
    let mut findings: Vec<Finding> = Vec::new();
    for sentence in sentences {
        for (index, token) in sentence.tokens.iter().enumerate() {
            let Some(detail) = role_word_detail(&sentence.tokens, index) else {
                continue;
            };
            // 「正本」とかぎ括弧で語そのものを話題にする文は、語の言い換えを求めない。
            if in_quote(sentence, token.byte_start, token.byte_end) {
                continue;
            }
            if let Some(finding) = findings.iter_mut().find(|finding| finding.detail == detail) {
                let lines = finding.related_lines.get_or_insert_with(Vec::new);
                if !lines.contains(&sentence.line) {
                    lines.push(sentence.line);
                }
                continue;
            }
            let mut finding = sentence.info_finding(
                raw_lines,
                token.byte_start..token.byte_end,
                "inflated_role_word",
                detail,
            );
            finding.related_lines = Some(vec![sentence.line]);
            findings.push(finding);
        }
    }
    findings
}
