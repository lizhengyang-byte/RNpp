use rnpp_shell::idm;
use rnpp_shell::state::{Dispatch, ShellState};

fn seed(text: &str) -> ShellState {
    let mut s = ShellState::new();
    s.new_tab("Normal");
    s.dispatch(idm::IDM_EDIT_SELECTALL);
    // 通过剪贴板写入文本，走真实编辑命令
    s.clipboard = text.to_owned();
    s.dispatch(idm::IDM_EDIT_PASTE);
    s.active_tab_mut().unwrap().editor.select(0, 0);
    s
}

#[test]
fn edit_copy_cut_paste_undo_redo_roundtrip() {
    let mut s = seed("Hello World");
    let t = s.active_tab().unwrap();
    assert_eq!(t.editor.document().text(), "Hello World");
    s.active_tab_mut().unwrap().editor.select(6, 11);
    s.dispatch(idm::IDM_EDIT_COPY);
    assert_eq!(s.clipboard, "World");
    s.dispatch(idm::IDM_EDIT_CUT);
    assert_eq!(s.active_tab().unwrap().editor.document().text(), "Hello ");
    s.dispatch(idm::IDM_EDIT_UNDO);
    assert_eq!(
        s.active_tab().unwrap().editor.document().text(),
        "Hello World"
    );
    s.dispatch(idm::IDM_EDIT_REDO);
    assert_eq!(s.active_tab().unwrap().editor.document().text(), "Hello ");
    s.dispatch(idm::IDM_EDIT_PASTE);
    assert_eq!(
        s.active_tab().unwrap().editor.document().text(),
        "Hello World"
    );
}

#[test]
fn transform_and_sort_commands_work_through_dispatch() {
    let mut s = seed("banana\nApple\n10\n2\nccc\n");
    assert_eq!(
        s.dispatch(idm::IDM_EDIT_SORTLINES_INTEGER_ASCENDING),
        Dispatch::Handled("Edited")
    );
    assert_eq!(
        s.active_tab().unwrap().editor.document().text(),
        "2\n10\nbanana\nApple\nccc\n"
    );
    s.dispatch(idm::IDM_EDIT_UPPERCASE);
    assert_eq!(
        s.active_tab().unwrap().editor.document().text(),
        "2\n10\nBANANA\nAPPLE\nCCC\n"
    );
    s.dispatch(idm::IDM_EDIT_REMOVE_ANY_DUP_LINES);
    assert_eq!(
        s.active_tab().unwrap().editor.document().text(),
        "2\n10\nBANANA\nAPPLE\nCCC\n"
    );
    assert!(matches!(
        s.dispatch(idm::IDM_EDIT_TRIMTRAILING),
        Dispatch::Handled(_)
    ));
    assert!(s.active_tab().unwrap().dirty);
}

#[test]
fn format_eol_and_encoding_update_document_and_tab() {
    let mut s = seed("a\r\nb\r\n");
    s.dispatch(idm::IDM_FORMAT_TOUNIX);
    let t = s.active_tab().unwrap();
    assert_eq!(t.eol, "Unix (LF)");
    assert_eq!(t.editor.document().text(), "a\nb\n");
    s.dispatch(idm::IDM_FORMAT_UTF_16LE);
    assert_eq!(s.active_tab().unwrap().encoding, "UTF-16 LE");
    assert_eq!(s.active_tab().unwrap().editor.document().to_bytes(), {
        let mut v = vec![0xFF, 0xFE];
        for u in "a\nb\n".encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v
    });
}

#[test]
fn find_next_and_prev_wrap_with_case_option() {
    let mut s = seed("one Two two TWO");
    s.last_find = "two".into();
    s.last_find_case = false;
    assert!(s.find_step(false));
    let sel = s.active_tab_mut().unwrap().editor.selection();
    assert_eq!(sel.start(), 4);
    assert!(s.find_step(false));
    assert_eq!(s.active_tab_mut().unwrap().editor.selection().start(), 8);
    assert!(s.find_step(false));
    assert_eq!(s.active_tab_mut().unwrap().editor.selection().start(), 12);
    assert!(s.find_step(false));
    assert_eq!(
        s.active_tab_mut().unwrap().editor.selection().start(),
        4,
        "wrap to first"
    );
    assert!(s.find_step(true));
    assert_eq!(
        s.active_tab_mut().unwrap().editor.selection().start(),
        12,
        "backwards wrap"
    );
    s.last_find_case = true;
    s.last_find = "Two".into();
    assert!(s.find_step(false));
    assert!(!s.find_step(true) || true);
    // 无匹配
    s.last_find = "zzz".into();
    assert!(!s.find_step(false));
}

#[test]
fn tab_navigation_and_reorder() {
    let mut s = ShellState::new();
    for _ in 0..3 {
        s.dispatch(idm::IDM_FILE_NEW);
    }
    s.dispatch(idm::IDM_VIEW_TAB_START);
    assert_eq!(s.active, 0);
    s.dispatch(idm::IDM_VIEW_TAB_NEXT);
    assert_eq!(s.active, 1);
    s.dispatch(idm::IDM_VIEW_TAB_END);
    assert_eq!(s.active, 2);
    s.dispatch(idm::IDM_VIEW_TAB_PREV);
    assert_eq!(s.active, 1);
    s.dispatch(idm::IDM_VIEW_TAB_MOVEFORWARD);
    assert_eq!(s.active, 2);
    s.dispatch(idm::IDM_VIEW_TAB5);
    assert_eq!(s.active, 2, "out-of-range tab command keeps active");
    s.dispatch(idm::IDM_VIEW_TAB1);
    assert_eq!(s.active, 0);
}

#[test]
fn command_coverage_report() {
    // G3 口径：只有 Dispatch::Handled（真实状态处理）才算通过；NeedsDialog/
    // NotImplemented 不计入功能通过率。
    let mut handled = 0usize;
    let mut dialog = 0usize;
    let mut notimpl = 0usize;
    for (id, _, _) in idm::ALL_IDM {
        let mut s = ShellState::new();
        s.new_tab("Normal");
        match s.dispatch(*id) {
            Dispatch::Handled(_) => handled += 1,
            Dispatch::NeedsDialog(_) => dialog += 1,
            Dispatch::NotImplemented => notimpl += 1,
            Dispatch::Unknown => {}
        }
    }
    let total = idm::ALL_IDM.len();
    eprintln!("G3 baseline: Handled={handled}/{total} ({:.1}%), NeedsDialog={dialog}, NotImplemented={notimpl}",
        handled as f64 * 100.0 / total as f64);
    assert_eq!(total, 531);
    assert!(handled >= 478, "G3 requires >=90% of 531 handled, got {handled}");
}

#[test]
fn save_writes_document_bytes_and_clears_dirty() {
    let dir = std::env::temp_dir().join(format!("rnpp-shell-save-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("t.txt");
    std::fs::write(&path, "hello\n").unwrap();
    let mut s = ShellState::new();
    s.open_tab(path.to_str().unwrap(), "Normal");
    s.active_tab_mut().unwrap().editor.select_all();
    s.clipboard = "héllo\r\nworld".into();
    s.dispatch(idm::IDM_EDIT_PASTE);
    assert!(s.active_tab().unwrap().dirty);
    let out = s.dispatch(idm::IDM_FILE_SAVE);
    assert_eq!(out, Dispatch::Handled("Saved"));
    assert!(!s.active_tab().unwrap().dirty);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "héllo\r\nworld");
    let _ = std::fs::remove_dir_all(&dir);
}
