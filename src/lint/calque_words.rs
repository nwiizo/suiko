//! 語の族の候補: 仕組みを場所にたとえた名詞（受け口・吐き口・依存先）と、人や物の動きの動詞を
//! 機械の処理に当てた言い方（イベントを拾う・設定が効く）。`suiko terms --calques`が一覧にする。
//! coji/natural-japanese（MIT）の`calques.py`の2つの型の考え方を実装した（コードは写していない）。
//! 語の形から挙げるので誤検出を含む。lintの指摘にはせず、読み手の分野で決まった呼び名か、
//! 動詞だけで何が起きるかが分かるかを、一覧を読む側が判断する。

use serde::Serialize;

use crate::morphology::Morpheme;

use super::morph::TokenizedSentence;

/// 一覧の1件。`kind`は`place`（場所のたとえの名詞）、`verb`（機械の処理に当てた動詞）、
/// `term`（英語の術語に漢字を当てた名詞）。
#[derive(Clone, Debug, Serialize)]
pub struct Calque {
    pub line: usize,
    pub kind: &'static str,
    /// 本文の表記。動詞は前の名詞と助詞から（「APIを叩い」）。
    pub word: String,
    pub sentence: String,
}

/// 人や物の動きを表す和語の動詞（辞書形）。型の定義から挙げる。
const MOTION_VERBS: &[&str] = &[
    "拾う",
    "引く",
    "通る",
    "通す",
    "効く",
    "利く",
    "響く",
    "足す",
    "抜ける",
    "抜く",
    "落ちる",
    "落とす",
    "走る",
    "走らせる",
    "乗る",
    "乗せる",
    "回す",
    "回る",
    "投げる",
    "吐く",
    "叩く",
    "刺さる",
    "刺す",
    "生える",
    "流れる",
    "流す",
    "握る",
    "噛む",
    "食う",
    "食べる",
    "飛ぶ",
    "飛ばす",
    "弾く",
    "掴む",
    "潰す",
    "潰れる",
    "殺す",
    "死ぬ",
    "生きる",
    "育つ",
    "眠る",
    "溜まる",
    "溜める",
    "詰まる",
    "絡む",
    "漏れる",
    "溢れる",
    "折れる",
    "割れる",
    "崩れる",
    "背負う",
    "抱える",
    "担ぐ",
    "跨ぐ",
    "踏む",
    "触る",
    "当たる",
    "当てる",
    "被る",
    "かぶる",
    "寄せる",
    "寄る",
    "逃がす",
    "逃げる",
    "剥がす",
    "捌く",
    "さばく",
    "裁く",
    "捕まえる",
    "掬う",
    "すくう",
    "汲む",
    "撫でる",
    "揉む",
    "絞る",
    "締める",
];

const PARTICLES: &[&str] = &["が", "を", "に", "も", "は"];

/// 機械の側の名詞（処理・データ・部品）。パン・ランドセル・バイク・キーボードのような物や、
/// 人・組織・計画の語は入れない。英字の語は、この一覧によらず機械の側とみなす。
const MACHINE_NOUNS: &[&str] = &[
    "設定",
    "処理",
    "要求",
    "通知",
    "入力",
    "出力",
    "値",
    "変数",
    "関数",
    "引数",
    "例外",
    "接続",
    "経路",
    "負荷",
    "依存",
    "差分",
    "機能",
    "実装",
    "権限",
    "認証",
    "更新",
    "警告",
    "通信",
    "応答",
    "送信",
    "受信",
    "検索",
    "索引",
    "型",
    "参照",
    "転送",
    "命令",
    "端末",
    "リクエスト",
    "レスポンス",
    "キャッシュ",
    "テスト",
    "ビルド",
    "デプロイ",
    "ジョブ",
    "タスク",
    "プロセス",
    "スレッド",
    "クエリ",
    "クエリー",
    "イベント",
    "エラー",
    "ログ",
    "データ",
    "パケット",
    "メッセージ",
    "キュー",
    "サーバー",
    "サービス",
    "コンテナ",
    "クラスター",
    "ノード",
    "ブランチ",
    "コミット",
    "パイプライン",
    "ワークフロー",
    "スクリプト",
    "コード",
    "コマンド",
    "プログラム",
    "アプリ",
    "アプリケーション",
    "システム",
    "モジュール",
    "コンポーネント",
    "ライブラリ",
    "パッケージ",
    "フレームワーク",
    "ファイル",
    "ディレクトリ",
    "フォルダー",
    "パス",
    "ポート",
    "ホスト",
    "トラフィック",
    "セッション",
    "トークン",
    "インデックス",
    "レコード",
    "テーブル",
    "スキーマ",
    "トランザクション",
    "バッファー",
    "メモリー",
    "ストレージ",
    "データベース",
    "フォーカス",
    "カーソル",
    "ハンドラー",
    "コールバック",
    "フック",
    "プロキシ",
    "エンドポイント",
    "インスタンス",
    "オブジェクト",
    "メソッド",
    "パラメーター",
    "フラグ",
    "バッチ",
    "ワーカー",
    "マイグレーション",
    "フォーマッター",
    "コントローラー",
    "リソース",
];

/// 「口」「先」で終わっても、たとえではなく定着した語や、時の言い方。1語の「口」は語末で照らす（非労働力人口・相談窓口）。
const ESTABLISHED_PLACES: &[&str] = &[
    "保存先",
    "送信先",
    "接続先",
    "人口",
    "窓口",
    "改札口",
    "非常口",
    "蛇口",
    "河口",
    "悪口",
    "早口",
    "無口",
    "利口",
    "糸口",
    "突破口",
    "戸口",
    "宵の口",
    "切り口",
    "間口",
    "小口",
    "大口",
    "裏口",
    "表口",
    "勝手口",
];

/// 「〜先」が取引や移動の相手・行き先を指す語（融資先・調達先）。仕組みの場所のたとえではない。
const PARTY_PREFIXES: &[&str] = &[
    "融資",
    "決済",
    "調達",
    "商談",
    "立地",
    "支援",
    "移転",
    "取引",
    "発注",
    "受注",
    "委託",
    "外注",
    "出向",
    "進出",
    "出店",
    "出資",
    "投資",
    "提携",
    "納入",
    "納品",
    "出荷",
    "販売",
    "輸出",
    "輸入",
    "仕入れ",
    "派遣",
    "配属",
    "就職",
    "転職",
    "勤務",
    "勤め",
    "赴任",
    "転勤",
    "訪問",
    "出張",
    "留学",
    "旅行",
    "渡航",
    "移住",
    "避難",
    "疎開",
    "入居",
    "転居",
    "引っ越し",
    "寄付",
    "送金",
    "振込",
    "振り込み",
    "請求",
    "契約",
    "営業",
    "研修",
    "実習",
    "連絡",
    "問い合わせ",
    "行き",
    "送り",
    "届け",
    "預け",
    "嫁ぎ",
];

fn machine_noun(token: &Morpheme) -> bool {
    let surface = token.surface.as_str();
    token.pos(0) == "名詞"
        && (MACHINE_NOUNS.contains(&surface)
            || MACHINE_NOUNS.contains(&token.normalized())
            || surface.chars().any(|ch| ch.is_ascii_alphabetic())
                && surface.chars().all(|ch| ch.is_ascii_graphic()))
}

/// 数で始まる「一口」「ひと口」「二口」。
fn numeral_led(surface: &str) -> bool {
    surface.starts_with([
        '一', '二', '三', '四', '五', '六', '七', '八', '九', '十', '百', '千',
    ]) || surface.starts_with("ひと")
        || surface.starts_with("ふた")
}

/// 名詞の場所のたとえの範囲（token番号）。「受け口」は1語、「吐き|口」「依存|先」は前の語と合わせる。
/// 固有名詞（山口）、数で始まる語（一口）、定着した語（窓口・宵の口）、相手を指す語（融資先）は外す。
fn place_range(tokens: &[Morpheme], index: usize) -> Option<std::ops::Range<usize>> {
    let token = &tokens[index];
    if token.pos(0) != "名詞" || token.pos(1) == "固有名詞" {
        return None;
    }
    let previous = index
        .checked_sub(1)
        .map(|before| &tokens[before])
        .filter(|before| {
            before.byte_end == token.byte_start
                && (before.pos(0) == "動詞" && before.pos(5).starts_with("連用形")
                    || before.pos(0) == "名詞"
                        && matches!(before.pos(1), "普通名詞")
                        && matches!(before.pos(2), "サ変可能" | "一般"))
        });
    let joined = match token.surface.as_str() {
        "先" | "口" => previous.map(|_| index - 1..index + 1)?,
        surface
            if surface.ends_with('口')
                && surface.chars().count() >= 2
                && !numeral_led(surface)
                && surface
                    .chars()
                    .all(|ch| matches!(ch, '一'..='鿿' | '々' | 'ぁ'..='ゖ')) =>
        {
            index..index + 1
        }
        _ => return None,
    };
    let prefix = tokens[joined.start].surface.as_str();
    let word = tokens[joined.clone()]
        .iter()
        .map(|token| token.surface.as_str())
        .collect::<String>();
    let party = joined.len() == 2 && token.surface == "先" && PARTY_PREFIXES.contains(&prefix);
    let established = if joined.len() == 1 {
        ESTABLISHED_PLACES
            .iter()
            .any(|established| word.ends_with(established))
    } else {
        ESTABLISHED_PLACES.contains(&word.as_str())
    };
    (!party && !established).then_some(joined)
}

fn sentence_excerpt(sentence: &TokenizedSentence) -> String {
    const LIMIT: usize = 80;
    let text = sentence.raw_text.trim();
    if text.chars().count() > LIMIT {
        format!("{}…", text.chars().take(LIMIT).collect::<String>())
    } else {
        text.to_owned()
    }
}

/// 候補を本文の順に挙げる。場所の名詞は機械の側の名詞がある文だけ（仕組みを指しているときだけ）、
/// 動詞は直前が助詞「が・を・に・も・は」で、その前が機械の側の名詞のものだけ。
/// 「〜に当たって」（〜の際に）と、後ろに動詞が続く複合動詞（乗りこなす）は動詞だけの言い方ではないので外す。
pub(super) fn candidates(tokenized: &[TokenizedSentence]) -> Vec<Calque> {
    let mut candidates = Vec::new();
    for sentence in tokenized {
        let tokens = &sentence.tokens;
        let mechanism = tokens.iter().any(machine_noun);
        for index in 0..tokens.len() {
            let token = &tokens[index];
            if mechanism && let Some(range) = place_range(tokens, index) {
                candidates.push(Calque {
                    line: sentence.line,
                    kind: "place",
                    word: sentence.excerpt(tokens[range.start].byte_start, token.byte_end),
                    sentence: sentence_excerpt(sentence),
                });
                continue;
            }
            if token.pos(0) != "動詞" || !MOTION_VERBS.contains(&token.dictionary_form()) {
                continue;
            }
            let (Some(particle), Some(noun)) = (
                index.checked_sub(1).map(|before| &tokens[before]),
                index.checked_sub(2).map(|before| &tokens[before]),
            ) else {
                continue;
            };
            if particle.pos(0) != "助詞"
                || !PARTICLES.contains(&particle.surface.as_str())
                || particle.surface == "に" && token.dictionary_form() == "当たる"
                || tokens
                    .get(index + 1)
                    .is_some_and(|next| next.pos(0) == "動詞" && next.byte_start == token.byte_end)
                || !machine_noun(noun)
            {
                continue;
            }
            candidates.push(Calque {
                line: sentence.line,
                kind: "verb",
                word: sentence.excerpt(noun.byte_start, token.byte_end),
                sentence: sentence_excerpt(sentence),
            });
        }
        // 英語の術語に漢字を当てた名詞（yomiyasuの型4・型5）。文の表記の形と文脈の語で決める。
        for word in super::term_calques::find(&sentence.raw_text) {
            candidates.push(Calque {
                line: sentence.line,
                kind: "term",
                word,
                sentence: sentence_excerpt(sentence),
            });
        }
    }
    candidates
}
