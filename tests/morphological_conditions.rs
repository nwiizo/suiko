//! 文字列や正規表現で当てる規則に足した、品詞と語の境界の条件を固定する。
//!
//! 人が書いた95文書（suiko-evalの`eval/corpus`）で、同じ文字列が別の語の一部だったり、
//! 定型句ではなく文の中身を担っていたりした形を、残す形と対にして置く。

use suiko::{lint, morphology::Morphology};

fn excerpts(body: &str, category: &str, morphology: &Morphology) -> Vec<String> {
    lint::analyze(body, morphology, None, true)
        .unwrap()
        .findings
        .into_iter()
        .filter(|finding| finding.category == category)
        .map(|finding| finding.excerpt)
        .collect()
}

fn assert_silent(bodies: &[&str], category: &str, morphology: &Morphology) {
    for body in bodies {
        let found = excerpts(body, category, morphology);
        assert!(found.is_empty(), "{body}: {found:?}");
    }
}

fn assert_fires(bodies: &[&str], category: &str, morphology: &Morphology) {
    for body in bodies {
        assert!(
            !excerpts(body, category, morphology).is_empty(),
            "{body}: {:?}",
            morphology.tokenize(body).unwrap()
        );
    }
}

#[test]
fn inanimate_subject_predicate_starts_at_a_word_boundary() {
    let morphology = Morphology::new().unwrap();
    // 「表示する」「暗示する」「提示する」は「表示」「暗示」「提示」＋「する」に切れる。
    // その中の「示す」は別の語の途中で、主語が何かを「示す」述語ではない。
    assert_silent(
        &[
            "これはシンプルにsvgを表示するだけなので問題ない。",
            "これはまさに七日の周期を暗示する。",
            "できないことは理由とともに伝え、代わりに可能な手段を提示する。",
        ],
        "english_syntax_inanimate_subject",
        &morphology,
    );
    // 述語が語の先頭から始まる「意味する」なら、これまでどおり確認候補にする。
    assert_fires(
        &[
            "それは成長を意味する。",
            "これは地震学がまだ成立していないことを意味する。",
        ],
        "english_syntax_inanimate_subject",
        &morphology,
    );
}

#[test]
fn auxiliary_kana_skips_main_verbs_after_compound_particles() {
    let morphology = Morphology::new().unwrap();
    // 「について」「として」「を通して」の「て」は複合の助詞の一部で、後ろの「見る」「置く」は
    // 補助動詞（〜てみる、〜ておく）ではなく本動詞。白書の「〜について見る」で多く出た。
    assert_silent(
        &[
            "感染症の影響について見る。",
            "全体として見ると、差は小さい。",
            "選択肢の一つとして置いておけばよい。",
            "統計を通して見ると、傾向が分かる。",
        ],
        "auxiliary_kana",
        &morphology,
    );
    // 動詞の連用形＋「て」に続く補助動詞は、これまでどおり仮名書きを提案する。
    assert_fires(
        &["まず試して見る。", "手順を書いて置く。"],
        "auxiliary_kana",
        &morphology,
    );
}

#[test]
fn stock_phrases_that_carry_content_are_not_reported() {
    let morphology = Morphology::new().unwrap();
    // 様態を述語へ掛ける「このように」、まとめ方を述べる「〜にまとめると」、
    // 協定や制度の名称の中の「包括的」は、省くと意味が変わる。
    assert_silent(
        &[
            "決済処理の状態遷移がこのようになっているとします。",
            "彼はおそらくこのようには表現しなかっただろう。",
            "一つの操作にまとめると、履歴が汚れる問題が起きます。",
            "どんな構成でまとめると見やすくなるのかを考えた。",
            "中韓を含む地域的な包括的経済連携協定に署名した。",
            "環太平洋パートナーシップに関する包括的及び先進的な協定に加入を申請した。",
        ],
        "forbidden_phrase",
        &morphology,
    );
    // 話をまとめる前置きと、評価語としての「包括的な」は残す。
    assert_fires(
        &[
            "このように、外部とのやり取りが発生します。",
            "このように様々な分野で利用が進みました。",
            "以上をまとめると、下の表のようになります。",
            "まとめると、全体の動きには供給側の要因が効いています。",
            "包括的な見直しを進めます。",
            "総合的に判断します。",
        ],
        "forbidden_phrase",
        &morphology,
    );
}

#[test]
fn repeated_lead_ignores_numeric_rows_and_bare_urls() {
    let morphology = Morphology::new().unwrap();
    // 図表から残った数値の行、年次で始まる文、URLだけの行は、書き出しの癖ではない。
    let numeric_rows = "9.9%\n\n".repeat(8);
    let years = "2020年には、利用者が増えました。\n\n".repeat(8);
    let urls = (0..8)
        .map(|index| format!("https://example.com/articles/{index}\n\n"))
        .collect::<String>();
    assert_silent(
        &[&numeric_rows, &years, &urls],
        "repeated_sentence_lead",
        &morphology,
    );
    // 接続詞で始まる文の反復は、これまでどおり示す。
    let conjunctions = (0..8)
        .map(|index| format!("ただ、手順{index}は別の担当者が確かめました。\n\n"))
        .collect::<String>();
    assert_fires(&[&conjunctions], "repeated_sentence_lead", &morphology);
}

#[test]
fn loanword_named_by_a_preceding_noun_is_not_vague() {
    let morphology = Morphology::new().unwrap();
    // 直前の名詞が何のものかを決めている複合語は、指す範囲が本文で定まっている。
    assert_silent(
        &[
            "スマホ向けのアプリ配信プラットフォームが台頭した。",
            "Terraform エコシステムを利用してインフラを定義します。",
            "政府共通プラットフォームへの移行を加速する。",
        ],
        "vague_loanword",
        &morphology,
    );
    // 修飾がない、または「の」や形容の語を挟むだけの語は残す。
    assert_fires(
        &[
            "この施策はチームのシナジーを生みます。",
            "最適なソリューションを提供します。",
            "新しいプラットフォームで需要と供給をつなぎます。",
        ],
        "vague_loanword",
        &morphology,
    );
}

#[test]
fn nominal_koto_and_compound_point_are_not_reported() {
    let morphology = Morphology::new().unwrap();
    // 「同じことができる」「以下のことができる」の「こと」は名詞句で、動作を「ことができる」で
    // 言い換えた形ではない。例はnekoruri/nekoruri-writing-style（MIT）の`l1-verbose-can`のokと、
    // 評価コーパスの人の文書から取った。
    assert_silent(
        &[
            "同じことができます。",
            "普通のことができない。",
            "結論以下のことができると便利でした。",
        ],
        "translationese_morph",
        &morphology,
    );
    assert_fires(
        &[
            "この設定により再試行を止めることができます。",
            "別のリージョンから復元することができます。",
        ],
        "translationese_morph",
        &morphology,
    );
    // Sudachiは「エンドポイント」「チェックポイント」を1語にする。その中の「ポイントは」は
    // 評価の前置きではない（nekoruri-writing-styleの`l2-claim-preview`のok）。
    assert_silent(
        &[
            "エンドポイントは設定ファイルで指定します。",
            "チェックポイントは毎時作ります。",
        ],
        "forbidden_phrase",
        &morphology,
    );
    assert_fires(
        &["ポイントは再試行の回数です。"],
        "forbidden_phrase",
        &morphology,
    );
}
