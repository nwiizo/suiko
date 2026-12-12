use std::fs;

use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;
use serde_json::Value;
use suiko::{diff, morphology::Morphology};

fn categories(before: &str, after: &str, morphology: &Morphology) -> Vec<(String, String)> {
    diff::compare(before, after, morphology)
        .unwrap()
        .findings
        .into_iter()
        .map(|finding| (finding.category, finding.severity))
        .collect()
}

fn has(found: &[(String, String)], category: &str) -> bool {
    found.iter().any(|(name, _)| name == category)
}

fn pair(dir: &tempfile::TempDir, before: &str, after: &str) -> (String, String) {
    let before_path = dir.path().join("before.md");
    let after_path = dir.path().join("after.md");
    fs::write(&before_path, before).unwrap();
    fs::write(&after_path, after).unwrap();
    (
        before_path.to_string_lossy().into_owned(),
        after_path.to_string_lossy().into_owned(),
    )
}

#[test]
fn identical_documents_report_no_findings_and_no_changed_regions() {
    let morphology = Morphology::new().unwrap();
    let body =
        "# 手順\n\n失敗時だけ最大3回再試行する。ログは保存しない。\n\n- 設定を保存できます。\n";
    let report = diff::compare(body, body, &morphology).unwrap();
    assert!(report.findings.is_empty());
    assert_eq!(report.stats.changed_regions, 0);
    assert_eq!(report.stats.before_units, report.stats.matched_units);
}

#[test]
fn numbers_and_conditions_dropped_by_a_rewrite_are_reported() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "失敗時だけ最大3回再試行する。\n",
        "3回再試行する。\n",
        &morphology,
    );
    assert!(has(&found, "number_changed"), "{found:?}");
    assert!(has(&found, "condition_changed"), "{found:?}");
    assert!(
        found
            .iter()
            .filter(|(name, _)| name == "number_changed" || name == "condition_changed")
            .all(|(_, severity)| severity == "warn")
    );
    // 表記だけの変更（全角・桁区切り）は数値の変化として扱わない。
    let found = categories(
        "処理は1,000件を上限とする。\n",
        "処理は１０００件を上限とする。\n",
        &morphology,
    );
    assert!(!has(&found, "number_changed"), "{found:?}");
}

#[test]
fn negation_flips_are_reported_but_fixed_idioms_are_not_counted() {
    let morphology = Morphology::new().unwrap();
    let found = categories("ログは保存しない。\n", "ログは保存する。\n", &morphology);
    assert!(has(&found, "negation_changed"), "{found:?}");
    // 「しなければならない」→「する必要がある」は義務の言い換えで、否定の増減ではない。
    let found = categories(
        "設定を確認しなければならない。\n",
        "設定を確認する必要がある。\n",
        &morphology,
    );
    assert!(!has(&found, "negation_changed"), "{found:?}");
    assert!(!has(&found, "sentence_function_changed"), "{found:?}");
    assert!(!has(&found, "condition_changed"), "{found:?}");
}

#[test]
fn sentence_function_changes_between_ability_request_and_statement_are_reported() {
    let morphology = Morphology::new().unwrap();
    for (before, after, detail) in [
        (
            "設定を保存できます。\n",
            "設定を保存してください。\n",
            "可能",
        ),
        ("設定を保存してください。\n", "設定を保存します。\n", "依頼"),
        (
            "障害が起きるかもしれません。\n",
            "障害が起きます。\n",
            "推量",
        ),
        (
            "再起動するとよいでしょう。\n",
            "再起動してください。\n",
            "勧め",
        ),
    ] {
        let report = diff::compare(before, after, &morphology).unwrap();
        let finding = report
            .findings
            .iter()
            .find(|finding| finding.category == "sentence_function_changed")
            .unwrap_or_else(|| panic!("{before} -> {after}: {:?}", report.findings));
        assert_eq!(finding.severity, "warn");
        assert!(finding.detail.contains(detail), "{}", finding.detail);
        assert_eq!(finding.before_line, Some(1));
        assert_eq!(finding.after_line, Some(1));
    }
}

#[test]
fn splitting_or_merging_sentences_is_not_reported_as_loss() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        (
            "設定ファイルを読み込み、値を検証した。\n",
            "設定ファイルを読み込んだ。値を検証した。\n",
        ),
        (
            "設定ファイルを読み込んだ。値を検証した。\n",
            "設定ファイルを読み込み、値を検証した。\n",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(!has(&found, "sentence_removed"), "{before}: {found:?}");
        assert!(!has(&found, "sentence_added"), "{before}: {found:?}");
        assert!(
            !has(&found, "sentence_function_changed"),
            "{before}: {found:?}"
        );
    }
}

#[test]
fn removed_and_added_sentences_and_new_subjects_are_reported() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "通知を送る。失敗したら担当者へ連絡する。\n",
        "通知を送る。\n",
        &morphology,
    );
    assert!(has(&found, "sentence_removed"), "{found:?}");
    let found = categories("通知を送る。\n", "運用チームが通知を送る。\n", &morphology);
    assert!(has(&found, "subject_added"), "{found:?}");
    let found = categories(
        "通知を送る。\n",
        "通知を送る。処理はキャッシュ不足で遅くなる。\n",
        &morphology,
    );
    assert!(has(&found, "sentence_added"), "{found:?}");
    // 文の順序を入れ替えただけなら、削除や追加としては数えない。
    let report = diff::compare(
        "通知を送る。失敗したら担当者へ連絡する。\n",
        "失敗したら担当者へ連絡する。通知を送る。\n",
        &morphology,
    )
    .unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.stats.moved_units, 2);
}

#[test]
fn certainty_words_identifiers_quotes_and_citations_are_compared() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "来週リリースする予定です。\n",
        "来週リリースします。\n",
        &morphology,
    );
    assert!(has(&found, "certainty_changed"), "{found:?}");
    let found = categories(
        "`--fail-on warn` を付けて実行する。\n",
        "`--fail-on info` を付けて実行する。\n",
        &morphology,
    );
    assert!(has(&found, "identifier_changed"), "{found:?}");
    let found = categories(
        "担当者は「来月まで対応する」と述べた。\n",
        "担当者は「来月までに対応を終える」と述べた。\n",
        &morphology,
    );
    assert!(has(&found, "quotation_changed"), "{found:?}");
    let found = categories(
        "この手法は有効だと報告されている[1]。\n",
        "この手法は有効だと報告されている。\n",
        &morphology,
    );
    assert!(has(&found, "citation_changed"), "{found:?}");
}

#[test]
fn rewrites_that_keep_values_and_polarity_are_not_reported() {
    let morphology = Morphology::new().unwrap();
    // 「正常に」の中の「常に」は確度の語ではない。
    let found = categories("処理は正常に終わる。\n", "処理は終わる。\n", &morphology);
    assert!(!has(&found, "certainty_changed"), "{found:?}");
    // 既にある値を繰り返しただけなら数値の変化ではない。
    let found = categories(
        "接続待ちがこれを超えた。タイムアウトは30秒だ。\n",
        "接続待ちが30秒を超えた。タイムアウトは30秒だ。\n",
        &morphology,
    );
    assert!(!has(&found, "number_changed"), "{found:?}");
    // 体言止めの項目を文にした変化は文末の働きの変化として扱わない。
    let found = categories(
        "日時：10月3日（土）\n",
        "10月3日（土）に実施します。\n",
        &morphology,
    );
    assert!(!has(&found, "sentence_function_changed"), "{found:?}");
    // 文全体を書き直して否定の数が変わっただけでは候補にしない。文末の肯定・否定が入れ替われば候補にする。
    let found = categories(
        "設定が静かに壊れる。\n",
        "設定が読み込まれなくても、画面にはエラーが出ない。\n",
        &morphology,
    );
    assert!(has(&found, "negation_changed"), "{found:?}");
    let found = categories(
        "接続が解放されないまま待機リクエストが積み上がった。\n",
        "接続が解放されず、待機リクエストが積み上がって、プールに空きがなくなった。\n",
        &morphology,
    );
    assert!(!has(&found, "negation_changed"), "{found:?}");
    // 条件が増えただけなら info、消えたら warn。
    let report = diff::compare("再起動する。\n", "失敗したら再起動する。\n", &morphology).unwrap();
    let added = report
        .findings
        .iter()
        .find(|finding| finding.category == "condition_changed")
        .unwrap();
    assert_eq!(added.severity, "info");
    let report = diff::compare("失敗したら再起動する。\n", "再起動する。\n", &morphology).unwrap();
    let lost = report
        .findings
        .iter()
        .find(|finding| finding.category == "condition_changed")
        .unwrap();
    assert_eq!(lost.severity, "warn");
}

#[test]
fn revision_recipient_swap_requires_an_active_communication_in_both_drafts() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        (
            "担当者が管理者に結果を報告した。",
            "管理者が担当者に結果を報告した。",
        ),
        (
            "開発チームは運用チームへ資料を送る。",
            "運用チームが開発チームに資料を送る。",
        ),
        (
            "田中さんが鈴木さんに伝えます。",
            "鈴木さんが田中さんに伝えます。",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, "role_swapped").as_deref(),
            Some("warn"),
            "{before} -> {after}: {found:?}"
        );
        assert!(!has(&found, "recipient_added"));
    }
    for (before, after) in [
        ("担当者が管理者に連絡した。", "管理者へ担当者が連絡した。"),
        ("担当者が管理者に伝えた。", "管理者が担当者に伝えられた。"),
        ("担当者が管理者に報告した。", "管理者が担当者に報告させた。"),
        ("担当者が管理者に報告した。", "管理者が担当者に依頼した。"),
        (
            "担当者が管理者に報告した。",
            "管理者が担当者を呼んで報告した。",
        ),
        ("`担当者が管理者に伝える`", "`管理者が担当者に伝える`"),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "role_swapped"),
            "{before} -> {after}: {found:?}"
        );
    }
}

#[test]
fn revision_nested_subjects_follow_their_predicates_across_word_order_changes() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        (
            "部長が新人が会議で発言することをやめさせた。",
            "部長が会議で発言することを新人がやめさせた。",
        ),
        ("医師は患者が歩くのを見た。", "患者は医師が歩くのを見た。"),
        (
            "子供が帰ったことを母親が確認した。",
            "母親が帰ったことを子供が確認した。",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, "role_swapped").as_deref(),
            Some("warn"),
            "{before} -> {after}: {found:?}"
        );
        assert!(!has(&found, "subject_object_swapped"));
    }
    for (before, after) in [
        (
            "部長が新人が会議で発言することをやめさせた。",
            "新人が会議で発言することを部長がやめさせた。",
        ),
        (
            "新人が発言したことを確認した。",
            "部長は新人が発言したことを確認した。",
        ),
        (
            "部長が話すことと新人が聞くことを決めた。",
            "新人が聞くことと部長が話すことを決めた。",
        ),
        (
            "医師が患者が歩くのを見た。",
            "医師が歩くのを患者が見られた。",
        ),
        (
            "部長が来たことを新人が伝えた。",
            "新人が伝えたことを部長が聞いた。",
        ),
        (
            "医師は患者が歩くのを見た。",
            "患者は医師が歩かせるのを見た。",
        ),
        (
            "「部長が新人が話すのを見た」",
            "「新人が部長が話すのを見た」",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "role_swapped"),
            "{before} -> {after}: {found:?}"
        );
    }
}

#[test]
fn swapped_subject_and_object_are_reported() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "クライアントがサーバーを呼び出す。\n",
        "サーバーがクライアントを呼び出す。\n",
        &morphology,
    );
    assert!(has(&found, "subject_object_swapped"), "{found:?}");
}

#[test]
fn list_items_headings_and_code_blocks_are_compared() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "- 3回まで再試行する\n- ログを残す\n",
        "- 5回まで再試行する\n- ログを残す\n",
        &morphology,
    );
    assert!(has(&found, "number_changed"), "{found:?}");
    let found = categories(
        "```sh\nsuiko lint a.md\n```\n",
        "```sh\nsuiko lint b.md\n```\n",
        &morphology,
    );
    assert!(has(&found, "protected_changed"), "{found:?}");
    let report = diff::compare(
        "## 導入\n\n本文。\n",
        "## 導入手順\n\n本文。\n",
        &morphology,
    )
    .unwrap();
    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.category != "sentence_function_changed"),
        "{:?}",
        report.findings
    );
    assert_eq!(report.stats.changed_regions, 1);
}

#[test]
fn cli_reports_hashes_json_shape_and_fail_on_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let before = "失敗時だけ最大3回再試行する。\n";
    let after = "3回再試行する。\n";
    let (before_path, after_path) = pair(&dir, before, after);

    let output = cargo_bin_cmd!("suiko")
        .args(["diff", &before_path, &after_path, "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["suiko_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(json["before"]["file"], before_path.as_str());
    assert_eq!(json["after"]["file"], after_path.as_str());
    assert_eq!(json["before"]["sha256"], diff::sha256_hex(before));
    assert_eq!(json["after"]["sha256"], diff::sha256_hex(after));
    assert!(json["stats"]["total_findings"].as_u64().unwrap() >= 2);
    assert_eq!(json["stats"]["changed_regions"], 1);
    let finding = &json["findings"][0];
    for key in [
        "category",
        "severity",
        "before_line",
        "after_line",
        "before_excerpt",
        "after_excerpt",
        "detail",
    ] {
        assert!(finding.get(key).is_some(), "{key} missing: {finding}");
    }

    cargo_bin_cmd!("suiko")
        .args(["diff", &before_path, &after_path])
        .assert()
        .success()
        .stdout(predicate::str::contains("number_changed"))
        .stdout(predicate::str::contains("意味が同じかは判定していません"));

    cargo_bin_cmd!("suiko")
        .args(["diff", &before_path, &after_path, "--fail-on", "warn"])
        .assert()
        .code(2);

    let (same_before, same_after) = pair(&dir, before, before);
    cargo_bin_cmd!("suiko")
        .args(["diff", &same_before, &same_after, "--fail-on", "info"])
        .assert()
        .success()
        .stdout(predicate::str::contains("候補 0件"));

    cargo_bin_cmd!("suiko")
        .args(["diff", "-", "-"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("標準入力"));
}

#[test]
fn table_cells_potential_verbs_register_and_structure_are_compared() {
    let morphology = Morphology::new().unwrap();
    // 表の中の数値は行ごとに対応づけて比べる。
    let report = diff::compare(
        "| 項目 | 値 |\n|---|---|\n| 再試行 | 3回 |\n| 待機 | 30秒 |\n",
        "| 項目 | 値 |\n|---|---|\n| 再試行 | 5回 |\n| 待機 | 30秒 |\n",
        &morphology,
    )
    .unwrap();
    let table = report
        .findings
        .iter()
        .find(|finding| finding.category == "table_changed")
        .unwrap_or_else(|| panic!("{:?}", report.findings));
    assert_eq!(table.severity, "warn");
    assert!(
        table.detail.contains("3回") && table.detail.contains("5回"),
        "{}",
        table.detail
    );
    assert_eq!(table.before_line, Some(3));
    assert_eq!(table.after_line, Some(3));
    // 可能動詞と「れる／られる」の文末。他動詞の「進める」は可能とみなさない。
    for (before, after, from, to) in [
        (
            "この設定でログを読めます。\n",
            "この設定でログを読んでください。\n",
            "可能",
            "依頼",
        ),
        (
            "ログは管理画面で見られます。\n",
            "ログは管理画面で見ます。\n",
            "受身・可能",
            "説明・断定",
        ),
        (
            "設定を進めます。\n",
            "設定を進めてください。\n",
            "説明・断定",
            "依頼",
        ),
    ] {
        let report = diff::compare(before, after, &morphology).unwrap();
        let finding = report
            .findings
            .iter()
            .find(|finding| finding.category == "sentence_function_changed")
            .unwrap_or_else(|| panic!("{before}: {:?}", report.findings));
        assert!(
            finding.detail.contains(&format!("「{from}」から「{to}」")),
            "{before}: {}",
            finding.detail
        );
    }
    // 敬体と常体の割合が大きく変わった文書。
    let plain = "設定を読む。値を検証する。失敗したら止める。ログを残す。結果を返す。終了する。\n";
    let polite = "設定を読みます。値を検証します。失敗したら止めます。ログを残します。結果を返します。終了します。\n";
    let report = diff::compare(plain, polite, &morphology).unwrap();
    let register = report
        .findings
        .iter()
        .find(|finding| finding.category == "register_changed")
        .unwrap_or_else(|| panic!("{:?}", report.findings));
    assert_eq!(register.severity, "info");
    assert!(register.detail.contains("敬体"), "{}", register.detail);
    let found = categories(plain, plain, &morphology);
    assert!(!has(&found, "register_changed"));
    // 箇条書きと地の文の入れ替わりと、見出しの階層。
    let found = categories("- ログを残す\n", "ログを残す。\n", &morphology);
    assert!(has(&found, "structure_changed"), "{found:?}");
    let found = categories("## 導入\n\n本文。\n", "### 導入\n\n本文。\n", &morphology);
    assert!(has(&found, "structure_changed"), "{found:?}");
}

#[test]
fn reversed_contrast_added_feelings_causes_and_promises_are_reported() {
    let morphology = Morphology::new().unwrap();
    let report = diff::compare(
        "速さではなく正確さを優先する。\n",
        "正確さではなく速さを優先する。\n",
        &morphology,
    )
    .unwrap();
    let contrast = report
        .findings
        .iter()
        .find(|finding| finding.category == "contrast_changed")
        .unwrap_or_else(|| panic!("{:?}", report.findings));
    assert_eq!(contrast.severity, "warn");
    assert!(contrast.detail.contains("逆"), "{}", contrast.detail);
    let found = categories(
        "速さではなく正確さを優先する。\n",
        "正確さを優先する。\n",
        &morphology,
    );
    assert!(
        found
            .iter()
            .any(|(name, severity)| name == "contrast_changed" && severity == "info"),
        "{found:?}"
    );
    let found = categories(
        "障害が発生した。\n",
        "障害が発生し、大変申し訳なく思う。\n",
        &morphology,
    );
    assert!(has(&found, "feeling_added"), "{found:?}");
    let found = categories(
        "処理が遅い。キャッシュが足りない。\n",
        "キャッシュが足りないため、処理が遅い。\n",
        &morphology,
    );
    assert!(has(&found, "causal_changed"), "{found:?}");
    let found = categories(
        "再発防止策を検討する。\n",
        "再発防止を徹底いたします。\n",
        &morphology,
    );
    assert!(has(&found, "promise_added"), "{found:?}");
    for category in ["feeling_added", "causal_changed", "promise_added"] {
        assert!(
            found
                .iter()
                .all(|(name, severity)| name != category || severity == "info"),
            "{category} must be info: {found:?}"
        );
    }
}

#[test]
fn unpaired_table_rows_point_at_the_row_without_a_counterpart() {
    let morphology = Morphology::new().unwrap();
    let before = "| 項目 | 値 |\n|---|---|\n| 上限 | 10件 |\n| 期限 | 3日 |\n";
    let after = "| 項目 | 値 |\n|---|---|\n| 上限 | 20件 |\n";
    let report = diff::compare(before, after, &morphology).unwrap();
    let unpaired = report
        .findings
        .iter()
        .find(|finding| finding.category == "table_changed" && finding.after_line.is_none())
        .expect("unpaired row finding");
    // 書き換えて対応がついた「上限」の行ではなく、消えた「期限」の行を指す。
    assert_eq!(unpaired.before_line, Some(4), "{unpaired:?}");
    assert_eq!(unpaired.before_excerpt, "| 期限 | 3日 |");
}

#[test]
fn line_ending_changes_alone_do_not_change_code_blocks() {
    let morphology = Morphology::new().unwrap();
    let lf = "本文。\n\n```sh\necho hi\nls\n```\n";
    let crlf = lf.replace('\n', "\r\n");
    let found = categories(lf, &crlf, &morphology);
    assert!(!has(&found, "protected_changed"), "{found:?}");
    // 中身を変えた場合は引き続き示す。
    let edited = crlf.replace("echo hi", "echo bye");
    assert!(has(
        &categories(lf, &edited, &morphology),
        "protected_changed"
    ));
}

#[test]
fn a_longer_fence_keeps_inner_fences_in_one_code_block() {
    let morphology = Morphology::new().unwrap();
    let before = "本文。\n\n````md\n```sh\necho hi\n```\n````\n";
    let after = before.replace("echo hi", "echo bye");
    let report = diff::compare(before, &after, &morphology).unwrap();
    let changed = report
        .findings
        .iter()
        .find(|finding| finding.category == "protected_changed")
        .expect("protected_changed");
    // 内側の ``` で区切らず、外側の ```` から閉じまでを1件として示す。
    assert_eq!(
        (changed.before_line, changed.after_line),
        (Some(3), Some(3))
    );
    assert!(
        changed.detail.contains("消えた1件、増えた1件"),
        "{changed:?}"
    );
}

fn severity_of(found: &[(String, String)], category: &str) -> Option<String> {
    found
        .iter()
        .find(|(name, _)| name == category)
        .map(|(_, severity)| severity.clone())
}

#[test]
fn avoidance_rephrased_as_negation_is_not_a_negation_flip() {
    let morphology = Morphology::new().unwrap();
    // 「防ぐ」「なくなる」を「〜ない（ようにする）」で言い直しても、文末の述語の向きは変わらない。
    for (before, after) in [
        (
            "再配信による二重処理を防ぐ。\n",
            "再配信されても二重に処理しないようにする。\n",
        ),
        (
            "第三に、データベース更新とメッセージ発行の不整合を防ぐ。\n",
            "第三に、データベースの更新とメッセージの発行がずれないようにする。\n",
        ),
        (
            "これでDBだけ更新されて通知が消える不整合がなくなる。\n",
            "DBだけ更新されて通知が送られない不整合は、これで起きなくなる。\n",
        ),
        (
            "ジョブにはトークン単位の冪等キーを付与し、重複登録を防止している。\n",
            "ジョブにはトークンごとの冪等キーを付け、重複して登録されないようにしている。\n",
        ),
        (
            "14:42に正常化を確認した。\n",
            "14:42にはタイムアウトが出なくなったことを確認した。\n",
        ),
        (
            "毒メッセージがキューを詰まらせる事故は、これで防げる。\n",
            "こうすれば、処理できない毒メッセージが先頭に残ってキューが進まなくなる事故を防げる。\n",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "negation_changed"),
            "{before} -> {after}: {found:?}"
        );
    }
    // 回避の語そのものを打ち消した場合と、文末の肯定・否定を入れ替えた場合は示す。
    for (before, after) in [
        (
            "重複送信による二重課金を防ぐ。\n",
            "重複送信による二重課金を防がない。\n",
        ),
        // 文末は同じでも、両方にある語（確認）の打ち消しが外れた。
        (
            "内容を確認せずにファイルを保存する。\n",
            "内容を確認してファイルを保存する。\n",
        ),
        (
            "設定は3日ごとに保存します。\n",
            "設定は3日ごとに保存しません。\n",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            has(&found, "negation_changed"),
            "{before} -> {after}: {found:?}"
        );
    }
}

#[test]
fn choosing_one_versus_all_is_reported() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        (
            "AまたはBのどちらかが必要です。\n",
            "AとBの両方が必要です。\n",
        ),
        (
            "どちらか一方を選んでください。\n",
            "両方を選んでください。\n",
        ),
        ("AとBのすべてを提出する。\n", "AとBのいずれかを提出する。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, "choice_changed").as_deref(),
            Some("warn"),
            "{before} -> {after}: {found:?}"
        );
    }
    for (before, after) in [
        (
            "AかBのいずれかを選ぶ。\n",
            "AかBのいずれかを選んでください。\n",
        ),
        ("両方の設定を確認する。\n", "両方の設定を見直す。\n"),
        ("AまたはBを選ぶ。\n", "AかBのどちらかを選ぶ。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "choice_changed"),
            "{before} -> {after}: {found:?}"
        );
    }
}

#[test]
fn a_relation_strengthened_into_a_cause_is_a_warning() {
    let morphology = Morphology::new().unwrap();
    for after in [
        "障害はリトライが原因だ。\n",
        "障害はリトライによって引き起こされた。\n",
    ] {
        let found = categories("障害はリトライと関連している。\n", after, &morphology);
        assert_eq!(
            severity_of(&found, "causal_changed").as_deref(),
            Some("warn"),
            "{after}: {found:?}"
        );
    }
    // 関連を述べていない文に因果を足しただけなら、従来どおり info。
    let found = categories(
        "障害が起きた。\n",
        "設定の誤りのため、障害が起きた。\n",
        &morphology,
    );
    assert_eq!(
        severity_of(&found, "causal_changed").as_deref(),
        Some("info")
    );
}

#[test]
fn a_negated_noun_predicate_turned_into_an_action_is_a_negation_flip() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        ("この機能は未実装です。\n", "この機能を実装します。\n"),
        ("その設定は不要だ。\n", "その設定は必要だ。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            has(&found, "negation_changed"),
            "{before} -> {after}: {found:?}"
        );
    }
    // 「未満」は打ち消しではない。
    let found = categories("10件未満です。\n", "10件未満となります。\n", &morphology);
    assert!(!has(&found, "negation_changed"), "{found:?}");
}

#[test]
fn hedges_of_the_same_strength_are_interchangeable() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        ("負荷が原因と思われます。\n", "負荷が原因の見込みです。\n"),
        (
            "負荷が原因かもしれません。\n",
            "負荷が原因である恐れがあります。\n",
        ),
        ("おそらく負荷が原因だろう。\n", "負荷が原因と考えられる。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "certainty_changed"),
            "{before} -> {after}: {found:?}"
        );
    }
    // 推量を外して言い切った書き換えは示す。
    let found = categories(
        "負荷が原因かもしれません。\n",
        "負荷が原因です。\n",
        &morphology,
    );
    assert_eq!(
        severity_of(&found, "certainty_changed").as_deref(),
        Some("warn"),
        "{found:?}"
    );
}

#[test]
fn an_added_guarantee_is_a_warning_and_polite_promises_stay_info() {
    let morphology = Morphology::new().unwrap();
    for after in [
        "データは暗号化されることを保証する。\n",
        "データの暗号化は担保されている。\n",
    ] {
        let found = categories("データは暗号化される。\n", after, &morphology);
        assert_eq!(
            severity_of(&found, "promise_added").as_deref(),
            Some("warn"),
            "{after}: {found:?}"
        );
    }
    let found = categories("資料を送る。\n", "資料をお送りいたします。\n", &morphology);
    assert_eq!(
        severity_of(&found, "promise_added").as_deref(),
        Some("info"),
        "{found:?}"
    );
}

#[test]
fn revision_clock_values_distinguish_meridiem_minutes_and_duration() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        ("開場は午前9時です。", "開場は午後9時です。"),
        ("受付は午後3時半です。", "受付は15時です。"),
        ("受付は午後3時です。", "受付は3時です。"),
        ("開始は午前12時です。", "開始は午後12時です。"),
        ("締切は15時30分です。", "締切は15時31分です。"),
        ("締切は09時05分です。", "締切は09:06です。"),
        ("受付は15時以降です。", "受付は15時です。"),
        ("作業は3時間です。", "作業は3時です。"),
        ("縮尺は1:100です。", "縮尺は1:101です。"),
        (
            "受付は午後3時、定員は30人です。",
            "受付は15時、定員は31人です。",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, "number_changed").as_deref(),
            Some("warn"),
            "{before} -> {after}: {found:?}"
        );
    }
}

#[test]
fn revision_clock_values_agree_in_twelve_and_twenty_four_hour_notation() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        ("受付は午後3時30分です。", "受付は15時30分です。"),
        ("受付は午後 ３ 時半です。", "受付は１５：３０です。"),
        ("受付は午後3時半です。", "受付は１５　時　３０　分です。"),
        ("受付は15 時 半です。", "受付は15時30分です。"),
        ("開場は午前9時です。", "開場は09:00です。"),
        ("受付は09時05分です。", "受付は09:05です。"),
        ("開場は10時5分です。", "開場は10:05です。"),
        ("解散は11時00分です。", "解散は11:00です。"),
        ("受付は午前０９時０５分です。", "受付は9時5分です。"),
        ("締切は09時05分以降です。", "締切は9:05以降です。"),
        ("開場は午後0時です。", "開場は12時です。"),
        (
            "開場は午後3時、閉場は午後6時です。",
            "閉場は18時、開場は15時です。",
        ),
        ("作業は3時間30分です。", "作業は３時間３０分です。"),
    ] {
        for (left, right) in [(before, after), (after, before)] {
            let found = categories(left, right, &morphology);
            assert!(
                !has(&found, "number_changed"),
                "{left} -> {right}: {found:?}"
            );
        }
    }
}

#[test]
fn revision_table_clocks_warn_only_for_changed_times() {
    let morphology = Morphology::new().unwrap();
    let table = |time: &str| format!("| 催し | 時刻 |\n|---|---|\n|受付|{time}|\n");
    let before = table("午後3時半");
    for (time, severity) in [("15:30", "info"), ("午前3時半", "warn")] {
        let found = categories(&before, &table(time), &morphology);
        assert_eq!(
            severity_of(&found, "table_changed").as_deref(),
            Some(severity),
            "{found:?}"
        );
    }
}

#[test]
fn revision_clock_assignments_survive_value_deduplication() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        (
            "集合は午前8時、解散は午後8時です。",
            "集合は午後8時、解散は午前8時です。",
        ),
        ("集合は午後3時。解散は午後6時。", "集合は18時。解散は15時。"),
        (
            "集合は9時です。解散は15時です。",
            "集合は15時です。解散は15時です。",
        ),
    ] {
        let report = diff::compare(before, after, &morphology).unwrap();
        let changes = report
            .findings
            .iter()
            .filter(|f| matches!(f.category.as_str(), "number_changed" | "value_swapped"))
            .collect::<Vec<_>>();
        assert_eq!(
            changes.len(),
            1,
            "{before} -> {after}: {:?}",
            report.findings
        );
        assert_eq!(changes[0].severity, "warn");
        if changes[0].category == "value_swapped" {
            assert!(changes[0].detail.contains("集合"), "{}", changes[0].detail);
        }
    }
}

#[test]
fn comparison_signs_weekdays_and_durations_are_compared_as_values() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        ("p<0.05で有意だった。\n", "p>0.05で有意だった。\n"),
        (
            "月曜から金曜まで対応する。\n",
            "月曜から土曜まで対応する。\n",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            has(&found, "number_changed"),
            "{before} -> {after}: {found:?}"
        );
    }
    // かっこで書いた曜日と「土曜日」は同じ値。
    let found = categories(
        "10月3日(土)に作業する。\n",
        "10月3日土曜日に作業する。\n",
        &morphology,
    );
    assert!(!has(&found, "number_changed"), "{found:?}");
    // 「30日」→「30日間」は期間の言い換えが多いので info。「3日」は日付とも読めるため示しは残す。
    for (before, after) in [
        ("ログを30日保持する。\n", "ログを30日間保持する。\n"),
        ("2年運用した。\n", "2年間運用した。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, "number_changed").as_deref(),
            Some("info"),
            "{before} -> {after}: {found:?}"
        );
    }
    // ほかの値も変わっていれば warn のまま。
    let found = categories(
        "ログを30日保持する。\n",
        "ログを60日間保持する。\n",
        &morphology,
    );
    assert_eq!(
        severity_of(&found, "number_changed").as_deref(),
        Some("warn"),
        "{found:?}"
    );
}

#[test]
fn frequency_changes_are_reported() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        ("毎日バックアップする。\n", "毎週バックアップする。\n"),
        ("ときどき失敗する。\n", "いつも失敗する。\n"),
        ("定期的にログを確認する。\n", "ログを確認する。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, "frequency_changed").as_deref(),
            Some("warn"),
            "{before} -> {after}: {found:?}"
        );
    }
    let found = categories(
        "毎日バックアップを取る。\n",
        "毎日バックアップする。\n",
        &morphology,
    );
    assert!(!has(&found, "frequency_changed"), "{found:?}");
}

#[test]
fn dropping_an_example_marker_closes_the_list() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "PDFなどの形式に対応する。\n",
        "PDFの形式に対応する。\n",
        &morphology,
    );
    assert_eq!(
        severity_of(&found, "condition_changed").as_deref(),
        Some("warn"),
        "{found:?}"
    );
    // 例示の言い方を替えただけなら示さない。
    let found = categories(
        "PDFやCSVなどの形式に対応する。\n",
        "PDFやCSVといった形式に対応する。\n",
        &morphology,
    );
    assert!(!has(&found, "condition_changed"), "{found:?}");
}

#[test]
fn equivalent_frequency_and_example_wordings_are_not_reported() {
    let morphology = Morphology::new().unwrap();
    for (before, after, category) in [
        (
            "確認に毎回モックが要る。\n",
            "確認するたびにモックが要る。\n",
            "frequency_changed",
        ),
        // 「冪等」の「等」は例示ではない。
        (
            "冪等性を保証する仕組みを入れる。\n",
            "処理済みかを確かめる仕組みを入れる。\n",
            "condition_changed",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(!has(&found, category), "{before} -> {after}: {found:?}");
    }
    // 例示の語が1つ残っていれば、一覧は閉じていない。
    let found = categories(
        "AなどのファイルとBなどの形式に対応する。\n",
        "AのファイルとBなどの形式に対応する。\n",
        &morphology,
    );
    assert_ne!(
        severity_of(&found, "condition_changed").as_deref(),
        Some("warn"),
        "{found:?}"
    );
}

#[test]
fn proper_nouns_missing_from_the_original_are_warnings() {
    let morphology = Morphology::new().unwrap();
    let found = categories(
        "来週の会議で方針を決めます。\n",
        "来週の会議で、佐藤部長と大阪支社の方針を決めます。\n",
        &morphology,
    );
    assert_eq!(
        severity_of(&found, "proper_noun_added").as_deref(),
        Some("warn"),
        "{found:?}"
    );
    // 元の文書の別の文にある名前を移しただけなら、足した事実ではない。
    let found = categories(
        "佐藤さんが担当します。\n\n来週に決めます。\n",
        "担当は決まっています。\n\n来週、佐藤さんと決めます。\n",
        &morphology,
    );
    assert!(!has(&found, "proper_noun_added"), "{found:?}");
}

#[test]
fn twenty_four_hour_rewrites_keep_the_same_time() {
    let morphology = Morphology::new().unwrap();
    for (before, after) in [
        (
            "受付は午後3時に始まります。\n",
            "受付は15時に始まります。\n",
        ),
        ("点検は午前9時からです。\n", "点検は9時からです。\n"),
    ] {
        let found = categories(before, after, &morphology);
        assert!(!has(&found, "number_changed"), "{before} {found:?}");
    }
    let found = categories("受付は午後3時です。\n", "受付は16時です。\n", &morphology);
    assert!(has(&found, "number_changed"), "{found:?}");
}

#[test]
fn swapped_roles_and_values_are_warnings() {
    let morphology = Morphology::new().unwrap();
    for (before, after, category) in [
        (
            "田中さんが佐藤さんに説明した。\n",
            "佐藤さんが田中さんに説明した。\n",
            "role_swapped",
        ),
        (
            "部長が承認した案を課長が修正した。\n",
            "課長が承認した案を部長が修正した。\n",
            "role_swapped",
        ),
        (
            "小学生は午後3時から、中学生は午後6時から入場します。\n",
            "小学生は18時から、中学生は15時から入場します。\n",
            "value_swapped",
        ),
        (
            "Aプランは月額1000円で、Bプランは月額2000円です。\n",
            "Aプランは月額2000円で、Bプランは月額1000円です。\n",
            "value_swapped",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, category).as_deref(),
            Some("warn"),
            "{before} {found:?}"
        );
    }
    // 語順だけを変えた文と、項目ごと並べ替えた文は、結び付きが変わっていない。
    for (before, after) in [
        (
            "田中さんが佐藤さんに説明した。\n",
            "佐藤さんに田中さんが説明した。\n",
        ),
        (
            "Aプランは月額1000円で、Bプランは月額2000円です。\n",
            "Bプランは月額2000円で、Aプランは月額1000円です。\n",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "role_swapped") && !has(&found, "value_swapped"),
            "{before} {found:?}"
        );
    }
}

#[test]
fn removed_scope_words_are_warnings() {
    let morphology = Morphology::new().unwrap();
    for (before, after, category) in [
        (
            "参加者全員に資料を配ります。\n",
            "参加者に資料を配ります。\n",
            "quantifier_removed",
        ),
        (
            "月末までに報告書を提出してください。\n",
            "月末に報告書を提出してください。\n",
            "deadline_removed",
        ),
        (
            "受領後14日以内に返品してください。\n",
            "受領後14日に返品してください。\n",
            "deadline_removed",
        ),
        (
            "電話かメールで連絡してください。\n",
            "電話とメールで連絡してください。\n",
            "choice_changed",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert_eq!(
            severity_of(&found, category).as_deref(),
            Some("warn"),
            "{before} {found:?}"
        );
    }
    for (before, after, category) in [
        // 同じ集まりの言い換えと、期限を言い直した書き換え。
        (
            "書類は漏れなく確認します。\n",
            "書類はすべて確認します。\n",
            "quantifier_removed",
        ),
        (
            "会議より前に資料を読んでください。\n",
            "会議の前に資料を読んでください。\n",
            "deadline_removed",
        ),
        (
            "ファイルは5MB以内にしてください。\n",
            "ファイルは5MBにしてください。\n",
            "deadline_removed",
        ),
        (
            "3か月ごとに見直します。\n",
            "3か月ごとに確認します。\n",
            "choice_changed",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(!has(&found, category), "{before} {found:?}");
    }
}

/// 期待する候補が warn で出る組と、出ない組をまとめて確かめる。
fn assert_warns(cases: &[(&str, &str, &str)], morphology: &Morphology) {
    for (before, after, category) in cases {
        let found = categories(before, after, morphology);
        assert_eq!(
            severity_of(&found, category).as_deref(),
            Some("warn"),
            "{before} → {after} {found:?}"
        );
    }
}

fn assert_silent(cases: &[(&str, &str, &str)], morphology: &Morphology) {
    for (before, after, category) in cases {
        let found = categories(before, after, morphology);
        assert!(!has(&found, category), "{before} → {after} {found:?}");
    }
}

#[test]
fn people_swapped_between_topics_are_warnings() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[
            (
                "前半の司会は中村さん、後半は小林さんが務めます。\n",
                "前半の司会は小林さん、後半は中村さんが務めます。\n",
                "person_swapped",
            ),
            // 文を分けた書き換えと、3人の巡り。
            (
                "午前の案内は森さんです。午後の案内は林さんです。\n",
                "午前の案内は林さんです。午後の案内は森さんです。\n",
                "person_swapped",
            ),
            (
                "東口は石井さん、西口は岡田さん、南口は前田さんが立ちます。\n",
                "東口は岡田さん、西口は前田さん、南口は石井さんが立ちます。\n",
                "person_swapped",
            ),
        ],
        &morphology,
    );
    assert_silent(
        &[
            // 話題の順だけを入れ替えた、敬称だけを変えた、片方の人だけを替えた。
            (
                "前半の司会は中村さん、後半は小林さんが務めます。\n",
                "後半は小林さん、前半の司会は中村さんが務めます。\n",
                "person_swapped",
            ),
            (
                "前半の司会は中村さん、後半は小林さんが務めます。\n",
                "前半の司会は中村様、後半は小林様が務めます。\n",
                "person_swapped",
            ),
            (
                "前半の司会は中村さん、後半は小林さんが務めます。\n",
                "前半の司会は山本さん、後半は小林さんが務めます。\n",
                "person_swapped",
            ),
        ],
        &morphology,
    );
}

#[test]
fn negation_moved_to_another_topic_is_a_warning() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[(
            "社内では私物の端末を使わず、出張先では貸与の端末を使います。\n",
            "社内では私物の端末を使います。出張先では貸与の端末を使いません。\n",
            "negation_moved",
        )],
        &morphology,
    );
    assert_silent(
        &[
            // 否定の位置を保って文を分けた書き換えと、否定の言い方だけを変えた書き換え。
            (
                "社内では私物の端末を使わず、出張先では貸与の端末を使います。\n",
                "社内では私物の端末を使いません。出張先では貸与の端末を使います。\n",
                "negation_moved",
            ),
            (
                "東館は対応していません。西館は対応しています。\n",
                "東館は未対応です。西館は対応済みです。\n",
                "negation_moved",
            ),
        ],
        &morphology,
    );
}

#[test]
fn negation_kept_in_direction_or_in_a_split_sentence_has_not_moved() {
    let morphology = Morphology::new().unwrap();
    assert_silent(
        &[
            // 「避ける」→「〜しないようにする」は同じ向き。「止めずに」は分けた文に残っている。
            (
                "障害が出た処理は時間をおいて再実行し、外部サービスへの過負荷を避ける。期限を過ぎた注文は保留キューへ退避し、受付を止めずに後から確認できるようにする。\n",
                "障害が出た処理には時間をおいて再実行させ、外部サービスに負荷がかからないようにする。期限を過ぎた注文は保留キューへ移す。これにより、受付を止めずに後から確認できる。\n",
                "negation_moved",
            ),
            // 話題から外れた否定の語が、話題のない文に打ち消したまま残っている。
            (
                "支店は在庫を倉庫に戻さず、店頭で販売する。本店は新商品を扱う。\n",
                "支店は店頭で販売する。これにより在庫を倉庫に戻さずに済む。本店は新商品を扱わない。\n",
                "negation_moved",
            ),
        ],
        &morphology,
    );
}

#[test]
fn dates_ranges_and_phone_numbers_keep_their_values() {
    let morphology = Morphology::new().unwrap();
    assert_silent(
        &[
            (
                "2024-01-15に設定を変更しました。\n",
                "設定は2024-01-15に変更しました。\n",
                "number_changed",
            ),
            (
                "対応版は1.2-1.4です。\n",
                "対応しているのは1.2-1.4です。\n",
                "number_changed",
            ),
            (
                "対象は10-20件です。\n",
                "対象は10〜20件です。\n",
                "number_changed",
            ),
            (
                "窓口は03-5555-0123です。\n",
                "窓口は03-5555-0123になります。\n",
                "number_changed",
            ),
        ],
        &morphology,
    );
    assert_warns(
        &[
            // 書き方を変えた日付は、変更前と同じく値の変化として示す。
            (
                "公開は2024-01-15です。\n",
                "公開は2024年1月15日です。\n",
                "number_changed",
            ),
            (
                "公開は2024-01-15です。\n",
                "公開は2024-01-16です。\n",
                "number_changed",
            ),
            (
                "前年比-3%でした。\n",
                "前年比3%でした。\n",
                "number_changed",
            ),
            (
                "対象は10-20件です。\n",
                "対象は10-30件です。\n",
                "number_changed",
            ),
        ],
        &morphology,
    );
}

#[test]
fn nested_subjects_swapped_are_role_swaps() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[(
            "昨日の会議で、課長が担当者が説明することを止めた。\n",
            "昨日の会議で、課長が説明することを担当者が止めた。\n",
            "role_swapped",
        )],
        &morphology,
    );
    // 「こと」で並べた節の順を入れ替えただけなら、誰が何をするかは変わらない。
    assert_silent(
        &[(
            "課長が、担当者が説明することと部長が承認することを求めた。\n",
            "課長が、部長が承認することと担当者が説明することを求めた。\n",
            "role_swapped",
        )],
        &morphology,
    );
}

#[test]
fn accounting_signs_and_clock_times_are_compared_as_values() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[
            (
                "経常利益は前期比▲4.5%でした。\n",
                "経常利益は前期比4.5%でした。\n",
                "number_changed",
            ),
            (
                "窓口は8:30に開きます。\n",
                "窓口は8時に開きます。\n",
                "number_changed",
            ),
            // 伏せた番号は、伏せて消えた数を示す。
            (
                "番号は03-5555-0123です。\n",
                "番号は03-****-0123です。\n",
                "number_changed",
            ),
        ],
        &morphology,
    );
    assert_silent(
        &[
            (
                "経常利益は△80万円でした。\n",
                "経常利益は-80万円でした。\n",
                "number_changed",
            ),
            (
                "経常利益は▲4%でした。\n",
                "経常利益は4%減でした。\n",
                "number_changed",
            ),
            (
                "株価は▲2%、出来高は▼5%でした。\n",
                "株価は2%、出来高は▼5%でした。\n",
                "number_changed",
            ),
            (
                "窓口は17:00に閉まります。\n",
                "窓口は17時に閉まります。\n",
                "number_changed",
            ),
        ],
        &morphology,
    );
    let report = diff::compare(
        "番号は03-5555-0123です。\n",
        "番号は03-****-0123です。\n",
        &morphology,
    )
    .unwrap();
    let detail = &report.findings[0].detail;
    assert!(
        detail.contains("「5555」") && !detail.contains("-0123"),
        "{detail}"
    );
}

#[test]
fn boundary_wording_changes_are_warnings() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[
            (
                "5分を超えたら打ち切ります。\n",
                "5分以上なら打ち切ります。\n",
                "boundary_changed",
            ),
            (
                "20歳未満は申し込めません。\n",
                "20歳以下は申し込めません。\n",
                "boundary_changed",
            ),
            (
                "残量が下限に達して停止しました。\n",
                "残量が下限を超えたため停止しました。\n",
                "boundary_changed",
            ),
        ],
        &morphology,
    );
    // 境目の変化は数値の候補に重ねない。
    let found = categories(
        "5分を超えたら打ち切ります。\n",
        "5分以上なら打ち切ります。\n",
        &morphology,
    );
    assert!(!has(&found, "number_changed"), "{found:?}");
    assert_silent(
        &[
            // 打ち消しと禁止の「超えない」は、その値を含む上限。
            (
                "添付は5MBを超えないようにします。\n",
                "添付は5MB以下にします。\n",
                "boundary_changed",
            ),
            (
                "添付は5MBを超えないようにします。\n",
                "添付は5MB以下にします。\n",
                "number_changed",
            ),
            (
                "気温が35度を超えたら休みます。\n",
                "気温が35度を上回ったら休みます。\n",
                "boundary_changed",
            ),
            (
                "参加は50人を超えられません。\n",
                "参加が50人を超えると締め切ります。\n",
                "boundary_changed",
            ),
            (
                "売上は予想を超える伸びでした。\n",
                "売上は予想以上の伸びでした。\n",
                "boundary_changed",
            ),
        ],
        &morphology,
    );
    // 上限と下限の向きが逆になった値は、数値の変化として残す。
    let found = categories(
        "30件以上なら通知します。\n",
        "30件以下なら通知します。\n",
        &morphology,
    );
    assert!(has(&found, "number_changed"), "{found:?}");
}

#[test]
fn changed_guarantees_are_warnings_but_restated_ones_are_not() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[
            (
                "Liteプランの会員にも返金を保証します。\n",
                "Plusプランの会員にも返金を保証します。\n",
                "promise_added",
            ),
            (
                "旧端末は来年も修理を保証します。\n",
                "新端末は来年も修理を保証します。\n",
                "promise_added",
            ),
            (
                "年間契約のみ、返金を保証します。\n",
                "年間契約も、返金を保証します。\n",
                "promise_added",
            ),
        ],
        &morphology,
    );
    assert_silent(
        &[
            (
                "当社は品質の維持を約束します。\n",
                "弊社は品質の維持を約束します。\n",
                "promise_added",
            ),
            (
                "当社は品質の維持を約束します。\n",
                "弊社は品質の維持を約束します。\n",
                "subject_added",
            ),
            (
                "ご契約中の方には修理を保証します。\n",
                "ご契約の方には修理を保証します。\n",
                "promise_added",
            ),
            (
                "年間契約のみ、返金を保証します。\n",
                "年間契約だけ、返金を保証します。\n",
                "promise_added",
            ),
        ],
        &morphology,
    );
}

#[test]
fn obligation_and_request_restatements() {
    let morphology = Morphology::new().unwrap();
    assert_warns(
        &[
            (
                "押印は必須ではありません。\n",
                "押印は不要です。\n",
                "obligation_changed",
            ),
            // 望みの形の依頼を、依頼でない文にした。
            (
                "日程をご連絡いただけますと幸いです。\n",
                "日程を連絡します。\n",
                "sentence_function_changed",
            ),
        ],
        &morphology,
    );
    let found = categories(
        "押印は必須ではありません。\n",
        "押印は不要です。\n",
        &morphology,
    );
    assert!(!has(&found, "certainty_changed"), "{found:?}");
    let found = categories(
        "日程をご連絡いただけますと幸いです。\n",
        "日程を連絡します。\n",
        &morphology,
    );
    assert!(!has(&found, "condition_changed"), "{found:?}");
    for (before, after) in [
        // 問いの形の依頼を依頼の文に、打ち消した禁止を許可に、不要を「しなくてかまわない」に。
        (
            "見積書をお送りいただけますでしょうか。\n",
            "見積書を送ってください。\n",
        ),
        (
            "ペットの同伴は禁止されていません。\n",
            "ペットを同伴してもかまいません。\n",
        ),
        ("返信は不要です。\n", "返信しなくてかまいません。\n"),
        (
            "全員が受講する必要があります。\n",
            "全員の受講が必要です。\n",
        ),
    ] {
        let found = categories(before, after, &morphology);
        assert!(
            !has(&found, "sentence_function_changed")
                && !has(&found, "certainty_changed")
                && !has(&found, "obligation_changed"),
            "{before} → {after} {found:?}"
        );
    }
}

#[test]
fn noun_conditions_are_counted_on_both_sides() {
    let morphology = Morphology::new().unwrap();
    // 「雨天の場合は」と「雨が降ったら」は、どちらも条件の句。
    let found = categories(
        "雨天の場合は、延期します。\n",
        "雨が降ったら、延期します。\n",
        &morphology,
    );
    assert!(!has(&found, "condition_changed"), "{found:?}");
    let found = categories(
        "雨天の場合は、延期します。\n",
        "延期します。\n",
        &morphology,
    );
    assert_eq!(
        severity_of(&found, "condition_changed").as_deref(),
        Some("warn"),
        "{found:?}"
    );
    let found = categories(
        "その場合は、窓口に連絡します。\n",
        "窓口に連絡します。\n",
        &morphology,
    );
    assert!(!has(&found, "condition_changed"), "{found:?}");
}
