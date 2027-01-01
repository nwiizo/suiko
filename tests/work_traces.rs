//! 執筆中のやり取りにしか文脈がない記述（`work_trace`）。
//! 分類はnekoruri/nekoruri-writing-style（MIT）の「下書き時の作業痕跡」に従い、例文は独自に書いた。

use suiko::{lint, morphology::Morphology};

fn traces(morphology: &Morphology, body: &str, doc_type: Option<&str>) -> Vec<lint::Finding> {
    let mut report = lint::analyze(body, morphology, None, true).unwrap();
    if let Some(doc_type) = doc_type {
        lint::apply_doc_type(&mut report, body, doc_type);
    }
    report
        .findings
        .into_iter()
        .filter(|finding| finding.category == "work_trace")
        .collect()
}

#[test]
fn work_traces_report_replies_restated_prompts_and_draft_memos() {
    let morphology = Morphology::new().unwrap();
    for (body, excerpt, severity) in [
        // チャットの応答の名残。
        ("承知しました。", "承知しました", "warn"),
        ("以下が修正案です。", "以下が修正案", "warn"),
        ("以下が推敲後の本文です。", "以下が推敲後", "warn"),
        (
            "修正した文章を以下に示します。",
            "修正した文章を以下",
            "warn",
        ),
        (
            "ご依頼どおり、設定の手順をまとめます。",
            "ご依頼どおり",
            "warn",
        ),
        // 依頼の条件の復唱。
        (
            "読者が中級者であることを踏まえ、設定を説明します。",
            "読者が中級者であることを踏まえ",
            "info",
        ),
        (
            "ご指定の文字数に合わせて要約します。",
            "ご指定の文字数に合わせ",
            "info",
        ),
        // 下書きのメモ。箇条書きと表の中も読む。
        ("TODO: 図を足す\n", "TODO:", "warn"),
        ("- TODO: リンクを確認する\n", "TODO:", "warn"),
        (
            "ここで処理の流れを示します【あとで図を足す】。",
            "【あとで図を足す】",
            "warn",
        ),
        (
            "設定画面は次のとおりです（ここにスクリーンショットを挿入）。",
            "（ここにスクリーンショットを挿入）",
            "warn",
        ),
        (
            "| 手順 | [図を挿入予定] |\n|---|---|\n",
            "[図を挿入予定]",
            "warn",
        ),
    ] {
        let found = traces(&morphology, body, None);
        assert_eq!(found.len(), 1, "{body}: {found:?}");
        assert_eq!(found[0].excerpt, excerpt, "{body}");
        assert_eq!(found[0].severity, severity, "{body}");
    }
}

#[test]
fn work_traces_keep_ordinary_sentences_quotes_code_and_labels() {
    let morphology = Morphology::new().unwrap();
    for body in [
        "以下の手順で設定します。",
        "以下は設定ファイルの例です。",
        "読者の反応を踏まえ、次の版で説明を足しました。",
        "承知のとおり、この設定は既定で有効です。",
        "TODOリストを毎朝見直す。",
        "要確認の項目は3件です。",
        // 語を話題にした文、コード、引用は本文のメモではない。
        "「TODO」コメントを残さない方針にした。",
        "メモは「【あとで図を足す】」のように書く。",
        "`TODO:` を検索して残りの作業を確かめる。",
        "> 承知しました。すぐに送ります。\n",
        // 見出しや表の状態欄の「TODO」だけの語は、中身が続かない。
        "# TODO\n",
        "| N5 | 説明 | TODO。位置を検証する |\n|---|---|---|\n",
    ] {
        let found = traces(&morphology, body, None);
        assert!(found.is_empty(), "{body}: {found:?}");
    }
}

#[test]
fn mail_and_script_keep_replies_but_not_draft_memos() {
    let morphology = Morphology::new().unwrap();
    let body = "承知しました。明日までに送ります。\n\nTODO: 添付を確認する\n";
    for doc_type in ["mail", "script"] {
        let excerpts = traces(&morphology, body, Some(doc_type))
            .into_iter()
            .map(|finding| finding.excerpt)
            .collect::<Vec<_>>();
        assert_eq!(excerpts, vec!["TODO:"], "{doc_type}");
    }
    assert_eq!(traces(&morphology, body, None).len(), 2);
}
