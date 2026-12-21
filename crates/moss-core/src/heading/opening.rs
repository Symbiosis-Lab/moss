//! The label of an untitled page: the opening words of its body.

const CJK_CHARS: usize = 20;
const WORDS: usize = 8;

/// Han (including iteration marks and the ideographic zero), Hiragana,
/// Katakana and Hangul, including their extended and halfwidth forms.
pub(crate) fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{1100}'..='\u{11ff}' | '\u{3040}'..='\u{30ff}' | '\u{3130}'..='\u{318f}' | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}'
        | '々' | '〇' | '\u{a960}'..='\u{a97f}' | '\u{d7b0}'..='\u{d7ff}'
        | '\u{ff66}'..='\u{ff9f}' | '\u{ffa0}'..='\u{ffdc}' | '\u{1aff0}'..='\u{1b16f}'
        | '\u{20000}'..='\u{323af}')
}

/// About the first 20 characters of CJK text or 8 words of other text, with an
/// ellipsis when the text goes on. Whitespace runs count as one space.
/// `None` when there is no text.
pub fn opening_words(plain: &str) -> Option<String> {
    let text = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let letters = text.chars().filter(|c| !c.is_whitespace());
    let cjk = letters.clone().filter(|&c| is_cjk(c)).count();
    if cjk * 2 > letters.count() {
        let head: String = text.chars().take(CJK_CHARS).collect();
        let cut = head.len() < text.len();
        return Some(if cut { format!("{}…", head.trim_end()) } else { head }).filter(|s| !s.is_empty());
    }
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    let head = words.iter().take(WORDS).copied().collect::<Vec<_>>().join(" ");
    match words.len() {
        0 => None,
        n if n > WORDS => Some(format!("{head}…")),
        _ => Some(head),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_includes_iteration_marks_and_extended_or_halfwidth_letters() {
        for c in ['々', '〇', '\u{a960}', '\u{d7b0}', 'ｶ', '\u{ffa1}', '\u{1aff0}', '𠀀'] {
            assert!(is_cjk(c), "expected CJK: {c}");
        }
        assert!(!is_cjk('a'));
    }

    #[test]
    fn halfwidth_kana_opening_is_cut_by_characters() {
        assert_eq!(opening_words(&"ｶ".repeat(21)), Some(format!("{}…", "ｶ".repeat(20))));
    }

    #[test]
    fn cjk_text_is_cut_by_characters() {
        let text = "今天和朋友在院子里吃了火锅，天气很冷，大家都很开心，一直聊到很晚才散。";
        assert_eq!(opening_words(text).as_deref(), Some("今天和朋友在院子里吃了火锅，天气很冷，大…"));
    }

    #[test]
    fn short_text_is_kept_whole() {
        assert_eq!(opening_words("今天吃火锅。").as_deref(), Some("今天吃火锅。"));
        assert_eq!(opening_words("Three herons").as_deref(), Some("Three herons"));
    }

    #[test]
    fn other_text_is_cut_by_words() {
        let text = "Walked along the river this morning and saw three herons";
        assert_eq!(opening_words(text).as_deref(), Some("Walked along the river this morning and saw…"));
    }

    #[test]
    fn no_text_gives_none() {
        assert_eq!(opening_words("  \n "), None);
    }
}
