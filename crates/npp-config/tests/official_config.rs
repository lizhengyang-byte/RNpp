//! G2 验收：直接加载 Notepad++ v8.9.9.1 官方配置模板并验证保真往返。
//!
//! 夹具取自官方 `npp.8.9.9.1.portable.x64.zip`（与源码 tag v8.9.9.1 的
//! `PowerEditor/src/stylers.model.xml`、`langs.model.xml` 一致）：
//! stylers.model.xml、langs.model.xml、autoCompletion/cpp.xml、
//! functionList/python.xml、themes/DarkModeDefault.xml、doLocalConf.xml。

use npp_config::{xml_roundtrip, RawXml, Theme};
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let p: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name]
        .iter()
        .collect();
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

fn assert_byte_identical(name: &str) -> String {
    let src = fixture(name);
    let doc = RawXml::parse(&src).unwrap_or_else(|e| panic!("parse {name}: {e}"));
    let out = doc.to_xml();
    assert_eq!(out.len(), src.len(), "{name}: length differs");
    if out != src {
        let pos = out
            .bytes()
            .zip(src.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "{name}: differs at byte {pos}: got {:?} want {:?}",
            &out[pos.saturating_sub(40)..(pos + 40).min(out.len())],
            &src[pos.saturating_sub(40)..(pos + 40).min(src.len())]
        );
    }
    assert_eq!(xml_roundtrip(&src).unwrap(), src, "{name}: roundtrip");
    src
}

#[test]
fn stylers_model_from_v8991_roundtrips_byte_identical() {
    let src = assert_byte_identical("stylers.model.xml");
    // 官方文件规模（用于防止夹具被替换成简化样本）。
    assert!(src.contains("modelDate=\"20261106\""));
    assert_eq!(src.matches("<LexerType ").count(), 93);
    assert_eq!(src.matches("<WordsStyle ").count(), 1774);
    assert_eq!(src.matches("keywordClass=\"").count(), 407);
    assert_eq!(src.matches("colorStyle=\"").count(), 34);
    assert_eq!(src.matches("<WidgetStyle ").count(), 53);
}

#[test]
fn theme_semantics_load_from_official_stylers() {
    let theme = Theme::from_xml(&fixture("stylers.model.xml")).unwrap();
    assert_eq!(theme.model_date, "20261106");
    assert_eq!(theme.lexers.len(), 93);
    let styles: usize = theme.lexers.iter().map(|l| l.styles.len()).sum();
    assert_eq!(styles, 1774);
    assert_eq!(theme.global_styles.len(), 53);

    // keywordClass / colorStyle 保留。
    let kw_count: usize = theme
        .lexers
        .iter()
        .flat_map(|l| l.styles.iter())
        .filter(|s| !s.keyword_class.is_empty())
        .count();
    assert_eq!(kw_count, 407);
    let cs_count: usize = theme
        .lexers
        .iter()
        .flat_map(|l| l.styles.iter())
        .filter(|s| !s.color_style.is_empty())
        .count();
    assert_eq!(cs_count, 34);

    let cpp = theme.lexers.iter().find(|l| l.name == "cpp").unwrap();
    let kw = cpp
        .styles
        .iter()
        .find(|s| s.style_id == "5" && s.keyword_class == "instre1")
        .expect("cpp instre1 style");
    assert_eq!(kw.fg_color, "0000FF");
    // 内嵌词表条目（原版 stylers 中个别 WordsStyle 带文本）。
    let with_content = theme
        .lexers
        .iter()
        .flat_map(|l| l.styles.iter())
        .filter(|s| !s.content.is_empty())
        .count();
    assert_eq!(with_content, 2);

    // 主题文件里的 WidgetStyle 也解析进 global_styles（如 "Current line background colour"）。
    assert!(theme.style("global", "Current line background colour").is_some());
}

#[test]
fn theme_structured_write_reparses_equal() {
    let theme = Theme::from_xml(&fixture("stylers.model.xml")).unwrap();
    let xml = theme.to_xml();
    let again = Theme::from_xml(&xml).unwrap();
    assert_eq!(theme, again);
}

#[test]
fn other_official_xml_files_roundtrip_byte_identical() {
    for name in [
        "langs.model.xml",
        "autoCompletion_cpp.xml",
        "functionList_python.xml",
        "theme_DarkModeDefault.xml",
        "doLocalConf.xml",
    ] {
        assert_byte_identical(name);
    }
}

#[test]
fn gui_config_from_official_style_keys() {
    // GUIConfig 标量键值模型的往返（config.xml 由 Notepad++ 首次运行生成，
    // 结构为 GUIConfigs 下的一组 <GUIConfig name="...">value</GUIConfig>）。
    let xml = fixture("stylers.model.xml");
    let _ = xml; // 保持夹具读取路径一致
    let cfg_xml = "<NotepadPlus>\n    <GUIConfigs>\n        <GUIConfig name=\"noUpdate\">no</GUIConfig>\n        <GUIConfig name=\"TabBar\">1</GUIConfig>\n        <GUIConfig name=\"FindDlg\" value=\"1\" />\n    </GUIConfigs>\n</NotepadPlus>\n";
    let mut c = npp_config::Config::from_xml(cfg_xml).unwrap();
    assert_eq!(c.get("noUpdate"), Some("no"));
    assert_eq!(c.get("TabBar"), Some("1"));
    assert_eq!(c.get("FindDlg"), Some("1"));
    c.set("TabBar", "0");
    let back = npp_config::Config::from_xml(&c.to_xml()).unwrap();
    assert_eq!(back.get("TabBar"), Some("0"));
}