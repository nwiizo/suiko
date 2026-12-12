use std::collections::{BTreeMap, HashMap};

use regex::Regex;
use serde::Serialize;

use crate::Error;
use crate::morphology::Morphology;
use crate::text::{heading, is_list_item, mask_html_comments};

const TEMPLATE_HEADING_WORDS: &[&str] = &[
    "はじめに",
    "背景",
    "概要",
    "本記事について",
    "この記事について",
    "まとめと今後",
    "今後の展望",
    "今後の課題",
    "今後について",
    "まとめ",
    "おわりに",
    "終わりに",
    "さいごに",
    "最後に",
    "結論",
    "総括",
    "conclusion",
    "introduction",
    "summary",
];

#[derive(Clone, Debug, Serialize)]
pub struct OutlineEntry {
    pub line: usize,
    pub kind: String,
    pub level: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TemplateHit {
    pub line: usize,
    pub text: String,
    pub matched: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct HeadingGroupStats {
    pub count: usize,
    pub length_mean: f64,
    pub length_cv: f64,
    pub nominal_ending_ratio: f64,
    pub dominant_pos_signature_ratio: f64,
    pub template_hits: Vec<TemplateHit>,
    pub structural_pattern_ratio: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct HeadingStats {
    pub total_headings: usize,
    pub level_distribution: BTreeMap<String, usize>,
    pub by_level: BTreeMap<String, HeadingGroupStats>,
    pub overall: HeadingGroupStats,
}

#[derive(Clone, Debug, Serialize)]
pub struct OutlineReport {
    pub outline: Vec<OutlineEntry>,
    pub heading_stats: HeadingStats,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BlockKind {
    Lead,
    Bullets,
    Quote,
    Table,
}

fn block_kind(line: &str) -> BlockKind {
    let trimmed = line.trim_start();
    if is_list_item(line) {
        BlockKind::Bullets
    } else if trimmed.starts_with('>') {
        BlockKind::Quote
    } else if (trimmed.starts_with('|') && trimmed.matches('|').count() >= 2)
        || (trimmed.contains('|')
            && trimmed
                .chars()
                .all(|ch| ch.is_whitespace() || matches!(ch, '|' | '-' | ':')))
    {
        BlockKind::Table
    } else {
        BlockKind::Lead
    }
}

fn flush_block(buffer: &mut Vec<(usize, String)>, output: &mut Vec<OutlineEntry>) {
    let Some((first_line_no, first_line)) = buffer.first() else {
        return;
    };
    match block_kind(first_line) {
        BlockKind::Bullets => {
            let count = buffer.iter().filter(|(_, line)| is_list_item(line)).count();
            output.push(OutlineEntry {
                line: *first_line_no,
                kind: "bullets".to_owned(),
                level: None,
                text: format!("(箇条書き {count} 項目)"),
            });
        }
        BlockKind::Lead => {
            let end = first_line
                .char_indices()
                .find(|(_, ch)| matches!(ch, '。' | '！' | '？'))
                .map_or(first_line.len(), |(byte, ch)| byte + ch.len_utf8());
            let text = first_line[..end].trim();
            if !text.is_empty() {
                output.push(OutlineEntry {
                    line: *first_line_no,
                    kind: "lead".to_owned(),
                    level: None,
                    text: text.to_owned(),
                });
            }
        }
        BlockKind::Quote | BlockKind::Table => {}
    }
    buffer.clear();
}

pub fn build_outline(raw_text: &str) -> Vec<OutlineEntry> {
    let text = mask_html_comments(raw_text);
    let mut output = Vec::new();
    let mut buffer = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut front_matter = false;

    for (index, line) in text.split('\n').enumerate() {
        let line_no = index + 1;
        if index == 0 && line.trim() == "---" {
            front_matter = true;
            continue;
        }
        if front_matter {
            if line.trim() == "---" {
                front_matter = false;
            }
            continue;
        }

        let trimmed = line.trim_start();
        let fence_run = trimmed
            .chars()
            .next()
            .filter(|ch| *ch == '`' || *ch == '~')
            .map(|ch| {
                (
                    ch,
                    trimmed
                        .chars()
                        .take_while(|candidate| candidate == &ch)
                        .count(),
                )
            });
        if let Some((open_char, open_len)) = fence {
            if fence_run.is_some_and(|(ch, len)| {
                ch == open_char && len >= open_len && trimmed[len..].trim().is_empty()
            }) {
                fence = None;
            }
            continue;
        }
        if let Some((ch, len)) = fence_run.filter(|(_, len)| *len >= 3) {
            flush_block(&mut buffer, &mut output);
            fence = Some((ch, len));
            continue;
        }
        if line.trim().is_empty() {
            flush_block(&mut buffer, &mut output);
            continue;
        }
        if let Some((level, text)) = heading(line) {
            flush_block(&mut buffer, &mut output);
            output.push(OutlineEntry {
                line: line_no,
                kind: "heading".to_owned(),
                level: Some(level),
                text,
            });
            continue;
        }

        if let Some((_, first)) = buffer.first() {
            let current = block_kind(first);
            let next = block_kind(line);
            let indented_bullet_continuation = current == BlockKind::Bullets
                && next == BlockKind::Lead
                && line.starts_with(char::is_whitespace);
            if current != next && !indented_bullet_continuation {
                flush_block(&mut buffer, &mut output);
            }
        }
        buffer.push((line_no, line.to_owned()));
    }
    flush_block(&mut buffer, &mut output);
    output
}

/// 確認用の段落。coji/natural-japanese（MIT）の`paragraphs.py`の単位の考え方を実装した
/// （コードは写していない）。読み手がすべての段落を一度ずつ見たことを残すための番号で、判断はしない。
#[derive(Clone, Debug, Serialize)]
pub struct Paragraph {
    pub number: usize,
    pub line: usize,
    pub end_line: usize,
    /// heading（見出しの行）、list_item（箇条書きの1項目。続きの行を含む）、
    /// table_row（表の1行。区切りの行は除く）、paragraph（空行で区切った地の文）。
    pub kind: &'static str,
    pub text: String,
}

impl Paragraph {
    /// 表の「行」の列に書く形（`12`か`12-14`）。
    pub fn lines_label(&self) -> String {
        if self.line == self.end_line {
            self.line.to_string()
        } else {
            format!("{}-{}", self.line, self.end_line)
        }
    }

    /// 表の「本文」の列に書く形。区切りの`|`を逃がし、改行を空白にする。
    pub fn table_text(&self) -> String {
        self.text.replace('|', "\\|").replace('\n', " ")
    }
}

/// 段落ごとの確認を書いたファイルと、今の文書の段落を照らした結果。
/// coji/natural-japaneseが論理の書き出しで全行を拾ったかを`coverage.py`で確かめるのと同じく、
/// 確認を書き終えたかだけを機械で確かめる。確認の中身が正しいかは判断しない。
#[derive(Debug, Default, Serialize)]
pub struct ReviewCoverage {
    pub paragraphs: usize,
    pub reviewed: usize,
    /// 確認が空か、書かれていない段落の番号。
    pub missing: Vec<usize>,
    /// 今の文書にない番号（番号の書き間違いか、段落が減った文書）。
    pub unknown: Vec<usize>,
    /// 書いた行か本文が今の文書と違う段落。確認のあとに文書が変わった。
    pub changed: Vec<ChangedParagraph>,
}

#[derive(Debug, Serialize)]
pub struct ChangedParagraph {
    pub number: usize,
    pub review_lines: String,
    pub lines: String,
}

impl ReviewCoverage {
    pub fn complete(&self) -> bool {
        self.missing.is_empty() && self.unknown.is_empty() && self.changed.is_empty()
    }
}

/// 確認の1行。表の行なら、書いたときの行と本文も持つ。
struct ReviewEntry {
    number: usize,
    lines: Option<String>,
    text: Option<String>,
    check: String,
}

/// 確認の1行。`outline --paragraphs`の表の行（確認の列に記入）か、`番号: 確認`の行。
fn review_entry(line: &str) -> Option<ReviewEntry> {
    let trimmed = line.trim();
    if let Some(row) = trimmed.strip_prefix('|') {
        // 本文の列は`\|`で区切りを逃がしているので、逃がしていない`|`だけで分ける。
        let mut cells = Vec::new();
        let mut cell = String::new();
        let mut escaped = false;
        for ch in row.chars() {
            if ch == '|' && !escaped {
                cells.push(std::mem::take(&mut cell));
            } else {
                cell.push(ch);
            }
            escaped = ch == '\\' && !escaped;
        }
        if !cell.trim().is_empty() {
            cells.push(cell);
        }
        let cell = |index: usize| cells.get(index).map(|cell| cell.trim().to_owned());
        let full_row = cells.len() >= 5;
        return Some(ReviewEntry {
            number: cells.first()?.trim().parse().ok()?,
            lines: cell(1),
            text: cell(3).filter(|_| full_row),
            check: if full_row {
                cells
                    .last()
                    .map(|cell| cell.trim().to_owned())
                    .unwrap_or_default()
            } else {
                String::new()
            },
        });
    }
    let body = trimmed.trim_start_matches(['-', '*', ' ']);
    let digits = body.find(|ch: char| !ch.is_ascii_digit())?;
    let rest = body[digits..].trim_start();
    let check = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?;
    Some(ReviewEntry {
        number: body[..digits].parse().ok()?,
        lines: None,
        text: None,
        check: check.trim().to_owned(),
    })
}

/// 確認を書いたファイルを照らす。同じ番号が何度あっても、どれかに確認があれば確認済みとする。
/// 表の行は、行の番号と本文の両方を今の文書と比べる。段落を足すと後ろの行がずれ、
/// 段落を書き換えると行は同じでも本文が変わるため。
pub fn review_coverage(paragraphs: &[Paragraph], review: &str) -> ReviewCoverage {
    let mut written: BTreeMap<usize, ReviewEntry> = BTreeMap::new();
    for entry in review.lines().filter_map(review_entry) {
        match written.get_mut(&entry.number) {
            Some(seen) => {
                if seen.check.is_empty() {
                    seen.check = entry.check;
                }
                seen.lines = seen.lines.take().or(entry.lines);
                seen.text = seen.text.take().or(entry.text);
            }
            None => {
                written.insert(entry.number, entry);
            }
        }
    }
    let mut coverage = ReviewCoverage {
        paragraphs: paragraphs.len(),
        ..ReviewCoverage::default()
    };
    for paragraph in paragraphs {
        let Some(entry) = written
            .get(&paragraph.number)
            .filter(|entry| !entry.check.is_empty())
        else {
            coverage.missing.push(paragraph.number);
            continue;
        };
        coverage.reviewed += 1;
        let current = paragraph.lines_label();
        let lines_differ = entry.lines.as_ref().is_some_and(|lines| *lines != current);
        let text_differs = entry
            .text
            .as_ref()
            .is_some_and(|text| *text != paragraph.table_text());
        if lines_differ || text_differs {
            coverage.changed.push(ChangedParagraph {
                number: paragraph.number,
                review_lines: entry.lines.clone().unwrap_or_default(),
                lines: current,
            });
        }
    }
    coverage.unknown = written
        .keys()
        .copied()
        .filter(|number| *number == 0 || *number > paragraphs.len())
        .collect();
    coverage
}

fn table_delimiter(trimmed: &str) -> bool {
    trimmed.contains('-')
        && trimmed.contains('|')
        && trimmed
            .chars()
            .all(|ch| ch.is_whitespace() || matches!(ch, '|' | '-' | ':'))
}

/// 段落に分ける。コードブロック、front matter、HTMLコメントの中は数えない。
pub fn paragraphs(raw_text: &str) -> Vec<Paragraph> {
    let text = mask_html_comments(raw_text);
    let lines = text.split('\n').collect::<Vec<_>>();
    let protected = crate::text::protected_lines(&lines);
    let mut units: Vec<Paragraph> = Vec::new();
    let mut current: Option<Paragraph> = None;
    fn flush(current: &mut Option<Paragraph>, units: &mut Vec<Paragraph>) {
        if let Some(mut unit) = current.take() {
            unit.number = units.len() + 1;
            units.push(unit);
        }
    }
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if protected[index] || trimmed.is_empty() {
            flush(&mut current, &mut units);
            continue;
        }
        if table_delimiter(trimmed) {
            continue;
        }
        let unit = |kind| Paragraph {
            number: 0,
            line: index + 1,
            end_line: index + 1,
            kind,
            text: trimmed.to_owned(),
        };
        let single = if heading(line).is_some() {
            Some("heading")
        } else if trimmed.starts_with('|') && trimmed.matches('|').count() >= 2 {
            Some("table_row")
        } else {
            None
        };
        if let Some(kind) = single {
            flush(&mut current, &mut units);
            current = Some(unit(kind));
            flush(&mut current, &mut units);
        } else if is_list_item(line) {
            flush(&mut current, &mut units);
            current = Some(unit("list_item"));
        } else if let Some(open) = current.as_mut() {
            open.end_line = index + 1;
            open.text.push('\n');
            open.text.push_str(trimmed);
        } else {
            current = Some(unit("paragraph"));
        }
    }
    flush(&mut current, &mut units);
    units
}

fn round(value: f64, digits: i32) -> f64 {
    let scale = 10_f64.powi(digits);
    (value * scale).round() / scale
}

fn stripped_heading(text: &str) -> String {
    text.trim_start_matches(|ch: char| {
        ch.is_whitespace()
            || ch.is_ascii_digit()
            || ch.is_ascii_punctuation()
            || matches!(
                ch,
                '０'..='９' | '．' | '、' | '（' | '）' | '【' | '】' | '・'
            )
    })
    .trim()
    .to_lowercase()
}

fn template_word(text: &str) -> Option<&'static str> {
    let stripped = stripped_heading(text);
    TEMPLATE_HEADING_WORDS
        .iter()
        .copied()
        .find(|word| stripped.starts_with(&word.to_lowercase()))
}

fn structural_pattern(text: &str) -> bool {
    let numbered =
        Regex::new(r"^\s*([0-9０-９]+[.).、]|[①-⑳])\s*\S").expect("valid numbered-heading regex");
    let bracketed =
        Regex::new(r"^\s*[【\[［(（].+[】\]］)）]\s*$").expect("valid bracketed-heading regex");
    let towa = Regex::new(r".+とは[?？]?\s*$").expect("valid definition-heading regex");
    numbered.is_match(text) || bracketed.is_match(text) || towa.is_match(text)
}

fn summarize(
    headings: &[&OutlineEntry],
    morphology: &Morphology,
) -> Result<HeadingGroupStats, Error> {
    if headings.is_empty() {
        return Ok(HeadingGroupStats {
            count: 0,
            length_mean: 0.0,
            length_cv: 0.0,
            nominal_ending_ratio: 0.0,
            dominant_pos_signature_ratio: 0.0,
            template_hits: Vec::new(),
            structural_pattern_ratio: 0.0,
        });
    }
    let count = headings.len();
    let lengths = headings
        .iter()
        .map(|heading| heading.text.chars().count() as f64)
        .collect::<Vec<_>>();
    let mean = lengths.iter().sum::<f64>() / count as f64;
    let cv = if mean > 0.0 && count > 1 {
        let variance = lengths
            .iter()
            .map(|length| (length - mean).powi(2))
            .sum::<f64>()
            / count as f64;
        variance.sqrt() / mean
    } else {
        0.0
    };
    let mut nominal_count = 0;
    let mut signatures = HashMap::<Vec<String>, usize>::new();
    for heading in headings {
        let tokens = morphology.tokenize(&heading.text)?;
        if tokens
            .iter()
            .rev()
            .find(|token| !matches!(token.pos(0), "記号" | "補助記号" | "空白"))
            .is_some_and(|token| matches!(token.pos(0), "名詞" | "代名詞"))
        {
            nominal_count += 1;
        }
        let signature = tokens
            .iter()
            .filter(|token| {
                matches!(
                    token.pos(0),
                    "名詞" | "代名詞" | "形状詞" | "動詞" | "形容詞" | "副詞" | "接頭辞"
                )
            })
            .map(|token| token.pos(0).to_owned())
            .collect::<Vec<_>>();
        if !signature.is_empty() {
            *signatures.entry(signature).or_default() += 1;
        }
    }
    let dominant = signatures.values().copied().max().unwrap_or_default();
    let template_hits = headings
        .iter()
        .filter_map(|heading| {
            template_word(&heading.text).map(|matched| TemplateHit {
                line: heading.line,
                text: heading.text.clone(),
                matched: matched.to_owned(),
            })
        })
        .collect();
    let structural_count = headings
        .iter()
        .filter(|heading| structural_pattern(&heading.text))
        .count();
    Ok(HeadingGroupStats {
        count,
        length_mean: round(mean, 2),
        length_cv: round(cv, 3),
        nominal_ending_ratio: round(nominal_count as f64 / count as f64, 3),
        dominant_pos_signature_ratio: round(dominant as f64 / count as f64, 3),
        template_hits,
        structural_pattern_ratio: round(structural_count as f64 / count as f64, 3),
    })
}

pub fn analyze(raw_text: &str, morphology: &Morphology) -> Result<OutlineReport, Error> {
    let outline = build_outline(raw_text);
    let headings = outline
        .iter()
        .filter(|entry| entry.kind == "heading")
        .collect::<Vec<_>>();
    let mut grouped = BTreeMap::<usize, Vec<&OutlineEntry>>::new();
    for entry in &headings {
        grouped
            .entry(entry.level.unwrap_or_default())
            .or_default()
            .push(entry);
    }
    let level_distribution = grouped
        .iter()
        .map(|(level, entries)| (level.to_string(), entries.len()))
        .collect();
    let mut by_level = BTreeMap::new();
    for (level, entries) in grouped {
        by_level.insert(level.to_string(), summarize(&entries, morphology)?);
    }
    let overall = summarize(&headings, morphology)?;
    Ok(OutlineReport {
        heading_stats: HeadingStats {
            total_headings: headings.len(),
            level_distribution,
            by_level,
            overall,
        },
        outline,
    })
}
