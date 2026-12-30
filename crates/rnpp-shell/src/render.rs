//! 平台无关绘制指令列表：外壳状态 → 有序 `DrawCmd`，由 Win32 后端的
//! Direct2D/DirectWrite 执行（GPU 后端只消费本列表，不参与布局决策）。

use crate::layout::{compute, DockSpec, Metrics, Rect};
use crate::state::{ShellState, MENUS};
use npp_ui::Palette;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    /// 圆角/直角填充矩形。
    FillRect {
        rect: Rect,
        color: u32,
        radius: f32,
    },
    /// 圆角描边矩形（1px 逻辑线宽）。
    StrokeRect {
        rect: Rect,
        color: u32,
        radius: f32,
    },
    /// 文本（逻辑像素坐标；字号已乘 DPI 缩放）。
    Text {
        rect: Rect,
        text: String,
        size: f32,
        color: u32,
        weight: u16,
        align: Align,
    },
    /// 裁剪区（编辑器/停靠面板内容不得溢出）。
    PushClip {
        rect: Rect,
    },
    PopClip,
}

pub const TOOLBAR_ITEMS: &[&str] = &[
    "New", "Open", "Save", "Save All", "Close", "Print", "Cut", "Copy", "Paste", "Undo", "Redo",
    "Find",
];

/// 生成一帧完整外壳绘制指令。`scale` 为 DPI 缩放（1.0 = 96 DPI）。
pub fn render_shell(
    state: &ShellState,
    width: i32,
    height: i32,
    scale: f32,
    dark: bool,
) -> Vec<DrawCmd> {
    let m = Metrics::DEFAULT.scaled(scale);
    let dock = DockSpec {
        visible: state.dock_visible,
        width: (280.0 * scale).round() as i32,
    };
    let g = compute(width, height, m, dock);
    let pal = if dark {
        &Palette::DARK
    } else {
        &Palette::LIGHT
    };
    let c = |v: npp_ui::Color| v.0;
    let mut out = Vec::new();

    // 菜单栏
    out.push(DrawCmd::FillRect {
        rect: g.menu,
        color: c(pal.background),
        radius: 0.0,
    });
    let item_w = (64.0 * scale).round() as i32;
    for (i, name) in MENUS.iter().enumerate() {
        let r = Rect::new(g.menu.x + i as i32 * item_w, g.menu.y, item_w, g.menu.h);
        if state.menu_open == Some(*name) {
            out.push(DrawCmd::FillRect {
                rect: r,
                color: c(pal.surface_subtle),
                radius: 4.0 * scale,
            });
        }
        out.push(DrawCmd::Text {
            rect: r,
            text: (*name).to_owned(),
            size: 13.0 * scale,
            color: c(pal.text_primary),
            weight: 400,
            align: Align::Center,
        });
    }

    // 工具栏
    out.push(DrawCmd::FillRect {
        rect: g.toolbar,
        color: c(pal.surface),
        radius: 0.0,
    });
    let tb_w = (72.0 * scale).round() as i32;
    for (i, name) in TOOLBAR_ITEMS.iter().enumerate() {
        let r = Rect::new(
            g.toolbar.x + 8 + i as i32 * (tb_w + 4),
            g.toolbar.y + 4,
            tb_w,
            g.toolbar.h - 8,
        );
        if r.right() > g.toolbar.right() {
            break;
        }
        out.push(DrawCmd::FillRect {
            rect: r,
            color: c(pal.surface_elevated),
            radius: 6.0 * scale,
        });
        out.push(DrawCmd::Text {
            rect: r,
            text: (*name).to_owned(),
            size: 12.0 * scale,
            color: c(pal.text_secondary),
            weight: 400,
            align: Align::Center,
        });
    }

    // 标签栏
    out.push(DrawCmd::FillRect {
        rect: g.tabs,
        color: c(pal.background),
        radius: 0.0,
    });
    let tab_w = (180.0 * scale).round() as i32;
    for (i, tab) in state.tabs.iter().enumerate() {
        let r = Rect::new(
            g.tabs.x + i as i32 * (tab_w + 2),
            g.tabs.y + 4,
            tab_w,
            g.tabs.h - 4,
        );
        if r.right() > g.tabs.right() {
            break;
        }
        let active = i == state.active;
        let (bg, fg) = if active {
            (c(pal.surface_elevated), c(pal.text_primary))
        } else {
            (c(pal.background), c(pal.text_secondary))
        };
        let radius = 8.0 * scale;
        out.push(DrawCmd::FillRect {
            rect: r,
            color: bg,
            radius,
        });
        if active {
            out.push(DrawCmd::StrokeRect {
                rect: r,
                color: c(pal.accent),
                radius,
            });
        }
        let label = if tab.dirty {
            format!("{} ●", tab.title)
        } else {
            tab.title.clone()
        };
        out.push(DrawCmd::Text {
            rect: Rect::new(r.x + 10, r.y, r.w - 20, r.h),
            text: label,
            size: 13.0 * scale,
            color: fg,
            weight: 400,
            align: Align::Left,
        });
    }

    // 编辑区 + 行号槽
    out.push(DrawCmd::FillRect {
        rect: g.gutter,
        color: c(pal.surface),
        radius: 0.0,
    });
    out.push(DrawCmd::FillRect {
        rect: g.editor,
        color: c(pal.editor_background),
        radius: 0.0,
    });
    out.push(DrawCmd::PushClip { rect: g.editor });
    let line_h = (22.0 * scale).round() as i32;
    let max_lines = (g.editor.h / line_h.max(1)).max(0);
    for i in 0..max_lines.min(40) {
        let y = g.editor.y + (i + 1) * line_h - (3.0 * scale) as i32;
        out.push(DrawCmd::Text {
            rect: Rect::new(g.gutter.x + 4, y, g.gutter.w - 10, line_h),
            text: format!("{}", i + 1),
            size: 12.0 * scale,
            color: c(pal.editor_gutter_text),
            weight: 400,
            align: Align::Right,
        });
    }
    let focus_line = state.active_tab().map(|t| t.cursor).unwrap_or(0);
    if focus_line > 0 && max_lines > 0 {
        let y = g.editor.y + ((focus_line as i32 - 1) % max_lines) * line_h;
        out.push(DrawCmd::FillRect {
            rect: Rect::new(g.editor.x, y, g.editor.w, line_h),
            color: c(pal.editor_line_highlight),
            radius: 0.0,
        });
    }
    if state.tabs.is_empty() {
        out.push(DrawCmd::Text {
            rect: g.editor,
            text: "No document open — Ctrl+N to create".to_owned(),
            size: 15.0 * scale,
            color: c(pal.text_secondary),
            weight: 400,
            align: Align::Center,
        });
    }
    out.push(DrawCmd::PopClip);

    // 停靠面板
    if g.dock.w > 0 {
        out.push(DrawCmd::FillRect {
            rect: g.dock,
            color: c(pal.surface),
            radius: 0.0,
        });
        out.push(DrawCmd::PushClip { rect: g.dock });
        let header = Rect::new(g.dock.x, g.dock.y, g.dock.w, (32.0 * scale).round() as i32);
        out.push(DrawCmd::Text {
            rect: header,
            text: state.dock_title.to_owned(),
            size: 13.0 * scale,
            color: c(pal.text_primary),
            weight: 600,
            align: Align::Left,
        });
        out.push(DrawCmd::PopClip);
    }

    // 状态栏：Ln/Col · 字数 · EOL · 编码 · 语言 · 缩放
    out.push(DrawCmd::FillRect {
        rect: g.status,
        color: c(pal.surface),
        radius: 0.0,
    });
    let info = match state.active_tab() {
        Some(t) => format!(
            "Ln {}  Col {}   |   {}   |   {}   |   {}   |   {}%   |   {}",
            t.cursor.saturating_add(1),
            t.selection_len.saturating_add(1),
            t.eol,
            t.encoding,
            t.language,
            t.zoom_percent,
            if state.dock_visible {
                state.dock_title
            } else {
                "Ready"
            }
        ),
        None => format!(
            "Ready   |   {}   |   UTF-8   |   Normal   |   100%",
            if state.theme_dark { "Dark" } else { "Light" }
        ),
    };
    out.push(DrawCmd::Text {
        rect: Rect::new(g.status.x + 12, g.status.y, g.status.w - 24, g.status.h),
        text: info,
        size: 12.0 * scale,
        color: c(pal.text_secondary),
        weight: 400,
        align: Align::Left,
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idm;

    #[test]
    fn render_empty_shell_has_all_structure() {
        let s = ShellState::new();
        let cmds = render_shell(&s, 1280, 800, 1.0, false);
        assert!(matches!(cmds.first(), Some(DrawCmd::FillRect { .. })));
        let text = |needle: &str| {
            cmds.iter()
                .any(|c| matches!(c, DrawCmd::Text { text, .. } if text == needle))
        };
        assert!(text("File") && text("Plugins") && text("?"));
        assert!(text("New") && text("Find"));
        assert!(cmds.iter().any(
            |c| matches!(c, DrawCmd::Text { text, .. } if text.starts_with("No document open"))
        ));
        assert!(cmds
            .iter()
            .any(|c| matches!(c, DrawCmd::Text { text, .. } if text.contains("UTF-8"))));
        // balanced clip
        let push = cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::PushClip { .. }))
            .count();
        let pop = cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::PopClip))
            .count();
        assert_eq!(push, pop);
    }

    #[test]
    fn render_with_tabs_dock_and_dirty_marker() {
        let mut s = ShellState::new();
        s.dispatch(idm::IDM_FILE_NEW);
        s.open_tab("C:/x/main.rs", "Rust");
        s.set_dirty(1, true);
        s.dispatch(idm::IDM_VIEW_FUNC_LIST);
        let cmds = render_shell(&s, 1280, 800, 1.0, true);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "main.rs ●")));
        assert!(cmds
            .iter()
            .any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "Function List")));
        assert!(cmds.iter().any(
            |c| matches!(c, DrawCmd::FillRect { rect, .. } if rect.w == 280 && rect.x == 1000)
        ));
        let status = cmds.iter().find_map(|c| match c {
            DrawCmd::Text { text, .. } if text.contains("Rust") && text.contains("100%") => {
                Some(text.clone())
            }
            _ => None,
        });
        assert!(status.is_some(), "status bar carries 125% zoom in fixture");
    }

    #[test]
    fn render_scales_text_and_layout_with_dpi() {
        let s = ShellState::new();
        let c1 = render_shell(&s, 1280, 800, 1.0, false);
        let c2 = render_shell(&s, 1920, 1200, 1.5, false);
        let menu1 = c1.iter().find_map(|c| match c {
            DrawCmd::FillRect { rect, .. } if rect.h == 32 => Some(*rect),
            _ => None,
        });
        let menu2 = c2.iter().find_map(|c| match c {
            DrawCmd::FillRect { rect, .. } if rect.h == 48 => Some(*rect),
            _ => None,
        });
        assert!(menu1.is_some() && menu2.is_some());
        let first_text1 = c1.iter().find_map(|c| match c {
            DrawCmd::Text { size, .. } => Some(*size),
            _ => None,
        });
        let first_text2 = c2.iter().find_map(|c| match c {
            DrawCmd::Text { size, .. } => Some(*size),
            _ => None,
        });
        assert_eq!(first_text1, Some(13.0));
        assert!((first_text2.unwrap() - 19.5).abs() < 0.01);
    }
}
