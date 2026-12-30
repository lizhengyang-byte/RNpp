//! npp-doc — document model for RNpp.
//!
//! Design (see plan §2.2):
//! - Internal text is UTF-8 stored in a byte-oriented piece table (orig + add buffers).
//! - File encoding is a boundary concern: decode on load, encode on save, preserving BOM.
//! - EOL style (LF / CRLF / CR) is detected and converted at save time.
//!
//! Notepad++ v8.9.9.1 semantics replicated here:
//! - encoding detection order: BOM -> valid UTF-8 -> ANSI code page (default 936 on zh-Windows)
//! - UTF-8-BOM / UTF-16LE-BE BOM round-trip byte-identical without edits

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eol {
    Lf,
    CrLf,
    Cr,
}

impl Eol {
    pub fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Eol::Lf => "Unix (LF)",
            Eol::CrLf => "Windows (CR LF)",
            Eol::Cr => "Macintosh (CR)",
        }
    }
}

/// File encoding. `Ansi(cp)` is a Windows code page number (936, 950, 932, 949, 1252...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Ansi(u16),
}

impl Encoding {
    pub fn label(self) -> String {
        match self {
            Encoding::Utf8 => "UTF-8".into(),
            Encoding::Utf8Bom => "UTF-8-BOM".into(),
            Encoding::Utf16Le => "UTF-16 LE".into(),
            Encoding::Utf16Be => "UTF-16 BE".into(),
            Encoding::Ansi(cp) => format!("ANSI (CP{cp})"),
        }
    }

    fn ansi_encoding(cp: u16) -> &'static encoding_rs::Encoding {
        match cp {
            936 => encoding_rs::GBK,
            950 => encoding_rs::BIG5,
            932 => encoding_rs::SHIFT_JIS,
            949 => encoding_rs::EUC_KR,
            1250 => encoding_rs::WINDOWS_1250,
            1251 => encoding_rs::WINDOWS_1251,
            1252 => encoding_rs::WINDOWS_1252,
            1253 => encoding_rs::WINDOWS_1253,
            1254 => encoding_rs::WINDOWS_1254,
            1255 => encoding_rs::WINDOWS_1255,
            1256 => encoding_rs::WINDOWS_1256,
            1257 => encoding_rs::WINDOWS_1257,
            1258 => encoding_rs::WINDOWS_1258,
            874 => encoding_rs::WINDOWS_874,
            _ => encoding_rs::GBK,
        }
    }

    /// 解析用户输入：utf8/utf-8-bom/utf16le/utf16be/ansi:<cp> 或 gbk/big5/1252...
    pub fn parse(s: &str) -> Option<Encoding> {
        let t = s.trim().to_ascii_lowercase();
        match t.as_str() {
            "utf8" | "utf-8" => Some(Encoding::Utf8),
            "utf8bom" | "utf-8-bom" | "utf8-bom" => Some(Encoding::Utf8Bom),
            "utf16le" | "utf-16le" | "ucs2" | "ucs-2" => Some(Encoding::Utf16Le),
            "utf16be" | "utf-16be" => Some(Encoding::Utf16Be),
            "gbk" | "gb2312" | "gb18030" | "936" | "ansi:936" => Some(Encoding::Ansi(936)),
            "big5" | "950" | "ansi:950" => Some(Encoding::Ansi(950)),
            "shift_jis" | "sjis" | "932" | "ansi:932" => Some(Encoding::Ansi(932)),
            "euc-kr" | "949" | "ansi:949" => Some(Encoding::Ansi(949)),
            "windows-1252" | "1252" | "ansi:1252" => Some(Encoding::Ansi(1252)),
            "windows-1251" | "1251" | "ansi:1251" => Some(Encoding::Ansi(1251)),
            "windows-1250" | "1250" | "ansi:1250" => Some(Encoding::Ansi(1250)),
            _ => t
                .strip_prefix("ansi:")
                .or_else(|| t.strip_prefix("cp"))
                .and_then(|n| n.parse::<u16>().ok())
                .map(Encoding::Ansi),
        }
    }

    /// 解码字节到 UTF-8 文本，返回 (文本, 是否发生替换字符)。
    pub fn decode(self, bytes: &[u8]) -> (String, bool) {
        match self {
            Encoding::Utf8 => {
                if let Ok(s) = std::str::from_utf8(bytes) {
                    (s.to_owned(), false)
                } else {
                    (String::from_utf8_lossy(bytes).into_owned(), true)
                }
            }
            Encoding::Utf8Bom => {
                let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
                let (s, had) = Self::Utf8.decode(body);
                (s, had)
            }
            Encoding::Utf16Le => {
                let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
                let units: Vec<u16> = body
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let had_err = body.len() % 2 != 0;
                match String::from_utf16(&units) {
                    Ok(s) => (s, had_err),
                    Err(_) => (String::from_utf16_lossy(&units), true),
                }
            }
            Encoding::Utf16Be => {
                let body = bytes.strip_prefix(&[0xFE, 0xFF]).unwrap_or(bytes);
                let units: Vec<u16> = body
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                let had_err = body.len() % 2 != 0;
                match String::from_utf16(&units) {
                    Ok(s) => (s, had_err),
                    Err(_) => (String::from_utf16_lossy(&units), true),
                }
            }
            Encoding::Ansi(cp) => {
                let (cow, _enc, had_errors) = Self::ansi_encoding(cp).decode(bytes);
                (cow.into_owned(), had_errors)
            }
        }
    }

    /// 编码 UTF-8 文本为文件字节（含 BOM）。
    pub fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Encoding::Utf8 => text.as_bytes().to_vec(),
            Encoding::Utf8Bom => {
                let mut v = vec![0xEF, 0xBB, 0xBF];
                v.extend_from_slice(text.as_bytes());
                v
            }
            Encoding::Utf16Le => {
                let mut v = vec![0xFF, 0xFE];
                for u in text.encode_utf16() {
                    v.extend_from_slice(&u.to_le_bytes());
                }
                v
            }
            Encoding::Utf16Be => {
                let mut v = vec![0xFE, 0xFF];
                for u in text.encode_utf16() {
                    v.extend_from_slice(&u.to_be_bytes());
                }
                v
            }
            Encoding::Ansi(cp) => {
                let (cow, _, _) = Self::ansi_encoding(cp).encode(text);
                cow.into_owned()
            }
        }
    }
}

/// 编码探测：BOM → 合法 UTF-8 → ANSI(default_cp)。与 Notepad++ 判定顺序一致。
pub fn detect_encoding(bytes: &[u8], default_ansi_cp: u16) -> Encoding {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Encoding::Utf8Bom;
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Encoding::Utf16Le;
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return Encoding::Utf16Be;
    }
    if std::str::from_utf8(bytes).is_ok() {
        return Encoding::Utf8;
    }
    Encoding::Ansi(default_ansi_cp)
}

pub fn detect_eol(text: &str) -> Eol {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\r' {
            return if i + 1 < b.len() && b[i + 1] == b'\n' {
                Eol::CrLf
            } else {
                Eol::Cr
            };
        }
        if b[i] == b'\n' {
            return Eol::Lf;
        }
        i += 1;
    }
    Eol::Lf
}

// ---------------------------------------------------------------------------
// Piece table
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    add: bool,
    start: usize,
    len: usize,
}

/// Byte-oriented piece table over UTF-8 text.
#[derive(Debug, Clone)]
pub struct PieceTable {
    orig: Vec<u8>,
    add: Vec<u8>,
    pieces: Vec<Piece>,
    len: usize,
}

impl PieceTable {
    fn new(text: &str) -> Self {
        let orig = text.as_bytes().to_vec();
        let len = orig.len();
        let pieces = if len == 0 {
            Vec::new()
        } else {
            vec![Piece {
                add: false,
                start: 0,
                len,
            }]
        };
        Self {
            orig,
            add: Vec::new(),
            pieces,
            len,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn slice(&self, p: Piece) -> &[u8] {
        let buf = if p.add { &self.add } else { &self.orig };
        &buf[p.start..p.start + p.len]
    }

    pub fn to_string(&self) -> String {
        let mut v = Vec::with_capacity(self.len);
        for &p in &self.pieces {
            v.extend_from_slice(self.slice(p));
        }
        // Safety: document invariant keeps UTF-8 valid at every mutation.
        String::from_utf8(v).expect("piece table invariant: valid UTF-8")
    }

    pub fn byte(&self, pos: usize) -> Option<u8> {
        if pos >= self.len {
            return None;
        }
        let mut acc = 0usize;
        for &p in &self.pieces {
            if pos < acc + p.len {
                return Some(self.slice(p)[pos - acc]);
            }
            acc += p.len;
        }
        None
    }

    /// Split pieces so that `pos` is a piece boundary; returns index of boundary.
    fn split_at(&mut self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        if pos >= self.len {
            return self.pieces.len();
        }
        let mut acc = 0usize;
        for i in 0..self.pieces.len() {
            let p = self.pieces[i];
            if pos == acc {
                return i;
            }
            if pos < acc + p.len {
                let left_len = pos - acc;
                let right_len = p.len - left_len;
                let left = Piece {
                    add: p.add,
                    start: p.start,
                    len: left_len,
                };
                let right = Piece {
                    add: p.add,
                    start: p.start + left_len,
                    len: right_len,
                };
                self.pieces[i] = left;
                self.pieces.insert(i + 1, right);
                return i + 1;
            }
            acc += p.len;
        }
        self.pieces.len()
    }

    fn normalize(&mut self) {
        let mut out: Vec<Piece> = Vec::with_capacity(self.pieces.len());
        for p in self.pieces.drain(..) {
            if p.len == 0 {
                continue;
            }
            if let Some(last) = out.last_mut() {
                if last.add == p.add && last.start + last.len == p.start {
                    last.len += p.len;
                    continue;
                }
            }
            out.push(p);
        }
        self.pieces = out;
    }

    /// Insert UTF-8 text at byte position (must be char boundary).
    pub fn insert(&mut self, pos: usize, s: &str) -> Result<(), DocError> {
        if pos > self.len {
            return Err(DocError::OutOfBounds(pos));
        }
        if s.is_empty() {
            return Ok(());
        }
        let idx = self.split_at(pos);
        let start = self.add.len();
        self.add.extend_from_slice(s.as_bytes());
        self.pieces.insert(
            idx,
            Piece {
                add: true,
                start,
                len: s.len(),
            },
        );
        self.len += s.len();
        self.normalize();
        Ok(())
    }

    /// Delete byte range [start, end) (both char boundaries).
    pub fn delete(&mut self, start: usize, end: usize) -> Result<String, DocError> {
        if start > end || end > self.len {
            return Err(DocError::OutOfBounds(end));
        }
        if start == end {
            return Ok(String::new());
        }
        let removed: String = self.to_string()[start..end].to_owned();
        let i = self.split_at(start);
        let j = self.split_at(end);
        self.pieces.drain(i..j);
        self.len -= end - start;
        self.normalize();
        Ok(removed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocError {
    OutOfBounds(usize),
    NotCharBoundary(usize),
    Io(String),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DocError::OutOfBounds(p) => write!(f, "byte position {p} out of bounds"),
            DocError::NotCharBoundary(p) => {
                write!(f, "byte position {p} is not a UTF-8 char boundary")
            }
            DocError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for DocError {}

// ---------------------------------------------------------------------------
// Document
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Document {
    table: PieceTable,
    encoding: Encoding,
    eol: Eol,
    path: Option<PathBuf>,
    dirty: bool,
    /// Set when load saw replacement characters; save must not silently claim lossless.
    pub lossy: bool,
}

impl Document {
    pub fn new() -> Self {
        Self {
            table: PieceTable::new(""),
            encoding: Encoding::Utf8,
            eol: detect_eol(""),
            path: None,
            dirty: false,
            lossy: false,
        }
    }

    pub fn from_str(text: &str) -> Self {
        Self {
            table: PieceTable::new(text),
            encoding: Encoding::Utf8,
            eol: detect_eol(text),
            path: None,
            dirty: false,
            lossy: false,
        }
    }

    /// 按指定或探测编码从字节构造文档。未修改时 `to_bytes()` 应字节一致。
    pub fn from_bytes(bytes: &[u8], enc: Option<Encoding>, default_ansi_cp: u16) -> Self {
        let encoding = enc.unwrap_or_else(|| detect_encoding(bytes, default_ansi_cp));
        let (text, lossy) = encoding.decode(bytes);
        let eol = detect_eol(&text);
        Self {
            table: PieceTable::new(&text),
            encoding,
            eol,
            path: None,
            dirty: false,
            lossy,
        }
    }

    pub fn open(path: &Path) -> Result<Self, DocError> {
        let bytes = fs::read(path).map_err(|e| DocError::Io(e.to_string()))?;
        let mut doc = Self::from_bytes(&bytes, None, 936);
        doc.path = Some(path.to_path_buf());
        Ok(doc)
    }

    pub fn save(&mut self) -> Result<(), DocError> {
        let path = self
            .path
            .clone()
            .ok_or_else(|| DocError::Io("no path".into()))?;
        self.save_as(&path)
    }

    /// 原子写：先写临时文件再替换（验收：保存零损坏）。
    pub fn save_as(&mut self, path: &Path) -> Result<(), DocError> {
        let bytes = self.to_bytes();
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(
            ".{}.rnpp.tmp",
            path.file_name().and_then(|s| s.to_str()).unwrap_or("doc")
        ));
        fs::write(&tmp, &bytes).map_err(|e| DocError::Io(e.to_string()))?;
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            DocError::Io(e.to_string())
        })?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// 生成保存字节（必要时把 EOL 统一为文档 EOL 再编码）。
    pub fn to_bytes(&self) -> Vec<u8> {
        let text = self.to_string_normalized();
        self.encoding.encode(&text)
    }

    /// 保存时不做隐式换行改写：混合 EOL 原样保留（与 Notepad++ 一致）。
    /// EOL 规范化只在用户显式 `convert_eol` 时发生。
    fn to_string_normalized(&self) -> String {
        self.table.to_string()
    }

    pub fn text(&self) -> String {
        self.table.to_string()
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.len() == 0
    }

    pub fn insert(&mut self, pos: usize, s: &str) -> Result<(), DocError> {
        if !self.is_char_boundary(pos) {
            return Err(DocError::NotCharBoundary(pos));
        }
        self.table.insert(pos, s)?;
        self.dirty = true;
        Ok(())
    }

    pub fn delete(&mut self, start: usize, end: usize) -> Result<String, DocError> {
        if !self.is_char_boundary(start) || !self.is_char_boundary(end) {
            return Err(DocError::NotCharBoundary(if self.is_char_boundary(start) {
                end
            } else {
                start
            }));
        }
        let removed = self.table.delete(start, end)?;
        self.dirty = true;
        Ok(removed)
    }

    pub fn is_char_boundary(&self, pos: usize) -> bool {
        if pos == 0 || pos == self.len() {
            return true;
        }
        match self.table.byte(pos) {
            Some(b) => (b & 0xC0) != 0x80,
            None => false,
        }
    }

    /// 1-based line number containing byte offset.
    pub fn line_of(&self, pos: usize) -> usize {
        let t = self.text();
        let p = pos.min(t.len());
        1 + t.as_bytes()[..p].iter().filter(|&&b| b == b'\n').count()
    }

    /// 行数（以 \n 计数 + 1，空文档算 1 行）。
    pub fn line_count(&self) -> usize {
        let t = self.table.to_string();
        t.as_bytes().iter().filter(|&&b| b == b'\n').count() + 1
    }

    /// 返回第 line 行（1-based）的字节范围，不含行尾。
    pub fn line_range(&self, line: usize) -> Option<(usize, usize)> {
        if line == 0 {
            return None;
        }
        let t = self.text();
        let b = t.as_bytes();
        let mut cur = 1usize;
        let mut start = 0usize;
        if line == 1 {
            // fallthrough
        }
        for (i, &c) in b.iter().enumerate() {
            if cur == line && c == b'\n' {
                let end = if i > start && b[i - 1] == b'\r' {
                    i - 1
                } else {
                    i
                };
                return Some((start, end));
            }
            if c == b'\n' {
                cur += 1;
                start = i + 1;
            }
        }
        if cur == line {
            Some((start, b.len()))
        } else {
            None
        }
    }

    /// 行尾字节位置（指向 \r 或 \n 或文末），用于书签/行操作。
    pub fn line_end_byte(&self, line: usize) -> Option<usize> {
        let t = self.table.to_string();
        let b = t.as_bytes();
        let mut cur = 1usize;
        let mut i = 0usize;
        while i < b.len() {
            if b[i] == b'\n' {
                if cur == line {
                    return Some(if i > 0 && b[i - 1] == b'\r' { i - 1 } else { i });
                }
                cur += 1;
            }
            i += 1;
        }
        if cur == line {
            Some(b.len())
        } else {
            None
        }
    }

    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    pub fn set_encoding(&mut self, enc: Encoding) {
        if self.encoding != enc {
            self.encoding = enc;
            self.dirty = true;
        }
    }

    pub fn eol(&self) -> Eol {
        self.eol
    }

    pub fn set_eol(&mut self, eol: Eol) {
        self.eol = eol;
        self.dirty = true;
    }

    pub fn convert_eol(&mut self, eol: Eol) -> Result<(), DocError> {
        let raw_probe = self.table.to_string();
        let already_uniform = match eol {
            Eol::Lf => !raw_probe.contains('\r'),
            Eol::Cr => !raw_probe.contains("\r\n") && !raw_probe.contains('\n'),
            Eol::CrLf => !raw_probe.replace("\r\n", "").contains(['\r', '\n']),
        };
        if self.eol == eol && already_uniform {
            return Ok(());
        }
        let normalized = {
            let raw = self.table.to_string();
            let mut s = String::with_capacity(raw.len() + 16);
            let mut chars = raw.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        s.push_str(eol.as_str());
                    }
                    '\n' => s.push_str(eol.as_str()),
                    other => s.push(other),
                }
            }
            s
        };
        self.table = PieceTable::new(&normalized);
        self.eol = eol;
        self.dirty = true;
        Ok(())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn set_path(&mut self, p: Option<PathBuf>) {
        self.path = p;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piece_table_insert_delete_multi() {
        let mut d = Document::from_str("hello world\nsecond line\n");
        d.insert(5, ",").unwrap();
        d.insert(13, "Rust ").unwrap();
        d.delete(0, 6).unwrap();
        assert_eq!(d.text(), " world\nRust second line\n");
        assert_eq!(d.line_count(), 3);
        assert_eq!(d.line_of(13), 2);
        assert_eq!(d.line_range(2), Some((7, 23)));
        assert_eq!(d.line_range(3), Some((24, 24)));
        assert_eq!(d.line_range(4), None);
    }

    #[test]
    fn utf8_char_boundary_enforced() {
        let mut d = Document::from_str("中文abc");
        assert!(!d.is_char_boundary(1));
        assert!(d.insert(1, "x").is_err());
        d.insert(3, "！").unwrap();
        assert_eq!(d.text(), "中！文abc");
    }

    #[test]
    fn encoding_roundtrip_utf8_bom_and_utf16() {
        let text = "Hello 世界\r\nline2\r\n";
        for enc in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
            Encoding::Ansi(936),
        ] {
            let bytes = enc.encode(text);
            let doc = Document::from_bytes(&bytes, None, 936);
            assert_eq!(doc.encoding(), enc, "detected encoding for {enc:?}");
            assert_eq!(doc.text(), text, "decoded text for {enc:?}");
            assert_eq!(doc.to_bytes(), bytes, "round-trip bytes for {enc:?}");
        }
        // CP1252 含非 ASCII 字节时按 ANSI 探测（默认代码页 1252），字节往返一致
        let west = "café\r\nline2";
        let bytes = Encoding::Ansi(1252).encode(west);
        let doc = Document::from_bytes(&bytes, None, 1252);
        assert_eq!(doc.encoding(), Encoding::Ansi(1252));
        assert_eq!(doc.text(), west);
        assert_eq!(doc.to_bytes(), bytes);
    }

    #[test]
    fn detect_codepage_gbk_when_not_utf8() {
        let bytes = Encoding::Ansi(936).encode("测试中文");
        assert_eq!(detect_encoding(&bytes, 936), Encoding::Ansi(936));
        let doc = Document::from_bytes(&bytes, None, 936);
        assert_eq!(doc.text(), "测试中文");
        assert_eq!(doc.to_bytes(), bytes);
    }

    #[test]
    fn eol_detect_and_convert() {
        assert_eq!(detect_eol("a\r\nb"), Eol::CrLf);
        assert_eq!(detect_eol("a\nb"), Eol::Lf);
        assert_eq!(detect_eol("a\rb"), Eol::Cr);
        let mut d = Document::from_str("a\r\nb\r\nc");
        assert_eq!(d.eol(), Eol::CrLf);
        d.convert_eol(Eol::Lf).unwrap();
        assert_eq!(d.text(), "a\nb\nc");
        d.convert_eol(Eol::Cr).unwrap();
        assert_eq!(d.text(), "a\rb\rc");
    }

    #[test]
    fn save_atomic_roundtrip() {
        let dir = std::env::temp_dir().join(format!("rnpp-doc-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("sample.txt");
        let mut d = Document::from_bytes(b"line1\nline2\n", None, 936);
        d.set_path(Some(p.clone()));
        d.save_as(&p).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"line1\nline2\n");
        let opened = Document::open(&p).unwrap();
        assert_eq!(opened.text(), "line1\nline2\n");
        assert_eq!(opened.encoding(), Encoding::Utf8);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn line_helpers() {
        let d = Document::from_str("a\r\nb\nc");
        assert_eq!(d.line_count(), 3);
        assert_eq!(d.line_range(1), Some((0, 1)));
        assert_eq!(d.line_range(2), Some((3, 4)));
        assert_eq!(d.line_range(3), Some((5, 6)));
        assert_eq!(d.line_end_byte(1), Some(1));
        assert_eq!(d.line_end_byte(2), Some(4));
        assert_eq!(d.line_end_byte(3), Some(6));
    }
}
