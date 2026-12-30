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
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn ExitProcess(code: u32) -> !;
        fn TerminateProcess(h: *mut c_void, code: u32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(wc: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32, class_name: *const u16, window_name: *const u16, style: u32,
            x: i32, y: i32, w: i32, h: i32, parent: *mut c_void,
            menu: *mut c_void, instance: *mut c_void, param: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wp: usize, lp: isize) -> isize;
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
    }

    const NPPM_GETCURRENTSCINTILLA: u32 = 0x400 + 1000 + 4;
    const NPPM_GETPLUGINSCONFIGDIR: u32 = 0x400 + 1000 + 46;
    const NPPM_GETNPPVERSION: u32 = 0x400 + 1000 + 50;
    const NPPM_GETNPPDIRECTORY: u32 = 0x400 + 3000 + 7;

    static PROBE_CFG_DIR: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    static PROBE_NPP_DIR: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();

    unsafe fn write_wide_buf(ptr: *mut u16, len: usize, s: &[u16]) {
        if ptr.is_null() || len == 0 {
            return;
        }
        let n = (s.len()).min(len - 1);
        for i in 0..n {
            *ptr.add(i) = s[i];
        }
        *ptr.add(n) = 0;
    }

    unsafe extern "system" fn probe_wnd_proc(
        hwnd: *mut c_void, msg: u32, wp: usize, lp: isize,
    ) -> isize {
        match msg {
            NPPM_GETCURRENTSCINTILLA => {
                if lp != 0 {
                    *(lp as *mut i32) = 0;
                }
                1
            }
            NPPM_GETNPPVERSION => ((8u32 << 16) | 9u32) as isize,
            NPPM_GETPLUGINSCONFIGDIR => {
                if let Some(d) = PROBE_CFG_DIR.get() {
                    write_wide_buf(lp as *mut u16, wp, d);
                    1
                } else {
                    0
                }
            }
            NPPM_GETNPPDIRECTORY => {
                if let Some(d) = PROBE_NPP_DIR.get() {
                    write_wide_buf(lp as *mut u16, wp, d);
                    1
                } else {
                    0
                }
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    unsafe fn make_probe_window() -> *mut c_void {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let cfg = dir.join("plugin-config");
        let _ = std::fs::create_dir_all(&cfg);
        let to_wide = |p: &Path| -> Vec<u16> {
            p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
        };
        let cfg_w = to_wide(&cfg);
        let npp_w = to_wide(&dir);
        let _ = PROBE_CFG_DIR.set(cfg_w.clone());
        let _ = PROBE_NPP_DIR.set(npp_w);
        let cls: Vec<u16> = "RNppPluginProbe".encode_utf16().chain(std::iter::once(0)).collect();
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WndClassW {
            style: 0,
            wnd_proc: Some(probe_wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: cls.as_ptr(),
        };
        let _ = RegisterClassW(&wc);
        let title: Vec<u16> = "RNpp".encode_utf16().chain(std::iter::once(0)).collect();
        CreateWindowExW(
            0, cls.as_ptr(), title.as_ptr(), 0, 0, 0, 800, 600,
            std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null_mut(),
        )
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

        // 真实 Notepad++ 会传主窗口与两个 Scintilla 句柄。探针创建隐藏窗口并应答
        // 基础 NPPM 查询，避免插件在 setInfo 阶段因空路径抛异常。
        let hwnd = make_probe_window();
        let npp = if hwnd.is_null() { std::ptr::null_mut() } else { hwnd };
        set_info(NppData {
            npp,
            scintilla_main: npp,
            scintilla_second: npp,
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
        let code = if all_ok { 0 } else { 1 };
        // 插件可能创建线程或挂接退出流程阻塞退出；探针完成输出后直接终止进程。
        use std::io::Write;
        let _ = std::io::stdout().flush();
        unsafe {
            TerminateProcess(GetCurrentProcess(), code as u32);
            ExitProcess(code as u32)
        }
    }
}