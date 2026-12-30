//! npp-config — Notepad++ XML configuration compatibility.
//!
//! - [`raw::RawXml`]: 保真 XML 树（往返字节差 0），用于原版 `stylers.model.xml` 等配置。
//! - [`Theme`]: `stylers.xml` 语义模型（LexerType / WordsStyle / WidgetStyle / GlobalStyles）。
//! - [`Config`]: `config.xml` 的 `<GUIConfig name="...">value</GUIConfig>` 标量键值。
//! - [`xml_roundtrip`]: 读取任意 Notepad++ XML 并原样写回。

pub mod raw;

pub use raw::{RawElement, RawNode, RawXml};

use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordsStyle {
    pub name: String,
    pub style_id: String,
    pub fg_color: String,
    pub bg_color: String,
    pub font_name: String,
    pub font_size: String,
    pub font_style: String,
    /// `keywordClass`（如 `instre1` / `type1` / `substyle1`）；无则空串。
    pub keyword_class: String,
    /// `colorStyle`（部分语言如 markdown 使用）；无则空串。
    pub color_style: String,
    /// 元素内嵌文本（个别 stylers 条目内嵌词表）；无则空串。
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LexerType {
    pub name: String,
    pub desc: String,
    pub ext: String,
    pub styles: Vec<WordsStyle>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Theme {
    /// `<NotepadPlus modelDate="...">` 的日期属性；无则空串。
    pub model_date: String,
    pub lexers: Vec<LexerType>,
    /// `GlobalStyles` 下的 `WordsStyle` 与 `WidgetStyle`（保序）。
    pub global_styles: Vec<WordsStyle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Xml(String),
    MissingRoot,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Xml(e) => write!(f, "xml error: {e}"),
            ConfigError::MissingRoot => write!(f, "unexpected xml root"),
        }
    }
}

impl std::error::Error for ConfigError {}

fn attr_map(e: &quick_xml::events::BytesStart<'_>) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for a in e.attributes().with_checks(false).flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let v = a
            .unescape_value()
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned());
        m.insert(k, v);
    }
    m
}

fn style_from_raw(el: &RawElement) -> WordsStyle {
    WordsStyle {
        name: el.attr("name").unwrap_or_default().to_string(),
        style_id: el.attr("styleID").unwrap_or_default().to_string(),
        fg_color: el.attr("fgColor").unwrap_or_default().to_string(),
        bg_color: el.attr("bgColor").unwrap_or_default().to_string(),
        font_name: el.attr("fontName").unwrap_or_default().to_string(),
        font_size: el.attr("fontSize").unwrap_or_default().to_string(),
        font_style: el.attr("fontStyle").unwrap_or_default().to_string(),
        keyword_class: el.attr("keywordClass").unwrap_or_default().to_string(),
        color_style: el.attr("colorStyle").unwrap_or_default().to_string(),
        content: el.text().trim().to_string(),
    }
}

impl Theme {
    pub fn from_xml(xml: &str) -> Result<Self, ConfigError> {
        let doc = RawXml::parse(xml)?;
        let mut theme = Theme::default();
        if let Some(root) = doc.root_element() {
            if root.name == "NotepadPlus" {
                theme.model_date = root.attr("modelDate").unwrap_or_default().to_string();
            }
        }
        for l in doc.find_all("LexerType") {
            let mut lexer = LexerType {
                name: l.attr("name").unwrap_or_default().to_string(),
                desc: l.attr("desc").unwrap_or_default().to_string(),
                ext: l.attr("ext").unwrap_or_default().to_string(),
                styles: Vec::new(),
            };
            for e in l.child_elements() {
                if e.name == "WordsStyle" {
                    lexer.styles.push(style_from_raw(e));
                }
            }
            theme.lexers.push(lexer);
        }
        for g in doc.find_all("GlobalStyles") {
            for e in g.child_elements() {
                if e.name == "WordsStyle" || e.name == "WidgetStyle" {
                    theme.global_styles.push(style_from_raw(e));
                }
            }
        }
        Ok(theme)
    }

    pub fn style(&self, lexer: &str, style_name: &str) -> Option<&WordsStyle> {
        if lexer == "global" {
            return self.global_styles.iter().find(|s| s.name == style_name);
        }
        self.lexers
            .iter()
            .find(|l| l.name == lexer)
            .and_then(|l| l.styles.iter().find(|s| s.name == style_name))
    }

    /// 按 Notepad++ `stylers.xml` 结构写回（`LexerStyles` 在前、`GlobalStyles` 在后）。
    /// 字节级保真读写请用 [`RawXml`]；此方法用于修改后的结构化输出。
    pub fn to_xml(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<NotepadPlus");
        if !self.model_date.is_empty() {
            out.push_str(&format!(" modelDate=\"{}\"", esc(&self.model_date)));
        }
        out.push_str(">\n    <LexerStyles>\n");
        for l in &self.lexers {
            out.push_str(&format!(
                "        <LexerType name=\"{}\" desc=\"{}\" ext=\"{}\">\n",
                esc(&l.name),
                esc(&l.desc),
                esc(&l.ext)
            ));
            for s in &l.styles {
                write_style_line(&mut out, s);
            }
            out.push_str("        </LexerType>\n");
        }
        out.push_str("    </LexerStyles>\n    <GlobalStyles>\n");
        for s in &self.global_styles {
            write_style_line(&mut out, s);
        }
        out.push_str("    </GlobalStyles>\n</NotepadPlus>\n");
        out
    }
}

/// 读入任意 Notepad++ XML（stylers / langs / config / shortcuts / session / udl /
/// functionList / autoCompletion），原样写回，返回写回文本（应与输入逐字节一致）。
pub fn xml_roundtrip(xml: &str) -> Result<String, ConfigError> {
    Ok(RawXml::parse(xml)?.to_xml())
}

fn write_style_attrs(out: &mut String, s: &WordsStyle) {
    out.push_str(&format!(
        " name=\"{}\" styleID=\"{}\" fgColor=\"{}\" bgColor=\"{}\" fontName=\"{}\" fontStyle=\"{}\" fontSize=\"{}\"",
        esc(&s.name),
        esc(&s.style_id),
        esc(&s.fg_color),
        esc(&s.bg_color),
        esc(&s.font_name),
        esc(&s.font_style),
        esc(&s.font_size)
    ));
    if !s.keyword_class.is_empty() {
        out.push_str(&format!(" keywordClass=\"{}\"", esc(&s.keyword_class)));
    }
    if !s.color_style.is_empty() {
        out.push_str(&format!(" colorStyle=\"{}\"", esc(&s.color_style)));
    }
}

fn write_style_line(out: &mut String, s: &WordsStyle) {
    out.push_str("        <WordsStyle");
    write_style_attrs(out, s);
    if s.content.is_empty() {
        out.push_str(" />\n");
    } else {
        out.push_str(&format!(">{}</WordsStyle>\n", esc(&s.content)));
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Notepad++ `config.xml` 标量 GUIConfig 键值表（保序）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    pub gui: BTreeMap<String, String>,
    /// 无法识别的原始片段（P2 完整模型落地前保留，避免丢失用户数据）。
    pub raw_other: Vec<String>,
}

impl Config {
    pub fn from_xml(xml: &str) -> Result<Self, ConfigError> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(false);
        let mut cfg = Config::default();
        let mut in_gui = false;
        let mut cur_key: Option<String> = None;
        let mut cur_val = String::new();
        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if tag == "GUIConfig" {
                        let m = attr_map(&e);
                        cur_key = m.get("name").cloned();
                        cur_val.clear();
                        in_gui = cur_key.is_some();
                    }
                }
                Ok(Event::Empty(e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if tag == "GUIConfig" {
                        let m = attr_map(&e);
                        if let Some(name) = m.get("name") {
                            // 自闭合带值形式：<GUIConfig name="x" value="y"/>
                            let v = m.get("value").cloned().unwrap_or_default();
                            cfg.gui.insert(name.clone(), v);
                        }
                    }
                }
                Ok(Event::Text(t)) => {
                    if in_gui {
                        cur_val.push_str(&t.unescape().map(|c| c.into_owned()).unwrap_or_default());
                    }
                }
                Ok(Event::CData(c)) => {
                    if in_gui {
                        cur_val.push_str(&String::from_utf8_lossy(&c));
                    }
                }
                Ok(Event::End(e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if tag == "GUIConfig" && in_gui {
                        if let Some(k) = cur_key.take() {
                            cfg.gui.insert(k, cur_val.trim().to_owned());
                        }
                        cur_val.clear();
                        in_gui = false;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ConfigError::Xml(e.to_string())),
                _ => {}
            }
        }
        Ok(cfg)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.gui.get(key).map(|s| s.as_str())
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.gui.insert(key.to_owned(), value.to_owned());
    }

    pub fn to_xml(&self) -> String {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<NotepadPlus>\n    <GUIConfigs>\n",
        );
        for (k, v) in &self.gui {
            out.push_str(&format!(
                "        <GUIConfig name=\"{}\">{}</GUIConfig>\n",
                esc(k),
                esc(v)
            ));
        }
        out.push_str("    </GUIConfigs>\n</NotepadPlus>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLERS: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<NotepadPlus>
    <GlobalStyles>
        <WordsStyle name="GlobalOverride" styleID="0" fgColor="000000" bgColor="FFFFFF" fontName="" fontSize="" fontStyle="0" />
        <WordsStyle name="Default Style" styleID="0" fgColor="000000" bgColor="FFFFFF" fontName="Consolas" fontSize="11" fontStyle="0" />
    </GlobalStyles>
    <LexerType name="cpp" desc="C++" ext="cpp cxx">
        <WordsStyle name="DEFAULT" styleID="0" fgColor="000000" bgColor="FFFFFF" fontName="" fontSize="" fontStyle="0" />
        <WordsStyle name="COMMENTS" styleID="1" fgColor="008000" bgColor="FFFFFF" fontName="" fontSize="" fontStyle="0" />
        <WordsStyle name="KEYWORDS" styleID="5" fgColor="0000FF" bgColor="FFFFFF" fontName="" fontSize="" fontStyle="1" />
    </LexerType>
    <LexerType name="python" desc="Python" ext="py pyw">
        <WordsStyle name="KEYWORDS" styleID="1" fgColor="0000FF" bgColor="FFFFFF" fontName="" fontSize="" fontStyle="1" />
    </LexerType>
</NotepadPlus>"#;

    #[test]
    fn parse_stylers_like_notepad_plus() {
        let theme = Theme::from_xml(STYLERS).unwrap();
        assert_eq!(theme.lexers.len(), 2);
        assert_eq!(theme.global_styles.len(), 2);
        let cpp = &theme.lexers[0];
        assert_eq!(cpp.name, "cpp");
        assert_eq!(cpp.desc, "C++");
        assert_eq!(cpp.ext, "cpp cxx");
        assert_eq!(cpp.styles.len(), 3);
        let kw = theme.style("cpp", "KEYWORDS").unwrap();
        assert_eq!(kw.fg_color, "0000FF");
        assert_eq!(kw.font_style, "1");
        assert_eq!(theme.style("python", "KEYWORDS").unwrap().style_id, "1");
        assert_eq!(
            theme.style("global", "Default Style").unwrap().font_name,
            "Consolas"
        );
        assert!(theme.style("cpp", "NOPE").is_none());
    }

    #[test]
    fn stylers_write_and_reparse_roundtrip() {
        let theme = Theme::from_xml(STYLERS).unwrap();
        let xml = theme.to_xml();
        let again = Theme::from_xml(&xml).unwrap();
        assert_eq!(theme, again);
    }

    #[test]
    fn config_gui_keys_parse_set_write() {
        let xml = r#"<NotepadPlus>
  <GUIConfigs>
    <GUIConfig name="noUpdate">no</GUIConfig>
    <GUIConfig name="ScintillaViewsSplitter">0</GUIConfig>
    <GUIConfig name="TabBar">1</GUIConfig>
    <GUIConfig name="TrayIcon">1</GUIConfig>
  </GUIConfigs>
</NotepadPlus>"#;
        let mut cfg = Config::from_xml(xml).unwrap();
        assert_eq!(cfg.get("noUpdate"), Some("no"));
        assert_eq!(cfg.get("TabBar"), Some("1"));
        cfg.set("TabBar", "0");
        let out = cfg.to_xml();
        let again = Config::from_xml(&out).unwrap();
        assert_eq!(again.get("TabBar"), Some("0"));
        assert_eq!(again.get("noUpdate"), Some("no"));
        assert_eq!(again.gui.len(), 4);
    }
}
