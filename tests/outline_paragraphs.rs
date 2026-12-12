//! `outline --paragraphs`: 段落に番号と行番号を付けた確認用の表（coji/natural-japaneseの`paragraphs.py`の単位）。

use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;

const SOURCE: &str = "---\ntitle: 例\n---\n\n# 見出し\n\n一行目の地の文。\n二行目も同じ段落。\n\n- 項目A\n  続きの行\n- 項目B\n\n| 列1 | 列2 |\n|---|---|\n| 値1 | 値2 |\n\n<!-- コメント\nの中 -->\n\n```\nコードの中\n```\n\n最後の段落。\n";

fn run(args: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), SOURCE).unwrap();
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["outline", "--paragraphs", "a.md"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn paragraphs_number_every_unit_once_with_lines() {
    let json: Value = serde_json::from_str(&run(&["--json"])).unwrap();
    let units = json["paragraphs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|unit| {
            (
                unit["number"].as_u64().unwrap(),
                unit["line"].as_u64().unwrap(),
                unit["end_line"].as_u64().unwrap(),
                unit["kind"].as_str().unwrap().to_owned(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        units,
        [
            (1, 5, 5, "heading".to_owned()),
            (2, 7, 8, "paragraph".to_owned()),
            (3, 10, 11, "list_item".to_owned()),
            (4, 12, 12, "list_item".to_owned()),
            (5, 14, 14, "table_row".to_owned()),
            (6, 16, 16, "table_row".to_owned()),
            (7, 25, 25, "paragraph".to_owned()),
        ]
    );
    // front matter・コメント・コードの中は数えない。
    let text = json.to_string();
    for hidden in ["title", "コメント", "コードの中"] {
        assert!(!text.contains(hidden), "{hidden}");
    }
}

#[test]
fn paragraphs_human_output_is_a_table_to_fill() {
    let stdout = run(&[]);
    assert!(stdout.contains("段落 7件"), "{stdout}");
    assert!(
        stdout.contains("| 2 | 7-8 | 段落 | 一行目の地の文。 二行目も同じ段落。 |  |"),
        "{stdout}"
    );
    assert!(
        stdout.contains("| 3 | 10-11 | 箇条書き | - 項目A 続きの行 |  |"),
        "{stdout}"
    );
}

/// `--review`: 段落の表に確認を書き終えたかを照らす（coji/natural-japaneseの`coverage.py`と同じく、
/// 中身は判断せず、空の段落・ない番号・行が変わった段落だけを示す）。
fn review(document: &str, review: &str) -> (i32, Value) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), document).unwrap();
    std::fs::write(dir.path().join("review.md"), review).unwrap();
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args([
            "outline",
            "--paragraphs",
            "a.md",
            "--review",
            "review.md",
            "--json",
        ])
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        serde_json::from_str(&String::from_utf8(output.stdout).unwrap()).unwrap(),
    )
}

const DOCUMENT: &str = "# 見出し\n\n一つ目の段落。\n\n- 項目A\n- 項目B\n";

#[test]
fn review_of_a_filled_table_is_complete() {
    let table = "| 番号 | 行 | 種類 | 本文 | 確認 |\n|---|---|---|---|---|\n\
        | 1 | 1 | 見出し | # 見出し | なし |\n\
        | 2 | 3 | 段落 | 一つ目の段落。 | 「一つ目」→段落の数 |\n\
        | 3 | 5 | 箇条書き | - 項目A \\| 補足 | なし |\n\
        | 4 | 6 | 箇条書き | - 項目B | なし |\n";
    let document = DOCUMENT.replace("- 項目A", "- 項目A | 補足");
    let (code, json) = review(&document, table);
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["reviewed"], 4);
}

#[test]
fn review_reports_empty_rows_and_accepts_number_notes() {
    // 表を出したままの行は確認が空。「番号: 確認」の行でも書ける。
    let empty = "| 1 | 1 | 見出し | # 見出し |  |\n| 2 | 3 | 段落 | 一つ目の段落。 |  |\n";
    let (code, json) = review(DOCUMENT, empty);
    assert_eq!(code, 2);
    assert_eq!(json["reviewed"], 0);
    assert_eq!(json["missing"], serde_json::json!([1, 2, 3, 4]));
    let (code, json) = review(DOCUMENT, "1: なし\n2：なし\n- 4: なし\n");
    assert_eq!(code, 2);
    assert_eq!(json["missing"], serde_json::json!([3]));
}

#[test]
fn review_reports_numbers_lines_and_text_that_no_longer_match() {
    let table = "| 1 | 1 | 見出し | # 見出し | なし |\n| 2 | 3 | 段落 | 一つ目の段落。 | なし |\n\
        | 3 | 5 | 箇条書き | - 項目A | なし |\n| 4 | 6 | 箇条書き | - 項目B | なし |\n";
    // 確認のあとに段落を1つ足した文書。番号2と3は行が同じでも本文が替わり、4は行がずれる。
    // 足した段落の番号5は確認がない。
    let edited = "# 見出し\n\n前置きを足した。\n\n一つ目の段落。\n\n- 項目A\n- 項目B\n";
    let (code, json) = review(edited, table);
    assert_eq!(code, 2);
    assert_eq!(json["missing"], serde_json::json!([5]));
    let changed: Vec<_> = json["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["number"].as_u64().unwrap())
        .collect();
    assert_eq!(changed, vec![2, 3, 4]);
    // 段落が減った文書では、書いた番号が今の文書にない。
    let (code, json) = review("# 見出し\n", table);
    assert_eq!(code, 2);
    assert_eq!(json["unknown"], serde_json::json!([2, 3, 4]));
}

#[test]
fn review_needs_one_file_and_paragraphs() {
    let output = cargo_bin_cmd!("suiko")
        .args(["outline", "a.md", "--review", "r.md"])
        .output()
        .unwrap();
    assert!(!output.status.success());
}
