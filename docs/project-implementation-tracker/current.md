# 当前项目实施记录

## 当前目标

- 目标 ID：20261127-terminal-protocol-base
- 目标：按 base 计划逐步复现并补齐选定终端协议行为。
- 交付物：最小字节回归、各阶段支持决策、实现、双语说明、验证记录，以及 P0 八类能力的范围、实施与验收记录。
- P1 单独跟踪高级键盘、Raw Mode、ConPTY、差分呈现及 Kitty / Mode 2026 / Mouse / Focus 集成验收。 [P1 实施计划](notes/p1/plan.md)
- UTF-8 分片、SGR 非法颜色参数和 Mode 2026 实时应答修复接入同一个 VTE 处理器。原始 8 位 C1 保持为独立兼容项。
- OSC 后续兼容按用户的 P0–P3 优先级分批交付。 [OSC 兼容性实施计划](notes/osc/plan.md)

## 项目边界

- 根目录：`<repo-root>`
- `egui` 分支的新增界面和迁移工作以 egui 为目标。现有 Slint 界面用于对照和发布兼容。egui 独立验证关闭 `slint-ui`，切换发布入口时同步更新打包和验证流程。 [分支约束](../../AGENTS.md#frontend-development-on-the-egui-branch)
- 当前范围：[终端协议 base](notes/base/plan.md) 的 P0A–P0J：先冻结可核验的基础子集，再补协议、模型、呈现回归和缺失实现；2026-11-28 用户已授权继续完善。包含 [P1 交互式工具](notes/p1/plan.md) 的键盘协议、Raw Mode、ConPTY 和差分呈现验收。
- 不在本轮范围内：启用未经用户授权的远程权限、复刻所有 VT 型号或厂商协议、前序 SFTP 验收。

## 当前状态

- `egui` 分支以当前 Slint 工作区为对照开展独立原型。第一阶段覆盖工作区布局和本地 PTY，使用现有颜色、终端模型和传输 worker。 [运行命令与范围](../development.zh.md#egui-工作区预览)
- egui 已调整 Linux 与 Windows 共用的菜单、标签栏及侧栏字体和布局。跨 DPI 显示器切换和视觉效果待原生验收。 [实施记录](changes/2026/12.md#2026-12-27-egui-桌面字体缩放和导航布局)
- egui 已接入本地与 SSH 窗格的剪贴板图片粘贴，原生窗口和真实 Codex 识别待验收。 [协议迁移计划](../egui-migration/terminal-protocols.zh.md)
- 项目技能已更名为 `ax-ssh-rust-egui`，保留 Slint 发布兼容参考。 [技能更新](changes/2026/12.md#2026-12-27-项目技能更名)
- egui 框线使用物理像素对齐，修复部分 ZWJ 序列推移后续列的问题。用户提供的新版截图中五组框线均已对齐。 [实施记录](changes/2026/12.md#2026-12-27-egui-框线与组合-emoji)
- egui 0.38.1 已通过 macOS ARM64 独立构建与应用测试。 [升级记录](changes/2026/12.md#2026-12-27-egui-0381-与-rust-11010)
- egui 终端按行合并绘制、筛选链接候选并减少空闲工作区唤醒，原生表现待验收。 [实施记录](changes/2026/12.md#2026-12-27-egui-终端绘制与空闲唤醒)
- egui 前台终端合并分段重绘，覆盖临时光标、同步输出和即时查询应答。真实流式会话的原生光标观感待用户验收。 [实施记录](changes/2026/12.md#2026-12-27-egui-终端重绘光标)
- egui 终端已停用 Kitty Graphics，保留 Sixel 和 OSC 1337。SFTP 双栏调用系统默认应用，远端文件使用临时副本，待原生窗口及真实服务器验收。
- egui 终端已嵌入数学、旧式绘图、汉字及单色 Emoji 回退字体。原生字形裁剪与绘图接缝待验收。 [实施记录](changes/2026/12.md#2026-12-24-egui-终端字体回退)
- `egui-preview` 可单独启用。会话分组和终端配色留在应用层公共模块，Slint 的编译、生成输入和运行时依赖归默认 `slint-ui` feature。
- egui 第二阶段接入已保存的 SSH 会话。侧栏点击打开真实 SSH 终端，关闭标签取消连接或回收 worker。首次密钥仅对当前标签授权，变更或撤销时停止认证。两套前端共用后台凭据读取及 transport SSH worker。
- egui 第三阶段接入独立 SFTP 标签，沿用远端在左、本地在右的布局。已接入两栏路径导航、远端分页、单文件双向传输及重名处理。认证、目录列表和传输均使用当前 profile 与既有 worker，关闭标签时回收。继而接入多选、文件和目录树的批量双向传输、批次进度及暂停、继续和取消。目录上传共用两套前端的有界本地扫描，目录下载交给 transport worker。重名处理可作用于单文件或本批次。两栏文件列表支持拖放，系统文件管理器拖入后通过确认目标服务器及目录发起上传。原生窗口和真实服务器交互待验收。 [预览用法](../usage.zh.md#从-egui-预览连接)
- egui 的 SFTP 双栏、路径工具栏和传输表格已按 Slint 布局调整。支持分隔线调整、隐藏项筛选、表头全选和标签内传输历史。原生视觉和真实服务器交互待验收。 [实施记录](changes/2026/12.md#2026-12-21-对齐-egui-sftp-双栏和传输面板)
- egui 宽窄侧栏按已保存的服务器显示 SSH 和 SFTP 标签，支持搜索、切换和关闭。后台终端的首帧和退出帧会刷新连接状态。侧栏布局和键盘焦点待原生窗口验收。 [实施记录](changes/2026/12.md#2026-12-20-egui-侧栏连接导航)
- egui 侧栏按 Slint 参考对齐行高、图标、树线与选中态，窄栏的 SFTP 和标签关闭操作放在右键菜单。原生窗口视觉待用户验收。 [实施记录](changes/2026/12.md#2026-12-21-按-slint-复刻-egui-侧栏)
- egui 标签栏已接通固定宽度、拖动排序、溢出滚动、终端标题和 `+` 连接选择器。原生标题栏待验收。 [实施记录](changes/2026/12.md#2026-12-21-对齐-egui-标签栏)
- egui 侧栏右键支持创建分组和 SSH 服务器、复制配置、创建副本、编辑和删除。原生菜单和弹窗待用户验收。 [实施记录](changes/2026/12.md#2026-12-21-补齐-egui-侧栏右键操作)
- egui 文件菜单可导出侧栏选中的服务器或分组，并导入两个前端的 AxSSH 导出。同名配置新增副本，认证与主机信任信息留在来源。 [实施记录](changes/2026/12.md#2026-12-23-egui-菜单剪贴板导出)
- egui 的 macOS 系统菜单和窗口内菜单已接入会话、编辑、侧栏、SSH/SFTP 切换及标签操作。原生菜单和快捷键待验收。 [实施记录](changes/2026/12.md#2026-12-21-接入-egui-工作区菜单)
- egui Settings 标签已接入分类导航、跨分类搜索和后台保存。快捷键编辑移到 Shortcuts 分类。原生视觉待用户验收。 [实施记录](changes/2026/12.md#2026-12-21-接入-egui-设置标签)
- egui 设置、菜单、标签、侧栏、会话表单、SSH 提示、终端右键菜单和 SFTP 控件支持 12 种内置 Fluent 语言。保存后立即切换，设置搜索匹配当前语言和英文。 [实施记录](changes/2026/12.md#2026-12-22-egui-工作区-fluent-本地化)

- 阶段：实施中
- 开工判定：允许开工
- 是否需要联网：是，已完成
- 多 agent：未使用
- P1 键盘协议和 Unix Raw Mode 已接通并通过本机自动化。P1G 自动化交叉回归已通过，整体待原生输入矩阵；Windows ConPTY、跨平台原生键盘和后端真实呈现仍待验收。 [P1 验证记录](notes/p1/verification.md)
- CI #183 的 Clippy 与 RustSec 失败原因已在本地复现和修复，等待新提交的 CI 矩阵复验。

## 活动计划

egui 迁移计划已登记，覆盖预览回归、会话与设置、终端、工作区、SFTP、SSH 工具、桌面集成及发布评估。首批安排 E0 的终端能力声明和 E1 的新建 SSH 会话流程。 [egui 迁移计划](../egui-migration/plan.zh.md)

egui 菜单对齐计划已接入窗口菜单、剪贴板导出、最近工作区子菜单、各平台设置入口、OpenSSH 配置导入、远程命令面板和端口转发管理器。迁移总计划 E5 已接入 SSH Agent 与 X11 转发设置。回环覆盖服务端拒绝后终端继续工作，成功转发待原生环境验收。 [egui 菜单对齐计划](../egui-migration/menu-parity.zh.md) · [迁移总计划](../egui-migration/plan.zh.md#e5-ssh-工具)

迁移总计划 E1 已接入新建 SSH 服务器的「保存并连接」。配置写入后，工作区通过现有的 SSH 入口打开终端。 [实施记录](changes/2026/12.md#2026-12-24-egui-保存并连接)

egui 已补齐 SSH 密码保存和单独核验的指纹配置、Telnet 与串口编辑及连接、终端断线重试、SFTP 外部编辑与检查点恢复。旧工作区可在首次启动时读取。跨平台 egui 独立构建和验证已接入 CI，真实设备与发行包验收仍待记录。 [本轮实施](changes/2026/12.md#2026-12-25-egui-连接与传输迁移)

迁移总计划 E1 已接入 SSH 服务器的 SFTP 默认目录和专用传输限制，对新开的 SFTP 标签生效。 [实施记录](changes/2026/12.md#2026-12-24-egui-服务器-sftp-默认目录)

迁移总计划 E2/E4 已接入从 SSH 终端修饰键点击路径到 SFTP 定位的流程。目录直接进入，文件跨页查找并选中。自动打开文件及原生窗口验收仍待完成。 [实施记录](changes/2026/12.md#2026-12-24-egui-终端路径跳转-sftp)

迁移总计划 E4 已补齐 SFTP 传输过滤设置。已打开的 SFTP 标签从下一批开始使用保存后的规则。 [实施记录](changes/2026/12.md#2026-12-24-egui-sftp-传输过滤)

迁移总计划 E2 已接入本地选区优先、右键复制或粘贴和选中后复制。保存后对现有终端窗格生效。 [实施记录](changes/2026/12.md#2026-12-24-egui-终端右键与选区复制)

性能修复 `20261207-ssh-sftp-responsiveness` 已接入分批文件 I/O、并行退出收尾及 SSH 输入后的短合批，8 路续传上传和 SSH worker 回环对照通过。前台呈现、10 GiB 吞吐和实际退出续传待复测。 [12 月实施记录](changes/2026/12.md#2026-12-07-ssh-回显与-sftp-退出修复)

| Step | Status | Deliverable | Verification | Notes |
| --- | --- | --- | --- | --- |
| M1 | blocked | Window 菜单接入标签移出、返回及关闭 | macOS ARM64 构建、123 项 egui 测试和严格 Clippy 通过，Windows x64 交叉构建和严格 Clippy 通过 | 原生菜单、独立窗口焦点和真实 SSH/SFTP 会话待验收 |
| M2 | blocked | 文件菜单导出侧栏选中项，快捷键可配置 | macOS ARM64 构建、125 项 egui 测试和严格 Clippy 通过，Windows x64 交叉构建和严格 Clippy 通过 | 原生菜单、快捷键和系统剪贴板待验收 |
| M3 | blocked | 最近工作区子菜单和各平台设置入口 | macOS ARM64 构建、127 项 egui 测试和严格 Clippy 通过，Windows x64 交叉构建和严格 Clippy 通过 | 原生菜单键盘导航和设置快捷键待验收 |
| M4 | blocked | 文件菜单接入 OpenSSH 配置导入 | macOS ARM64 构建、131 项 egui 测试和严格 Clippy 通过，Windows x64 交叉构建和严格 Clippy 通过 | 原生菜单、拖入配置文件和导入交互待验收 |
| M5 | blocked | 窗格菜单和终端右键接入远程命令面板 | 回环覆盖输出、退出码、超时、取消和断开。无窗口测试覆盖显式提交和分屏焦点隔离 | 原生菜单、键盘操作和结果展示待验收 |
| M6 | blocked | 端口转发弹窗、管理器、快捷键和规则恢复 | 固定主机密钥的回环验证启停、端口占用、取消启动和关闭回收。无窗口测试覆盖分屏路由、过期规则写入和管理器标签快照 | 原生菜单、快捷键与实际服务器转发待验收 |
| OSC1 | completed | 接入 OSC 7、133、9;4 及 633 兼容子集 | 已验证历史路径的 SFTP 定位、主机与重连隔离、命令跳转、输出复制和标签页进度 | 原生视觉与外部 SSH 交互归入 P0J |
| OSC2 | completed | 接入 OSC 8 的 `file://` 文件与目录链接及可见跨行高亮 | 已验证协议分片、URI 校验、连接代次与 Slint→SFTP 文件定位 | 原生视觉与外部 SSH 交互归入 P0J |
| OSC3 | completed | OSC 22 基本鼠标指针形状 | 分片、切屏、重连和主/独立窗口增量快照通过 | 原生指针外观归入 P0J |
| OSC4 | blocked | OSC 9 / 99 / 777 文本通知 | 分派、分片、能力应答和限流回归 | 待各平台原生通知、权限与应用身份验收 |
| OSC5 | blocked | OSC 66 单行分数缩放与 1/2 格宽度 | 网格占位、控制字节和复制回归 | 待原生布局验收，多行放大作为后续兼容扩展 |
| OSC6 | blocked | OSC 1337 有界 PNG/JPEG 行内图片 | 分片隔离、滚动和擦除回归 | 待原生图片呈现和真实发送工具验收 |
| OSC7 | blocked | OSC 5113 确认后接收单个普通文件 | 授权、分片、取消、独占保存和清理回归 | 待真实 Kitty CLI 及各平台下载目录验收 |
| OSC8 | blocked | OSC 5522 纯文本与 HTML 默认剪贴板 | 写入分片、权限撤销与应答帧回归 | 待原生系统剪贴板与第三方客户端验收 |
| V1 | blocked | 恢复 RustSec 审计与严格 Clippy | 同版工具链、公告库快照、锁文件与平台验证 | 本机门禁和已验证交叉目标通过，待新提交的原生 CI |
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
| P0I | in_progress | UTF-8/Unicode 范围与一致性 | 编码/字素/宽度/Bidi 与官方数据 | 字素跨行扩宽、Bidi 映射、阿拉伯文/孟加拉文/天城文/古吉拉特文/古木基文跨 ANSI 前景色成形已接通。原生呈现及其他复杂文字待验收 |
| P0J | pending | P0 汇总和关闭报告 | vttest/真实 SSH/原生平台/用户 GUI | 继承 B7 待办，外部验收分别留证 |
| P1A | completed | Kitty 键盘协商和状态 | flags 查询、栈边界、切屏和会话隔离 | 模式查询、栈容量、独立屏与 RIS 字节用例通过 |
| P1B | blocked | Kitty / CSI-u 和高级事件 | press/repeat/release、IME、修饰键和平台输入 | 桌面事件接入与字节回归通过，待真实布局、小键盘、IME 和独立窗口原生复测 |
| P1C | completed | xterm `modifyOtherKeys` | 模式 0/1/2、查询与协商优先级 | 传统 CSI 27 格式，模式 0/1/2、查询与 Kitty 优先级已回归 |
| P1D | completed | Raw Mode 往返和客户端范围决定 | 本地/SSH PTY 逐字节测试与恢复 | macOS 本地及经认证的 SSH loopback 原生 Unix PTY；程序管理 termios |
| P1E | blocked | Windows ConPTY 原生验收 | 按键、IME、resize 与退出重开 | 已添加原生 ConPTY 生命周期测试，待 Windows x64/ARM64 运行和实际输入验收 |
| P1F | blocked | 差分渲染平台验证和 P1 收口 | 行级复用、脏区提交、用户 GUI | 行/光标模型和 CoreGraphics 脏区单测通过，待各后端实际呈现和用户视觉确认 |
| P1G | blocked | Kitty、Mode 2026、Mouse / Focus 跨层验收 | 协议/应用交叉回归和三平台原生事件 | 独立窗口迟到 FocusIn 与重连按键/焦点已补自动化回归。三平台原生输入矩阵待验 |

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
- P0I 已实现跨字节分片的组合字素续接、同行宽度增长、光标与重排联动和双格整字复制。
- P0I 已接通行尾扩宽时的整簇换行。无法换行、目标行放不下两格或 VS15 请求缩窄时保留原占格。REP 重复前一个可打印码点，零宽后缀不会替换候选，控制边界和 REP 本身结束重复链。
- P0I 已接通有界 Bidi 段落及终端视觉列映射。快照与两类窗口共用光标、指针、选区/链接高亮的格映射，复制以逻辑顺序保留原文。
- P0I 在应用排版层合并同脚本、同方向且相邻的强 RTL 文字段或从左向右的孟加拉文、天城文、古吉拉特文、古木基文段。Slint `StyledText` 保留 ANSI 前景色，终端原文标点会安全转义，终端模型继续管理格坐标、选区和复制。
- P0I 块光标按视觉列复用完整成形段，沿用字体属性和行变换，在光标格内重绘。DEC 尺寸行的文字和选区以网格左缘为起点。
- P0I 新增天城文、孟加拉文和古吉拉特文 virama 连字回归，覆盖任意 UTF-8 分片、跨 ANSI 前景色、格宽和双格任一半复制。
- Unicode 18.0 隔离探针通过 770,241 个类别/方向用例、91,707 个字符用例及 130 个配对括号检查。运行路径使用 `unicode-bidi 0.3.18` 与 ICU4X `icu_properties 2.4.0` 的 Unicode 18 数据。

- SFTP 远端文件行与列表空白处加入新建文件夹，空白处也可刷新。确认时复查原窗口、标签页、连接代次与目录，成功后刷新目录列表。

## 验证

- macOS ARM64 的 egui 可执行程序已链接。egui 配置的 10 项应用库测试通过，包含本地 PTY、真实回环 SSH 的主机密钥预检、密码认证、字符回显与断开回收，以及后台凭据读取软期限。真实服务器和原生 GUI 验收待完成。
- macOS ARM64 的 SFTP 迁移通过 egui 独立构建、严格 Clippy 和 14 项应用库测试，新增首屏保留、翻页请求匹配、目录读取与传输事件定位回归。transport 的 4 项 SFTP 回环测试通过，覆盖列表、双向传输、冲突、取消和子系统拒绝。egui 独立依赖树无 Slint，真实服务器及 GUI 验收待完成。
- macOS ARM64 的 SFTP 批次迁移通过 19 项 egui 应用库测试和 49 项 transport SFTP 检查，覆盖原目录校验、递归目录的最终汇总、上传发现背压、批次冲突策略和暂停取消。默认工作区检查及严格 Clippy 也通过。外置开发卷未挂载，默认配置全量测试在重编译阶段暂停。原生窗口和真实服务器交互待验收。
- macOS ARM64 的 SFTP 拖放迁移通过 24 项 egui 应用库测试。新增回归覆盖双栏控件拖放、按实际松手坐标命中、标签与目录版本校验、系统拖入路径确认和既有上传批次接线。egui 单独构建和严格 Clippy 通过，依赖树无 Slint。系统文件管理器的原生操作待验收。
- macOS ARM64 上，单独启用 `egui-preview` 的 `cargo tree` 无 Slint 包，涵盖运行、构建和测试依赖。该配置通过严格全目标 Clippy，默认 Slint 配置通过工作区 `cargo check`。Windows 和 Linux 的离线依赖缓存缺少所需条目，暂未核实对应依赖树。
- 分支约束已同步到 `AGENTS.md`、项目技能和双语文档。macOS ARM64 上，文档与技能校验、默认工作区检查及 egui 独立检查、严格 Clippy 和 10 项应用测试均通过。

- 已完成：OSC3 的两个专项与 macOS ARM64 全量 1,260 项测试通过。VTE 独立 53 项及 `no_std` 检查通过。
- 已完成：OSC2 的 8 项专项与 macOS ARM64 的 1,258 项仓库测试通过，含单字符标签、重排、按 ID 分组、主机校验与会话失效。macOS Intel 和 Windows x64 交叉检查、严格 Clippy 和构建通过。
- 已完成：OSC1 在 macOS ARM64 通过 1,251 项仓库测试。Slint 回调测试验证切换目录后点击历史路径仍会选中原文件。单次输出可复制恰好 1 MiB，追加空行后触发上限。
- 已完成：2026-11-29 macOS ARM64 / Rust 1.97.1，fmt、locked/offline check、严格 all-target Clippy、1,166 项 Rust 测试（565 library、594 binary、7 integration）和可执行文件 build/link；本轮 13 项保护/选择性擦除回归通过。
- 已完成：隔离临时副本搭配当前 patched VTE 的 Alacritty 132 项单元 + 1 项 doctest、VTE std/ansi/serde 55 项；未增加 workspace 成员或修改仓库锁文件。
- 已完成：57 个 Markdown 本地链接/中英配对与源入口、4 项仓库检查器回归、741 条消息的 11 种翻译校验、tracker、项目 skill、diff。
- 已完成：第一笔提交的暂存区独立快照通过 locked/offline all-target check 和 101 项基线终端测试；第二笔提交包含已通过完整门禁的最终功能源码。
- 已完成：D23 的 10 项新增字节回归、167 项 terminal 测试、1,176 项全量测试及 macOS ARM64 fmt、locked/offline check、严格 all-target Clippy 和构建。macOS ARM64/Intel 的 CI 同款目标 check/Clippy 通过，Intel 交叉构建产物确认为 x86_64 Mach-O。隔离 VTE 55 项、Alacritty 132 项单元和 1 项 doctest 通过。
- 已完成：D14 的 7 项专项、174 项终端回归和 1,183 项全量测试通过。macOS ARM64 fmt、locked/offline check、严格 Clippy 和构建通过。ARM64/Intel 的 CI 同款目标 check/Clippy 与 Intel 交叉构建通过。隔离 VTE 55 项和无默认特性的 34 项测试、Alacritty 132 项单元和 1 项 doctest 通过。
- 已完成：D20 的 9 项专项、183 项终端回归、1,192 项全量测试（591 library、594 binary、7 integration）、macOS ARM64 fmt、locked/offline check、严格 all-target Clippy 和构建通过。两个 macOS 目标的 CI 同款 check/Clippy 与 Intel 交叉构建通过。隔离 VTE 55 项及 Alacritty 132 项单元和 1 项 doctest 通过。
- 已完成：P1 在 macOS ARM64 的 1,198 项测试通过（597 library、594 binary、7 integration）。同一机器用 SSH TCP loopback 和真正的 Unix PTY 验证 Raw Mode 正常恢复、停止和新连接。
- 已完成：CI #183 本地修复通过 16 色专项、1,198 项全量测试、fmt、locked/offline check、严格 Clippy 与 macOS ARM64 构建链接。Rust 1.100.1 的 macOS ARM64/Intel target check 与严格 Clippy、Windows x64 cargo-xwin 严格 Clippy，以及 Rust 1.92 本机 MSRV check 均通过。RustSec 官方快照审计通过，报告 7 条停止维护警告。
- 已完成：本轮 macOS ARM64 fmt、locked/offline check、严格 all-target Clippy、build/link 和 1,207 项 Cargo 测试（605 library、595 binary、7 integration）通过；24 项 protocol_base 与独立 VTE 55 项单元测试通过。
- 已完成：Bidi 运行路径通过 6 项模型和 1 项无窗口交互专项，macOS ARM64 的 1,214 项全量、fmt、locked/offline check、严格 Clippy 与 build/link 通过。Rust 1.100.1 的 Intel macOS 目标 check 与严格 Clippy 通过。隔离 Alacritty 132 项单元和 1 项 doctest 通过。仓库 Markdown/入口及 skill 校验通过，tracker 校验器报告 HEAD 已有的 36 条日期格式错误。
- 已完成：行尾扩宽的 5 项新增模型回归、12 项字素专项和 29 项 protocol_base 通过。macOS ARM64 的 1,219 项全量、fmt、locked/offline check、严格 Clippy 与 build/link 通过。隔离 Alacritty 132 项单元与 1 项 doctest 通过。
- 已完成：阿拉伯文跨 ANSI 前景色的 2 项成形/字体隔离专项、1 项 Slint 行模型专项和 1 项实际 Parley 字宽对照通过。macOS ARM64 fmt、locked/offline check、严格 all-target Clippy、完整 Cargo 测试（616 library、600 binary、7 integration）和 build/link 通过。仓库检查器检查 59 个 Markdown 文件及 Rust/Slint 入口通过；其 4 项单测和 diff 检查通过。跟踪器保留 36 条 HEAD 历史日期格式错误，本轮记录通过。
- 已完成：天城文 `कर्म` 换色、逻辑复制、希伯来文混排、方向覆盖及 Bidi 超限回归通过。阿拉伯文和天城文的单色及跨色 Parley advance 在主/独立窗口、普通/紧凑两种文字模式下相符。macOS ARM64 的 fmt、locked/offline check、严格 all-target Clippy、1,225 项测试和构建通过。
- 已完成：复杂脚本文字字体/字形和颜色刷回归确认阿拉伯文、天城文跨色排字实际使用非 JetBrains 回退字体，FontData/glyph ID 连续、glyph 非零且各 ANSI 颜色 brush 有区别；终端文本进入 StyledText 前转义 Markdown 标点并往返保留原文。最终 macOS ARM64 fmt、locked/offline check、严格 all-target Clippy、1,226 项测试和 build/link 通过。59 个 Markdown/入口检查、4 项检查器测试、项目 skill 校验和 diff 通过。
- 已完成：孟加拉文 `কর্ম` 跨 ANSI 颜色成形模型回归和实际 Parley 字体回退/advance 对照通过，覆盖主/独立窗口及两种文字模式。
- 已完成：孟加拉文换色文字确认实际 FontData/glyph ID 无变化且字形覆盖有效。macOS ARM64 fmt、locked/offline check、严格 all-target Clippy、1,227 项测试及 build/link 通过。
- 已完成：古木基文 `ਕ੍ਰਮ` 跨三段 ANSI 前景色的格跨度和逻辑复制回归通过。主/独立窗口及两种文字模式的 Parley advance 对照通过，macOS ARM64 同时通过回退字体、非零字形与不同颜色 brush 检查。本机 1,228 项测试、fmt、locked/offline check、严格 Clippy 与 build/link 通过。macOS ARM64/Intel 的 CI 同款 check 与严格 Clippy、Intel 交叉构建通过。
- 已完成：古吉拉特文 `કર્મ` 的三格跨度、光标列及逻辑复制回归通过。五种复杂文字样本在主/独立窗口及两种文字模式均通过 Slint 真彩色范围和 Parley advance 对照，macOS ARM64 同时通过字形、回退字体及颜色 brush 检查。本机全量 1,229 项测试和构建通过，macOS ARM64/Intel 与 Windows x64 目标 check 和严格 Clippy 通过，Intel macOS 与 Windows x64 交叉构建通过。
- 已完成：复杂文字块光标的裁剪和位置对照通过。10 项光标专项、本机全量 1,230 项测试及构建通过。macOS ARM64/Intel 与 Windows x64 目标 check 和严格 Clippy、Intel macOS 与 Windows x64 交叉构建通过。 [12 月实施记录](changes/2026/12.md)
- 已完成：天城文、孟加拉文、古吉拉特文 virama 连字的任意 UTF-8 分片、快照续接、双格复制及 ANSI 跨色成形回归通过。macOS ARM64 1,231 项全量测试、CI 可用的 macOS ARM64/Intel 与 Windows x64 target Clippy/check/build 通过。
- 已完成：StyledText 转义回归扩展为完整 ASCII 标点集，解析后保留原始 Unicode。最终 fmt、locked/offline check、严格 all-target Clippy、1,226 项测试及 build/link 再次通过。
- 已完成：Arabic 与 Devanagari 单色及逐色排字的 FontData/glyph ID 一致性通过；终端标点经 StyledText Markdown 转义后可无损还原。
- 已完成：P1G 自动化交叉验收通过，包含 Telnet loopback、本地 PTY 的同步期间回包、超时发布、双 Tab 状态隔离和双 worker focus 切换。 [12 月实施记录](changes/2026/12.md)
- 已完成：macOS ARM64 fmt、locked/offline check、严格 all-target Clippy、全量 1,236 项 Cargo 测试及 build/link 通过。
- 未完成：外部真实 SSH 服务器、vttest/UAX 全套、用户原生 GUI 和其它 CI 原生平台。本轮结果不能用旧 Windows 交叉编译记录替代。
- 已完成：P1G 独立窗口迟到 FocusIn 和重连合并刷新回归均覆盖 Kitty 按键释放。重连时旧连接的 repeat/release 被拦截，新连接收到新的 FocusIn 和完整的 press/repeat/release。
- 未完成：P1G 的 macOS、Windows、Linux 原生键盘/IME/鼠标/焦点矩阵。Linux ARM64 的上次交叉检查缺少目标 pkg-config sysroot。

## 风险与阻塞

- 其他复杂脚本的跨样式成形、原生字体回退和原生呈现仍待验收。Bidi 上下文上限为 64 个物理行或 64 KiB，超限按逻辑格显示。外部验收见 P0J。
- B7 人工验收需要用户确认原生界面，并需要对应原生 runner 和 SSH 服务器。
- P1G 原生事件矩阵仍待各平台设备。Windows x64 已通过本机交叉构建，原生构建和运行由对应 CI runner 验证。
- P0 整体未完成。P0G/I/J 和 B7 保留实现或验收缺项。

## 下一步

- OSC4 先完成 `9`、`777` 与 `9;4` 分派回归，再确定平台通知出口。 [通知的交付步骤](notes/osc/plan.md#通知的交付步骤)
- P1B/E/F 等待对应平台的原生输入、ConPTY 和软件/Skia 呈现记录，以及用户 GUI 确认。
- P1G 按原生复测表收集各平台的键盘/IME、鼠标、焦点、重连和 Mode 2026 证据。 [P1 验证记录](notes/p1/verification.md#p1g-窗口路由及原生复测)

- P0I 核对复杂文字字形连接、原生字体回退和真实 TUI 的位置及选区。P0G 补用户原生视觉确认，P0J 汇总外部验收。 [P0I 数据与验收](notes/base/plan.md#2026-11-30-p0i-字素与格宽基线)
- 完成 B7 的对应平台原生运行、真实 SSH 服务器和用户 GUI 验收。
- 前序 SFTP 的 R3 进度保留在[月度记录](changes/2026/11.md)。

## 最后更新时间

- 2026-12-27：采用外接盘缺席时的仓库 `temp/` 构建路径。 [本地构建约束](../../AGENTS.md#local-temporary-files-and-build-outputs)
- 2026-12-23：登记 egui 菜单对齐计划，接入窗口菜单。 [实施记录](changes/2026/12.md#2026-12-23-egui-菜单计划与独立窗口动作)
- 2026-12-07：SSH 短合批与 SFTP 分批文件 I/O 修复通过 macOS ARM64 构建和全量 1,281 项测试。 [验证记录](changes/2026/12.md#2026-12-07-ssh-回显与-sftp-退出修复)
- 2026-12-02：回移 UTF-8 修复，补齐 SGR 参数消费和 Mode 2026 即时应答。1,240 项仓库测试通过。

- 2026-11-29：D20 活动页矩形编辑及 9 项回归完成，P0F 选定范围收口。已同步 Base 矩阵、双语说明和项目地图。
- 2026-11-30：P1 实施计划归档，活动表加入 P1A–P1F。
- 2026-12-01：P1 计划增加 P1G，明确 Kitty、Mode 2026、Mouse / Focus 的跨协议、窗口/pane 生命周期及原生平台验收。
- 2026-12-01：P1G 自动化交叉回归通过，状态转为 blocked，等待三平台原生键盘/IME/鼠标/焦点矩阵。
- 2026-12-01：修复 P1G 迟到 FocusIn 清除当前按键记录的问题，补独立窗口路由回归和 Windows x64 交叉构建记录。
- 2026-12-01：按连接隔离 P1G 的 Kitty 按键和 1004 焦点，补 UI 合并刷新下的重连回归。
- 2026-11-30：实施 P1 键盘协商和输入，补 Raw Mode、Windows ConPTY 与差分模型验证记录。
- 2026-11-30：修复 CI #183 的 Clippy 和 RustSec 问题，核定 P0I 的分段与格宽基线。
- 2026-11-30：接通组合字素、同行扩宽和主/备用屏续接边界。
- 2026-11-30：验证占格缩窄与 REP 标量策略，P0I 保持进行中并转向 Bidi/复杂文字验收。
- 2026-11-30：接通 Bidi 视觉列、指针逆映射和逻辑复制，补 Unicode 18 括号数据与专项回归。
- 2026-11-30：接通行尾扩宽的整簇换行，验证光标应答、复制、重排及无法换行时的回退。
- 2026-11-30：接通阿拉伯文跨 ANSI 前景色的连续成形与字体属性隔离回归。
- 2026-11-30：接通天城文跨 ANSI 前景色的连续成形，核对 Bidi 混排、方向覆盖与超限行为。
- 2026-11-30：接通古木基文跨 ANSI 前景色成形，验证选区复制和 macOS 字体回退。
- 2026-11-30：接通古吉拉特文跨 ANSI 前景色成形，五种复杂文字补齐 Slint 真彩色范围断言。
- 2026-12-01：接通复杂文字块光标的整段成形与格内裁剪，修正 DEC 尺寸行的左缘对齐。
- 2026-12-01：补充 Indic virama 连字的跨分片、ANSI 成形和逻辑复制回归。
- 2026-12-02：完成 OSC 目录、命令标记和标签页进度接入。 [12 月实施记录](changes/2026/12.md)
- 2026-12-02：接入 OSC 8 文件链接和按 ID 与 URI 分组的可见高亮。 [12 月实施记录](changes/2026/12.md)
