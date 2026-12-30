//! User Defined Language (UDL) v2.x parser.
//!
//! Upstream format: `%APPDATA%\Notepad++\userDefineLang.xml` / `userDefineLangs\*.xml`.
//! Root `<NotepadPlus><UserLang name=".." ext=".." udlVersion="2.x">` with
//! `<Keywords name="instre1|instre2|type1..type8">space separated words</Keywords>`,
//! `<Styles><WordsStyle name styleID fgColor bgColor fontName fontSize fontStyle/></Styles>`.
//!
//! Scope: parses metadata, keyword sets and word styles, and produces tokens using the
//! generic lexer (keywords + `//` line comments). Full UDL operators/delimiters/folding are P2.

use crate::{lex, LangDef, Style, Token};
use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdlWordStyle {
    pub name: String,
    pub style_id: i32,
    pub fg_color: Option<u32>,
    pub bg_color: Option<u32>,
    pub font_name: String,
    pub font_size: i32,
    pub font_style: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UdlDefinition {
    pub name: String,
    pub ext: Vec<String>,
    pub udl_version: String,
    /// (group name, words) e.g. `instre1`, `type1`.
    pub keyword_groups: Vec<(String, Vec<String>)>,
    pub styles: Vec<UdlWordStyle>,
}

fn parse_color(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches('#');
    u32::from_str_radix(t, 16).ok()
}

impl UdlDefinition {
    /// 解析 UDL XML（容忍 UTF-8 BOM 与空白）。
    pub fn parse(xml: &str) -> Result<Self, String> {
        let xml = xml.trim_start_matches('\u{feff}');
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(false);
        let mut def = UdlDefinition::default();
        let mut in_keywords: Option<String> = None;
        let mut kw_buf = String::new();
        loop {
            match reader.read_event() {
                Ok(Event::Eof) => break,
                Err(e) => return Err(format!("xml error: {e}")),
                Ok(ev @ (Event::Start(_) | Event::Empty(_))) => {
                    let is_empty = matches!(ev, Event::Empty(_));
                    let e = match ev {
                        Event::Start(e) | Event::Empty(e) => e,
                        _ => unreachable!(),
                    };
                    let tag = e.name();
                    let tag = String::from_utf8_lossy(tag.as_ref()).to_string();
                    match tag.as_str() {
                        "UserLang" => {
                            for attr in e.attributes().flatten() {
                                let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                let v = attr
                                    .decode_and_unescape_value(reader.decoder())
                                    .map(|c| c.into_owned())
                                    .unwrap_or_default();
                                match k.as_str() {
                                    "name" => def.name = v,
                                    "ext" => {
                                        def.ext = v
                                            .split_whitespace()
                                            .map(|s| s.to_ascii_lowercase())
                                            .collect()
                                    }
                                    "udlVersion" => def.udl_version = v,
                                    _ => {}
                                }
                            }
                        }
                        "Keywords" => {
                            let mut gname = String::new();
                            for attr in e.attributes().flatten() {
                                let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                if k == "name" {
                                    gname = attr
                                        .decode_and_unescape_value(reader.decoder())
                                        .map(|c| c.into_owned())
                                        .unwrap_or_default();
                                }
                            }
                            kw_buf.clear();
                            if is_empty {
                                def.keyword_groups.push((gname, Vec::new()));
                                in_keywords = None;
                            } else {
                                in_keywords = Some(gname);
                            }
                        }
                        "WordsStyle" => {
                            let mut st = UdlWordStyle::default();
                            for attr in e.attributes().flatten() {
                                let k = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                let v = attr
                                    .decode_and_unescape_value(reader.decoder())
                                    .map(|c| c.into_owned())
                                    .unwrap_or_default();
                                match k.as_str() {
                                    "name" => st.name = v,
                                    "styleID" => st.style_id = v.parse().unwrap_or(0),
                                    "fgColor" => st.fg_color = parse_color(&v),
                                    "bgColor" => st.bg_color = parse_color(&v),
                                    "fontName" => st.font_name = v,
                                    "fontSize" => st.font_size = v.parse().unwrap_or(0),
                                    "fontStyle" => st.font_style = v.parse().unwrap_or(0),
                                    _ => {}
                                }
                            }
                            def.styles.push(st);
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(t)) => {
                    if in_keywords.is_some() {
                        let s = t.unescape().map(|c| c.into_owned()).unwrap_or_default();
                        kw_buf.push_str(&s);
                    }
                }
                Ok(Event::End(e)) => {
                    let tag = e.name();
                    if tag.as_ref() == b"Keywords" {
                        if let Some(g) = in_keywords.take() {
                            let words: Vec<String> =
                                kw_buf.split_whitespace().map(|w| w.to_string()).collect();
                            def.keyword_groups.push((g, words));
                        }
                        kw_buf.clear();
                    }
                }
                _ => {}
            }
        }
        if def.name.is_empty() {
            return Err("missing UserLang name".into());
        }
        Ok(def)
    }

    pub fn all_keywords(&self) -> Vec<&str> {
        self.keyword_groups
            .iter()
            .flat_map(|(_, ws)| ws.iter().map(|s| s.as_str()))
            .collect()
    }

    /// 生成通用词法器可用的语言定义（关键字来自全部 Keywords 组，行注释 `//`）。
    pub fn to_lang_def(&self) -> LangDef {
        fn leak(s: String) -> &'static str {
            Box::leak(s.into_boxed_str())
        }
        let name = leak(self.name.clone());
        let exts: Vec<&'static str> = self.ext.iter().map(|e| leak(e.clone())).collect();
        let exts: &'static [&'static str] = Box::leak(exts.into_boxed_slice());
        let kws: Vec<&'static str> = self
            .all_keywords()
            .into_iter()
            .map(|k| leak(k.to_string()))
            .collect();
        let kws: &'static [&'static str] = Box::leak(kws.into_boxed_slice());
        LangDef {
            name,
            ext: exts,
            line_comment: &["//"],
            block_comment: None,
            keywords: kws,
            types: &[],
            case_insensitive: false,
        }
    }

    /// 使用通用词法器对 `src` 分词（关键字/注释/字符串/数字）。
    pub fn tokenize(&self, src: &str) -> Vec<Token> {
        lex(&self.to_lang_def(), src)
    }

    /// 自带的短横线分隔样式查找。
    pub fn style_by_name(&self, name: &str) -> Option<&UdlWordStyle> {
        self.styles
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }
}

/// 关键字 style 的定位辅助：返回文本中处于 `Style::Keyword` 的词。
pub fn keyword_tokens<'a>(udl: &UdlDefinition, src: &'a str) -> Vec<&'a str> {
    udl.tokenize(src)
        .into_iter()
        .filter(|t| t.style == Style::Keyword)
        .map(|t| t.text(src))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<NotepadPlus>
    <UserLang name="MyLang" ext="myl MYX" udlVersion="2.2">
        <Folder name="Keywords">
            <Keywords name="instre1">if else while return</Keywords>
            <Keywords name="type1">int float</Keywords>
        </Folder>
        <Settings>
            <Global caseIgnorable="1" />
        </Settings>
        <Styles>
            <WordsStyle name="DEFAULT" styleID="0" fgColor="000000" bgColor="FFFFFF" fontName="Consolas" fontSize="11" fontStyle="0" />
            <WordsStyle name="KEYWORD1" styleID="5" fgColor="0000FF" bgColor="FFFFFF" fontName="" fontSize="" fontStyle="1" />
        </Styles>
    </UserLang>
</NotepadPlus>"#;

    #[test]
    fn parse_udl_metadata_keywords_styles() {
        let u = UdlDefinition::parse(SAMPLE).unwrap();
        assert_eq!(u.name, "MyLang");
        assert_eq!(u.ext, vec!["myl", "myx"]);
        assert_eq!(u.udl_version, "2.2");
        assert_eq!(u.keyword_groups.len(), 2);
        assert_eq!(u.keyword_groups[0].0, "instre1");
        assert_eq!(u.keyword_groups[0].1, vec!["if", "else", "while", "return"]);
        assert_eq!(u.all_keywords().len(), 6);
        assert_eq!(u.styles.len(), 2);
        let kw = u.style_by_name("keyword1").unwrap();
        assert_eq!(kw.style_id, 5);
        assert_eq!(kw.fg_color, Some(0x0000ff));
        assert_eq!(kw.font_style, 1);
        assert_eq!(u.style_by_name("DEFAULT").unwrap().font_name, "Consolas");
        assert_eq!(u.style_by_name("nope"), None);
    }

    #[test]
    fn parse_rejects_missing_name() {
        assert!(UdlDefinition::parse("<NotepadPlus><UserLang ext=\"x\"/></NotepadPlus>").is_err());
        assert!(UdlDefinition::parse("<broken").is_err());
    }

    #[test]
    fn udl_tokenize_highlights_keywords_and_comments() {
        let u = UdlDefinition::parse(SAMPLE).unwrap();
        let src = "if value return // while\nfloat x";
        let kws = keyword_tokens(&u, src);
        assert_eq!(kws, vec!["if", "return", "float"]);
        let toks = u.tokenize(src);
        assert!(toks
            .iter()
            .any(|t| t.style == Style::CommentLine && t.text(src) == "// while"));
        assert!(toks
            .iter()
            .any(|t| t.style == Style::Identifier && t.text(src) == "value"));
        let ld = u.to_lang_def();
        assert_eq!(ld.name, "MyLang");
        assert_eq!(ld.ext, &["myl", "myx"]);
        assert_eq!(ld.keywords.len(), 6);
    }
}
