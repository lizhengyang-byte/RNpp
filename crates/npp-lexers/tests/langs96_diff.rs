//! G5 验收：96/96 语言差分测试。
//! 基线：官方 Notepad++ v8.9.9.1 `langs.model.xml`（96 Language 节点）。
//! 差分口径：每语言逐项比对官方 XML 元数据（name/ext/行注释/块注释/全部关键字集），
//! 并对每语言运行词法探针（关键字、行注释、块注释、字符串、数字、token 连续覆盖）。

use npp_config::RawXml;
use npp_lexers::{all_languages, language_count, lex, Style};
use std::collections::BTreeSet;

fn official() -> RawXml {
    let xml = include_str!("../../npp-config/tests/fixtures/langs.model.xml");
    RawXml::parse(xml).expect("official langs.model.xml parses")
}

fn official_languages(doc: &RawXml) -> Vec<&npp_config::RawElement> {
    doc.find_all("Language")
}

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn official_keywords(el: &npp_config::RawElement) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for k in el.child_elements().filter(|c| c.name == "Keywords") {
        let text = unescape_xml(&k.text());
        for w in text.split_whitespace() {
            out.insert(w.to_string());
        }
    }
    out
}

#[test]
fn g5_metadata_diff_96_of_96_against_official() {
    let doc = official();
    let off = official_languages(&doc);
    assert_eq!(off.len(), 96);
    assert_eq!(language_count(), 96);

    let mut checked_keywords = 0usize;
    let mut checked_styles = 0usize;
    for el in &off {
        let name = el.attr("name").expect("name");
        let lang = all_languages()
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("RNpp 缺少语言 {name}"));
        assert_eq!(
            lang.ext.iter().copied().collect::<Vec<_>>(),
            el.attr("ext").unwrap_or("").split_whitespace().collect::<Vec<_>>(),
            "{name}: 扩展名与官方不一致"
        );
        let lc = el.attr("commentLine").unwrap_or("");
        assert_eq!(
            lang.line_comment.iter().copied().collect::<Vec<_>>(),
            lc.split_whitespace().collect::<Vec<_>>(),
            "{name}: 行注释与官方不一致"
        );
        let bs = el.attr("commentStart").unwrap_or("");
        let be = el.attr("commentEnd").unwrap_or("");
        if bs.is_empty() || be.is_empty() {
            assert!(lang.block_comment.is_none(), "{name}: 官方无块注释，RNpp 有多余定义");
        } else {
            assert_eq!(lang.block_comment, Some((bs, be)), "{name}: 块注释与官方不一致");
        }
        let off_kw = official_keywords(el);
        let our_kw: BTreeSet<String> = lang.keywords.iter().map(|s| s.to_string()).collect();
        assert_eq!(our_kw, off_kw, "{name}: 关键字集与官方不一致");
        checked_keywords += off_kw.len();
        checked_styles += 1;
    }
    assert_eq!(checked_styles, 96);
    assert!(checked_keywords > 10_000, "keyword corpus too small: {checked_keywords}");
    eprintln!("G5 diff: 96/96 languages metadata+keywords matched, keywords={checked_keywords}");
}

#[test]
fn g5_lexer_probe_diff_96_of_96() {
    let doc = official();
    let off = official_languages(&doc);
    assert_eq!(off.len(), 96);
    assert_eq!(language_count(), 96);

    let mut probes = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for el in &off {
        let name = el.attr("name").unwrap_or_default();
        let lang = all_languages().iter().find(|l| l.name == name).unwrap();
        let lc = el.attr("commentLine").unwrap_or("");
        let bs = el.attr("commentStart").unwrap_or("");
        let be = el.attr("commentEnd").unwrap_or("");

        // 从官方关键字表选一个纯标识符词作关键字探针。
        let kw = official_keywords(el)
            .into_iter()
            .find(|k| {
                let mut cs = k.chars();
                matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
        let mut src = String::new();
        if let Some(k) = &kw {
            src.push_str(k);
            src.push(' ');
        }
        if let Some(first_lc) = lc.split_whitespace().next() {
            src.push_str(first_lc);
            src.push_str(" rnpp_line_comment\n");
        }
        if !bs.is_empty() && !be.is_empty() {
            src.push_str(bs);
            src.push_str(" rnpp_block_comment ");
            src.push_str(be);
            src.push(' ');
        }
        let str_expr = if bs == "\"" { "'rnpp string'" } else { "\"rnpp string\"" };
        src.push_str(str_expr);
        src.push_str(" 91827342\n");

        let toks = lex(lang, &src);
        let mut cursor = 0usize;
        let mut spans_ok = true;
        for t in &toks {
            if t.start != cursor || t.end <= t.start || t.end > src.len() {
                spans_ok = false;
                break;
            }
            cursor = t.end;
        }
        if !spans_ok || cursor != src.len() {
            failures.push(format!("{name}: token span not contiguous"));
            continue;
        }
        let has = |s: &str, st: Style| toks.iter().any(|t| t.text(&src) == s && t.style == st);
        let mut bad = Vec::new();
        if let Some(k) = &kw {
            if !has(k, Style::Keyword) {
                bad.push(format!("keyword {k}"));
            }
        }
        if let Some(first_lc) = lc.split_whitespace().next() {
            let expected = format!("{first_lc} rnpp_line_comment");
            if !toks.iter().any(|t| t.style == Style::CommentLine && t.text(&src).starts_with(first_lc)) {
                bad.push(format!("line comment {expected}"));
            }
        } else if kw.is_none() {
            // 极少数无注释无关键字的语言仍须通过字符串/数字探针
        }
        if !bs.is_empty() && !be.is_empty() {
            let expected = format!("{bs} rnpp_block_comment {be}");
            if !has(&expected, Style::Comment) {
                bad.push(format!("block comment {expected}"));
            }
        }
        if !(has("\"rnpp string\"", Style::String) || has("'rnpp string'", Style::Char)) {
            bad.push("string".into());
        }
        if !has("91827342", Style::Number) {
            bad.push("number".into());
        }
        probes += 1;
        if !bad.is_empty() {
            failures.push(format!("{name}: {}", bad.join(", ")));
        }
    }
    assert!(failures.is_empty(), "G5 probe failures: {failures:#?}");
    assert_eq!(probes, 96);
    eprintln!("G5 probe: {probes}/96 languages passed lexer probe diff");
}
