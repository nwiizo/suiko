//! 中身を言わない語・評価・型（yomiyasu との機能差から抽象化した規則）を自作の例で固定する。

use suiko::{lint, morphology::Morphology};

const CATEGORIES: &[&str] = &[
    "vague_loanword",
    "thin_evaluation",
    "calque_phrase",
    "short_concession",
    "persona_ending",
    "te_nominal_stop",
    "cleft_list_ending",
    "evaluation_fragment_run",
    "heading_colon",
    "redundant_heading_bracket",
    "metaphor_label",
    "dialogue_period",
    "essay_report_density",
];

fn findings(
    body: &str,
    morphology: &Morphology,
    genre: Option<&str>,
) -> Vec<(String, String, usize)> {
    lint::analyze(body, morphology, genre, true)
        .unwrap()
        .findings
        .into_iter()
        .filter(|finding| CATEGORIES.contains(&finding.category.as_str()))
        .map(|finding| (finding.category, finding.excerpt, finding.line))
        .collect()
}

#[test]
fn hollow_sentences_are_reported_once_with_their_excerpt() {
    let morphology = Morphology::new().unwrap();
    for (body, category, excerpt) in [
        (
            "この施策はチームのシナジーを生みます。",
            "vague_loanword",
            "シナジー",
        ),
        (
            "本体の質感も上質です。",
            "thin_evaluation",
            "本体の質感も上質です",
        ),
        (
            "座り心地はとても快適です。",
            "thin_evaluation",
            "座り心地はとても快適です",
        ),
        (
            "その変更は大きな違いを作ります。",
            "calque_phrase",
            "違いを作り",
        ),
        (
            "その案はまだテーブルにあります。",
            "calque_phrase",
            "案はまだテーブルにあり",
        ),
        (
            "私たちは同じページにいます。",
            "calque_phrase",
            "同じページにい",
        ),
        ("まずは水を試そう。", "calque_phrase", "水を試そう"),
        (
            "もちろん、速いです。",
            "short_concession",
            "もちろん、速いです",
        ),
        ("これは新しい機能なんよ。", "persona_ending", "なんよ"),
        (
            "原因を調べて、手順を改善。",
            "te_nominal_stop",
            "原因を調べて、手順を改善",
        ),
        (
            "今回変わったのは、速度、価格、重さ。",
            "cleft_list_ending",
            "今回変わったのは、速度、価格、重さ",
        ),
        (
            "効く。重い。安い。",
            "evaluation_fragment_run",
            "効く。重い。安い",
        ),
        ("# 認証とは：仕組み", "heading_colon", "# 認証とは：仕組み"),
        (
            "## 設定（概要）",
            "redundant_heading_bracket",
            "## 設定（概要）",
        ),
        (
            "# 鍵の番\n\n鍵の管理を説明します。",
            "metaphor_label",
            "# 鍵の番",
        ),
    ] {
        let found = findings(body, &morphology, None);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert_eq!(found[0].0, category, "{body}");
        assert_eq!(found[0].1, excerpt, "{body}");
    }
}

#[test]
fn calque_phrase_reads_the_complete_verb_and_the_case_particle() {
    let morphology = Morphology::new().unwrap();
    for (body, expected) in [
        ("この処理は価値を足します。", "価値を足し"),
        ("次のステップを慎重に取ります。", "ステップを慎重に取り"),
        ("この変更は違いを生み、さらに違いを作った。", "違いを作っ"),
        ("その方針はインパクトを持っている。", "インパクトを持っ"),
        ("この点について質問を持つ。", "質問を持つ"),
        ("営業部に手を伸ばしてください。", "営業部に手を伸ばし"),
    ] {
        let report = lint::analyze(body, &morphology, Some("tech"), false).unwrap();
        let hits = report
            .findings
            .iter()
            .filter(|f| f.category == "calque_phrase")
            .collect::<Vec<_>>();
        assert_eq!(
            hits.len(),
            1,
            "{body}: {:?}",
            morphology.tokenize(body).unwrap()
        );
        let hit = hits[0];
        assert_eq!(hit.excerpt, expected);
        let span = hit.span.unwrap();
        assert_eq!(&body[span.start_byte..span.end_byte], expected);
        assert!(hit.suggestion.is_none() && hit.review_suggestion.is_none());
        assert!(!hit.detail.contains("写した句です"));
    }
    for body in [
        "質問を持ち帰って調べます。",
        "その全部に手を伸ばす。",
        "箱の内部に手を伸ばした。",
        "目を保護するために眼鏡をかける。",
        "違いを作図担当者に説明します。",
        "質問を持参した人はいますか。",
        "その説明はもはや意味をなさない。",
        "その説明は意味をなしていません。",
        "ホテルの飲料水を試した。",
        "キャッシュが効く。",
        "この設定では失効が効きません。",
        "失効を取り消すと設定が効く。",
        "次のステップを説明し、休憩を取る。",
        "「質問を持つ」と書いた。",
        "`質問を持つ`。",
        "> 失効が効く。",
    ] {
        assert!(
            !findings(body, &morphology, Some("tech"))
                .iter()
                .any(|(name, _, _)| name == "calque_phrase"),
            "{body}"
        );
    }
}

#[test]
fn technical_means_and_result_repeating_the_same_operation_are_reviewed_together() {
    let morphology = Morphology::new().unwrap();
    for body in [
        "入力を検証することで、入力を検証できます。",
        "監視を強化することにより監視を強化します。",
        "処理の効率化により、処理を効率化できます。",
        "設定を変更することで、設定を変更することが可能です。",
        "ログの保存によって、ログを保存できる。",
    ] {
        let report = lint::analyze(body, &morphology, Some("tech"), true).unwrap();
        let hits = report
            .findings
            .iter()
            .filter(|f| f.category == "repeated_predicate_phrase")
            .collect::<Vec<_>>();
        assert_eq!(
            hits.len(),
            1,
            "{body}: {:?}",
            morphology.tokenize(body).unwrap()
        );
        assert!(hits[0].detail.contains("手段") && hits[0].detail.contains("結果"));
        assert_eq!(hits[0].excerpt, body.trim_end_matches('。'));
        assert_eq!(hits[0].severity, "info");
        assert!(hits[0].suggestion.is_none());
    }
    for body in [
        "入力を検証することで、不正な値を拒否できます。",
        "入力を検証することで、入力を自動で検証できます。",
        "設定を変更することで、別の設定を変更できます。",
        "ログを保存することで、ログを保存できなかった原因が分かります。",
        "設定を変更しないことで、設定を変更できます。",
        "値を変換することで、値を変換できなくなる。",
        "ログの保存によって、監査ログを保存できます。",
        "設定を変更することで、管理者が設定を変更できます。",
        "「設定を変更することで、設定を変更できます」とある。",
        "入力を検証することで、`別の`入力を検証できます。",
        "> 設定を変更することで、設定を変更できます。",
    ] {
        let report = lint::analyze(body, &morphology, Some("tech"), true).unwrap();
        assert!(
            report
                .findings
                .iter()
                .all(|f| f.category != "repeated_predicate_phrase"),
            "{body}"
        );
    }
}

#[test]
fn different_conditions_objects_and_parallel_examples_do_not_repeat_a_claim() {
    let morphology = Morphology::new().unwrap();
    for body in [
        "レイヤーは少なければ少ないほど、イメージは軽くなります。",
        "新しい記事を書いたり、別の場所で記事を書いたりする。",
        "結果を出す側と、結果を受け取る側では、結果を出す側が忙しい。",
        "失敗したら記録を残し、成功したら記録を残す。",
        "旧設定を読み、新設定を読む。",
        "資料を係員に渡して、資料を担当者に渡す。",
        "子供が呼ぶと、子供を呼ぶ。",
    ] {
        let report = lint::analyze(body, &morphology, Some("tech"), true).unwrap();
        assert!(
            report
                .findings
                .iter()
                .all(|f| f.category != "repeated_predicate_phrase"),
            "{body}"
        );
    }
}

#[test]
fn translationese_describes_the_question_and_respects_quotations() {
    let morphology = Morphology::new().unwrap();
    for body in [
        "「ログを保存することができます」と書いた。",
        "「設定します。\n保存することができます。」",
        "やりたいことができた。",
        "新しいことができます。",
    ] {
        let report = lint::analyze(body, &morphology, Some("tech"), false).unwrap();
        assert!(
            report
                .findings
                .iter()
                .all(|f| !f.category.starts_with("translationese")),
            "{body}"
        );
    }
    let body = "「重要という点で」と書いた。速度という点で有利です。";
    let report = lint::analyze(body, &morphology, Some("tech"), false).unwrap();
    let hits = report
        .findings
        .iter()
        .filter(|f| f.category == "translationese")
        .collect::<Vec<_>>();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].detail.contains("比較"));
    assert!(!hits[0].detail.contains("パターン"));
    assert_eq!(
        hits[0].span.unwrap().start_byte,
        body.rfind("という点で").unwrap()
    );
    let body = "「保存」を選ぶことができます。";
    let report = lint::analyze(body, &morphology, Some("tech"), false).unwrap();
    let ability = report
        .findings
        .iter()
        .find(|f| f.category == "translationese_morph")
        .unwrap();
    assert!(ability.excerpt.starts_with("選ぶ"));
    assert!(ability.review_suggestion.is_some());
}

#[test]
fn natural_or_grounded_sentences_stay_quiet() {
    let morphology = Morphology::new().unwrap();
    for body in [
        "プラットフォームエンジニアリングの章を読む。",
        "「シナジー」という語は使わない。",
        "本体の質感も上質ですが、角の仕上げは粗い。",
        "質感が上質になりました。",
        "意味をなさない。",
        // 「試しに」は試行の副詞で、水温を確かめる英語の句ではない。
        "コップの水を試しに飲んでみた。",
        "大きな絵を描いて、額に飾った。",
        "ドアの番を頼んだ。",
        "もちろん、大丈夫です。",
        "使えますか？もちろん、使えます。",
        "変わったのは何か。変わったのは、速度、価格、重さ。",
        "目指したのは、速さ、軽さ。",
        "原因を調べて、手順を改善しました。",
        "- 原因を調べて、手順を改善。",
        "効くし、重いし、安い。",
        "はい。そうです。",
        "ヤッホー！ヤッホー！ヤッホー！",
        "もちろん、筆者も参加予定です。",
        "デジタル・トランスフォーメーションを進める。",
        "# 使い方\n\n手順を説明します。",
        "# 当番\n\n当番を決めます。",
        "# 鍵の番\n\n鍵の番を交代します。",
        "## 設定（2024年版）",
        "```\n本体の質感も上質です。\n```",
        "> 効く。重い。安い。",
    ] {
        let found = findings(body, &morphology, None);
        assert!(found.is_empty(), "{body}: {found:?}");
    }
    // 語の出現だけの規則は人間の文書にも多く一致するため、--experimental でだけ示す。
    assert!(
        lint::analyze(
            "この施策はチームのシナジーを生みます。",
            &morphology,
            None,
            false
        )
        .unwrap()
        .findings
        .iter()
        .all(|finding| finding.category != "vague_loanword")
    );
    // 随筆では「なんよ」を語りとして残す。
    assert!(findings("これは新しい機能なんよ。", &morphology, Some("essay")).is_empty());
}

#[test]
fn essay_document_checks_apply_only_to_the_essay_genre() {
    let morphology = Morphology::new().unwrap();
    let dialogue = (0..10)
        .map(|index| format!("「今日は{index}回目です。」と彼女は言った。\n"))
        .collect::<String>();
    let found = findings(&dialogue, &morphology, Some("essay"));
    assert_eq!(
        found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        ["dialogue_period"],
        "{found:?}"
    );
    assert!(findings(&dialogue, &morphology, None).is_empty());
    let natural = dialogue.replace("です。」", "です」");
    assert!(findings(&natural, &morphology, Some("essay")).is_empty());

    let report = (0..60)
        .map(|index| {
            format!(
                "- 項目{index}は{index}件で、前月から{}件増えた。\n",
                index + 1
            )
        })
        .collect::<String>();
    let found = findings(&report, &morphology, Some("essay"));
    assert_eq!(
        found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        ["essay_report_density"],
        "{found:?}"
    );
    let personal = report.replace("増えた。", "増えたと私は思った。");
    assert!(findings(&personal, &morphology, Some("essay")).is_empty());
}
