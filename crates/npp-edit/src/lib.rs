//! npp-edit — editing state machine: selection, caret, undo/redo transactions.
//!
//! Mirrors Scintilla/Notepad++ core editing semantics:
//! - edits replace the current selection
//! - Backspace deletes selection, else previous char; Delete deletes selection, else next char
//! - undo/redo are transaction based (one user command = one undo step)
//! - all positions are UTF-8 byte offsets and always land on char boundaries

use npp_doc::{DocError, Document};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub caret: usize,
}

impl Selection {
    pub fn new(anchor: usize, caret: usize) -> Self {
        Self { anchor, caret }
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.caret)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.caret)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.caret
    }

    pub fn normalized(&self) -> Self {
        Self {
            anchor: self.start(),
            caret: self.end(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Insert { pos: usize, text: String },
    Delete { pos: usize, text: String },
}

#[derive(Debug, Default)]
struct UndoStack {
    undo: Vec<Vec<Op>>,
    redo: Vec<Vec<Op>>,
    limit: usize,
}

impl UndoStack {
    fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit,
        }
    }

    fn push(&mut self, tx: Vec<Op>) {
        if tx.is_empty() {
            return;
        }
        if self.undo.len() == self.limit {
            self.undo.remove(0);
        }
        self.undo.push(tx);
        self.redo.clear();
    }

    fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

pub struct Editor {
    doc: Document,
    sel: Selection,
    history: UndoStack,
    /// 自动缩进开关（对应 Notepad++ 设置 Auto-Indent）。
    pub auto_indent: bool,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        Self {
            doc,
            sel: Selection::new(0, 0),
            history: UndoStack::new(1000),
            auto_indent: false,
        }
    }

    pub fn from_str(text: &str) -> Self {
        Self::new(Document::from_str(text))
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn document_mut(&mut self) -> &mut Document {
        &mut self.doc
    }

    pub fn into_document(self) -> Document {
        self.doc
    }

    pub fn text(&self) -> String {
        self.doc.text()
    }

    pub fn len(&self) -> usize {
        self.doc.len()
    }

    pub fn is_empty(&self) -> bool {
        self.doc.is_empty()
    }

    pub fn selection(&self) -> Selection {
        self.sel
    }

    pub fn caret(&self) -> usize {
        self.sel.caret
    }

    pub fn selected_text(&self) -> String {
        let (s, e) = (self.sel.start(), self.sel.end());
        if s == e {
            return String::new();
        }
        self.doc.text()[s..e].to_owned()
    }

    pub fn select(&mut self, anchor: usize, caret: usize) {
        let a = anchor.min(self.doc.len());
        let c = caret.min(self.doc.len());
        let a = if self.doc.is_char_boundary(a) {
            a
        } else {
            floor_boundary(&self.doc.text(), a)
        };
        let c = if self.doc.is_char_boundary(c) {
            c
        } else {
            floor_boundary(&self.doc.text(), c)
        };
        self.sel = Selection::new(a, c);
    }

    pub fn set_caret(&mut self, pos: usize) {
        self.select(pos, pos);
    }

    pub fn select_all(&mut self) {
        let n = self.doc.len();
        self.select(0, n);
    }

    pub fn clear_selection(&mut self) {
        let c = self.sel.caret;
        self.select(c, c);
    }

    /// 替换选区插入文本，返回一个撤销事务。
    pub fn insert_text(&mut self, s: &str) -> Result<(), DocError> {
        let mut tx = Vec::new();
        if !self.sel.is_empty() {
            let (start, end) = (self.sel.start(), self.sel.end());
            let removed = self.doc.delete(start, end)?;
            if !removed.is_empty() {
                tx.push(Op::Delete {
                    pos: start,
                    text: removed,
                });
            }
            self.sel = Selection::new(start, start);
        }
        if !s.is_empty() {
            let pos = self.sel.caret;
            self.doc.insert(pos, s)?;
            tx.push(Op::Insert {
                pos,
                text: s.to_owned(),
            });
            self.sel = Selection::new(pos + s.len(), pos + s.len());
        }
        self.history.push(tx);
        Ok(())
    }

    /// 回车：可选复制当前行前导空白（Auto-Indent 语义）。
    pub fn new_line(&mut self) -> Result<(), DocError> {
        let eol = self.doc.eol().as_str();
        if !self.auto_indent {
            return self.insert_text(eol);
        }
        let caret = self.sel.caret;
        let text = self.doc.text();
        let line_start = text[..caret].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let indent: String = text[line_start..caret]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let ins = format!("{eol}{indent}");
        self.insert_text(&ins)
    }

    pub fn delete_selection(&mut self) -> Result<bool, DocError> {
        if self.sel.is_empty() {
            return Ok(false);
        }
        let (start, end) = (self.sel.start(), self.sel.end());
        let mut tx = Vec::new();
        let removed = self.doc.delete(start, end)?;
        tx.push(Op::Delete {
            pos: start,
            text: removed,
        });
        self.sel = Selection::new(start, start);
        self.history.push(tx);
        Ok(true)
    }

    pub fn backspace(&mut self) -> Result<bool, DocError> {
        if self.delete_selection()? {
            return Ok(true);
        }
        let c = self.sel.caret;
        if c == 0 {
            return Ok(false);
        }
        let prev = prev_char_boundary(&self.doc.text(), c);
        let mut tx = Vec::new();
        let removed = self.doc.delete(prev, c)?;
        tx.push(Op::Delete {
            pos: prev,
            text: removed,
        });
        self.sel = Selection::new(prev, prev);
        self.history.push(tx);
        Ok(true)
    }

    pub fn delete(&mut self) -> Result<bool, DocError> {
        if self.delete_selection()? {
            return Ok(true);
        }
        let c = self.sel.caret;
        if c >= self.doc.len() {
            return Ok(false);
        }
        let next = next_char_boundary(&self.doc.text(), c);
        let mut tx = Vec::new();
        let removed = self.doc.delete(c, next)?;
        tx.push(Op::Delete {
            pos: c,
            text: removed,
        });
        self.sel = Selection::new(c, c);
        self.history.push(tx);
        Ok(true)
    }

    pub fn move_left(&mut self, extend: bool) {
        let target = if !extend && !self.sel.is_empty() {
            self.sel.start()
        } else {
            prev_char_boundary(&self.doc.text(), self.sel.caret)
        };
        if extend {
            self.sel.caret = target;
        } else {
            self.sel = Selection::new(target, target);
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        let target = if !extend && !self.sel.is_empty() {
            self.sel.end()
        } else {
            next_char_boundary(&self.doc.text(), self.sel.caret)
        };
        if extend {
            self.sel.caret = target;
        } else {
            self.sel = Selection::new(target, target);
        }
    }

    pub fn move_home(&mut self, extend: bool) {
        let text = self.doc.text();
        let caret = self.sel.caret;
        let line_start = text[..caret].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if extend {
            self.sel.caret = line_start;
        } else {
            self.sel = Selection::new(line_start, line_start);
        }
    }

    pub fn move_end(&mut self, extend: bool) {
        let text = self.doc.text();
        let caret = self.sel.caret;
        let line_end = text[caret..]
            .find('\n')
            .map(|i| caret + i)
            .unwrap_or(text.len());
        let line_end = if line_end > 0
            && text.as_bytes()[line_end.saturating_sub(1)] == b'\r'
            && text[caret..].starts_with('\n')
        {
            line_end - 1
        } else {
            line_end
        };
        if extend {
            self.sel.caret = line_end;
        } else {
            self.sel = Selection::new(line_end, line_end);
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) -> Result<bool, DocError> {
        let Some(tx) = self.history.undo.pop() else {
            return Ok(false);
        };
        let mut applied = Vec::new();
        for op in tx.iter().rev() {
            match op {
                Op::Insert { pos, text } => {
                    let removed = self.doc.delete(*pos, pos + text.len())?;
                    applied.push(Op::Delete {
                        pos: *pos,
                        text: removed,
                    });
                    self.sel = Selection::new(*pos, *pos);
                }
                Op::Delete { pos, text } => {
                    self.doc.insert(*pos, text)?;
                    applied.push(Op::Insert {
                        pos: *pos,
                        text: text.clone(),
                    });
                    self.sel = Selection::new(*pos, *pos);
                }
            }
        }
        self.history.redo.push(tx);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, DocError> {
        let Some(tx) = self.history.redo.pop() else {
            return Ok(false);
        };
        for op in &tx {
            match op {
                Op::Insert { pos, text } => {
                    self.doc.insert(*pos, text)?;
                    self.sel = Selection::new(pos + text.len(), pos + text.len());
                }
                Op::Delete { pos, text } => {
                    self.doc.delete(*pos, pos + text.len())?;
                    self.sel = Selection::new(*pos, *pos);
                }
            }
        }
        self.history.undo.push(tx);
        Ok(true)
    }

    /// 等待用户输入时的光标位置规范化（编辑后总是合法边界）。
    pub fn clamp_selection(&mut self) {
        let n = self.doc.len();
        let a = self.sel.anchor.min(n);
        let c = self.sel.caret.min(n);
        self.sel = Selection::new(a, c);
    }
}

fn prev_char_boundary(text: &str, pos: usize) -> usize {
    let b = text.as_bytes();
    let mut i = pos.min(b.len());
    if i == 0 {
        return 0;
    }
    i -= 1;
    while i > 0 && (b[i] & 0xC0) == 0x80 {
        i -= 1;
    }
    i
}

fn next_char_boundary(text: &str, pos: usize) -> usize {
    let b = text.as_bytes();
    if pos >= b.len() {
        return b.len();
    }
    let mut i = pos + 1;
    while i < b.len() && (b[i] & 0xC0) == 0x80 {
        i += 1;
    }
    i
}

fn floor_boundary(text: &str, pos: usize) -> usize {
    prev_char_boundary(text, pos.min(text.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_undo_redo() {
        let mut ed = Editor::from_str("hello");
        ed.set_caret(5);
        ed.insert_text(" world").unwrap();
        assert_eq!(ed.text(), "hello world");
        assert!(ed.undo().unwrap());
        assert_eq!(ed.text(), "hello");
        assert!(ed.redo().unwrap());
        assert_eq!(ed.text(), "hello world");
        assert!(ed.undo().unwrap());
        assert_eq!(ed.text(), "hello");
        assert!(!ed.undo().unwrap());
        assert!(ed.redo().unwrap());
        assert_eq!(ed.text(), "hello world");
    }

    #[test]
    fn selection_replace_and_undo() {
        let mut ed = Editor::from_str("abc def ghi");
        ed.select(4, 7);
        assert_eq!(ed.selected_text(), "def");
        ed.insert_text("XYZ").unwrap();
        assert_eq!(ed.text(), "abc XYZ ghi");
        ed.undo().unwrap();
        assert_eq!(ed.text(), "abc def ghi");
    }

    #[test]
    fn backspace_delete_unicode() {
        let mut ed = Editor::from_str("中文a");
        ed.set_caret(7);
        assert!(ed.backspace().unwrap());
        assert_eq!(ed.text(), "中文");
        let mut ed = Editor::from_str("中文a");
        ed.set_caret(0);
        assert!(ed.delete().unwrap());
        assert_eq!(ed.text(), "文a");
    }

    #[test]
    fn cursor_moves_by_char() {
        let mut ed = Editor::from_str("a中b");
        ed.set_caret(0);
        ed.move_right(false);
        assert_eq!(ed.caret(), 1);
        ed.move_right(false);
        assert_eq!(ed.caret(), 4);
        ed.move_left(false);
        assert_eq!(ed.caret(), 1);
        ed.move_end(false);
        assert_eq!(ed.caret(), 5);
        ed.move_home(false);
        assert_eq!(ed.caret(), 0);
    }

    #[test]
    fn auto_indent_newline() {
        let mut ed = Editor::from_str("fn main() {\n    let x = 1;");
        ed.auto_indent = true;
        ed.set_caret(ed.len());
        ed.new_line().unwrap();
        assert_eq!(ed.text(), "fn main() {\n    let x = 1;\n    ");
    }

    #[test]
    fn select_all_and_clear() {
        let mut ed = Editor::from_str("line1\nline2");
        ed.select_all();
        assert_eq!(ed.selection().start(), 0);
        assert_eq!(ed.selection().end(), ed.len());
        ed.backspace().unwrap();
        assert_eq!(ed.text(), "");
        assert!(ed.undo().unwrap());
        assert_eq!(ed.text(), "line1\nline2");
    }

    #[test]
    fn shift_selection_extend() {
        let mut ed = Editor::from_str("abcdef");
        ed.set_caret(1);
        ed.move_right(true);
        ed.move_right(true);
        assert_eq!(ed.selected_text(), "bc");
        ed.insert_text("!").unwrap();
        assert_eq!(ed.text(), "a!def");
    }
}
