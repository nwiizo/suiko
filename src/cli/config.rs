//! `.suiko.toml`の読み込みと、設定（外す規則・理由付きの許可・語の規則・パスごとの種類）を適用したlint。

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};
use serde::{Deserialize, Serialize};

use crate::lint::Finding;
use crate::morphology::Morphology;
use crate::{Error, lint, read_source};

use super::{DocType, FailOn, Genre};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    version: u32,
    genre: Option<Genre>,
    /// 文書の種類。CLIの`--doc-type`が優先する。
    doc_type: Option<DocType>,
    pub(super) fail_on: Option<FailOn>,
    #[serde(default)]
    disabled_rules: Vec<String>,
    #[serde(default)]
    allow: Vec<Allowance>,
    #[serde(default)]
    word_rules: Vec<lint::WordRule>,
    /// ファイルごとの文書の種類・ジャンル（`[[paths]]`）。使い方は`PathSettings`。
    #[serde(default)]
    paths: Vec<PathSettings>,
    /// `[[paths]]`の`glob`を照らす基準（設定ファイルのあるディレクトリ）。
    #[serde(skip)]
    base: PathBuf,
}

/// `[[paths]]`の1件。`lint`・`compare`・`check`が、ファイルごとに次の順で文書の種類とジャンルを決める。
///
/// 1. コマンドラインの`--doc-type`・`--genre`
/// 2. `glob`が一致した最初の`[[paths]]`（その表に書いていないキーは3へ）
/// 3. 設定の最上位の`doc_type`・`genre`
///
/// `glob`は、コマンドラインで指定したままのパスを、設定ファイルのあるディレクトリからの相対パスに
/// 直して照らす（「.」「..」は字面で解決し、シンボリックリンクはたどらない。区切りは「/」）。
/// 設定ファイルのディレクトリの外のファイルと標準入力（-）は、どの`[[paths]]`にも一致しない。
/// `*`と`?`は「/」をまたがず、`**`は任意の階層に一致する。`[abc]`・`{a,b}`も使える。
/// 本文や前付けからは推定しない。
///
/// ```toml
/// [[paths]]
/// glob = "slides/**/*.md"
/// doc_type = "slides"
/// ```
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PathSettings {
    glob: String,
    genre: Option<Genre>,
    doc_type: Option<DocType>,
    #[serde(skip)]
    matcher: Option<GlobMatcher>,
}

/// 1つのファイルに当てる文書の種類とジャンル（`file_settings`が決める）。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FileSettings {
    pub(super) genre: Option<Genre>,
    pub(super) doc_type: Option<DocType>,
}

/// コマンドラインの指定、`[[paths]]`、設定の最上位の順で、`file`に当てる種類とジャンルを決める。
/// `file`が`None`なら`[[paths]]`を見ない（実行全体の値）。
pub(super) fn file_settings(
    genre: Option<Genre>,
    doc_type: Option<DocType>,
    config: Option<&Config>,
    file: Option<&Path>,
) -> FileSettings {
    let configured = config.map_or_else(FileSettings::default, |config| {
        let entry = file.and_then(|file| config.path_entry(file));
        FileSettings {
            genre: entry.and_then(|entry| entry.genre).or(config.genre),
            doc_type: entry.and_then(|entry| entry.doc_type).or(config.doc_type),
        }
    });
    FileSettings {
        genre: genre.or(configured.genre),
        doc_type: doc_type.or(configured.doc_type),
    }
}

/// 「.」「..」を字面で解決した絶対パス。シンボリックリンクはたどらない。
pub(super) fn lexical_absolute(cwd: &Path, path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in cwd.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(component),
        }
    }
    normalized
}

/// 設定で外した指摘の、規則ごとの件数。`disabled_rules`と`[[allow]]`に分ける。
#[derive(Debug, Default, Serialize)]
pub(super) struct Suppressed {
    pub(super) disabled_rules: BTreeMap<String, usize>,
    pub(super) allow: BTreeMap<String, usize>,
}

impl Suppressed {
    /// 1件も外していなければ`None`（出力しない）。
    pub(super) fn into_option(self) -> Option<Self> {
        (!self.disabled_rules.is_empty() || !self.allow.is_empty()).then_some(self)
    }

    pub(super) fn total(&self) -> usize {
        self.disabled_rules
            .values()
            .chain(self.allow.values())
            .sum()
    }
}

/// 設定が指摘を外した理由。
enum Suppression {
    DisabledRule,
    Allow,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Allowance {
    category: String,
    rule_id: Option<String>,
    text: String,
    reason: String,
}

impl Config {
    /// `file`に一致する最初の`[[paths]]`。
    fn path_entry(&self, file: &Path) -> Option<&PathSettings> {
        if self.paths.is_empty() || file == Path::new("-") {
            return None;
        }
        let cwd = std::env::current_dir().ok()?;
        let relative = lexical_absolute(&cwd, file)
            .strip_prefix(&self.base)
            .ok()?
            .components()
            .map(|component| component.as_os_str().to_str())
            .collect::<Option<Vec<_>>>()?
            .join("/");
        self.paths.iter().find(|entry| {
            entry
                .matcher
                .as_ref()
                .is_some_and(|matcher| matcher.is_match(&relative))
        })
    }

    fn compile_paths(&mut self, path: &Path) -> Result<(), Error> {
        for entry in &mut self.paths {
            if entry.genre.is_none() && entry.doc_type.is_none() {
                return Err(config_error(
                    path,
                    format!(
                        "paths（glob = \"{}\"）には doc_type か genre を指定してください",
                        entry.glob
                    ),
                ));
            }
            let matcher = GlobBuilder::new(&entry.glob)
                .literal_separator(true)
                .build()
                .map_err(|e| config_error(path, format!("paths.glob を解釈できません: {e}")))?
                .compile_matcher();
            entry.matcher = Some(matcher);
        }
        Ok(())
    }

    fn validate(&self, path: &Path) -> Result<(), Error> {
        if self.version != 1 {
            return Err(config_error(
                path,
                format!(
                    "version = {} は未対応です。version = 1 を指定してください",
                    self.version
                ),
            ));
        }
        for rule in &self.disabled_rules {
            if !lint::is_known_rule(rule) {
                return Err(config_error(path, format!("未知のルールです: {rule}")));
            }
        }
        for allowance in &self.allow {
            if !lint::is_known_rule(&allowance.category) {
                return Err(config_error(
                    path,
                    format!("未知のルールです: {}", allowance.category),
                ));
            }
            if allowance.text.trim().is_empty() {
                return Err(config_error(path, "allow.text は空にできません"));
            }
            if allowance.reason.trim().is_empty() {
                return Err(config_error(path, "allow.reason は空にできません"));
            }
            if let Some(rule_id) = &allowance.rule_id
                && (allowance.category != "custom_wording"
                    || !self.word_rules.iter().any(|rule| rule.id == *rule_id))
            {
                return Err(config_error(
                    path,
                    format!(
                        "allow.rule_id は custom_wording の登録済みIDを指定してください: {rule_id}"
                    ),
                ));
            }
        }
        lint::validate_word_rules(&self.word_rules)
            .map_err(|message| config_error(path, message))?;
        Ok(())
    }

    fn suppression(&self, finding: &Finding) -> Option<Suppression> {
        let (category, rule_id) = finding
            .category
            .strip_prefix("custom_wording/")
            .map_or((finding.category.as_str(), None), |id| {
                ("custom_wording", Some(id))
            });
        if self.disabled_rules.iter().any(|rule| rule == category) {
            return Some(Suppression::DisabledRule);
        }
        self.allow
            .iter()
            .any(|allowance| {
                allowance.category == category
                    && allowance
                        .rule_id
                        .as_deref()
                        .is_none_or(|id| rule_id == Some(id))
                    && finding.excerpt.contains(&allowance.text)
            })
            .then_some(Suppression::Allow)
    }
}

fn config_error(path: &Path, message: impl Into<String>) -> Error {
    Error::Config {
        path: path.display().to_string(),
        message: message.into(),
    }
}

pub(super) fn load_config(
    explicit: Option<&Path>,
    no_config: bool,
) -> Result<Option<Config>, Error> {
    let Some(path) = config_path(explicit, no_config)? else {
        return Ok(None);
    };
    if explicit.is_none()
        && !path
            .try_exists()
            .map_err(|e| config_error(&path, e.to_string()))?
    {
        return Ok(None);
    }
    let source = read_source(&path)?;
    parse_config(&path, &source).map(Some)
}

pub(super) fn config_path(
    explicit: Option<&Path>,
    no_config: bool,
) -> Result<Option<PathBuf>, Error> {
    if no_config {
        return Ok(None);
    }
    explicit.map(Path::to_path_buf).map_or_else(
        || {
            std::env::current_dir()
                .map(|dir| Some(dir.join(".suiko.toml")))
                .map_err(|source| config_error(Path::new(".suiko.toml"), source.to_string()))
        },
        |path| Ok(Some(path)),
    )
}

pub(super) fn parse_config(path: &Path, source: &str) -> Result<Config, Error> {
    let mut config = toml::from_str::<Config>(source)
        .map_err(|source| config_error(path, source.to_string()))?;
    config.validate(path)?;
    config.compile_paths(path)?;
    // 例文の照合には辞書が要るので、例文を書いたルールがあるときだけ読み込む。
    if lint::has_word_rule_examples(&config.word_rules) {
        lint::check_word_rule_examples(&config.word_rules, &Morphology::new()?)?
            .map_err(|message| config_error(path, message))?;
    }
    let cwd = std::env::current_dir().map_err(|e| config_error(path, e.to_string()))?;
    config.base = lexical_absolute(&cwd, path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    Ok(config)
}

/// 設定を当てたlintの結果と、設定で外した指摘の件数。
pub(super) fn configured_lint(
    text: &str,
    morphology: &Morphology,
    genre: Option<&str>,
    doc_type: Option<DocType>,
    experimental: bool,
    config: Option<&Config>,
) -> Result<(lint::LintReport, Suppressed), Error> {
    let mut report = lint::analyze(text, morphology, genre, experimental)?;
    // 文書の種類は検出のあと、設定の除外より前に当てる（外した件数を設定と混ぜない）。
    if let Some(doc_type) = doc_type {
        lint::apply_doc_type(&mut report, text, doc_type.as_str());
    }
    if let Some(config) = config {
        report.findings.extend(lint::word_rule_findings(
            text,
            morphology,
            &config.word_rules,
        )?);
        report.findings.sort_by_key(|finding| finding.line);
    }
    let suppressed = apply_config(&mut report, config);
    Ok((report, suppressed))
}

fn category_counts(findings: &[Finding]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for finding in findings {
        *counts.entry(finding.category.clone()).or_default() += 1;
    }
    counts
}

/// 設定による除外を適用し、残ったfindingの総数とカテゴリ別内訳、外した件数を返す。
fn retain_allowed(
    findings: &mut Vec<Finding>,
    config: &Config,
) -> (usize, BTreeMap<String, usize>, Suppressed) {
    let mut suppressed = Suppressed::default();
    findings.retain(|finding| {
        let counts = match config.suppression(finding) {
            None => return true,
            Some(Suppression::DisabledRule) => &mut suppressed.disabled_rules,
            Some(Suppression::Allow) => &mut suppressed.allow,
        };
        *counts.entry(finding.category.clone()).or_default() += 1;
        false
    });
    (findings.len(), category_counts(findings), suppressed)
}

fn apply_config(report: &mut lint::LintReport, config: Option<&Config>) -> Suppressed {
    let Some(config) = config else {
        return Suppressed::default();
    };
    let (total, by_category, suppressed) = retain_allowed(&mut report.findings, config);
    report.stats.total_findings = total;
    report.stats.by_category = by_category;
    suppressed
}

pub(super) fn apply_reading_load_config(
    report: &mut lint::ReadingLoadReport,
    config: Option<&Config>,
) -> Suppressed {
    let Some(config) = config else {
        return Suppressed::default();
    };
    let (total, by_category, suppressed) = retain_allowed(&mut report.findings, config);
    report.stats.total = total;
    report.stats.by_category = by_category;
    suppressed
}
