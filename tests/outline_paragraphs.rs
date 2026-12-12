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
