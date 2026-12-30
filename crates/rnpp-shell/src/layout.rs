//! 自绘外壳的几何布局（像素，按 DPI 缩放前的逻辑像素计算，调用方传入已缩放尺寸）。
//!
//! 结构（自上而下）：菜单栏 → 工具栏 → 标签栏 → 编辑区(+行号槽) → 状态栏；
//! 右侧停靠面板与编辑区并列。所有区域互不重叠，尺寸随窗口自适应。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x,
            y,
            w: w.max(0),
            h: h.max(0),
        }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Metrics {
    pub menu_h: i32,
    pub toolbar_h: i32,
    pub tab_h: i32,
    pub status_h: i32,
    pub gutter_w: i32,
}

impl Metrics {
    /// Fluent 2 比例（100% DPI）：菜单 32 / 工具栏 40 / 标签 36 / 状态栏 26。
    pub const DEFAULT: Metrics = Metrics {
        menu_h: 32,
        toolbar_h: 40,
        tab_h: 36,
        status_h: 26,
        gutter_w: 48,
    };
    pub fn scaled(self, scale: f32) -> Self {
        let s = |v: i32| ((v as f32) * scale).round() as i32;
        Metrics {
            menu_h: s(self.menu_h),
            toolbar_h: s(self.toolbar_h),
            tab_h: s(self.tab_h),
            status_h: s(self.status_h),
            gutter_w: s(self.gutter_w),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DockSpec {
    pub visible: bool,
    pub width: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Regions {
    pub menu: Rect,
    pub toolbar: Rect,
    pub tabs: Rect,
    pub editor: Rect,
    pub gutter: Rect,
    pub dock: Rect,
    pub status: Rect,
}

/// 计算全部区域。`width/height` 为客户区像素。
pub fn compute(width: i32, height: i32, m: Metrics, dock: DockSpec) -> Regions {
    let w = width.max(0);
    let h = height.max(0);
    let menu = Rect::new(0, 0, w, m.menu_h.min(h));
    let y1 = menu.bottom();
    let toolbar = Rect::new(0, y1, w, m.toolbar_h.min((h - y1).max(0)));
    let y2 = toolbar.bottom();
    let tabs = Rect::new(0, y2, w, m.tab_h.min((h - y2).max(0)));
    let y3 = tabs.bottom();
    // 状态栏贴底；内容区为 tabs 底到 status 顶
    let status = Rect::new(
        0,
        (h - m.status_h).max(y3),
        w,
        m.status_h.min((h - y3).max(0)),
    );
    let content_h = (status.y - y3).max(0);
    let dock_w = if dock.visible {
        dock.width.clamp(0, w * 2 / 5)
    } else {
        0
    };
    let editor_w = (w - dock_w).max(0);
    let gutter = Rect::new(0, y3, m.gutter_w.min(editor_w), content_h);
    let editor = Rect::new(gutter.right(), y3, (editor_w - gutter.w).max(0), content_h);
    let dock_r = Rect::new(editor_w, y3, (w - editor_w).max(0), content_h);
    Regions {
        menu,
        toolbar,
        tabs,
        editor,
        gutter,
        dock: dock_r,
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_no_overlap(r: &[Rect]) {
        for i in 0..r.len() {
            for j in (i + 1)..r.len() {
                assert!(!r[i].intersects(&r[j]), "overlap {:?} vs {:?}", r[i], r[j]);
            }
        }
    }

    #[test]
    fn layout_covers_content_without_overlap() {
        let m = Metrics::DEFAULT;
        let g = compute(
            1280,
            800,
            m,
            DockSpec {
                visible: true,
                width: 280,
            },
        );
        assert_eq!(g.menu, Rect::new(0, 0, 1280, 32));
        assert_eq!(g.toolbar.y, 32);
        assert_eq!(g.tabs.y, 72);
        assert_eq!(g.status, Rect::new(0, 800 - 26, 1280, 26));
        assert_eq!(g.dock, Rect::new(1000, 108, 280, 800 - 26 - 108));
        assert_eq!(g.gutter.x, 0);
        assert_eq!(g.editor.right(), g.dock.x);
        assert_no_overlap(&[
            g.menu, g.toolbar, g.tabs, g.gutter, g.editor, g.dock, g.status,
        ]);
    }

    #[test]
    fn hidden_dock_gives_full_width_editor() {
        let g = compute(
            800,
            600,
            Metrics::DEFAULT,
            DockSpec {
                visible: false,
                width: 280,
            },
        );
        assert_eq!(g.dock.w, 0);
        assert_eq!(g.editor.right(), 800);
    }

    #[test]
    fn tiny_window_never_panics_or_overflows() {
        for (w, h) in [(0, 0), (10, 10), (100, 20), (320, 200)] {
            let g = compute(
                w,
                h,
                Metrics::DEFAULT,
                DockSpec {
                    visible: true,
                    width: 280,
                },
            );
            for r in [
                g.menu, g.toolbar, g.tabs, g.gutter, g.editor, g.dock, g.status,
            ] {
                assert!(r.w >= 0 && r.h >= 0, "{r:?} at {w}x{h}");
                assert!(r.right() <= w && r.bottom() <= h, "{r:?} out of {w}x{h}");
            }
        }
    }

    #[test]
    fn dpi_scaling_is_proportional() {
        let s = Metrics::DEFAULT.scaled(1.5);
        assert_eq!(s.menu_h, 48);
        assert_eq!(s.toolbar_h, 60);
        assert_eq!(s.tab_h, 54);
        assert_eq!(s.gutter_w, 72);
        let s2 = Metrics::DEFAULT.scaled(2.0);
        assert_eq!(s2.status_h, 52);
    }

    #[test]
    fn rect_hit_testing() {
        let r = Rect::new(10, 10, 100, 50);
        assert!(r.contains(10, 10));
        assert!(r.contains(109, 59));
        assert!(!r.contains(110, 59));
        assert!(!r.contains(9, 10));
    }
}
