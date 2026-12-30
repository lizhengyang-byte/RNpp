//! `rnpp-plugin-host` — 在真实 Windows 上加载 Notepad++ 插件 DLL 并校验 ABI 的探针。
//!
//! 用法：`rnpp-plugin-host <plugin.dll> [more.dll ...]`
//! 输出（TSV）：`RESULT <load> <name> <exports> <funcs> <detail> <file>`
//! 退出码：任一插件通过为 0，否则 1。零第三方依赖，仅 kernel32。
//!
//! 单进程只加载给定 DLL：若某插件在本宿主内崩溃，由外层脚本按进程分别记录，
//! 不会影响其他插件的判定。

#[cfg(windows)]
fn main() {
    std::process::exit(imp::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("rnpp-plugin-host is a Windows-only probe (loads real PE plugin DLLs)");
    std::process::exit(2);
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[repr(C)]
    struct NppData {
        npp: *mut c_void,
        scintilla_main: *mut c_void,
        scintilla_second: *mut c_void,
    }
    #[repr(C)]
    struct ShortcutKey {
        is_ctrl: bool,
        is_alt: bool,
        is_shift: bool,
        key: u8,
    }
    #[repr(C)]
    struct FuncItem {
        item_name: [u16; 64],
        pfunc: *mut c_void,
        cmd_id: i32,
        init2check: bool,
        pshkey: *mut ShortcutKey,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
        fn GetLastError() -> u32;
        fn FreeLibrary(m: *mut c_void) -> i32;
    }

    type FnSetInfo = unsafe extern "C" fn(NppData);
    type FnGetName = unsafe extern "C" fn() -> *const u16;
    type FnGetFuncs = unsafe extern "C" fn(*mut i32) -> *mut FuncItem;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn read_wstr(p: *const u16, max: usize) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut units = Vec::new();
        for i in 0..max {
            let c = unsafe { *p.add(i) };
            if c == 0 {
                break;
            }
            units.push(c);
        }
        String::from_utf16_lossy(&units)
    }

    unsafe fn sym(m: *mut c_void, name: &[u8]) -> Option<*mut c_void> {
        let p = GetProcAddress(m, name.as_ptr());
        if p.is_null() {
            None
        } else {
            Some(p)
        }
    }

    fn sanitize(s: &str) -> String {
        s.replace('\t', " ").replace('\n', " ").replace('\r', " ")
    }

    struct Outcome {
        load: bool,
        exports: bool,
        name: String,
        funcs: i32,
        detail: String,
    }

    unsafe fn probe(path: &Path) -> Outcome {
        let w = wide(path);
        let h = LoadLibraryW(w.as_ptr());
        if h.is_null() {
            return Outcome {
                load: false,
                exports: false,
                name: String::new(),
                funcs: 0,
                detail: format!("LoadLibrary failed gle={}", GetLastError()),
            };
        }
        let p_set = sym(h, b"setInfo\0");
        let p_name = sym(h, b"getName\0");
        let p_funcs = sym(h, b"getFuncsArray\0");
        let p_be = sym(h, b"beNotified\0");
        let p_mp = sym(h, b"messageProc\0");
        let p_uni = sym(h, b"isUnicode\0");
        if p_set.is_none() || p_name.is_none() || p_funcs.is_none() {
            FreeLibrary(h);
            return Outcome {
                load: true,
                exports: false,
                name: String::new(),
                funcs: 0,
                detail: "missing export setInfo/getName/getFuncsArray".into(),
            };
        }
        let set_info: FnSetInfo = std::mem::transmute(p_set.unwrap());
        let get_name: FnGetName = std::mem::transmute(p_name.unwrap());
        let get_funcs: FnGetFuncs = std::mem::transmute(p_funcs.unwrap());

        // 真实 Notepad++ 会传主窗口与两个 Scintilla 句柄；此处传空句柄，
        // 插件若只在 setInfo 保存句柄则正常。
        set_info(NppData {
            npp: std::ptr::null_mut(),
            scintilla_main: std::ptr::null_mut(),
            scintilla_second: std::ptr::null_mut(),
        });
        let name = read_wstr(get_name(), 128);
        let mut nb: i32 = 0;
        let arr = get_funcs(&mut nb);
        let mut cmd_names = Vec::new();
        if !arr.is_null() && nb > 0 && nb <= 256 {
            for i in 0..nb as usize {
                let f = &*arr.add(i);
                let cn = read_wstr(f.item_name.as_ptr(), 64);
                if !cn.is_empty() {
                    cmd_names.push(cn);
                }
            }
        }
        let unicode = if p_uni.is_some() {
            let f: unsafe extern "C" fn() -> i32 = std::mem::transmute(p_uni.unwrap());
            f() != 0
        } else {
            true
        };
        let detail = format!(
            "unicode={unicode} beNotified={} messageProc={} cmds=[{}]",
            p_be.is_some(),
            p_mp.is_some(),
            sanitize(&cmd_names.join(", "))
        );
        // 故意不 FreeLibrary：与 Notepad++ 退出时一致，进程退出即释放。
        Outcome {
            load: true,
            exports: !name.is_empty() && !arr.is_null() && nb > 0,
            name,
            funcs: if arr.is_null() { 0 } else { nb },
            detail,
        }
    }

    pub fn run() -> i32 {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.is_empty() {
            eprintln!("usage: rnpp-plugin-host <plugin.dll> [...]");
            return 2;
        }
        let mut all_ok = true;
        for a in &args {
            let p = Path::new(a);
            let out = unsafe { probe(p) };
            let file = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ok = out.load && out.exports;
            all_ok &= ok;
            println!(
                "RESULT\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                if out.load { 1 } else { 0 },
                if ok { 1 } else { 0 },
                out.funcs,
                sanitize(&out.name),
                sanitize(&out.detail),
                file,
                if ok { "PASS" } else { "FAIL" }
            );
        }
        if all_ok {
            0
        } else {
            1
        }
    }
}