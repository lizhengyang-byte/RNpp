#!/usr/bin/env python3
"""P0 基线抽取：从只读上游源码生成《功能基线清单》CSV。

用法: python3 extract_baseline.py <upstream_root> <out_dir>
上游: notepad-plus-plus/notepad-plus-plus @ 锁定 tag/commit（只读，不入库）。
"""
import ast
import csv
import os
import re
import sys
import xml.etree.ElementTree as ET
from collections import Counter

HEX_RE = re.compile(r"\b0[xX][0-9a-fA-F]+\b")
SUFFIX_RE = re.compile(r"\b(U|L|UL|ULL|LL)\b")
DEFINE_RE = re.compile(r"^\s*#\s*define\s+([A-Za-z_]\w*)\s*(.*?)\s*$")


def strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r"//[^\n]*", " ", text)
    return text


def parse_menu_cmd_id(path: str):
    """解析 menuCmdID.h，求出所有 IDM_* 宏的整数值。返回 (name->value, value->names)。"""
    src = strip_comments(open(path, encoding="utf-8", errors="replace").read())
    raw = {}
    for line in src.splitlines():
        m = DEFINE_RE.match(line)
        if not m:
            continue
        name, val = m.group(1), m.group(2).strip()
        if not val or '"' in val or "," in val:
            continue
        # 跳过函数式宏
        if "(" in name or val.startswith("(") and False:
            continue
        raw[name] = val

    resolved = {}
    visiting = set()

    def resolve(name):
        if name in resolved:
            return resolved[name]
        if name in visiting:
            raise ValueError(f"循环宏: {name}")
        visiting.add(name)
        expr = raw[name]
        e = SUFFIX_RE.sub("", expr)

        def repl(mo):
            ref = mo.group(0)
            if ref in raw:
                return str(resolve(ref))
            return ref

        e = re.sub(r"\b[A-Za-z_]\w*\b", repl, e)
        if not re.fullmatch(r"[0-9+\-*/()\s<>|&^~xXa-fA-F]+", e):
            raise ValueError(f"无法求值: {name} = {expr} -> {e}")
        val = eval(compile(e, "<expr>", "eval"), {"__builtins__": {}}, {})
        if not isinstance(val, int):
            raise ValueError(f"非整数: {name} = {val}")
        visiting.discard(name)
        resolved[name] = val
        return val

    for name in list(raw):
        try:
            resolve(name)
        except Exception as ex:  # noqa: BLE001
            visiting.discard(name)
            print(f"[warn] 跳过宏 {name}: {ex}", file=sys.stderr)

    resolved = {k: v for k, v in resolved.items() if k.startswith("IDM_")}
    value_to_names = {}
    for n, v in resolved.items():
        value_to_names.setdefault(v, []).append(n)
    for v in value_to_names:
        value_to_names[v].sort()
    return resolved, value_to_names


def parse_english(path: str):
    """英文语言文件: 命令ID -> 文本; 主菜单/子菜单名。"""
    tree = ET.parse(path)
    root = tree.getroot()
    cmds = {}
    for item in root.iter("Item"):
        cid = item.attrib.get("id")
        if cid and item.attrib.get("name") is not None:
            try:
                cmds[int(cid)] = item.attrib["name"]
            except ValueError:
                pass
    menus = []
    main = root.find(".//Menu/Main")
    if main is not None:
        for tag in ("Entries", "SubEntries"):
            sec = main.find(tag)
            if sec is not None:
                for item in sec.findall("Item"):
                    menus.append({"menuId": item.attrib.get("menuId", ""),
                                  "subMenuId": item.attrib.get("subMenuId", ""),
                                  "name": item.attrib.get("name", "")})
    return cmds, menus


def parse_languages(path: str):
    tree = ET.parse(path)
    langs = []
    idx = 0
    for i, lang in enumerate(tree.getroot().iter("Language")):
        name = lang.attrib.get("name", "")
        ext = lang.attrib.get("ext", "")
        kws = {k.attrib.get("name", ""): (k.text or "") for k in lang.findall("Keywords")}
        kcount = sum(len(v.split()) for v in kws.values())
        langs.append(
            {
                "index": i,
                "name": name,
                "ext": ext,
                "commentLine": lang.attrib.get("commentLine", ""),
                "commentStart": lang.attrib.get("commentStart", ""),
                "commentEnd": lang.attrib.get("commentEnd", ""),
                "keyword_groups": len([k for k, v in kws.items() if v.strip()]),
                "keyword_count": kcount,
            }
        )
        idx = i
    return langs


def parse_native_langs(dirpath: str, english_cmd_count: int):
    rows = []
    for fn in sorted(os.listdir(dirpath)):
        if not fn.endswith(".xml"):
            continue
        p = os.path.join(dirpath, fn)
        try:
            root = ET.parse(p).getroot()
        except Exception as ex:  # noqa: BLE001
            rows.append({"file": fn, "name": "", "version": "", "commands": 0, "parse": f"FAIL: {ex}"})
            continue
        nl = root.find(".//Native-Langue")
        if nl is None:
            nl = root
        n_cmds = 0
        menu = root.find(".//Menu")
        if menu is not None:
            n_cmds = sum(1 for it in menu.iter("Item") if it.attrib.get("id"))
        rows.append(
            {
                "file": fn,
                "name": nl.attrib.get("name", ""),
                "version": nl.attrib.get("version", ""),
                "commands": n_cmds,
                "coverage": f"{n_cmds / english_cmd_count * 100:.1f}%" if english_cmd_count else "",
                "parse": "OK",
            }
        )
    return rows


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        sys.exit(2)
    up = os.path.abspath(sys.argv[1])
    out = os.path.abspath(sys.argv[2])
    os.makedirs(out, exist_ok=True)

    macro_to_id, id_to_macros = parse_menu_cmd_id(os.path.join(up, "PowerEditor/src/menuCmdID.h"))
    eng_cmds, menus = parse_english(os.path.join(up, "PowerEditor/installer/nativeLang/english.xml"))
    # 本地化覆盖率口径：english.xml <Menu> 下的命令条目数（不含对话框/控件字符串）
    _eng_root = ET.parse(os.path.join(up, "PowerEditor/installer/nativeLang/english.xml")).getroot()
    _eng_menu = _eng_root.find(".//Menu")
    eng_menu_cmds = sum(1 for it in _eng_menu.iter("Item") if it.attrib.get("id")) if _eng_menu is not None else 0
    langs = parse_languages(os.path.join(up, "PowerEditor/src/langs.model.xml"))
    natives = parse_native_langs(os.path.join(up, "PowerEditor/installer/nativeLang"), eng_menu_cmds)

    # commands.csv: 仅 IDM_* 宏；english_strings.csv: 英文语言表全部 <Item id> 字符串
    rows = []
    for name, cid in sorted(macro_to_id.items(), key=lambda kv: (kv[1], kv[0])):
        has = cid in eng_cmds
        rows.append(
            {
                "id": cid,
                "id_hex": f"0x{cid:04X}",
                "macro": name,
                "aliases": ";".join([m for m in id_to_macros[cid] if m != name]),
                "english": eng_cmds.get(cid, ""),
                "has_english_label": "Y" if has else "N",
                "kind": "command" if has else "constant_or_internal",
            }
        )
    strings = []
    for cid in sorted(eng_cmds):
        strings.append(
            {
                "id": cid,
                "id_hex": f"0x{cid:04X}",
                "english": eng_cmds[cid],
                "idm_macro": ";".join(sorted(id_to_macros.get(cid, []))),
                "class": "command" if cid in id_to_macros else "ui_string_or_control",
            }
        )

    def write_csv(name, fieldnames, data):
        p = os.path.join(out, name)
        with open(p, "w", encoding="utf-8-sig", newline="") as f:
            w = csv.DictWriter(f, fieldnames=fieldnames)
            w.writeheader()
            w.writerows(data)
        return p, len(data)

    p1, n1 = write_csv(
        "commands.csv",
        ["id", "id_hex", "macro", "aliases", "english", "has_english_label", "kind"],
        rows,
    )
    p5, n5 = write_csv(
        "english_strings.csv",
        ["id", "id_hex", "english", "idm_macro", "class"],
        strings,
    )
    p2, n2 = write_csv(
        "languages.csv",
        ["index", "name", "ext", "commentLine", "commentStart", "commentEnd", "keyword_groups", "keyword_count"],
        langs,
    )
    p3, n3 = write_csv(
        "localizations.csv",
        ["file", "name", "version", "commands", "coverage", "parse"],
        natives,
    )
    p4, n4 = write_csv("main_menu_entries.csv", ["menuId", "subMenuId", "name"], menus)
    print(f"IDM_* 宏: {len(macro_to_id)}  (去重数值 {len(id_to_macros)})")
    extra = sorted(set(eng_cmds) - set(id_to_macros))
    print(f"english.xml 字符串条目: {len(eng_cmds)}  (其中无 IDM_ 宏: {len(extra)})")
    print(f"commands.csv: {n1} 行 -> {p1}")
    print(f"english_strings.csv: {n5} 行 -> {p5}")
    print(f"languages.csv: {n2} 行 -> {p2}")
    print(f"localizations.csv: {n3} 行 -> {p3}")
    print(f"main_menu_entries.csv: {n4} 行 -> {p4}")
    print("语言数:", len(langs), " 本地化文件:", len(natives), " 英文菜单命令条目:", eng_menu_cmds)
    # 简要统计
    cnt = Counter(len(v) for v in id_to_macros.values())
    print("数值->宏名 重数分布:", dict(sorted(cnt.items())))
    print("有英文标签的命令宏:", sum(1 for r in rows if r["has_english_label"] == "Y"),
          " 常量/内部宏:", sum(1 for r in rows if r["has_english_label"] == "N"))


if __name__ == "__main__":
    main()