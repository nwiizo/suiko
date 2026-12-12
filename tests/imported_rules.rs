//! nanaism/yomiyasuとcoji/natural-japaneseから取り込んだlintの規則。

use suiko::{lint, morphology::Morphology};

fn hits(body: &str, category: &str, morphology: &Morphology) -> Vec<String> {
    let report = lint::analyze(body, morphology, None, true).unwrap();
    report
        .findings
        .iter()
        .filter(|finding| finding.category == category)
        .map(|finding| {
            let span = finding.span.unwrap();
            let line = body.split('\n').nth(span.start_line - 1).unwrap();
            line[span.start_byte..span.end_byte].to_owned()
        })
        .collect()
}

#[test]
fn imported_shape_rules_point_at_the_shape() {
    let morphology = Morphology::new().unwrap();
    for (body, category, expected) in [
        (
            "書く、消す、また書く。",
            "bare_verb_chain",
            "書く、消す、また書く",
        ),
        ("迷わない、仕組み。", "copy_comma_noun", "迷わない、仕組み"),
        (
            "この仕組みは——少なくとも今のところは——うまく動いている。",
            "dash_insertion",
            "——少なくとも今のところは——",
        ),
        (
            "速さ、軽さ、静けさ──。",
            "dash_list_ending",
            "速さ、軽さ、静けさ──",
        ),
        (
            "結論は次のとおりです：\n\n移行は来月に行います。",
            "trailing_colon",
            "：",
        ),
        (
            "魔法ではない。銀の弾丸ではない。万能ではない。完成形ではない。",
            "negation_repetition",
            "ではない",
        ),
    ] {
        assert_eq!(hits(body, category, &morphology), [expected], "{body}");
    }
}

#[test]
fn imported_shape_rules_keep_ordinary_forms() {
    let morphology = Morphology::new().unwrap();
    for (body, category) in [
        ("私は書く、消す、また書く。", "bare_verb_chain"),
        ("はい、了解。", "copy_comma_noun"),
        ("疲れた、眠い。", "copy_comma_noun"),
        ("条件を残した、やや長い出力。", "copy_comma_noun"),
        ("――――――", "dash_insertion"),
        ("―― 夏目漱石『こころ』", "dash_insertion"),
        ("├── src ── main.rs", "dash_insertion"),
        (
            "手順は次のとおりです：\n\n- 停止する\n- 移す",
            "trailing_colon",
        ),
        ("## 手順：", "trailing_colon"),
        ("出力の例：\n\n    3 passed", "trailing_colon"),
        ("出力の例：\n\n\t3 passed", "trailing_colon"),
        (
            "魔法ではない。銀の弾丸ではない。万能ではない。",
            "negation_repetition",
        ),
        (
            "魔法ではないか？銀の弾丸ではないか？万能ではないか？完成形ではないか？",
            "negation_repetition",
        ),
    ] {
        assert!(hits(body, category, &morphology).is_empty(), "{body}");
    }
}

#[test]
fn imported_shape_rules_are_evaluating() {
    let morphology = Morphology::new().unwrap();
    let report = lint::analyze("書く、消す、また書く。", &morphology, None, false).unwrap();
    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.category != "bare_verb_chain")
    );
}

#[test]
fn imported_phrases_are_found() {
    let morphology = Morphology::new().unwrap();
    for (body, category, expected) in [
        (
            "正直に言うと、この案には反対です。",
            "forbidden_phrase",
            "正直に言うと",
        ),
        (
            "ご質問ありがとうございます。",
            "forbidden_phrase",
            "ご質問ありがとうございます",
        ),
        (
            "それは努力の成果に他なりません。",
            "translationese",
            "に他なりません",
        ),
        ("依存ライブラリの版を上げる。", "translationese", "版を上げ"),
        ("この変更で回帰が出た。", "translationese", "回帰が出"),
        ("影響は多岐にわたる。", "stock_expression", "多岐にわたる"),
        (
            "迅速な対応が求められています。",
            "stock_expression",
            "が求められています",
        ),
        (
            "本文です。\n\n参考になれば幸いです。",
            "boilerplate_closing",
            "参考になれば幸いです",
        ),
    ] {
        assert_eq!(hits(body, category, &morphology), [expected], "{body}");
    }
    for (body, category) in [
        ("日本語版を更新する。", "translationese"),
        ("デザインの原点回帰を起こす。", "translationese"),
    ] {
        assert!(hits(body, category, &morphology).is_empty(), "{body}");
    }
}

/// 標本の反例（形容詞の連用形の並び、倒置、区間のダッシュ）と同じ形の、別の作例。
#[test]
fn imported_shape_rules_skip_adjective_runs_inversion_and_range_dashes() {
    let morphology = Morphology::new().unwrap();
    for (body, category) in [
        ("早く、安く、深く。", "bare_verb_chain"),
        ("来なかった、誰も。", "copy_comma_noun"),
        ("片づいた、全部。", "copy_comma_noun"),
        (
            "名古屋―京都間と京都―神戸間の運賃を比べる。",
            "dash_insertion",
        ),
        ("1―3月と7―9月の売上を比べる。", "dash_insertion"),
    ] {
        assert!(hits(body, category, &morphology).is_empty(), "{body}");
    }
    for (body, category, expected) in [
        (
            "歩く、止まる、また歩く。",
            "bare_verb_chain",
            "歩く、止まる、また歩く",
        ),
        (
            "鳴りやまない、拍手。",
            "copy_comma_noun",
            "鳴りやまない、拍手",
        ),
        (
            "名古屋―京都間は—今のところ—空いている。",
            "dash_insertion",
            "—今のところ—",
        ),
    ] {
        assert_eq!(hits(body, category, &morphology), [expected], "{body}");
    }
}

/// coji/natural-japaneseの`calques.py`の2つの型は誤検出が多いため、lintの指摘にせず
/// `suiko terms --calques`の一覧に出す（tests/calques.rs）。
#[test]
fn calques_are_not_lint_findings() {
    let morphology = Morphology::new().unwrap();
    assert!(!lint::is_known_rule("calque_word"));
    let report = lint::analyze(
        "通知の受け口をキューに置いた。イベントを拾う関数を書く。",
        &morphology,
        None,
        true,
    )
    .unwrap();
    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.category != "calque_word")
    );
}
