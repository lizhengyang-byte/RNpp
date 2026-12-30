//! 对话框状态机（无平台依赖）：查找/替换、转到行、打开/另存为、关于、首选项。
//! Win32 后端按 `Dialog` 类型绘制对应自绘对话框；确认后调用 `apply_dialog`。

use crate::state::{ShellState, ZOOM_MAX, ZOOM_MIN};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Dialog {
    #[default]
    None,
    Find {
        find: String,
        replace: String,
        case_sensitive: bool,
        whole_word: bool,
        regex: bool,
        replace_mode: bool,
    },
    GotoLine {
        line: String,
    },
    OpenFile {
        path: String,
    },
    SaveAs {
        path: String,
    },
    Preferences {
        tab_width: String,
        dark: bool,
    },
    About,
}

impl Dialog {
    pub fn title(&self) -> &'static str {
        match self {
            Dialog::None => "",
            Dialog::Find {
                replace_mode: false,
                ..
            } => "Find",
            Dialog::Find {
                replace_mode: true, ..
            } => "Replace",
            Dialog::GotoLine { .. } => "Go To Line",
            Dialog::OpenFile { .. } => "Open File",
            Dialog::SaveAs { .. } => "Save As",
            Dialog::Preferences { .. } => "Preferences",
            Dialog::About => "About RNpp",
        }
    }

    pub fn is_open(&self) -> bool {
        !matches!(self, Dialog::None)
    }
}

impl ShellState {
    pub fn open_find_dialog(&mut self, replace_mode: bool) {
        self.dialog = Dialog::Find {
            find: self.last_find.clone(),
            replace: String::new(),
            case_sensitive: self.last_find_case,
            whole_word: self.last_find_whole,
            regex: self.last_find_regex,
            replace_mode,
        };
    }

    pub fn cancel_dialog(&mut self) {
        self.dialog = Dialog::None;
    }

    /// 确认当前对话框，返回状态栏消息。无效输入保持对话框打开并返回错误文本。
    pub fn confirm_dialog(&mut self) -> Result<String, String> {
        let d = std::mem::take(&mut self.dialog);
        match d {
            Dialog::None => Ok(String::new()),
            Dialog::Find {
                find,
                replace,
                case_sensitive,
                whole_word,
                regex,
                replace_mode,
            } => {
                self.last_find = find.clone();
                self.last_find_case = case_sensitive;
                self.last_find_whole = whole_word;
                self.last_find_regex = regex;
                if find.is_empty() {
                    self.dialog = Dialog::Find {
                        find,
                        replace,
                        case_sensitive,
                        whole_word,
                        regex,
                        replace_mode,
                    };
                    return Err("find pattern is empty".into());
                }
                if replace_mode {
                    let count = self.replace_all(&find, &replace)?;
                    return Ok(format!("Replaced {count} occurrence(s)"));
                }
                let found = self.find_step(false);
                Ok(if found {
                    "Found".into()
                } else {
                    "Not found".into()
                })
            }
            Dialog::GotoLine { line } => {
                let n: usize = line
                    .trim()
                    .parse()
                    .map_err(|_| "invalid line number".to_string())?;
                let idx = self.active;
                let Some(tab) = self.tabs.get_mut(idx) else {
                    return Err("no active document".into());
                };
                let total = tab.editor.document().line_count();
                if n == 0 || n > total {
                    self.dialog = Dialog::GotoLine { line };
                    return Err(format!("line number must be 1..={total}"));
                }
                if let Some((start, _)) = tab.editor.document().line_range(n) {
                    tab.editor.select(start, start);
                }
                self.sync_after_edit(idx);
                Ok(format!("Line {n}"))
            }
            Dialog::OpenFile { path } => {
                if path.trim().is_empty() || !std::path::Path::new(path.trim()).exists() {
                    self.dialog = Dialog::OpenFile { path };
                    return Err("file not found".into());
                }
                let lang = std::path::Path::new(path.trim())
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| crate::state::language_for_ext(e))
                    .unwrap_or("Normal");
                self.open_tab(path.trim(), lang);
                Ok(format!("Opened {path}"))
            }
            Dialog::SaveAs { path } => {
                let idx = self.active;
                let p = path.trim().to_owned();
                if p.is_empty() {
                    self.dialog = Dialog::SaveAs { path };
                    return Err("path is empty".into());
                }
                let Some(tab) = self.tabs.get_mut(idx) else {
                    return Err("no active document".into());
                };
                tab.editor
                    .document_mut()
                    .set_path(Some(std::path::PathBuf::from(&p)));
                tab.path = Some(p.clone());
                if let Some(name) = std::path::Path::new(&p)
                    .file_name()
                    .and_then(|s| s.to_str())
                {
                    tab.title = name.to_owned();
                }
                match tab.editor.document_mut().save() {
                    Ok(()) => {
                        tab.dirty = false;
                        Ok(format!("Saved {p}"))
                    }
                    Err(e) => Err(format!("save failed: {e:?}")),
                }
            }
            Dialog::Preferences { tab_width, dark } => {
                let w: usize = tab_width
                    .trim()
                    .parse()
                    .map_err(|_| "invalid tab width".to_string())?;
                if !(1..=16).contains(&w) {
                    self.dialog = Dialog::Preferences { tab_width, dark };
                    return Err("tab width must be 1..=16".into());
                }
                self.tab_width = w;
                self.theme_dark = dark;
                Ok("Preferences applied".into())
            }
            Dialog::About => {
                Ok("RNpp — unofficial Rust rewrite of Notepad++ v8.9.9.1 (GPL-3.0)".into())
            }
        }
    }

    fn replace_all(&mut self, find: &str, replace: &str) -> Result<usize, String> {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return Err("no active document".into());
        };
        let opt = npp_search::SearchOptions {
            case_sensitive: self.last_find_case,
            whole_word: self.last_find_whole,
            regex: self.last_find_regex,
            backwards: false,
            wrap: true,
            dot_matches_newline: false,
        };
        let text = tab.editor.document().text();
        let (new_text, count) =
            npp_search::replace_all(&text, find, replace, &opt).map_err(|e| format!("{e:?}"))?;
        if count > 0 {
            tab.editor.select(0, text.len());
            tab.editor
                .insert_text(&new_text)
                .map_err(|e| format!("{e:?}"))?;
        }
        self.sync_after_edit(idx);
        Ok(count)
    }

    /// 调整缩放百分比（首选项/小地图）；越界钳制。
    pub fn set_zoom_percent(&mut self, percent: i32) -> i32 {
        let p = percent.clamp(ZOOM_MIN, ZOOM_MAX);
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.zoom_percent = p;
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idm;
    use crate::state::Dispatch;

    #[test]
    fn find_and_replace_dialog_flow() {
        let mut s = ShellState::new();
        s.new_tab("Normal");
        s.clipboard = "One two two TWO".into();
        s.dispatch(idm::IDM_EDIT_SELECTALL);
        s.dispatch(idm::IDM_EDIT_PASTE);
        s.dispatch(idm::IDM_EDIT_SELECTALL);
        s.active_tab_mut().unwrap().editor.select(0, 0);
        s.dispatch(idm::IDM_SEARCH_FIND);
        assert_eq!(s.dialog.title(), "Find");
        assert!(s.confirm_dialog().is_err(), "empty pattern rejected");
        assert!(s.dialog.is_open());
        s.dialog = Dialog::Find {
            find: "two".into(),
            replace: String::new(),
            case_sensitive: false,
            whole_word: false,
            regex: false,
            replace_mode: false,
        };
        assert_eq!(s.confirm_dialog().unwrap(), "Found");
        assert_eq!(s.active_tab().unwrap().editor.selection().start(), 4);
        s.cancel_dialog();
        assert!(!s.dialog.is_open());
        s.dialog = Dialog::Find {
            find: "two".into(),
            replace: "2".into(),
            case_sensitive: true,
            whole_word: false,
            regex: false,
            replace_mode: true,
        };
        assert_eq!(s.confirm_dialog().unwrap(), "Replaced 2 occurrence(s)");
        assert_eq!(
            s.active_tab().unwrap().editor.document().text(),
            "One 2 2 TWO"
        );
    }

    #[test]
    fn goto_line_validation_and_move() {
        let mut s = ShellState::new();
        s.new_tab("Normal");
        s.clipboard = "a\nb\nc".into();
        s.dispatch(idm::IDM_EDIT_SELECTALL);
        s.dispatch(idm::IDM_EDIT_PASTE);
        s.dialog = Dialog::GotoLine { line: "0".into() };
        assert!(s.confirm_dialog().is_err());
        s.dialog = Dialog::GotoLine { line: "99".into() };
        assert!(s.confirm_dialog().is_err());
        s.dialog = Dialog::GotoLine { line: "3".into() };
        assert_eq!(s.confirm_dialog().unwrap(), "Line 3");
        assert_eq!(s.active_tab().unwrap().editor.selection().start(), 4);
    }

    #[test]
    fn open_and_save_as_dialog() {
        let dir = std::env::temp_dir().join(format!("rnpp-dlg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("x.rs");
        std::fs::write(&p, "fn main() {}").unwrap();
        let mut s = ShellState::new();
        s.dialog = Dialog::OpenFile { path: "".into() };
        assert!(s.confirm_dialog().is_err());
        s.dialog = Dialog::OpenFile {
            path: p.to_string_lossy().into(),
        };
        assert!(s.confirm_dialog().unwrap().starts_with("Opened"));
        assert_eq!(
            s.active_tab().unwrap().language.to_ascii_lowercase(),
            "rust"
        );
        assert_eq!(s.active_tab().unwrap().title, "x.rs");
        s.new_tab("Normal");
        s.dialog = Dialog::SaveAs {
            path: dir.join("new.txt").to_string_lossy().into(),
        };
        assert!(s.confirm_dialog().unwrap().starts_with("Saved"));
        assert!(dir.join("new.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_and_about_dialogs() -> Result<(), String> {
        let mut s = ShellState::new();
        s.dialog = Dialog::Preferences {
            tab_width: "0".into(),
            dark: true,
        };
        assert!(s.confirm_dialog().is_err());
        s.dialog = Dialog::Preferences {
            tab_width: "8".into(),
            dark: true,
        };
        assert_eq!(s.confirm_dialog()?, "Preferences applied");
        assert_eq!(s.tab_width, 8);
        assert!(s.theme_dark);
        s.dialog = Dialog::About;
        assert!(s.confirm_dialog()?.contains("GPL-3.0"));
        assert_eq!(s.set_zoom_percent(9999), 500);
        Ok(())
    }
}
