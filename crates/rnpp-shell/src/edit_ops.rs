//! 编辑命令实现：选区/全文变换、行排序、去重、移行、合并/拆分等。
//! 所有修改走 `Editor::insert_text`，进入同一撤销栈。

use npp_doc::DocError;
use npp_edit::Editor;

/// 有选区取选区，无选区按开关取全文（返回字节区间）。
fn range(ed: &Editor, whole_if_empty: bool) -> (usize, usize) {
    let sel = ed.selection();
    if !sel.is_empty() {
        (sel.start(), sel.end())
    } else if whole_if_empty {
        (0, ed.document().len())
    } else {
        (0, 0)
    }
}

/// 对选区（或全文）做文本变换，结果不同才写回并记一次撤销。
pub fn transform(
    ed: &mut Editor,
    whole_if_empty: bool,
    f: impl FnOnce(&str) -> String,
) -> Result<bool, DocError> {
    let (start, end) = range(ed, whole_if_empty);
    if start == end {
        return Ok(false);
    }
    let text = ed.document().text();
    let old = &text[start..end];
    let new = f(old);
    if new == old {
        return Ok(false);
    }
    ed.select(start, end);
    ed.insert_text(&new)?;
    Ok(true)
}

pub fn map_whole(ed: &mut Editor, f: impl FnOnce(&str) -> String) -> Result<bool, DocError> {
    let text = ed.document().text();
    let new = f(&text);
    if new == text {
        return Ok(false);
    }
    ed.select(0, text.len());
    ed.insert_text(&new)?;
    Ok(true)
}

pub fn invert_case(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_uppercase() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                c.to_uppercase().next().unwrap_or(c)
            }
        })
        .collect()
}

pub fn trim_trailing(s: &str) -> String {
    s.split('\n')
        .map(|l| l.trim_end_matches('\r').trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn trim_leading(s: &str) -> String {
    s.split('\n')
        .map(|l| l.trim_start())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn trim_both(s: &str) -> String {
    s.split('\n')
        .map(|l| l.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn trim_all(s: &str) -> String {
    s.split('\n')
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

struct Lines {
    items: Vec<String>,
    eol: String,
    trailing_newline: bool,
}

fn split_lines(text: &str) -> Lines {
    let eol = if text.contains("\r\n") {
        "\r\n".to_owned()
    } else {
        "\n".to_owned()
    };
    let trailing_newline = text.ends_with('\n');
    let items: Vec<String> = if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n')
            .map(|l| l.trim_end_matches('\r').to_owned())
            .collect::<Vec<_>>()
            .into_iter()
            // split 后末尾因换行多出一项空串，按 trailing_newline 还原
            .collect::<Vec<_>>()
    };
    let items = if trailing_newline && !items.is_empty() {
        items[..items.len() - 1].to_vec()
    } else {
        items
    };
    Lines {
        items,
        eol,
        trailing_newline,
    }
}

impl Lines {
    fn join(&self) -> String {
        let mut s = self.items.join(&self.eol);
        if self.trailing_newline && !self.items.is_empty() {
            s.push_str(&self.eol);
        }
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Lexicographic,
    CaseInsensitive,
    Integer,
    Length,
}

pub fn sort_lines(text: &str, key: SortKey, desc: bool) -> String {
    let mut lines = split_lines(text);
    match key {
        SortKey::Lexicographic => lines.items.sort(),
        SortKey::CaseInsensitive => lines.items.sort_by_key(|s| s.to_lowercase()),
        SortKey::Integer => {
            let num = |s: &str| s.trim().parse::<i128>().unwrap_or(i128::MAX);
            lines.items.sort_by_key(|s| num(s));
        }
        SortKey::Length => lines.items.sort_by_key(|s| s.len()),
    }
    if desc {
        lines.items.reverse();
    }
    lines.join()
}

pub fn remove_empty_lines(text: &str, whitespace_only: bool) -> String {
    let mut lines = split_lines(text);
    lines.items.retain(|l| {
        if whitespace_only {
            !l.trim().is_empty()
        } else {
            !l.is_empty()
        }
    });
    lines.join()
}

pub fn remove_dup_lines(text: &str, consecutive_only: bool) -> String {
    let mut lines = split_lines(text);
    if consecutive_only {
        lines.items.dedup();
    } else {
        let mut seen = std::collections::HashSet::new();
        lines.items.retain(|l| seen.insert(l.clone()));
    }
    lines.join()
}

/// 当前光标所在行号（0 基）。
fn caret_line(ed: &Editor) -> usize {
    ed.document().line_of(ed.caret()).saturating_sub(1)
}

pub fn duplicate_line(ed: &mut Editor) -> Result<bool, DocError> {
    let idx = caret_line(ed);
    let text = ed.document().text();
    let mut lines = split_lines(&text);
    if idx >= lines.items.len() {
        return Ok(false);
    }
    let line = lines.items[idx].clone();
    lines.items.insert(idx + 1, line);
    let caret_col = ed.caret() - ed.document().line_range(idx + 1).map(|r| r.0).unwrap_or(0);
    ed.select(0, text.len());
    ed.insert_text(&lines.join())?;
    let new_text = ed.document().text();
    let pos = new_text
        .split_inclusive('\n')
        .take(idx + 1)
        .map(|l| l.len())
        .sum::<usize>()
        + caret_col.min(new_text.len());
    let pos = floor_char_boundary(&new_text, pos);
    ed.set_caret(pos);
    Ok(true)
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

pub fn move_line(ed: &mut Editor, up: bool) -> Result<bool, DocError> {
    let idx = caret_line(ed);
    let text = ed.document().text();
    let mut lines = split_lines(&text);
    if lines.items.is_empty() {
        return Ok(false);
    }
    let target = if up {
        if idx == 0 {
            return Ok(false);
        }
        idx - 1
    } else {
        if idx + 1 >= lines.items.len() {
            return Ok(false);
        }
        idx + 1
    };
    lines.items.swap(idx, target);
    let new_text = lines.join();
    let caret_col = ed
        .caret()
        .saturating_sub(ed.document().line_range(idx + 1).map(|r| r.0).unwrap_or(0));
    ed.select(0, text.len());
    ed.insert_text(&new_text)?;
    let nt = ed.document().text();
    let pos: usize = nt
        .split_inclusive('\n')
        .take(target + 1)
        .map(|l| l.len())
        .sum();
    ed.set_caret(floor_char_boundary(&nt, pos + caret_col));
    Ok(true)
}

pub fn transpose_line(ed: &mut Editor) -> Result<bool, DocError> {
    let idx = caret_line(ed);
    if idx == 0 {
        return Ok(false);
    }
    let text = ed.document().text();
    let mut lines = split_lines(&text);
    lines.items.swap(idx, idx - 1);
    ed.select(0, text.len());
    ed.insert_text(&lines.join())?;
    Ok(true)
}

pub fn join_lines(ed: &mut Editor) -> Result<bool, DocError> {
    let mut changed = false;
    transform(ed, true, |s| {
        let out: String = s
            .replace("\r\n", "\n")
            .split('\n')
            .map(|l| l.trim_end())
            .collect::<Vec<_>>()
            .join(" ");
        changed = out != s;
        out
    })?;
    Ok(changed)
}

pub fn blank_line(ed: &mut Editor, above: bool) -> Result<bool, DocError> {
    let idx = caret_line(ed);
    let text = ed.document().text();
    let mut lines = split_lines(&text);
    if lines.items.is_empty() {
        return Ok(false);
    }
    let at = if above {
        idx
    } else {
        (idx + 1).min(lines.items.len())
    };
    lines.items.insert(at, String::new());
    let old_trailing = lines.trailing_newline;
    lines.trailing_newline = true;
    let out = if lines.items.len() == lines.items.len() && old_trailing {
        lines.join()
    } else {
        lines.join()
    };
    ed.select(0, text.len());
    ed.insert_text(&out)?;
    Ok(true)
}

pub fn eol_to_spaces(ed: &mut Editor) -> Result<bool, DocError> {
    transform(ed, true, |s| {
        let mut out = s.replace("\r\n", " ").replace(['\n', '\r'], " ");
        if out != s {
            out.truncate(out.trim_end_matches(' ').len());
        }
        out
    })
}

/// 取当前选区/全文文本（用于复制/剪切）。
pub fn selected(ed: &Editor) -> String {
    ed.selected_text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_on_selection_and_whole_doc() {
        let mut ed = Editor::from_str("Hello World\nfoo bar\n");
        ed.select(0, 5);
        assert!(transform(&mut ed, true, |s| s.to_uppercase()).unwrap());
        assert!(ed.document().text().starts_with("HELLO World\nfoo"));
        ed.select(0, 0);
        assert!(transform(&mut ed, true, invert_case).unwrap());
        assert!(ed.document().text().starts_with("hello wORLD"));
        assert!(ed.undo().unwrap());
        assert!(
            !transform(&mut ed, false, |s| s.to_string()).unwrap(),
            "empty selection without whole flag is no-op"
        );
    }

    #[test]
    fn trim_variants() {
        let src = "  a b  \n\t c\t\n  \n";
        assert_eq!(trim_trailing(src), "  a b\n\t c\n\n");
        assert_eq!(trim_leading(src), "a b  \nc\t\n\n");
        assert_eq!(trim_both(src), "a b\nc\n\n");
        assert_eq!(trim_all(src), "a b\nc\n\n");
        let mut ed = Editor::from_str(src);
        assert!(map_whole(&mut ed, trim_both).unwrap());
        assert_eq!(ed.document().text(), "a b\nc\n\n");
    }

    #[test]
    fn sort_lines_variants() {
        let src = "banana\nApple\n10\n2\nccc\n";
        assert_eq!(
            sort_lines(src, SortKey::Lexicographic, false),
            "10\n2\nApple\nbanana\nccc\n"
        );
        assert_eq!(
            sort_lines(src, SortKey::CaseInsensitive, false),
            "10\n2\nApple\nbanana\nccc\n"
        );
        assert_eq!(
            sort_lines(src, SortKey::Integer, false),
            "2\n10\nbanana\nApple\nccc\n"
        );
        assert_eq!(
            sort_lines(src, SortKey::Length, false),
            "2\n10\nccc\nApple\nbanana\n"
        );
        assert_eq!(
            sort_lines(src, SortKey::Lexicographic, true),
            "ccc\nbanana\nApple\n2\n10\n"
        );
    }

    #[test]
    fn remove_empty_and_duplicates() {
        let src = "a\n\na\n  \nb\na\n";
        assert_eq!(remove_empty_lines(src, false), "a\na\n  \nb\na\n");
        assert_eq!(remove_empty_lines(src, true), "a\na\nb\na\n");
        assert_eq!(remove_dup_lines(src, false), "a\n\n  \nb\n");
        assert_eq!(remove_dup_lines("a\na\nb\na\n", true), "a\nb\na\n");
    }

    #[test]
    fn duplicate_move_transpose_and_join_lines() {
        let mut ed = Editor::from_str("one\ntwo\nthree");
        ed.set_caret(4); // line "two"
        assert!(duplicate_line(&mut ed).unwrap());
        assert_eq!(ed.document().text(), "one\ntwo\ntwo\nthree");
        assert!(move_line(&mut ed, false).unwrap());
        assert_eq!(ed.document().text(), "one\ntwo\nthree\ntwo");
        assert!(move_line(&mut ed, true).unwrap());
        assert_eq!(ed.document().text(), "one\ntwo\ntwo\nthree");
        let mut ed2 = Editor::from_str("one\ntwo");
        ed2.set_caret(4);
        assert!(transpose_line(&mut ed2).unwrap());
        assert_eq!(ed2.document().text(), "two\none");
        assert!(!transpose_line(&mut Editor::from_str("only")).unwrap());
        let mut ed3 = Editor::from_str("a\nb\nc\n");
        assert!(join_lines(&mut ed3).unwrap());
        assert_eq!(ed3.document().text(), "a b c ");
    }

    #[test]
    fn blank_line_and_eol_to_spaces() {
        let mut ed = Editor::from_str("a\nb");
        ed.set_caret(0);
        assert!(blank_line(&mut ed, true).unwrap());
        assert_eq!(ed.document().text(), "\na\nb\n");
        let mut ed2 = Editor::from_str("x\ny\rz");
        assert!(eol_to_spaces(&mut ed2).unwrap());
        assert_eq!(ed2.document().text(), "x y z");
    }
}
