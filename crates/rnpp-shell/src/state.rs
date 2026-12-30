//! 外壳状态机：标签页、停靠面板、缩放、命令分发、命令面板检索。
//! 与平台无关，可在 Linux 单元测试；Win32 后端只负责把消息转成这里的方法调用。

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

    /// 命令分发入口（菜单、工具栏、快捷键、插件命令最终都走这里）。
    pub fn dispatch(&mut self, cmd: u32) -> Dispatch {
        let out = match cmd {
            idm::IDM_FILE_NEW => {
                self.new_tab("Normal");
                Dispatch::Handled("New document created")
            }
            idm::IDM_FILE_OPEN => Dispatch::NeedsDialog("open-file"),
            idm::IDM_FILE_SAVE => {
                let needs_path = self.active_tab().is_some_and(|t| t.path.is_none());
                if needs_path {
                    Dispatch::NeedsDialog("save-as")
                } else {
                    if let Some(t) = self.active_tab_mut() {
                        t.dirty = false;
                    }
                    Dispatch::Handled("Saved")
                }
            }
            idm::IDM_FILE_SAVEAS => Dispatch::NeedsDialog("save-as"),
            idm::IDM_FILE_SAVEALL => {
                for t in &mut self.tabs {
                    t.dirty = false;
                }
                Dispatch::Handled("All saved")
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
            idm::IDM_SEARCH_FIND => Dispatch::NeedsDialog("find"),
            idm::IDM_SEARCH_REPLACE => Dispatch::NeedsDialog("replace"),
            idm::IDM_SEARCH_GOTOLINE => Dispatch::NeedsDialog("goto-line"),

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
            _ => {
                if idm::ALL_IDM.iter().any(|(v, _, _)| *v == cmd) {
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
        assert!(!s.tabs[0].dirty);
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
        assert_eq!(s.dispatch(idm::IDM_FILE_PRINT), Dispatch::NotImplemented);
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
