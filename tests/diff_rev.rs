//! `suiko diff --rev <REV> <FILE>`: Gitの版のファイルを変更前、作業ツリーのファイルを変更後として比べる。

use std::fs;
use std::path::Path;
use std::process::Command;

use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8(result.stdout).unwrap()
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "."]);
    git(
        dir,
        &[
            "-c",
            "user.name=suiko",
            "-c",
            "user.email=suiko@example.invalid",
            "commit",
            "-qm",
            message,
        ],
    );
}

const BEFORE: &str = "失敗時だけ最大3回再試行できます。\n";
const AFTER: &str = "失敗時だけ最大5回再試行できます。\n";

fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    fs::create_dir(dir.path().join("docs")).unwrap();
    fs::write(dir.path().join("docs/guide.md"), BEFORE).unwrap();
    commit(dir.path(), "base");
    fs::write(dir.path().join("docs/guide.md"), AFTER).unwrap();
    dir
}

fn diff_json(dir: &Path, args: &[&str]) -> Value {
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir)
        .args(["diff", "--json"])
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
fn rev_compares_the_committed_file_with_the_working_tree() {
    let dir = repository();
    fs::write(dir.path().join("before.md"), BEFORE).unwrap();
    let with_rev = diff_json(dir.path(), &["--rev", "HEAD", "docs/guide.md"]);
    let with_files = diff_json(dir.path(), &["before.md", "docs/guide.md"]);
    // 2つのファイルを渡したときと同じ候補が出る。
    assert_eq!(with_rev["findings"], with_files["findings"]);
    assert!(
        with_rev["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|finding| finding["category"] == "number_changed"),
        "{with_rev}"
    );
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    assert_eq!(with_rev["before"]["file"], "docs/guide.md");
    assert_eq!(with_rev["before"]["revision"], head.trim());
    assert_eq!(
        with_rev["before"]["sha256"],
        suiko::diff::sha256_hex(BEFORE)
    );
    assert_eq!(with_rev["after"]["file"], "docs/guide.md");
    assert!(with_rev["after"].get("revision").is_none());
    assert!(with_files["before"].get("revision").is_none());

    // サブディレクトリから相対パスで指定しても、リポジトリ内の同じファイルを読む。
    let nested = diff_json(&dir.path().join("docs"), &["--rev", "HEAD", "guide.md"]);
    assert_eq!(nested["before"]["sha256"], with_rev["before"]["sha256"]);
    cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["diff", "--rev", "HEAD", "docs/guide.md"])
        .assert()
        .success()
        .stdout(predicates::str::contains(
            "=== diff: HEAD:docs/guide.md → docs/guide.md ===",
        ));
}

#[test]
fn rev_rejects_two_files_missing_files_and_stdin() {
    let dir = repository();
    fs::write(dir.path().join("new.md"), AFTER).unwrap();
    // --revと2つのファイルは同時に指定できない（使い方の誤り）。
    cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["diff", "--rev", "HEAD", "docs/guide.md", "new.md"])
        .assert()
        .code(2);
    // --revがなければ、これまでどおり2つのファイルが必要。
    cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["diff", "docs/guide.md"])
        .assert()
        .code(2);
    for (args, message) in [
        (
            vec!["--rev", "HEAD", "new.md"],
            "指定した版（HEAD）にファイルがありません: new.md",
        ),
        (
            vec!["--rev", "HEAD", "docs"],
            "通常のファイルではありません",
        ),
        (vec!["--rev", "no-such-rev", "docs/guide.md"], "Git"),
        (vec!["--rev", "HEAD", "-"], "標準入力"),
    ] {
        let output = cargo_bin_cmd!("suiko")
            .current_dir(dir.path())
            .arg("diff")
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(message), "{args:?}: {stderr}");
    }
}
