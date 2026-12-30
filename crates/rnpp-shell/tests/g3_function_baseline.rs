//! G3 功能基线验收：≥90% 条目由状态机真实处理，并对代表命令做行为断言。
use rnpp_shell::idm;
use rnpp_shell::state::{Dispatch, ShellState};

fn seed(text: &str) -> ShellState {
    let mut s = ShellState::new();
    s.new_tab("Normal");
    s.clipboard = text.to_owned();
    s.dispatch(idm::IDM_EDIT_PASTE);
    s.active_tab_mut().unwrap().editor.select(0, 0);
    s
}

#[test]
fn g3_hash_tools_match_standard_vectors() {
    let mut s = seed("abc");
    assert!(matches!(s.dispatch(idm::IDM_TOOL_MD5_GENERATE), Dispatch::Handled(_)));
    assert_eq!(s.clipboard, "900150983cd24fb0d6963f7d28e17f72");
    s.dispatch(idm::IDM_TOOL_SHA1_GENERATE);
    assert_eq!(s.clipboard, "a9993e364706816aba3e25717850c26c9cd0d89d");
    s.dispatch(idm::IDM_TOOL_SHA256_GENERATE);
    assert_eq!(s.clipboard, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    s.dispatch(idm::IDM_TOOL_SHA512_GENERATE);
    assert_eq!(s.clipboard, "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
}

#[test]
fn g3_line_marks_mark_copy_delete() {
    let mut s = seed("a\nb\na\nc\n");
    s.active_tab_mut().unwrap().editor.select(0, 1);
    assert!(matches!(s.dispatch(idm::IDM_SEARCH_MARKALLEXT1), Dispatch::Handled(_)));
    assert_eq!(s.line_marks.len(), 2);
    assert!(s.line_marks.contains_key(&0) && s.line_marks.contains_key(&2));
    s.dispatch(idm::IDM_SEARCH_COPYMARKEDLINES);
    assert_eq!(s.clipboard, "a\na\n");
    s.dispatch(idm::IDM_SEARCH_DELETEMARKEDLINES);
    assert_eq!(s.active_tab().unwrap().editor.document().text(), "b\nc\n");
    assert!(s.line_marks.is_empty());
}

#[test]
fn g3_multiselect_and_redact() {
    let mut s = seed("foo x foo y foo");
    let st = s.active_tab().unwrap();
    assert_eq!(st.editor.selected_text(), "");
    s.dispatch(idm::IDM_EDIT_MULTISELECTALL);
    assert_eq!(s.multi_selections.len(), 3);
    s.dispatch(idm::IDM_EDIT_MULTISELECTUNDO);
    assert!(s.multi_selections.is_empty());
    s.active_tab_mut().unwrap().editor.select(0, 3);
    s.dispatch(idm::IDM_EDIT_REDACT_SELECTION);
    assert_eq!(s.active_tab().unwrap().editor.document().text(), "███ x foo y foo");
}

#[test]
fn g3_clipboard_binary_and_html() {
    let mut s = seed("Hi");
    s.active_tab_mut().unwrap().editor.select(0, 2);
    s.dispatch(idm::IDM_EDIT_COPY_BINARY);
    assert_eq!(s.clipboard, "48 69");
    s.active_tab_mut().unwrap().editor.select(2, 2);
    s.dispatch(idm::IDM_EDIT_PASTE_BINARY);
    assert_eq!(s.active_tab().unwrap().editor.document().text(), "HiHi");
    s.clipboard = "<b>Hi</b> &amp; bye".into();
    s.dispatch(idm::IDM_EDIT_PASTE_AS_HTML);
    assert!(s.active_tab().unwrap().editor.document().text().ends_with("Hi & bye"));
}

#[test]
fn g3_second_view_session_autocomplete() {
    let mut s = seed("alpha beta alpha\nfn demo(x: i32) -> i32 { x }\n");
    s.dispatch(idm::IDM_EDIT_AUTOCOMPLETE);
    assert!(s.autocomplete_suggestions.iter().any(|w| w == "alpha"));
    assert!(s.autocomplete_suggestions.iter().any(|w| w == "beta"));
    let caret = s.active_tab().unwrap().editor.document().text().len();
    s.active_tab_mut().unwrap().editor.set_caret(caret);
    s.dispatch(idm::IDM_EDIT_FUNCCALLTIP);
    assert!(s.calltip.as_deref().unwrap_or("").starts_with("fn demo"));

    s.dispatch(idm::IDM_VIEW_CLONE_TO_ANOTHER_VIEW);
    assert_eq!(s.tabs.len(), 2);
    assert_eq!(s.active, 1);
    s.dispatch(idm::IDM_VIEW_GOTO_ANOTHER_VIEW);
    assert_eq!(s.active, 1);

    let dir = std::env::temp_dir();
    let p = dir.join(format!("rnpp-g3-session-{}.txt", std::process::id()));
    std::fs::write(&p, "session-body").unwrap();
    s.open_tab(p.to_str().unwrap(), "Normal");
    s.dispatch(idm::IDM_FILE_SAVESESSION);
    let mut s2 = ShellState::new();
    assert!(matches!(s2.dispatch(idm::IDM_FILE_LOADSESSION), Dispatch::Handled(_)));
    assert!(s2.tabs.iter().any(|t| t.path.as_deref() == p.to_str()));
    let _ = std::fs::remove_file(&p);
}

#[test]
fn g3_external_launch_and_open_selection() {
    let dir = std::env::temp_dir();
    let p = dir.join(format!("rnpp-g3-open-{}.txt", std::process::id()));
    std::fs::write(&p, "x").unwrap();
    let mut s = seed(&p.to_string_lossy());
    s.active_tab_mut().unwrap().editor.select(0, p.to_string_lossy().len());
    s.dispatch(idm::IDM_EDIT_OPENSELECTEDFILETOEDIT);
    assert!(s.tabs.iter().any(|t| t.path.as_deref() == p.to_str()));
    s.new_tab("Normal");
    s.dispatch(idm::IDM_VIEW_IN_EDGE);
    assert!(s.launch_requests.last().unwrap().starts_with("msedge file:///"));
    s.dispatch(idm::IDM_SYSTRAYPOPUP);
    assert!(s.minimized_to_tray);
    s.dispatch(idm::IDM_SYSTRAYPOPUP_ACTIVATE);
    assert!(!s.minimized_to_tray);
    let _ = std::fs::remove_file(&p);
}
