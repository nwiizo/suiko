//! `suiko diff` の保証の照合: 引き続き使えること・費用がかからないこと・値上げしないことを請け合う句も保証として扱い、
//! 相手を替えた推敲を示す。原文の1つの句は推敲後の1つの句にだけ対応付ける。
//! 例文はnanaism/yomiyasu（MIT）3.5.0の保証の表をもとにした合成の文。

use suiko::{diff, morphology::Morphology};

const KEPT: &str = "引き続きご利用いただけます。";
const FREE: &str = "追加の費用は発生いたしません。";

/// warn以上の候補の分類。
fn warnings(before: &str, after: &str, morphology: &Morphology) -> Vec<String> {
    diff::compare(&format!("{before}\n"), &format!("{after}\n"), morphology)
        .unwrap()
        .findings
        .into_iter()
        .filter(|finding| finding.severity != "info")
        .map(|finding| finding.category)
        .collect()
}

/// 相手の語と句から、1行ずつの文書を作る。
fn lines(items: &[(&str, &str)]) -> String {
    items
        .iter()
        .map(|(target, phrase)| format!("{target}{phrase}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn assert_promise(cases: &[(String, String)], morphology: &Morphology) {
    for (before, after) in cases {
        let found = warnings(before, after, morphology);
        assert!(
            found.iter().any(|name| name == "promise_added"),
            "{before} → {after} {found:?}"
        );
    }
}

fn assert_quiet(cases: &[(String, String)], morphology: &Morphology) {
    for (before, after) in cases {
        let found = warnings(before, after, morphology);
        assert!(found.is_empty(), "{before} → {after} {found:?}");
    }
}

fn pair(before: &[(&str, &str)], after: &[(&str, &str)]) -> (String, String) {
    (lines(before), lines(after))
}

#[test]
fn assurances_moved_to_a_new_target_are_promise_changes() {
    let morphology = Morphology::new().unwrap();
    assert_promise(
        &[
            pair(
                &[("Free プランは", KEPT), ("Basic プランは", KEPT)],
                &[("Free プランは", KEPT), ("Free Plus プランは", KEPT)],
            ),
            pair(
                &[("Free プランは", FREE), ("Basic プランは", FREE)],
                &[("Free プランは", FREE), ("Free Plus プランは", FREE)],
            ),
            pair(
                &[
                    ("Free プランは", KEPT),
                    ("Basic プランは", KEPT),
                    ("Pro プランは", KEPT),
                ],
                &[
                    ("Free プランは", KEPT),
                    ("Basic プランは", KEPT),
                    ("Free Plus プランは", KEPT),
                ],
            ),
            // 英数字を足した名前（旧プランA、Basic Plus）は、たいてい別の製品や区分を指す。
            pair(
                &[("旧プランの利用者は", KEPT), ("新プランの利用者は", KEPT)],
                &[("旧プランAの利用者は", KEPT), ("新プランの利用者は", KEPT)],
            ),
            pair(
                &[("Free プランは", KEPT), ("Basic プランは", KEPT)],
                &[("Free プランは", KEPT), ("Basic Plus プランは", KEPT)],
            ),
            (
                "旧プランの料金は値上げしません。".to_owned(),
                "新プランの料金は値上げしません。".to_owned(),
            ),
            (
                "会員の方は送料が無料です。".to_owned(),
                "全員の送料が無料です。".to_owned(),
            ),
        ],
        &morphology,
    );
}

#[test]
fn one_original_assurance_covers_only_one_rewritten_assurance() {
    let morphology = Morphology::new().unwrap();
    // 原文の「法人のお客様」の句が、推敲後の「法人のお客様」と「法人会員のお客様」の両方を打ち消さない。
    assert_promise(
        &[
            pair(
                &[("法人のお客様は", KEPT), ("個人のお客様は", KEPT)],
                &[("法人のお客様は", KEPT), ("法人会員のお客様は", KEPT)],
            ),
            pair(
                &[
                    ("Free プランのユーザーは", KEPT),
                    ("Basic プランのユーザーは", KEPT),
                ],
                &[
                    ("Free プランのお客様は", KEPT),
                    ("Free プランのお客様は", KEPT),
                ],
            ),
            pair(
                &[("Free プランは", KEPT), ("", ""), ("Basic プランは", KEPT)],
                &[
                    ("Free プランは", KEPT),
                    ("", ""),
                    ("Free Plus プランは", KEPT),
                ],
            ),
        ],
        &morphology,
    );
    // 並べ替え、読点の追加、表記だけの言い換えは、どの句も原文の1つの句と対応する。
    assert_quiet(
        &[
            pair(
                &[("Free プランは", KEPT), ("Basic プランは", KEPT)],
                &[("Basic プランは", KEPT), ("Free プランは", KEPT)],
            ),
            pair(
                &[("Free プランは", KEPT), ("Basic プランは", KEPT)],
                &[("Free プランは、", KEPT), ("Basic プランは、", KEPT)],
            ),
            pair(
                &[("法人のお客様は", KEPT), ("個人のお客様は", KEPT)],
                &[("法人のお客さまは", KEPT), ("個人のお客さまは", KEPT)],
            ),
            pair(
                &[("当社の製品は", KEPT), ("当社のサービスは", KEPT)],
                &[("弊社の製品は", KEPT), ("弊社のサービスは", KEPT)],
            ),
            pair(
                &[("料金は", "無料です。"), ("サポートも", "無料です。")],
                &[("サポートも", "無料です。"), ("料金は", "無料です。")],
            ),
        ],
        &morphology,
    );
}

#[test]
fn customer_rewritten_as_user_widens_the_target() {
    let morphology = Morphology::new().unwrap();
    // お客様は契約した相手、ユーザーは使う人全体で、約束の届く範囲が広がることがある。
    assert_promise(
        &[
            pair(&[("お客様は", KEPT)], &[("ユーザーは", KEPT)]),
            pair(&[("顧客は", KEPT)], &[("ユーザーは", KEPT)]),
            pair(&[("カスタマーは", KEPT)], &[("ユーザーは", KEPT)]),
            pair(&[("お客様は", KEPT)], &[("利用者は", KEPT)]),
            pair(&[("お客様は", FREE)], &[("利用者は", FREE)]),
            pair(&[("顧客は", FREE)], &[("ユーザーは", FREE)]),
        ],
        &morphology,
    );
    // 使う人をお客様に上げる推敲、同じ側の言い換え、複合語・修飾・主題の中の語は、相手を替えていない。
    assert_quiet(
        &[
            pair(&[("ユーザーは", KEPT)], &[("お客様は", KEPT)]),
            pair(&[("ユーザーは", KEPT)], &[("カスタマーは", KEPT)]),
            pair(&[("利用者は", FREE)], &[("お客様は", FREE)]),
            pair(&[("ユーザーは", FREE)], &[("顧客は", FREE)]),
            pair(&[("ユーザーは", KEPT)], &[("利用者は", KEPT)]),
            pair(&[("顧客は", KEPT)], &[("お客様は", KEPT)]),
            pair(&[("ユーザは", KEPT)], &[("ユーザーは", KEPT)]),
            pair(&[("お客様は", KEPT)], &[("お客さんは", KEPT)]),
            pair(
                &[("カスタマーサポートは", KEPT)],
                &[("ユーザーサポートは", KEPT)],
            ),
            pair(
                &[("ユーザーサポートは", KEPT)],
                &[("カスタマーサポートは", KEPT)],
            ),
            pair(&[("ユーザーの皆様は", KEPT)], &[("お客様の皆様は", KEPT)]),
            pair(&[("お客様の皆様は", KEPT)], &[("ユーザーの皆様は", KEPT)]),
            pair(
                &[("既存のユーザーは、移行後も", KEPT)],
                &[("既存のお客様は、移行後も", KEPT)],
            ),
            pair(
                &[("ユーザーは", KEPT), ("お客様は", KEPT)],
                &[("お客様は", KEPT), ("お客様は", KEPT)],
            ),
            pair(
                &[("お客様は", KEPT), ("ユーザーは", KEPT)],
                &[("お客様は", KEPT), ("お客様は", KEPT)],
            ),
            (
                "ユーザーは引き続きご利用いただけます、追加の手続きは不要です。".to_owned(),
                "お客様は引き続きご利用いただけます、特別な手続きは不要です。".to_owned(),
            ),
            (
                "旧プランは引き続きご利用いただけます、お客様も同じです。".to_owned(),
                "旧プランは引き続きご利用いただけます、ユーザーも同じです。".to_owned(),
            ),
        ],
        &morphology,
    );
}

#[test]
fn reworded_assurances_with_the_same_target_stay_quiet() {
    let morphology = Morphology::new().unwrap();
    assert_quiet(
        &[
            (
                "旧プランは引き続きご利用いただけます。\n品質は担保されます、監査を実施します。"
                    .to_owned(),
                "旧プランは引き続きご利用いただけます。\n品質は担保されます、第三者の点検を受けます。"
                    .to_owned(),
            ),
            (
                "再発しないよう、マニュアルを改訂します。".to_owned(),
                "再発しないよう、手順書を改めます。".to_owned(),
            ),
        ],
        &morphology,
    );
    // 「引き続きよろしくお願いします」は使える約束ではなく、「無料プラン」は名前の一部。
    let found = warnings(
        "当社は引き続きよろしくお願いいたします。",
        "弊社は引き続きよろしくお願いいたします。",
        &morphology,
    );
    assert!(
        !found.iter().any(|name| name == "promise_added"),
        "{found:?}"
    );
    let found = warnings(
        "無料プランは月末に終了いたします。",
        "無料プランは月末で終了いたします。",
        &morphology,
    );
    assert!(
        !found.iter().any(|name| name == "promise_added"),
        "{found:?}"
    );
}
