//! 語の族: 執筆中のやり取りにしか文脈がない記述（`work_trace`）。
//!
//! 仮説: 生成した下書きをそのまま本文にすると、チャットの応答（「承知しました」「以下が修正案です」）、
//! 依頼の条件の復唱（「読者が中級者であることを踏まえ」）、下書きのメモ（`TODO:`、【あとで図を足す】）が残る。
//! 読み手はその会話を見ていないので、どれも本文では意味をなさない。
//! nekoruri/nekoruri-writing-style（MIT）の「下書き時の作業痕跡」の分類に従い、条件は独自に書いた。
//! 本文として読むのは段落・見出し・箇条書き・表で、引用・コード・HTMLコメントは読まない。

use std::sync::LazyLock;

use regex::Regex;

use super::Finding;
use super::morph::TokenizedSentence;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TraceKind {
    /// チャットの応答の名残。メールと台詞では普通の書き方。
    Reply,
    /// 依頼の条件を本文で言い直した文。
    PromptRestatement,
    /// 公開前に消すはずの下書きのメモ。見出しや表の状態欄の「TODO」だけの語は、中身が続かないので含めない。
    DraftMemo,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid work-trace pattern")
}

static REPLY: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"^(?:はい、)?(?:承知(?:しました|いたしました)|かしこまりました|了解(?:しました|いたしました))(?:[。！!]|$)",
        r"|^(?:では、)?以下(?:が|は|に)[^。]{0,20}?(?:修正案|修正版|修正後の|改訂版|書き直し|リライト|推敲(?:後|案|した)|整えた|清書)",
        r"|^(?:修正|推敲|リライト|書き直)(?:した|後の)(?:文章|本文|原稿|案)(?:を|は)(?:以下|次)",
        r"|^ご(?:依頼|指示|要望)(?:に沿って|どおり|通り|を踏まえ)",
    ))
});

static PROMPT_RESTATEMENT: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"(?:読者|想定読者|対象読者|読み手)(?:が|は)[^。]{0,30}?(?:である|であること|という前提|という条件)を踏まえ",
        r"|(?:ご指定|指定された|指示された|ご依頼)の(?:文字数|字数|条件|トーン|文体|形式|構成)(?:に合わせ|に従い|に従って|どおり|通り|を守)",
    ))
});

/// 行頭の作業の印。後ろに中身が続くときだけメモとみる（trace_in）。
static MEMO_MARKER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:TODO|FIXME|TBD|XXX)(?:[:：]|\s)"));

static DRAFT_MEMO: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"【[^】]{0,20}?(?:あとで|後で|要確認|要追記|要調査|未確認|ここに|仮置き)[^】]{0,40}】",
        r"|[（(](?:ここに|この後に)[^）)]{0,20}?(?:を挿入|を入れる|を追加|を貼る)[）)]",
        r"|\[(?:図|表|画像|スクリーンショット)[^\]]{0,20}?(?:挿入|追加|予定|を貼る)\]",
    ))
});

impl TraceKind {
    fn detail(self) -> &'static str {
        match self {
            TraceKind::Reply => {
                "チャットの応答の言葉が本文に残っています（「承知しました」「以下が修正案です」）。読み手はそのやり取りを見ていないので、削って本文から始められるか確認してください。メールや台詞で相手への返事として書いたなら残します"
            }
            TraceKind::PromptRestatement => {
                "依頼の条件を本文で言い直しています（「読者が中級者であることを踏まえ」）。読み手に必要なのは条件そのものではなく、その条件に合わせた説明なので、削るか、前提として読み手に伝える文に直せるか確認してください"
            }
            TraceKind::DraftMemo => {
                "下書きのメモが本文に残っています（`TODO:`、【あとで図を足す】、【要確認】）。公開前に中身を書くか、メモを消すかを決めてください"
            }
        }
    }

    fn severity(self) -> &'static str {
        match self {
            TraceKind::PromptRestatement => "info",
            TraceKind::Reply | TraceKind::DraftMemo => "warn",
        }
    }
}

fn trace_in(text: &str) -> Option<(TraceKind, std::ops::Range<usize>)> {
    let text_start = text.len() - text.trim_start().len();
    let trimmed = &text[text_start..];
    if let Some(found) = MEMO_MARKER.find(trimmed)
        && !trimmed[found.end()..].trim().is_empty()
    {
        let marker = trimmed[..found.end()].trim_end();
        return Some((TraceKind::DraftMemo, text_start..text_start + marker.len()));
    }
    [
        (TraceKind::DraftMemo, &*DRAFT_MEMO),
        (TraceKind::Reply, &*REPLY),
        (TraceKind::PromptRestatement, &*PROMPT_RESTATEMENT),
    ]
    .into_iter()
    .find_map(|(kind, pattern)| {
        pattern
            .find(trimmed)
            .map(|found| (kind, text_start + found.start()..text_start + found.end()))
    })
}

/// 指摘がチャットの応答の名残か。文書の種類がメール・台詞のときに外すために使う。
pub(super) fn is_reply(finding: &Finding) -> bool {
    finding.category == "work_trace" && finding.detail == TraceKind::Reply.detail()
}

// nwiizo-coding-style: 1文に1件、種類はメモ→応答→復唱の順で最初に当たったものにする。
pub(super) fn findings<'a>(
    sentences: impl IntoIterator<Item = &'a TokenizedSentence>,
    raw_lines: &[&str],
) -> Vec<Finding> {
    let mut sentences = sentences.into_iter().collect::<Vec<_>>();
    sentences.sort_by_key(|sentence| (sentence.line, sentence.line_byte_start));
    sentences
        .into_iter()
        .filter_map(|sentence| {
            let (kind, range) = trace_in(&sentence.text)?;
            // 「【あとで図を足す】」とかぎ括弧で例を話題にする文は、本文に残ったメモではない。
            if crate::markup::quotation_ranges(&sentence.text)
                .iter()
                .any(|quote| quote.start < range.end && range.start < quote.end)
            {
                return None;
            }
            let mut finding = sentence.info_finding(raw_lines, range, "work_trace", kind.detail());
            finding.severity = kind.severity().to_owned();
            Some(finding)
        })
        .collect()
}
