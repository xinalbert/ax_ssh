# P1 交互式工具验证记录

2026-11-30，macOS ARM64，Rust 1.97.1，Slint 1.18.1，portable-pty 0.9.0。

| 步骤 | 已取得的证据 | 待验收 |
| --- | --- | --- |
| P1A Kitty 模式 | CSI 设置、加位、减位及查询；4096 项有界栈淘汰与标题栈隔离；主/备屏、RIS、不同模型 | 无 |
| P1B 键盘事件 | flags 1/2/4/8/16 的组合编码，逐字节回归；应用回调的 press/repeat/release、IME 单次提交、失焦过滤与同会话 worker 输入 | macOS、Windows、Linux 的真实键、AltGr 与 Option-as-Meta、NumLock、非美式布局和 IME，以及主/独立窗口切换 |
| P1C xterm | 模式 0/1/2、查询、Ctrl+C 对照、Kitty 优先和 pop 后 xterm 恢复；采用默认 CSI 27 格式 | xterm 可选 formatOtherKeys 另外登记，当前只提供默认格式 |
| P1D Raw Mode | 使用本地 shell worker，另经认证的 loopback SSH worker 转发给服务器端原生 Unix PTY；输入和恢复逐字节验证，Raw Mode 中停止后重开 | 部署在另一台主机的 SSH 客户端/服务器组合由 P0J 验收 |
| P1E ConPTY | CI #184 的 Windows x64 和 ARM64 均通过目标 check、严格 Clippy 和 build，Test 步骤失败。ConPTY 生命周期探针已接入协议应答和分阶段超时诊断 | 在 Windows x64 和 ARM64 runner 重跑修订后的探针，另验收原生键、IME、粘贴和控制台输入模式 |
| P1F 差分呈现 | Rust 可见行快照、Slint 行 model identity 和光标测试；隔离运行 CoreGraphics/softbuffer 13 项单测 | 软件与 Skia 在真实窗口中的单行、光标、resize、DPI、遮挡恢复及用户视觉验收 |
| P1G 协议集成 | 同步输出重复 begin/end、150 ms 超时发布、2 MiB 缓冲释放和 DECRQM 分片；同 profile 双 Tab 状态隔离；Telnet loopback 在同步输出期间转发 Kitty 键盘、粘贴、SGR 鼠标和 1004 focus；覆盖 Tab 切换、独立窗口路由迟到 focus 通知及重连合并刷新 | macOS、Windows、Linux 原生键盘/IME、鼠标与焦点矩阵待验证 |

## 字节与呈现证据

- Kitty flags 31 时，`a` 按下、重复、释放依次为 `CSI 97;1;97u`、`CSI 97;1:2;97u`、`CSI 97;1:3u`。独立提交的“你”产生一次 `CSI 0;1;20320u`。应用回归同时覆盖既有焦点上报、传统 Ctrl+C 与 bracketed paste。
- Ctrl+C 的原始键字节为 `03`。xterm 模式 1 保留该行为，模式 2 产生 `CSI 27;5;99~`。Kitty disambiguate 生效时产生 `CSI 99;5u`。
- Raw Mode 探针发送 `78 1b 0d 0a e4 bd a0 03 00`，两条通路读取到相同的九个字节。前台 shell 核对退出前的 `stty -g` 与保存值相同。停止场景在进入 Raw Mode 后主动关闭会话，随后开新会话再完成探针。前台程序维持本地或远端 termios 的所有权。
- 局部行更新保留未修改行及其 runs 的 identity。软件后端验证独立脏矩形只选中相交 CoreGraphics 图层及跨图层边界的映射。源码中的 Skia/Metal 仍按脏区裁剪绘制，再提交整个 drawable。 [双渲染器架构](../../../architecture.md)
- 仓库全量自动化为 1,198 项。macOS ARM64 和 Intel 的目标级 Cargo check、严格 Clippy 和构建通过，两个产物架构已核对。其余平台的原生构建和运行以相应 runner 的实际记录为准。

## P1E ConPTY 探针

- CI #184 的 ConPTY 探针超过 15 秒，旧测试无法区分启动、resize、命令输出和退出。锁定的 `portable-pty 0.9.0` 创建 ConPTY 时启用光标继承，测试现将每批输出传给 `TerminalModel`，并经同一 worker 回送光标位置等协议应答。执行命令确认 shell 已就绪后再请求 resize。超时报告当前阶段、输出字节数、已入队的应答数和清理结果。 [CI #184](https://github.com/xinalbert/ax_ssh/actions/runs/46781401457) · [Microsoft CreatePseudoConsole](https://learn.microsoft.com/en-us/windows/console/createpseudoconsole)
- macOS ARM64 的 19 项 Local Shell 测试、1,237 项全量测试、check 和严格 Clippy 通过。Windows x64 的 cargo-xwin 目标 check、严格 Clippy 和 library 测试二进制链接通过。修订后的 ConPTY 探针待 Windows 原生 runner 执行。

## P1G 窗口路由及原生复测

- 2026-12-01 新增 Telnet loopback 重连回归。旧连接按下 `a` 后暂停 UI 队列，等替换 worker 已连接再刷新 Slint。刷新前后的旧连接 repeat 和 release 都不产生字节。新连接只收到 `CSI I`、`CSI 97;1;97u`、`CSI 97;1:2;97u`、`CSI 97;1:3u` 和 `CSI O`。测试走生产连接请求、Slint pane 快照、焦点回调和输入队列。
- 2026-12-01 的双 Telnet loopback 回归将第二个 Tab 移到独立窗口路由，再从主窗口提交它的迟到 FocusIn。旧实现清空主窗口当前 Tab 的已按键记录，导致其 Kitty 松键被拒绝。修复后当前 Tab 收到 `CSI 97;1;97u` 和 `CSI 97;1:3u`，两个连接均只收到各自预期的焦点报告。测试用 Slint 回调和 WindowRouter 驱动，证据止于输入桥接及 worker 字节。
- macOS 15.7.7 ARM64 / Rust 1.99.0 的格式、check、严格 all-target Clippy、1,237 项测试和构建通过。Windows x64 用 Rust 1.100.1、cargo-xwin、本机 SDK 和匹配的 Skia 归档通过目标 check、严格 all-target Clippy 和交叉构建，产物为 x86-64 PE。Windows 原生输入与运行待验。
- 原生复测在主窗口和独立窗口使用可记录输入字节的前台测试程序。记录系统版本、架构、键盘布局、IME、窗口类型、缩放比例和实测字节。Windows 的 Local Shell 同时标明 ConPTY，Linux 标明 X11 或 Wayland。

| 场景 | 操作 | 验收 |
| --- | --- | --- |
| Kitty 键盘 | 协商 flags 31，按住 `a` 产生重复后松开，再提交一次 IME 文字。另测非美式布局、小键盘、AltGr 与 macOS Option-as-Meta | 按下、重复、松开分别携带相应事件类型，IME 提交只产生一次文本 |
| 焦点与鼠标 | 两个连接均开启 1004，一个连接启用 1002/1006，再改用 1016。分屏切换、分离、回归主窗口并拖动鼠标、滚轮及 Shift 选区 | 逐连接核对 `CSI I` / `CSI O`，拖动与滚轮对应当前 pane，1016 坐标按物理像素记录，Shift 选区保持本地处理 |
| 同步输出和重连 | 正常结束同步段，再省略结束符运行一次。在同步输出期间输入并断开，在原 Tab 建立新连接 | 核对结束或超时后的最终帧、输入字节的接收顺序，以及新连接的焦点与键鼠状态。GUI 视觉由用户确认 |
