//! npp-search — Find / Replace engine compatible with Notepad++ option semantics.
//!
//! Options mirrored from the Find dialog (english.xml ids 1603-1614):
//! Match whole word only / Match case / Regular expression / Wrap around / Backward direction.
//! Replacement: literal mode uses `NoExpand` (no `$` expansion); regex mode expands `$1`/`${name}`.

use regex::{NoExpand, Regex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub backwards: bool,
    pub wrap: bool,
    /// Notepad++ "Regular expression" `. matches newline` checkbox.
    pub dot_matches_newline: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        // Notepad++ 默认：不区分大小写、不全词、非正则、向前、循环查找。
        Self {
            case_sensitive: false,
            whole_word: false,
            regex: false,
            backwards: false,
            wrap: true,
            dot_matches_newline: false,
        }
    }
}

impl SearchOptions {
    pub fn literal() -> Self {
        Self::default()
    }

    pub fn regex() -> Self {
        Self {
            regex: true,
            case_sensitive: true,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    EmptyPattern,
    Regex(String),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchError::EmptyPattern => write!(f, "empty search pattern"),
            SearchError::Regex(e) => write!(f, "invalid regular expression: {e}"),
        }
    }
}

impl std::error::Error for SearchError {}

fn build_regex(needle: &str, opt: &SearchOptions) -> Result<Regex, SearchError> {
    if needle.is_empty() {
        return Err(SearchError::EmptyPattern);
    }
    let body = if opt.regex {
        needle.to_owned()
    } else {
        regex::escape(needle)
    };
    let body = if opt.whole_word {
        format!(r"\b(?:{body})\b")
    } else {
        body
    };
    let mut flags = String::new();
    if !opt.case_sensitive {
        flags.push('i');
    }
    if opt.dot_matches_newline {
        flags.push('s');
    }
    let pattern = if flags.is_empty() {
        body
    } else {
        format!("(?{flags}){body}")
    };
    Regex::new(&pattern).map_err(|e| SearchError::Regex(e.to_string()))
}

/// 全量匹配区间 [start, end)，按出现顺序。
pub fn find_all(
    text: &str,
    needle: &str,
    opt: &SearchOptions,
) -> Result<Vec<(usize, usize)>, SearchError> {
    let re = build_regex(needle, opt)?;
    Ok(re.find_iter(text).map(|m| (m.start(), m.end())).collect())
}

pub fn count_matches(text: &str, needle: &str, opt: &SearchOptions) -> Result<usize, SearchError> {
    Ok(find_all(text, needle, opt)?.len())
}

/// 从字节位置 `from` 起找下一个匹配。向前：start >= from；向后：start < from；wrap 决定是否折回。
pub fn find_next(
    text: &str,
    needle: &str,
    opt: &SearchOptions,
    from: usize,
) -> Result<Option<(usize, usize)>, SearchError> {
    let matches = find_all(text, needle, opt)?;
    if matches.is_empty() {
        return Ok(None);
    }
    if opt.backwards {
        if let Some(m) = matches.iter().rev().find(|(s, _)| *s < from) {
            return Ok(Some(*m));
        }
        if opt.wrap {
            return Ok(matches.last().copied());
        }
        return Ok(None);
    }
    if let Some(m) = matches.iter().find(|(s, _)| *s >= from) {
        return Ok(Some(*m));
    }
    if opt.wrap {
        return Ok(matches.first().copied());
    }
    Ok(None)
}

/// 全部替换。返回 (新文本, 替换次数)。正则替换展开 `$1`；非正则按字面量替换。
pub fn replace_all(
    text: &str,
    needle: &str,
    replacement: &str,
    opt: &SearchOptions,
) -> Result<(String, usize), SearchError> {
    let re = build_regex(needle, opt)?;
    let count = re.find_iter(text).count();
    if count == 0 {
        return Ok((text.to_owned(), 0));
    }
    let out = if opt.regex {
        re.replace_all(text, replacement).into_owned()
    } else {
        re.replace_all(text, NoExpand(replacement)).into_owned()
    };
    Ok((out, count))
}

/// 替换从 `from` 起找到的下一个匹配。返回 (新文本, 匹配区间, 替换次数)。
pub fn replace_next(
    text: &str,
    needle: &str,
    replacement: &str,
    opt: &SearchOptions,
    from: usize,
) -> Result<(String, Option<(usize, usize)>, usize), SearchError> {
    let re = build_regex(needle, opt)?;
    let Some((s, e)) = find_next(text, needle, opt, from)? else {
        return Ok((text.to_owned(), None, 0));
    };
    let repl = if opt.regex {
        re.replace(&text[s..e], replacement).into_owned()
    } else {
        replacement.to_owned()
    };
    let mut out = String::with_capacity(text.len() + repl.len());
    out.push_str(&text[..s]);
    out.push_str(&repl);
    out.push_str(&text[e..]);
    Ok((out, Some((s, e)), 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_case_and_whole_word() {
        let text = "Foo foo food foo.";
        let opt = SearchOptions {
            case_sensitive: true,
            ..SearchOptions::literal()
        };
        assert_eq!(
            find_all(text, "foo", &opt).unwrap(),
            vec![(4, 7), (8, 11), (13, 16)]
        );
        let opt = SearchOptions {
            case_sensitive: true,
            whole_word: true,
            ..SearchOptions::literal()
        };
        assert_eq!(find_all(text, "foo", &opt).unwrap(), vec![(4, 7), (13, 16)]);
        let opt = SearchOptions {
            case_sensitive: false,
            whole_word: true,
            ..SearchOptions::literal()
        };
        assert_eq!(count_matches(text, "foo", &opt).unwrap(), 3);
    }

    #[test]
    fn find_next_forward_backward_wrap() {
        let text = "abc abc abc";
        let opt = SearchOptions {
            case_sensitive: true,
            ..SearchOptions::literal()
        };
        assert_eq!(find_next(text, "abc", &opt, 0).unwrap(), Some((0, 3)));
        assert_eq!(find_next(text, "abc", &opt, 3).unwrap(), Some((4, 7)));
        assert_eq!(find_next(text, "abc", &opt, 9).unwrap(), Some((0, 3))); // wrap
        let opt = SearchOptions {
            case_sensitive: true,
            backwards: true,
            ..SearchOptions::literal()
        };
        assert_eq!(find_next(text, "abc", &opt, 4).unwrap(), Some((0, 3)));
        assert_eq!(find_next(text, "abc", &opt, 0).unwrap(), Some((8, 11))); // wrap backwards
        let opt = SearchOptions {
            case_sensitive: true,
            wrap: false,
            ..SearchOptions::literal()
        };
        assert_eq!(find_next(text, "abc", &opt, 8).unwrap(), Some((8, 11)));
        assert_eq!(find_next(text, "abc", &opt, 9).unwrap(), None);
        assert_eq!(find_next(text, "zzz", &opt, 0).unwrap(), None);
    }

    #[test]
    fn regex_replace_with_capture() {
        let text = "name: alice, age: 30";
        let opt = SearchOptions {
            regex: true,
            case_sensitive: true,
            ..SearchOptions::default()
        };
        let (out, n) = replace_all(text, r"(\w+): (\w+)", "$2=$1", &opt).unwrap();
        assert_eq!(n, 2);
        assert_eq!(out, "alice=name, 30=age");
    }

    #[test]
    fn literal_replace_does_not_expand_dollar() {
        let text = "a b a";
        let opt = SearchOptions {
            case_sensitive: true,
            ..SearchOptions::literal()
        };
        let (out, n) = replace_all(text, "a", "$1", &opt).unwrap();
        assert_eq!(n, 2);
        assert_eq!(out, "$1 b $1");
    }

    #[test]
    fn replace_next_one_only() {
        let text = "one two one two";
        let opt = SearchOptions {
            case_sensitive: true,
            ..SearchOptions::literal()
        };
        let (out, span, n) = replace_next(text, "one", "1", &opt, 1).unwrap();
        assert_eq!(span, Some((8, 11)));
        assert_eq!(n, 1);
        assert_eq!(out, "one two 1 two");
    }

    #[test]
    fn errors_for_empty_and_bad_regex() {
        let opt = SearchOptions::default();
        assert_eq!(
            find_all("x", "", &opt).unwrap_err(),
            SearchError::EmptyPattern
        );
        let opt = SearchOptions::regex();
        assert!(matches!(
            find_all("x", "(", &opt),
            Err(SearchError::Regex(_))
        ));
    }

    #[test]
    fn dot_matches_newline_flag() {
        let text = "a\nb";
        let opt = SearchOptions {
            regex: true,
            case_sensitive: true,
            dot_matches_newline: false,
            ..SearchOptions::default()
        };
        assert_eq!(count_matches(text, "a.b", &opt).unwrap(), 0);
        let opt = SearchOptions {
            dot_matches_newline: true,
            ..opt
        };
        assert_eq!(count_matches(text, "a.b", &opt).unwrap(), 1);
    }

    #[test]
    fn zero_length_matches_do_not_hang() {
        let opt = SearchOptions::regex();
        let ms = find_all("ab", "x*", &opt).unwrap();
        assert!(!ms.is_empty());
    }
}
