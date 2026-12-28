//! 英語の術語に漢字を当てた名詞（直訳語）の候補。`suiko terms --calques`の`term`の一覧に出す。
//! nanaism/yomiyasu（MIT）の`calque`の型4（漢字1字: 版・印・頭・枝・題・罫・段・門）と型5（2字以上:
//! 背景実行・基準線・根因 など）の条件を実装した（コードは写していない）。
//!
//! 漢字1字の語は文字どおりの意味でもよく使う（木の枝、作文の題、棚の段）。yomiyasuは語ごとに、技術の文書で
//! しか使わない形か、同じ文の文脈の語に限って人の文書で0件になるようにしている。Suikoも同じ条件で挙げるが、
//! 形だけでは植物や木構造の文（剪定の作業用の枝）にも当たるので、lintの指摘にはしない。

fn is_kanji(ch: char) -> bool {
    matches!(ch, '一'..='龥' | '々' | '〆' | 'ヵ' | 'ヶ')
}

fn is_katakana(ch: char) -> bool {
    matches!(ch, 'ァ'..='ヴ' | 'ー')
}

fn is_digit(ch: char) -> bool {
    ch.is_ascii_digit() || matches!(ch, '０'..='９')
}

fn is_fullwidth_latin(ch: char) -> bool {
    matches!(ch, 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
}

/// `text`の中の`word`の位置（バイト）をすべて返す。
fn positions<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices(word).map(|(index, _)| index)
}

fn before(text: &str, index: usize) -> Option<char> {
    text[..index].chars().next_back()
}

fn after(text: &str, index: usize) -> Option<char> {
    text[index..].chars().next()
}

/// 英字の語として現れるか（前後が英字でない）。`CI`が`CIRCLE`の中で当たらないようにする。
fn ascii_word(text: &str, word: &str) -> bool {
    positions(text, word).any(|index| {
        !before(text, index).is_some_and(|ch| ch.is_ascii_alphabetic())
            && !after(text, index + word.len()).is_some_and(|ch| ch.is_ascii_alphabetic())
    })
}

/// 和語・漢語の語として現れるか。`not_after`に続く形（マージン、学習塾）は数えない。
fn word_not_followed(text: &str, word: &str, not_after: &[&str]) -> bool {
    positions(text, word).any(|index| {
        let rest = &text[index + word.len()..];
        !not_after.iter().any(|tail| rest.starts_with(tail))
    })
}

fn any_ascii_word(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| ascii_word(text, word))
}

fn ends_with_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.ends_with(word))
}

fn starts_with_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.starts_with(word))
}

/// 英字の語（2字以上、英字で始まる）の直後か。`refine 段`、`PR門`の形。
fn after_latin_word(text: &str, index: usize, min_letters: usize) -> bool {
    let head = text[..index].trim_end_matches([' ', '　']);
    let word: String = head
        .chars()
        .rev()
        .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    word.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic())
        && word.chars().filter(char::is_ascii_alphabetic).count() >= min_letters
}

// 版: 出版物の語がある文では挙げない（第2版、吹き替え版）。
const PUBLICATION: &[&str] = &[
    "辞書",
    "辞典",
    "事典",
    "図鑑",
    "書籍",
    "文庫",
    "全集",
    "単行本",
    "雑誌",
    "教科書",
    "絵本",
    "新聞",
    "増刷",
    "重版",
    "改訂",
    "改版",
    "初版",
    "刊行",
    "出版",
    "版元",
    "訳書",
    "冊子",
    "写真集",
    "画集",
    "詩集",
    "歌集",
    "句集",
    "作品集",
    "論文集",
    "選集",
    "叢書",
    "本書",
    "原書",
    "新書",
    "版画",
    "木版",
    "活版",
    "銅版",
    "印刷",
    "刷",
    "号",
    "映画",
    "吹き替え",
    "吹替",
    "字幕",
    "劇場",
    "DVD",
    "ブルーレイ",
    "Blu-ray",
    "Bluray",
    "ゲーム",
    "コミック",
    "漫画",
    "マンガ",
    "小説",
    "楽譜",
    "彫",
];

fn version(text: &str) -> bool {
    // 1字の「本」（この本の新しい版）も出版物とみなす。日本・本番・3本・本当は語の一部なので外す。
    let book = positions(text, "本").any(|index| {
        !before(text, index).is_some_and(|ch| is_kanji(ch) || is_digit(ch))
            && !after(text, index + "本".len()).is_some_and(|ch| {
                is_kanji(ch)
                    || is_katakana(ch)
                    || ch.is_ascii_alphanumeric()
                    || is_digit(ch)
                    || is_fullwidth_latin(ch)
            })
    });
    if book
        || PUBLICATION.iter().any(|word| text.contains(word))
        || ascii_word(text, "BD")
        || has_numbered_edition(text)
    {
        return false;
    }
    positions(text, "版").any(|index| {
        let head = &text[..index];
        let rest = &text[index + "版".len()..];
        // 連体の修飾を受けた名詞の版（今回の版、直した版、同じ版）。
        let modified = before(text, index)
            .is_some_and(|ch| matches!(ch, 'た' | 'い' | 'な' | 'る' | 'の'))
            || head.ends_with("同じ");
        let noun_follows = rest.is_empty()
            || after(text, index + "版".len())
                .is_some_and(|ch| "はがをにでのもへと、。（(".contains(ch) || ch.is_whitespace())
            || starts_with_any(rest, &["から", "まで", "ごと", "だけ", "より"]);
        let printing = starts_with_any(rest, &["を重ね", "を組", "を彫", "を刷"]);
        if modified && noun_follows && !printing {
            return true;
        }
        // 版ごと、版の文字列、版を分ける（前に語のない版）。
        let bare = !before(text, index).is_some_and(|ch| {
            is_kanji(ch) || is_katakana(ch) || ch.is_ascii_alphanumeric() || is_digit(ch)
        }) && !(head.ends_with([' ', '　'])
            && head
                .trim_end_matches([' ', '　'])
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || is_digit(ch)));
        bare && (rest.starts_with("ごと")
            || starts_with_any(
                rest,
                &["の文字", "の番号", "の数字", "の名前", "の違い", "の差"],
            )
            || starts_with_any(
                rest,
                &["をまたい", "を分け", "をそろえ", "を揃え", "を固め"],
            ))
    })
}

/// 第2版・第三版（出版の版）。
fn has_numbered_edition(text: &str) -> bool {
    positions(text, "版").any(|index| {
        let head = &text[..index];
        let number: String = head
            .chars()
            .rev()
            .take_while(|ch| is_digit(*ch) || "一二三四五六七八九十百".contains(*ch))
            .collect();
        !number.is_empty() && head[..head.len() - number.len()].ends_with('第')
    })
}

// 印: 検査や推敲の語がある文の、1字で使う印。
const MARK_NOT_BEFORE: &[&str] = &[
    "焼き",
    "バツ",
    "マル",
    "まる",
    "チェック",
    "という",
    "示す",
    "お",
];
const MARK_NOT_AFTER: &[&str] = &[
    "として",
    "の線",
    "付近",
    "の部分",
    "の位置",
    "のところ",
    "す",
    "され",
    "さ",
    "である",
    "だった",
    "を押",
    "押",
    "鑑",
];
const MARK_CONTEXT_ASCII: &[&str] = &[
    "lint", "diff", "check", "CI", "PR", "info", "warn", "calque",
];
const MARK_CONTEXT: &[&str] = &[
    "規則",
    "検査",
    "検証",
    "判定",
    "推敲",
    "レビュー",
    "出力",
    "ログ",
    "レコード",
    "フラグ",
    "推量",
    "引用",
    "概数",
    "直訳語",
    "最終稿",
];

fn mark(text: &str) -> bool {
    let shape = positions(text, "印").any(|index| {
        let head = &text[..index];
        let rest = &text[index + "印".len()..];
        !before(text, index).is_some_and(|ch| is_kanji(ch) || "×○◎◆★☆▲△■□●◇◯※✓✔✕✖✗〇".contains(ch))
            && !ends_with_any(head, MARK_NOT_BEFORE)
            && !after(text, index + "印".len()).is_some_and(is_kanji)
            && !starts_with_any(rest, MARK_NOT_AFTER)
    });
    let context = any_ascii_word(text, MARK_CONTEXT_ASCII)
        || MARK_CONTEXT.iter().any(|word| text.contains(word))
        || ["候補", "記録", "原文"].iter().any(|word| {
            positions(text, word)
                .any(|index| !after(text, index + word.len()).is_some_and(is_kanji))
        });
    shape && context
}

// 頭: 行・一覧・出力・PRなどの「頭」（先頭、HEAD）。
const HEAD_OWNERS: &[&str] = &[
    "行",
    "文",
    "段落",
    "項目",
    "一覧",
    "出力",
    "リスト",
    "ファイル",
    "ログ",
    "配列",
    "キュー",
    "表",
    "節",
    "章",
    "ページ",
    "見出し",
    "箇条書き",
    "並び",
    "後半",
    "前半",
    "列挙",
    "ブロック",
    "コマンド",
    "キー",
    "パス",
    "run",
    "check",
    "README",
    "PR",
    "プルリク",
    "ブランチ",
    "branch",
    "main",
    "master",
    "手元",
    "リモート",
    "ローカル",
];

fn head(text: &str) -> bool {
    let owned = positions(text, "の頭").any(|index| {
        if after(text, index + "の頭".len()).is_some_and(is_kanji) {
            return false;
        }
        let owner = text[..index].trim_end_matches(' ');
        HEAD_OWNERS.iter().any(|word| {
            owner.ends_with(word)
                && !before(owner, owner.len() - word.len()).is_some_and(is_katakana)
        })
    });
    let counted = positions(text, "頭の").any(|index| {
        if before(text, index).is_some_and(is_kanji) {
            return false;
        }
        let rest = &text[index + "頭の".len()..];
        let tail = if let Some(rest) = ["一覧", "行", "数行", "並び"]
            .iter()
            .find_map(|word| rest.strip_prefix(word))
        {
            Some(rest)
        } else {
            let digits = rest
                .char_indices()
                .take_while(|(_, ch)| is_digit(*ch) || "一二三四五六七八九十".contains(*ch))
                .last()
                .map(|(i, ch)| i + ch.len_utf8());
            digits.and_then(|end| {
                ["行", "件", "字", "文", "個", "項目"]
                    .iter()
                    .find_map(|unit| rest[end..].strip_prefix(unit))
            })
        };
        tail.is_some_and(|tail| !tail.chars().next().is_some_and(is_kanji))
    });
    owned || counted
}

// 枝: git の branch。git の語がある文か、branch と分かる形。
fn branch(text: &str) -> bool {
    let bare = positions(text, "枝").any(|index| {
        !before(text, index).is_some_and(is_kanji)
            && !after(text, index + "枝".len()).is_some_and(is_kanji)
    });
    let git = any_ascii_word(
        text,
        &[
            "git", "Git", "GitHub", "main", "master", "rebase", "worktree",
        ],
    ) || word_not_followed(text, "マージ", &["ン"])
        || text.contains("プルリク");
    (bare && git) || branch_form(text)
}

fn branch_form(text: &str) -> bool {
    positions(text, "枝").any(|index| {
        let head = &text[..index];
        let rest = &text[index + "枝".len()..];
        let no_kanji_before = !before(text, index).is_some_and(is_kanji);
        // 〜の枝: 作業用・検証用・修正用・既定（前に漢字・片仮名のない語）、ローカル・リモート・デフォルト、
        // コミット済み・レビュー中。後ろの はさみ・ぶり・もの（枝ばさみ、枝ぶり、枝もの）は外す。
        let qualified = head.strip_suffix('の').is_some_and(|owner| {
            let plain = ["作業用", "検証用", "修正用", "既定"].iter().any(|word| {
                owner.ends_with(word)
                    && !before(owner, owner.len() - word.len())
                        .is_some_and(|ch| is_kanji(ch) || is_katakana(ch))
            });
            let katakana = ["ローカル", "リモート", "デフォルト"].iter().any(|word| {
                owner.ends_with(word)
                    && !before(owner, owner.len() - word.len()).is_some_and(is_katakana)
            });
            plain || katakana || ends_with_any(owner, &["コミット済み", "レビュー中"])
        }) && !after(text, index + "枝".len()).is_some_and(is_kanji)
            && !starts_with_any(
                rest,
                &[
                    "ばさみ",
                    "はさみ",
                    "バサミ",
                    "ハサミ",
                    "きり",
                    "ぶり",
                    "もの",
                ],
            );
        // 枝を切り替え、枝にコミット・プッシュ・push・積む。
        let verb = no_kanji_before
            && (rest.starts_with("を切り替え")
                || rest.starts_with("にコミット") && !rest.starts_with("にコミットメント")
                || rest
                    .strip_prefix("にプッシュ")
                    .is_some_and(|tail| !tail.chars().next().is_some_and(is_katakana))
                || [" push", "push"].iter().any(|word| {
                    rest.strip_prefix('に')
                        .and_then(|tail| tail.strip_prefix(word))
                        .is_some_and(|tail| {
                            !tail
                                .chars()
                                .next()
                                .is_some_and(|ch| ch.is_ascii_alphabetic())
                        })
                })
                || rest.strip_prefix("に積").is_some_and(|tail| {
                    tail.starts_with('ん')
                        || tail.starts_with('む')
                        || tail.strip_prefix('み').is_some_and(|tail| {
                            !starts_with_any(
                                tail,
                                &["重", "上", "あが", "あげ", "かさ", "木", "荷"],
                            )
                        })
                }));
        qualified || verb
    })
}

// 題: PR・コミット・issue・README の題（title）。自己PR・商品PRは外す。
fn title(text: &str) -> bool {
    positions(text, "の題").any(|index| {
        if after(text, index + "の題".len()).is_some_and(is_kanji) {
            return false;
        }
        let owner = text[..index].trim_end_matches(' ');
        let pr = owner.ends_with("PR")
            && !before(owner, owner.len() - 2)
                .is_some_and(|ch| ch.is_ascii_alphabetic() || is_kanji(ch) || is_katakana(ch));
        let named = [
            "プルリクエスト",
            "プルリク",
            "コミット",
            "issue",
            "Issue",
            "イシュー",
            "README",
        ]
        .iter()
        .any(|word| {
            owner.ends_with(word)
                && !before(owner, owner.len() - word.len())
                    .is_some_and(|ch| ch.is_ascii_alphabetic())
        });
        pr || named
    })
}

// 罫: スタイルの語（CSS、border、px、HTML）がある文の1字の罫。
fn style_context(text: &str) -> bool {
    any_ascii_word(text, &["CSS", "border", "px", "HTML"])
}

fn rule(text: &str) -> bool {
    style_context(text)
        && positions(text, "罫").any(|index| {
            !before(text, index).is_some_and(is_kanji)
                && !text[..index].ends_with("飾り")
                && !after(text, index + "罫".len()).is_some_and(is_kanji)
        })
}

// 段: 処理の流れの stage。段位の語がある文では挙げない。
const STAGE_RANK: &[&str] = &[
    "碁",
    "棋",
    "段位",
    "昇段",
    "初段",
    "有段",
    "段級",
    "級",
    "柔道",
    "剣道",
    "空手",
    "合気道",
    "弓道",
    "居合",
    "薙刀",
    "なぎなた",
    "書道",
    "茶道",
    "華道",
    "珠算",
    "そろばん",
    "師範",
    "黒帯",
];
const STAGE_CONTEXT_ASCII: &[&str] = &[
    "CI", "pipeline", "stage", "job", "build", "lint", "LLM", "GPU", "CPU", "ETL",
];
const STAGE_CONTEXT: &[&str] = &[
    "パイプライン",
    "ジョブ",
    "ビルド",
    "デプロイ",
    "ワークフロー",
    "前処理",
    "後処理",
    "推論",
    "抽出",
    "検査",
    "レビュー",
    "スクリプト",
    "エージェント",
];

fn stage(text: &str) -> bool {
    if STAGE_RANK.iter().any(|word| text.contains(word)) {
        return false;
    }
    let context = any_ascii_word(text, STAGE_CONTEXT_ASCII)
        || STAGE_CONTEXT.iter().any(|word| text.contains(word))
        || word_not_followed(text, "学習", &["塾"]);
    positions(text, "段").any(|index| {
        let head = &text[..index];
        let rest = &text[index + "段".len()..];
        let prev = before(text, index);
        let next = after(text, index + "段".len());
        let unbound_before = !prev.is_some_and(|ch| {
            is_kanji(ch)
                || is_katakana(ch)
                || is_digit(ch)
                || ch.is_ascii_alphanumeric()
                || is_fullwidth_latin(ch)
        });
        // 名前の段（段A、段1）は文脈の語がなくても挙げる。
        let label_end = rest
            .char_indices()
            .find(|(_, ch)| !is_digit(*ch))
            .map_or(rest.len(), |(i, _)| i);
        let label = unbound_before
            && (next.is_some_and(|ch| ch.is_ascii_uppercase() || matches!(ch, 'Ａ'..='Ｚ'))
                && !rest[next.map_or(0, char::len_utf8)..]
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic() || is_fullwidth_latin(ch))
                || label_end > 0
                    && !rest[label_end..]
                        .chars()
                        .next()
                        .is_some_and(|ch| ch.is_ascii_alphabetic() || is_fullwidth_latin(ch)));
        if label {
            return true;
        }
        if !context {
            return false;
        }
        let free_after = !next.is_some_and(is_kanji);
        let ordinal = {
            let trimmed = head.trim_end_matches(' ');
            let digits: String = trimmed
                .chars()
                .rev()
                .take_while(|ch| is_digit(*ch))
                .collect();
            !digits.is_empty()
                && trimmed[..trimmed.len() - digits.len()]
                    .trim_end_matches(' ')
                    .ends_with('第')
        } && free_after;
        let each = head.ends_with('各')
            && !before(head, head.len() - '各'.len_utf8()).is_some_and(is_kanji)
            && free_after;
        let named =
            unbound_before && next.is_some_and(|ch| ch.is_ascii_uppercase() || is_digit(ch));
        let latin = after_latin_word(text, index, 2) && free_after;
        let particle = next.is_some_and(|ch| "でにをはがへも、。".contains(ch));
        let of_stage = head.ends_with('の')
            && (["次", "前", "後", "最初", "最後"]
                .iter()
                .any(|word| head[..head.len() - 'の'.len_utf8()].ends_with(word))
                && (particle || next == Some('の'))
                || !before(head, head.len() - 'の'.len_utf8())
                    .is_some_and(|ch| "こそあ".contains(ch))
                    && particle);
        ordinal || each || named || latin || of_stage
    })
}

// 門: CI やレビューの gate。
fn gate(text: &str) -> bool {
    let context = any_ascii_word(text, &["CI", "PR", "lint", "hook", "review", "merge"])
        || ["レビュー", "検査", "フック", "テスト"]
            .iter()
            .any(|word| text.contains(word))
        || word_not_followed(text, "マージ", &["ン"])
        || word_not_followed(text, "コミット", &["メント"]);
    context
        && positions(text, "門").any(|index| {
            !after(text, index + "門".len()).is_some_and(is_kanji)
                && (text[..index].ends_with('の') || after_latin_word(text, index, 2))
        })
}

// 型5: 2字以上の語。(語, 前の語の条件, 同じ文に要る語)。
fn terms(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut push = |word: &str| {
        if !found.iter().any(|seen: &String| seen == word) {
            found.push(word.to_owned());
        }
    };
    let free_before = |word: &str| {
        positions(text, word).find(|index| !before(text, *index).is_some_and(is_kanji))
    };
    if text.contains("背景実行") {
        push("背景実行");
    }
    for index in positions(text, "背景") {
        if before(text, index).is_some_and(is_kanji) {
            continue;
        }
        let rest = &text[index + "背景".len()..];
        if let Some(tail) = rest.strip_prefix('で')
            && starts_with_any(tail, &["実行", "走らせ", "回し", "動かし", "待機"])
        {
            push("背景");
        }
        for word in ["ジョブ", "タスク"] {
            if rest.starts_with(word) {
                push(&format!("背景{word}"));
            }
        }
    }
    if free_before("基準線").is_some()
        && ["性能", "処理時間", "ベンチマーク"]
            .iter()
            .any(|w| text.contains(w))
    {
        push("基準線");
    }
    if free_before("時間窓").is_some()
        && ["直近", "集計", "件数", "ログ", "メトリクス"]
            .iter()
            .any(|w| text.contains(w))
    {
        push("時間窓");
    }
    if style_context(text) {
        for side in ["上罫", "下罫", "左罫", "右罫"] {
            if positions(text, side).any(|index| {
                !before(text, index).is_some_and(is_kanji)
                    && !after(text, index + side.len()).is_some_and(is_kanji)
            }) {
                push(side);
            }
        }
    }
    if text.contains("偽緑") {
        push("偽緑");
    }
    if free_before("根因").is_some() {
        push("根因");
    }
    if positions(text, "生成器")
        .any(|index| !before(text, index).is_some_and(|ch| is_kanji(ch) || is_katakana(ch)))
    {
        push("生成器");
    }
    const VALIDATED: &[&str] = &[
        "入力",
        "スキーマ",
        "型",
        "構文",
        "書式",
        "形式",
        "値",
        "引数",
        "設定",
        "JSON",
        "YAML",
        "XML",
        "リクエスト",
        "レスポンス",
        "パラメーター",
        "パラメータ",
        "フォーム",
    ];
    if positions(text, "検査器").any(|index| {
        let head = &text[..index];
        !before(text, index).is_some_and(|ch| is_kanji(ch) || is_katakana(ch))
            && head
                .strip_suffix('の')
                .is_some_and(|owner| ends_with_any(owner.trim_end_matches(' '), VALIDATED))
    }) {
        push("検査器");
    }
    const IN_FLIGHT: &[&str] = &[
        "リクエスト",
        "要求",
        "ジョブ",
        "タスク",
        "書き込み",
        "呼び出し",
        "RPC",
        "トランザクション",
    ];
    if positions(text, "飛行中").any(|index| {
        let rest = &text[index + "飛行中".len()..];
        let rest = rest.strip_prefix('の').unwrap_or(rest);
        !before(text, index).is_some_and(is_kanji) && starts_with_any(rest, IN_FLIGHT)
    }) {
        push("飛行中");
    }
    const WATCHED: &[&str] = &[
        "CI",
        "cron",
        "ジョブ",
        "プロセス",
        "ログ",
        "サーバー",
        "キュー",
    ];
    if positions(text, "見張り").any(|index| {
        let rest = &text[index + "見張り".len()..];
        let owner = text[..index]
            .strip_suffix('の')
            .map(|owner| owner.trim_end_matches(' '));
        starts_with_any(rest, &["のジョブ", "のプロセス", "のスクリプト"])
            || owner.is_some_and(|owner| {
                WATCHED.iter().any(|word| {
                    owner.ends_with(word)
                        && !(word.is_ascii()
                            && before(owner, owner.len() - word.len())
                                .is_some_and(|ch| ch.is_ascii_alphabetic()))
                })
            })
    }) {
        push("見張り");
    }
    const SCRIPTED: &[&str] = &[
        "シェル",
        "bash",
        "移行",
        "デプロイ",
        "ビルド",
        "セットアップ",
        "E2E",
        "e2e",
    ];
    if positions(text, "台本").any(|index| {
        if before(text, index).is_some_and(is_kanji)
            || after(text, index + "台本".len()).is_some_and(is_kanji)
        {
            return false;
        }
        let rest = &text[index + "台本".len()..];
        let run = rest
            .strip_prefix("を実行")
            .is_some_and(|tail| !tail.starts_with("委員"))
            || rest.starts_with("を走らせ");
        let owner = text[..index]
            .strip_suffix('の')
            .map(|owner| owner.trim_end_matches(' '));
        run || owner.is_some_and(|owner| ends_with_any(owner, SCRIPTED))
    }) {
        push("台本");
    }
    found
}

/// 文の中の直訳語の候補。型4の字を先に、型5の語を後に並べる。
pub(super) fn find(text: &str) -> Vec<String> {
    let mut words: Vec<String> = [
        ("版", version as fn(&str) -> bool),
        ("印", mark),
        ("頭", head),
        ("枝", branch),
        ("題", title),
        ("罫", rule),
        ("段", stage),
        ("門", gate),
    ]
    .into_iter()
    .filter(|(word, check)| text.contains(word) && check(text))
    .map(|(word, _)| word.to_owned())
    .collect();
    words.extend(terms(text));
    words
}
