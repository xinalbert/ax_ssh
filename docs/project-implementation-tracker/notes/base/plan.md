# Base 计划：终端协议兼容性基线

## 状态与使用边界

- 目标 ID：20261127-terminal-protocol-base
- 阶段：B1–B8 选定子集已有自动化与取舍记录；**P0 基础终端核心整体未完成**，已冻结本轮基础子集，正在补齐并验收；完整 Unicode、其余屏幕扩展与外部验收仍未完成。
- 开工判定：2026-11-28 用户授权继续完善，P0A–P0J 可按范围决定推进；2026-11-27 的文档授权记录保留为历史。
- 交付物：兼容矩阵、稳定复现、选定子集的实现与回归、双语说明，以及暂缓项的依据。
- B0–B8 的当前实施状态见 [current.md](../../current.md)。原矩阵保留起始观察，末尾 B7/B8 记录实施后变化；当前 P0 判断以本页“P0 基础终端核心”节为准。B2–B6 completed 包括子集实现、策略和取舍记录完成，不代表对应标准全部实现；B7 仍未关闭。

## 核对口径

- 观察日期：2026-11-27；对象是当时工作区，不是某个发布版本。未来实施前重读源码和锁文件。
- [Cargo.toml](../../../../Cargo.toml)、[Cargo.lock](../../../../Cargo.lock) 锁定 `alacritty_terminal 0.26.0`、`vte 0.15.0`、`unicode-width 0.2.3`；这些是观察事实，不是升级建议。
- 原始 crate 包 SHA-256 与归档时锁文件一致：Alacritty 为 `bda177466b9524d59f1b12f0dd30b68696788e9992a7e959021c4a0ed96fcf59`，VTE 为 `a5924018406ce0063cd67f8e008104968b74b563ee1b85dde3ed1f7cb87d3dbd`。本轮 B2/B4 使用校验后的 VTE 0.15.0 本地补丁；初始矩阵以原始版本为观察对象。
- `CSI` 是控制序列入口；`SGR` 是 `CSI … m` 属性指令。原讨论中的“SGT”按 SGR 理解。DEC VT 是传统终端行为集合，xterm 文档汇总传统指令和扩展；Unicode 的编码、字素、宽度和方向分别核对。
- 区分解析识别、模型状态、UI 呈现、输入编码、同 transport 应答。底层认识某指令不等于应用端到端支持；TERM 或设备属性标识也不证明完整 xterm/VT 型号兼容。
- “有”表示静态代码路径接通；“部分”表示范围/语义有缺口；“无”表示缺失或不生效；“策略禁用”表示有意不开放；“待验证”表示执行证据不足；“保留”不计功能缺失。
- 证据分为代码核对、已有测试但本次未重跑、静态推导待复现、未来验收要求。初始归档没有执行协议专项；后续本机 PTY、自动化和交叉构建结果见 B7/B8。本次 P0 规划不重跑这些用例；vttest、UAX 一致性、真实 SSH、用户 GUI 和其它原生平台仍缺验收，不能当作通过报告。
- 数字指令并非连续分配。资源上限、权限确认和厂商扩展取舍不自动构成协议错误；应将政策边界与语义差异分开。

## 标准与上游来源

| ID | 来源 | 用途 |
| --- | --- | --- |
| S1 | [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) | CSI/SGR、ESC、DEC 私有模式、OSC 和查询主表 |
| S2 | [VTE 分派](https://github.com/alacritty/vte/blob/v0.15.0/src/ansi.rs)、[parser](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs)、[0.15.0 crate](https://static.crates.io/crates/vte/vte-0.15.0.crate) | 参数解释、默认空 Handler 和 7 位控制边界；固定包是锁定源码依据 |
| S3 | [Alacritty Handler](https://github.com/alacritty/alacritty/blob/v0.17.0/alacritty_terminal/src/term/mod.rs)、[0.26.0 crate](https://static.crates.io/crates/alacritty_terminal/alacritty_terminal-0.26.0.crate) | 模式、属性、字符宽度、应答、剪贴板；固定包是锁定源码依据 |
| S4 | [OSC 8 提案](https://gist.github.com/egmontkob/eb114294efbcd5adb1944c9f3cb5feda) | 链接起止、URI、id 分组及安全策略 |
| S5 | [VS Code Shell Integration](https://code.visualstudio.com/docs/terminal/shell-integration#_supported-escape-sequences) | OSC 133/633 的命令生命周期及目录属性 |
| S6 | [iTerm2 扩展](https://iterm2.com/documentation-escape-codes.html)、[WezTerm OSC 表](https://wezterm.org/escape-sequences.html#operating-system-command-sequences) | OSC 7/9/777/1337 等常见扩展，不作为全部实施承诺 |
| S7 | [同步输出](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md) | 私有模式 2026 呈现事务和能力查询 |
| S8 | [Kitty keyboard](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) | 扩展键盘协议与传统 CSI/SS3 的边界 |
| S9 | [UAX #29](https://www.unicode.org/reports/tr29/)、[UAX #11](https://www.unicode.org/reports/tr11/)、[UAX #9](https://www.unicode.org/reports/tr9/) | 字素、宽度、双向文本；字符宽度属性不能直接替代终端适配 |
| S10 | [ECMA-48 第 5 版，1991](https://ecma-international.org/publications-and-standards/standards/ecma-48/) | 通用控制函数与 7/8 位表示；标准允许设备按用途选择子集，选定范围必须明示 |
| S11 | [DEC VT100 User Guide 第 3 章](https://vt100.net/docs/vt100-ug/chapter3.html) | 原制造商手册的转录：光标、擦除、滚动区域、字符属性和 DEC 模式；后续 VT 型号功能单独按 S1 标注来源 |
| S12 | [RFC 3629](https://www.rfc-editor.org/rfc/rfc3629) | UTF-8 合法编码、分片和异常输入边界，不替代字素/宽度规范 |
| S13 | [VTTEST](https://invisible-island.net/vttest/) | 对已选 VT/xterm 功能做端到端验收；不是 Unicode 认证，也不是所有控制码的完整证明 |

## 源码与所有权入口

| ID | 入口 | 阅读目的 |
| --- | --- | --- |
| E1 | [terminal.rs](../../../../crates/axssh-terminal/src/terminal.rs)、[model.rs](../../../../crates/axssh-terminal/src/terminal/model.rs)、[protocol.rs](../../../../crates/axssh-terminal/src/terminal/protocol.rs) | DTO、持续 parser、模式、队列、语义回调与即时查询状态；实施后不按已移除的旁路扫描器理解当前实现 |
| E2 | [render.rs](../../../../crates/axssh-terminal/src/terminal/render.rs)、[selection.rs](../../../../crates/axssh-terminal/src/terminal/selection.rs) | 样式、颜色、宽/零宽字符、URI、格坐标、选区复制 |
| E3 | [terminal/input.rs](../../../../crates/axssh-terminal/src/terminal/input.rs)、[app/input.rs](../../../../crates/axssh-app/src/app/input.rs) | 按键、SS3、粘贴、平台映射，不能由 parser 推断输入能力 |
| E4 | [output.rs](../../../../crates/axssh-app/src/app/terminal_bridge/output.rs)、[clipboard.rs](../../../../crates/axssh-app/src/app/terminal_bridge/clipboard.rs)、[tabs/terminal.rs](../../../../crates/axssh-app/src/app/state/tabs/terminal.rs) | 同连接应答、Tab 标题、OSC 52 授权与撤销 |
| E5 | [terminal_render.rs](../../../../crates/axssh-app/src/app/terminal_render.rs)、[typography.rs](../../../../crates/axssh-app/src/app/terminal_render/typography.rs)、[terminal-grid.slint](../../../../crates/axssh-app/ui/components/terminal-grid.slint) | 属性是否绘制、字体角色、Emoji 合并、格宽及 UI 文字布局 |
| E6 | [模型测试](../../../../crates/axssh-terminal/src/terminal/tests.rs)、[输入测试](../../../../crates/axssh-terminal/src/terminal/input/tests.rs)、[渲染测试](../../../../crates/axssh-app/src/app/terminal_render/tests.rs)、[排字测试](../../../../crates/axssh-app/src/app/view/tests/terminal_typography.rs) | 已有确定性回归，本轮未重跑 |
| E7 | [Terminal 设置](../../../../crates/axssh-config/src/config/settings/terminal.rs)、[架构](../../../architecture.md)、[中文架构](../../../architecture.zh.md)、[AGENTS.md](../../../../AGENTS.md) | 默认值、模型/应用/UI/worker 所有权、安全约束 |
| E8 | [本地 VTE 分派](../../../../vendor/vte/src/ansi.rs)、[parser](../../../../vendor/vte/src/lib.rs)、[Alacritty Handler](../../../../vendor/alacritty_terminal/src/term.rs)、[resize](../../../../vendor/alacritty_terminal/src/grid/resize.rs) | 当前工作区的本地补丁；S2/S3 原包和旧矩阵不能覆盖这些差异，读取 Cargo patch 与实际文件后再判断 |

## P0 基础终端核心

### 完成状态与授权

- 记录日期：2026-11-27 17:46 +0800。用户将 UTF-8/Unicode、C0/ESC、CSI、SGR、Cursor Control、Screen Control、16 Colors、Scrolling 列为 P0，并要求根据项目及标准写入计划。
- **P0 整体未完成**。下面区分已实现能力、实现缺口、范围待决定项和缺少验收；不能用“1098 项测试通过”或“B2–B6 completed”替代 P0 逐项验收。
- 本节最初于 2026-11-27 仅交付计划；2026-11-28 用户授权实施，当前进度以步骤表和末尾实施记录为准。P0 整体仍未关闭。
- 每条需求应留下标准版本/功能名、字节输入、模型预期、屏幕/输入或回写结果、平台、证据和例外。暂缓不是实现完成；仍在必选范围内的缺口会阻止 P0 关闭。

### 标准适用方式

| 对照对象 | 计划采用的边界 | 不能据此推断 |
| --- | --- | --- |
| ECMA-48，S10 | 用通用函数名和编码规则描述已选控制子集；逐项登记参数默认值、顺序、取消和异常恢复 | 采用标准作参考不意味着所有控制函数都已实现，也不要求自动实施与桌面终端用途无关的功能 |
| DEC VT，S11/S1 | 基础定位、擦除、上下边界、原点、换行、自动换行及保存恢复先逐项对照；扩展注明 VT 型号或 xterm 来源 | DEC VT 不是单一版本；回报 VT102 标识不证明 VT102/VT220/VT520 全部兼容 |
| XTerm Control Sequences，S1 | 补充亮色、备用屏、鼠标、查询和现代兼容语义；核对页面标示版本及对应段落 | 用 TERM=xterm-256color、采用 VTE 或已实现 SGR 不能证明整张 xterm 表完整覆盖 |
| UTF-8，S12 | 规定码点编码及异常边界，要求跨任意字节分片与整块输入结果一致 | UTF-8 解码成功不能证明字素、Emoji 格宽或双向布局正确 |
| Unicode，S9 | 分开登记 UAX #29 字素、UAX #11 宽度适配、UAX #9 双向布局和字体呈现；执行时冻结具体版本 | Unicode 没有规定所有 Emoji 一律两格；也不能把宽度表或排字依赖当成完整一致性报告 |

若标准或历史实现有不同语义，先记录选定兼容目标和理由，再修改预期。例如 SGR 21 已选择 xterm/ECMA 的双下划线语义，不能为了通过旧 Alacritty 录制而恢复取消粗体。S11 的文字闪烁也是传统基本属性；若 P0 选择该属性集合，B6 的暂缓必须作为未完成保留，不能静默豁免。

### 八类能力的当前判断

下表合并初始矩阵、B7/B8 及当前 P0 实施结果。具体测试和限制见末尾实施记录。

| P0 类别 | 当前判断 | 已实现的基础路径 | 缺口或未完成的验证 | 对应条目 |
| --- | --- | --- | --- | --- |
| UTF-8 / Unicode | 部分完成 | UTF-8/任意字节分片、中文双格、跨分片字素续接、组合 Emoji、逻辑顺序复制和 reflow | 已占字形的行尾扩宽与缩窄、Bidi、复杂文字和完整终端一致性待验收 | U01–U16、B5/B8、P0I |
| C0 / ESC | 常用子集已实现 | BS/HT/CR/LF/VT/FF、视觉 BEL、IND/NEL/RI、RIS、DECSC/DECRC、常用 G0/G1 | 全部 ESC/字符集未覆盖；取消/未知/超参和 G0/G1 已有新增回归，其余字符集及原生验收保留 | D01–D06、D21/D22、I24、P0B |
| CSI | 常用子集已实现 | 定位、插删擦除、制表、滚动、基本查询、矩形复制/填充/擦除 | 矩形属性变更及部分高级查询仍待评估 | C01–C26、D20、B7、P0C |
| SGR | 部分完成 | 常用颜色与文字属性、装饰线、双下划线及 SGR 21 修复 | 5/6/25 已接通模型与呈现；字体选择等仍未实现，原生视觉待验收 | G01–G23、B6/B7、P0D |
| Cursor Control | 基础实现已有，未整体验收 | 移动/定位/显隐/形状、ESC 7/8 与 1048、宽字符边界修复 | DECSC 原点/换行/活动字符集恢复已补齐；真实平台及更广 DEC 扩展仍未完整验收 | C01–C04/C12/C15、D08–D11、I14、B8、P0E |
| Screen Control | 基础子集已实现 | 清屏清行、插删、主/备用屏、重置、左右边界/矩形滚动、固定 80/132 列、双宽/双高行、字符保护/选择性擦除、私有模式保存/恢复、VT52 兼容模式及矩形编辑 | 原生和外部验收见 P0J | C05–C08/C13、D12–D20、D23、I12/I13、P0F |
| 16 Colors | 实现已有，验收记录待补齐 | 基础 8 色和 8 个亮色的前景/背景、39/49 恢复、跨批状态 | 需固定 16 色组合、属性叠加/重置及主/独立窗口实际呈现证据 | G17/G18/G20、E5/E6、P0G |
| Scrolling | 基础实现及模型回归已有，未整体验收 | 上下/左右边界、矩形滚动、历史缓冲、主屏 reflow、宽字符续格 | 区域外保护、首末行、历史/选区/resize 和物理行复制回归通过；真实平台与外部一致性仍待验收 | C09/C10、D03/D07/D18、U05、B8、P0H |

### 建议的必选功能与验收条件

以下用于冻结 P0 的基础范围。已有代码优先补证据或验证边界；只有确认存在实现缺口后才提出修改，不按类别整体重写。

| 验收项 | 计划中的具体检查 | 通过条件与证据入口 |
| --- | --- | --- |
| UTF-8 流 | ASCII、2/3/4 字节、任意单字节分片、跨控制串分片；截断、非法续字节、非法码点 | 整块/分片一致且不丢后续有效输入；替换/丢弃策略可复核，不把编码中的字节误当控制；S12、U01/U02、E6/E8 |
| C0 | BS、HT、CR、LF/VT/FF、SI/SO、BEL；NUL/DEL 和其它未采用 C0 的明确处置 | 光标/文字与选定语义一致；不把终端 XON/XOFF 与传输层流控混为一谈；默认模式和 LNM 分别检查；S10/S11、D01/D02 |
| ESC | IND、NEL、RI、HTS、RIS、ESC 7/8、ASCII/DEC 线绘 G0/G1 | 不同起始列、首末行、上下边界、字符属性及重置后的结果明确；保存恢复检查位置、属性和适用模式，而非只检查坐标；D03–D06/D21、E6/E8 |
| CSI 参数与恢复 | 必选序列的省略/零参数、多参数、边界值、分片、CAN/SUB、未知及超限输入 | 按声明的默认值和有界策略处理；不会执行半个取消序列或把残余参数变成可见乱码；C01–C26、E1/E8 |
| CSI 编辑 | CUP/HVP、CUU/CUD/CUF/CUB、CNL/CPL、CHA/VPA/HPR/VPR、ICH/DCH/ECH、IL/DL、ED/EL、CHT/CBT/TBC、REP、IRM/LNM | 逐个检查屏幕内容、样式、光标及边界，不只比较最终文字；复杂字素 REP 独立注明范围；C01–C17、E6 |
| SGR 基础属性 | 0/1/2/3/4/7/8/9/21/22/23/24/27/28/29，及本项目已有的扩展下划线 | 解析、模型、UI 一致；设置/叠加/取消/0 重置、宽字符和跨批状态有回归；SGR 21 保留粗体并设双线；G01–G21、E5/E6/E8 |
| 光标 | 移动/定位/行列钳制、DECOM、DECAWM、显隐、DECSCUSR、ESC 7/8、1048、1049 独立槽、DSR | 在 1 起算协议坐标与 0 起算内部坐标间正确映射；区域/原点/宽字符/行尾待换行/resize 组合可核对；光标查询和后续写入一致；C15、D08–D11、I12/I14、B8 |
| 屏幕 | ED/EL 与 DECSED/DECSEL、项目已支持的 ED 3、IRM、插删、RIS、主屏/1049 备用屏 | 普通与选择性擦除分别处理保护字符；清除/插入使用正确属性，恢复主屏不丢内容，备用屏不混入历史，切换/重置后模式与保存槽一致；C05–C08/C13、D16/D17、I12、E6/E8 |
| 16 色 | 30–37/40–47、90–97/100–107、39/49 和 SGR 0 | 16 个前景/背景索引完整，组合/反色/粗体/弱化/隐藏/重置及 OSC 局部覆盖关系正确；显示层与模型分开核对，用户设置影响需注明；G17/G18/G20、E2/E5/E6 |
| 滚动 | SU/SD、IND/RI、DECSTBM、边界换行、scrollback、视口脱离、reflow | 区域外内容不变，历史有界，软/硬换行及宽字符占位不改变原文、光标或写入位置；首/末行、空历史、40→10/11→40 和滚动后再缩放有回归；C09、D03/D07、U05、B8 |
| 查询和输入闭环 | 已公告的 DA/DSR/DECRQM/尺寸、Application Cursor、LNM Return、同 worker 回送 | 只报告实际接通能力，逐字节应答有序/有界；布局前延后、队列满、断开及重连不会跨连接回送；E1/E3/E4、B7 本地 PTY 证据 |

SGR 5/6/25、47/1047、左右边界、固定 80/132 列和 DEC ESC #3/#4/#5/#6 物理行尺寸均已实现；字体选择及其他 DEC 屏幕控制仍按下表处置，不能将整类标为全面完成。

### 未解决范围与缺项处置

| 决定项 | 当前事实 | 进入后续实施前需确定 |
| --- | --- | --- |
| 文字闪烁 5/6/25 | 已接通逐格属性和 UI 时序；B6 暂缓由本轮实施覆盖 | 慢闪/快闪分别每 500/250 ms 切换；选区、失焦、断开时保持文字可见；原生视觉待验收 |
| 字体选择、框线/上划线/上下标 | 部分通用 SGR 不存在或未绘制 | 逐项选入或明确排除；若排除，仅声明支持已列 SGR 子集 |
| DEC 屏幕模式 | 47/1047、DECSCNM、DECSTR、左右边界、固定 80/132 列、双高/双宽物理行和 D16/D17 已实现 | 继续逐项补齐并测试其余模式；固定页宽以水平滚动呈现，不开放桌面窗口控制 |
| 完整字素/Emoji | `👩‍💻`、`👋🏽` 和旗帜为双格字素，键帽在当前逻辑行有空位时可扩宽 | 核对运行中行尾扩宽与缩窄、REP 和复杂文字场景，补实际 TUI 验收 |
| Bidi/复杂文字 | 已接通 Unicode 18 Bidi 视觉映射及阿拉伯文、孟加拉文、天城文、古吉拉特文、古木基文跨 ANSI 前景色成形 | 验收其他复杂脚本、字体回退、真实 TUI 和原生呈现 |
| Ambiguous Width、VS15/VS16 | 默认窄宽度，字体变化不完整调整协议列 | 确定固定策略或配置需求并公告，不按 glyph 墨迹宽度修改后续协议列 |
| 8 位 C1、更多 ISO 2022/VT 模式 | 当前为 7 位控制加 UTF-8 的选定范围 | 若纳入需独立处理编码与控制边界；没有实现前明确排除完整 8 位 ECMA/VT 声明 |
| 高级 CSI/DCS/厂商协议 | 选择性擦除、矩形、DECRQSS、XTGETTCAP、Shell integration、图形等缺项 | 沿用 B6 范围决定；若新增到 P0，需列具体指令/参数/验收，不能写“完整 xterm”替代需求 |

远程剪贴板、自动打开目标、远程文件/日志/窗口控制仍遵守现有产品与安全授权；P0 规划不扩大这些权限。NFC/NFD 保留原文也不自动作为缺陷。

### P0 待办顺序

P0A–P0J 是已授权的核验/补齐计划，pending 不表示已有能力不存在。B0–B8 的历史结果保留；按当前阶段顺序推进，不创建 Worker。

| Step | Status | Deliverable | Verification | Notes |
| --- | --- | --- | --- | --- |
| P0A | completed | 冻结八类支持范围、标准版本和待决定项 | 每项映射 S1/S9–S13、E1–E8 与已有 C/G/D/I/U ID | 2026-11-28 用户授权继续实施 |
| P0B | completed | C0/ESC 基础及异常恢复证据/缺口方案 | 默认/LNM、SI/SO、保存属性、分片/取消/未知序列 | 先复现；不自动加入所有字符集 |
| P0C | completed | CSI 参数、编辑、查询一致性 | 默认值、多参数、边界、拥塞与同连接响应 | 不将高级 CSI 缺项藏在“支持 CSI”标签中 |
| P0D | completed | SGR 已实现属性验收及未实现属性取舍 | 设置/叠加/重置、SGR 21、5/6/25 的明确决定 | 5/6/25 已实现；仅完成选定 SGR 子集，原生视觉见 J |
| P0E | completed | 光标/原点/边界/保存恢复闭环 | 模型坐标、DSR、行尾、宽字符、resize、后续写入 | 保存模式/活动字符集、原点 CPR 及 B8 回归通过；原生验收见 J |
| P0F | completed | 屏幕模式与清屏/插删验收 | 主/备用内容、保存槽、历史、重置及当前实现矩阵 | 所选屏幕模式、VT52 兼容子集与 D20 活动页矩形指令已实现并自动验证，外部验收见 P0J |
| P0G | pending | 16 色模型到 UI 的验收记录 | 全部基础/亮色索引、前背景组合、属性/默认色恢复 | 256 组合模型/呈现通过；用户原生视觉待补 |
| P0H | completed | 区域滚动、历史与重排组合验收 | 首末行、区域外不变、软/硬换行、宽字符和复制 | 新增区域保护场景与已有 scrollback/reflow 全量回归通过 |
| P0I | in_progress | UTF-8/Unicode 范围、数据版本与一致性决定 | 单字节分片、异常编码、组合/Emoji、UAX 样本、列/光标/复制 | 字素跨行扩宽、Bidi 格映射及阿拉伯文、孟加拉文、天城文、古吉拉特文、古木基文跨 ANSI 前景色成形已接通。原生呈现与其他复杂文字待验收 |
| P0J | pending | 八类验收汇总与 P0 关闭报告 | 所选 vttest、真实本地 PTY/SSH、各 CI 原生平台、用户 GUI、仓库门禁 | 继承 B7 待验收，不以交叉编译替代原生运行 |

### P0 关闭条件与证据格式

1. 八类逐项有明确的必选、非目标/不适用和待决定列表；待决定项已解决。每个排除项给出标准条目、产品理由和兼容性影响；缺失必选项不能通过“暂缓”关闭。
2. 每项区分实现状态和验收状态。记录 commit/工作区版本、依赖及本地补丁、平台/target、输入字节、预期/实际、执行时间和结果位置。只列总测试数量不足以证明覆盖。
3. 验证预期来自所选标准条目；不要镜像实现或把当前有争议的行为直接固化为唯一正确预期。旧录制与已选标准冲突时保留差异及解释。
4. 任意分片、同批交错、跨模式、边界、重置、取消/未知/超长、拥塞和重连都按适用范围核对。未知或不支持的查询不应虚假公告为已支持。
5. vttest 记录所选菜单/测试项和 VT/xterm 目标，不把它当完整规范认证；Unicode 测试冻结 UAX 版本及对应官方数据，标出终端适配规则和未覆盖项目。
6. 对已实现的本地 PTY 证据可复用并记录版本；真实 SSH、原生 Windows/macOS/Linux 和 GUI 验收分别留证。缺 SDK/runner 或未执行的测试继续标待验证，交叉 check/build 不计作原生运行通过。
7. 运行阶段按 AGENTS.md 完成 fmt/check/严格 Clippy/test、文档/tracker 和目标平台门禁；GUI 视觉由用户确认，不自行捕获应用截图作为验收证据。
8. 2026-11-27 仅交付计划，2026-11-28 已授权并启动运行时实现与新增回归。B7 原有未完成验收与 P0 缺项均保留；只有上述条件满足后才能将 P0 整体标为完成。

## CSI 与查询

以下至 Unicode 节为起始矩阵，当前差异按 B7/B8 与末尾 P0 实施记录覆盖。

以下结合 S1–S3、E1–E4；应答共同受有界队列约束。

| ID | 指令或能力 | 状态 | 当前行为或缺口 |
| --- | --- | --- | --- |
| C01 | `CSI A/B/C/D` | 有 | 光标上下左右 |
| C02 | `CSI E/F` | 有 | 前后行并回行首 |
| C03 | `CSI G/H/f/d` | 有 | 列、行、行列定位 |
| C04 | `CSI a/e` | 有 | 相对列、行定位 |
| C05 | `CSI @/P/X` | 有 | 插入、删除、擦除字符 |
| C06 | `CSI L/M` | 有 | 插入、删除行 |
| C07 | `CSI J` 的 `0/1/2/3` | 有 | 清屏区域、历史 |
| C08 | `CSI K` 的 `0/1/2` | 有 | 清行区域 |
| C09 | `CSI S/T` | 有 | 上下滚动 |
| C10 | `CSI I/Z/g` | 有 | 前后制表、清制表位 |
| C11 | `CSI b`，REP | 部分 | 重复前一个可打印码点；零宽后缀不替换候选，控制/转义序列和 REP 本身会清除候选；不重放完整多码点字素 |
| C12 | `CSI s/u` | 有 | 光标保存/恢复，不代表左右边界支持 |
| C13 | `CSI 4 h/l`，IRM | 有 | 插入模式 |
| C14 | `CSI 20 h/l`，LNM | 部分 | 能记录模式；LF 调用 linefeed，Enter 未按模式切换；语义差异待复现 |
| C15 | `CSI 5n/6n` | 有 | 普通状态/光标查询；原点等边界未完整验证 |
| C16 | `CSI ?6n` | 无 | 私有 DSR 未接通 |
| C17 | 其他 DSR | 无 | 当前主要处理普通 5/6 |
| C18 | DA1/DA2 | 有 | 主属性 `CSI ?6c`；次属性含终端库版本，不是 AxSSH 版本 |
| C19 | DA3 | 无 | 无第三级属性应答 |
| C20 | DECRQM | 部分 | 底层已知模式可报告，应用额外处理的 1015/1016 等未完整纳入 |
| C21 | `CSI 14t/16t/18t` | 有 | 文本区像素、单格像素、行列数；含布局前延后边界 |
| C22 | `CSI 22t/23t` | 有 | 标题栈 |
| C23 | `CSI 13t/15t/19t` | 无 | 不拥有窗口/全屏几何时不应答，不伪造文本区值 |
| C24 | 其余窗口移动/缩放/最大化/最小化 | 无 | 无通用窗口操作处理 |
| C25 | 窗口/图标标题查询、XTVERSION | 无 | 无专用报告 |
| C26 | SGR 栈、调色板栈 | 无 | 无 xterm 对应栈操作 |

## SGR

以下结合 S1–S3、E2/E5；parser 认识但模型忽略的属性仍记为无。

| ID | 参数或能力 | 状态 | 当前行为或缺口 |
| --- | --- | --- | --- |
| G01 | `0` | 有 | 重置 |
| G02 | `1` | 有 | 粗体，传递字重 |
| G03 | `2` | 有 | 弱化，通过显示亮度处理 |
| G04 | `3` | 有 | 斜体 |
| G05 | `4`、`4:1` | 有 | 单下划线 |
| G06 | `4:2` | 有 | 双下划线 |
| G07 | `4:3/4:4/4:5` | 有 | 波浪/点/虚线绘制路径 |
| G08 | `5/6` | 无 | parser 识别慢/快闪，模型不应用；光标闪烁不能代替文字闪烁 |
| G09 | `7` | 有 | 反色，包括空格背景 |
| G10 | `8` | 有 | 隐藏文字和装饰 |
| G11 | `9` | 有 | 删除线 |
| G12 | `10–19` | 无 | 协议字体选择 |
| G13 | `20` | 无 | Fraktur |
| G14 | `21` | 部分，语义不同 | xterm 为双下划线；锁定 parser 生成 CancelBold；当前双线走 4:2 |
| G15 | `22/23/24/27/28/29` | 有 | 取消对应属性 |
| G16 | `25` | 无实际效果 | 文字闪烁未实现 |
| G17 | `30–37/40–47` | 有 | 基础前景/背景 |
| G18 | `90–97/100–107` | 有 | 亮色前景/背景 |
| G19 | `38/48` 索引色、RGB | 有 | 常见分号/冒号形式，不推断支持全部色彩空间 |
| G20 | `39/49` | 有 | 默认色 |
| G21 | `58/59` | 有 | 下划线颜色设置/恢复 |
| G22 | 边框、圈框、上划线 | 无 | 未接通属性 |
| G23 | 上标、下标 | 无 | 未接通属性 |

## DEC VT、ESC 与字符集

逐项能力不构成某一 VT 型号的完整仿真声明。

下表是 2026-11-27 初始核对时的协议基线快照。实施后的当前状态以“八类能力的当前判断”、B7 矩阵和末尾按日期记录的实施结果为准。

| ID | 指令或能力 | 状态 | 当前行为或缺口 |
| --- | --- | --- | --- |
| D01 | BS/HT/CR/LF/VT/FF | 有 | 基本控制行为 |
| D02 | BEL | 部分 | 短暂视觉提示 |
| D03 | IND/NEL/RI | 有 | 索引/换行/反向索引 |
| D04 | DECSC/DECRC，ESC 7/8 | 有 | 光标状态保存/恢复 |
| D05 | RIS，ESC c | 有 | 状态重置 |
| D06 | DECALN，ESC #8 | 有 | 对齐测试 |
| D07 | DECSTBM | 有 | 上下滚动区域 |
| D08 | DECOM，?6 | 有 | 原点模式；查询联动边界待验证 |
| D09 | DECAWM，?7 | 有 | 自动换行 |
| D10 | DECTCEM，?25 | 有 | 光标显隐，与同步输出独立 |
| D11 | DECSCUSR | 部分 | 主要 0–6 形状/闪烁，未覆盖 xterm 全部扩展 |
| D12 | DECCOLM，?3 | 部分 | 清屏/重置滚动区，不切换 80/132 列 |
| D13 | DECSCNM，?5 | 无 | 全屏反显 |
| D14 | VT52 模式 | 无 | 无完整 VT52 仿真 |
| D15 | DECSTR | 无 | 无软重置分派 |
| D16 | DECSCA | 无 | 字符保护 |
| D17 | DECSED/DECSEL | 无 | 选择性擦除 |
| D18 | DECLRMM/DECSLRM | 无 | 左右边界 |
| D19 | ESC #3/#4/#5/#6 | 无 | 双高/双宽/行属性 |
| D20 | DEC 矩形操作 | 无 | 无对应编辑分派 |
| D21 | ASCII、DEC 线绘字符集 | 有 | 常用 G0/G1 指定及 SI/SO 调用 |
| D22 | 完整 ISO 2022 字符集 | 部分 | 可指定部分 G0–G3；单次移位/国家/动态字符集等不完整 |
| D23 | DEC 私有模式保存/恢复 | 无 | 无完整 CSI ? … s/r |

## 输入、鼠标、屏幕与字符串协议

| ID | 指令或能力 | 状态 | 当前行为或缺口 |
| --- | --- | --- | --- |
| I01 | 普通方向/导航键 | 有 | 输入编码已接通 |
| I02 | Application Cursor，?1 | 有 | 普通 CSI 与 SS3 切换 |
| I03 | F1–F24 | 有 | 常见 xterm 编码，不推断所有修饰组合 |
| I04 | 修饰导航/功能键 | 有 | 常见 Shift/Alt/Ctrl |
| I05 | Application Keypad，ESC =/> | 部分 | 底层记模式，输入无完整数字小键盘 SS3 编码 |
| I06 | 鼠标 1000/1002/1003 | 有 | 点击/拖动/移动 |
| I07 | 鼠标编码 1005/1006/1015/1016 | 有 | UTF-8/SGR/urxvt/像素坐标；模式查询不足见 C20 |
| I08 | 旧式 ?9 X10 模式 | 无 | 传统 X10 坐标格式不等于支持该开关 |
| I09 | 1001 Highlight Tracking | 无 | 未实现 |
| I10 | Focus Reporting，1004 | 有 | 实际启用后发送 |
| I11 | Alternate Scroll，1007 | 有 | 已接通 |
| I12 | 备用屏 1049 | 有 | 切屏/光标恢复 |
| I13 | 备用屏 47/1047 | 无 | 锁定 parser 无对应模式映射 |
| I14 | 独立保存光标模式 1048 | 无 | 不等于 D04 |
| I15 | Bracketed Paste，2004 | 有 | 完整事务；应用规范化换行/移除 ESC，有大小限制 |
| I16 | Synchronized Output，2026 | 有 | 结束序列或上游约 150 ms 超时后发布完整帧 |
| I17 | Kitty keyboard/扩展 CSI-u | 策略禁用 | 当前配置关闭，不等于普通 CSI u 光标恢复 |
| I18 | modifyOtherKeys | 无 | 未接通实际输入编码 |
| I19 | DCS DECRQSS | 无 | 无状态字符串处理器 |
| I20 | DCS XTGETTCAP | 无 | 无能力查询处理器 |
| I21 | Sixel/ReGIS | 无 | 无图形处理器 |
| I22 | Kitty Graphics/iTerm2 图片 | 无 | 当前不开放 |
| I23 | 7 位 ESC [、ESC ] | 有 | 常见 CSI/OSC 入口 |
| I24 | 8 位 C1，0x9B/0x9D/0x9C | 无完整支持 | 主解析边界为 7 位控制，UTF-8 支持不等于 C1 支持 |

## OSC：xterm 指令逐项基线

按 S1 的 OSC 表列项；保留编号不计功能缺失。

| ID | OSC | 功能 | 状态与当前边界 |
| --- | --- | --- | --- |
| O00 | 0 | 图标名和标题 | 部分：仅运行时 Tab 标题，无独立图标名 |
| O01 | 1 | 图标名 | 无 |
| O02 | 2 | 窗口标题 | 部分：映射为 Tab 标题 |
| O03 | 3 | X 窗口属性 | 无 |
| O04 | 4 | 调色板设/查 | 部分：RGB、索引 0–255；无颜色名及特殊色索引 |
| O05 | 5 | 特殊颜色 | 无 |
| O06 | 6 | 特殊色开关 | 无 |
| O10 | 10 | 文本前景 | 部分：RGB 设/查，无颜色名 |
| O11 | 11 | 文本背景 | 部分：RGB 设/查，无颜色名 |
| O12 | 12 | 文本光标 | 部分：RGB 设/查，无颜色名 |
| O13 | 13 | 指针前景 | 无 |
| O14 | 14 | 指针背景 | 无 |
| O15 | 15 | Tektronix 前景 | 无 |
| O16 | 16 | Tektronix 背景 | 无 |
| O17 | 17 | 选区背景 | 无 |
| O18 | 18 | Tektronix 光标 | 无 |
| O19 | 19 | 选区前景 | 无 |
| O21 | 21 | DECSWT 标题 | 无 |
| O22 | 22 | 鼠标指针形状 | 支持单形状设置和恢复、主/备用屏隔离。kitty 形状栈和查询仍待评估。 |
| O46 | 46 | 日志文件 | 无；应用日志不等于该协议支持 |
| O50 | 50 | xterm 字体设/查 | 无该语义，另接受旧式 CursorShape |
| O51 | 51 | Emacs Shell 保留项 | 保留 |
| O52 | 52 | Clipboard/Selection | 部分，见子项 |
| O60 | 60 | 已允许功能查询 | 无 |
| O61 | 61 | 禁用子项查询 | 无 |
| O62 | 62 | 可用子项查询 | 无 |
| O104 | 104 | 调色板重置 | 有：单个/多索引/无参数全部重置 |
| O105 | 105 | 特殊色重置 | 无 |
| O106 | 106 | 特殊色模式 | 无 |
| O110 | 110 | 前景重置 | 有 |
| O111 | 111 | 背景重置 | 有 |
| O112 | 112 | 文本光标重置 | 有 |
| O113 | 113 | 指针前景重置 | 无 |
| O114 | 114 | 指针背景重置 | 无 |
| O115 | 115 | Tektronix 前景重置 | 无 |
| O116 | 116 | Tektronix 背景重置 | 无 |
| O117 | 117 | 选区背景重置 | 无 |
| O118 | 118 | Tektronix 光标重置 | 无 |
| O119 | 119 | 选区前景重置 | 无 |
| OI | 大写 I | Sun 图标文件 | 无 |
| Ol | 小写 l | Sun 窗口标题 | 无 |
| OL | 大写 L | Sun 图标标签 | 无 |

## OSC 子项、差异与常见扩展

| ID | 子项 | 状态与当前边界 |
| --- | --- | --- |
| OT1 | 标题原文 | 部分：底层 trim 首尾空白，应用截到 512 字节；标题栈及空标题已有代码/测试 |
| OC1 | 颜色格式 | 部分：接受 #…、rgb:…，不接受 red 等颜色名 |
| OC2 | 连续动态颜色 | 部分：从 10/11/12 开始，仅处理到 12，不继续到 13–19 |
| OC3 | 查询与后续设置同批到达 | 静态推导待复现：整批 advance 后 drain，以批结束颜色应答，需区分查询到达时状态 |
| OQ1 | 协议事件队列 | 有界容量 16，满时诊断并丢事件，影响标题/查询/剪贴板，不保证无限应答 |
| OF1 | BEL、7 位 ST 结束 | 底层均支持；项目 OSC 用例主要覆盖 BEL，ST 专项不足 |
| OF2 | 应答终止符 | 底层沿用查询 BEL/ST，项目级往返待验证 |
| OF3 | OSC 跨输入块 | parser 保留状态，专项分片不足；中文 UTF-8 分片测试不能替代 |
| O52a | c 写默认剪贴板 | 有：默认关闭，开启后限 64 KiB UTF-8 文本 |
| O52b | c;? 读默认剪贴板 | 有：开启设置后逐次确认；20 秒超时及连接/权限代次撤销 |
| O52c | p、s | 策略禁用：仅允许 Clipboard，不开放 Selection |
| O52d | q、cut buffers 0–7 | 无 |
| O52e | 多目标如 cp | 部分：只取首字符，不遍历列表 |
| O52f | 空目标 | 语义不同：当前默认 c，xterm 默认 s0 |
| O52g | 空数据 | 有：空 Base64 解码为清空文本 |
| O52h | 无效 Base64 | 语义不同：当前忽略，xterm 定义清空 Selection |
| O52i | 二进制剪贴板 | 无：解码后必须为 UTF-8 文本 |
| O08a | OSC 8 链接起止 | 有：非空 URI 开始、空 URI 结束 |
| O08b | 可打开 scheme | HTTP(S) 及按会话来源验证的 `file://`，均需用户显式操作 |
| O08c | URI 长度 | VTE 限制 96 KiB 和 16 参数，格内 URI 限制 2 KiB |
| O08d | id 分组 | ID、URI 和运行时代次一致的链接可跨行高亮，最多 128 个可见区间 |
| X07 | OSC 7 主机/目录 | 已实现：会话内按格定位、同 SSH 端点 SFTP |
| X09 | OSC 9 通知 | 文本通知，默认关闭，与 OSC 9;4 独立分派 |
| X094 | OSC 9;4 进度 | 已实现：运行时 Tab 进度，状态 0–4 |
| X50 | OSC 50;CursorShape=N | 有：0/1/2 为块/竖线/下划线，不是 O50 字体功能 |
| X133a | OSC 133;A | 提示符开始 |
| X133b | OSC 133;B | 命令输入开始 |
| X133c | OSC 133;C | 输出开始 |
| X133d | OSC 133;D | 结束、可选退出码及失败标记 |
| X633a | OSC 633;A/B/C/D | 复用 133 命令标记 |
| X633e | OSC 633;E | 无：命令行报告 |
| X633p | OSC 633;P | 支持 Cwd，仅展示无主机的绝对目录 |
| X66 | OSC 66 | 单行分数缩放及 1/2 格显式宽度 |
| X99 | OSC 99 | 桌面纯文本标题/正文及能力应答 |
| X777 | OSC 777;notify | 桌面纯文本标题/正文 |
| X1337c | OSC 1337;CursorShape | 无，不等于旧式 X50 |
| X1337d | OSC 1337;CurrentDir | 无 |
| X1337h | OSC 1337;RemoteHost | 无 |
| X1337m | OSC 1337;SetMark | 无 |
| X1337v | OSC 1337;SetUserVar | 无 |
| X1337f | OSC 1337;File / MultipartFile | 有界 PNG/JPEG 行内图片 |
| X1337p | OSC 1337;Copy | 无 |
| X1337s | OSC 1337;ReportCellSize | 无，不等于 CSI 尺寸查询 |
| X5113 | OSC 5113 | 确认后接收单个普通文件到下载目录 |
| X5522 | OSC 5522 | 默认剪贴板的纯文本与 HTML，有界分片、读取确认 |

## Unicode

依据 S9、E1/E2/E5/E6。字符宽度、字形墨迹、字素簇和终端格坐标不是同一个量；UTF-8 解码成功不能推断完整 Unicode 合规。

| ID | 能力 | 状态 | 当前行为或缺口 |
| --- | --- | --- | --- |
| U01 | UTF-8 解码 | 有 | VTE 处理、跨批保留状态 |
| U02 | UTF-8 分片 | 有 | adjacent_wide_characters_keep_two_cell_columns_across_output_chunks 遍历中文各字节拆点；已有测试，本轮未重跑 |
| U03 | 中文/全角双格 | 有 | 首格/续格、光标、命中、选区复制 |
| U04 | 零宽组合字符 | 有基础支持 | 挂到前一 cell、保留码点，不等于完整字素分段 |
| U05 | 主屏 reflow | 有 | 软/硬换行、宽字符、光标；备用屏不重排 |
| U06 | 字体回退 | 有 | 自带/系统字体，实际覆盖随已安装字体变化 |
| U07 | VS15/VS16 | 选定子集已实现 | 同行扩宽或随自动换行扩宽。缩窄、无法换行或目标行不足两格时保留原占格 |
| U08 | ZWJ Emoji | 选定子集已实现 | 连续输入在同一个主格续接，常见 ZWJ Emoji 使用两格 |
| U09 | 肤色/旗帜/键帽 | 选定子集已实现 | 肤色与旗帜使用同一双格，键帽在同行或可用的下一行扩宽 |
| U10 | Extended Grapheme Cluster | 部分 | 使用锁定分段库续接已写入的主格，单格保留最多 63 个后续码点 |
| U11 | Ambiguous Width | 部分 | 使用库默认宽度，未见终端级可选宽/窄策略 |
| U12 | UAX #9 Bidi | 部分 | 达到 Unicode 18 算法和括号数据基线。终端有界段落与视觉/逻辑映射已接通，原生呈现待验收 |
| U13 | 复杂文字连写 | 部分 | 阿拉伯文、孟加拉文、天城文、古吉拉特文和古木基文跨 ANSI 前景色成形已接通。其他脚本、字体回退和原生呈现待验收 |
| U14 | NFC/NFD | 不主动执行 | 保留原文，不自动算缺陷或授权正规化 |
| U15 | GBK/Big5 等编码 | 无 | 未见终端编码切换/转码路径 |
| U16 | Unicode 一致性 | 部分 | Unicode 17 字素分段、Unicode 18 Bidi 至 L2 及配对括号官方数据通过。网格宽度、复杂文字和原生呈现按另列场景验收 |

可复核样本 `mixed_latin_han_and_zwj_emoji_keep_cell_positions_through_reflow` 检查 `👩‍💻` 的两格跨度、相邻中英文坐标和 resize 前后复制。终端格宽比较使用上文核定的数据与具体序列。

## 实施顺序

每阶段按先复现、再确定支持条件、最后验证的顺序推进。矩阵中的历史与厂商扩展由 B6 及最新 P0 实施范围逐项决定。

| Step | Status | Deliverable | Verification | Notes |
| --- | --- | --- | --- | --- |
| B0 | completed | base 参考、来源与入口归档 | 文档/tracker/skill/diff 检查 | 文档完成不代表能力补齐 |
| B1 | completed | 最小复现样本与支持范围决定 | 分片/同批时序/逐字节应答，冻结期望和政策 | 本机字节样本完成 |
| B2 | completed | CSI/SGR 子集方案 | G14/G08/C14/C20，解析到呈现/输入/回写 | 不预先决定升级或修改上游 |
| B3 | completed | DEC/备用屏/键鼠范围方案 | I05/I13/I14/D12，模式开关与查询一致 | 不宣称某型号全仿真 |
| B4 | completed | OSC 范围与差异方案 | OC3/O52e/f/h/O08d、BEL/ST、批次/拥塞 | 保留授权/代次/资源上限 |
| B5 | completed | Unicode 字素/格宽/布局策略 | U07–U13，reflow/删除/选区复制/光标/混合脚本 | 视觉由用户验收 |
| B6 | completed | 扩展取舍记录 | Shell integration/DCS/图形/C1 的真实需求及安全边界 | 不因规范收录而默认启用 |
| B7 | blocked | 实施后逐项状态与双语说明 | 定向回归、仓库 Cargo 门禁、原生平台验收 | 自动化已通过，等待原生 GUI 和真实 SSH 验收 |
| B8 | completed | 双格字符重排光标修复 | 10/11 列、复制、后续写入与历史 | 模型专项及全量通过 |

## 后续模型的核验与安全要求

1. 先读本计划、最新锁文件和 E1–E7，逐项重验；兼容声明回到 S1–S9，不能把聊天结论当规范原文。
2. 获准实施后，先说明状态/操作/生命周期归属：terminal core 管解析和格状态；application 管授权、用户意图和连接路由；UI 管呈现；transport 管 I/O。保持既有架构边界。
3. 区分缺项与策略。不得以补全标准为由自动开放远程剪贴板读取、非 HTTP(S) 外部打开、远程文件/日志/窗口控制或图片协议；保留 host-key、短期凭据、撤销和连接代次检查。
4. 字符串、缓冲、队列、高频事件必须有界。DTO 截断不证明 parser 原始缓冲有界，也不能为保证无限应答移除背压。
5. 未来协议用例覆盖 BEL/ST、任意序列/UTF-8 分片、同批交错设/查、取消/未知序列、畸形/超长参数、拥塞；只核对输出文字或镜像实现不足以证明兼容。
6. Unicode 用例保留原文并核对字素、逻辑列、视觉跨度、reflow、光标及复制；选定 UAX 版本和终端适配策略，不用“画面上像一个图形”证明宽度正确。
7. 分别记录单元/集成、真实 SSH/PTY/设备和跨平台结果；GUI 视觉由用户验收，遵守 AGENTS.md，不自行截图作为正确性证据。
8. 原归档阶段不执行用例的限制已由 2026-11-28 用户实施授权更新。命令/依赖/模块边界变化仍按仓库规则同步双语说明与 tracker，实际验证后再升级“待验证”状态。

## 初始归档验证

- 已完成：实现/已有测试的只读核对、规范和锁定 crate 阅读。
- 本轮文档验证：见[月度记录](../../changes/2026/11.md)“终端协议 base 计划归档”。
- 未完成：协议补齐、vttest/Unicode 一致性执行、真实 transport/GUI/跨平台验收。
- 最后更新时间：2026-11-27 14:34 +0800。

## B1 范围决定

- 父模型统一使用锁定 VTE 的语义回调和 Alacritty 格状态。通过同步解析回调核对模式与颜色的即时状态。
- B2 改 SGR 21、LNM 和 1015/1016 查询。文字闪烁保留评估。
- B3 优先接通独立光标保存和恢复。上游切屏 API 会重置备用格，47/1047 需要核对独立缓冲语义，不与 1049 简单等同。小键盘和窗口列数先核对现有平台契约。
- B4 改 OSC 颜色应答时序，覆盖 BEL/ST、分片和拥塞。剪贴板与链接遵循现有用户授权和打开规则。
- B5 在格、光标、选择、复制和重排层固定当前列宽策略与差异。B6 明确扩展取舍，B7 记录实际通过的验证。

验证：`cargo test --locked --offline --lib terminal::tests::protocol_base` 在修改运行时代码前复现五项预期失败。

## B5 Unicode 策略

- 以锁定 `unicode-width 0.2.3` 内置的 Unicode 18.0.0 表作为当前宽度数据，以窄宽度解释 East Asian Ambiguous 字符。协议字符格继续累加码点宽度，零宽组合字符保留在所属字符格。没有协议侧正规化。
- 排字层可对同样式字素成分合并呈现。字体、Variation Selector 和字形墨迹不移动协议光标或列范围。若引入 UAX #29 的完整字素分段或 UAX #9 的双向布局，需先定版 UAX 数据和目标终端，与 TUI 共同核对逻辑列、软换行、写入、擦除、选择、复制和编辑。
- 单字节分片后，测试样本宽度为：中＋组合符 2、👩‍💻 4、♥＋VS15/VS16 各 1、👋🏽 4、🇨🇳 2、1️⃣ 1、· 1。阿拉伯文及天城文样本按逻辑顺序复制。专项核对 40→11→40 列的光标和复制，及按格删除组合字符。
- B8 修复前，同一混合样本缩到 10 列时在首行末尾为 👋 插入占位格。文本保持完整，但光标落在末尾 Z 上，恢复 40 列后为第 22 列（0 起算），预期第 23 列。修复与验证见 B8。未运行 UAX 一致性套件。

## B6 扩展取舍

以下保留 2026-11-27 的决定；后续各轮实施结果以本页 P0 日期记录为准。2026-11-28 已实现文字闪烁、47/1047、DECSCNM/DECSTR、左右边界、固定 80/132 列和双宽/双高行；application keypad 及其他暂缓项仍按表中条件处理。

| 范围 | 本轮决定 | 再评估条件 |
| --- | --- | --- |
| SGR 5/6/25 文字闪烁 | 暂缓。保留属性与呈现需求记录 | 有实际 TUI 需求后验证减弱动效、可读性、帧 invalidation 和原生平台表现 |
| DEC 47/1047，80/132 列，双宽/双高行，application keypad | 1048 已支持；47/1047、固定列与 ESC #3/#4/#5/#6 已在后续记录中实现；application keypad 仍暂缓，物理小键盘走平台逻辑输入 | 有可复现的应用需求和跨平台输入证据 |
| OSC 7/133/633 与厂商目录/命令元数据 | 2026-12-02 已接入 OSC 7、133、633 的 A/B/C/D 和 Cwd；主机、目录与退出码仅为会话数据 | 先明确现有用户操作的交互用途、来源提示及长度上限，再用隔离测试验证 |
| DECRQSS/XTGETTCAP、其他 DSR/DA3 | 暂缓 | 以实际 TUI 的确切查询和常量应答为依据，只公告已接通能力 |
| Sixel、ReGIS、Kitty Graphics、iTerm2 内联图片 | 保持关闭 | 需要明确产品需求、解码/尺寸/内存限额、隔离和 UI 所有权设计 |
| 8 位 C1、Kitty 键盘/CSI-u、modifyOtherKeys | 暂缓 | 先验证 UTF-8、C1 与键盘协商，避免影响普通文字、IME 和平台快捷键 |
| OSC Selection/多目标、自动打开 URI、远程文件/日志/窗口控制 | 保持当前的单默认剪贴板与显式 HTTP(S) 打开策略 | 扩大权限需要直接产品授权及独立安全验收 |

## B7 实施后矩阵变更

| 基线条目 | 当前实现 |
| --- | --- |
| C14 | LNM 开启后 LF/VT/FF 到下一行首列，Return 发送 CRLF。IND 保持当前列。 |
| C20、I07 | DECRQM 读取 1015/1016 的即时开关状态。1016 在 SGR 模式下采用像素。 |
| C21 | 14t/16t 按收到的顺序进入同一个有界查询队列，布局前保留最多 16 个待应答测量请求。18t 按行列数立即应答。 |
| G14 | SGR 21 设置双下划线并保留粗体。24/22 分别清除下划线/粗体和弱化。 |
| I14 | 1048 保存和恢复当前屏的光标，主屏和 1049 备用屏各有自己的保存槽。 |
| OC3、OF1–OF3、OQ1 | OSC 查询按到达时的调色板应答，并沿用 BEL/ST。完整终止后才分派，取消、超长或参数过多的序列被丢弃。 |
| O52e/f/h | 单目标 c 和空目标可用。多目标及畸形负载被忽略。有效空数据清空文本。默认关闭，逐次读取确认。 |
| O08c/d | URI 最长 2 KiB，ID 最长 256 字节，同行连续格按链接身份分组。跨行范围继续列为待评估。 |
| U07–U13 | 保持按码点计列和逻辑顺序复制。已验证样本和上游光标差异见 B5。 |
| D16/D17 | DECSCA 设置写入字符的 protected 属性；DECSED/DECSEL 按 0/1/2 只擦除未保护字符。DECSC 保存该写入属性；普通 ED/EL 保持无条件擦除。 |
| D14 | 支持 VT100 的 VT52 兼容切换、光标/屏幕指令、身份应答、图形字符与方向/PF 键。 |
| D20 | 支持活动页 DECCRA、DECFRA、DECERA 与 DECSERA，包含 DECOM、重叠复制、保护字符和双格边界。 |
| D23 | XTSAVE/XTRESTORE 已支持 AxSSH 的模式子集。按参数顺序保存和恢复，备用缓冲、鼠标跟踪及编码各有共享槽。 |

B6 记录了其余扩展的取舍。与 xterm 对照时，SGR 21、1048、单格像素报告和 OSC 应答终止符可分别在 SGR、DECSET/DECRST、XTWINOPS 和 Operating System Commands 段定位。[XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

实际验证与人工验收状态见 [current.md](../../current.md)。

### 本轮验证

- 13 项 base 字节回归、macOS 原生 PTY 调色板应答往返、完整 1095 项 Rust 测试通过（506 library、582 binary、7 integration）。
- VTE std/ansi 54 项和无默认特性 34 项通过。已核对 vendored 源码与原始 crate 的差异和许可证。
- macOS ARM64 原生 fmt、locked/offline check、严格 all-target Clippy，及 CI 同款目标 check/Clippy/build 通过。Rust 1.92 locked/offline check 使用本机校验过的匹配 Skia 归档通过。
- Windows x86_64 经 cargo-xwin 交叉 check、严格 all-target Clippy、build 通过，产物确认为 x86-64 PE32+。认证提示中的 profile 快照改用 Box，消除已有的 Windows 大枚举告警。原生 Windows 测试、Windows ARM64、Intel macOS 与 Linux 交由相应 CI。
- Markdown/双语配对、图标生成、翻译、tracker、项目 skill 和 diff 检查通过。真实 SSH 服务器、vttest、UAX 全套一致性及原生 GUI 人工验收待执行。
- 本轮最后更新：2026-11-27 16:13 +0800。

## B8 宽字符重排后的光标

- 修复位于 `vendor/alacritty_terminal/src/grid/resize.rs`。双格字符移到下一行时，前一行末尾的占位只消耗显示列。光标判断是否跨行及其下一行列号使用实际移走的源格数。
- `123456789中Z` 在 40→10→40 列后回到第 12 列（0 起算），继续写入 `!` 得到 `123456789中Z!`。40→11→40、混合 Unicode、恰好填满一行和滚动历史也有回归覆盖。
- 101 项终端模型定向及 1098 项全量 Rust 测试通过。Alacritty 搭配原版 VTE 时，132 项单元测试、45 项录制测试和 1 项 doctest 通过。搭配 AxSSH VTE 时，录制测试 44 项通过，旧 `underline` 录制对 SGR 21 的预期与 B2 的双下划线语义不同。AxSSH 有单独回归覆盖该语义。
- macOS ARM64 与 Windows x86_64 通过 check、严格 Clippy 和链接。Rust 1.92 检查通过。更新于 2026-11-27 17:25 +0800。

## 2026-11-28 P0A 实施范围

- 授权：用户要求继续完善；已完成环境预检和 plan-first，保持现有依赖版本与 SSH/OSC 权限边界。
- 兼容目标：S10 的通用函数命名、S11 的基础 VT 行为、S1 的 xterm patch 411（2026-08-23）补充语义，以及 S12 的 UTF-8 流。不声明完整 VT 型号或完整 xterm。
- 基础必选：八类能力表及必选验收表中的常用 C0/ESC、CSI 编辑/查询、SGR 颜色/样式、光标保存恢复、主/备用屏、16 色、上下滚动、UTF-8 分片。文字闪烁 5/6/25 选入，必须补齐模型到 UI，不能仅记录 parser 支持。
- 屏幕扩展：首轮补 47/1047，后续补 DECSCNM、DECSTR、左右边界、DECCOLM 固定 80/132 列和 DEC 双宽/双高行；不以 1049 或自由缩放代替。
- Unicode：本轮验证合法/非法 UTF-8 恢复、中文/组合字符和当前列策略；完整 EGC、VS 列宽与 Bidi/复杂文字继续保留未完成，P0I 不因策略记录而关闭。宽度数据沿用锁文件，不升级依赖或正规化原文。
- 不扩展的产品权限：远程窗口/日志/文件控制、剪贴板 Selection、多目标、自动打开、图形解码与键盘协商。扩展清单和理由沿用 B6，不将安全禁用算作已实现。
- 实施顺序：P0B/C 先添加可读字节场景并复现，随后补 SGR 闪烁、47/1047，核对光标/16 色/滚动/UTF-8，最后运行本机 Cargo 和文档门禁。真实 SSH、vttest、UAX 全套及原生 GUI 验收归 P0J/B7，未执行则保持未完成。
- 所有权：终端 core 保存每格属性与缓冲语义；application 仅映射有界 DTO；UI 以本地时钟绘制闪烁，保留背景、选区、复制、输入和模型 identity。无网络、磁盘或重建全模型的定时工作。

## 2026-11-28 P0 实施与新增证据

- 基础场景位于 `src/terminal/tests/protocol_core.rs`。C0/字符集及取消/未知序列遍历每个拆分点；CSI 覆盖默认/零/65535 参数、插删擦除；16 色覆盖 256 个前背景组合；区域滚动核对外侧行和无额外历史；异常 UTF-8 遍历分片并核对后续有效文本。
- 修复 DCH 删除计数未限制在光标右侧导致前缀被清除、ED1 在第二行时未清第一行、DECOM 下 CPR 返回绝对行号、DECSC 没有保存原点/自动换行/活动字符集四项问题。1049 退出同步恢复主屏保存状态；主/备用屏的保存槽独立。
- SGR 5/6/25 从 parser 经格标志和 owned DTO 到 Slint 行呈现；文字/几何 glyph/装饰线使用相同相位，背景不闪，timer 不改 Rust model 或复制原文。无窗口测试覆盖主/独立窗口、两种文字模式、相位、断开与 model 稳定性。
- 47 保留备用内容，1047 在离开备用屏时清理；重复 set/reset 幂等，查询反映活动缓冲；与 1048 保存槽、1049、resize、RIS 交互由回归核对。
- 非法 UTF-8 策略沿用当前 VTE：未实现的 C1 字节被忽略，其余非法段替换 U+FFFD；不执行从 UTF-8 解码结果生成的 CSI。保留原文和现有码点列策略，不以这些样本冒充完整 Unicode 一致性。
- 版本：基于 `7badebfcb0d8` 的本轮工作区；macOS ARM64 / Rust 1.97.1。1113 项 Rust 测试、严格 Clippy 和 check 通过，Alacritty 132 / VTE 54 项单元通过。本机构建链接通过。原生 GUI、真实 SSH、vttest/UAX 全套和其他原生平台继续待验收。

## 2026-11-28 P0F 继续：反显与软重置

- 实施范围：D13 DECSCNM（`CSI ?5 h/l` 与 DECRQM）和 D15 DECSTR（`CSI ! p`）；先建立失败字节场景，再实现并验证呈现。80/132 列、左右边界、双高/双宽行保留未完成。
- 反显由 terminal core 的显示投影处理：交换默认前背景、ANSI 0/7 与 8/15；其余显式颜色及逐格 SGR 反色独立。已有格内容、属性、保存槽、复制、字体、尺寸不被改写。OSC 设置/查询沿用逻辑调色板，不因显示模式改写存储颜色；这与 xterm 物理交换调色板的内部策略有区别，明确记录，不声明所有 xterm 颜色操作完全等价。
- DECSTR 采用 xterm 411 的已支持子集：显示光标、取消 IRM/DECOM/application cursor/keypad、恢复初始自动换行、默认 G0–G3/活动 G0 和新输出 SGR，恢复全高滚动区、默认光标形状并重设当前屏保存槽到 home。保留当前位置、主/备用屏及历史、制表位、标题、逻辑调色板、LNM、鼠标/焦点/粘贴协商、DECSCNM 和权限。DEC 手册要求 no-autowrap，xterm 源码采用初始默认；AxSSH 选择后者，不混同 RIS。
- 所有权：parser 仅分派，core 持有模式/状态和有界投影；application/UI 沿用已有颜色 DTO，无新持久化字段、网络操作或权限扩张。
- 证据要求：每个输入拆分点、重复开关、SGR/OSC/备用屏/重置组合、无新文本时的刷新、主/独立窗口与两文字模式；真实 GUI 视觉仍由用户验收。

### P0F 本轮验证结果

- 工作区基于 `7badebfcb0d8` 并保留前轮授权修改；默认 Rust 1.97.1、macOS ARM64。
- 1122 项项目测试通过（526 library、589 binary、7 integration）；本轮新增 9 项，其中 core 5 项、呈现 2 项、状态 1 项、窗口 1 项。core 17 项专项及全量均通过。
- fmt、locked/offline check、严格 all-target Clippy、可执行文件 build 全部通过；临时隔离副本 Alacritty 132、VTE 54 项单元通过，未增加 workspace 成员或修改依赖锁文件。
- 两窗口/两文字模式验证颜色/光标更新及 model 稳定性；空白画布的模式变化能发布，未生成伪文本；没有捕获/检查应用截图。
- 57 个 Markdown/入口、仓库检查器 4 项、11 种翻译的 741 消息、tracker、skill 和 diff 检查通过。
- DECSCNM/DECSTR 本轮实现完成，P0F 总项仍 in_progress；80/132 列、左右边界、双高/双宽及 P0I/P0G/P0J/B7 原有缺口保留。真实 SSH、vttest/UAX、其它原生 CI 平台和用户 GUI 仍未验收。

## 2026-11-28 P0F 继续：左右边界

- 授权和预检：用户再次要求继续；复核默认 Rust 1.97.1、现有 Cargo patch、原生 macOS target 和未提交修改，保持依赖/工具链。P0F 保持 in_progress，不重开已完成项；单 agent，无 Worker 记录。
- 范围：DECLRMM（`CSI ?69 h/l` 与查询）、DECSLRM（`CSI Pl;Pr s`）、与上下边界组成的矩形滚动、换行/CR/BS/制表、定位/相对移动/CPR、插删字符/行、缓冲切换和重置。`CSI s` 在模式关闭且仅有默认参数时仍保存光标；非默认参数不覆盖保存槽。至少两列，零/缺省和超大右边界取页宽，非法区间保持原状态。
- 来源：[DEC DECSLRM](https://vt100.net/docs/vt510-rm/DECSLRM.html)、[DEC DECLRMM](https://vt100.net/docs/vt510-rm/DECLRMM.html) 及 S1 对应 xterm 411 `charproc.c`/`cursor.c`/`util.c`。采用 xterm 的上下/左右边界与 DECOM 坐标联动，不声明完整 VT420。
- 所有权：VTE 分派参数，终端 core 持有列区间和矩形操作，application 沿用 Handler 转发和既有 snapshot；不新增 UI 或持久化状态，不改变 SSH/OSC 权限。
- 策略：窄矩形滚动不进入全宽历史；矩形内换行不制造整行重排连接，复制沿物理行；切中双格字符的边界清除整个字符，避免孤立半格。擦行/擦屏仍作用于物理行/页面。
- 验证：先运行失败字节样本，再实现并覆盖所有拆分点、区域外保护、历史/复制、原点/保存槽、宽字符、默认/无效参数、主/备用屏、resize、DECSTR/RIS；最后运行 Cargo、上游单元和文档门禁。原生 GUI/真实 SSH/vttest 继续等待外部验收。

### 左右边界实现与定向结果

- VTE 增加模式 69 识别与默认/原始边界参数分派，拒绝多余参数和子参数；core 保存全局列区间，私有 `term/margins.rs` 实现矩形移动与宽字符修复；application 只增加既有 Handler 转发。
- 原点定位/CPR 采用上下/左右偏移，HPA/VPA 保持另一维，相对 CUU/CUD/CUF/CUB 不重复加原点；边界外索引不会滚动矩形，插删字符/行保护侧栏。DECSTR 关闭 69 并恢复全页；resize 重置边界但保留协商模式。
- 11 项 `protocol_margins` 定向通过：包含每个输入拆分点、默认/非法/取消参数、矩形滚动/反向滚动/插删/超大参数、CR/BS/HT/CHT/CBT/禁用自动换行、原点、主/备用屏、保存恢复、reset/resize、宽字符、物理擦除、历史与复制。
- 快照回归验证移动后的颜色/闪烁/OSC 8 链接与复制，并复用未变化的外侧行 Arc；窄滚动无整行历史，恢复全宽后历史仍正常。历史测试按 ED2 清屏原有的存入历史策略验证增量，不把该行为误判为滚动副作用。
- fmt、locked/offline check、严格 all-target Clippy、隔离 Alacritty 132 和 VTE 54 单元已通过；1133 项全量 Rust 测试通过（537 library、589 binary、7 integration），可执行文件 build/link 通过。未增加依赖、workspace 成员、远程权限或 UI 字段。
- 57 个 Markdown/双语配对/入口、仓库检查器 4 项、tracker、项目 skill 与 diff 检查通过；本轮未更改翻译或截图。实现/本机验证完成，P0F 总项仍 in_progress，80/132、双高/双宽、完整 Unicode 和原生/外部验收继续保留。

## 2026-11-28 P0F 继续：80/132 列

- 授权/预检：用户继续授权；复核默认 Rust 1.97.1、Cargo patch、MSRV 1.92 与原生 CI 命令，现有工作区修改全部保留，依赖和工具链不变；单 agent，允许开工。
- 来源：[DEC VT510 DECCOLM](https://vt100.net/docs/vt510-rm/DECCOLM.html) 与 xterm 411 `charproc.c` 的 DECCOLM 分支。固定页宽需实际改变网格/worker，不能只清屏或回报模式。
- 范围：`CSI ?3 h/l` 切换 132/80 列，立即改变解析页宽、清当前页、home、恢复全页边界并关闭 DECLRMM；查询反映协商模式。DECSTR 保留列模式；RIS 退出固定列、恢复最近布局尺寸。备用屏与有界历史保留既有内容，宽度转换采用截断/扩展，不将被清页面 reflow 到历史。
- 产品选择：不改桌面窗口或字体；选定列数作为终端页宽，面板水平滚动显示超出部分。UI resize 只在自动模式改变列数，固定模式仍更新行数/实测像素。不开放其它远程窗口操作，不新增持久化设置。
- 所有权：core 持有列模式与网格；model 保留最近布局尺寸、实测格度量并生成 owned snapshot；application 同连接更新 worker/PTY，Slint 只呈现/滚动。队列、尺寸和回写继续有界，SSH 信任/凭据与 OSC 授权不变。
- 验证：先加失败字节场景，再覆盖任意拆分、同批文本/查询、重复开关、默认/未知模式、左右边界/原点、SGR/保存槽、备用屏/历史、DECSTR/RIS、布局 resize、像素查询和 worker 尺寸。无窗口两种窗口/渲染模式检查水平可达/光标/复制/选择坐标；不截图，真实 GUI 由用户验收。

### 列模式实施与定向验证

- `Term::deccolm` 立即调整两个缓冲的列数并清当前页，重置边界/home、维护协商模式；`TerminalSnapshot.fixed_columns` 是唯一新增 UI 模式 DTO。model 保留最近布局尺寸和页面重置代次；重复同尺寸清屏会撤销本地选区。无新持久化字段或远程窗口操作。
- application 先把解析后最终尺寸排入当前 worker，再发同批查询应答；worker 沿用有界合并 resize。一个输出批次内的连续尺寸可合并，查询仍逐条记录到达时的字符/像素尺寸，不承诺中间尺寸都在操作系统执行。
- `TerminalGridMetrics` 保留精确小数物理格距，按当前页重算面积；`CSI 14/16 t` 有实测值时在 Handler 立即格式化，修复同批切两次页宽后所有查询误用最终尺寸的问题；布局前查询仍走原有有界延后。
- Slint 保留自动布局列数用于 RIS，固定页宽用于网格/光标/指针；标准 ScrollView 提供水平滚动，末列光标自动显露，IME 使用同一偏移，主题 token 预留滚动条空间。
- 6 项模型字节专项、543 项 library、592 项 binary 和 7 项 integration（合计 1142 项）均通过；应用状态/真实本地 PTY、两窗口/两渲染模式末列光标及鼠标回传定向已通过。上游 Alacritty 132/VTE 54、57 Markdown/入口、检查器 4 项、741 消息/11 翻译、tracker/skill 已通过；fmt、locked/offline check、严格 all-target Clippy、完整测试、build 与 diff 全部通过。DECCOLM 本机实现和自动验证完成；用户 GUI 视觉、真实 SSH、vttest/UAX 全套及其它原生平台仍待验收。P0F 继续 in_progress，双高/双宽、完整 Unicode 和 P0J 外部验收未完成。

## 2026-11-28 P0F 继续：双宽与双高行

- 授权/预检：用户继续授权；沿用 Rust 1.97.1、edition 2024/MSRV 1.92、锁定 Slint 1.18.1 及终端补丁，已安装 macOS 两个 target；现有修改保留，单 agent，无 Worker。
- 来源：[DEC DECDWL](https://vt100.net/docs/vt510-rm/DECDWL.html)、[DECDHL](https://vt100.net/docs/vt510-rm/DECDHL.html)、[DECSWL](https://vt100.net/docs/vt510-rm/DECSWL.html) 及 xterm 411 doublechr.c/charproc.c。双宽/双高仅作用当前物理行，单宽转双宽丢弃右半内容；双高上下半是独立相邻行，由远端重复写入同样文字，不自动复制内容。新行默认单宽。
- 范围：ESC #6 双宽单高、#3/#4 双宽双高上下半、#5 恢复单宽；行容量减半，光标/编辑/制表/CPR 使用该行逻辑列；行属性跟随整行滚动/主备用屏/历史，双尺寸行不参与文本 reflow。DECLRMM 开启时忽略尺寸行请求，启用左右边界前恢复活动页单宽，避免矩形操作混合单位。
- 所有权：core 持有物理行属性和逻辑列边界；snapshot/应用映射小枚举到可见行 DTO；Slint 缩放 glyph/装饰并逐行裁剪，背景/选区、光标、指针和 IME 共用行列度量。屏幕行数、PTY 页尺寸和字体设置不因尺寸行改变；无新依赖、持久化字段或远程权限。
- 步骤/验证：先加会失败的字节场景，再接通 parser/core/resize/快照和两窗口两渲染模式的无窗口数值/事件验证；覆盖重复/取消/异常、奇数页宽、CJK/组合字符、同批查询、选区/复制、样式/链接、滚动/历史/备用屏、清屏/DECSTR/RIS/DECCOLM、缩放往返。最后运行 Cargo、隔离上游单元、文档/翻译/tracker/skill/diff 门禁；原生视觉仍由用户验收，不截图。

### 双尺寸行实现与定向验证

- VTE 将 ESC `#3/#4/#5/#6` 映射到四态行尺寸；Alacritty Row 持有随整行轮换、历史及缓冲移动的 metadata。双尺寸行按半宽逻辑列编辑和定位，resize 不重排其内容；恢复单宽会保留当前半行文本并扩展空白空间。启用 DECLRMM 时请求无效，打开 DECLRMM 前将活动页恢复普通尺寸。
- 光标、自动换行、制表、相对移动、CPR、插删/擦除、左右边界、宽字符拆分、选区/超链接、滚动、DECALN、DECSTR、RIS 与 DECCOLM 使用一致的行容量和生命周期。发现并修复 ED1/EL 在半宽边界处留下孤立宽字符占位的问题；行交换改为完整安全交换，避免新的行属性在 rotation 中错位。
- `TerminalStyledLine.size` 作为 owned 小枚举传至 Slint；每行 glyph、背景、选区、光标、指针 hit-test 和 IME 使用对应 1x/2x transform 与裁剪。普通行仍按原视口绘制，避免改变既有字体布局；列数和 PTY 行数不受行尺寸缩放影响。
- 新增 9 项模型/字节回归、2 项应用/视图回归和确定性 2,048 步混合命令测试，覆盖 CJK/组合字符、奇偶宽、历史/主备用屏、尺寸往返和随机 resize。全量 1,153 项项目测试（552 library、594 binary、7 integration）、fmt、locked/offline check、严格 all-target Clippy、build、Alacritty 132 项单元 + 1 doctest、VTE std/ansi/serde 54 项单元均通过。
- P0F 本轮 D19 已实现且本机自动验证完成；P0F 总项继续 in_progress。D14 VT52、D16 DECSCA、D17 选择性擦除、D23 私有模式保存/恢复等未实现项，以及真实 SSH、vttest/UAX、其他原生 CI 平台和用户 GUI 验收仍待处理。

## 2026-11-29 P0F 继续：字符保护与选择性擦除

- 授权/预检：用户继续授权；Rust 1.97.1、edition 2024/MSRV 1.92、macOS ARM64/Intel target 与锁定依赖未变。保留既有工作区修改，单 agent、无 Worker。
- 来源：[DEC VT520 DECSCA/DECSED/DECSEL](https://vt100.net/dec/ek-vt520-rm.pdf) 与 [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)。DECSCA 0/2 清除写入保护、1 设保护；DECSED/DECSEL 的 Ps 0/1/2 分别为光标到末尾、开头到光标、全部；DECSC 保存选择性擦除属性。
- 范围：VTE 分派 DECSCA 与私有前缀 DECSED/DECSEL；core 将保护标记保存在写入 cell，并实现屏幕/单行逐格选择性清除。保持普通 ED/EL/ECH 行为、SGR 外观属性、滚动边界和屏幕行尺寸语义不变。双格字符按一个字符原子保留/清除，DECSC/DECRC、DECSTR、RIS、备用屏和 SGR 0 纳入回归。
- 排除：不实现 DECSERA/DECERA 矩形擦除、SPA/EPA、Erasure Mode、页面保存行 DECSED 参数 3 或其它 VT level 声明；不增加 UI 投影或持久化字段。
- 验证步骤：先添加 parser 与字节级红测；覆盖拆分输入、默认/0/1/2/非法及多参数、普通擦除差异、selection/history/alternate/soft reset/hard reset/cursor save、宽字符属性与状态序列，再跑定向/全量 Cargo、隔离 VTE/Alacritty 与 tracker/链接/skill/diff 检查。无 GUI 视觉或外部服务器验收声明。

### 字符保护实现与定向结果

- VTE 分别分派 `set_character_protection`、`selective_clear_line` 与 `selective_clear_screen`；应用 ProtocolHandler 显式转发这些方法，避免默认空回调吞掉指令。单标量参数外的输入和不支持的数值保持无效。
- `Flags::PROTECTED` 随 cell 写入，受保护空格计入已占用格以保留 reflow 数据；保护 flag 不进入视觉 DTO。SGR 0 只重置视觉状态，DECSC 原有 cursor template 保存保护，DECSTR/RIS 以默认模板恢复可擦写入。普通 ED/EL/ECH 不查询保护属性。
- core 私有 `selective_erase.rs` 按 0/1/2 与物理行逻辑容量遍历可见页；不滚入历史，不受左右/上下边界限制。双格字符按两格合并保护判断，触及任一半格时整字保留或清除；擦除空格使用当前背景且无保护/链接/组合字符。DECSEL 包含行末待换行格并清除 pending-wrap。
- 新增 13 项模型/字节回归，157 项 terminal 全量通过；包括任意输入拆分、取消/畸形参数、默认/显式参数、全部擦除范围、普通擦除对照、SGR/保存恢复/reset、双格边界/双尺寸行、插删/reflow/保护空格、history/alternate、样式/链接和稳定 snapshot identity。新增 VTE 独立分派回归通过，隔离 VTE 55 项、Alacritty 132 项单元 + 1 项 doctest 通过；项目 fmt、locked/offline check、严格 all-target Clippy、1,166 项完整测试（565 library、594 binary、7 integration）和 build/link 均通过。57 个 Markdown/入口、4 项仓库检查器、741 消息/11 种翻译、tracker、skill 与 diff 校验通过。
- D16/D17 本轮实现与本机自动验证完成；下一轮继续 DEC 私有模式保存/恢复等未完成项，P0F 保持 in_progress。VT52、完整 Unicode 与真实 SSH/vttest/UAX、其它原生平台、用户 GUI 验收未完成；未提交、推送或发布。

## 2026-11-29 P0F 继续 D23 私有模式保存与恢复

- 用户授权继续 D23。本机 macOS ARM64，Rust 1.97.1，edition 2024、MSRV 1.92，锁定依赖与两个已安装的 macOS target 沿用当前环境。
- 采用 xterm 411 的 XTSAVE/XTRESTORE。一层保存槽按模式或模式组保存，参数按序应用。备用屏别名共享活动缓冲状态，鼠标跟踪与坐标编码分别保存当前组的状态。1048 复用当前屏的 DECSC/DECRC 光标槽。参考 [控制序列](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) 和 [xterm 411 实现](https://github.com/ThomasDickey/xterm-snapshots/blob/xterm-411/charproc.c)。
- VTE 负责验证参数并分派。TerminalModel 持有定长保存槽，恢复经 ProtocolHandler 的既有模式路径处理。支持当前可切换的 DEC 与扩展鼠标模式，2026 继续由 VTE 的同步输出处理器管理。私有值从未保存时恢复无操作，DECSTR 保留保存槽，RIS 清空。SSH 信任和剪贴板授权独立于这些协议状态。
- 先用终端字节回归复现。随后验证任意分片、多参数、未知/畸形/超限和取消序列、同批 DECRQM、主备用屏、光标状态、鼠标组、固定页宽和重置。最后运行本机 Cargo、可用目标与文档门禁。

### D23 实现与验证

- 支持 1、3、5、6、7、12、25、69、1004、1007、1042、2004 独立开关，以及 47/1047/1049、1000/1002/1003、1005/1006/1015/1016 三组别名。1048 走当前屏光标槽，2026 保留原同步输出路径。
- 保存读取实时状态，不发应答。恢复复用正常模式切换，DECCOLM 重新选定固定 80/132 列并清屏归位，DECOM 恢复后归位，左右边界按参数顺序生效。备用屏恢复只切换活动缓冲，两屏内容保留。共享鼠标编码槽也保留尚未与 SGR 合用的 1016 选择。
- VTE 忽略未知模式与空参数，整条拒绝带子参数或超参数的私有序列。取消不提交部分参数。每个终端单独维护固定数量的模式槽，DECSTR 保留模式槽，RIS 清除。1048 沿用光标槽的既有重置行为。
- 8 项初始用例复现缺项，完善后 10 项 D23 专项、167 项终端回归、1,176 项项目测试通过。macOS ARM64 fmt、locked/offline check、严格 all-target Clippy、构建及 CI 同款目标 check/Clippy 通过。隔离补丁 VTE 55 项、Alacritty 132 项单元和 1 项 doctest 通过。
- macOS Intel 的 CI 同款目标 check、严格 all-target Clippy 和交叉构建通过。Skia 官方归档经续传完成并核对归档内的 target/特性 key，链接产物确认为 x86_64 Mach-O。运行测试在 ARM64 本机进行。
- D23 本轮实现与本机验证完成。P0F 保持 in_progress，VT52 和其余 DEC 矩形操作继续待处理。真实 SSH、vttest/UAX、其它原生平台与用户 GUI 仍待验收。

## 2026-11-29 P0F 继续 D14 VT52

- 进入条件为 ANSI `CSI ?2 l`，`ESC <` 返回 ANSI。采用 VT100 的 VT52 兼容模式与 xterm 411 的输入序列。支持方向移动、归位、反向换行、擦除、`ESC Y` 绝对坐标、`ESC Z` 同连接应答、VT100 兼容图形字符及键盘方向键和 PF1–PF4。保留 `ESC c` 作为完整重置入口。项目仍使用现有物理小键盘路由。
- VTE 维护定长解析状态，终端 core 暂存 ANSI 模式、字符集、边界和写入属性。终端模型选择当前输入编码，VT52 期间暂停 ANSI 鼠标、焦点和括号粘贴。远程剪贴板权限继续由既有应用层维护。切换不调整桌面窗口、页宽或 worker 尺寸。
- 先复现字节和键盘差异，随后覆盖跨分片、非法地址、坐标边界、ANSI/VT52 切换、同步输出重放、模式恢复和重置，再验证两种 macOS target 与文档。保留 D23 工作区修改。

### D14 实现与回归

- VTE 对 `ESC Y` 保留两个待解析坐标的状态，超出当前页的坐标轴保留原位置，CAN/SUB 取消，ESC 可启动新命令。VT52 期间使用 7 位输出，高位字节忽略。分派在当前语法内完成，ANSI CSI/OSC 不执行。
- 网格复用现有光标移动、反向换行、擦除与 VT100 图形字符，只在进入期间暂存 ANSI 边界、字符集、写入属性和相关模式。退出恢复 ANSI 协商状态，期间发生实际 resize 则将保存的边界同步为新全页。
- `ESC Z` 回送 `ESC / Z`。方向键和 PF1–PF4 使用 VT52 序列，鼠标、焦点和括号粘贴在 VT52 期间暂停。解析器接受切换辅助键盘的命令，物理小键盘继续通过既有平台逻辑输入。
- 同步输出重放以识别到的结束标记关闭原有 ANSI 同步事务，避免在已切换的 VT52 模式里把终止标记显示为文本。新增 7 项协议回归，174 项终端测试通过。
- macOS ARM64 全量 1,183 项测试、fmt、locked/offline check、严格 Clippy 和构建通过。ARM64/Intel CI 同款目标 check/Clippy 与 Intel 交叉构建通过，运行测试在 ARM64 本机进行。隔离 VTE 55 项及无默认特性的 34 项、Alacritty 132 项单元与 1 项 doctest、双语链接、翻译、tracker 与 diff 校验通过。
- D14 的 VT52 兼容子集本机交付完成。D20 仍待实施，真实 SSH、vttest、其它原生平台和用户 GUI 待验收。

## 2026-11-29 P0F 继续 D20 矩形编辑

- 范围为活动页 DECCRA、DECFRA、DECERA、DECSERA。复制只接受省略、0 或 1 的页参数。填充采用 DEC 的 32–126 与 160–255 范围，省略/0 填空格。坐标按 DECOM 转换，最终裁切到物理页与各行逻辑宽度。
- VTE 校验标量参数并分派，终端 core 负责读写格、保护、重叠和宽字符。复制保留字符、视觉属性、保护、组合字符与已有链接，目标行保留自身尺寸和换行元数据。每次只暂存一行，跨行重叠按安全方向遍历。
- 普通擦除使用当前背景并清除字符属性。选择性擦除保留保护文字和格的视觉属性，移除被擦文本的组合数据与链接。编辑保持光标、历史、页宽和 SSH/剪贴板权限边界。
- 验证默认值、畸形与任意拆分、原点模式、重叠、裁切、备用屏、双尺寸行、保护与回归，随后运行本机和原生目标门禁。

### D20 实现与验证

- DECCRA 在活动页保留字符、SGR、保护、组合符与链接，单行暂存并按重叠方向遍历。DECFRA 使用当前字符集、视觉属性和写入保护。DECERA 保留当前背景，DECSERA 以空格替换可擦字符并保留该格视觉属性。编辑不移动光标，双格字边界按整字处理，跨行宽字的旧占位会在可见页清除并保留软换行。
- 页参数省略、0 或 1 指向活动页，其余页号不触发编辑。矩形属性变更、校验和及多页编辑保留为兼容扩展。参数、范围与原点语义均有字节测试。
- 9 项专项、183 项终端回归、1,192 项全量测试与 macOS ARM64 fmt/check/严格 Clippy/build 通过。两个 macOS 目标的 CI 同款 check/Clippy 与 Intel 交叉构建通过。隔离 VTE 55 项和 Alacritty 132 项单元及 1 项 doctest 通过。
- P0F 的选定屏幕基础子集已完成。真实 SSH、用户界面、vttest 和其他原生运行证据由 P0J 继续跟踪。

## 2026-11-30 P0I 字素与格宽基线

- 字素分段先以锁文件中的 `unicode-segmentation 1.13.3` 为候选，使用 Unicode 17.0.0 的 UAX #29 rev. 47 测试数据。独立核对库对官方 `GraphemeBreakTest` 的边界结果，17.0.0 通过 766/766，18.0.0 通过 843/853。后续终端格回归使用明确版本。 [UAX #29 rev. 47](https://www.unicode.org/reports/tr29/tr29-47.html) · [Unicode 17.0.0 测试数据](https://www.unicode.org/Public/17.0.0/ucd/auxiliary/GraphemeBreakTest.txt) · [Unicode 18.0.0 测试数据](https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt)
- 格宽继续以锁定的 `unicode-width 0.2.3` 为基线，表版本为 Unicode 18.0.0，East Asian Ambiguous 沿用窄宽。独立样本中，按码点累加／按字符串计算的格宽为 `👩‍💻` 4/2、`👋🏽` 4/2、`🇨🇳` 2/2、`1️⃣` 1/2、`♥︎` 1/1、`♥️` 1/2。旗帜需要核对两个码点是否落在同一个可编辑单元。 [UAX #11 rev. 46](https://www.unicode.org/reports/tr11/tr11-46.html)
- 先在终端网格验证跨任意 UTF-8 输出分片的字素续接。覆盖整字复制、擦除、光标查询、行尾宽度变化和 resize reflow。用同一组样本核对主/备用屏、插入模式、左右边界及 DEC 双尺寸行。先确定控制序列与编辑操作的续接边界以及单格附件上限，再接入运行路径。格宽由终端网格拥有，原文复制保持逻辑顺序，呈现使用网格给出的列范围。
- 双向算法、终端格映射和原生文字成形分别验收。 [UAX #9](https://www.unicode.org/reports/tr9/)

#### Bidi 18.0 基线与坐标契约

- UAX #9 基线为 rev. 52 / Unicode 18.0。`unicode-bidi 0.3.18` 执行算法，ICU4X `icu_properties 2.4.0` 以 Unicode 18.0.0 数据提供 Bidi 类、配对括号和镜像字形。
- 隔离探针以官方 `BidiTest-18.0.0.txt` 验证类别序列和段落方向，以 `BidiCharacterTest-18.0.0.txt` 验证真实码点、括号及 L2 次序。结果分别为 770,241 个方向用例和 91,707 个字符用例全通过。两个原始文件的 SHA-256 分别为 `9af2f882a4ab50912e388f069a673b94eacd82fa6d07d20a3ff7f3c759e905aa` 和 `045b24d2c8ab066951bd32fe8c6b4de34647f72b5b1c7df0265f24ab53573e01`。 [BidiTest](https://www.unicode.org/Public/18.0.0/ucd/BidiTest.txt) · [BidiCharacterTest](https://www.unicode.org/Public/18.0.0/ucd/BidiCharacterTest.txt) · [UAX #9 rev. 52](https://www.unicode.org/reports/tr9/tr9-52.html)
- 应用实际适配器另通过官方 130 个配对括号属性检查，覆盖 18.0 新增的 U+2E62 与 U+2E63。数据 SHA-256 为 `4b3b62e4a14b84ee752808c810c602534921c09a4a1bf78cfbee566d66c125b3`。 [BidiBrackets](https://www.unicode.org/Public/18.0.0/ucd/BidiBrackets.txt)
- 终端快照在可见行发布有界视觉/逻辑列映射。硬换行分段，软换行可取相邻历史行作上下文。行内以保留字素为单位重排，使用其主字符的级别，并保留双格跨度与空白剩余列。超过 64 行或 64 KiB 的段落使用逻辑顺序绘制。
- 显示光标、指针、链接及选区使用同一映射；字符格和像素鼠标报告回到逻辑坐标。编辑、光标应答和复制按逻辑顺序。支持复杂成形的脚本在同脚本、同方向和同字体属性时将相邻 run 交给 Slint 成形。ANSI 前景色跨 run 保留为 StyledText 颜色 span，粗体/斜体在属性一致时一同成形，其他字体属性差异保持分段。方向格式符参与级别解析，保留在逻辑文本里。
- 已覆盖混排数字、镜像括号、跨输出分片方向标记、宽字素、历史软换行、局部编辑使同段行失效、段落上限，以及两种窗口中的鼠标映射与拖选复制。其他复杂文字、真实 TUI 与用户原生视觉仍是 P0I/P0J 的验收项。

### 跨颜色复杂脚本成形

- 应用排版层用 Unicode 18 Script 和 BidiClass 属性识别强 RTL 候选及从左向右的孟加拉文、天城文、古吉拉特文、古木基文候选。相邻文字段须同脚本、同字体属性和闪烁模式，并满足视觉连续、逻辑列相邻、文字方向与格方向一致。LTR 文字段按逻辑列升序拼接，RTL 文字段恢复逻辑次序后拼接。
- 富文本项替代对应范围内的普通 Text 项并保留逐段前景色。背景、文字装饰、选择、指针映射和复制继续使用原有模型。方向覆盖导致文字与格方向不同时保留分段呈现。超出 Bidi 上限后，缺少 RTL 格映射的阿拉伯文保持分段呈现。
- 块光标按视觉列复用当前行的成形段，在原绘制起点用光标文字色重绘，并裁剪到光标格。DEC 尺寸行的文字和选区以网格左缘为起点。回归用阿拉伯文普通行与古吉拉特文 DEC 双宽行覆盖主/独立窗口、普通/紧凑模式及全量/增量快照，检查字体属性、裁剪、起点和行模型复用。
- 回归用分段 ANSI 换色的阿拉伯文 `سلام`、孟加拉文 `কর্ম`、天城文 `कर्म`、古吉拉特文 `કર્મ`、古木基文 `ਕ੍ਰਮ` 检查逻辑拼接顺序、视觉格和字体属性隔离。古吉拉特文回归核对三格跨度、光标列和逻辑复制。主/独立窗口及两种文字模式对照 Slint 富文本中的每段 RGB 颜色与文字范围，并测量 Parley advance，macOS 上还检查回退字体 FontData、非零 glyph ID 和颜色 brush。终端标点先按 Markdown 规则转义，并验证解析结果严格保留原文。

Indic virama 交叉测试位于 `crates/axssh-app/src/app/terminal_render/tests.rs::indic_conjuncts_keep_grid_cells_and_shaping_context_across_color_runs`。用 `क् + क`、`ক্ + ক`、`ક્ + ક` 核对 UAX #29 Unicode 17 续接和 Unicode 18 字符串格宽，并对每个 UTF-8 拆分点发布中间快照；ANSI virama 样式边界清除模型续接，但应用层仍按脚本和逻辑列跨色成形。

### 组合字素、格宽变化与 REP

- 新增回归先复现 `👩‍💻` 在网格内分成两个双格字形。字素续接现由活跃网格的主格持有，UTF-8 输出分片和快照之间仍可续接。转义和 C0/C1 控制、resize、切屏结束续接。SGR 和链接等属性由主格及已有网格机制持有。呈现层直接消费每格的字素和跨度。
- `👩‍💻`、`👋🏽` 和旗帜在连续输出中各占两格。键帽和 VS16 在逻辑行内有空间时从一格扩为两格，覆盖插入模式、左右边界及 DEC 双宽行。若宽度在最后一列增长且没有第二格可用，字素保持原跨度和待换行位置，不把已经写入的主格搬到下一行。VS15 等缩窄请求保留已占格，避免移动后续输出和光标。每格最多保存 63 个后续码点，双格任一半被选中时复制原字素一次，擦除沿用双格原子操作。
- REP 跟踪前一个占格的 Unicode 标量，零宽附标和格式选择符不会替换它。C0、CSI、ESC/字符串控制和 REP 本身清除候选；多码点字素不会整体重放，符合本轮选定的 xterm 兼容子集。
- 193 项终端模型回归通过。覆盖每个输入拆分点、光标位置应答、行尾待换行、控制边界、主/备用屏、10/11 列重排、字符保护及附件容量。VTE 55 项和 Alacritty 132 项单元测试及 1 项 doctest 在隔离副本通过。
- 24 项 protocol_base 回归通过，覆盖最后一列待换行、VS15 请求缩窄、附标后的 REP、控制边界和 ZWJ 字素 REP。整字素 REP 与移动既有主格跨行扩宽不在本轮实现范围。Bidi 映射、复杂文字和实际 TUI/原生呈现仍待验证。

### 行尾字素扩宽

- 后续码点把待换行的单格字素扩为两格时，预检自动换行、滚动边界和目标行容量，再复用当前行的换行路径。原格保留背景，普通整行软换行使用宽字占位，保留逻辑行复制和重排。矩形边界与 DEC 尺寸行沿用现有物理行分隔。
- 主格整簇搬移并保留样式、链接和保护属性。插入模式在目标行按两格移位。目标行空间不足或无法换行时仍将后缀附在原格。
- 验收每个输入分片点、光标应答、目标行已有宽字、滚动历史、备用屏、插入模式、DEC 行尺寸及左右边界，随后运行仓库门禁。
- 5 项新增回归通过。覆盖四种跨行场景以及关闭自动换行和屏底在滚动区外的回退。12 项字素专项、29 项 protocol_base 和 1,219 项本机 Cargo 测试均通过。
