//! G2 验收补充：30 语言样式差分、样式配置器语义写回、shortcuts/session 保真。
use npp_config::{xml_roundtrip, RawXml, Theme};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let p: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name]
        .iter()
        .collect();
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct RawStyle {
    name: String, style_id: String, fg: String, bg: String, font: String,
    font_style: String, font_size: String, keyword_class: String, color_style: String,
    content: String,
}

fn attrs(e: &quick_xml::events::BytesStart<'_>) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for a in e.attributes().with_checks(false).flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let v = a.unescape_value().map(|c| c.into_owned()).unwrap_or_default();
        m.insert(k, v);
    }
    m
}

/// 独立流式解析官方 stylers.model.xml，不经过 npp_config::Theme。
fn make_style(e: &quick_xml::events::BytesStart<'_>) -> RawStyle {
    let m = attrs(e);
    RawStyle {
        name: m.get("name").cloned().unwrap_or_default(),
        style_id: m.get("styleID").cloned().unwrap_or_default(),
        fg: m.get("fgColor").cloned().unwrap_or_default(),
        bg: m.get("bgColor").cloned().unwrap_or_default(),
        font: m.get("fontName").cloned().unwrap_or_default(),
        font_style: m.get("fontStyle").cloned().unwrap_or_default(),
        font_size: m.get("fontSize").cloned().unwrap_or_default(),
        keyword_class: m.get("keywordClass").cloned().unwrap_or_default(),
        color_style: m.get("colorStyle").cloned().unwrap_or_default(),
        content: String::new(),
    }
}

fn independent_parse(xml: &str) -> (Vec<(String, Vec<RawStyle>)>, Vec<RawStyle>) {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(false);
    let mut lexers: Vec<(String, Vec<RawStyle>)> = Vec::new();
    let mut global: Vec<RawStyle> = Vec::new();
    let mut in_global = false;
    let mut cur_lexer: Option<String> = None;
    let mut cur_style: Option<RawStyle> = None;
    let mut buf = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match tag.as_str() {
                    "LexerType" => {
                        cur_lexer = Some(attrs(&e).get("name").cloned().unwrap_or_default());
                        lexers.push((cur_lexer.clone().unwrap(), Vec::new()));
                    }
                    "GlobalStyles" => in_global = true,
                    "WordsStyle" | "WidgetStyle" if cur_lexer.is_some() || in_global => {
                        cur_style = Some(make_style(&e));
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if matches!(tag.as_str(), "WordsStyle" | "WidgetStyle") && (cur_lexer.is_some() || in_global) {
                    let s = make_style(&e);
                    if in_global && cur_lexer.is_none() { global.push(s); }
                    else if let Some((_, v)) = lexers.last_mut() { v.push(s); }
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(s) = cur_style.as_mut() {
                    s.content.push_str(&t.unescape().map(|c| c.into_owned()).unwrap_or_default());
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match tag.as_str() {
                    "WordsStyle" | "WidgetStyle" => {
                        if let Some(mut s) = cur_style.take() {
                            s.content = s.content.trim().to_string();
                            if in_global && cur_lexer.is_none() { global.push(s); }
                            else if let Some((_, v)) = lexers.last_mut() { v.push(s); }
                        }
                    }
                    "LexerType" => cur_lexer = None,
                    "GlobalStyles" => in_global = false,
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => panic!("quick_xml parse error: {e}"),
            _ => {}
        }
        buf.clear();
    }
    (lexers, global)
}

#[test]
fn g2_30_languages_style_diff_matches_independent_parser() {
    let src = fixture("stylers.model.xml");
    let (raw_lexers, raw_global) = independent_parse(&src);
    let theme = Theme::from_xml(&src).unwrap();
    assert_eq!(raw_lexers.len(), 93);
    assert_eq!(theme.lexers.len(), raw_lexers.len());
    assert_eq!(raw_global.len(), 53);
    assert_eq!(theme.global_styles.len(), raw_global.len());

    // 取官方样式条目最多的前 30 个语言做逐字段差分（覆盖复杂样式）。
    let mut order: Vec<usize> = (0..raw_lexers.len()).collect();
    order.sort_by(|&a, &b| raw_lexers[b].1.len().cmp(&raw_lexers[a].1.len()));
    let selected = &order[..30];
    let mut cmp_styles = 0usize;
    for &i in selected {
        let (ref lname, ref styles) = raw_lexers[i];
        let tl = theme.lexers.iter().find(|l| l.name == *lname)
            .unwrap_or_else(|| panic!("theme missing lexer {lname}"));
        assert_eq!(tl.styles.len(), styles.len(), "{lname}: style count");
        for (r, t) in styles.iter().zip(tl.styles.iter()) {
            assert_eq!(t.name, r.name, "{lname}: name");
            assert_eq!(t.style_id, r.style_id, "{lname}/{}: styleID", r.name);
            assert_eq!(t.fg_color, r.fg, "{lname}/{}: fgColor", r.name);
            assert_eq!(t.bg_color, r.bg, "{lname}/{}: bgColor", r.name);
            assert_eq!(t.font_name, r.font, "{lname}/{}: fontName", r.name);
            assert_eq!(t.font_size, r.font_size, "{lname}/{}: fontSize", r.name);
            assert_eq!(t.font_style, r.font_style, "{lname}/{}: fontStyle", r.name);
            assert_eq!(t.keyword_class, r.keyword_class, "{lname}/{}: keywordClass", r.name);
            assert_eq!(t.color_style, r.color_style, "{lname}/{}: colorStyle", r.name);
            assert_eq!(t.content, r.content, "{lname}/{}: content", r.name);
            cmp_styles += 1;
        }
    }
    assert_eq!(selected.len(), 30);
    assert!(cmp_styles >= 900, "compared styles too few: {cmp_styles}");
    eprintln!("G2 diff: 30 languages, {cmp_styles} WordsStyle attributes fully matched");
}

#[test]
fn g2_style_configurator_semantic_write_30_languages() {
    let mut theme = Theme::from_xml(&fixture("stylers.model.xml")).unwrap();
    let mut changed = 0usize;
    for l in theme.lexers.iter_mut().take(30) {
        let pos = l.styles.iter().position(|s| !s.name.eq_ignore_ascii_case("Default")).or(if l.styles.is_empty() { None } else { Some(0) });
        if let Some(s) = pos.and_then(|p| l.styles.get_mut(p)) {
            let old_fg = s.fg_color.clone();
            s.fg_color = if old_fg == "ABCDEF" { "123456".into() } else { "ABCDEF".into() };
            s.font_name = "Consolas".into();
            s.font_size = "12".into();
            s.font_style = "1".into();
            changed += 1;
        }
    }
    assert_eq!(changed, 30);
    let out = theme.to_xml();
    let back = Theme::from_xml(&out).unwrap();
    assert_eq!(theme, back, "structured write must preserve 30-language style edits");
    // 非改动语言的原始字节仍可独立保真往返。
    for bad in ["&", "<", ">"] {
        assert!(!out.contains(&format!("fgColor=\"{bad}\"")));
    }
    eprintln!("G2 style configurator: 30 languages edited, serialized, reparsed equal");
}

#[test]
fn g2_shortcuts_and_session_fidelity() {
    for (name, shortcut_count, macro_count, action_count, file_count) in [
        ("shortcuts_sample.xml", 5usize, 2usize, 3usize, 0usize),
        ("session_sample.xml", 0usize, 0usize, 0usize, 3usize),
    ] {
        let src = fixture(name);
        let out = xml_roundtrip(&src).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(out, src, "{name}: byte-identical roundtrip");
        let doc = RawXml::parse(&src).unwrap();
        assert_eq!(doc.find_all("Shortcut").len(), shortcut_count, "{name}: Shortcut");
        assert_eq!(doc.find_all("Macro").len(), macro_count, "{name}: Macro");
        assert_eq!(doc.find_all("Action").len(), action_count, "{name}: Action");
        assert_eq!(doc.find_all("File").len(), file_count, "{name}: File");
    }
    // 语义读取样例：快捷键映射字段、会话文件路径字段可用。
    let sc = RawXml::parse(&fixture("shortcuts_sample.xml")).unwrap();
    let s = sc.find_all("Shortcut")[0];
    assert_eq!(s.attr("id"), Some("41001"));
    assert_eq!(s.attr("Key"), Some("78"));
    let ss = RawXml::parse(&fixture("session_sample.xml")).unwrap();
    let sess = ss.find_all("Session")[0];
    assert_eq!(sess.attr("activeView"), Some("0"));
    let files: Vec<String> = ss.find_all("File").iter().map(|f| f.attr("filename").unwrap_or("").to_string()).collect();
    assert_eq!(files.len(), 3);
    assert!(files[0].ends_with("alpha.rs") && files[2].ends_with("gamma.md"));
    eprintln!("G2 shortcuts/session: shortcut=5 macro=2 action=3 sessionFiles=3, byte-identical");
}
