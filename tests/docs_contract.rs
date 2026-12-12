//! 文書に書いたコマンドと版の文字列が、実際のCLIと合っているかを確かめる。
//!
//! nanaism/yomiyasuは、文書のコード中のコマンドがヘルプにあることと、版の文字列が
//! すべての置き場所でそろうことを試験で固定している。Suikoも版を上げるたびに
//! README・CHANGELOG・リリースノートを手で直すので、食い違いを公開前に見つける。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn suiko(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_suiko"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "suiko {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// 今の使い方を説明する文書。過去の版の記録（CHANGELOG・リリースノート・ADR）は、
/// その時点のフラグを書いているので対象にしない。
fn current_documents() -> Vec<PathBuf> {
    let mut files = vec![root().join("README.md")];
    for dir in ["docs", "skills/suiko"] {
        collect_markdown(&root().join(dir), &mut files);
    }
    files.retain(|path| {
        !path
            .components()
            .any(|c| matches!(c.as_os_str().to_str(), Some("releases" | "adr")))
    });
    files
}

fn collect_markdown(dir: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_markdown(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
}

/// インラインコードと、シェルのコードブロックの行のうち、`suiko `で始まるもの。
/// パイプや`&&`の後ろは別のコマンドなので切り離す。
fn documented_commands(markdown: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut shell_block = false;
    let mut push = |text: &str| {
        for line in text.lines() {
            let line = line.trim().trim_start_matches("$ ");
            let line = line.split(['|', ';', '#']).next().unwrap_or_default();
            let line = line.split("&&").next().unwrap_or_default().trim();
            if let Some(rest) = line.strip_prefix("suiko ") {
                commands.push(rest.to_owned());
            }
        }
    };
    for event in Parser::new(markdown) {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                shell_block = match kind {
                    CodeBlockKind::Fenced(info) => {
                        matches!(info.as_ref(), "" | "sh" | "bash" | "console" | "shell")
                    }
                    CodeBlockKind::Indented => false,
                };
            }
            Event::End(TagEnd::CodeBlock) => shell_block = false,
            Event::Text(text) if shell_block => push(&text),
            Event::Code(code) => push(&code),
            _ => {}
        }
    }
    commands
}

/// フラグの名前。`--fail-on=warn`は`--fail-on`、`--[no-]x`のような書き方は名前にしない。
/// 単独の`--`の後ろは`meaning`に渡す外部コマンドの引数なので読まない。
fn flags(command: &str) -> Vec<String> {
    command
        .split_whitespace()
        .take_while(|token| *token != "--")
        .filter_map(|token| token.strip_prefix("--"))
        .map(|flag| flag.split('=').next().unwrap_or_default())
        .filter(|flag| {
            !flag.is_empty()
                && flag
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        .map(|flag| format!("--{flag}"))
        .collect()
}

#[test]
fn documented_subcommands_and_flags_exist_in_the_cli() {
    let capabilities: serde_json::Value =
        serde_json::from_str(&suiko(&["capabilities", "--json"])).unwrap();
    let subcommands: BTreeSet<String> = capabilities["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|command| {
            command
                .get("name")
                .unwrap_or(command)
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let top_help = suiko(&["--help"]);
    let mut help_cache = std::collections::BTreeMap::new();
    let mut problems = Vec::new();
    let mut checked = 0;
    for path in current_documents() {
        let relative = path.strip_prefix(root()).unwrap().display().to_string();
        for command in documented_commands(&read(&path)) {
            let first = command.split_whitespace().next().unwrap_or_default();
            // 文中の「suiko を」のような地の文や、プレースホルダーから始まる例は対象にしない。
            if !first.starts_with('-') && !first.chars().all(|c| c.is_ascii_lowercase() || c == '-')
            {
                continue;
            }
            let help = if first.starts_with('-') {
                top_help.clone()
            } else if subcommands.contains(first) {
                help_cache
                    .entry(first.to_owned())
                    .or_insert_with(|| suiko(&[first, "--help"]))
                    .clone()
            } else {
                problems.push(format!(
                    "{relative}: 存在しないサブコマンド: suiko {command}"
                ));
                continue;
            };
            checked += 1;
            for flag in flags(&command) {
                let known = help
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                    .any(|word| word == flag);
                if !known {
                    problems.push(format!(
                        "{relative}: {flag} はヘルプにない: suiko {command}"
                    ));
                }
            }
        }
    }
    assert!(checked > 50, "文書のコマンドを読めていない（{checked}件）");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn version_strings_agree_with_the_package() {
    assert_eq!(suiko(&["--version"]).trim(), format!("suiko {VERSION}"));

    let changelog = read(&root().join("CHANGELOG.md"));
    let first_release = changelog
        .lines()
        .find(|line| line.starts_with("## [") && !line.starts_with("## [Unreleased]"))
        .expect("CHANGELOGに版の見出しがない");
    assert!(
        first_release.starts_with(&format!("## [{VERSION}]")),
        "CHANGELOGの最新の版が{VERSION}ではない: {first_release}"
    );

    let note = root().join(format!("docs/releases/v{VERSION}.md"));
    assert!(note.exists(), "{}がない", note.display());
    assert!(read(&note).starts_with(&format!("# v{VERSION}\n")));

    // READMEの導入手順は、配布物の名前に版を含むので、すべて今の版を指す。
    let readme = read(&root().join("README.md"));
    let mut install_versions = BTreeSet::new();
    for part in readme.split("releases/download/v").skip(1) {
        install_versions.insert(part.split('/').next().unwrap().to_owned());
    }
    assert_eq!(
        install_versions,
        BTreeSet::from([VERSION.to_owned()]),
        "READMEの導入手順の版"
    );

    for doc in ["docs/feature-status.md", "docs/batch-review.md"] {
        assert!(
            read(&root().join(doc)).contains(VERSION),
            "{doc}が{VERSION}に触れていない"
        );
    }
}
