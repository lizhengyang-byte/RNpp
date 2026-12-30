//! RNpp 图形外壳入口。Windows 上进入自绘 Win32 宿主消息循环；
//! 非 Windows 平台仅提示（GUI 交付目标为 Windows x64/x86/ARM64）。

fn main() {
    #[cfg(windows)]
    {
        let dark = std::env::args().any(|a| a == "--dark");
        if let Err(e) = rnpp_shell::win32::run(dark) {
            eprintln!("rnpp-gui: {e}");
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        let state = rnpp_shell::state::ShellState::new();
        let cmds = rnpp_shell::render::render_shell(&state, 1280, 800, 1.0, false);
        eprintln!(
            "rnpp-gui: the self-drawn Win32 shell is Windows-only; on this host use `rnpp` CLI (cargo run -p rnpp-cli). [headless render ok: {} draw cmds]",
            cmds.len()
        );
    }
}
