//! 原文・記録・確認を「正本」「台帳」「ゲート」と大きく呼ぶ形（`inflated_role_word`）。
//! 例文は、Suiko自身のSkillと手元の文書で実際に使われていた文と、文字どおりの用法から取った。

use suiko::{lint, morphology::Morphology};

fn role_findings(morphology: &Morphology, body: &str) -> Vec<lint::Finding> {
    lint::analyze(body, morphology, None, true)
        .unwrap()
        .findings
        .into_iter()
        .filter(|finding| finding.category == "inflated_role_word")
        .collect()
}

#[test]
fn role_words_name_the_word_whose_role_to_check() {
    let morphology = Morphology::new().unwrap();
    for (body, word) in [
        // 参照するファイルや比較の基準を、正式な文書の語で呼ぶ。
        ("設定ファイルを正本にする。", "正本"),
        ("用語の一覧は models.yaml を正本にする。", "正本"),
        ("検証の結果はこの表を正本として扱う。", "正本"),
        // 判断や作業の記録を、帳簿の語で呼ぶ。
        ("残す理由を判断台帳に書く。", "台帳"),
        ("指摘ごとに台帳へ理由を書いて残す。", "台帳"),
        ("委譲作業を網羅した成果台帳ではない。", "台帳"),
        // ただの確認を、設備の語で呼ぶ。
        ("レビューゲートを通した変更だけを出す。", "ゲート"),
        ("CI のゲートに使う数値ではない。", "ゲート"),
        ("文頭反復は文書長ゲートで抑える。", "ゲート"),
    ] {
        let found = role_findings(&morphology, body);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert_eq!(found[0].excerpt, word, "{body}");
        assert_eq!(found[0].severity, "info");
        assert!(found[0].suggestion.is_none(), "{body}");
    }
}

#[test]
fn role_words_keep_official_documents_ledgers_and_gates() {
    let morphology = Morphology::new().unwrap();
    for body in [
        // 正式な文書の区別としての正本。
        "契約書の正本と副本を作る。",
        "判決の正本を送達する。",
        // 文字列では「正本」を含むが、Sudachiは「不正／本文」に分ける。
        "不正本文を検出する。",
        // 会計・行政・資産の帳簿。Sudachiは「住民基本台帳」を1語として返す。
        "住民基本台帳に記録されている者。",
        "固定資産台帳を更新する。",
        "会計の台帳は経理が管理しています。",
        // 判断の記録を書く文でなければ、組織が持つ台帳として読む。
        "情報システム部の台帳で確認しました。",
        "台帳にある引き継ぎ失注の件数を数えた。",
        // 設備・回路・決まった名前のゲートと、ゲートを含む別の語。
        "搭乗ゲートへ向かう。",
        "論理ゲートの回路を組む。",
        "品質ゲートを設ける。",
        "駅の改札のゲートが開かない。",
        "10/30ゲートの扱いを決める。",
        "ナビゲートする。",
        "APIゲートウェイの設定を変えた。",
        "対になっていないサロゲートを除く。",
        // かぎ括弧で語そのものを話題にする文。
        "「正本」は正式な文書を区別する語として残す。",
    ] {
        let found = role_findings(&morphology, body);
        assert!(found.is_empty(), "{body}: {found:?}");
    }
}

#[test]
fn role_words_read_headings_lists_and_tables_and_group_by_word() {
    let morphology = Morphology::new().unwrap();
    // 語の役割は置き場所で変わらないので、散文の規則が読まない見出し・箇条書き・表も読む。
    // 引用は他人の文なので読まない。同じ語は最初の箇所にまとめ、ほかの行を対応行で返す。
    let body = "# 判断台帳\n\n本文です。\n\n- 設定ファイルを正本にする。\n\n> 設定ファイルを正本にする。\n\n| 列 | 説明 |\n|---|---|\n| a | この表を正本として扱う。 |\n";
    let found = role_findings(&morphology, body);
    let summary = found
        .iter()
        .map(|finding| {
            (
                finding.line,
                finding.excerpt.as_str(),
                finding.related_lines.clone().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        summary,
        vec![(1, "台帳", vec![1]), (5, "正本", vec![5, 11])],
        "{found:?}"
    );
}
