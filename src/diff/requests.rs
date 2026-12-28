//! 依頼の文どうしで、片方が頼む動作をもう片方が打ち消した書き換え（削除していただけますか →
//! 削除せずに残してください）の判定。
//!
//! 問いの形の依頼をふつうの依頼に言い直しても文末の働きはどちらも「依頼」なので、
//! 文末の比較では候補が出ない。打ち消しを「〜ずに」「〜ないで」などの従属の節に置くと、
//! 文末の述語の肯定・否定も入れ替わらない。そこで、打ち消された語がもう片方の文で頼む動作と
//! 同じかどうかを語の単位で比べる。打ち消しの語の数だけで判定しないのは、急がずに・忘れずに
//! のような頼み方の打ち消しや、原文にない条件（何も変えずに、誰にも見せずに）の打ち消しは
//! 頼む内容を反対にしないためである。

use std::sync::LazyLock;

use regex::Regex;

use super::endings::{ending_kind, ending_tail};
use super::negation::idiom_ranges;
use super::units::Unit;
use crate::morphology::Morpheme;

// 動作の語として数えない補助の動詞。依頼の動詞（`REQUEST_VERBS`）も数えない。
const SUPPORT_VERBS: &[&str] = &[
    "する",
    "為る",
    "できる",
    "出来る",
    "いる",
    "居る",
    "ある",
    "有る",
    "なる",
    "成る",
    "おく",
    "置く",
    "しまう",
    "みる",
    "いく",
    "くる",
    "願う",
];

// 依頼の動詞（いただく、くださる、もらう）。
const REQUEST_VERBS: &[&str] = &[
    "頂く",
    "いただく",
    "戴く",
    "下さる",
    "くださる",
    "貰う",
    "もらう",
    "呉れる",
    "くれる",
];

// 依頼の節を区切る、理由・条件・逆接の接続助詞（ので、から、が、ば、と、ても）。
// 「〜てから」の「から」は格助詞なので区切らず、頼む動作に付いた条件として残す。
const CLAUSE_BOUNDARIES: &[&str] = &[
    "ので",
    "から",
    "が",
    "けれど",
    "けれども",
    "けど",
    "のに",
    "ば",
    "と",
    "ても",
    "でも",
    "し",
    "ものの",
];

// 打ち消しのすぐあとに依頼の語が続く形（送らないでください、削除しないようにしていただけますか）。
// 頼む動作そのものを打ち消した依頼で、従属の節の打ち消しとは分けて扱う。
static NEGATED_HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:で|ように?(?:して|お願い(?:し|いた)ます|お願いでき(?:ます|ません)か)?)",
        r"(?:(?:いただけ|頂け|もらえ|くれ)(?:ます|ません|ない)?(?:でしょう)?か|ください|下さい|",
        r"(?:ほしい|欲しい|いただきたい)(?:です)?|",
        r"(?:いただけ|頂け|もらえ)(?:ますと|ると|れば|たら)(?:幸い|助かり)(?:です|ます)?)?$",
    ))
    .expect("valid negated head regex")
});

#[derive(Clone, Copy, Eq, PartialEq)]
enum Form {
    /// 「〜ずに」「〜ないで（依頼が続かない）」「〜ことなく」などの従属の節の打ち消し。
    Subordinate,
    /// 「〜ないでください」のように、依頼の述語そのものを打ち消す形。
    Head,
    /// 文末の「〜ない」など、上のどちらでもない打ち消し。動作の語から外すためだけに使う。
    Other,
}

struct Negation {
    word: usize,
    form: Form,
}

/// 1つの依頼の文の、打ち消された語と、打ち消されずに頼む動作の語。
struct RequestShape<'a> {
    tokens: &'a [Morpheme],
    /// 依頼の節の始まりの語の位置。
    start: usize,
    negations: Vec<Negation>,
    actions: Vec<usize>,
}

fn is_kanji(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}' | '々')
}

fn is_katakana(ch: char) -> bool {
    matches!(ch, '\u{30A1}'..='\u{30FA}' | 'ー')
}

fn is_suru_noun(token: &Morpheme) -> bool {
    token.pos(0) == "名詞" && token.pos(2) == "サ変可能"
}

fn is_negative_auxiliary(token: &Morpheme) -> bool {
    token.pos(0) == "助動詞" && matches!(token.dictionary_form(), "ない" | "ぬ" | "ず")
}

fn is_absence(token: &Morpheme) -> bool {
    token.pos(0) == "名詞" && matches!(token.surface.as_str(), "なし" | "無し")
}

/// 打ち消しの助動詞か、形容詞の「ない」。
fn is_negative(token: &Morpheme) -> bool {
    is_negative_auxiliary(token)
        || (token.pos(0) == "形容詞" && matches!(token.dictionary_form(), "ない" | "無い"))
}

/// 打ち消しの語（`at`）が打ち消す動作の語の位置。「削除し」「削除など せ」「削除は せ」の
/// 「する」と助詞、「削除する こと なく」の「こと」を飛ばす。使役の「させずに」は、頼む相手と
/// 動作する人が別になるので数えない。
fn negated_word(tokens: &[Morpheme], at: usize) -> Option<usize> {
    let negative = &tokens[at];
    let mut index = at;
    // 形容詞の「ない」は「〜ことなく」「〜ことのないよう」の形だけを動作の打ち消しと読む
    // （問題ない、ご遠慮なく は動作を打ち消さない）。
    if negative.pos(0) == "形容詞" || is_absence(negative) {
        let mut previous = index.checked_sub(1)?;
        if tokens[previous].pos(0) == "助詞"
            && matches!(tokens[previous].surface.as_str(), "の" | "が")
        {
            previous = previous.checked_sub(1)?;
        }
        if tokens[previous].surface == "こと" {
            index = previous;
        } else if is_absence(negative) {
            // 「確認なしで」は名詞を直接打ち消す。
            let word = &tokens[previous];
            return (is_suru_noun(word) || word.pos(0) == "動詞").then_some(previous);
        } else {
            return None;
        }
    }
    let mut skipped_suru = false;
    while let Some(previous) = index.checked_sub(1) {
        index = previous;
        let token = &tokens[index];
        match token.pos(0) {
            "助動詞" => {
                if matches!(token.dictionary_form(), "せる" | "させる") {
                    return None;
                }
            }
            "動詞"
                if matches!(
                    token.dictionary_form(),
                    "する" | "為る" | "できる" | "出来る"
                ) =>
            {
                skipped_suru = true;
            }
            "助詞" if skipped_suru && matches!(token.surface.as_str(), "など" | "は" | "も") =>
                {}
            // 「ご確認いただかずに」「送ってもらわないと」の依頼の動詞と「て」は、その前の動作の語を打ち消す。
            "動詞" if REQUEST_VERBS.contains(&token.dictionary_form()) => skipped_suru = true,
            "助詞"
                if matches!(token.surface.as_str(), "て" | "で") && token.pos(1) == "接続助詞" =>
                {}
            "動詞" if !SUPPORT_VERBS.contains(&token.dictionary_form()) => {
                // 「引っ張り合わずに」「送り直さずに」は、前の動詞が動作の語。
                let compound = token.pos(1) == "非自立可能"
                    && index
                        .checked_sub(1)
                        .is_some_and(|previous| tokens[previous].pos(0) == "動詞");
                return Some(if compound { index - 1 } else { index });
            }
            "名詞" if skipped_suru && is_suru_noun(token) => return Some(index),
            _ => return None,
        }
    }
    None
}

/// 文末の判定の範囲のうち、`token` より後ろの字面。
fn rest_of_ending<'a>(unit: &'a Unit, token: &Morpheme) -> &'a str {
    let tail = ending_tail(&unit.text);
    tail.get(token.byte_end.min(tail.len())..).unwrap_or("")
}

/// 打ち消しの語（`at`）の形。従属の節の形と、依頼の述語を打ち消す形を見分ける。
fn negation_form(unit: &Unit, at: usize) -> Form {
    let tokens = &unit.tokens;
    let negative = &tokens[at];
    let next = tokens.get(at + 1);
    let after_next = tokens.get(at + 2);
    fn surface(token: Option<&Morpheme>) -> &str {
        token.map_or("", |token| token.surface.as_str())
    }
    let rest = rest_of_ending(unit, negative);
    if is_negative_auxiliary(negative)
        && negative.dictionary_form() == "ない"
        && !rest.is_empty()
        && NEGATED_HEAD.is_match(rest)
    {
        return Form::Head;
    }
    let subordinate = if is_absence(negative) {
        // 「確認なしで」「ことなしに」。「パスワードなしでは」は条件を述べる形なので数えない。
        matches!(surface(next), "で" | "に") && surface(after_next) != "は"
    } else if negative.pos(0) == "形容詞" {
        // 「ことなく」「ことのないよう」「ことがないよう」。
        negative.surface == "なく" || surface(next) == "よう"
    } else if negative.surface == "ず" {
        // 「〜ずに」「〜ず、」「〜ずとも」と、漢字か片仮名の語が続く「〜ず」（削除せず残して）。
        match surface(next) {
            "に" | "、" | "," => true,
            "と" => surface(after_next) == "も",
            following => following
                .chars()
                .next()
                .is_some_and(|ch| is_kanji(ch) || is_katakana(ch)),
        }
    } else {
        // 「〜ないで」（依頼が続かない形）「〜ないまま」「〜ないよう」。
        // 「返信しないままのメール」のように名詞を修飾する形は状態を言うので数えない。
        // 「提出しないままになっている」も状態を言う。
        match surface(next) {
            "で" => next.is_some_and(|token| token.pos(0) == "助詞"),
            "まま" => {
                surface(after_next) != "の"
                    && !(surface(after_next) == "に"
                        && tokens
                            .get(at + 3)
                            .is_some_and(|token| token.dictionary_form() == "なる"))
            }
            "よう" => true,
            _ => false,
        }
    };
    if subordinate {
        Form::Subordinate
    } else {
        Form::Other
    }
}

/// 依頼の節の始まり。最後の理由・条件・逆接の区切り（ので、から、が、ば、たら）のあと。
/// 「ご返信いただかなくても結構ですので、内容をご確認いただけますか」の前半のように、
/// 頼む理由や前の経緯を述べる節の語は、頼む動作にも頼む動作の打ち消しにも数えない。
fn request_clause_start(tokens: &[Morpheme]) -> usize {
    tokens
        .iter()
        .enumerate()
        .rev()
        .find(|(index, token)| {
            let boundary = match token.pos(0) {
                "助詞" => {
                    token.pos(1) == "接続助詞"
                        && CLAUSE_BOUNDARIES.contains(&token.surface.as_str())
                }
                // 「なので」「ませんので」は準体助詞の「の」と「で」に分かれる。
                "助動詞" => {
                    matches!(token.surface.as_str(), "たら" | "だら" | "なら")
                        || (token.surface == "で"
                            && index
                                .checked_sub(1)
                                .is_some_and(|previous| tokens[previous].pos(1) == "準体助詞"))
                }
                _ => false,
            };
            // 「残していただければ幸いです」「送っていただけると助かります」の「ば」「と」は依頼の文末の一部。
            let wish = tokens.get(index + 1).is_some_and(|next| {
                matches!(
                    next.normalized(),
                    "幸い" | "助かる" | "嬉しい" | "有り難い" | "幸甚"
                )
            });
            boundary && !wish && *index + 1 < tokens.len()
        })
        .map_or(0, |(index, _)| index + 1)
}

/// 「だけ」「のみ」で限った語句（このページだけ、田中さんにだけ、新しいファイルだけ）。
/// 前の助詞か句読点までの字面を返す。「確認だけでなく」と「できるだけ」は何かに限る言い方ではない。
fn focused_phrases(tokens: &[Morpheme], from: usize) -> Vec<String> {
    tokens
        .iter()
        .enumerate()
        .skip(from)
        .filter(|(index, token)| {
            token.pos(1) == "副助詞"
                && matches!(token.surface.as_str(), "だけ" | "のみ")
                && !tokens
                    .get(index + 1)
                    .is_some_and(|next| matches!(next.surface.as_str(), "で" | "じゃ"))
        })
        .filter_map(|(index, _)| {
            let phrase = tokens[..index]
                .iter()
                .rev()
                .skip_while(|token| token.pos(0) == "助詞")
                .take_while(|token| !matches!(token.pos(0), "助詞" | "補助記号"))
                .collect::<Vec<_>>();
            let phrase = phrase
                .iter()
                .rev()
                .map(|token| token.surface.as_str())
                .collect::<String>();
            (!phrase.is_empty() && !phrase.ends_with("できる") && !phrase.ends_with("出来る"))
                .then_some(phrase)
        })
        .collect()
}

// 誤ったやり方を言う語（誤って削除することのないよう、無断転載せずに、二重送信せずに）。
// 打ち消すのは誤ったやり方で、頼む動作そのものではない。
const WRONG_MANNERS: &[&str] = &[
    "誤る",
    "誤",
    "間違う",
    "間違える",
    "うっかり",
    "無断",
    "不正",
    "二重",
    "勝手",
];

/// 打ち消しが動作そのものではなく、期間・やり方・二重の打ち消しで限られているか。
/// 「確認が終わるまで削除せずに」は期間を、「早く送らずに」「無理に生かさずに」はやり方を打ち消し、
/// 「予約せずに来店しないよう」は打ち消しを重ねて予約することを頼んでいる。
fn manner_only(unit: &Unit, start: usize, at: usize, word: usize) -> bool {
    let tokens = &unit.tokens;
    let segment = || {
        tokens[start..word]
            .iter()
            .rev()
            .take_while(|token| token.surface != "、")
    };
    let until = segment().any(|token| token.pos(0) == "助詞" && token.surface == "まで");
    // 誤ったやり方の語は、打ち消した語のすぐ前（「誤って」の「て」を挟んでもよい）にあるときだけ見る。
    // 「誤送信したメールは削除せずに」の「誤」は、打ち消した動作のやり方ではない。
    let wrong = tokens[start..word]
        .iter()
        .rev()
        .skip_while(|token| token.pos(1) == "接続助詞")
        .take(1)
        .any(|token| {
            WRONG_MANNERS.contains(&token.normalized())
                || WRONG_MANNERS.contains(&token.surface.as_str())
        });
    let wrong = wrong
        || ["誤", "二重", "無断", "不正"]
            .iter()
            .any(|prefix| tokens[word].surface.starts_with(prefix));
    let modified = word.checked_sub(1).is_some_and(|previous| {
        let modifier = &tokens[previous];
        modifier.pos(0) == "形容詞"
            || (modifier.pos(0) == "助動詞"
                && modifier.surface == "に"
                && previous
                    .checked_sub(1)
                    .is_some_and(|stem| tokens[stem].pos(0) == "形状詞"))
    });
    let negative = |token: &&Morpheme| {
        is_negative(token) && !matches!(rest_of_ending(unit, token), "か" | "でしょうか")
    };
    // 二重の打ち消しは、前の打ち消しと後ろの打ち消しのどちらも動作の打ち消しに数えない。
    let doubled = tokens[at + 1..]
        .iter()
        .take_while(|token| token.surface != "、")
        .any(|token| negative(&token))
        || segment().any(|token| negative(&token));
    until || wrong || modified || doubled
}

impl<'a> RequestShape<'a> {
    fn of(unit: &'a Unit) -> Self {
        let tokens = unit.tokens.as_slice();
        let start = request_clause_start(tokens);
        // 義務・推量などの慣用句（なければならない）と、問わず・関わらず・欠かさずのような
        // 副詞句の「ない」「ず」は、頼む動作の打ち消しに数えない。打ち消された語は頼む動作からも外す。
        let idioms = idiom_ranges(unit);
        let negations = tokens
            .iter()
            .enumerate()
            .skip(start)
            .filter(|(_, token)| is_negative(token) || is_absence(token))
            .filter_map(|(at, token)| {
                // 「削除してくれませんか」「送っていただけないでしょうか」の打ち消しは、問いの形の依頼の一部。
                if matches!(rest_of_ending(unit, token), "か" | "でしょうか") {
                    return None;
                }
                let word = negated_word(tokens, at)?;
                let idiom = idioms.iter().any(|range| range.contains(&token.byte_start));
                let form = if idiom || manner_only(unit, start, at, word) {
                    Form::Other
                } else {
                    negation_form(unit, at)
                };
                Some(Negation { word, form })
            })
            .filter(|negation| negation.word >= start)
            .collect::<Vec<_>>();
        let actions = (start..tokens.len())
            .filter(|index| {
                negations.iter().all(|negation| negation.word != *index)
                    && is_action(tokens, *index)
            })
            .collect();
        Self {
            tokens,
            start,
            negations,
            actions,
        }
    }

    fn has_head(&self) -> bool {
        self.negations
            .iter()
            .any(|negation| negation.form == Form::Head)
    }
}

/// 頼む動作として読める語か。動詞と、複合名詞の一部でないサ変名詞を数える。
/// 「送付先」「参加者」「削除予定」の名詞と、「押印は不要」のように不要・禁止を述べる名詞は数えない。
/// 「確認後に」「ご確認の上」は頼む動作に付いた条件として数える。
fn is_action(tokens: &[Morpheme], index: usize) -> bool {
    let token = &tokens[index];
    let next = tokens.get(index + 1);
    match token.pos(0) {
        "動詞" => {
            // 「残しておいて」の「おく」と、「協力し合って」の「合う」は補助の動詞。
            let auxiliary = token.pos(1) == "非自立可能"
                && index.checked_sub(1).is_some_and(|previous| {
                    tokens[previous].pos(1) == "接続助詞" || tokens[previous].pos(0) == "動詞"
                });
            !auxiliary
                && !SUPPORT_VERBS.contains(&token.dictionary_form())
                && !REQUEST_VERBS.contains(&token.dictionary_form())
        }
        "名詞" if is_suru_noun(token) => {
            let compound = next.is_some_and(|next| {
                matches!(next.pos(0), "名詞" | "接尾辞")
                    && !matches!(next.surface.as_str(), "後" | "前" | "時" | "済み")
            });
            let mut rest = tokens[index + 1..].iter();
            let mut following = rest.next();
            // 「遅延が起きないか」「前置きは省いて」のように「が」「は」「も」で受けた名詞は、
            // 「確認はして」「確認もお願い」のように「する」や「お願い」が続くときだけ動作と読む。
            let mut topic = false;
            if following.is_some_and(|token| matches!(token.surface.as_str(), "は" | "が" | "も"))
            {
                following = rest.next();
                topic = !following.is_some_and(|token| {
                    matches!(
                        token.dictionary_form(),
                        "する" | "為る" | "できる" | "出来る"
                    ) || matches!(token.surface.as_str(), "お願い" | "お" | "ご")
                });
            }
            // 「メールではなく」は名詞を打ち消す。
            let replaced = tokens[index + 1..]
                .iter()
                .take(3)
                .map(|token| token.surface.as_str())
                .collect::<String>()
                .starts_with("ではな");
            let unneeded = following.is_some_and(|token| {
                matches!(
                    token.surface.as_str(),
                    "不要" | "不可" | "無用" | "禁止" | "厳禁" | "なし" | "無し"
                ) || (token.pos(0) == "形容詞"
                    && matches!(token.dictionary_form(), "ない" | "無い"))
            });
            !compound && !unneeded && !topic && !replaced
        }
        _ => false,
    }
}

/// 同じ動作を指す語か。同じ語のほか、1字の漢字の語幹の動詞と、その字で始まる漢字だけのサ変名詞
/// （送る と 送付、変える と 変更、増やす と 増員）を同じ動作とみる。
fn same_action(left: &Morpheme, right: &Morpheme) -> bool {
    if left.normalized() == right.normalized() {
        return true;
    }
    let crossed = |verb: &Morpheme, noun: &Morpheme| {
        if verb.pos(0) != "動詞" || !is_suru_noun(noun) {
            return false;
        }
        let stem = verb
            .normalized()
            .chars()
            .take_while(|ch| is_kanji(*ch))
            .collect::<Vec<_>>();
        let noun = noun.normalized().chars().collect::<Vec<_>>();
        stem.len() == 1
            && noun.len() >= 2
            && noun.iter().all(|ch| is_kanji(*ch))
            && noun[0] == stem[0]
    };
    crossed(left, right) || crossed(right, left)
}

/// `negated` の文が打ち消した語を、`other` の文が頼む動作として使っているか。
///
/// 次の打ち消しは、頼む内容を反対にしないので数えない。
/// - 同じ文が同じ動作を打ち消しの外でも頼む（メールで送らずに、チャットで送って）。
///   打ち消したのはやり方で、動作ではない。
/// - 打ち消した文が、相手の文の動作を別の語で頼み直す（鍵は返送せずに、窓口で返却して）。
/// - 打ち消しのあとに、相手の文と同じ語句を「だけ」で限る（ほかのページはコピーせずに、
///   このページだけを写して）。別の相手を打ち消して、頼む相手を限っただけである。
fn crossed(negated: &RequestShape, other: &RequestShape) -> Option<String> {
    let other_focus = focused_phrases(other.tokens, other.start);
    let requested_by_negated = |word: &Morpheme| {
        negated
            .actions
            .iter()
            .any(|index| same_action(word, &negated.tokens[*index]))
    };
    negated
        .negations
        .iter()
        .filter(|negation| matches!(negation.form, Form::Subordinate | Form::Head))
        .filter(|negation| {
            !focused_phrases(negated.tokens, negation.word)
                .iter()
                .any(|phrase| other_focus.contains(phrase))
        })
        .find(|negation| {
            let word = &negated.tokens[negation.word];
            if requested_by_negated(word) {
                return false;
            }
            other.actions.iter().any(|index| {
                same_action(word, &other.tokens[*index])
                    && !requested_by_negated(&other.tokens[*index])
            })
                // 「送らないでいただけますか → 送らずに保管してください」は、頼む動作が
                // 「送らないこと」から「保管すること」に変わったので、同じく確かめる対象にする。
                || (negation.form == Form::Subordinate
                    && !negated.has_head()
                    && other.negations.iter().any(|head| {
                        head.form == Form::Head && same_action(word, &other.tokens[head.word])
                    }))
        })
        .map(|negation| negated.tokens[negation.word].normalized().to_owned())
}

/// 依頼の文どうしで、片方が頼む動作の語をもう片方が打ち消していれば、その語を返す。
pub(super) fn requested_action_negated(before: &Unit, after: &Unit) -> Option<String> {
    if ending_kind(before) != "依頼" || ending_kind(after) != "依頼" {
        return None;
    }
    let (before_shape, after_shape) = (RequestShape::of(before), RequestShape::of(after));
    crossed(&after_shape, &before_shape).or_else(|| crossed(&before_shape, &after_shape))
}
