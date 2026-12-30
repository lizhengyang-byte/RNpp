# RNpp — Notepad++ Rust 全量复刻方案 v1.1（已批准）

> 状态：**2026-12-30 已批准开工**。批准结论：第 9 节 8 项中，第 4 项改为「自绘现代审美 UI」，其余 7 项按默认执行；执行方式为全量推进、过闸门汇报、质量优先。
> 编制日期：2026-12-30；v1.1 修订：决策项 #4 变更（原生 Win32 控件 → 现代自绘 UI），P0 已完成。

---

## 0. 结论摘要

- **复刻对象**：Notepad++ v8.9.9.1（2026-11-11 发布，当前稳定版），内含 Scintilla 5.6.9、Lexilla 5.5.5、Boost 1.92.0（正则）。
- **体量（对锁定 tag v8.9.9.1，commit `066c93ac`，实测统计；剔除 pugixml/json 等第三方）**：

  | 子系统 | 文件数 | 代码行数 | 说明 |
  |---|---|---|---|
  | PowerEditor/src（外壳） | 284 | 145,702 | 窗口、菜单、对话框、搜索、UDL、插件宿主、配置、本地化 |
  | Scintilla（src+win32） | 88 | 49,361 | 编辑控件：文档缓冲、样式、折叠、渲染、IME、撤销 |
  | Lexilla（src+lexers+lexlib） | 158 | 78,221 | 128 个 `Lex*.cxx` 词法器 + 样式基础设施 |
  | **合计** | — | **273,284 行（约 27.3 万行）** | 未计 Boost 头文件、NSIS/WiX 安装脚本 |

  其他硬指标：`langs.model.xml` 收录 **96 种语言**；本地化文件 **96 份**；`menuCmdID.h` 中 `IDM_*` 宏 **531 个**（数值去重 528，其中 369 个带英文命令标签）；英文语言表 **1,035 条**（命令 368 + 对话框/控件字符串 667）；主/子菜单名 69 条；安装器为 NSIS + WiX MSI 双格式。
- **交付**：纯 Rust 重写、不链接任何原版 C++ 代码/二进制；Windows x64/x86/ARM64 三架构（已批准），现代自绘 UI。
- **许可**：Notepad++ 为 GPL-3.0（LICENSE 明确 “GNU General Public License ... Version 3”）；Scintilla/Lexilla 为 HPND 宽松许可（保留版权声明即可复用）。**移植 Notepad++ 源码、沿用其 XML 配置/语言定义属演绎作品，RNpp 必须以 GPL-3.0 开源，不能用 MIT/Apache。**
- **命名**：避开 “Notepad++” 商标，项目定名 **RNpp**，仓库 `github.com/lizhengyang-byte/RNpp`。

---

## 1. 目标与口径

### 1.1 “全量复刻”的定义

以功能对等（feature parity）为口径，逐项可测：

1. **功能 100%**：菜单命令、快捷键、选项项、对话框、面板，逐条对齐（以 P0 产出的基线清单为准）。
2. **格式兼容**：`config.xml`、`stylers.xml`、`shortcuts.xml`、`session.xml`、UDL XML、`functionList.xml`、`autoCompletion` XML、`nativeLang*.xml` 原版文件直接可读、可写、可迁移。
3. **插件生态兼容**：实现 Notepad++ 插件 C ABI（DLL 加载、`NppData`、`NPPM_*` 消息）与 Scintilla `SCI_*` 消息 ABI，原版 x64 插件 DLL 可真实运行。
4. **行为与界面等价**：Win32 原生控件、菜单、对话框、停靠面板、DPI 缩放、深色模式、单实例、命令行参数、Shell 集成、安装/卸载流程。
5. **性能不低于原版**：大文件、查找、输入延迟指标见第 6 节。

**不含**（不属于软件本体，无法/不应复刻）：Notepad++ 官网与社区论坛、Plugins 列表托管站、WinGUp 官方更新服务器、官方 GPG 私钥、第三方插件自身源码。

### 1.2 平台口径

| 优先级 | 架构 | 说明 |
|---|---|---|
| P0（必交付） | Windows 10/11 x64 | 唯一首发验收平台 |
| P1（可纳入首发） | x86、ARM64 | 上游三架构；工作量增约 15% |
| P2（可选，批准后另议） | Linux / macOS | 仅核心层跨平台，外壳另建；不在默认范围 |

---

## 2. 技术路线

### 2.1 总体架构

```
rnpp.exe  (现代自绘 UI，Win32 仅作宿主)
├─ npp-ui             自研控件库与渲染层：标题栏/菜单/工具栏/标签/停靠面板/对话框/动效（Fluent 2 设计令牌，D2D/DirectWrite/DirectComposition）
├─ npp-platform-win32 Win32 宿主：窗口消息、DWM Mica/圆角、系统托盘、系统文件对话框、Shell 集成、单实例、DPI
├─ npp-editor         自研编辑控件：Win32 自定义窗口类 + DirectWrite/Direct2D 渲染
│   ├─ npp-doc        字节级 piece table + 行索引 + 编码/换行层
│   ├─ npp-edit       撤销栈/选区/多光标/列编辑/折叠/书签
│   └─ npp-render     虚拟化绘制、双缓冲、打印、IME/TSF、剪贴板
├─ npp-lexers         Lexilla 词法器 Rust 移植 + UDL XML 引擎 + stylers.xml
├─ npp-search         文档内/多文件/项目查找替换、增量搜索；正则双引擎
├─ npp-config         config/stylers/shortcuts/session/udl/functionList/autoCompletion/nativeLang
├─ npp-plugin         插件宿主：LoadLibrary + C ABI + NPPM_* 分发 + SCI_* 消息层
├─ npp-builtin        内置插件 Rust 重写：MIME Tools、Converter、NppExport、DSpellCheck
└─ rnpp-installer     安装器（NSIS + MSI）、便携模式、更新检查
```

### 2.2 关键选型与理由

| 议题 | 选型 | 理由 |
|---|---|---|
| GUI 外壳 | **路线 B（用户批准变更）：现代自绘 UI**。自研控件层 + Direct2D/DirectWrite/DirectComposition；Win32 仅作窗口宿主与系统集成（`windows-rs`） | 用户要求贴合当代审美：Fluent 2 设计令牌、圆角、层次阴影、明/暗主题随系统、Mica/Acrylic 背景、Segoe UI Variable、动效过渡；原生 Win32 控件观感陈旧，故全部自绘。Win32 系统文件对话框（IFileDialog）与托盘等沿用系统实现 |
| 编辑面渲染 | 自建窗口类 + DirectWrite 文本排版 + Direct2D（GDI 回退） | 对齐 Scintilla 的逐像素行为；支持 400% DPI 与深色模式；现代主题下与自绘控件同一渲染管线 |
| 文档模型 | 字节级 piece table，原样保存文件原始编码字节 | 与 Scintilla 内部语义一致；ANSI/UTF-16 文件往返零损失；不用 `ropey`（强绑 UTF-8 字符） |
| 正则 | `regex`（线性快路径）+ `fancy-regex`（环视/反向引用）；Boost 语法做预设转换 + 差分测试 | Boost.Regex Perl 语法超集，纯 Rust 无完全等价者 |
| 编码 | `encoding_rs`（GBK/GB18030/Big5/Shift_JIS/EUC-KR/125x）+ `oem_cp`（OEM 码页）；检测顺序 BOM→UTF-8→当前 ANSI 码页 | 与原版编码判定一致 |
| 词法分析 | 128 个 `Lex*.cxx` 逐个 1:1 移植为 Rust 模块，共用 `StyleContext` 等价层；不自造通用高亮引擎 | 保证 96 种语言着色、折叠、括号匹配与原版一致 |
| 配置/本地化 | 直接兼容原版 XML schema；96 份 `nativeLang` 按原格式加载 | 老用户配置零迁移成本，也是强验收证据 |
| 插件 | 目标二进制 ABI 硬兼容（x64 优先）；按 Top20 官方插件实测收敛 `SCI_*` 消息集 | 插件生态是 Notepad++ 核心资产；做不到的列白名单逐条公示 |
| 安装/更新 | NSIS + WiX MSI 双包；`doLocalConf.xml` 便携模式；自研更新器（GitHub Releases + minisign） | 不复刻官方更新服务器 |

### 2.3 仓库结构（crates 划分，便于并行）

```
RNpp/
├─ crates/
│  ├─ npp-doc/        文档缓冲、编码、行模型
│  ├─ npp-edit/       选区、多光标、撤销、折叠
│  ├─ npp-lexers/     词法引擎 + 96 语言 + UDL
│  ├─ npp-search/     正则、查找替换、文件内查找
│  ├─ npp-config/     全部 XML 配置兼容
│  ├─ npp-plugin/     插件 ABI（C 导出/导入）+ NPPM_* 分发
│  ├─ npp-ui/         自研现代控件库（主题、令牌、动效、无障碍）
│  ├─ npp-platform-win32/ Win32 宿主（窗口、DWM、Shell、单实例）
│  ├─ npp-editor/     编辑控件窗口与渲染
│  └─ rnpp-cli/       命令行参数、单实例
├─ plugins-builtin/   MIME Tools / Converter / NppExport / DSpellCheck（Rust）
├─ installer/         NSIS、WiX、shell 扩展脚本
├─ assets/            图标、主题、语言定义、本地化（GPL 声明保留）
├─ docs/              方案、验收、基线清单
└─ tests/             差分测试语料与脚本
```

---

## 3. 复刻范围清单（12 组）

| 编号 | 组 | 内容（逐条纳入基线清单） |
|---|---|---|
| A | 编辑核心 | 多标签、双视图、列编辑/多光标/多粘贴、撤销重做、折叠、书签、自动补全、函数列表、文档地图、字符面板、剪贴板历史、缩放、自动换行、显示空白/EOL、只读、外部修改检测、`.bak` 备份、拖放打开、无干扰模式 |
| B | 编码 | ANSI、UTF-8、UTF-8-BOM、UTF-16 BE/LE、UCS-2、全部 Windows 码页、行尾转换（CRLF/LF/CR）、新建文档默认编码 |
| C | 搜索 | 查找/替换（正则、大小写、全词、循环、反向、计数、全部标记、高亮匹配项）、增量搜索、文件内查找（递归、过滤器、编码）、项目查找 |
| D | 语法 | 96 种语言高亮/折叠、UDL 引擎与编辑对话框、样式配置器、主题 XML、括号匹配、缩进参考线、自动识别语言（扩展名+首行） |
| E | 宏/运行 | 宏录制/回放/保存、运行外部程序（`$(FULL_CURRENT_PATH)` 等变量）、快捷键自定义（`shortcuts.xml`）、Scintilla 键位映射 |
| F | 插件 | 插件宿主 ABI、Plugins Admin（列表/安装/更新/卸载）、NPPM_* 全量分发、内置插件 4 个、NPPM_ 通知（NPPN_*） |
| G | 面板 | 文件夹工作区（文件树、过滤、监控）、函数列表、文档地图、项目面板 1/2/3、剪贴板历史 |
| H | 配置 | `config.xml`、`stylers.xml`、`shortcuts.xml`、`session.xml`、`udl.xml`、`functionList.xml`、`autoCompletion*.xml`、`nativeLang*.xml`（96 语言）、深色模式 |
| I | 命令行/单实例 | 全部启动参数（`-multiInst`、`-nosession`、`-ro`、`-n`、`-c`、`-l`、`-udl`、`-settingsDir` 等）、单实例、`WM_COPYDATA` 转发、防伪造发送方校验（吸取 8.9.9 六个漏洞教训） |
| J | Shell 集成 | 右键“Edit with …”、文件关联、默认程序注册、便携模式、8.3 短路径 |
| K | 安装/更新 | NSIS exe、MSI、x64/x86/ARM64、静默安装参数、卸载、更新检查 |
| L | 其他 | 打印/页面设置、DPI 100–400%、高对比度、本地化界面、会话恢复、崩溃后恢复 |

---

## 4. 阶段计划与闸门

| 阶段 | 内容 | 工期（等效） | 闸门（过闸才进下一阶段） |
|---|---|---|---|
| P0 立项冻结（已完成） | 只读克隆上游 v8.9.9.1 放 `upstream/`（`.gitignore` 排除）；机器抽取命令表、英文字符串表、语言表、本地化表、菜单骨架 → 《功能基线清单》CSV | 1 周 | **已过闸**：`IDM_*` 宏 531、语言 96、本地化 96、英文串 1,035、菜单 69；见 `docs/baseline/P0基线报告.md` |
| P1 内核+最小壳 | `npp-doc`、`npp-edit`、`npp-editor`、Win32 壳、打开/保存/编码、多标签、撤销、查找替换、状态栏；**可日用** | 4–6 周 | 96 种语言文件可打开保存无损；100MB 文件打开 ≤1s；自用验收通过 |
| P2 语法+配置 | 首批 30 语言词法器、stylers/主题、UDL 引擎、函数列表、自动补全、折叠、样式配置器 | 4–6 周 | 原版 `config.xml/stylers.xml` 直接加载成功；30 语言样式差分一致 |
| P3 全功能外壳 | 双视图、文件夹工作区、文档地图、剪贴板历史、宏、运行、快捷键编辑器、打印、96 语言本地化、深色模式/DPI、CLI/单实例/Shell 集成 | 4–6 周 | 功能基线条目 ≥90% 通过 |
| P4 插件生态 | `NPPM_*`/`SCI_*` ABI、Plugins Admin、内置插件 4 个、Top20 x64 插件实测 | 4–6 周 | Top20 真实 DLL 加载率 ≥95%（不足处逐一白名单说明） |
| P5 词法器补齐 | 剩余 66 语言移植 + UDL 全量 | 3–4 周 | 96/96 语言差分测试通过 |
| P6 安装/三架构 | NSIS+MSI、便携模式、x64/x86/ARM64、更新器、Shell 扩展 | 2–3 周 | 三架构干净系统安装/卸载通过 |
| P7 全量验收/开源 | 全量基线回归、性能压测、许可证清查、README/文档、GitHub 推送、Release v1.0.0 | 1–2 周 | 第 6 节全部达标 + 无红线 |

**总工期**：串行约 24–34 周；crates 按列并行、多 agent 推进可压至约 16–20 周。
**资源**：4–6 名 Rust 工程师等效（或本系统多 agent 按 crate 并行）。
**环境**：云主机（Linux，4 核 8G）仅做开发/单测；Windows 真机（LISHANGRU / DESKTOP-V3G699Y）与 GitHub Actions `windows-latest` 做编译、运行、插件加载、UI 截图验收——与 RVSCode 同理，**不做假验算、不以 Linux 结果冒充 Windows**。

---

## 5. 工作方法（防返工条款）

1. **基线驱动**：P0 后所有进度以《功能基线清单》勾选率计量，不用“差不多了”口径。
2. **差分验证**：另备正版 Notepad++ 8.9.9.1 便携版在同一台 Windows 机上与 RNpp 同语料比对（截图、样式块、保存字节、查找结果）。
3. **分段推送**：每过一个闸门向 `main` 推送一次；最终打 `v1.0.0` 标签并附三架构安装包。
4. **原版代码只读参考，不入仓库**；GPL 声明与上游版权/NOTICE 单独成文件。
5. **失败即报**：闸门未过不写“已完成”，列缺口与原因。

---

## 6. 验收标准（硬指标）

| 类别 | 判据 |
|---|---|
| 功能 | 《功能基线清单》100% 通过（531 个 `IDM_*` 宏逐条判定 + 选项项 + 对话框） |
| 语言 | 96/96 语言高亮/折叠；UDL 可新建/导入/导出；原版 `stylers.xml` 往返差异为 0 |
| 编码 | 无编辑打开→另存字节一致；GBK/UTF-8-BOM/UTF-16LE/BE 四类样例各 100 个全过 |
| 插件 | Top20 x64 官方插件真实加载运行 ≥95% 或白名单逐条说明；内置 4 插件功能等价 |
| 性能 | 100MB 打开 ≤1s；1GB 打开 ≤10s；10MB 文档输入延迟 ≤16ms；100MB 全文查找 ≤200ms；常驻内存 ≤ 原版 1.3 倍 |
| 稳定 | 24h 随机操作无崩溃；保存采用临时文件+原子替换，测试中零文件损坏 |
| 构建 | GitHub Actions windows CI 全绿；`cargo test` 全过；产物 `dumpbin /dependents` 无 Scintilla/Notepad++ 相关 DLL、不含 C++ 运行库之外的 C++ 链接代码 |
| 现代 UI | 统一 Fluent 2 设计令牌（圆角/间距/字阶/配色）；明暗主题随系统切换；Mica/Acrylic 背景；100–400% DPI 无模糊；动效可关；UIA 可访问名覆盖率 100% |
| 红线（一票否决） | ① 损坏用户文件；② 违反 GPL-3.0；③ 用原版二进制/Scintilla DLL 充数；④ 冒充官方；⑤ 假验算 |

---

## 7. 许可证与 GitHub

- **许可证：GPL-3.0**，LICENSE 用 GPL-3.0 全文；NOTICE 列明 Notepad++（Don HO，GPL-3.0）、Scintilla/Lexilla（Neil Hodgson，HPND 许可）及复用数据文件的来源与声明。用户既有仓库多为 MIT/Apache，本项目**必须例外**。
- **仓库**：`https://github.com/lizhengyang-byte/RNpp`，public，`main` 分支；README 首行声明“非官方、与 Notepad++ 作者无关联”。
- **推送方式**：沿用此前做法（GitHub MCP `push_files`，本机 git 直推可用则用直推）。
- **CI**：GitHub Actions Windows runner：`cargo fmt --check`、`cargo clippy`、`cargo test`、UI 冒烟。

---

## 8. 风险与对策

| 风险 | 等级 | 对策 |
|---|---|---|
| 自绘控件需自行补齐 IME、键盘导航、无障碍（UIA）、高对比度等原生控件能力（#4 变更引入） | 高 | 控件层从一开始带键盘焦点模型、UIA Provider、TSF 输入法接入；P1 起真机逐项测试，不以“先用后补”拖延 |
| Lexilla 128 个词法器移植（7 万行）语义漂移 | 高 | 逐模块移植 + 原版样式块差分测试；每语言给固定语料与期望样式向量 |
| Scintilla `SCI_*` 消息 500+ 条，插件二进制兼容不全 | 高 | NPPM_* 先全量；SCI_* 按 Top20 插件真实调用集收敛并补全；缺口白名单 |
| Boost 正则差异 | 中 | regex/fancy-regex 双引擎 + fuzz 差分 |
| Win32 细节（IME、DPI、深色模式、高对比度、无障碍） | 中 | 选原生 Win32 路线；按上游 dpiManagerV2 逻辑复刻；真机截图比对 |
| GPL 合规/商标 | 中 | 全程 GPL-3.0；不用 Notepad++ 名称与图标（自绘图标）；README 声明非官方 |
| 工期与范围膨胀 | 中 | 闸门制；P1 结束即日用版；把“可选平台/Update 服务”挡在批复之外 |
| 云主机无 MSVC | 低 | Windows 真机 + CI 编译，云主机不产出 Windows 可执行验收 |

---

## 9. 决策记录（2026-12-30 已批准）

| # | 事项 | 结论 |
|---|---|---|
| 1 | 项目名/仓库名 | **RNpp**（repo `RNpp`） |
| 2 | 许可证 | **GPL-3.0** |
| 3 | 首发架构 | **x64 + x86 + ARM64** |
| 4 | GUI 路线 | **自绘现代审美 UI（路线 B）**——用户唯一变更项；Win32 仅作宿主，控件全部自绘，按 Fluent 2 令牌设计 |
| 5 | 插件兼容口径 | **Top20 真实 DLL 硬指标（≥95%）** |
| 6 | 文档语言 | **中文为主，README 中英双语** |
| 7 | 执行方式 | **全量推进，过闸门汇报，质量优先** |
| 8 | 基线 | **锁死 v8.9.9.1** |

---

## 10. 执行记录

- 2026-12-30：方案批准，P0 开工。
- 2026-12-30：P0 完成，产出《功能基线清单》（`docs/baseline/`）及《P0 基线报告》（`docs/baseline/P0基线报告.md`）；下一阶段 P1 按闸门继续。