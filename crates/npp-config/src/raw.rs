//! 保真 XML 树：解析后 `to_xml()` 与输入字节级一致（往返差异 0）。
//!
//! 用于 Notepad++ 原版 `stylers.model.xml` / `langs.model.xml` / `config.xml` 等
//! 用户配置的保真读写：开标签、闭标签、注释、处理指令、文本都保留原始切片，
//! 避免重排属性或丢失 `keywordClass` / 内嵌词表 / 注释造成“写回即改文件”。

use super::ConfigError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawXml {
    pub nodes: Vec<RawNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawNode {
    Element(RawElement),
    /// 原样保留的片段：文本、注释、处理指令、CDATA、DOCTYPE。
    Raw(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawElement {
    pub name: String,
    /// 已解码的属性（保序）。
    pub attrs: Vec<(String, String)>,
    /// 原始开标签（含 `<` 与 `>`，逐字节复制）。
    pub open: String,
    /// 原始闭标签（`</name>`）；自闭合元素为 None。
    pub close: Option<String>,
    pub children: Vec<RawNode>,
}

impl RawElement {
    pub fn text(&self) -> String {
        let mut s = String::new();
        for c in &self.children {
            if let RawNode::Raw(t) = c {
                s.push_str(t);
            }
        }
        s
    }
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
    pub fn child_elements(&self) -> impl Iterator<Item = &RawElement> {
        self.children.iter().filter_map(|n| match n {
            RawNode::Element(e) => Some(e),
            _ => None,
        })
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        let tail = &rest[p..];
        let semi = match tail.find(';') {
            Some(q) if q <= 12 => q,
            _ => {
                out.push('&');
                rest = &tail[1..];
                continue;
            }
        };
        let ent = &tail[1..semi];
        let repl = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        if let Some(c) = repl {
            out.push(c);
            rest = &tail[semi + 1..];
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// 解析开标签（`<name a="1" b='2' ...>` 或 `<name ... />`）中的属性。
fn parse_attrs(slice: &str) -> Vec<(String, String)> {
    let b = slice.as_bytes();
    let mut i = 1;
    // 跳过标签名
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let mut out = Vec::new();
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            break;
        }
        let start = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'>' {
            i += 1;
        }
        let key = slice[start..i].to_string();
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'=') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let q = b[i];
        if q == b'"' || q == b'\'' {
            i += 1;
            let vs = i;
            while i < b.len() && b[i] != q {
                i += 1;
            }
            let val = &slice[vs..i];
            if i < b.len() {
                i += 1;
            }
            out.push((key, unescape(val)));
        } else {
            let vs = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                i += 1;
            }
            out.push((key, unescape(&slice[vs..i])));
        }
    }
    out
}

fn append(stack: &mut Vec<RawElement>, root: &mut Vec<RawNode>, node: RawNode) {
    match stack.last_mut() {
        Some(el) => el.children.push(node),
        None => root.push(node),
    }
}

impl RawXml {
    pub fn parse(xml: &str) -> Result<Self, ConfigError> {
        let mut stack: Vec<RawElement> = Vec::new();
        let mut root: Vec<RawNode> = Vec::new();
        let b = xml.as_bytes();
        let mut i = 0usize;
        while i < b.len() {
            if b[i] == b'<' {
                let rest = &xml[i..];
                if rest.starts_with("<!--") {
                    let end = rest
                        .find("-->")
                        .ok_or_else(|| ConfigError::Xml("unterminated comment".into()))?
                        + 3;
                    append(&mut stack, &mut root, RawNode::Raw(rest[..end].to_string()));
                    i += end;
                } else if rest.starts_with("<?") {
                    let end = rest
                        .find("?>")
                        .ok_or_else(|| ConfigError::Xml("unterminated processing instruction".into()))?
                        + 2;
                    append(&mut stack, &mut root, RawNode::Raw(rest[..end].to_string()));
                    i += end;
                } else if rest.starts_with("<![CDATA[") {
                    let end = rest
                        .find("]]>")
                        .ok_or_else(|| ConfigError::Xml("unterminated CDATA".into()))?
                        + 3;
                    append(&mut stack, &mut root, RawNode::Raw(rest[..end].to_string()));
                    i += end;
                } else if rest.starts_with("<!") {
                    let end = rest
                        .find('>')
                        .ok_or_else(|| ConfigError::Xml("unterminated declaration".into()))?
                        + 1;
                    append(&mut stack, &mut root, RawNode::Raw(rest[..end].to_string()));
                    i += end;
                } else if rest.starts_with("</") {
                    let end = rest
                        .find('>')
                        .ok_or_else(|| ConfigError::Xml("unterminated close tag".into()))?
                        + 1;
                    let mut el = stack
                        .pop()
                        .ok_or_else(|| ConfigError::Xml("close tag without open".into()))?;
                    el.close = Some(rest[..end].to_string());
                    append(&mut stack, &mut root, RawNode::Element(el));
                    i += end;
                } else {
                    // 开标签：扫描到匹配的 '>'（跳过引号内的 '>'）。
                    let mut j = 1usize;
                    let mut quote = 0u8;
                    while j < b.len() - i {
                        let c = b[i + j];
                        if quote != 0 {
                            if c == quote {
                                quote = 0;
                            }
                        } else if c == b'"' || c == b'\'' {
                            quote = c;
                        } else if c == b'>' {
                            break;
                        }
                        j += 1;
                    }
                    if j >= b.len() - i {
                        return Err(ConfigError::Xml("unterminated start tag".into()));
                    }
                    let end = j + 1;
                    let slice = &rest[..end];
                    let trimmed = slice[..slice.len() - 1].trim_end();
                    let self_closing = trimmed.ends_with('/');
                    let mut name = String::new();
                    for c in slice[1..].chars() {
                        if c.is_ascii_whitespace() || c == '/' || c == '>' {
                            break;
                        }
                        name.push(c);
                    }
                    let el = RawElement {
                        attrs: parse_attrs(slice),
                        name,
                        open: slice.to_string(),
                        close: None,
                        children: Vec::new(),
                    };
                    if self_closing {
                        append(&mut stack, &mut root, RawNode::Element(el));
                    } else {
                        stack.push(el);
                    }
                    i += end;
                }
            } else {
                let end = xml[i..].find('<').map(|p| i + p).unwrap_or(b.len());
                append(&mut stack, &mut root, RawNode::Raw(xml[i..end].to_string()));
                i = end;
            }
        }
        if !stack.is_empty() {
            return Err(ConfigError::Xml(format!(
                "unclosed element: {}",
                stack.last().map(|e| e.name.as_str()).unwrap_or("")
            )));
        }
        Ok(RawXml { nodes: root })
    }

    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        fn write(nodes: &[RawNode], out: &mut String) {
            for n in nodes {
                match n {
                    RawNode::Raw(t) => out.push_str(t),
                    RawNode::Element(e) => {
                        out.push_str(&e.open);
                        if let Some(close) = &e.close {
                            write(&e.children, out);
                            out.push_str(close);
                        }
                    }
                }
            }
        }
        write(&self.nodes, &mut out);
        out
    }

    /// 根下第一个元素（通常是 `NotepadPlus`）。
    pub fn root_element(&self) -> Option<&RawElement> {
        self.nodes.iter().find_map(|n| match n {
            RawNode::Element(e) => Some(e),
            _ => None,
        })
    }

    /// 在整棵树里按标签名查找元素（深度优先，保序）。
    pub fn find_all<'a>(&'a self, tag: &'a str) -> Vec<&'a RawElement> {
        fn walk<'a>(nodes: &'a [RawNode], tag: &str, out: &mut Vec<&'a RawElement>) {
            for n in nodes {
                if let RawNode::Element(e) = n {
                    if e.name == tag {
                        out.push(e);
                    }
                    walk(&e.children, tag, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.nodes, tag, &mut out);
        out
    }
}