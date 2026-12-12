//! `.suiko.toml`の`[[paths]]`（ファイルごとの文書の種類・ジャンル）と、
//! 設定で外した指摘の件数（`suppressed_by_config`）。

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;

const PATHS: &str = r#"version = 1
genre = "business"

[[paths]]
glob = "slides/**/*.md"
doc_type = "slides"

[[paths]]
glob = "blog/*"
genre = "essay"

[[paths]]
glob = "blog/**"
doc_type = "minutes"
"#;

fn run(dir: &Path, args: &[&str]) -> Output {
    cargo_bin_cmd!("suiko")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let output = run(dir, args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn workspace(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for path in ["slides/deck", "blog/2026", "notes"] {
        fs::create_dir_all(dir.path().join(path)).unwrap();
    }
    for path in [
        "slides/deck/a.md",
        "blog/b.md",
        "blog/2026/c.md",
        "notes/d.md",
    ] {
        fs::write(dir.path().join(path), "設定を保存できます。\n").unwrap();
    }
    fs::write(dir.path().join(".suiko.toml"), config).unwrap();
    dir
}

/// 各ファイルの`stats`の`genre`と`doc_type`。
fn applied(reports: &Value) -> Vec<(String, Value, Value)> {
    reports
        .as_array()
        .unwrap()
        .iter()
        .map(|report| {
            (
                report["file"].as_str().unwrap().to_owned(),
                report["stats"]["genre"].clone(),
                report["stats"]["doc_type"].clone(),
            )
        })
        .collect()
}

#[test]
fn lint_applies_the_first_matching_path_entry_per_file() {
    let dir = workspace(PATHS);
    let files = [
        "slides/deck/a.md",
        "blog/b.md",
        "blog/2026/c.md",
        "notes/d.md",
    ];
    let mut args = vec!["lint", "--json", "--no-reading-load"];
    args.extend(files);
    assert_eq!(
        applied(&json(dir.path(), &args)),
        [
            // 種類だけの表: ジャンルは最上位のbusiness（明示したジャンルが種類のジャンルより優先）。
            (
                "slides/deck/a.md".into(),
                "business".into(),
                "slides".into()
            ),
            // 最初に一致した表（blog/*）が決める。書いていない種類は最上位（なし）へ。
            ("blog/b.md".into(), "essay".into(), Value::Null),
            // `*`は「/」をまたがないので、blog/** の表が決める。
            ("blog/2026/c.md".into(), "business".into(), "minutes".into()),
            ("notes/d.md".into(), "business".into(), Value::Null),
        ]
    );
    // コマンドラインの指定が[[paths]]より優先する。
    let mut args = vec![
        "lint",
        "--json",
        "--no-reading-load",
        "--doc-type",
        "pr",
        "--genre",
        "tech",
    ];
    args.extend(files);
    assert!(
        applied(&json(dir.path(), &args))
            .iter()
            .all(|(_, genre, doc_type)| genre == "tech" && doc_type == "pr")
    );
}

#[test]
fn globs_match_paths_relative_to_the_config_directory() {
    let dir = workspace(PATHS);
    let notes = dir.path().join("notes");
    // 別のディレクトリから、設定ファイルと対象を相対パスで指定しても、設定のディレクトリから照らす。
    let reports = json(
        &notes,
        &[
            "lint",
            "--json",
            "--no-reading-load",
            "--config",
            "../.suiko.toml",
            "../slides/deck/a.md",
            "./../blog/2026/../b.md",
            "d.md",
        ],
    );
    assert_eq!(
        applied(&reports),
        [
            (
                "../slides/deck/a.md".into(),
                "business".into(),
                "slides".into()
            ),
            ("./../blog/2026/../b.md".into(), "essay".into(), Value::Null),
            ("d.md".into(), "business".into(), Value::Null),
        ]
    );
    // 設定ファイルのディレクトリの外のファイルは、どの[[paths]]にも一致しない。
    let outside = tempfile::tempdir().unwrap();
    fs::create_dir_all(outside.path().join("slides")).unwrap();
    fs::write(outside.path().join("slides/e.md"), "設定を保存できます。\n").unwrap();
    let report = json(
        dir.path(),
        &[
            "lint",
            "--json",
            "--no-reading-load",
            outside.path().join("slides/e.md").to_str().unwrap(),
        ],
    );
    assert_eq!(report["stats"]["genre"], "business");
    assert!(report["stats"].get("doc_type").is_none());
}

#[test]
fn invalid_path_entries_are_config_errors() {
    for (config, message) in [
        (
            "version = 1\n[[paths]]\nglob = \"slides/[\"\ndoc_type = \"slides\"\n",
            "paths.glob",
        ),
        (
            "version = 1\n[[paths]]\nglob = \"slides/**\"\nkind = \"slides\"\n",
            "unknown field",
        ),
        (
            "version = 1\n[[paths]]\nglob = \"slides/**\"\n",
            "doc_type か genre",
        ),
        (
            "version = 1\n[[paths]]\nglob = \"slides/**\"\ndoc_type = \"deck\"\n",
            "unknown variant",
        ),
    ] {
        let dir = workspace(config);
        let output = run(dir.path(), &["lint", "notes/d.md"]);
        assert_eq!(output.status.code(), Some(1), "{config}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("設定ファイル"), "{stderr}");
        assert!(stderr.contains(message), "{config}: {stderr}");
    }
}

#[test]
fn baseline_compatibility_uses_the_values_applied_to_each_file() {
    let dir = workspace(PATHS);
    let files = ["slides/deck/a.md", "blog/b.md"];
    let mut args = vec!["lint", "--json", "--no-reading-load"];
    args.extend(files);
    let output = run(dir.path(), &args);
    assert!(output.status.success());
    fs::write(dir.path().join("baseline.json"), &output.stdout).unwrap();
    let mut with_baseline = args.clone();
    with_baseline.extend(["--baseline", "baseline.json"]);
    assert!(run(dir.path(), &with_baseline).status.success());
    // 片方のファイルに当てる種類が変われば、そのファイルのbaselineと合わない。
    fs::write(
        dir.path().join(".suiko.toml"),
        PATHS.replace("doc_type = \"slides\"", "doc_type = \"pr\""),
    )
    .unwrap();
    let output = run(dir.path(), &with_baseline);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("doc_type") && stderr.contains("slides/deck/a.md"),
        "{stderr}"
    );
}

fn git(dir: &Path, args: &[&str]) {
    let result = Command::new("git")
        .current_dir(dir)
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
}

#[test]
fn compare_reports_the_values_applied_to_each_file() {
    let dir = workspace(PATHS);
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(
        dir.path(),
        &[
            "-c",
            "user.name=suiko",
            "-c",
            "user.email=suiko@example.invalid",
            "commit",
            "-qm",
            "base",
        ],
    );
    fs::write(
        dir.path().join("slides/deck/a.md"),
        "設定を、保存することができます。\n",
    )
    .unwrap();
    let result = json(
        dir.path(),
        &[
            "compare",
            "--rev",
            "HEAD",
            "slides/deck/a.md",
            "blog/b.md",
            "--json",
        ],
    );
    let files = result["files"].as_array().unwrap();
    assert_eq!(files[0]["genre"], "business");
    assert_eq!(files[0]["doc_type"], "slides");
    assert_eq!(files[1]["genre"], "essay");
    assert!(files[1].get("doc_type").is_none());
    // 全体の値はコマンドラインと設定の最上位のまま。
    assert_eq!(result["genre"], "business");
    assert!(result.get("doc_type").is_none());
}

#[test]
fn lint_reports_what_the_config_suppressed() {
    let dir = tempfile::tempdir().unwrap();
    let long_sentence = "この文には、分割すべき情報が含まれています".repeat(8);
    fs::write(
        dir.path().join("a.md"),
        format!("設定を、保存することができます。\n{long_sentence}。\n"),
    )
    .unwrap();
    fs::write(dir.path().join("b.md"), "設定を保存できます。\n").unwrap();
    fs::write(
        dir.path().join(".suiko.toml"),
        "version = 1\ndisabled_rules = [\"translationese_morph\", \"sentence_too_long\"]\n\n[[allow]]\ncategory = \"translationese\"\ntext = \"保存することができます\"\nreason = \"手順書の定型\"\n",
    )
    .unwrap();
    let reports = json(dir.path(), &["lint", "--json", "a.md", "b.md"]);
    let stats = &reports[0]["stats"];
    assert_eq!(stats["total_findings"], 0);
    assert_eq!(
        stats["suppressed_by_config"],
        serde_json::json!({
            "disabled_rules": {"translationese_morph": 1},
            "allow": {"translationese": 1},
        })
    );
    assert_eq!(
        reports[0]["reading_load"]["stats"]["suppressed_by_config"],
        serde_json::json!({"disabled_rules": {"sentence_too_long": 1}, "allow": {}})
    );
    // 外した指摘がないファイル・レーンには出さない。
    assert!(reports[1]["stats"].get("suppressed_by_config").is_none());
    assert!(
        reports[1]["reading_load"]["stats"]
            .get("suppressed_by_config")
            .is_none()
    );
    let output = run(dir.path(), &["lint", "a.md"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(
            "設定で外した指摘 2件（disabled_rules: translationese_morph 1件、allow: translationese 1件）"
        ),
        "{stdout}"
    );
    assert!(
        stdout.contains("設定で外した指摘 1件（disabled_rules: sentence_too_long 1件）"),
        "{stdout}"
    );
    // 設定を読まなければ、何も外さない。
    let report = json(dir.path(), &["lint", "--json", "--no-config", "a.md"]);
    assert!(report["stats"].get("suppressed_by_config").is_none());
    let stdout =
        String::from_utf8(run(dir.path(), &["lint", "--no-config", "b.md"]).stdout).unwrap();
    assert!(!stdout.contains("設定で外した指摘"), "{stdout}");
}
