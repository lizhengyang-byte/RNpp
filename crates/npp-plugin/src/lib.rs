//! npp-plugin — Notepad++ plugin ABI host layer.
//!
//! - `messages`: all 118 `NPPM_*` host messages + 33 `NPPN_*` notifications extracted verbatim
//!   from upstream `Notepad_plus_msgs.h` (v8.9.9.1).
//! - Pure-Rust registry: tracks loaded plugins, their `FuncItem` command entries (menu name,
//!   command id, check state, shortcut) and validates them with the same rules as
//!   `PluginsManager.cpp` (non-empty unique cmd ids, <=64 wide-char menu names).
//! - `win32::DllPlugin`: DLL loading path (`setInfo` / `getName` / `getFuncsArray` /
//!   `beNotified` / `messageProc`) — compiled only on Windows; not exercised on Linux CI yet.

pub mod messages;

use std::collections::BTreeMap;

/// C ABI `NppData` (PluginInterface.h).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NppData {
    pub npp_handle: *mut core::ffi::c_void,
    pub scintilla_main_handle: *mut core::ffi::c_void,
    pub scintilla_second_handle: *mut core::ffi::c_void,
}

/// C ABI `ShortcutKey` (PluginInterface.h).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShortcutKey {
    pub is_ctrl: bool,
    pub is_alt: bool,
    pub is_shift: bool,
    pub key: u8,
}

pub const MENU_ITEM_SIZE: usize = 64;

/// C ABI `FuncItem` (PluginInterface.h).
#[repr(C)]
pub struct FuncItem {
    pub item_name: [u16; MENU_ITEM_SIZE],
    pub p_func: Option<unsafe extern "C" fn()>,
    pub cmd_id: i32,
    pub init2check: bool,
    pub p_sh_key: *mut ShortcutKey,
}

impl FuncItem {
    /// 构造一个菜单命令条目（UTF-16 名称，超长截断到 63 字符 + NUL）。
    pub fn new(name: &str, cmd_id: i32) -> Self {
        let mut item_name = [0u16; MENU_ITEM_SIZE];
        for (dst, ch) in item_name
            .iter_mut()
            .take(MENU_ITEM_SIZE - 1)
            .zip(name.encode_utf16())
        {
            *dst = ch;
        }
        Self {
            item_name,
            p_func: None,
            cmd_id,
            init2check: false,
            p_sh_key: std::ptr::null_mut(),
        }
    }

    pub fn name(&self) -> String {
        let end = self
            .item_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(MENU_ITEM_SIZE);
        String::from_utf16_lossy(&self.item_name[..end])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandEntry {
    pub name: String,
    pub cmd_id: i32,
    /// 插件内序号（供 NPPM_SETMENUITEMCHECK 等使用）。
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRecord {
    pub name: String,
    pub commands: Vec<CommandEntry>,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    EmptyName,
    EmptyCommands,
    DuplicateCmdId(i32),
    InvalidCmdId(i32),
    NotFound,
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PluginError::EmptyName => write!(f, "plugin name is empty"),
            PluginError::EmptyCommands => write!(f, "plugin exposes no FuncItem"),
            PluginError::DuplicateCmdId(id) => write!(f, "duplicate plugin command id {id}"),
            PluginError::InvalidCmdId(id) => write!(f, "invalid plugin command id {id}"),
            PluginError::NotFound => write!(f, "plugin or command not found"),
        }
    }
}

impl std::error::Error for PluginError {}

/// 插件宿主注册表：维护已加载插件、命令表与消息名查询。
#[derive(Debug, Default)]
pub struct PluginRegistry {
    plugins: Vec<PluginRecord>,
    by_cmd: BTreeMap<i32, (usize, usize)>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn plugins(&self) -> &[PluginRecord] {
        &self.plugins
    }

    /// 注册插件（等价 PluginsManager 对 getFuncsArray 结果的校验）。
    pub fn register(&mut self, name: &str, funcs: &[FuncItem]) -> Result<usize, PluginError> {
        if name.trim().is_empty() {
            return Err(PluginError::EmptyName);
        }
        if funcs.is_empty() {
            return Err(PluginError::EmptyCommands);
        }
        let mut commands = Vec::with_capacity(funcs.len());
        for (index, f) in funcs.iter().enumerate() {
            if f.cmd_id <= 0 {
                return Err(PluginError::InvalidCmdId(f.cmd_id));
            }
            if self.by_cmd.contains_key(&f.cmd_id) {
                return Err(PluginError::DuplicateCmdId(f.cmd_id));
            }
            commands.push(CommandEntry {
                name: f.name(),
                cmd_id: f.cmd_id,
                index,
            });
        }
        let plugin_idx = self.plugins.len();
        for (ci, c) in commands.iter().enumerate() {
            self.by_cmd.insert(c.cmd_id, (plugin_idx, ci));
        }
        self.plugins.push(PluginRecord {
            name: name.to_owned(),
            commands,
            enabled: true,
        });
        Ok(plugin_idx)
    }

    pub fn command(&self, cmd_id: i32) -> Option<(&PluginRecord, &CommandEntry)> {
        let &(pi, ci) = self.by_cmd.get(&cmd_id)?;
        let plugin = &self.plugins[pi];
        Some((plugin, &plugin.commands[ci]))
    }

    /// 模拟 NPPM_SETMENUITEMCHECK：切换插件命令勾选状态不做存储，仅校验命令存在。
    pub fn has_command(&self, cmd_id: i32) -> bool {
        self.by_cmd.contains_key(&cmd_id)
    }

    pub fn set_enabled(&mut self, name: &str, enabled: bool) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.name == name) {
            p.enabled = enabled;
            true
        } else {
            false
        }
    }

    pub fn active_command_count(&self) -> usize {
        self.plugins
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.commands.len())
            .sum()
    }
}

/// 消息名 → 数值（NPPM_* 与 NPPN_* 均可查）。
pub fn lookup_message(name: &str) -> Option<u32> {
    messages::ALL_NPPM
        .iter()
        .chain(messages::ALL_NPPN.iter())
        .find(|(n, _)| *n == name)
        .map(|(_, v)| *v)
}

#[cfg(windows)]
pub mod win32 {
    //! Windows DLL 插件宿主（与 PluginInterface.h C ABI 对齐）。
    //! 注意：该模块仅 `cfg(windows)` 编译，尚未在 Windows 真机验收（见验收状态表）。
    use super::{FuncItem, NppData, PluginError, PluginRegistry};
    use libloading::{Library, Symbol};
    use std::ffi::c_void;
    use std::path::Path;

    type PFuncSetInfo = unsafe extern "C" fn(NppData);
    type PFuncGetName = unsafe extern "C" fn() -> *const u16;
    type PFuncGetFuncsArray = unsafe extern "C" fn(*mut i32) -> *mut FuncItem;
    type PBENotified = unsafe extern "C" fn(*mut c_void);
    type PMessageProc = unsafe extern "C" fn(u32, usize, isize) -> isize;
    type PIsUnicode = unsafe extern "C" fn() -> i32;

    pub struct DllPlugin {
        _lib: Library,
        set_info: PFuncSetInfo,
        get_name: PFuncGetName,
        get_funcs_array: PFuncGetFuncsArray,
        be_notified: Option<PBENotified>,
        message_proc: Option<PMessageProc>,
        is_unicode: Option<PIsUnicode>,
    }

    impl DllPlugin {
        /// 加载插件 DLL 并校验必需导出（setInfo/getName/getFuncsArray）。
        pub unsafe fn load(path: &Path) -> Result<Self, PluginError> {
            let lib = Library::new(path).map_err(|_| PluginError::NotFound)?;
            let set_info: Symbol<PFuncSetInfo> =
                lib.get(b"setInfo\0").map_err(|_| PluginError::NotFound)?;
            let get_name: Symbol<PFuncGetName> =
                lib.get(b"getName\0").map_err(|_| PluginError::NotFound)?;
            let get_funcs_array: Symbol<PFuncGetFuncsArray> = lib
                .get(b"getFuncsArray\0")
                .map_err(|_| PluginError::NotFound)?;
            let set_info = *set_info;
            let get_name = *get_name;
            let get_funcs_array = *get_funcs_array;
            let be_notified = lib.get::<PBENotified>(b"beNotified\0").ok().map(|s| *s);
            let message_proc = lib.get::<PMessageProc>(b"messageProc\0").ok().map(|s| *s);
            let is_unicode = lib.get::<PIsUnicode>(b"isUnicode\0").ok().map(|s| *s);
            Ok(Self {
                _lib: lib,
                set_info,
                get_name,
                get_funcs_array,
                be_notified,
                message_proc,
                is_unicode,
            })
        }

        pub unsafe fn init(
            &self,
            data: NppData,
            registry: &mut PluginRegistry,
        ) -> Result<usize, PluginError> {
            (self.set_info)(data);
            let mut nb: i32 = 0;
            let arr = (self.get_funcs_array)(&mut nb);
            if arr.is_null() || nb <= 0 {
                return Err(PluginError::EmptyCommands);
            }
            let funcs = std::slice::from_raw_parts(arr, nb as usize);
            let name_ptr = (self.get_name)();
            let mut len = 0usize;
            if !name_ptr.is_null() {
                while *name_ptr.add(len) != 0 {
                    len += 1;
                }
            }
            let name = if len > 0 {
                let units = std::slice::from_raw_parts(name_ptr, len);
                String::from_utf16_lossy(units)
            } else {
                String::new()
            };
            registry.register(&name, funcs)
        }

        pub unsafe fn notify(&self, scn: *mut c_void) {
            if let Some(f) = self.be_notified {
                f(scn);
            }
        }

        pub unsafe fn message_proc(&self, msg: u32, wparam: usize, lparam: isize) -> isize {
            match self.message_proc {
                Some(f) => f(msg, wparam, lparam),
                None => 0,
            }
        }

        pub unsafe fn is_unicode(&self) -> bool {
            match self.is_unicode {
                Some(f) => f() != 0,
                None => true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_extracted_match_upstream_values() {
        // Notepad++ v8.9.9.1: NPPMSG = WM_USER(0x400) + 1000 = 2024
        assert_eq!(messages::NPPM_GETCURRENTSCINTILLA, 2028);
        assert_eq!(messages::NPPM_MENUCOMMAND, 2072);
        assert_eq!(messages::NPPM_SETMENUITEMCHECK, 2064);
        assert_eq!(messages::NPPN_READY, 1001);
        assert_eq!(messages::ALL_NPPM.len(), 118);
        assert_eq!(messages::ALL_NPPN.len(), 33);
        assert_eq!(lookup_message("NPPM_GETNPPVERSION"), Some(2074));
        assert_eq!(lookup_message("NPPN_FILEOPENED"), Some(1004));
        assert_eq!(lookup_message("NO_SUCH"), None);
    }

    #[test]
    fn funczitem_name_roundtrip_and_truncation() {
        let f = FuncItem::new("MIME Tools", 22000);
        assert_eq!(f.name(), "MIME Tools");
        assert_eq!(f.cmd_id, 22000);
        let long = "x".repeat(100);
        let f2 = FuncItem::new(&long, 1);
        assert_eq!(f2.name().len(), 63);
    }

    #[test]
    fn registry_register_lookup_and_validation() {
        let mut reg = PluginRegistry::new();
        let f1 = [
            FuncItem::new("Base64 Encode", 22001),
            FuncItem::new("Base64 Decode", 22002),
        ];
        let idx = reg.register("MIME Tools", &f1).unwrap();
        assert_eq!(idx, 0);
        let (p, c) = reg.command(22002).unwrap();
        assert_eq!(p.name, "MIME Tools");
        assert_eq!(c.name, "Base64 Decode");
        assert_eq!(c.index, 1);
        assert!(reg.has_command(22001));
        assert!(!reg.has_command(99999));
        // duplicate across plugins rejected
        let dup = [FuncItem::new("Clash", 22001)];
        assert_eq!(
            reg.register("Other", &dup).unwrap_err(),
            PluginError::DuplicateCmdId(22001)
        );
        assert_eq!(reg.register("", &f1).unwrap_err(), PluginError::EmptyName);
        assert_eq!(
            reg.register("Empty", &[]).unwrap_err(),
            PluginError::EmptyCommands
        );
        let bad = [FuncItem::new("Bad", 0)];
        assert_eq!(
            reg.register("BadPlugin", &bad).unwrap_err(),
            PluginError::InvalidCmdId(0)
        );
        assert_eq!(reg.active_command_count(), 2);
        assert!(reg.set_enabled("MIME Tools", false));
        assert_eq!(reg.active_command_count(), 0);
        assert!(!reg.set_enabled("nope", true));
    }
}
