//! Find & replace logic.

use crate::document::char_to_byte;

#[derive(Clone, Default)]
pub struct FindState {
    pub open: bool,
    pub replace_open: bool,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Character indices where each match starts.
    pub matches: Vec<usize>,
    /// Index into `matches` of the selected match.
    pub current: usize,
}

/// All non-overlapping matches of `query`, as character indices into `text`.
pub fn find_matches(text: &str, query: &str, case_sensitive: bool, whole_word: bool) -> Vec<usize> {
    let mut matches = Vec::new();
    if query.is_empty() {
        return matches;
    }
    let haystack: Vec<char> = text.chars().collect();
    let needle: Vec<char> = query.chars().collect();
    if needle.len() > haystack.len() {
        return matches;
    }
    let mut start = 0;
    while start + needle.len() <= haystack.len() {
        let candidate = &haystack[start..start + needle.len()];
        let matched = if case_sensitive {
            candidate == needle.as_slice()
        } else {
            candidate
                .iter()
                .zip(&needle)
                .all(|(a, b)| chars_eq_ignore_case(*a, *b))
        };
        if matched && (!whole_word || is_whole_word(&haystack, start, needle.len())) {
            matches.push(start);
            start += needle.len();
        } else {
            start += 1;
        }
    }
    matches
}

fn chars_eq_ignore_case(a: char, b: char) -> bool {
    a.to_lowercase().eq(b.to_lowercase())
}

fn is_whole_word(haystack: &[char], start: usize, len: usize) -> bool {
    let before = start.checked_sub(1).and_then(|i| haystack.get(i));
    let after = haystack.get(start + len);
    !before.is_some_and(|c| is_word_char(*c)) && !after.is_some_and(|c| is_word_char(*c))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Replace every match in `text` (matches are char indices, replaced back to front).
pub fn replace_all(text: &mut String, matches: &[usize], query_len: usize, replacement: &str) {
    for &start in matches.iter().rev() {
        let begin = char_to_byte(text, start);
        let end = char_to_byte(text, start + query_len);
        text.replace_range(begin..end, replacement);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_all_matches() {
        assert_eq!(find_matches("hello world hello", "hello", true, false), [0, 12]);
        assert!(find_matches("abc", "", true, false).is_empty());
        assert!(find_matches("abc", "abcd", true, false).is_empty());
    }

    #[test]
    fn matches_are_non_overlapping() {
        assert_eq!(find_matches("aaaa", "aa", true, false), [0, 2]);
    }

    #[test]
    fn case_insensitive() {
        assert_eq!(find_matches("Hello hello HELLO", "hello", false, false), [0, 6, 12]);
        assert_eq!(find_matches("Hello hello HELLO", "hello", true, false), [6]);
    }

    #[test]
    fn whole_word() {
        let text = "cat category cat scattered";
        assert_eq!(find_matches(text, "cat", true, true), [0, 13]);
        assert_eq!(find_matches(text, "cat", true, false), [0, 4, 13, 18]);
    }

    #[test]
    fn unicode_text() {
        let text = "مرحبا بالعالم، مرحبا";
        let matches = find_matches(text, "مرحبا", true, true);
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0], 0);
        let text = "你好，世界！你好";
        assert_eq!(find_matches(text, "你好", true, false), [0, 6]);
    }

    #[test]
    fn replace_all_matches() {
        let mut text = "a b a".to_owned();
        let matches = find_matches(&text, "a", true, false);
        replace_all(&mut text, &matches, 1, "X");
        assert_eq!(text, "X b X");

        let mut text = "مرحبا hello مرحبا".to_owned();
        let matches = find_matches(&text, "مرحبا", true, false);
        replace_all(&mut text, &matches, 5, "hi");
        assert_eq!(text, "hi hello hi");
    }
}
