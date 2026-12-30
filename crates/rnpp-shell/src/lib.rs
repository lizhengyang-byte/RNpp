//! rnpp-shell — 现代自绘 UI 外壳（平台无关部分 + Win32 宿主后端）。
//!
//! - `idm`: 531 个 `IDM_*` 命令常量与标签表（来自上游基线 CSV）。
//! - `layout`: 菜单/工具栏/标签/编辑区/行号槽/停靠面板/状态栏几何，DPI 缩放。
//! - `state`: 标签生命周期、脏标记确认、缩放、面板切换、命令分发、命令面板检索。
//! - `render`: 状态 → 绘制指令列表（圆角、Fluent 2 明暗调色板、DPI 字号）。
//! - `win32`: Windows 宿主窗口（`cfg(windows)`；GDI 双缓冲阶段，未在 Windows 真机验证）。

pub mod dialog;
pub mod edit_ops;
pub mod idm;
pub mod layout;
pub mod render;
pub mod state;

#[cfg(windows)]
pub mod win32;

pub mod hash;
