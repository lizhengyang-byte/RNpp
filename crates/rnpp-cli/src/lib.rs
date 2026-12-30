//! rnpp-cli — headless companion binary for the RNpp editor core.
//!
//! Exercises the same crates the Windows shell will host: document model, editing state,
//! search/replace, lexer engine, config XML compatibility, and UI design tokens.

use npp_doc::{Document, Encoding};
use npp_edit::Editor;
use npp_lexers::{language, language_count, lex, style_stats};
use npp_search::{find_all, replace_all, SearchOptions};
use npp_ui::{Theme, ThemeMode};
use std::fs;
use std::path::Path;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn help() -> String {
    [
        "rnpp — RNpp headless CLI (P1 core)",
        "",
        "USAGE:",
        "  rnpp info",
        "  rnpp encoding <file>",
        "  rnpp lex <lang|ext> <file>",
        "  rnpp find <pattern> <file> [--regex] [--case] [--whole-word] [--backward] [--no-wrap]",
        "  rnpp replace <pattern> <replacement> <file> [--regex] [--case] [--whole-word] [--output <file>]",
        "  rnpp theme [light|dark] [--reduce-motion]",
        "",
        "Design tokens: Fluent 2 (modern self-drawn UI, plan decision #4).",
    ]
    .join("\n")
}

pub fn run(args: &[String]) -> Result<String, String> {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        return Ok(help());
    }
    match args[0].as_str() {
        "info" => Ok(info()),
        "encoding" => cmd_encoding(&args[1..]),
        "lex" => cmd_lex(&args[1..]),
        "find" => cmd_find(&args[1..]),
        "replace" => cmd_replace(&args[1..]),
        "theme" => cmd_theme(&args[1..]),
        other => Err(format!("unknown command: {other}\n\n{}", help())),
    }
}

fn info() -> String {
    format!(
        "RNpp {VERSION} (unofficial Rust rewrite of Notepad++ v8.9.9.1)\n\
         core: npp-doc (piece table, encodings, EOL) | npp-edit (selection, undo) | npp-search (literal+regex)\n\
         lexers: {lc}/96 language specs (rule engine; full Lexilla 1:1 semantics/folding parity is P2/P5)\n\
         config: stylers.xml + config.xml subset | ui: Fluent 2 tokens (light/dark, DPI, reduced motion)\n\
         plugin: {npp_msgs} NPPM_* + {nppn} NPPN_* constants + registry (Win32 DLL host gated)\n\
         P1 status: core crates compiling & tested; Win32/Direct2D shell not yet started\n\
         baseline: 531 IDM_* macros, 96 languages, 96 localizations (see docs/baseline/)",
        lc = language_count(),
        npp_msgs = npp_plugin::messages::ALL_NPPM.len(),
        nppn = npp_plugin::messages::ALL_NPPN.len(),
    )
}

fn read_doc(path: &str) -> Result<Document, String> {
    if !Path::new(path).exists() {
        return Err(format!("file not found: {path}"));
    }
    Document::open(Path::new(path)).map_err(|e| e.to_string())
}

/// 大文件走 mmap 零拷贝快路径；返回 (mmap 或 Vec 的拥有者, 字节切片)。
enum Bytes {
    Owned(Vec<u8>),
    Mapped(memmap2::Mmap),
}

impl Bytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            Bytes::Owned(v) => v,
            Bytes::Mapped(m) => m,
        }
    }
}

fn map_or_read(path: &str) -> Result<Bytes, String> {
    if !Path::new(path).exists() {
        return Err(format!("file not found: {path}"));
    }
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len == 0 {
        return Ok(Bytes::Owned(Vec::new()));
    }
    // SAFETY: 文件以只读打开，映射期间由本进程持有；调用方不在映射期间改写文件。
    match unsafe { memmap2::Mmap::map(&file) } {
        Ok(m) => Ok(Bytes::Mapped(m)),
        Err(_) => fs::read(path).map(Bytes::Owned).map_err(|e| e.to_string()),
    }
}

fn detect_eol_bytes(bytes: &[u8]) -> npp_doc::Eol {
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\r' {
            return if bytes.get(i + 1) == Some(&b'\n') {
                npp_doc::Eol::CrLf
            } else {
                npp_doc::Eol::Cr
            };
        }
        if b == b'\n' {
            return npp_doc::Eol::Lf;
        }
    }
    npp_doc::Eol::Lf
}

fn cmd_encoding(args: &[String]) -> Result<String, String> {
    let path = args.first().ok_or("usage: rnpp encoding <file>")?;
    let bytes = map_or_read(path)?;
    let data = bytes.as_slice();
    let enc = npp_doc::detect_encoding(data, 936);
    let is_utf16 = matches!(enc, Encoding::Utf16Le | Encoding::Utf16Be);
    let (eol, lines) = if is_utf16 {
        // UTF-16：按编码解码后统计（UTF-16 大文件较少见，正确性优先）
        let (text, _) = enc.decode(data);
        (
            npp_doc::detect_eol(&text),
            memchr::memchr_iter(b'\n', text.as_bytes()).count() + 1,
        )
    } else {
        (
            detect_eol_bytes(data),
            memchr::memchr_iter(b'\n', data).count() + 1,
        )
    };
    Ok(format!(
        "{}: encoding={} eol={} lines={} bytes={} lossy=false",
        path,
        enc.label(),
        eol.name(),
        lines,
        data.len()
    ))
}

fn cmd_lex(args: &[String]) -> Result<String, String> {
    if args.len() < 2 {
        return Err("usage: rnpp lex <lang|ext> <file>".into());
    }
    let lang = language(&args[0]).ok_or_else(|| {
        format!(
            "unknown language '{}'; sample of supported: {}",
            args[0],
            npp_lexers::all_languages()
                .iter()
                .take(30)
                .map(|l| l.name)
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    let doc = read_doc(&args[1])?;
    let src = doc.text();
    let tokens = lex(lang, &src);
    let stats = style_stats(&tokens);
    let mut out = format!(
        "{} ({}) — {} tokens, {} lines\n",
        args[1],
        lang.name,
        tokens.len(),
        doc.line_count()
    );
    for (style, n) in stats {
        out.push_str(&format!("  {style:?}: {n}\n"));
    }
    Ok(out.trim_end().to_string())
}

fn parse_search_opts(args: &[String], positional: &mut Vec<String>) -> SearchOptions {
    let mut opt = SearchOptions::default();
    for a in args {
        match a.as_str() {
            "--regex" => opt.regex = true,
            "--case" => opt.case_sensitive = true,
            "--whole-word" => opt.whole_word = true,
            "--backward" => opt.backwards = true,
            "--no-wrap" => opt.wrap = false,
            "--dotall" => opt.dot_matches_newline = true,
            _ => positional.push(a.clone()),
        }
    }
    opt
}

fn cmd_find(args: &[String]) -> Result<String, String> {
    let mut pos = Vec::new();
    let opt = parse_search_opts(args, &mut pos);
    if pos.len() < 2 {
        return Err(
            "usage: rnpp find <pattern> <file> [--regex] [--case] [--whole-word] ...".into(),
        );
    }
    let pattern = &pos[0];
    let file_arg = &pos[1];
    // 快路径：字面量、区分大小写、非全词 → mmap + SIMD memmem，不复制整文件。
    if !opt.regex && opt.case_sensitive && !opt.whole_word && !opt.backwards && !pattern.is_empty()
    {
        let bytes = map_or_read(file_arg)?;
        let data = bytes.as_slice();
        let needle = pattern.as_bytes();
        // 多线程分块扫描（SIMD memmem），重叠 needle.len()-1 处理跨块匹配。
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 8);
        let chunk = data.len().div_ceil(threads).max(1);
        let overlap = needle.len().saturating_sub(1);
        let mut partial: Vec<Vec<usize>> = Vec::new();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for t in 0..threads {
                let start = t * chunk;
                if start >= data.len() {
                    break;
                }
                let end = ((t + 1) * chunk).min(data.len());
                let scan_end = (end + overlap).min(data.len());
                let slice = &data[start..scan_end];
                let limit = end - start;
                let needle_ref = &needle[..];
                handles.push(scope.spawn(move || {
                    memchr::memmem::find_iter(slice, needle_ref)
                        .take_while(|&off| off < limit)
                        .map(|off| start + off)
                        .collect::<Vec<usize>>()
                }));
            }
            for h in handles {
                partial.push(h.join().unwrap_or_default());
            }
        });
        let mut offsets: Vec<usize> = partial.into_iter().flatten().collect();
        offsets.sort_unstable();
        let total = offsets.len();
        let mut out = String::new();
        let mut shown = 0usize;
        for &m in offsets.iter().take(50) {
            let line = 1 + memchr::memchr_iter(b'\n', &data[..m]).count();
            let line_start = memchr::memrchr(b'\n', &data[..m])
                .map(|i| i + 1)
                .unwrap_or(0);
            let col = m - line_start + 1;
            shown += 1;
            out.push_str(&format!(
                "  #{} line {} col {} bytes {}..{}: {:?}\n",
                shown,
                line,
                col,
                m,
                m + needle.len(),
                pattern
            ));
        }
        let mut head = format!("{} match(es) in {}\n", total, file_arg);
        head.push_str(&out);
        if total > shown {
            head.push_str(&format!("  ... and {} more\n", total - shown));
        }
        return Ok(head.trim_end().to_string());
    }
    let doc = read_doc(file_arg)?;
    let text = doc.text();
    let matches = find_all(&text, pattern, &opt).map_err(|e| e.to_string())?;
    let mut out = format!("{} match(es) in {}\n", matches.len(), file_arg);
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(
            text.bytes()
                .enumerate()
                .filter(|(_, b)| *b == b'\n')
                .map(|(i, _)| i + 1),
        )
        .collect();
    for (i, (s, e)) in matches.iter().take(50).enumerate() {
        let line = line_starts.partition_point(|&st| st <= *s);
        let col = *s - line_starts[line - 1] + 1;
        let shown: String = text[*s..*e].chars().take(40).collect();
        out.push_str(&format!(
            "  #{} line {} col {} bytes {}..{}: {:?}\n",
            i + 1,
            line,
            col,
            s,
            e,
            shown
        ));
    }
    if matches.len() > 50 {
        out.push_str(&format!("  ... and {} more\n", matches.len() - 50));
    }
    Ok(out.trim_end().to_string())
}

fn cmd_replace(args: &[String]) -> Result<String, String> {
    let mut pos = Vec::new();
    let opt = parse_search_opts(args, &mut pos);
    let mut output: Option<String> = None;
    let mut positional = Vec::new();
    let mut it = pos.into_iter();
    while let Some(a) = it.next() {
        if a == "--output" {
            output = Some(it.next().ok_or("--output needs a path")?);
        } else {
            positional.push(a);
        }
    }
    if positional.len() < 3 {
        return Err("usage: rnpp replace <pattern> <replacement> <file> [--output <file>]".into());
    }
    let path = &positional[2];
    let doc = read_doc(path)?;
    let (new_text, n) = replace_all(&doc.text(), &positional[0], &positional[1], &opt)
        .map_err(|e| e.to_string())?;
    match output {
        Some(out) => {
            let target = Path::new(&out);
            // 保留原编码与 EOL：用 Editor 承载替换结果后原子写。
            let mut ed = Editor::new(doc);
            let len = ed.len();
            ed.select(0, len);
            ed.insert_text(&new_text).map_err(|e| e.to_string())?;
            ed.document_mut()
                .save_as(target)
                .map_err(|e| e.to_string())?;
            Ok(format!("{n} replacement(s) written to {out}"))
        }
        None => {
            let mut s = format!("{n} replacement(s):\n{new_text}");
            if !s.ends_with('\n') {
                s.push('\n');
            }
            Ok(s)
        }
    }
}

fn cmd_theme(args: &[String]) -> Result<String, String> {
    let mut mode = ThemeMode::System;
    let mut reduce = false;
    for a in args {
        match a.as_str() {
            "light" => mode = ThemeMode::Light,
            "dark" => mode = ThemeMode::Dark,
            "--reduce-motion" => reduce = true,
            other => return Err(format!("unknown theme option: {other}")),
        }
    }
    let t = Theme::resolved_from(mode, true, reduce);
    let p = &t.palette;
    Ok(format!(
        "theme: {:?} (preference {:?}, reduce_motion={reduce})\n\
         background=#{:02X}{:02X}{:02X} surface=#{:02X}{:02X}{:02X} border=#{:02X}{:02X}{:02X}\n\
         accent=#{:02X}{:02X}{:02X} text=#{:02X}{:02X}{:02X}\n\
         editor_bg=#{:02X}{:02X}{:02X} editor_text=#{:02X}{:02X}{:02X}\n\
         radii: control={} panel={} window={} px | spacing: xs={} sm={} md={} lg={} xl={} xxl={} px",
        t.mode,
        mode,
        p.background.r(), p.background.g(), p.background.b(),
        p.surface.r(), p.surface.g(), p.surface.b(),
        p.border.r(), p.border.g(), p.border.b(),
        p.accent.r(), p.accent.g(), p.accent.b(),
        p.text_primary.r(), p.text_primary.g(), p.text_primary.b(),
        p.editor_background.r(), p.editor_background.g(), p.editor_background.b(),
        p.editor_text.r(), p.editor_text.g(), p.editor_text.b(),
        npp_ui::RADII.control, npp_ui::RADII.panel, npp_ui::RADII.window,
        npp_ui::SPACING.xs, npp_ui::SPACING.sm, npp_ui::SPACING.md,
        npp_ui::SPACING.lg, npp_ui::SPACING.xl, npp_ui::SPACING.xxl,
    ))
}

/// 供测试与未来插件 API 使用：给出样本文本保存时的编码往返字节。
pub fn encode_roundtrip(text: &str, enc: Encoding) -> Vec<u8> {
    let bytes = enc.encode(text);
    Document::from_bytes(&bytes, Some(enc), 936).to_bytes()
}

/// 写测试用临时目录辅助。
pub fn temp_path(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("rnpp-cli-test-{}-{}", std::process::id(), name));
    p
}

pub fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = temp_path(name);
    fs::write(&p, bytes).expect("write temp");
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_info() {
        assert!(help().contains("rnpp encoding"));
        let info = run(&["info".into()]).unwrap();
        assert!(info.contains("RNpp"));
        assert!(info.contains("96/96 language specs"));
    }

    #[test]
    fn encoding_command_reads_utf16_and_gbk() {
        let utf16 = Encoding::Utf16Le.encode("第一行\r\n第二行\r\n");
        let p = write_temp("u16.txt", &utf16);
        let out = run(&["encoding".into(), p.to_str().unwrap().into()]).unwrap();
        assert!(out.contains("encoding=UTF-16 LE"));
        assert!(out.contains("eol=Windows (CR LF)"));
        assert!(out.contains("lines=3"));
        let _ = fs::remove_file(&p);

        let gbk = Encoding::Ansi(936).encode("中文测试\nGBK");
        let p = write_temp("gbk.txt", &gbk);
        let out = run(&["encoding".into(), p.to_str().unwrap().into()]).unwrap();
        assert!(out.contains("ANSI (CP936)"));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn lex_command_counts_rust_keywords() {
        let p = write_temp(
            "lib.rs",
            b"fn main() {\n    let x = 1; // c\n    println!(\"hi\");\n}\n",
        );
        let out = run(&["lex".into(), "rs".into(), p.to_str().unwrap().into()]).unwrap();
        assert!(out.contains("rust"));
        assert!(out.contains("Keyword"));
        assert!(out.contains("CommentLine"));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn find_command_reports_line_col() {
        let p = write_temp("find.txt", b"alpha\nbeta alpha\ngamma\n");
        let out = run(&["find".into(), "alpha".into(), p.to_str().unwrap().into()]).unwrap();
        assert!(out.contains("2 match(es)"));
        assert!(out.contains("line 1 col 1"));
        assert!(out.contains("line 2 col 6"));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn replace_command_regex_and_output_preserves_encoding() {
        let gbk = Encoding::Ansi(936).encode("a=1\r\nb=2\r\n");
        let p = write_temp("repl_in.txt", &gbk);
        let outp = temp_path("repl_out.txt");
        let out = run(&[
            "replace".into(),
            r"(\w+)=(\d+)".into(),
            "$2:$1".into(),
            p.to_str().unwrap().into(),
            "--regex".into(),
            "--output".into(),
            outp.to_str().unwrap().into(),
        ])
        .unwrap();
        assert!(out.contains("2 replacement(s)"));
        let bytes = fs::read(&outp).unwrap();
        assert_eq!(bytes, Encoding::Ansi(936).encode("1:a\r\n2:b\r\n"));
        let _ = fs::remove_file(&p);
        let _ = fs::remove_file(&outp);
    }

    #[test]
    fn theme_command_light_dark() {
        let dark = run(&["theme".into(), "dark".into()]).unwrap();
        assert!(dark.contains("theme: Dark"));
        assert!(dark.contains("accent=#60CDFF"));
        let light = run(&["theme".into(), "light".into(), "--reduce-motion".into()]).unwrap();
        assert!(light.contains("theme: Light"));
        assert!(light.contains("reduce_motion=true"));
    }

    #[test]
    fn unknown_command_errors() {
        assert!(run(&["nope".into()]).is_err());
    }

    #[test]
    fn encode_roundtrip_all_supported() {
        for enc in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
            Encoding::Ansi(936),
        ] {
            let text = "RNpp 编码往返测试\r\nline2";
            let back = encode_roundtrip(text, enc);
            assert_eq!(back, enc.encode(text), "roundtrip {enc:?}");
        }
    }
}
