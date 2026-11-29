# 当前项目实施记录

## 当前目标

- 目标 ID：20261127-terminal-protocol-base
- 目标：按 base 计划逐步复现并补齐选定终端协议行为。
- 交付物：最小字节回归、各阶段支持决策、实现、双语说明、验证记录，以及 P0 八类能力的范围、实施与验收记录。
- P1 单独跟踪高级键盘、Raw Mode、ConPTY 与差分呈现验收。 [P1 实施计划](notes/p1/plan.md)

## 项目边界

- 根目录：`<repo-root>`
- 当前范围：[终端协议 base](notes/base/plan.md) 的 P0A–P0J：先冻结可核验的基础子集，再补协议、模型、呈现回归和缺失实现；2026-11-28 用户已授权继续完善。包含 [P1 交互式工具](notes/p1/plan.md) 的键盘协议、Raw Mode、ConPTY 和差分呈现验收。
- 不在本轮范围内：开启额外远程权限、复刻所有 VT 型号或厂商协议、前序 SFTP 验收。

## 当前状态

- 阶段：实施中
- 开工判定：允许开工
- 是否需要联网：是，已完成
- 多 agent：未使用
- P1 键盘协议和 Unix Raw Mode 已接通并通过本机自动化。Windows ConPTY、跨平台原生键盘和后端真实呈现验收待补。 [P1 验证记录](notes/p1/verification.md)

## 活动计划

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
| B8 | completed | 修复双格字符在行边界重排时的光标列 | 40→10→40、11 列对照、复制与后续写入 | 101 项模型定向和 1098 项全量通过 |
| P0A | completed | 冻结八类支持范围和标准版本 | 标准/源码/现有条目映射与范围决定 | 已冻结本轮基础子集，P0 整体未完成 |
| P0B | completed | C0/ESC 基础及异常恢复验收 | 模式/字符集/分片/取消/未知序列 | 先核对已有证据 |
| P0C | completed | CSI 参数、编辑和查询一致性 | 默认值/边界/拥塞/同连接应答 | 不按类名推断全部实现 |
| P0D | completed | SGR 已实现属性与缺项决定 | 叠加/重置/21/文字闪烁范围 | 已补齐文字闪烁；仅完成选定 SGR 子集 |
| P0E | completed | 光标和状态联动验收 | 原点/边界/保存恢复/宽字符/DSR | 原点 CPR、保存模式与 B8 回归通过；外部验收见 J |
| P0F | completed | 屏幕控制和模式范围 | 主/备用屏/历史/重置及缺项 | 选定屏幕控制子集已实现，本机与交叉构建验证通过。外部验收见 P0J |
| P0G | pending | 16 色端到端验收 | 全部前背景索引、属性和恢复 | 256 组合模型/呈现通过；原生视觉待验收 |
| P0H | completed | 滚动和重排组合验收 | 区域外不变/历史/选区/宽字符 | 区域外保护、新增场景与 B8 全量回归通过 |
| P0I | pending | UTF-8/Unicode 范围与一致性 | 编码/字素/宽度/Bidi 与官方数据 | 不将按码点计列视作完整 Unicode |
| P0J | pending | P0 汇总和关闭报告 | vttest/真实 SSH/原生平台/用户 GUI | 继承 B7 待办，外部验收分别留证 |
| P1A | completed | Kitty 键盘协商和状态 | flags 查询、栈边界、切屏和会话隔离 | 模式查询、栈容量、独立屏与 RIS 字节用例通过 |
| P1B | blocked | Kitty / CSI-u 和高级事件 | press/repeat/release、IME、修饰键和平台输入 | 桌面事件接入与字节回归通过，待真实布局、小键盘、IME 和独立窗口原生复测 |
| P1C | completed | xterm `modifyOtherKeys` | 模式 0/1/2、查询与协商优先级 | 传统 CSI 27 格式，模式 0/1/2、查询与 Kitty 优先级已回归 |
| P1D | completed | Raw Mode 往返和客户端范围决定 | 本地/SSH PTY 逐字节测试与恢复 | macOS 本地及经认证的 SSH loopback 原生 Unix PTY；程序管理 termios |
| P1E | blocked | Windows ConPTY 原生验收 | 按键、IME、resize 与退出重开 | 已添加原生 ConPTY 生命周期测试，待 Windows x64/ARM64 运行和实际输入验收 |
| P1F | blocked | 差分渲染平台验证和 P1 收口 | 行级复用、脏区提交、用户 GUI | 行/光标模型和 CoreGraphics 脏区单测通过，待各后端实际呈现和用户视觉确认 |

## 已完成

- B0 已归档；B1 在原实现中复现 SGR 21、LNM、扩展鼠标模式查询、备用屏和 OSC 颜色时序五项差异。
- B2 已通过四项专项，包括 SGR 21、LNM、IND 与鼠标模式查询。
- B3 已验证 1048 配合主屏和 1049 备用屏分别保存光标。
- B4 已验证 OSC 时序、终止、长度限制、剪贴板目标和链接分组，96 项 terminal 模型测试与 54 项 VTE 测试通过。
- B5 已完成 13 项 base 专项，覆盖 UTF-8 单字节分片、光标列、复制、重排和组合字符删除。
- B6 已记录扩展取舍与重新评估条件。
- B7 的双语架构、使用、开发说明和实施矩阵已更新。
- B8 修复宽字符换行占位导致的光标偏移。重排后下一字符追加到原文末尾，复制保留原文。
- 本轮完成 P0A/B/C/D/E/H 的选定基础子集：新增 12 项 core、2 项呈现、1 项无窗口 UI 回归；实现 SGR 5/6/25、47/1047，修复 DCH 超大参数、ED1 第二行清屏、原点 CPR、DECSC 模式/活动字符集恢复。
- P0F 已补齐 DECSCNM/DECSTR，新增 5 项 core、2 项颜色呈现、1 项状态、1 项窗口回归；包含每个拆分点、取消/异常参数、主题/OSC、缓冲/历史、纯模式刷新和 model 稳定性。
- P0F 已实现 DECLRMM/DECSLRM：联动矩形滚动、编辑、换行、原点/相对移动/CPR、缓冲/重置/resize。新增 11 项回归通过；保护两侧内容并保留物理行复制，宽字符和样式/链接随格正确移动，外侧行缓存复用。
- P0F 已实现 DECCOLM 固定 80/132 列，接通同连接 worker/PTY、尺寸查询、布局与水平滚动。6 项字节专项、应用状态、真实本地 PTY 和两窗口/两渲染模式的末列光标/鼠标回传通过；本轮全量 Cargo 与文档门禁通过。
- P0F 已实现 ESC #3/#4/#5/#6 双宽/双高物理行：core 持有行属性与半宽逻辑容量，行随历史/缓冲移动且不 reflow；ED/EL/ECH 修复宽字符边界，Slint 按行缩放/裁剪并共享指针、光标、选区和 IME 列坐标。9 项模型回归、2 项应用/布局回归、9 项字体呈现回归及 2,048 步混合命令检查通过。
- P0F 已实现 DECSCA 字符保护和 DECSED/DECSEL 三种范围的选择性擦除。保护与 SGR/普通擦除分离，随 DECSC、编辑、重排、历史和主/备用屏保留；双格字符原子清除/保留、保护空格不被当空行丢弃、尾列 pending-wrap 纳入擦除。13 项定向、157 项 terminal 和 1,166 项全量回归通过。
- P0F 已实现 D23 的 XTSAVE/XTRESTORE。每终端保存一层模式或模式组的状态，参数依次生效。备用缓冲恢复保留两屏内容，1048 使用当前屏的光标槽。DECSTR 保留模式保存值，RIS 清除。
- P0F 已实现 D14 的 VT100 兼容 VT52 模式。方向移动、绝对地址、擦除、图形字符、反向换行、身份应答和方向键/PF 输入均有回归，ANSI 状态在退出时恢复。
- P0F 已实现 D20 的 DECCRA、DECFRA、DECERA 与 DECSERA。复制通过逐行暂存处理重叠，选择性擦除保留保护字符与视觉属性，宽字符裁切按整字处理。
- 本批 base 改动已按核心与接入拆分为本地提交：`994a17c`（vendored parser/core 和备用屏基线回归）、`ec75b5b`（应用/Slint 接入与新增回归）；双语文档和实施记录随本记录单独提交。
- P0G 原生视觉、P0I 完整字素与 Bidi、P0J 外部验收仍待推进。

## 验证

- 已完成：2026-11-29 macOS ARM64 / Rust 1.97.1，fmt、locked/offline check、严格 all-target Clippy、1,166 项 Rust 测试（565 library、594 binary、7 integration）和可执行文件 build/link；本轮 13 项保护/选择性擦除回归通过。
- 已完成：隔离临时副本搭配当前 patched VTE 的 Alacritty 132 项单元 + 1 项 doctest、VTE std/ansi/serde 55 项；未增加 workspace 成员或修改仓库锁文件。
- 已完成：57 个 Markdown 本地链接/中英配对与源入口、4 项仓库检查器回归、741 条消息的 11 种翻译校验、tracker、项目 skill、diff。
- 已完成：第一笔提交的暂存区独立快照通过 locked/offline all-target check 和 101 项基线终端测试；第二笔提交包含已通过完整门禁的最终功能源码。
- 已完成：D23 的 10 项新增字节回归、167 项 terminal 测试、1,176 项全量测试及 macOS ARM64 fmt、locked/offline check、严格 all-target Clippy 和构建。macOS ARM64/Intel 的 CI 同款目标 check/Clippy 通过，Intel 交叉构建产物确认为 x86_64 Mach-O。隔离 VTE 55 项、Alacritty 132 项单元和 1 项 doctest 通过。
- 已完成：D14 的 7 项专项、174 项终端回归和 1,183 项全量测试通过。macOS ARM64 fmt、locked/offline check、严格 Clippy 和构建通过。ARM64/Intel 的 CI 同款目标 check/Clippy 与 Intel 交叉构建通过。隔离 VTE 55 项和无默认特性的 34 项测试、Alacritty 132 项单元和 1 项 doctest 通过。
- 已完成：D20 的 9 项专项、183 项终端回归、1,192 项全量测试（591 library、594 binary、7 integration）、macOS ARM64 fmt、locked/offline check、严格 all-target Clippy 和构建通过。两个 macOS 目标的 CI 同款 check/Clippy 与 Intel 交叉构建通过。隔离 VTE 55 项及 Alacritty 132 项单元和 1 项 doctest 通过。
- 已完成：P1 在 macOS ARM64 的 1,198 项测试通过（597 library、594 binary、7 integration）。同一机器用 SSH TCP loopback 和真正的 Unix PTY 验证 Raw Mode 正常恢复、停止和新连接。
- 未完成：外部真实 SSH 服务器、vttest/UAX 全套、用户原生 GUI 和其它 CI 原生平台。本轮结果不能用旧 Windows 交叉编译记录替代。

## 风险与阻塞

- 完整字素与 Bidi 仍待处理。D20 覆盖活动页复制、填充和擦除，矩形属性变更、校验和及多页编辑留作扩展评估。外部验收见 P0J。
- B7 人工验收需要用户确认原生界面，并需要对应原生 runner 和 SSH 服务器。
- P0 整体未完成。P0G/I/J 和 B7 保留实现或验收缺项。

## 下一步

- P1B/E/F 等待对应平台的原生输入、ConPTY 和软件/Skia 呈现记录，以及用户 GUI 确认。

- P0I 核定字素、Emoji 格宽与 Bidi 的数据版本和范围。P0G 补用户原生视觉确认，P0J 汇总外部验收。
- 完成 B7 的对应平台原生运行、真实 SSH 服务器和用户 GUI 验收。
- 前序 SFTP 的 R3 进度保留在[月度记录](changes/2026/11.md)。

## 最后更新时间

- 2026-11-29：D20 活动页矩形编辑及 9 项回归完成，P0F 选定范围收口。已同步 Base 矩阵、双语说明和项目地图。
- 2026-11-30：P1 实施计划归档，活动表加入 P1A–P1F。
- 2026-11-30：实施 P1 键盘协商和输入，补 Raw Mode、Windows ConPTY 与差分模型验证记录。
