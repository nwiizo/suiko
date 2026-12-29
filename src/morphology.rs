use std::sync::Arc;

use sudachi::analysis::stateless_tokenizer::StatelessTokenizer;
use sudachi::analysis::{Mode, Tokenize};
use sudachi::config::Config;
use sudachi::dic::dictionary::JapaneseDictionary;
use sudachi::dic::storage::{Storage, SudachiDicData};

use crate::Error;

/// 中身のバイト列を、`Align`の境界に置くための入れ物。
#[repr(C)]
struct AlignedAs<Align, Bytes: ?Sized> {
    _align: [Align; 0],
    bytes: Bytes,
}

// build.rs がSHA-256を検証した SudachiDict をバイナリへ埋め込む。
// `include_bytes!`は1バイト境界にしか揃えない。Sudachiは辞書の接続表・語の情報・trieを
// u16〜u64の配列として直接読み、境界に合わないときは辞書の大半を複製する（CowArray::from_bytes）。
// 境界はリンクのたびに偶然決まり、外れたビルドは実行ごとに約270MBを複製して約60ms遅かったので、
// 8バイト境界に固定する。
static ALIGNED_DICTIONARY: &AlignedAs<u64, [u8]> = &AlignedAs {
    _align: [],
    bytes: *include_bytes!(env!("SUIKO_SUDACHI_DICT_FILE")),
};
static SYSTEM_DICTIONARY: &[u8] = &ALIGNED_DICTIONARY.bytes;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Morpheme {
    pub surface: String,
    pub byte_start: usize,
    pub byte_end: usize,
    pos: Vec<String>,
    dictionary_form: String,
    normalized: String,
    reading: String,
}

fn known(value: &str) -> Option<&str> {
    if value.is_empty() || value == "*" {
        None
    } else {
        Some(value)
    }
}

impl Morpheme {
    pub fn pos(&self, index: usize) -> &str {
        self.pos.get(index).map_or("", String::as_str)
    }

    pub fn reading(&self) -> &str {
        known(&self.reading).unwrap_or(self.surface.as_str())
    }

    pub fn dictionary_form(&self) -> &str {
        known(&self.dictionary_form).unwrap_or(self.surface.as_str())
    }

    /// SudachiDictの表記統制に基づく正規化表記。異表記(サーバ/サーバー等)が
    /// 同じ値になる。未知語は表層をそのまま返す。
    pub fn normalized(&self) -> &str {
        known(&self.normalized).unwrap_or(self.surface.as_str())
    }

    /// 五段・一段の規則的な可能形の語幹。実際に可能の意味かは文脈側で確認する。
    pub(crate) fn potential_stem(&self) -> Option<String> {
        if self.pos(0) != "動詞" {
            return None;
        }
        let dictionary = self.dictionary_form();
        let last = dictionary.chars().next_back()?;
        let stem = &dictionary[..dictionary.len() - last.len_utf8()];
        if self.pos(4).starts_with("五段") {
            let ending = match last {
                'う' => 'え',
                'く' => 'け',
                'ぐ' => 'げ',
                'す' => 'せ',
                'つ' => 'て',
                'ぬ' => 'ね',
                'ぶ' => 'べ',
                'む' => 'め',
                'る' => 'れ',
                _ => return None,
            };
            Some(format!("{stem}{ending}"))
        } else if self.pos(4).contains("一段") && last == 'る' {
            Some(format!("{stem}られ"))
        } else {
            None
        }
    }
}

pub struct Morphology {
    tokenizer: StatelessTokenizer<Arc<JapaneseDictionary>>,
}

impl Morphology {
    pub fn new() -> Result<Self, Error> {
        let config =
            Config::new_embedded().map_err(|error| Error::Morphology(error.to_string()))?;
        let data = SudachiDicData::new(Storage::Borrowed(SYSTEM_DICTIONARY));
        let dictionary = JapaneseDictionary::from_cfg_storage(&config, data)
            .map_err(|error| Error::Morphology(error.to_string()))?;
        Ok(Self {
            tokenizer: StatelessTokenizer::new(Arc::new(dictionary)),
        })
    }

    pub fn tokenize(&self, text: &str) -> Result<Vec<Morpheme>, Error> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let morphemes = self
            .tokenizer
            .tokenize(text, Mode::C, false)
            .map_err(|error| Error::Morphology(error.to_string()))?;
        Ok(morphemes
            .iter()
            .map(|morpheme| Morpheme {
                surface: morpheme.surface().to_string(),
                byte_start: morpheme.begin(),
                byte_end: morpheme.end(),
                pos: morpheme.part_of_speech().to_vec(),
                dictionary_form: morpheme.dictionary_form().to_owned(),
                normalized: morpheme.normalized_form().to_owned(),
                reading: morpheme.reading_form().to_owned(),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::SYSTEM_DICTIONARY;

    // 辞書がu64の境界からずれると、Sudachiは辞書を読み込むたびに大半を複製する。
    #[test]
    fn embedded_dictionary_starts_on_a_u64_boundary() {
        let address = SYSTEM_DICTIONARY.as_ptr() as usize;
        assert_eq!(address % std::mem::align_of::<u64>(), 0);
    }
}
