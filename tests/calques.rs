//! `suiko terms --calques`: 仕組みを場所にたとえた名詞と、機械の処理に当てた動きの動詞の候補の一覧。
//! coji/natural-japaneseの`calques.py`の2つの型の考え方を取り込んだ。例文はどれも自作。

use std::fs;

use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::Value;
use suiko::{lint, morphology::Morphology};

fn words(body: &str) -> Vec<(&'static str, String)> {
    let morphology = Morphology::new().unwrap();
    lint::calque_candidates(body, &morphology)
        .unwrap()
        .into_iter()
        .map(|calque| (calque.kind, calque.word))
        .collect()
}

#[test]
fn place_nouns_for_a_mechanism_are_listed() {
    for (body, expected) in [
        ("通知の受け口をキューに置いた。", "受け口"),
        ("ログの吐き口を一つにまとめる。", "吐き口"),
        ("依存先のライブラリを更新する。", "依存先"),
        ("リクエストの入口を一つにする。", "入口"),
    ] {
        assert_eq!(words(body), [("place", expected.to_owned())], "{body}");
    }
}

#[test]
fn place_names_fixed_words_and_business_parties_are_not_listed() {
    for body in [
        // 機械の側の名詞がない文の「口」「先」は、仕組みのたとえではない。
        "建物の入口に受付がある。",
        "傘を閉じて入口をくぐると、車の音も信号の色も遠ざかる。",
        // 固有名詞・数で始まる語・定着した語。
        "山口さんがログを確認した。",
        "宵の口にサーバーの再起動を終えた。",
        "一口ずつデータを読む。",
        "ひと口のミルクとログ。",
        "切り口を変えてログを読む。",
        "問い合わせ窓口にログを送る。",
        "接続先のサーバーを決める。",
        // 取引や移動の相手を指す「〜先」。
        "融資先のシステムを調べる。",
        "調達先のデータを集める。",
        "商談先と支援先と立地先のデータを集める。",
    ] {
        assert!(words(body).is_empty(), "{body}: {:?}", words(body));
    }
}

#[test]
fn motion_verbs_on_machine_side_nouns_are_listed() {
    for (body, expected) in [
        ("イベントを拾う関数を書く。", "イベントを拾う"),
        ("設定が効く範囲を確かめる。", "設定が効く"),
        ("APIを叩く処理を書いた。", "APIを叩く"),
        ("CIを回して確かめる。", "CIを回し"),
        ("リクエストを投げる前に確かめる。", "リクエストを投げる"),
        ("夜間に処理が走る。", "処理が走る"),
        ("テストを走らせる。", "テストを走ら"),
        ("これでキャッシュが効く。", "キャッシュが効く"),
    ] {
        assert_eq!(words(body), [("verb", expected.to_owned())], "{body}");
    }
}

#[test]
fn motion_verbs_on_physical_objects_and_idioms_are_not_listed() {
    for body in [
        "朝はパンを食べる。",
        "ランドセルを背負った子が走る。",
        "コーヒーにミルクを足さない。",
        "バイクが走り去る。",
        "キーボードを叩く音がする。",
        "手順のステップを踏んだ。",
        "駅で財布を拾う。",
        // 「〜に当たって」は「〜の際に」。複合動詞は動詞だけの言い方ではない。
        "実装に当たって方針を決めた。",
        "Webを乗りこなせばいい。",
    ] {
        assert!(words(body).is_empty(), "{body}: {:?}", words(body));
    }
}

#[test]
fn code_and_ignored_regions_are_not_listed() {
    let body = "`APIを叩く`例。\n\n```text\nイベントを拾う\n```\n\n<!-- suiko:ignore-start -->\n設定が効く。\n<!-- suiko:ignore-end -->\n";
    assert!(words(body).is_empty(), "{:?}", words(body));
}

#[test]
fn the_terms_command_lists_candidates_with_the_two_questions() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("a.md"),
        "# 設計\n\n依存先のサービスが落ちたら、APIを叩く処理を止める。\n",
    )
    .unwrap();
    fs::write(dir.path().join("b.md"), "朝はパンを食べる。\n").unwrap();
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["terms", "--calques", "a.md"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("読み手の分野で決まった呼び名か"),
        "{stdout}"
    );
    assert!(
        stdout.contains("この動詞だけで何が起きるかが分かるか"),
        "{stdout}"
    );
    assert!(stdout.contains("L3 [場所の名詞] 依存先"), "{stdout}");
    assert!(stdout.contains("L3 [動詞] APIを叩く"), "{stdout}");
    assert!(
        stdout.contains("    文: 依存先のサービスが落ちたら"),
        "{stdout}"
    );

    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["terms", "--calques", "--json", "a.md"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json.get("file").is_none());
    let calques = json["calques"].as_array().unwrap();
    assert_eq!(calques[0]["line"], 3);
    assert_eq!(calques[0]["kind"], "place");
    assert_eq!(calques[0]["word"], "依存先");
    assert!(
        calques[0]["sentence"]
            .as_str()
            .unwrap()
            .starts_with("依存先のサービス")
    );
    assert!(
        calques
            .iter()
            .any(|c| c["kind"] == "verb" && c["word"] == "APIを叩く")
    );

    // 候補がなくても、ほかの一覧と同じく終了コード0。
    let output = cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["terms", "--calques", "--json", "a.md", "b.md"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json[1]["file"], "b.md");
    assert!(json[1]["calques"].as_array().unwrap().is_empty());
    cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["terms", "--calques", "b.md"])
        .assert()
        .success()
        .stdout(predicates::str::contains("(候補なし)"));
    cargo_bin_cmd!("suiko")
        .current_dir(dir.path())
        .args(["terms", "--calques", "--audit", "a.md"])
        .assert()
        .code(2);
}

/// 英語の術語に漢字を当てた名詞（yomiyasuの型4・型5）。yomiyasuの試験の文で、挙げる文と挙げない文が
/// 元と同じになることを確かめる。漢字1字の語は文字どおりの意味でもよく使うので、形と文脈の語の条件の
/// どちらかを緩めると、木の枝や作文の題に当たる。
#[test]
fn literal_term_calques_follow_the_yomiyasu_examples() {
    let morphology = Morphology::new().unwrap();
    let table = fs::read_to_string("tests/fixtures/upstream/yomiyasu-calque-terms.tsv").unwrap();
    let mut mismatches = Vec::new();
    let mut rows = 0;
    for line in table.lines().filter(|line| !line.starts_with('#')) {
        let (expected, sentence) = line.split_once('\t').unwrap();
        rows += 1;
        let found: Vec<String> = lint::calque_candidates(sentence, &morphology)
            .unwrap()
            .into_iter()
            .filter(|calque| calque.kind == "term")
            .map(|calque| calque.word)
            .collect();
        if (expected == "mark") == found.is_empty() {
            mismatches.push(format!("{expected}: {sentence} {found:?}"));
        }
    }
    assert!(rows >= 240, "{rows}");
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn literal_term_calques_name_the_matched_word() {
    for (body, expected) in [
        (
            "作業用の枝は feature/x で、まだコミットしていません。",
            vec!["枝"],
        ),
        ("CI の門で、lint の結果を確かめます。", vec!["門"]),
        ("背景ジョブの数を、夜だけ減らします。", vec!["背景ジョブ"]),
        (
            "表の下罫が二重に見えるので、CSS の border を一本にします。",
            vec!["下罫"],
        ),
    ] {
        let found: Vec<String> = words(body)
            .into_iter()
            .filter(|(kind, _)| *kind == "term")
            .map(|(_, word)| word)
            .collect();
        assert_eq!(found, expected, "{body}");
    }
}
