//! `--doc-type`: 文書の種類による規則の出し分けと、`slide_comma`。
//! nanaism/yomiyasuの種類ごとの規則の考え方を取り込んだ。例文はどれも自作。

use std::fs;
use std::path::Path;

use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;
use suiko::{lint, morphology::Morphology};

fn categories(body: &str, genre: Option<&str>, doc_type: Option<&str>) -> Vec<String> {
    let morphology = Morphology::new().unwrap();
    let mut report = lint::analyze(body, &morphology, genre, true).unwrap();
    if let Some(doc_type) = doc_type {
        lint::apply_doc_type(&mut report, body, doc_type);
    }
    report
        .findings
        .iter()
        .map(|finding| finding.category.clone())
        .collect()
}

fn slide_details(body: &str) -> Vec<String> {
    let morphology = Morphology::new().unwrap();
    let mut report = lint::analyze(body, &morphology, Some("tech"), true).unwrap();
    lint::apply_doc_type(&mut report, body, "slides");
    report
        .findings
        .iter()
        .filter(|finding| finding.category == "slide_comma")
        .map(|finding| finding.detail.clone())
        .collect()
}

fn lint_json(dir: &Path, args: &[&str]) -> Value {
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir)
        .args(["lint", "--json", "--no-reading-load"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn slide_comma_points_at_pause_commas_in_one_line_items() {
    for (line, hit) in [
        ("- だから、引き継ぎの資料を先に作った", "「だから、」"),
        ("- 振り返れば、最初の見積もりが甘かった", "「振り返れば、」"),
        (
            "- 会議が終わるまでに、結論を一つに絞る",
            "「会議が終わるまでに、」",
        ),
        (
            "- 新しい手順では、確認を1回にまとめる",
            "「新しい手順では、」",
        ),
        ("- 古い仕組みを、少しずつ置き換えた", "「古い仕組みを、」"),
        ("- 【結論】結局、元の設定に戻した", "「結局、」"),
        ("（1）まず、今の手順を書き出す", "「まず、」"),
        (
            "- [議事録](https://example.com/m)を、先に配る",
            "「議事録を、」",
        ),
    ] {
        let details = slide_details(&format!("{line}\n"));
        assert_eq!(details.len(), 1, "{line}");
        assert!(details[0].contains(hit), "{line}: {}", details[0]);
    }
}

#[test]
fn slide_comma_keeps_commas_that_carry_meaning() {
    for line in [
        "- 雨なら、屋内で集まる",
        "- 手順を変えたので、問い合わせが減った",
        "- 試験は通ったのに、本番で落ちた",
        "- 予算、人数、期限を先に決める",
        "- その夜、直す前と後を比べた",
        "- 移行では、担当者が手順を読み上げた",
        "- 変わったのは、画面、帳票、通知",
        "- 「早さより、確かさ」を合言葉にした",
        "- 急ぐときは、電話で連絡する",
        "- 早く出すためには、手順を減らす",
        "- 費用を、人数を、期限を先に決める",
        // 続きの行がある項目と、60字を超える行は見ない。
        "- だから、引き継ぎの資料を先に作った\n  担当者が交代するため",
        "- だから、問い合わせが多い日は二人で受ける体制にした場合の費用と一人で受けたときの待ち時間を比べて、どちらにするかを来月の定例会議で決める予定です",
    ] {
        assert!(slide_details(&format!("{line}\n")).is_empty(), "{line}");
    }
}

#[test]
fn slide_comma_lists_every_comma_in_headings_except_the_title() {
    let body = "# 移行の報告、まとめ\n\n## 背景、課題、打ち手\n\n## 「はい、いいえ」で答える\n\n## 件数は１２，０００件\n";
    let details = slide_details(body);
    assert_eq!(details.len(), 1, "{details:?}");
    assert!(
        details[0].contains("「背景、」「課題、」"),
        "{}",
        details[0]
    );
    // `# `の見出しが2つ以上あれば題はなく、どの見出しも見る（Marpの各ページの見出し）。
    let marp = "# 一枚目、背景\n\n# 二枚目、課題\n";
    assert_eq!(slide_details(marp).len(), 2);
}

#[test]
fn slide_comma_does_not_repeat_pause_comma_rules() {
    let body = "- 手順は、毎回確認する\n- 結果を、記録する\n";
    let found = categories(body, Some("tech"), Some("slides"));
    assert!(found.contains(&"short_topic_comma".to_owned()), "{found:?}");
    assert!(
        found.contains(&"short_object_comma".to_owned()),
        "{found:?}"
    );
    assert!(!found.contains(&"slide_comma".to_owned()), "{found:?}");
}

#[test]
fn slide_comma_runs_only_for_slides() {
    let body = "## 背景、課題\n\n- だから、資料を先に作った\n";
    for doc_type in [None, Some("article"), Some("manual"), Some("mail")] {
        assert!(
            !categories(body, Some("tech"), doc_type).contains(&"slide_comma".to_owned()),
            "{doc_type:?}"
        );
    }
}

#[test]
fn doc_type_turns_off_rules_that_fit_the_type() {
    let body = "設定を見直して、性能を改善。\n\n手順は、毎回確認する。\n\n結果を、記録する。\n";
    let has = |doc_type: Option<&str>, category: &str| {
        categories(body, None, doc_type).contains(&category.to_owned())
    };
    for category in ["te_nominal_stop", "short_topic_comma", "short_object_comma"] {
        assert!(has(None, category), "{category}");
    }
    assert!(!has(Some("slides"), "te_nominal_stop"));
    assert!(has(Some("article"), "te_nominal_stop"));
    for doc_type in ["promo", "script"] {
        assert!(!has(Some(doc_type), "short_topic_comma"), "{doc_type}");
        assert!(!has(Some(doc_type), "short_object_comma"), "{doc_type}");
    }
    assert!(has(Some("essay"), "short_topic_comma"));
    assert!(!has(Some("essay"), "short_object_comma"));
}

#[test]
fn promo_keeps_copy_shapes_only_when_repeated() {
    let once = "鳴りやまない、拍手。\n";
    let twice = "鳴りやまない、拍手。\n\n忘れられない、夜景。\n";
    let copies = |body: &str, doc_type: Option<&str>| {
        categories(body, None, doc_type)
            .iter()
            .filter(|category| *category == "copy_comma_noun")
            .count()
    };
    assert_eq!(copies(once, None), 1);
    assert_eq!(copies(once, Some("promo")), 0);
    assert_eq!(copies(twice, Some("promo")), 2);
}

#[test]
fn type_only_document_rules_follow_the_doc_type() {
    let dialogue = "「おはようございます。」\n".repeat(10);
    let report = "2024年の売上は120万円で、前年より15%増え、3店舗で販売した。\n".repeat(40);
    let has = |body: &str, genre: Option<&str>, doc_type: Option<&str>, category: &str| {
        categories(body, genre, doc_type).contains(&category.to_owned())
    };
    // 種類を指定しなければ、これまでどおり --genre essay で両方を出す。
    assert!(has(&dialogue, Some("essay"), None, "dialogue_period"));
    assert!(has(&report, Some("essay"), None, "essay_report_density"));
    assert!(!has(&dialogue, None, None, "dialogue_period"));
    // 種類を指定したら、台詞の句点はscriptだけ、一人称と数字の密度はessayだけ。
    assert!(has(
        &dialogue,
        Some("tech"),
        Some("script"),
        "dialogue_period"
    ));
    assert!(!has(
        &dialogue,
        Some("essay"),
        Some("essay"),
        "dialogue_period"
    ));
    assert!(has(
        &report,
        Some("essay"),
        Some("essay"),
        "essay_report_density"
    ));
    assert!(!has(
        &report,
        Some("essay"),
        Some("script"),
        "essay_report_density"
    ));
    assert!(!has(
        &report,
        Some("essay"),
        Some("promo"),
        "essay_report_density"
    ));
}

#[test]
fn mail_skips_only_reply_phrases_and_emoji() {
    let body =
        "ご質問ありがとうございます。\n\n重要なのは、期限です。🎉🎉🎉\n\n参考になれば幸いです。\n";
    let morphology = Morphology::new().unwrap();
    let mut report = lint::analyze(body, &morphology, Some("business"), true).unwrap();
    lint::apply_doc_type(&mut report, body, "mail");
    let excerpts = report
        .findings
        .iter()
        .map(|finding| (finding.category.as_str(), finding.excerpt.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(excerpts.len(), 1, "{excerpts:?}");
    assert_eq!(excerpts[0].0, "forbidden_phrase");
    assert!(excerpts[0].1.contains("重要なのは"));
    let skipped = report.stats.skipped_by_doc_type.unwrap();
    assert_eq!(skipped["boilerplate_closing"], 1);
    assert_eq!(skipped["forbidden_phrase"], 1);
    assert_eq!(skipped["high_emoji_symbol_density"], 1);
    assert_eq!(report.stats.total_findings, 1);
}

#[test]
fn lint_json_reports_doc_type_genre_and_skipped_counts() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("deck.md"),
        "# 報告\n\n## まとめ\n\n- 結局、古い設計に戻した\n",
    )
    .unwrap();
    let plain = lint_json(dir.path(), &["deck.md"]);
    assert!(plain["stats"].get("doc_type").is_none());
    assert!(plain["stats"].get("skipped_by_doc_type").is_none());
    assert_eq!(plain["stats"]["genre"], Value::Null);

    let slides = lint_json(dir.path(), &["--doc-type", "slides", "deck.md"]);
    assert_eq!(slides["stats"]["doc_type"], "slides");
    assert_eq!(slides["stats"]["genre"], "tech");
    assert_eq!(
        slides["stats"]["skipped_by_doc_type"]["boilerplate_heading"],
        1
    );
    assert_eq!(slides["stats"]["by_category"]["slide_comma"], 1);
    assert_eq!(
        slides["stats"]["total_findings"],
        slides["findings"].as_array().unwrap().len()
    );
    // 明示した --genre は種類のジャンルより優先する。
    let explicit = lint_json(
        dir.path(),
        &["--doc-type", "slides", "--genre", "business", "deck.md"],
    );
    assert_eq!(explicit["stats"]["genre"], "business");

    let human = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args([
            "lint",
            "--no-reading-load",
            "--doc-type",
            "slides",
            "deck.md",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(
        stdout.contains("文書の種類: スライド（slides）。種類に合わせて外した指摘 1件（"),
        "{stdout}"
    );
}

#[test]
fn config_doc_type_applies_and_cli_wins() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "鳴りやまない、拍手。\n").unwrap();
    fs::write(
        dir.path().join(".suiko.toml"),
        "version = 1\ndoc_type = \"promo\"\n",
    )
    .unwrap();
    let configured = lint_json(dir.path(), &["a.md"]);
    assert_eq!(configured["stats"]["doc_type"], "promo");
    assert_eq!(configured["stats"]["genre"], "essay");
    let overridden = lint_json(dir.path(), &["--doc-type", "article", "a.md"]);
    assert_eq!(overridden["stats"]["doc_type"], "article");
    assert_eq!(overridden["stats"]["genre"], "tech");
    // 設定の genre は種類のジャンルより優先する。
    fs::write(
        dir.path().join(".suiko.toml"),
        "version = 1\ngenre = \"business\"\ndoc_type = \"promo\"\n",
    )
    .unwrap();
    assert_eq!(
        lint_json(dir.path(), &["a.md"])["stats"]["genre"],
        "business"
    );
    fs::write(
        dir.path().join(".suiko.toml"),
        "version = 1\ndoc_type = \"leaflet\"\n",
    )
    .unwrap();
    cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["lint", "a.md"])
        .assert()
        .code(1);
}

#[test]
fn baseline_with_another_doc_type_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "鳴りやまない、拍手。\n").unwrap();
    let record = lint_json(dir.path(), &["--doc-type", "slides", "a.md"]);
    fs::write(dir.path().join("prev.json"), record.to_string()).unwrap();
    lint_json(
        dir.path(),
        &["--doc-type", "slides", "--baseline", "prev.json", "a.md"],
    );
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["lint", "--no-reading-load", "--genre", "tech"])
        .args(["--baseline", "prev.json", "a.md"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("doc_type"));
}

#[test]
fn capabilities_list_doc_types() {
    let dir = tempfile::tempdir().unwrap();
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["capabilities", "--json"])
        .output()
        .unwrap();
    let features: Value = serde_json::from_slice(&output.stdout).unwrap();
    let names = features["doc_types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "pr", "article", "incident", "proposal", "minutes", "manual", "slides", "essay",
            "formal", "promo", "mail", "paper", "script"
        ]
    );
    let lint = features["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "lint")
        .unwrap();
    assert!(
        lint["options"]
            .as_array()
            .unwrap()
            .contains(&"doc-type".into())
    );
}

#[test]
fn check_records_doc_type_and_old_records_still_verify() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("final.md"), "- だから、資料を先に作った\n").unwrap();
    let check = |extra: &[&str]| -> Value {
        let output = cargo_bin_cmd!("suiko")
            .current_dir(dir.path())
            .args(["check", "final.md", "--no-config", "--json"])
            .args(extra)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let verify = || {
        cargo_bin_cmd!("suiko")
            .current_dir(dir.path())
            .args(["verify", "final.md.suiko-check.json", "--replay"])
            .assert()
            .success();
    };
    // 種類なしの記録には doc_type のキーがない（追加前の記録と同じ形）。
    let plain = check(&[]);
    assert!(plain["check"]["options"].get("doc_type").is_none());
    verify();
    let slides = check(&["--doc-type", "slides"]);
    assert_eq!(slides["check"]["options"]["doc_type"], "slides");
    assert_eq!(
        slides["check"]["report"]["lint"]["stats"]["doc_type"],
        "slides"
    );
    verify();
}

#[test]
fn compare_applies_doc_type_to_both_sides() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let result = std::process::Command::new("git")
            .current_dir(dir.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    git(&["init", "-q"]);
    fs::write(dir.path().join("deck.md"), "- だから、資料を先に作った\n").unwrap();
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "initial",
    ]);
    fs::write(dir.path().join("deck.md"), "- 資料を先に作った\n").unwrap();
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args([
            "compare",
            "--rev",
            "HEAD",
            "deck.md",
            "--json",
            "--no-config",
        ])
        .args(["--doc-type", "slides"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["doc_type"], "slides");
    assert_eq!(result["genre"], "tech");
    let slide = result["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["category"] == "slide_comma")
        .unwrap();
    assert_eq!(slide["natural"]["resolved"], 1, "{slide}");
}
