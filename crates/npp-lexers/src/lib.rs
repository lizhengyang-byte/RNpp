//! npp-lexers — P1 lexer engine (rule-driven) with 12 built-in language specs.
//!
//! Scope honesty: this is the P1 bootstrap lexer (rules + keyword tables), NOT the
//! full Lexilla 1:1 port (96 languages / 128 lexers) which lands in P2/P5.
//! Every language definition here mirrors the fields `langs.model.xml` carries:
//! name, extensions, line comment token(s), block comment delimiters, keywords, types.

pub mod udl;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum Style {
    Default = 0,
    Comment = 1,
    CommentLine = 2,
    Keyword = 3,
    Number = 4,
    String = 5,
    Char = 6,
    Operator = 7,
    Identifier = 8,
    Preprocessor = 9,
    Type = 10,
    Tag = 11,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

impl Token {
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start..self.end]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LangDef {
    pub name: &'static str,
    pub ext: &'static [&'static str],
    pub line_comment: &'static [&'static str],
    pub block_comment: Option<(&'static str, &'static str)>,
    pub keywords: &'static [&'static str],
    pub types: &'static [&'static str],
    pub case_insensitive: bool,
}

use std::sync::OnceLock;

static ALL: OnceLock<Vec<LangDef>> = OnceLock::new();

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn leak_list<I: Iterator<Item = String>>(it: I) -> &'static [&'static str] {
    Box::leak(
        it.map(leak)
            .collect::<Vec<&'static str>>()
            .into_boxed_slice(),
    )
}

/// 96 种语言规格（由上游 `langs.model.xml` 生成，见 `langs_96.tsv`）。
/// 字段与原版一致：name / ext / 行注释 / 块注释起止 / 关键字。
fn parse_langs96(data: &str) -> Vec<LangDef> {
    let mut out = Vec::new();
    for line in data.lines() {
        let cols: Vec<&str> = line.splitn(6, '\t').collect();
        if cols.len() < 6 || cols[0].is_empty() {
            continue;
        }
        let name = cols[0];
        let ci = matches!(
            name,
            "html" | "ini" | "powershell" | "batch" | "vb" | "vbs" | "sql"
        );
        let block = if !cols[3].is_empty() && !cols[4].is_empty() {
            Some((leak(cols[3].to_owned()), leak(cols[4].to_owned())))
        } else {
            None
        };
        out.push(LangDef {
            name: leak(name.to_owned()),
            ext: leak_list(cols[1].split_whitespace().map(|s| s.to_owned())),
            line_comment: leak_list(cols[2].split_whitespace().map(|s| s.to_owned())),
            block_comment: block,
            keywords: leak_list(cols[5].split_whitespace().map(|s| s.to_owned())),
            types: &[],
            case_insensitive: ci,
        });
    }
    out
}

pub fn all_languages() -> &'static [LangDef] {
    ALL.get_or_init(|| parse_langs96(include_str!("langs_96.tsv")))
}

pub fn language(name_or_ext: &str) -> Option<&'static LangDef> {
    let q = name_or_ext.trim_start_matches('.').to_ascii_lowercase();
    all_languages()
        .iter()
        .find(|l| l.name == q || l.ext.iter().any(|e| *e == q))
}

pub fn language_count() -> usize {
    all_languages().len()
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

fn starts_with_any(src: &str, pos: usize, pats: &[&str]) -> Option<usize> {
    pats.iter().find_map(|p| {
        if src[pos..].starts_with(p) {
            Some(p.len())
        } else {
            None
        }
    })
}

fn is_keyword(lang: &LangDef, word: &str) -> bool {
    if lang.case_insensitive {
        let lw = word.to_ascii_lowercase();
        lang.keywords.iter().any(|k| k.to_ascii_lowercase() == lw)
    } else {
        lang.keywords.iter().any(|k| *k == word)
    }
}

fn is_type(lang: &LangDef, word: &str) -> bool {
    if lang.case_insensitive {
        let lw = word.to_ascii_lowercase();
        lang.types.iter().any(|k| k.to_ascii_lowercase() == lw)
    } else {
        lang.types.iter().any(|k| *k == word)
    }
}

/// 词法分析：返回覆盖全文本的 token（空白按 Default 合并）。
pub fn lex(lang: &LangDef, src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let n = b.len();
    let mut out: Vec<Token> = Vec::new();
    let mut push = |s: usize, e: usize, st: Style| {
        if s >= e {
            return;
        }
        if let Some(last) = out.last_mut() {
            if last.style == st && last.end == s {
                last.end = e;
                return;
            }
        }
        out.push(Token {
            start: s,
            end: e,
            style: st,
        });
    };
    let mut i = 0usize;
    while i < n {
        // whitespace
        if is_ws(b[i]) {
            let s = i;
            while i < n && is_ws(b[i]) {
                i += 1;
            }
            push(s, i, Style::Default);
            continue;
        }
        // line comment
        if let Some(len) = starts_with_any(src, i, lang.line_comment) {
            let s = i;
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            if i > s && b[i - 1] == b'\r' && i < n {
                i -= 1; // \r\n: keep \n for whitespace pass
            }
            push(s, i, Style::CommentLine);
            let _ = len;
            continue;
        }
        // block comment
        if let Some((open, close)) = lang.block_comment {
            if src[i..].starts_with(open) {
                let s = i;
                i += open.len();
                while i < n && !src[i..].starts_with(close) {
                    i += 1;
                }
                if i < n {
                    i += close.len();
                }
                push(s, i, Style::Comment);
                continue;
            }
        }
        // preprocessor (C/C++ only)
        if lang.name == "c" || lang.name == "cpp" {
            if b[i] == b'#' {
                let s = i;
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
                push(s, i, Style::Preprocessor);
                continue;
            }
        }
        // strings and chars
        if b[i] == b'"' || b[i] == b'\'' || b[i] == b'`' {
            let quote = b[i];
            let s = i;
            i += 1;
            while i < n {
                if b[i] == b'\\' {
                    i += 2.min(n - i);
                    continue;
                }
                if b[i] == quote {
                    i += 1;
                    break;
                }
                if quote != b'`' && b[i] == b'\n' {
                    break; // unterminated string stops at EOL
                }
                i += 1;
            }
            let st = if quote == b'\'' {
                Style::Char
            } else {
                Style::String
            };
            push(s, i.min(n), st);
            continue;
        }
        // numbers
        if b[i].is_ascii_digit() {
            let s = i;
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') {
                i += 1;
            }
            push(s, i, Style::Number);
            continue;
        }
        // identifiers / keywords / types
        if is_ident_start(b[i]) {
            let s = i;
            i += 1;
            while i < n && is_ident(b[i]) {
                i += 1;
            }
            let w = &src[s..i];
            let st = if is_keyword(lang, w) {
                Style::Keyword
            } else if is_type(lang, w) {
                Style::Type
            } else {
                Style::Identifier
            };
            push(s, i, st);
            continue;
        }
        // operators / punctuation
        let s = i;
        i += 1;
        push(s, i, Style::Operator);
    }
    out
}

/// 括号块折叠区间（忽略注释/字符串内的花括号；支持嵌套）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldRange {
    /// 起始 `{` 的字节偏移。
    pub open: usize,
    /// 匹配 `}` 的字节偏移。
    pub close: usize,
    /// 嵌套深度（0 为最外层）。
    pub level: usize,
}

pub fn fold_ranges(lang: &LangDef, src: &str) -> Vec<FoldRange> {
    let tokens = lex(lang, src);
    let mut stack: Vec<usize> = Vec::new();
    let mut out: Vec<FoldRange> = Vec::new();
    for t in &tokens {
        if matches!(
            t.style,
            Style::Comment | Style::CommentLine | Style::String | Style::Char
        ) {
            continue;
        }
        match t.text(src) {
            "{" => stack.push(t.start),
            "}" => {
                if let Some(open) = stack.pop() {
                    out.push(FoldRange {
                        open,
                        close: t.start,
                        level: stack.len(),
                    });
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(|f| f.open);
    out
}

/// 统计各样式 token 数（CLI/测试用）。
pub fn style_stats(tokens: &[Token]) -> Vec<(Style, usize)> {
    let mut stats: Vec<(Style, usize)> = Vec::new();
    for t in tokens {
        if let Some(e) = stats.iter_mut().find(|(s, _)| *s == t.style) {
            e.1 += 1;
        } else {
            stats.push((t.style, 1));
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles_of<'a>(lang: &LangDef, src: &'a str) -> Vec<(&'a str, Style)> {
        lex(lang, src)
            .into_iter()
            .map(|t| (t.text(src), t.style))
            .collect()
    }

    #[test]
    fn all_96_languages_lookup_by_name_and_ext() {
        assert_eq!(language_count(), 96);
        assert_eq!(language("rust").unwrap().name, "rust");
        assert_eq!(language(".rs").unwrap().name, "rust");
        assert_eq!(language("CPP").unwrap().name, "cpp");
        assert_eq!(language("py").unwrap().name, "python");
        assert!(language("unknown").is_none());
    }

    #[test]
    fn rust_lexes_keywords_strings_comments_numbers() {
        let l = language("rust").unwrap();
        let src = "fn main() { let x = 42; // hi\n let s = \"ok\"; /* block */ }";
        let toks = styles_of(l, src);
        assert!(toks.contains(&("fn", Style::Keyword)));
        assert!(toks.contains(&("let", Style::Keyword)));
        assert!(toks.contains(&("42", Style::Number)));
        assert!(toks.contains(&("\"ok\"", Style::String)));
        assert!(toks.contains(&("// hi", Style::CommentLine)));
        assert!(toks.contains(&("/* block */", Style::Comment)));
        assert!(toks.contains(&("x", Style::Identifier)));
    }

    #[test]
    fn c_preprocessor_and_types() {
        let l = language("c").unwrap();
        let src = "#include <stdio.h>\nint main(void) { return 0; }";
        let toks = styles_of(l, src);
        assert!(toks.contains(&("#include <stdio.h>", Style::Preprocessor)));
        assert!(toks.contains(&("int", Style::Keyword)));
        assert!(toks.contains(&("return", Style::Keyword)));
        assert!(toks.contains(&("0", Style::Number)));
    }

    #[test]
    fn python_hash_comment_and_keyword() {
        let l = language("python").unwrap();
        let toks = styles_of(l, "def f():\n    return True  # done\n");
        assert!(toks.contains(&("def", Style::Keyword)));
        assert!(toks.contains(&("True", Style::Keyword)));
        assert!(toks.contains(&("# done", Style::CommentLine)));
    }

    #[test]
    fn html_block_comment_and_tag_keywords_ci() {
        let l = language("html").unwrap();
        let toks = styles_of(l, "<!-- c --><DIV>x</DIV>");
        assert!(toks.contains(&("<!-- c -->", Style::Comment)));
        assert!(toks.contains(&("DIV", Style::Keyword)));
    }

    #[test]
    fn unterminated_string_does_not_eat_next_line() {
        let l = language("rust").unwrap();
        let toks = styles_of(l, "let s = \"oops\nlet y = 1;");
        let has_second_let = toks
            .iter()
            .any(|(t, s)| *t == "let" && *s == Style::Keyword);
        assert!(has_second_let);
    }

    #[test]
    fn tokens_spans_are_contiguous_and_valid() {
        let l = language("rust").unwrap();
        let src = "pub fn add(a: i32, b: i32) -> i32 { a + b }";
        let toks = lex(l, src);
        let mut cursor = 0;
        for t in &toks {
            assert_eq!(t.start, cursor);
            assert!(t.end > t.start);
            cursor = t.end;
        }
        assert_eq!(cursor, src.len());
    }

    #[test]
    fn case_insensitive_language() {
        let l = language("powershell").unwrap();
        let toks = styles_of(l, "IF ($x) { Write-Host 'ok' }");
        assert!(toks
            .iter()
            .any(|(t, s)| t.eq_ignore_ascii_case("if") && *s == Style::Keyword));
    }

    #[test]
    fn fold_ranges_nested_and_ignore_strings_comments() {
        let l = language("rust").unwrap();
        let src = "fn f() { if x { /* } */ let s = \"{\"; }\n}";
        let folds = fold_ranges(l, src);
        // 两个有效块：if 块与 fn 块；注释和字符串里的花括号不计
        assert_eq!(folds.len(), 2);
        assert_eq!(folds[0].level, 0);
        assert_eq!(folds[1].level, 1);
        let inner_open = src.find("if x {").unwrap() + 5;
        assert_eq!(folds[1].open, inner_open);
    }
}
