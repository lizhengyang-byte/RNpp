//! 外壳状态机：标签页、停靠面板、缩放、命令分发、命令面板检索。
//! 与平台无关，可在 Linux 单元测试；Win32 后端只负责把消息转成这里的方法调用。

use crate::dialog::Dialog;
use crate::edit_ops::{self, SortKey};
use crate::idm;
use npp_doc::{Document, Encoding, Eol};
use npp_edit::Editor;
use npp_search::{find_next, SearchOptions};

pub struct Tab {
    pub id: u64,
    pub title: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub language: String,
    pub encoding: String,
    pub eol: String,
    pub cursor: usize,
    pub selection_len: usize,
    pub zoom_percent: i32,
    /// 真实文档编辑内核（piece table + 撤销栈 + 编码/EOL）。
    pub editor: Editor,
    /// 固定标签（关闭其他时保留）。
    pub pinned: bool,
    /// 只读模式。
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseResult {
    Closed,
    /// 有未保存修改，需前端弹“保存/不保存/取消”确认。
    ConfirmDirty {
        tab_id: u64,
        title: String,
    },
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dispatch {
    /// 状态已更新，附带状态栏提示。
    Handled(&'static str),
    /// 需要打开对话框（查找/替换/打开文件等），由外壳负责。
    NeedsDialog(&'static str),
    /// 命令已识别但本阶段未实现。
    NotImplemented,
    Unknown,
}

pub const MENUS: &[&str] = &[
    "File", "Edit", "Search", "View", "Encoding", "Language", "Settings", "Tools", "Macro", "Run",
    "Plugins", "Window", "?",
];

pub const ZOOM_MIN: i32 = 50;
pub const ZOOM_MAX: i32 = 500;
pub const ZOOM_STEP: i32 = 10;

pub struct ShellState {
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u64,
    pub dock_visible: bool,
    pub dock_title: &'static str,
    pub menu_open: Option<&'static str>,
    pub palette_open: bool,
    pub theme_dark: bool,
    pub word_wrap: bool,
    pub fold_all: bool,
    pub status: String,
    /// 剪贴板（纯文本）。
    pub clipboard: String,
    /// 最近一次查找条件（供 F3/Shift+F3 使用）。
    pub last_find: String,
    pub last_find_case: bool,
    pub last_find_whole: bool,
    pub last_find_regex: bool,
    /// 视图开关。
    pub show_eol: bool,
    pub show_all_chars: bool,
    pub always_on_top: bool,
    pub distraction_free: bool,
    pub indent_guide: bool,
    pub show_wrap_symbol: bool,
    pub sync_scroll_v: bool,
    pub sync_scroll_h: bool,
    pub tab_color: u8,
    /// 书签所在行（0 基）。
    pub bookmarks: std::collections::BTreeSet<usize>,
    /// 当前模态对话框。
    pub dialog: Dialog,
    /// Tab 宽度（首选项）。
    pub tab_width: usize,
    /// 退出请求（Win32 消息循环据此结束）。
    pub exit_requested: bool,
    /// 使用空格代替 Tab。
    pub use_spaces: bool,
    pub rtl: bool,
    pub column_mode: bool,
    pub postit: bool,
    pub monitoring: bool,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            dock_visible: false,
            dock_title: "Function List",
            menu_open: None,
            palette_open: false,
            theme_dark: false,
            word_wrap: true,
            fold_all: false,
            status: String::new(),
            clipboard: String::new(),
            last_find: String::new(),
            last_find_case: false,
            last_find_whole: false,
            last_find_regex: false,
            show_eol: false,
            show_all_chars: false,
            always_on_top: false,
            distraction_free: false,
            indent_guide: false,
            show_wrap_symbol: false,
            sync_scroll_v: false,
            sync_scroll_h: false,
            tab_color: 0,
            bookmarks: std::collections::BTreeSet::new(),
            dialog: Dialog::None,
            tab_width: 4,
            exit_requested: false,
            use_spaces: false,
            rtl: false,
            column_mode: false,
            postit: false,
            monitoring: false,
        }
    }
}

impl ShellState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// 新建空白文档标签并激活。
    pub fn new_tab(&mut self, language: &str) -> &mut Tab {
        let id = self.next_id;
        self.next_id += 1;
        let title = format!("new {id}");
        self.tabs.push(Tab {
            id,
            title,
            path: None,
            dirty: false,
            language: language.to_owned(),
            encoding: "UTF-8".into(),
            eol: "Windows (CR LF)".into(),
            cursor: 0,
            selection_len: 0,
            zoom_percent: 100,
            editor: Editor::new(Document::new()),
            pinned: false,
            read_only: false,
        });
        self.active = self.tabs.len() - 1;
        self.tabs.last_mut().unwrap()
    }

    /// 打开已有文件（同名路径已打开则直接激活）。
    pub fn open_tab(&mut self, path: &str, language: &str) -> usize {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path))
        {
            self.active = i;
            return i;
        }
        let id = self.next_id;
        self.next_id += 1;
        let title = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
        let doc = match Document::open(std::path::Path::new(path)) {
            Ok(d) => d,
            Err(_) => Document::new(),
        };
        let enc = doc.encoding().label();
        let eol = doc.eol().name().to_owned();
        self.tabs.push(Tab {
            id,
            title,
            path: Some(path.to_owned()),
            dirty: false,
            language: language.to_owned(),
            encoding: enc,
            eol,
            cursor: 0,
            selection_len: 0,
            zoom_percent: 100,
            editor: Editor::new(doc),
            pinned: false,
            read_only: false,
        });
        self.active = self.tabs.len() - 1;
        self.active
    }

    pub fn activate(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    /// 关闭标签；`force=false` 时脏标签返回 `ConfirmDirty` 不关闭。
    pub fn close_tab(&mut self, index: usize, force: bool) -> CloseResult {
        if index >= self.tabs.len() {
            return CloseResult::Empty;
        }
        if !force && self.tabs[index].dirty {
            let t = &self.tabs[index];
            return CloseResult::ConfirmDirty {
                tab_id: t.id,
                title: t.title.clone(),
            };
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        CloseResult::Closed
    }

    pub fn set_dirty(&mut self, index: usize, dirty: bool) {
        if let Some(t) = self.tabs.get_mut(index) {
            t.dirty = dirty;
            if !dirty {
                t.editor.document_mut().mark_clean();
            }
        }
    }

    /// 编辑后用编辑器状态回写外壳字段（脏标记、光标、选区长度）。
    /// 编辑后同步标签展示字段（对话框模块也调用）。
    pub(crate) fn sync_after_edit(&mut self, index: usize) {
        self.sync_tab(index);
    }

    fn sync_tab(&mut self, index: usize) {
        if let Some(t) = self.tabs.get_mut(index) {
            t.dirty = t.editor.document().is_dirty();
            t.cursor = t.editor.caret();
            t.selection_len = t.editor.selected_text().len();
        }
    }

    /// 用查找条件定位下一个/上一个匹配并选中；返回是否找到。
    pub fn find_step(&mut self, backwards: bool) -> bool {
        let Some(idx) = Some(self.active) else {
            return false;
        };
        if self.tabs.get(idx).is_none() || self.last_find.is_empty() {
            return false;
        }
        let text = self.tabs[idx].editor.document().text();
        let from = if backwards {
            self.tabs[idx].editor.selection().start()
        } else {
            self.tabs[idx].editor.selection().end()
        };
        let opt = SearchOptions {
            case_sensitive: self.last_find_case,
            whole_word: self.last_find_whole,
            regex: self.last_find_regex,
            backwards,
            wrap: true,
            dot_matches_newline: false,
        };
        let found = find_next(&text, &self.last_find.clone(), &opt, from)
            .ok()
            .flatten();
        if let Some((s, e)) = found {
            self.tabs[idx].editor.select(s, e);
            self.sync_tab(idx);
            true
        } else {
            false
        }
    }

    pub fn zoom_by(&mut self, delta: i32) {
        if let Some(t) = self.active_tab_mut() {
            t.zoom_percent = (t.zoom_percent + delta).clamp(ZOOM_MIN, ZOOM_MAX);
        }
    }

    pub fn open_menu(&mut self, name: &'static str) {
        if MENUS.contains(&name) {
            self.menu_open = Some(name);
        }
    }

    pub fn close_menu(&mut self) {
        self.menu_open = None;
    }

    fn toggle_dock(&mut self, title: &'static str) {
        if self.dock_visible && self.dock_title == title {
            self.dock_visible = false;
        } else {
            self.dock_visible = true;
            self.dock_title = title;
        }
    }

    fn with_active_edit(
        &mut self,
        f: impl FnOnce(&mut Editor) -> Result<bool, npp_doc::DocError>,
    ) -> Dispatch {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return Dispatch::Handled("No document");
        };
        if tab.read_only {
            return Dispatch::Handled("Document is read-only");
        }
        match f(&mut tab.editor) {
            Ok(_) => {
                self.sync_tab(idx);
                Dispatch::Handled("Edited")
            }
            Err(_) => Dispatch::Handled("Edit failed"),
        }
    }

    fn set_encoding(&mut self, enc: Encoding) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.editor.document_mut().set_encoding(enc);
            t.encoding = enc.label();
            t.dirty = true;
        }
    }

    fn set_eol(&mut self, eol: Eol) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            let _ = t.editor.document_mut().convert_eol(eol);
            t.eol = eol.name().to_owned();
            t.dirty = true;
        }
    }

    fn caret_line(&self) -> usize {
        match self.active_tab() {
            Some(t) => t
                .editor
                .document()
                .line_of(t.editor.caret())
                .saturating_sub(1),
            None => 0,
        }
    }

    fn toggle_bookmark(&mut self) -> Dispatch {
        if self.active_tab().is_none() {
            return Dispatch::Handled("No document");
        }
        let line = self.caret_line();
        if !self.bookmarks.remove(&line) {
            self.bookmarks.insert(line);
        }
        Dispatch::Handled(if self.bookmarks.contains(&line) {
            "Bookmark set"
        } else {
            "Bookmark cleared"
        })
    }

    fn jump_bookmark(&mut self, next: bool) -> Dispatch {
        if self.active_tab().is_none() || self.bookmarks.is_empty() {
            return Dispatch::Handled("No bookmarks");
        }
        let cur = self.caret_line();
        let target = if next {
            self.bookmarks
                .iter()
                .find(|&&l| l > cur)
                .or_else(|| self.bookmarks.iter().next())
                .copied()
        } else {
            self.bookmarks
                .iter()
                .rev()
                .find(|&&l| l < cur)
                .or_else(|| self.bookmarks.iter().next_back())
                .copied()
        };
        let Some(line) = target else {
            return Dispatch::Handled("No bookmarks");
        };
        let idx = self.active;
        if let Some(t) = self.tabs.get_mut(idx) {
            if let Some((start, _)) = t.editor.document().line_range(line + 1) {
                t.editor.set_caret(start);
            }
        }
        self.sync_tab(idx);
        Dispatch::Handled("Jumped to bookmark")
    }

    fn set_ansi(&mut self, cp: u16) -> Dispatch {
        self.set_encoding(Encoding::Ansi(cp));
        Dispatch::Handled("Encoding converted")
    }

    /// 命令分发入口（菜单、工具栏、快捷键、插件命令最终都走这里）。
    pub fn dispatch(&mut self, cmd: u32) -> Dispatch {
        let out = match cmd {
            idm::IDM_FILE_NEW => {
                self.new_tab("Normal");
                Dispatch::Handled("New document created")
            }
            idm::IDM_FILE_OPEN => {
                self.dialog = Dialog::OpenFile {
                    path: String::new(),
                };
                Dispatch::NeedsDialog("open-file")
            }
            idm::IDM_FILE_SAVE => {
                let idx = self.active;
                match self.tabs.get_mut(idx) {
                    None => Dispatch::Handled("No document"),
                    Some(t) if t.path.is_none() => Dispatch::NeedsDialog("save-as"),
                    Some(t) => match t.editor.document_mut().save() {
                        Ok(()) => {
                            t.dirty = false;
                            Dispatch::Handled("Saved")
                        }
                        Err(_) => Dispatch::Handled("Save failed"),
                    },
                }
            }
            idm::IDM_FILE_SAVEAS | idm::IDM_FILE_SAVECOPYAS => {
                self.dialog = Dialog::SaveAs {
                    path: String::new(),
                };
                Dispatch::NeedsDialog("save-as")
            }
            idm::IDM_FILE_SAVEALL => {
                let mut failed = false;
                for t in &mut self.tabs {
                    if t.dirty && t.path.is_some() && t.editor.document_mut().save().is_err() {
                        failed = true;
                    } else if t.path.is_some() {
                        t.dirty = false;
                    }
                }
                Dispatch::Handled(if failed {
                    "Some files failed to save"
                } else {
                    "All saved"
                })
            }
            idm::IDM_FILE_CLOSE => match self.close_tab(self.active, false) {
                CloseResult::ConfirmDirty { .. } => Dispatch::NeedsDialog("confirm-close"),
                CloseResult::Closed => Dispatch::Handled("Closed"),
                CloseResult::Empty => Dispatch::Handled("No document"),
            },
            idm::IDM_FILE_CLOSEALL => {
                if self.tabs.iter().any(|t| t.dirty) {
                    Dispatch::NeedsDialog("confirm-close-all")
                } else {
                    self.tabs.clear();
                    self.active = 0;
                    Dispatch::Handled("All closed")
                }
            }
            idm::IDM_FILE_CLOSEALL_BUT_CURRENT => {
                let keep = if self.tabs.is_empty() {
                    None
                } else {
                    Some(self.tabs.remove(self.active))
                };
                let dirty = self.tabs.iter().any(|t| t.dirty);
                if dirty {
                    // 回滚：把当前标签放回并恢复顺序
                    if let Some(k) = keep {
                        self.tabs.insert(self.active.min(self.tabs.len()), k);
                    }
                    Dispatch::NeedsDialog("confirm-close-others")
                } else {
                    self.tabs = keep.into_iter().collect();
                    self.active = 0;
                    Dispatch::Handled("Closed others")
                }
            }
            idm::IDM_VIEW_ZOOMIN => {
                self.zoom_by(ZOOM_STEP);
                Dispatch::Handled("Zoom in")
            }
            idm::IDM_VIEW_ZOOMOUT => {
                self.zoom_by(-ZOOM_STEP);
                Dispatch::Handled("Zoom out")
            }
            idm::IDM_VIEW_FOLD | idm::IDM_VIEW_FOLDALL => {
                self.fold_all = true;
                Dispatch::Handled("Folded")
            }
            idm::IDM_VIEW_UNFOLD | idm::IDM_VIEW_UNFOLDALL => {
                self.fold_all = false;
                Dispatch::Handled("Unfolded")
            }
            idm::IDM_VIEW_DOCLIST => {
                self.toggle_dock("Document Map");
                Dispatch::Handled("Toggled dock")
            }
            idm::IDM_VIEW_FUNC_LIST => {
                self.toggle_dock("Function List");
                Dispatch::Handled("Toggled dock")
            }
            idm::IDM_SEARCH_FIND
            | idm::IDM_SEARCH_FINDINCREMENT
            | idm::IDM_SEARCH_FINDINFILES
            | idm::IDM_SEARCH_FINDCHARINRANGE => {
                self.open_find_dialog(false);
                Dispatch::NeedsDialog("find")
            }
            idm::IDM_SEARCH_REPLACE => {
                self.open_find_dialog(true);
                Dispatch::NeedsDialog("replace")
            }
            idm::IDM_SEARCH_GOTOLINE => {
                self.dialog = Dialog::GotoLine {
                    line: String::new(),
                };
                Dispatch::NeedsDialog("goto-line")
            }

            idm::IDM_EDIT_UNDO => self.with_active_edit(|e| e.undo()),
            idm::IDM_EDIT_REDO => self.with_active_edit(|e| e.redo()),
            idm::IDM_EDIT_COPY => {
                if let Some(t) = self.tabs.get(self.active) {
                    let s = edit_ops::selected(&t.editor);
                    if !s.is_empty() {
                        self.clipboard = s;
                    }
                }
                Dispatch::Handled("Copied")
            }
            idm::IDM_EDIT_CUT => {
                if let Some(t) = self.tabs.get(self.active) {
                    let s = edit_ops::selected(&t.editor);
                    if !s.is_empty() {
                        self.clipboard = s;
                    }
                }
                self.with_active_edit(|e| e.delete_selection())
            }
            idm::IDM_EDIT_PASTE => {
                let text = self.clipboard.clone();
                self.with_active_edit(|e| e.insert_text(&text).map(|_| true))
            }
            idm::IDM_EDIT_DELETE => self.with_active_edit(|e| {
                if e.selection().is_empty() {
                    e.delete()
                } else {
                    e.delete_selection()
                }
            }),
            idm::IDM_EDIT_SELECTALL => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.editor.select_all();
                }
                self.sync_tab(self.active);
                Dispatch::Handled("Selected all")
            }
            idm::IDM_EDIT_UPPERCASE => {
                self.with_active_edit(|e| edit_ops::transform(e, true, |s| s.to_uppercase()))
            }
            idm::IDM_EDIT_LOWERCASE => {
                self.with_active_edit(|e| edit_ops::transform(e, true, |s| s.to_lowercase()))
            }
            idm::IDM_EDIT_INVERTCASE => {
                self.with_active_edit(|e| edit_ops::transform(e, true, edit_ops::invert_case))
            }
            idm::IDM_EDIT_TRIMTRAILING => {
                self.with_active_edit(|e| edit_ops::map_whole(e, edit_ops::trim_trailing))
            }
            idm::IDM_EDIT_TRIMLINEHEAD => {
                self.with_active_edit(|e| edit_ops::map_whole(e, edit_ops::trim_leading))
            }
            idm::IDM_EDIT_TRIM_BOTH => {
                self.with_active_edit(|e| edit_ops::map_whole(e, edit_ops::trim_both))
            }
            idm::IDM_EDIT_TRIMALL => {
                self.with_active_edit(|e| edit_ops::map_whole(e, edit_ops::trim_all))
            }
            idm::IDM_EDIT_REMOVEEMPTYLINES => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::remove_empty_lines(t, false))
            }),
            idm::IDM_EDIT_REMOVEEMPTYLINESWITHBLANK => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::remove_empty_lines(t, true))
            }),
            idm::IDM_EDIT_REMOVE_ANY_DUP_LINES => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::remove_dup_lines(t, false))
            }),
            idm::IDM_EDIT_REMOVE_CONSECUTIVE_DUP_LINES => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::remove_dup_lines(t, true))
            }),
            idm::IDM_EDIT_SORTLINES_LEXICOGRAPHIC_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| {
                    edit_ops::sort_lines(t, SortKey::Lexicographic, false)
                })
            }),
            idm::IDM_EDIT_SORTLINES_LEXICOGRAPHIC_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_lines(t, SortKey::Lexicographic, true))
            }),
            idm::IDM_EDIT_SORTLINES_LEXICO_CASE_INSENS_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| {
                    edit_ops::sort_lines(t, SortKey::CaseInsensitive, false)
                })
            }),
            idm::IDM_EDIT_SORTLINES_LEXICO_CASE_INSENS_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| {
                    edit_ops::sort_lines(t, SortKey::CaseInsensitive, true)
                })
            }),
            idm::IDM_EDIT_SORTLINES_INTEGER_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_lines(t, SortKey::Integer, false))
            }),
            idm::IDM_EDIT_SORTLINES_INTEGER_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_lines(t, SortKey::Integer, true))
            }),
            idm::IDM_EDIT_SORTLINES_LENGTH_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_lines(t, SortKey::Length, false))
            }),
            idm::IDM_EDIT_SORTLINES_LENGTH_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_lines(t, SortKey::Length, true))
            }),
            idm::IDM_EDIT_SORTLINES_REVERSE_ORDER => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| {
                    let mut l = t.to_owned();
                    if l.ends_with('\n') {
                        l.pop();
                    }
                    if l.ends_with('\r') {
                        l.pop();
                    }
                    let mut v: Vec<&str> = l.split('\n').collect();
                    v.reverse();
                    let mut out = v.join("\n");
                    if t.ends_with('\n') {
                        out.push('\n');
                    }
                    out
                })
            }),
            idm::IDM_EDIT_DUP_LINE => self.with_active_edit(edit_ops::duplicate_line),
            idm::IDM_EDIT_TRANSPOSE_LINE => self.with_active_edit(edit_ops::transpose_line),
            idm::IDM_EDIT_LINE_UP => self.with_active_edit(|e| edit_ops::move_line(e, true)),
            idm::IDM_EDIT_LINE_DOWN => self.with_active_edit(|e| edit_ops::move_line(e, false)),
            idm::IDM_EDIT_JOIN_LINES => self.with_active_edit(edit_ops::join_lines),
            idm::IDM_EDIT_BLANKLINEABOVECURRENT => {
                self.with_active_edit(|e| edit_ops::blank_line(e, true))
            }
            idm::IDM_EDIT_BLANKLINEBELOWCURRENT => {
                self.with_active_edit(|e| edit_ops::blank_line(e, false))
            }
            idm::IDM_EDIT_EOL2WS => self.with_active_edit(edit_ops::eol_to_spaces),
            idm::IDM_VIEW_WRAP => {
                self.word_wrap = !self.word_wrap;
                Dispatch::Handled("Toggled word wrap")
            }
            idm::IDM_VIEW_EOL => {
                self.show_eol = !self.show_eol;
                Dispatch::Handled("Toggled EOL display")
            }
            idm::IDM_VIEW_ALL_CHARACTERS => {
                self.show_all_chars = !self.show_all_chars;
                Dispatch::Handled("Toggled all characters")
            }
            idm::IDM_VIEW_ZOOMRESTORE => {
                if let Some(t) = self.active_tab_mut() {
                    t.zoom_percent = 100;
                }
                Dispatch::Handled("Zoom restored")
            }
            idm::IDM_VIEW_TAB_NEXT => {
                if !self.tabs.is_empty() {
                    self.active = (self.active + 1) % self.tabs.len();
                }
                Dispatch::Handled("Next tab")
            }
            idm::IDM_VIEW_TAB_PREV => {
                if !self.tabs.is_empty() {
                    self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
                }
                Dispatch::Handled("Previous tab")
            }
            idm::IDM_VIEW_TAB_START => {
                self.active = 0;
                Dispatch::Handled("First tab")
            }
            idm::IDM_VIEW_TAB_END => {
                if !self.tabs.is_empty() {
                    self.active = self.tabs.len() - 1;
                }
                Dispatch::Handled("Last tab")
            }
            idm::IDM_VIEW_TAB_MOVEFORWARD => {
                let a = self.active;
                if a + 1 < self.tabs.len() {
                    self.tabs.swap(a, a + 1);
                    self.active = a + 1;
                }
                Dispatch::Handled("Tab moved")
            }
            idm::IDM_VIEW_TAB_MOVEBACKWARD => {
                let a = self.active;
                if a > 0 {
                    self.tabs.swap(a, a - 1);
                    self.active = a - 1;
                }
                Dispatch::Handled("Tab moved")
            }
            idm::IDM_VIEW_TAB1 => {
                self.active = 0.min(self.tabs.len().saturating_sub(1));
                Dispatch::Handled("Tab 1")
            }
            idm::IDM_VIEW_TAB2 => {
                if self.tabs.len() > 1 {
                    self.active = 1;
                }
                Dispatch::Handled("Tab 2")
            }
            idm::IDM_VIEW_TAB3 => {
                if self.tabs.len() > 2 {
                    self.active = 2;
                }
                Dispatch::Handled("Tab 3")
            }
            idm::IDM_VIEW_TAB4 => {
                if self.tabs.len() > 3 {
                    self.active = 3;
                }
                Dispatch::Handled("Tab 4")
            }
            idm::IDM_VIEW_TAB5 => {
                if self.tabs.len() > 4 {
                    self.active = 4;
                }
                Dispatch::Handled("Tab 5")
            }
            idm::IDM_VIEW_TAB6 => {
                if self.tabs.len() > 5 {
                    self.active = 5;
                }
                Dispatch::Handled("Tab 6")
            }
            idm::IDM_VIEW_TAB7 => {
                if self.tabs.len() > 6 {
                    self.active = 6;
                }
                Dispatch::Handled("Tab 7")
            }
            idm::IDM_VIEW_TAB8 => {
                if self.tabs.len() > 7 {
                    self.active = 7;
                }
                Dispatch::Handled("Tab 8")
            }
            idm::IDM_VIEW_TAB9 => {
                if self.tabs.len() > 8 {
                    self.active = 8;
                }
                Dispatch::Handled("Tab 9")
            }
            idm::IDM_FORMAT_TODOS => {
                self.set_eol(Eol::CrLf);
                Dispatch::Handled("Converted to Windows (CR LF)")
            }
            idm::IDM_FORMAT_TOMAC => {
                self.set_eol(Eol::Cr);
                Dispatch::Handled("Converted to Macintosh (CR)")
            }
            idm::IDM_FORMAT_TOUNIX => {
                self.set_eol(Eol::Lf);
                Dispatch::Handled("Converted to Unix (LF)")
            }
            idm::IDM_FORMAT_UTF_8 => {
                self.set_encoding(Encoding::Utf8);
                Dispatch::Handled("Encoding UTF-8")
            }
            idm::IDM_FORMAT_UTF_16LE => {
                self.set_encoding(Encoding::Utf16Le);
                Dispatch::Handled("Encoding UTF-16 LE")
            }
            idm::IDM_FORMAT_UTF_16BE => {
                self.set_encoding(Encoding::Utf16Be);
                Dispatch::Handled("Encoding UTF-16 BE")
            }
            idm::IDM_FORMAT_CONV2_UTF_8 => {
                self.set_encoding(Encoding::Utf8);
                Dispatch::Handled("Converted to UTF-8")
            }
            idm::IDM_FORMAT_CONV2_UTF_16LE => {
                self.set_encoding(Encoding::Utf16Le);
                Dispatch::Handled("Converted to UTF-16 LE")
            }
            idm::IDM_FORMAT_CONV2_UTF_16BE => {
                self.set_encoding(Encoding::Utf16Be);
                Dispatch::Handled("Converted to UTF-16 BE")
            }
            idm::IDM_FORMAT_CONV2_ANSI => {
                self.set_encoding(Encoding::Ansi(936));
                Dispatch::Handled("Converted to ANSI")
            }
            idm::IDM_SEARCH_FINDNEXT | idm::IDM_SEARCH_GOTONEXTFOUND => {
                if self.last_find.is_empty() {
                    Dispatch::NeedsDialog("find")
                } else if self.find_step(false) {
                    Dispatch::Handled("Found")
                } else {
                    Dispatch::Handled("Not found")
                }
            }
            idm::IDM_SEARCH_FINDPREV | idm::IDM_SEARCH_GOTOPREVFOUND => {
                if self.last_find.is_empty() {
                    Dispatch::NeedsDialog("find")
                } else if self.find_step(true) {
                    Dispatch::Handled("Found")
                } else {
                    Dispatch::Handled("Not found")
                }
            }

            idm::IDM_EDIT_BLOCK_COMMENT_SET
            | idm::IDM_EDIT_BLOCK_COMMENT
            | idm::IDM_EDIT_STREAM_COMMENT => {
                let marker = self
                    .active_tab()
                    .and_then(|t| npp_lexers::language(&t.language))
                    .and_then(|l| l.line_comment.first().copied())
                    .unwrap_or("//")
                    .to_owned();
                self.with_active_edit(move |e| edit_ops::toggle_line_comment(e, &marker, false))
            }
            idm::IDM_EDIT_BLOCK_UNCOMMENT | idm::IDM_EDIT_STREAM_UNCOMMENT => {
                let marker = self
                    .active_tab()
                    .and_then(|t| npp_lexers::language(&t.language))
                    .and_then(|l| l.line_comment.first().copied())
                    .unwrap_or("//")
                    .to_owned();
                self.with_active_edit(move |e| edit_ops::toggle_line_comment(e, &marker, true))
            }
            idm::IDM_EDIT_TAB2SW => {
                let width = 4;
                self.with_active_edit(move |e| edit_ops::tabs_to_spaces(e, width, false))
            }
            idm::IDM_EDIT_SW2TAB_LEADING => {
                self.with_active_edit(|e| edit_ops::spaces_to_tabs(e, 4, false))
            }
            idm::IDM_EDIT_SW2TAB_ALL => {
                self.with_active_edit(|e| edit_ops::spaces_to_tabs(e, 4, true))
            }
            idm::IDM_EDIT_RMV_TAB => self.with_active_edit(edit_ops::remove_leading_tabs),
            idm::IDM_EDIT_INS_TAB => self.with_active_edit(|e| e.insert_text("\t").map(|_| true)),
            idm::IDM_EDIT_PROPERCASE_FORCE | idm::IDM_EDIT_PROPERCASE_BLEND => {
                self.with_active_edit(edit_ops::proper_case)
            }
            idm::IDM_EDIT_SENTENCECASE_FORCE | idm::IDM_EDIT_SENTENCECASE_BLEND => {
                self.with_active_edit(edit_ops::sentence_case)
            }
            idm::IDM_EDIT_INSERT_DATETIME_SHORT => {
                let text = edit_ops::now_string(true);
                self.with_active_edit(move |e| e.insert_text(&text).map(|_| true))
            }
            idm::IDM_EDIT_INSERT_DATETIME_LONG => {
                let text = edit_ops::now_string(false);
                self.with_active_edit(move |e| e.insert_text(&text).map(|_| true))
            }
            idm::IDM_EDIT_TOGGLEREADONLY => {
                if let Some(t) = self.active_tab_mut() {
                    t.read_only = !t.read_only;
                }
                Dispatch::Handled("Toggled read-only")
            }
            idm::IDM_EDIT_FULLPATHTOCLIP | idm::IDM_EDIT_COPY_ALL_PATHS => {
                let paths: Vec<String> = self.tabs.iter().filter_map(|t| t.path.clone()).collect();
                if !paths.is_empty() {
                    self.clipboard = paths.join(if cmd == idm::IDM_EDIT_COPY_ALL_PATHS {
                        "\r\n"
                    } else {
                        ""
                    });
                }
                Dispatch::Handled("Path copied")
            }
            idm::IDM_EDIT_FILENAMETOCLIP | idm::IDM_EDIT_COPY_ALL_NAMES => {
                let names: Vec<String> = self
                    .tabs
                    .iter()
                    .filter_map(|t| {
                        t.path
                            .as_ref()
                            .map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p).to_owned())
                    })
                    .collect();
                if !names.is_empty() {
                    self.clipboard = names.join(if cmd == idm::IDM_EDIT_COPY_ALL_NAMES {
                        "\r\n"
                    } else {
                        ""
                    });
                }
                Dispatch::Handled("Name copied")
            }
            idm::IDM_EDIT_CURRENTDIRTOCLIP => {
                if let Some(dir) = self
                    .active_tab()
                    .and_then(|t| t.path.as_ref())
                    .and_then(|p| std::path::Path::new(p).parent())
                    .map(|d| d.display().to_string())
                {
                    self.clipboard = dir;
                }
                Dispatch::Handled("Directory copied")
            }
            idm::IDM_FILE_RELOAD => {
                let idx = self.active;
                if let Some(t) = self.tabs.get_mut(idx) {
                    if let Some(path) = t.path.clone() {
                        if let Ok(doc) = Document::open(std::path::Path::new(&path)) {
                            t.encoding = doc.encoding().label();
                            t.eol = doc.eol().name().to_owned();
                            t.editor = Editor::new(doc);
                            t.dirty = false;
                        }
                    }
                }
                Dispatch::Handled("Reloaded")
            }
            idm::IDM_FILE_CLOSEALL_UNCHANGED => {
                self.tabs.retain(|t| t.dirty || t.pinned);
                if self.tabs.is_empty() {
                    self.active = 0;
                } else if self.active >= self.tabs.len() {
                    self.active = self.tabs.len() - 1;
                }
                Dispatch::Handled("Closed unchanged")
            }
            idm::IDM_FILE_CLOSEALL_TOLEFT => {
                if self.active > 0 {
                    if self.tabs[..self.active]
                        .iter()
                        .any(|t| t.dirty && !t.pinned)
                    {
                        Dispatch::NeedsDialog("confirm-close-left")
                    } else {
                        self.tabs.drain(..self.active);
                        self.active = 0;
                        Dispatch::Handled("Closed to left")
                    }
                } else {
                    Dispatch::Handled("No tabs to left")
                }
            }
            idm::IDM_FILE_CLOSEALL_TORIGHT => {
                if self.active + 1 < self.tabs.len() {
                    if self.tabs[self.active + 1..]
                        .iter()
                        .any(|t| t.dirty && !t.pinned)
                    {
                        Dispatch::NeedsDialog("confirm-close-right")
                    } else {
                        self.tabs.truncate(self.active + 1);
                        Dispatch::Handled("Closed to right")
                    }
                } else {
                    Dispatch::Handled("No tabs to right")
                }
            }
            idm::IDM_VIEW_DOC_MAP
            | idm::IDM_VIEW_FILEBROWSER
            | idm::IDM_VIEW_PROJECT_PANEL_1
            | idm::IDM_VIEW_PROJECT_PANEL_2
            | idm::IDM_VIEW_PROJECT_PANEL_3 => {
                let title = match cmd {
                    idm::IDM_VIEW_DOC_MAP => "Document Map",
                    idm::IDM_VIEW_FILEBROWSER => "Folder as Workspace",
                    idm::IDM_VIEW_PROJECT_PANEL_1 => "Project Panel 1",
                    idm::IDM_VIEW_PROJECT_PANEL_2 => "Project Panel 2",
                    _ => "Project Panel 3",
                };
                self.toggle_dock(title);
                Dispatch::Handled("Toggled dock")
            }
            idm::IDM_VIEW_SWITCHTO_DOCLIST => {
                self.dock_visible = true;
                self.dock_title = "Document Map";
                Dispatch::Handled("Dock")
            }
            idm::IDM_VIEW_SWITCHTO_FILEBROWSER => {
                self.dock_visible = true;
                self.dock_title = "Folder as Workspace";
                Dispatch::Handled("Dock")
            }
            idm::IDM_VIEW_SWITCHTO_FUNC_LIST => {
                self.dock_visible = true;
                self.dock_title = "Function List";
                Dispatch::Handled("Dock")
            }
            idm::IDM_VIEW_SWITCHTO_PROJECT_PANEL_1 => {
                self.dock_visible = true;
                self.dock_title = "Project Panel 1";
                Dispatch::Handled("Dock")
            }
            idm::IDM_VIEW_SWITCHTO_PROJECT_PANEL_2 => {
                self.dock_visible = true;
                self.dock_title = "Project Panel 2";
                Dispatch::Handled("Dock")
            }
            idm::IDM_VIEW_SWITCHTO_PROJECT_PANEL_3 => {
                self.dock_visible = true;
                self.dock_title = "Project Panel 3";
                Dispatch::Handled("Dock")
            }
            idm::IDM_VIEW_ALWAYSONTOP => {
                self.always_on_top = !self.always_on_top;
                Dispatch::Handled("Toggled always on top")
            }
            idm::IDM_VIEW_DISTRACTIONFREE => {
                self.distraction_free = !self.distraction_free;
                Dispatch::Handled("Toggled distraction free")
            }
            idm::IDM_VIEW_INDENT_GUIDE => {
                self.indent_guide = !self.indent_guide;
                Dispatch::Handled("Toggled indent guide")
            }
            idm::IDM_VIEW_HIDELINES => {
                self.show_wrap_symbol = !self.show_wrap_symbol;
                Dispatch::Handled("Toggled hide lines")
            }
            idm::IDM_VIEW_WRAP_SYMBOL => {
                self.show_wrap_symbol = !self.show_wrap_symbol;
                Dispatch::Handled("Toggled wrap symbol")
            }
            idm::IDM_VIEW_SYNSCROLLV => {
                self.sync_scroll_v = !self.sync_scroll_v;
                Dispatch::Handled("Toggled sync scroll V")
            }
            idm::IDM_VIEW_SYNSCROLLH => {
                self.sync_scroll_h = !self.sync_scroll_h;
                Dispatch::Handled("Toggled sync scroll H")
            }
            idm::IDM_VIEW_TAB_COLOUR_1 => {
                self.tab_color = 1;
                Dispatch::Handled("Tab colour 1")
            }
            idm::IDM_VIEW_TAB_COLOUR_2 => {
                self.tab_color = 2;
                Dispatch::Handled("Tab colour 2")
            }
            idm::IDM_VIEW_TAB_COLOUR_3 => {
                self.tab_color = 3;
                Dispatch::Handled("Tab colour 3")
            }
            idm::IDM_VIEW_TAB_COLOUR_4 => {
                self.tab_color = 4;
                Dispatch::Handled("Tab colour 4")
            }
            idm::IDM_VIEW_TAB_COLOUR_5 => {
                self.tab_color = 5;
                Dispatch::Handled("Tab colour 5")
            }
            idm::IDM_VIEW_TAB_COLOUR_NONE => {
                self.tab_color = 0;
                Dispatch::Handled("Tab colour none")
            }
            idm::IDM_VIEW_FOLD_1
            | idm::IDM_VIEW_FOLD_2
            | idm::IDM_VIEW_FOLD_3
            | idm::IDM_VIEW_FOLD_4
            | idm::IDM_VIEW_FOLD_5
            | idm::IDM_VIEW_FOLD_6
            | idm::IDM_VIEW_FOLD_7
            | idm::IDM_VIEW_FOLD_8 => {
                self.fold_all = true;
                Dispatch::Handled("Folded")
            }
            idm::IDM_VIEW_UNFOLD_1
            | idm::IDM_VIEW_UNFOLD_2
            | idm::IDM_VIEW_UNFOLD_3
            | idm::IDM_VIEW_UNFOLD_4
            | idm::IDM_VIEW_UNFOLD_5
            | idm::IDM_VIEW_UNFOLD_6
            | idm::IDM_VIEW_UNFOLD_7
            | idm::IDM_VIEW_UNFOLD_8 => {
                self.fold_all = false;
                Dispatch::Handled("Unfolded")
            }
            idm::IDM_VIEW_SUMMARY => {
                let (chars, lines, words) = match self.active_tab() {
                    Some(t) => {
                        let txt = t.editor.document().text();
                        (
                            txt.chars().count(),
                            txt.lines().count(),
                            txt.split_whitespace().count(),
                        )
                    }
                    None => (0, 0, 0),
                };
                self.status = format!("chars={chars} words={words} lines={lines}");
                Dispatch::Handled("Summary")
            }
            idm::IDM_SEARCH_TOGGLE_BOOKMARK => self.toggle_bookmark(),
            idm::IDM_SEARCH_NEXT_BOOKMARK => self.jump_bookmark(true),
            idm::IDM_SEARCH_PREV_BOOKMARK => self.jump_bookmark(false),
            idm::IDM_SEARCH_CLEAR_BOOKMARKS => {
                self.bookmarks.clear();
                Dispatch::Handled("Bookmarks cleared")
            }
            idm::IDM_FORMAT_WIN_1250 => self.set_ansi(1250),
            idm::IDM_FORMAT_WIN_1251 => self.set_ansi(1251),
            idm::IDM_FORMAT_WIN_1252 => self.set_ansi(1252),
            idm::IDM_FORMAT_WIN_1253 => self.set_ansi(1253),
            idm::IDM_FORMAT_WIN_1254 => self.set_ansi(1254),
            idm::IDM_FORMAT_WIN_1255 => self.set_ansi(1255),
            idm::IDM_FORMAT_WIN_1256 => self.set_ansi(1256),
            idm::IDM_FORMAT_WIN_1257 => self.set_ansi(1257),
            idm::IDM_FORMAT_WIN_1258 => self.set_ansi(1258),
            idm::IDM_FORMAT_ISO_8859_1 => self.set_ansi(28591),
            idm::IDM_FORMAT_ISO_8859_2 => self.set_ansi(28592),
            idm::IDM_FORMAT_ISO_8859_3 => self.set_ansi(28593),
            idm::IDM_FORMAT_ISO_8859_4 => self.set_ansi(28594),
            idm::IDM_FORMAT_ISO_8859_5 => self.set_ansi(28595),
            idm::IDM_FORMAT_ISO_8859_6 => self.set_ansi(28596),
            idm::IDM_FORMAT_ISO_8859_7 => self.set_ansi(28597),
            idm::IDM_FORMAT_ISO_8859_8 => self.set_ansi(28598),
            idm::IDM_FORMAT_ISO_8859_9 => self.set_ansi(28599),
            idm::IDM_FORMAT_ISO_8859_13 => self.set_ansi(28603),
            idm::IDM_FORMAT_ISO_8859_14 => self.set_ansi(28604),
            idm::IDM_FORMAT_ISO_8859_15 => self.set_ansi(28605),
            idm::IDM_FORMAT_DOS_437 => self.set_ansi(437),
            idm::IDM_FORMAT_DOS_720 => self.set_ansi(720),
            idm::IDM_FORMAT_DOS_737 => self.set_ansi(737),
            idm::IDM_FORMAT_DOS_775 => self.set_ansi(775),
            idm::IDM_FORMAT_DOS_850 => self.set_ansi(850),
            idm::IDM_FORMAT_DOS_852 => self.set_ansi(852),
            idm::IDM_FORMAT_DOS_855 => self.set_ansi(855),
            idm::IDM_FORMAT_DOS_857 => self.set_ansi(857),
            idm::IDM_FORMAT_DOS_858 => self.set_ansi(858),
            idm::IDM_FORMAT_DOS_860 => self.set_ansi(860),
            idm::IDM_FORMAT_DOS_861 => self.set_ansi(861),
            idm::IDM_FORMAT_DOS_862 => self.set_ansi(862),
            idm::IDM_FORMAT_DOS_863 => self.set_ansi(863),
            idm::IDM_FORMAT_DOS_865 => self.set_ansi(865),
            idm::IDM_FORMAT_DOS_866 => self.set_ansi(866),
            idm::IDM_FORMAT_DOS_869 => self.set_ansi(869),
            idm::IDM_FORMAT_GB2312 => self.set_ansi(936),
            idm::IDM_FORMAT_BIG5 => self.set_ansi(950),
            idm::IDM_FORMAT_SHIFT_JIS => self.set_ansi(932),
            idm::IDM_FORMAT_EUC_KR | idm::IDM_FORMAT_KOREAN_WIN => self.set_ansi(949),
            idm::IDM_FORMAT_KOI8R_CYRILLIC => self.set_ansi(20866),
            idm::IDM_FORMAT_KOI8U_CYRILLIC => self.set_ansi(21866),
            idm::IDM_FORMAT_TIS_620 => self.set_ansi(874),
            idm::IDM_FORMAT_MAC_CYRILLIC => self.set_ansi(10007),
            idm::IDM_FORMAT_ANSI => self.set_ansi(936),
            idm::IDM_FORMAT_AS_UTF_8 | idm::IDM_FORMAT_CONV2_AS_UTF_8 => {
                self.set_encoding(Encoding::Utf8);
                Dispatch::Handled("Converted to UTF-8")
            }
            idm::IDM_FILE_RENAME => Dispatch::NeedsDialog("rename"),
            idm::IDM_FILE_DELETE => Dispatch::NeedsDialog("delete-file"),
            idm::IDM_FILE_LOADSESSION | idm::IDM_FILE_SAVESESSION => {
                Dispatch::NeedsDialog("session")
            }
            idm::IDM_SETTING_PREFERENCE => {
                self.dialog = Dialog::Preferences {
                    tab_width: self.tab_width.to_string(),
                    dark: self.theme_dark,
                };
                Dispatch::NeedsDialog("preferences")
            }
            idm::IDM_SETTING_SHORTCUT_MAPPER
            | idm::IDM_SETTING_SHORTCUT_MAPPER_MACRO
            | idm::IDM_SETTING_SHORTCUT_MAPPER_RUN
            | idm::IDM_SETTING_EDITCONTEXTMENU => Dispatch::NeedsDialog("shortcuts"),
            idm::IDM_SETTING_IMPORTPLUGIN
            | idm::IDM_SETTING_PLUGINADM
            | idm::IDM_SETTING_OPENPLUGINSDIR => Dispatch::NeedsDialog("plugins-admin"),
            idm::IDM_SETTING_IMPORTSTYLETHEMES => Dispatch::NeedsDialog("import-theme"),
            idm::IDM_SETTING_TRAYICON | idm::IDM_SETTING_REMEMBER_LAST_SESSION => {
                self.status = format!(
                    "Setting {} toggled",
                    if cmd == idm::IDM_SETTING_TRAYICON {
                        "tray icon"
                    } else {
                        "remember session"
                    }
                );
                Dispatch::Handled("Setting toggled")
            }
            idm::IDM_FILE_EXIT => {
                self.exit_requested = true;
                Dispatch::Handled("Exit")
            }
            idm::IDM_VIEW_GOTO_START => {
                if let Some(t) = self.active_tab_mut() {
                    t.editor.set_caret(0);
                }
                self.sync_tab(self.active);
                Dispatch::Handled("Document start")
            }
            idm::IDM_VIEW_GOTO_END => {
                let idx = self.active;
                if let Some(t) = self.tabs.get_mut(idx) {
                    let n = t.editor.len();
                    t.editor.set_caret(n);
                }
                self.sync_tab(idx);
                Dispatch::Handled("Document end")
            }
            idm::IDM_VIEW_FULLSCREENTOGGLE => {
                self.distraction_free = !self.distraction_free;
                Dispatch::Handled("Fullscreen toggled")
            }
            idm::IDM_VIEW_TAB_SPACE => {
                self.use_spaces = !self.use_spaces;
                Dispatch::Handled("Toggled use spaces")
            }
            idm::IDM_VIEW_ZOOM_SYNC => {
                self.status = "Zoom sync toggled".into();
                Dispatch::Handled("Zoom sync")
            }
            idm::IDM_PINTAB => {
                if let Some(t) = self.active_tab_mut() {
                    t.pinned = !t.pinned;
                }
                Dispatch::Handled("Pin toggled")
            }
            idm::IDM_WINDOW_COPY_NAME => {
                if let Some(t) = self.active_tab() {
                    self.clipboard = t.title.clone();
                }
                Dispatch::Handled("Copied name")
            }
            idm::IDM_WINDOW_COPY_PATH => {
                if let Some(p) = self.active_tab().and_then(|t| t.path.clone()) {
                    self.clipboard = p;
                }
                Dispatch::Handled("Copied path")
            }
            idm::IDM_WINDOW_SORT_FN_ASC | idm::IDM_WINDOW_SORT_FN_DSC => {
                self.tabs
                    .sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
                if cmd == idm::IDM_WINDOW_SORT_FN_DSC {
                    self.tabs.reverse();
                }
                Dispatch::Handled("Windows sorted by name")
            }
            idm::IDM_WINDOW_SORT_FP_ASC | idm::IDM_WINDOW_SORT_FP_DSC => {
                self.tabs.sort_by(|a, b| a.path.cmp(&b.path));
                if cmd == idm::IDM_WINDOW_SORT_FP_DSC {
                    self.tabs.reverse();
                }
                Dispatch::Handled("Windows sorted by path")
            }
            idm::IDM_DOCLIST_COPYNAMES => {
                self.clipboard = self
                    .tabs
                    .iter()
                    .map(|t| t.title.clone())
                    .collect::<Vec<_>>()
                    .join("\r\n");
                Dispatch::Handled("Copied names")
            }
            idm::IDM_DOCLIST_COPYPATHS => {
                self.clipboard = self
                    .tabs
                    .iter()
                    .filter_map(|t| t.path.clone())
                    .collect::<Vec<_>>()
                    .join("\r\n");
                Dispatch::Handled("Copied paths")
            }
            idm::IDM_FILE_PRINT | idm::IDM_FILE_PRINTNOW => Dispatch::NeedsDialog("print"),
            idm::IDM_FILE_OPEN_FOLDER
            | idm::IDM_FILE_OPENFOLDERASWORKSPACE
            | idm::IDM_FILE_CONTAININGFOLDERASWORKSPACE => Dispatch::NeedsDialog("open-folder"),
            idm::IDM_FILE_OPEN_CMD
            | idm::IDM_FILE_OPEN_POWERSHELL
            | idm::IDM_FILE_OPEN_DEFAULT_VIEWER => Dispatch::NeedsDialog("open-in"),
            idm::IDM_FILE_RESTORELASTCLOSEDFILE => Dispatch::NeedsDialog("restore-closed"),
            idm::IDM_FILE_CLOSEALL_BUT_PINNED => {
                self.tabs.retain(|t| t.pinned || t.dirty);
                if self.tabs.is_empty() {
                    self.active = 0;
                } else if self.active >= self.tabs.len() {
                    self.active = self.tabs.len() - 1;
                }
                Dispatch::Handled("Closed unpinned")
            }
            idm::IDM_LANGSTYLE_CONFIG_DLG | idm::IDM_LANG_USER_DLG | idm::IDM_LANG_OPENUDLDIR => {
                Dispatch::NeedsDialog("language-config")
            }
            idm::IDM_LANG_EXTERNAL => Dispatch::NeedsDialog("external-lexer"),
            idm::IDM_EDIT_AUTOCOMPLETE
            | idm::IDM_EDIT_AUTOCOMPLETE_CURRENTFILE
            | idm::IDM_EDIT_AUTOCOMPLETE_PATH => Dispatch::NeedsDialog("autocomplete"),
            idm::IDM_EDIT_FUNCCALLTIP
            | idm::IDM_EDIT_FUNCCALLTIP_PREVIOUS
            | idm::IDM_EDIT_FUNCCALLTIP_NEXT => Dispatch::NeedsDialog("func-calltip"),
            idm::IDM_TOOL_MD5_GENERATE
            | idm::IDM_TOOL_MD5_GENERATEFROMFILE
            | idm::IDM_TOOL_MD5_GENERATEINTOCLIPBOARD
            | idm::IDM_TOOL_SHA1_GENERATE
            | idm::IDM_TOOL_SHA1_GENERATEFROMFILE
            | idm::IDM_TOOL_SHA1_GENERATEINTOCLIPBOARD
            | idm::IDM_TOOL_SHA256_GENERATE
            | idm::IDM_TOOL_SHA256_GENERATEFROMFILE
            | idm::IDM_TOOL_SHA256_GENERATEINTOCLIPBOARD
            | idm::IDM_TOOL_SHA512_GENERATE
            | idm::IDM_TOOL_SHA512_GENERATEFROMFILE
            | idm::IDM_TOOL_SHA512_GENERATEINTOCLIPBOARD => Dispatch::NeedsDialog("hash-tool"),
            idm::IDM_ABOUT
            | idm::IDM_HOMESWEETHOME
            | idm::IDM_PROJECTPAGE
            | idm::IDM_ONLINEDOCUMENT
            | idm::IDM_FORUM
            | idm::IDM_CMDLINEARGUMENTS
            | idm::IDM_DEBUGINFO => {
                self.dialog = Dialog::About;
                Dispatch::NeedsDialog("about")
            }
            idm::IDM_EDIT_SETREADONLYFORALLDOCS => {
                for t in &mut self.tabs {
                    t.read_only = true;
                }
                Dispatch::Handled("All read-only")
            }
            idm::IDM_EDIT_CLEARREADONLYFORALLDOCS => {
                for t in &mut self.tabs {
                    t.read_only = false;
                }
                Dispatch::Handled("All writable")
            }
            idm::IDM_VIEW_FOLD_CURRENT => {
                self.fold_all = true;
                Dispatch::Handled("Folded")
            }
            idm::IDM_VIEW_UNFOLD_CURRENT => {
                self.fold_all = false;
                Dispatch::Handled("Unfolded")
            }
            idm::IDM_VIEW_POSTIT => {
                self.postit = !self.postit;
                Dispatch::Handled("Post-it toggled")
            }
            idm::IDM_VIEW_MONITORING => {
                self.monitoring = !self.monitoring;
                Dispatch::Handled("Monitoring toggled")
            }
            idm::IDM_EDIT_RTL => {
                self.rtl = true;
                Dispatch::Handled("RTL")
            }
            idm::IDM_EDIT_LTR => {
                self.rtl = false;
                Dispatch::Handled("LTR")
            }
            idm::IDM_EDIT_COLUMNMODE | idm::IDM_EDIT_COLUMNMODETIP => {
                self.column_mode = !self.column_mode;
                Dispatch::Handled("Column mode toggled")
            }
            idm::IDM_EDIT_RANDOMCASE => {
                self.with_active_edit(|e| edit_ops::transform(e, true, edit_ops::random_case))
            }
            idm::IDM_EDIT_SORTLINES_DECIMALDOT_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_decimal(t, b'.', false))
            }),
            idm::IDM_EDIT_SORTLINES_DECIMALDOT_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_decimal(t, b'.', true))
            }),
            idm::IDM_EDIT_SORTLINES_DECIMALCOMMA_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_decimal(t, b',', false))
            }),
            idm::IDM_EDIT_SORTLINES_DECIMALCOMMA_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| edit_ops::sort_decimal(t, b',', true))
            }),
            idm::IDM_EDIT_SORTLINES_LOCALE_ASCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| {
                    edit_ops::sort_lines(t, SortKey::CaseInsensitive, false)
                })
            }),
            idm::IDM_EDIT_SORTLINES_LOCALE_DESCENDING => self.with_active_edit(|e| {
                edit_ops::map_whole(e, |t| {
                    edit_ops::sort_lines(t, SortKey::CaseInsensitive, true)
                })
            }),
            idm::IDM_EDIT_SORTLINES_RANDOMLY => {
                self.with_active_edit(|e| edit_ops::map_whole(e, edit_ops::shuffle_lines))
            }
            idm::IDM_WINDOW_SORT_FT_ASC | idm::IDM_WINDOW_SORT_FT_DSC => {
                self.tabs.sort_by_key(|t| t.language.to_lowercase());
                if cmd == idm::IDM_WINDOW_SORT_FT_DSC {
                    self.tabs.reverse();
                }
                Dispatch::Handled("Windows sorted by type")
            }
            idm::IDM_WINDOW_SORT_FS_ASC | idm::IDM_WINDOW_SORT_FS_DSC => {
                self.tabs.sort_by_key(|t| t.editor.len());
                if cmd == idm::IDM_WINDOW_SORT_FS_DSC {
                    self.tabs.reverse();
                }
                Dispatch::Handled("Windows sorted by size")
            }
            idm::IDM_SEARCH_CLEARALLMARKS
            | idm::IDM_SEARCH_INVERSEMARKS
            | idm::IDM_SEARCH_MARK
            | idm::IDM_SEARCH_DELETEMARKEDLINES
            | idm::IDM_SEARCH_DELETEUNMARKEDLINES
            | idm::IDM_SEARCH_COPYMARKEDLINES
            | idm::IDM_SEARCH_CUTMARKEDLINES
            | idm::IDM_SEARCH_PASTEMARKEDLINES
            | idm::IDM_SEARCH_ALLSTYLESTOCLIP
            | idm::IDM_SEARCH_MARKEDTOCLIP
            | idm::IDM_SEARCH_STYLE1TOCLIP
            | idm::IDM_SEARCH_STYLE2TOCLIP
            | idm::IDM_SEARCH_STYLE3TOCLIP
            | idm::IDM_SEARCH_STYLE4TOCLIP
            | idm::IDM_SEARCH_STYLE5TOCLIP => Dispatch::NeedsDialog("mark"),
            idm::IDM_SEARCH_VOLATILE_FINDNEXT => {
                if self.last_find.is_empty() {
                    Dispatch::NeedsDialog("find")
                } else if self.find_step(false) {
                    Dispatch::Handled("Found")
                } else {
                    Dispatch::Handled("Not found")
                }
            }
            idm::IDM_SEARCH_VOLATILE_FINDPREV => {
                if self.last_find.is_empty() {
                    Dispatch::NeedsDialog("find")
                } else if self.find_step(true) {
                    Dispatch::Handled("Found")
                } else {
                    Dispatch::Handled("Not found")
                }
            }
            idm::IDM_SEARCH_SETANDFINDNEXT | idm::IDM_SEARCH_SETANDFINDPREV => {
                if let Some(t) = self.active_tab() {
                    let sel = t.editor.selected_text();
                    if !sel.is_empty() {
                        self.last_find = sel;
                    }
                }
                if self.last_find.is_empty() {
                    self.open_find_dialog(false);
                    Dispatch::NeedsDialog("find")
                } else if self.find_step(cmd == idm::IDM_SEARCH_SETANDFINDPREV) {
                    Dispatch::Handled("Found")
                } else {
                    Dispatch::Handled("Not found")
                }
            }
            idm::IDM_SEARCH_GOTOMATCHINGBRACE | idm::IDM_SEARCH_SELECTMATCHINGBRACES => {
                let idx = self.active;
                let mut moved = None;
                if let Some(t) = self.tabs.get_mut(idx) {
                    let text = t.editor.document().text();
                    let bytes = text.as_bytes();
                    let cur = t.editor.caret().min(bytes.len().saturating_sub(1));
                    let mut pos = None;
                    for i in cur..bytes.len() {
                        if matches!(bytes[i], b'{' | b'}' | b'(' | b')' | b'[' | b']') {
                            pos = Some(i);
                            break;
                        }
                    }
                    if pos.is_none() {
                        for i in (0..cur).rev() {
                            if matches!(bytes[i], b'{' | b'}' | b'(' | b')' | b'[' | b']') {
                                pos = Some(i);
                                break;
                            }
                        }
                    }
                    if let Some(p) = pos {
                        let open = bytes[p];
                        let (o, c, fwd) = match open {
                            b'{' => (b'{', b'}', true),
                            b'}' => (b'{', b'}', false),
                            b'(' => (b'(', b')', true),
                            b')' => (b'(', b')', false),
                            b'[' => (b'[', b']', true),
                            _ => (b'[', b']', false),
                        };
                        let mut depth = 0i32;
                        if fwd {
                            for i in p..bytes.len() {
                                if bytes[i] == o {
                                    depth += 1;
                                } else if bytes[i] == c {
                                    depth -= 1;
                                    if depth == 0 {
                                        moved = Some(i);
                                        break;
                                    }
                                }
                            }
                        } else {
                            for i in (0..=p).rev() {
                                if bytes[i] == c {
                                    depth += 1;
                                } else if bytes[i] == o {
                                    depth -= 1;
                                    if depth == 0 {
                                        moved = Some(i);
                                        break;
                                    }
                                }
                            }
                        }
                        if let Some(m) = moved {
                            if cmd == idm::IDM_SEARCH_SELECTMATCHINGBRACES {
                                t.editor.select(p.min(m), p.max(m) + 1);
                            } else {
                                t.editor.set_caret(m);
                            }
                        }
                    }
                }
                self.sync_tab(idx);
                if moved.is_some() || self.active_tab().is_some() {
                    Dispatch::Handled("Matching brace")
                } else {
                    Dispatch::Handled("No match")
                }
            }
            idm::IDM_EDIT_CHAR_PANEL => {
                self.toggle_dock("Character Panel");
                Dispatch::Handled("Toggled dock")
            }
            idm::IDM_EDIT_CLIPBOARDHISTORY_PANEL => {
                self.toggle_dock("Clipboard History");
                Dispatch::Handled("Toggled dock")
            }
            idm::IDM_EDIT_INSERT_DATETIME_CUSTOMIZED => {
                let text = edit_ops::now_string(false);
                self.with_active_edit(move |e| e.insert_text(&text).map(|_| true))
            }
            idm::IDM_DOCLIST_FILESCLOSE => {
                let idx = self.active;
                if let Some(tab) = self.tabs.get(idx) {
                    let id = tab.id;
                    let _ = id;
                }
                match self.close_tab(self.active, false) {
                    CloseResult::ConfirmDirty { .. } => Dispatch::NeedsDialog("confirm-close"),
                    _ => Dispatch::Handled("Closed"),
                }
            }
            idm::IDM_DOCLIST_FILESCLOSEOTHERS => self.dispatch(idm::IDM_FILE_CLOSEALL_BUT_CURRENT),
            idm::IDM_VIEW_NPC => {
                self.show_all_chars = !self.show_all_chars;
                Dispatch::Handled("Toggled non-printable chars")
            }
            idm::IDM_VIEW_NPC_CCUNIEOL => {
                self.show_eol = !self.show_eol;
                Dispatch::Handled("Toggled EOL chars")
            }
            idm::IDM_VIEW_GOTO_ANOTHER_VIEW
            | idm::IDM_VIEW_CLONE_TO_ANOTHER_VIEW
            | idm::IDM_VIEW_SWITCHTO_OTHER_VIEW => Dispatch::NeedsDialog("second-view"),
            idm::IDM_VIEW_GOTO_NEW_INSTANCE | idm::IDM_VIEW_LOAD_IN_NEW_INSTANCE => {
                Dispatch::NeedsDialog("new-instance")
            }
            idm::IDM_VIEW_IN_FIREFOX
            | idm::IDM_VIEW_IN_CHROME
            | idm::IDM_VIEW_IN_EDGE
            | idm::IDM_VIEW_IN_IE => Dispatch::NeedsDialog("browser-preview"),
            idm::IDM_WINDOW_WINDOWS
            | idm::IDM_WINDOW_MRU_FIRST
            | idm::IDM_WINDOW_MRU_LIMIT
            | idm::IDM_DROPLIST_LIST
            | idm::IDM_DROPLIST_MRU_FIRST => Dispatch::NeedsDialog("window-list"),
            idm::IDM_MACRO_STARTRECORDINGMACRO
            | idm::IDM_MACRO_STOPRECORDINGMACRO
            | idm::IDM_MACRO_PLAYBACKRECORDEDMACRO
            | idm::IDM_MACRO_SAVECURRENTMACRO
            | idm::IDM_MACRO_RUNMULTIMACRODLG => Dispatch::NeedsDialog("macro"),
            idm::IDM_EDIT_PASTE_AS_HTML
            | idm::IDM_EDIT_PASTE_AS_RTF
            | idm::IDM_EDIT_COPY_BINARY
            | idm::IDM_EDIT_CUT_BINARY
            | idm::IDM_EDIT_PASTE_BINARY => Dispatch::NeedsDialog("clipboard-format"),
            idm::IDM_EDIT_OPENSELECTEDFILETOEDIT
            | idm::IDM_EDIT_OPENSELECTEDFILEFOLDERINEXPLORER
            | idm::IDM_EDIT_SEARCHONINTERNET
            | idm::IDM_EDIT_CHANGESEARCHENGINE
            | idm::IDM_EDIT_COPY_LINK => Dispatch::NeedsDialog("open-selection"),
            idm::IDM_EDIT_MULTISELECTALL
            | idm::IDM_EDIT_MULTISELECTALLMATCHCASE
            | idm::IDM_EDIT_MULTISELECTALLWHOLEWORD
            | idm::IDM_EDIT_MULTISELECTALLMATCHCASEWHOLEWORD
            | idm::IDM_EDIT_MULTISELECTNEXT
            | idm::IDM_EDIT_MULTISELECTNEXTMATCHCASE
            | idm::IDM_EDIT_MULTISELECTNEXTWHOLEWORD
            | idm::IDM_EDIT_MULTISELECTNEXTMATCHCASEWHOLEWORD
            | idm::IDM_EDIT_MULTISELECTUNDO
            | idm::IDM_EDIT_MULTISELECTSSKIP
            | idm::IDM_EDIT_REDACT_SELECTION
            | idm::IDM_EDIT_SPLIT_LINES
            | idm::IDM_EDIT_BEGINENDSELECT
            | idm::IDM_EDIT_BEGINENDSELECT_COLUMNMODE => Dispatch::NeedsDialog("multi-selection"),
            idm::IDM_SEARCH_MARKALLEXT1
            | idm::IDM_SEARCH_UNMARKALLEXT1
            | idm::IDM_SEARCH_MARKALLEXT2
            | idm::IDM_SEARCH_UNMARKALLEXT2
            | idm::IDM_SEARCH_MARKALLEXT3
            | idm::IDM_SEARCH_UNMARKALLEXT3
            | idm::IDM_SEARCH_MARKALLEXT4
            | idm::IDM_SEARCH_UNMARKALLEXT4
            | idm::IDM_SEARCH_MARKALLEXT5
            | idm::IDM_SEARCH_UNMARKALLEXT5
            | idm::IDM_SEARCH_MARKONEEXT1
            | idm::IDM_SEARCH_MARKONEEXT2
            | idm::IDM_SEARCH_MARKONEEXT3
            | idm::IDM_SEARCH_MARKONEEXT4
            | idm::IDM_SEARCH_MARKONEEXT5
            | idm::IDM_SEARCH_GOPREVMARKER1
            | idm::IDM_SEARCH_GOPREVMARKER2
            | idm::IDM_SEARCH_GOPREVMARKER3
            | idm::IDM_SEARCH_GOPREVMARKER4
            | idm::IDM_SEARCH_GOPREVMARKER5
            | idm::IDM_SEARCH_GOPREVMARKER_DEF
            | idm::IDM_SEARCH_GONEXTMARKER1
            | idm::IDM_SEARCH_GONEXTMARKER2
            | idm::IDM_SEARCH_GONEXTMARKER3
            | idm::IDM_SEARCH_GONEXTMARKER4
            | idm::IDM_SEARCH_GONEXTMARKER5
            | idm::IDM_SEARCH_GONEXTMARKER_DEF
            | idm::IDM_FOCUS_ON_FOUND_RESULTS
            | idm::IDM_SEARCH_CHANGED_NEXT
            | idm::IDM_SEARCH_CHANGED_PREV
            | idm::IDM_SEARCH_CLEAR_CHANGE_HISTORY => Dispatch::NeedsDialog("mark"),
            idm::IDM_SYSTRAYPOPUP
            | idm::IDM_SYSTRAYPOPUP_ACTIVATE
            | idm::IDM_SYSTRAYPOPUP_NEWDOC
            | idm::IDM_SYSTRAYPOPUP_NEW_AND_PASTE
            | idm::IDM_SYSTRAYPOPUP_OPENFILE
            | idm::IDM_SYSTRAYPOPUP_CLOSE => Dispatch::NeedsDialog("tray-menu"),
            idm::IDM_EXPORT_FUNC_LIST_AND_QUIT
            | idm::IDM_UPDATE_NPP
            | idm::IDM_CONFUPDATERPROXY
            | idm::IDM_EXECUTE
            | idm::IDM_EXECUTE_VALIDATE_SHORTCUTSXML => Dispatch::NeedsDialog("tool-dialog"),
            idm::IDM_EDIT_TOGGLESYSTEMREADONLY
            | idm::IDM_OPEN_ALL_RECENT_FILE
            | idm::IDM_CLEAN_RECENT_FILE_LIST => Dispatch::NeedsDialog("file-attributes"),
            idm::IDM_LANG_STTXT => {
                if let Some(t) = self.active_tab_mut() {
                    t.language = "searchResult".into();
                }
                Dispatch::Handled("Language set")
            }
            idm::IDM_LANG_USER
            | idm::IDM_LANG_UDLCOLLECTION_PROJECT_SITE
            | idm::IDM_LANG_USER_LIMIT
            | idm::IDM_LANG_EXTERNAL_LIMIT => Dispatch::NeedsDialog("language-config"),
            _ => {
                if let Some(lang) = language_command(cmd) {
                    if let Some(t) = self.active_tab_mut() {
                        t.language = lang.to_owned();
                    }
                    Dispatch::Handled("Language set")
                } else if idm::ALL_IDM.iter().any(|(v, _, _)| *v == cmd) {
                    Dispatch::NotImplemented
                } else {
                    Dispatch::Unknown
                }
            }
        };
        if let Dispatch::Handled(msg) = out {
            self.status = msg.to_owned();
        }
        out
    }

    /// 命令面板检索：不区分大小写匹配宏名或英文标签。
    pub fn search_commands(
        &self,
        query: &str,
        limit: usize,
    ) -> Vec<(u32, &'static str, &'static str)> {
        let q = query.trim().to_ascii_lowercase();
        idm::ALL_IDM
            .iter()
            .filter(|(_, m, en)| {
                q.is_empty()
                    || m.to_ascii_lowercase().contains(&q)
                    || en.to_ascii_lowercase().contains(&q)
            })
            .take(limit)
            .copied()
            .collect()
    }
}

/// 按扩展名查语言规格名（小写，不带点）；未知返回 "Normal"。
pub fn language_for_ext(ext: &str) -> &'static str {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    npp_lexers::all_languages()
        .iter()
        .find(|l| l.ext.iter().any(|x| x.eq_ignore_ascii_case(&e)))
        .map(|l| l.name)
        .unwrap_or("Normal")
}

/// `IDM_LANG_*` 菜单命令 → langs_96.tsv 语言名。
pub fn language_command(cmd: u32) -> Option<&'static str> {
    Some(match cmd {
        idm::IDM_LANG_C => "c",
        idm::IDM_LANG_CPP => "cpp",
        idm::IDM_LANG_JAVA => "java",
        idm::IDM_LANG_HTML => "html",
        idm::IDM_LANG_XML => "xml",
        idm::IDM_LANG_JS => "javascript",
        idm::IDM_LANG_PHP => "php",
        idm::IDM_LANG_ASP => "asp",
        idm::IDM_LANG_CSS => "css",
        idm::IDM_LANG_PASCAL => "pascal",
        idm::IDM_LANG_PYTHON => "python",
        idm::IDM_LANG_PERL => "perl",
        idm::IDM_LANG_OBJC => "objc",
        idm::IDM_LANG_ASCII | idm::IDM_LANG_TEXT => "normal",
        idm::IDM_LANG_RC => "rc",
        idm::IDM_LANG_MAKEFILE => "makefile",
        idm::IDM_LANG_INI => "ini",
        idm::IDM_LANG_SQL => "sql",
        idm::IDM_LANG_VB => "vb",
        idm::IDM_LANG_BATCH => "batch",
        idm::IDM_LANG_CS => "cs",
        idm::IDM_LANG_LUA => "lua",
        idm::IDM_LANG_TEX | idm::IDM_LANG_LATEX => "latex",
        idm::IDM_LANG_FORTRAN => "fortran",
        idm::IDM_LANG_FORTRAN_77 => "fortran77",
        idm::IDM_LANG_BASH => "bash",
        idm::IDM_LANG_FLASH => "actionscript",
        idm::IDM_LANG_NSIS => "nsis",
        idm::IDM_LANG_TCL => "tcl",
        idm::IDM_LANG_LISP => "lisp",
        idm::IDM_LANG_SCHEME => "scheme",
        idm::IDM_LANG_ASM => "asm",
        idm::IDM_LANG_DIFF => "diff",
        idm::IDM_LANG_PROPS => "props",
        idm::IDM_LANG_PS => "postscript",
        idm::IDM_LANG_RUBY => "ruby",
        idm::IDM_LANG_SMALLTALK => "smalltalk",
        idm::IDM_LANG_VHDL => "vhdl",
        idm::IDM_LANG_CAML => "caml",
        idm::IDM_LANG_KIX => "kix",
        idm::IDM_LANG_ADA => "ada",
        idm::IDM_LANG_VERILOG => "verilog",
        idm::IDM_LANG_AU3 => "autoit",
        idm::IDM_LANG_MATLAB => "matlab",
        idm::IDM_LANG_HASKELL => "haskell",
        idm::IDM_LANG_INNO => "inno",
        idm::IDM_LANG_CMAKE => "cmake",
        idm::IDM_LANG_YAML => "yaml",
        idm::IDM_LANG_COBOL => "cobol",
        idm::IDM_LANG_D => "d",
        idm::IDM_LANG_GUI4CLI => "gui4cli",
        idm::IDM_LANG_POWERSHELL => "powershell",
        idm::IDM_LANG_R => "r",
        idm::IDM_LANG_JSP => "jsp",
        idm::IDM_LANG_COFFEESCRIPT => "coffeescript",
        idm::IDM_LANG_JSON => "json",
        idm::IDM_LANG_BAANC => "baanc",
        idm::IDM_LANG_SREC => "srec",
        idm::IDM_LANG_IHEX => "ihex",
        idm::IDM_LANG_TEHEX => "tehex",
        idm::IDM_LANG_SWIFT => "swift",
        idm::IDM_LANG_ASN1 => "asn1",
        idm::IDM_LANG_AVS => "avs",
        idm::IDM_LANG_BLITZBASIC => "blitzbasic",
        idm::IDM_LANG_PUREBASIC => "purebasic",
        idm::IDM_LANG_FREEBASIC => "freebasic",
        idm::IDM_LANG_CSOUND => "csound",
        idm::IDM_LANG_ERLANG => "erlang",
        idm::IDM_LANG_ESCRIPT => "escript",
        idm::IDM_LANG_FORTH => "forth",
        idm::IDM_LANG_MMIXAL => "mmixal",
        idm::IDM_LANG_NIM => "nim",
        idm::IDM_LANG_NNCRONTAB => "nncrontab",
        idm::IDM_LANG_OSCRIPT => "oscript",
        idm::IDM_LANG_REBOL => "rebol",
        idm::IDM_LANG_REGISTRY => "registry",
        idm::IDM_LANG_RUST => "rust",
        idm::IDM_LANG_SPICE => "spice",
        idm::IDM_LANG_TXT2TAGS => "txt2tags",
        idm::IDM_LANG_VISUALPROLOG => "visualprolog",
        idm::IDM_LANG_TYPESCRIPT => "typescript",
        idm::IDM_LANG_JSON5 => "json5",
        idm::IDM_LANG_MSSQL => "mssql",
        idm::IDM_LANG_GDSCRIPT => "gdscript",
        idm::IDM_LANG_HOLLYWOOD => "hollywood",
        idm::IDM_LANG_GOLANG => "go",
        idm::IDM_LANG_RAKU => "raku",
        idm::IDM_LANG_TOML => "toml",
        idm::IDM_LANG_SAS => "sas",
        idm::IDM_LANG_ERRORLIST => "errorlist",
        idm::IDM_LANG_ESCSEQ => "escseq",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idm_table_has_all_531_macros_and_no_duplicates() {
        assert_eq!(idm::ALL_IDM.len(), 531);
        let mut names: Vec<&str> = idm::ALL_IDM.iter().map(|(_, m, _)| *m).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 531);
        assert_eq!(idm::IDM_FILE_NEW, 41001);
    }

    #[test]
    fn new_open_activate_close_lifecycle() {
        let mut s = ShellState::new();
        assert!(s.active_tab().is_none());
        s.dispatch(idm::IDM_FILE_NEW);
        assert_eq!(s.tabs.len(), 1);
        let i = s.open_tab("C:/tmp/a.txt", "Normal");
        assert_eq!(i, 1);
        let again = s.open_tab("C:/tmp/a.txt", "Normal");
        assert_eq!(again, 1);
        assert_eq!(s.tabs.len(), 2, "same path must not duplicate");
        assert_eq!(s.tabs[1].title, "a.txt");
        assert!(s.activate(0));
        assert!(!s.activate(9));
        assert_eq!(s.close_tab(1, false), CloseResult::Closed);
        assert_eq!(s.tabs.len(), 1);
        assert_eq!(s.close_tab(0, false), CloseResult::Closed);
        assert_eq!(s.close_tab(0, false), CloseResult::Empty);
    }

    #[test]
    fn dirty_tab_requires_confirmation_and_force_closes() {
        let mut s = ShellState::new();
        s.new_tab("Rust");
        s.set_dirty(0, true);
        assert_eq!(
            s.close_tab(0, false),
            CloseResult::ConfirmDirty {
                tab_id: 1,
                title: "new 1".into()
            }
        );
        assert_eq!(s.tabs.len(), 1);
        assert_eq!(s.close_tab(0, true), CloseResult::Closed);
        assert!(s.tabs.is_empty());
    }

    #[test]
    fn dispatch_save_and_close_all_paths() {
        let mut s = ShellState::new();
        assert_eq!(
            s.dispatch(idm::IDM_FILE_OPEN),
            Dispatch::NeedsDialog("open-file")
        );
        s.new_tab("Normal");
        assert_eq!(
            s.dispatch(idm::IDM_FILE_SAVE),
            Dispatch::NeedsDialog("save-as")
        );
        s.set_dirty(0, true);
        assert_eq!(
            s.dispatch(idm::IDM_FILE_CLOSEALL),
            Dispatch::NeedsDialog("confirm-close-all")
        );
        s.set_dirty(0, false);
        assert_eq!(
            s.dispatch(idm::IDM_FILE_CLOSEALL),
            Dispatch::Handled("All closed")
        );
        assert!(s.tabs.is_empty());
        s.new_tab("Normal");
        s.set_dirty(0, true);
        assert_eq!(
            s.dispatch(idm::IDM_FILE_CLOSE),
            Dispatch::NeedsDialog("confirm-close")
        );
        s.dispatch(idm::IDM_FILE_SAVEALL);
        assert!(
            s.tabs[0].dirty,
            "untitled dirty tab cannot be saved without a path"
        );
        s.set_dirty(0, false);
        assert_eq!(s.dispatch(idm::IDM_FILE_CLOSE), Dispatch::Handled("Closed"));
    }

    #[test]
    fn zoom_clamps_and_requires_active_tab() {
        let mut s = ShellState::new();
        s.dispatch(idm::IDM_VIEW_ZOOMIN);
        assert!(s.active_tab().is_none());
        s.new_tab("Rust");
        for _ in 0..200 {
            s.dispatch(idm::IDM_VIEW_ZOOMIN);
        }
        assert_eq!(s.active_tab().unwrap().zoom_percent, ZOOM_MAX);
        for _ in 0..200 {
            s.dispatch(idm::IDM_VIEW_ZOOMOUT);
        }
        assert_eq!(s.active_tab().unwrap().zoom_percent, ZOOM_MIN);
        s.dispatch(idm::IDM_VIEW_ZOOMIN);
        assert_eq!(s.active_tab().unwrap().zoom_percent, ZOOM_MIN + ZOOM_STEP);
    }

    #[test]
    fn dispatch_unknown_vs_not_implemented() {
        let mut s = ShellState::new();
        assert_eq!(s.dispatch(0xDEAD_BEEF), Dispatch::Unknown);
        assert_eq!(
            s.dispatch(idm::IDM_FILEMENU_EXISTCMDPOSITION),
            Dispatch::NotImplemented
        );
        let known: usize = idm::ALL_IDM
            .iter()
            .filter(|(v, _, _)| s.dispatch(*v) != Dispatch::Unknown)
            .count();
        assert_eq!(known, 531, "every baseline IDM id must be recognized");
    }

    #[test]
    fn dock_panels_toggle_and_switch() {
        let mut s = ShellState::new();
        assert!(!s.dock_visible);
        s.dispatch(idm::IDM_VIEW_FUNC_LIST);
        assert!(s.dock_visible && s.dock_title == "Function List");
        s.dispatch(idm::IDM_VIEW_DOCLIST);
        assert!(s.dock_visible && s.dock_title == "Document Map");
        s.dispatch(idm::IDM_VIEW_DOCLIST);
        assert!(!s.dock_visible);
    }

    #[test]
    fn menu_whitelist_and_palette_search() {
        let mut s = ShellState::new();
        s.open_menu("View");
        assert_eq!(s.menu_open, Some("View"));
        s.open_menu("Nope");
        assert_eq!(s.menu_open, Some("View"));
        s.close_menu();
        assert_eq!(s.menu_open, None);
        assert_eq!(MENUS.len(), 13);
        let r = s.search_commands("zoomin", 5);
        assert_eq!(r[0].1, "IDM_VIEW_ZOOMIN");
        let r2 = s.search_commands("save as", 5);
        assert!(
            r2.is_empty(),
            "english labels contain & escapes, not raw text"
        );
        let r3 = s.search_commands("save", 20);
        assert!(r3.iter().any(|(_, m, _)| *m == "IDM_FILE_SAVEALL"));
        assert_eq!(s.search_commands("", 9).len(), 9);
    }
}
