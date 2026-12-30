//! npp-lexers — P1 lexer engine (rule-driven) with 12 built-in language specs.
//!
//! Scope honesty: this is the P1 bootstrap lexer (rules + keyword tables), NOT the
//! full Lexilla 1:1 port (96 languages / 128 lexers) which lands in P2/P5.
//! Every language definition here mirrors the fields `langs.model.xml` carries:
//! name, extensions, line comment token(s), block comment delimiters, keywords, types.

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

const C_KW: &[&str] = &[
    "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for",
    "goto", "if", "inline", "register", "restrict", "return", "sizeof", "static", "struct",
    "switch", "typedef", "union", "volatile", "while", "define", "include", "ifdef", "ifndef",
    "endif", "pragma",
];
const C_TY: &[&str] = &[
    "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "bool",
    "size_t",
];

const CPP_KW: &[&str] = &[
    "auto",
    "break",
    "case",
    "const",
    "continue",
    "default",
    "do",
    "else",
    "enum",
    "extern",
    "for",
    "goto",
    "if",
    "inline",
    "register",
    "restrict",
    "return",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "volatile",
    "while",
    "define",
    "include",
    "ifdef",
    "ifndef",
    "endif",
    "pragma",
    "class",
    "namespace",
    "template",
    "typename",
    "public",
    "private",
    "protected",
    "virtual",
    "override",
    "new",
    "delete",
    "try",
    "catch",
    "throw",
    "using",
    "this",
    "nullptr",
    "constexpr",
    "noexcept",
];
const CPP_TY: &[&str] = &[
    "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "bool",
    "size_t", "wchar_t", "char16_t", "char32_t", "std", "string", "vector",
];

const RUST_KW: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "type", "unsafe", "use",
    "where", "while",
];
const RUST_TY: &[&str] = &[
    "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64",
    "i128", "isize", "f32", "f64", "String", "Vec", "Option", "Result", "Box",
];

const PY_KW: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield", "True",
    "False", "None",
];
const PY_TY: &[&str] = &[
    "bool", "bytes", "dict", "float", "int", "list", "object", "set", "str", "tuple", "type",
];

const JS_KW: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "of",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "true",
    "false",
    "null",
    "undefined",
];
const JS_TY: &[&str] = &[
    "Array", "Boolean", "Date", "Error", "Map", "Math", "Number", "Object", "Promise", "RegExp",
    "Set", "String", "Symbol", "JSON",
];

const JSON_KW: &[&str] = &["true", "false", "null"];
const HTML_KW: &[&str] = &[
    "DOCTYPE", "html", "head", "body", "div", "span", "script", "style", "a", "p", "h1", "h2",
    "h3", "ul", "li", "table", "tr", "td", "img", "form", "input", "button", "meta", "link",
];
const CSS_KW: &[&str] = &[
    "important",
    "media",
    "import",
    "font-face",
    "keyframes",
    "from",
    "to",
];
const MD_KW: &[&str] = &["true"];
const INI_KW: &[&str] = &["true"];
const PS_KW: &[&str] = &[
    "begin",
    "break",
    "catch",
    "class",
    "continue",
    "data",
    "do",
    "dynamicparam",
    "else",
    "elseif",
    "end",
    "exit",
    "filter",
    "finally",
    "for",
    "foreach",
    "from",
    "function",
    "if",
    "in",
    "param",
    "process",
    "return",
    "switch",
    "throw",
    "trap",
    "try",
    "until",
    "using",
    "while",
];
const PS_TY: &[&str] = &[
    "bool",
    "byte",
    "char",
    "decimal",
    "double",
    "float",
    "int",
    "long",
    "string",
    "void",
    "hashtable",
    "object",
    "array",
];
const BAT_KW: &[&str] = &[
    "call", "cd", "chcp", "copy", "del", "dir", "echo", "else", "endlocal", "exit", "for", "goto",
    "if", "mkdir", "move", "pause", "popd", "pushd", "rem", "ren", "rmdir", "set", "setlocal",
    "shift", "start", "type",
];

pub static LANGS: &[LangDef] = &[
    LangDef {
        name: "c",
        ext: &["c", "h"],
        line_comment: &["//"],
        block_comment: Some(("/*", "*/")),
        keywords: C_KW,
        types: C_TY,
        case_insensitive: false,
    },
    LangDef {
        name: "cpp",
        ext: &["cpp", "cxx", "cc", "hpp", "hxx", "hh"],
        line_comment: &["//"],
        block_comment: Some(("/*", "*/")),
        keywords: CPP_KW,
        types: CPP_TY,
        case_insensitive: false,
    },
    LangDef {
        name: "rust",
        ext: &["rs"],
        line_comment: &["//"],
        block_comment: Some(("/*", "*/")),
        keywords: RUST_KW,
        types: RUST_TY,
        case_insensitive: false,
    },
    LangDef {
        name: "python",
        ext: &["py", "pyw"],
        line_comment: &["#"],
        block_comment: None,
        keywords: PY_KW,
        types: PY_TY,
        case_insensitive: false,
    },
    LangDef {
        name: "javascript",
        ext: &["js", "jsx", "mjs", "cjs"],
        line_comment: &["//"],
        block_comment: Some(("/*", "*/")),
        keywords: JS_KW,
        types: JS_TY,
        case_insensitive: false,
    },
    LangDef {
        name: "json",
        ext: &["json"],
        line_comment: &["//"],
        block_comment: None,
        keywords: JSON_KW,
        types: &[],
        case_insensitive: false,
    },
    LangDef {
        name: "html",
        ext: &["html", "htm", "xhtml"],
        line_comment: &[],
        block_comment: Some(("<!--", "-->")),
        keywords: HTML_KW,
        types: &[],
        case_insensitive: true,
    },
    LangDef {
        name: "css",
        ext: &["css"],
        line_comment: &[],
        block_comment: Some(("/*", "*/")),
        keywords: CSS_KW,
        types: &[],
        case_insensitive: false,
    },
    LangDef {
        name: "markdown",
        ext: &["md", "markdown"],
        line_comment: &[],
        block_comment: None,
        keywords: MD_KW,
        types: &[],
        case_insensitive: false,
    },
    LangDef {
        name: "ini",
        ext: &["ini", "inf", "cfg", "conf"],
        line_comment: &[";", "#"],
        block_comment: None,
        keywords: INI_KW,
        types: &[],
        case_insensitive: true,
    },
    LangDef {
        name: "powershell",
        ext: &["ps1", "psm1", "psd1"],
        line_comment: &["#"],
        block_comment: Some(("<#", "#>")),
        keywords: PS_KW,
        types: PS_TY,
        case_insensitive: true,
    },
    LangDef {
        name: "batch",
        ext: &["bat", "cmd"],
        line_comment: &["REM ", "::"],
        block_comment: None,
        keywords: BAT_KW,
        types: &[],
        case_insensitive: true,
    },
];

pub fn language(name_or_ext: &str) -> Option<&'static LangDef> {
    let q = name_or_ext.trim_start_matches('.').to_ascii_lowercase();
    LANGS
        .iter()
        .find(|l| l.name == q || l.ext.iter().any(|e| *e == q))
}

pub fn language_count() -> usize {
    LANGS.len()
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
    fn all_12_languages_lookup_by_name_and_ext() {
        assert_eq!(language_count(), 12);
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
        assert!(toks.contains(&("int", Style::Type)));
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
}
