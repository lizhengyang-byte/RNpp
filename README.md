# RNpp

**A full Rust rewrite of Notepad++ v8.9.9.1 — modern, self-drawn UI, Windows x64/x86/ARM64.**

非官方项目，与 Notepad++ 作者及社区无关联。Notepad++ 是 Don HO 的 GPL-3.0 开源项目；本仓库为其功能的 Rust 全量复刻。

## Status / 状态

- Phase P0 (baseline freeze) — **passed / 已通过** (2026-12-30)
- P1 (partial, 2026-12-30): core crates implemented & tested (npp-doc, npp-edit, npp-search, npp-lexers 12 langs, npp-config subset, npp-ui tokens, rnpp-cli) — 49 tests green on Linux; Windows shell/renderer NOT started
- Next: P1 remainder — Win32 host + Direct2D/DirectWrite renderer + widget toolkit, IME/TSF/UIA, then P2

## Baseline / 基线

- Upstream: `notepad-plus-plus/notepad-plus-plus` tag `v8.9.9.1` (`066c93ac`)
- Scale: 273,284 lines C++ (PowerEditor 145,702 / Scintilla 49,361 / Lexilla 78,221)
- 96 languages, 531 `IDM_*` macros, 96 localization files, 1,035 English UI strings

See `docs/RNpp-Rust复刻方案_v1.1.md` and `docs/baseline/P0基线报告.md`.

## License / 许可证

**GPL-3.0** (required: RNpp is a derivative work of the GPL-3.0 Notepad++ project).
Scintilla / Lexilla are distributed under the HPND permissive license; see `NOTICE`.

## Layout

```
docs/          plan, baseline inventory
tools/         baseline extraction scripts
```

## Reproduce baseline

```
git clone --depth 1 --branch v8.9.9.1 https://github.com/notepad-plus-plus/notepad-plus-plus.git upstream
python3 tools/baseline/extract_baseline.py upstream docs/baseline
```
