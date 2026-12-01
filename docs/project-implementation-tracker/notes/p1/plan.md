# P1 交互式工具核心补齐计划

- 计划日期 2026-12-01，已接通代码和本机自动化，待各原生平台验收。 [验证记录](verification.md)
- 交付目标是补齐高级键盘编码与事件，验证交互程序的 Raw Mode 和 Windows ConPTY，并完成 Kitty、Mode 2026、Mouse / Focus 的跨层集成验收及各软件渲染后端的局部呈现验收。
- True Color、Bracketed Paste、Scroll Region、Terminal Resize 和行级差分更新作为回归基线。P0 的待办见 [当前实施记录](../../current.md)。

## 实施顺序

| Step | Status | Deliverable | Verification | Notes |
| --- | --- | --- | --- | --- |
| P1A | completed | Kitty 键盘协商、模式状态和确认修复的栈问题 | 置位、加位、去位、push/pop、查询回包、越界、RIS、切屏和会话隔离 | 模式查询、栈容量、独立屏与 RIS 字节用例通过 |
| P1B | blocked | Kitty / CSI-u 的编码与真实按键事件接入 | flags 1/2/4/8/16、逐字节应答、press/repeat/release、IME、修饰键和三平台行为 | 桌面事件接入与字节回归通过，待真实布局、小键盘、IME 和独立窗口原生复测 |
| P1C | completed | xterm `modifyOtherKeys` 编码、模式查询和与 Kitty 的优先级 | 模式 0/1/2、启停与查询、同键对照、组合模式及退出后的编码 | 传统 CSI 27 格式，模式 0/1/2、查询与 Kitty 优先级已回归 |
| P1D | completed | 程序控制 Raw Mode 的端到端验收，以及客户端控制的范围决定 | 本地 Unix PTY、SSH 远端 PTY 的逐字节探针和恢复检查 | macOS 本地及经认证的 SSH loopback 原生 Unix PTY；程序管理 termios |
| P1E | blocked | Windows ConPTY 原生验收 | 启动、原生键与 IME、输入模式、resize、关闭重开和子进程清理 | 已添加原生 ConPTY 生命周期测试，待 Windows x64/ARM64 运行和实际输入验收 |
| P1F | blocked | 差分渲染原生验证和 P1 汇总 | 行模型复用、软件后端脏区或全帧记录、平台门禁与用户验收 | 行/光标模型和 CoreGraphics 脏区单测通过，待各后端实际呈现和用户视觉确认 |
| P1G | blocked | Kitty、Mode 2026、Mouse / Focus 跨层生命周期验收 | 协议字节、应用路由、并发输出、窗口/pane 切换和三平台原生输入 | 自动化交叉回归通过；待 macOS、Windows、Linux 原生输入矩阵和可用原生 runner |

## P1A–P1B Kitty / CSI-u

- 终端协议层复用 VTE 已有的查询、设置、压栈和出栈入口。让查询读取当前生效的 flags，压栈保存可恢复状态。仓库现有栈满分支访问了标题栈，实施前用定向回归复现并修复。测试空栈、重复压栈、超量出栈、主/备用屏及 RIS。终端的模式状态随 Tab 实例持有，worker 只转发字节。 [Kitty 协商规范](https://sw.kovidgoyal.net/kitty/keyboard-protocol/#progressive-enhancement)
- 先接通无歧义键码，再接通 repeat/release 与可用的备用键值、全键 CSI-u、关联文本。端到端校验已协商模式与实际发送一致，覆盖普通文本、F 键、独立修饰键和小键盘。对每项 flags 单独留出测试，组合标志按规范处理。 [Kitty 事件类型与标志](https://sw.kovidgoyal.net/kitty/keyboard-protocol/#event-types)
- 输入层把物理按键和文本提交映射到现有输入路径，区分 press、repeat、release 的来源。覆盖 Shift/Alt/Ctrl、AltGr、Option-as-Meta、布局解析、小键盘、主/独立窗口、应用快捷键与焦点切换。IME 提交和物理键事件各自检查，确保实际文字只发送一次。默认 legacy、VT52、Bracketed Paste 和未协商会话纳入回归。查询应答使用当前 Tab 的已有有界输出队列。
- 源码入口为 `vendor/vte/src/ansi.rs`、`vendor/alacritty_terminal/src/term.rs`、`src/terminal/{protocol,model,input}.rs`、`src/app/{input,terminal_bridge/input,terminal_bridge/native}.rs` 和 `ui/terminal-pane.slint`。锁定依赖已有键盘模式与输入 DTO，优先复用。

## P1C xterm modifyOtherKeys

- 复用 VTE 的 `set_modify_other_keys` 和 `report_modify_other_keys` 回调。用 xterm 的控制序列与修饰键表确定模式 0/1/2 的编码和查询。把 xterm 的格式选项单独登记。对同一按键分别验证 legacy、xterm 和 Kitty；两协议均已协商时采用 Kitty 编码一次，停用后由仍生效的模式接管。 [xterm 修饰键说明](https://invisible-island.net/xterm/modified-keys.html) · [xterm 控制序列](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

## P1D Raw Mode

- 本地 Unix PTY 由前台程序通过 termios 控制，SSH 远端 PTY 由远端系统和程序控制。现有本地启动与 SSH PTY 请求设置的是输出换行属性。现有本地测试已覆盖关闭回显与规范输入后的字节应答。
- 增加隔离探针。先保存 TTY 属性，再进入 Raw Mode。以十六进制核对单键、ESC、CR/LF、UTF-8 和控制字节在正常退出、停止和重连场景下的传递。探针输出分类结果，结束时恢复原状态。Unix 本地 PTY 与受控真实 SSH 各自留证，SSH loopback 用于核对应用通道字节。Windows 原生交互在 P1E 使用 Console 输入模式验收。 [termios Raw Mode](https://man7.org/linux/man-pages/man3/termios.3.html#Raw_mode) · [SSH PTY 申请与终端模式](https://datatracker.ietf.org/doc/html/rfc4254#section-6.2)
- 客户端独立控制先以具体 TUI 复现决定。在前台程序自设模式且字节往返正确时，交付 Raw Mode 兼容性与回归记录。若复现明确需要客户端控制，单独写出适用传输、触发方式、标志所有权和恢复契约，再按该边界实施。入口为 `src/local_shell.rs`、`src/local_shell/tests.rs`、`src/ssh.rs` 和 `src/ssh/worker.rs`。

## P1E–P1F 平台验收

- Windows ConPTY 已由 `portable-pty` 接入。记录 Windows 架构、终端程序和控制台输入模式，复现真实键与 IME、粘贴、不同尺寸、退出及再次启动。保留 CI 的原生目标测试结果，实际输入和显示另外留证。 [Microsoft ConPTY 文档](https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session)
- 差分渲染记录模型更新、软件呈现和 Skia 呈现。用单行和光标更新检查未变化行的 model identity，再验收放大、DPI 变化、遮挡恢复及软件/Skia 各自的脏区和全帧行为。优先用现有测试和 backend 记录复现。GUI 视觉由用户确认。 [渲染架构](../../../architecture.md)
- 每批保留测试命令、平台与版本、输入/预期/实际字节、通过或待验收状态。按仓库规则跑 Cargo、平台矩阵及文档门禁。与 P0J 重合的真实 SSH 和呈现验收共享证据。P1 收口后同步双语使用说明与能力矩阵。

## P1G Kitty、Mode 2026 与 Mouse / Focus 集成验收

- 基线按现有代码和 P1A–P1F 记录冻结。Kitty 协商、CSI-u 编码和桌面事件已接通；Mode 2026 已由 VTE 按同步序列缓存输出、由应用层延迟发布快照；xterm 鼠标模式和 1004 focus report 已接入 TerminalModel、Slint callback 与当前 Tab 的 worker。现有单项字节和状态测试保留为回归基线，不列作待实现功能。
- 先做协议层交叉回归。Kitty 覆盖 flags 1/2/4/8/16、查询、push/pop、press/repeat/release、文本提交与 legacy / modifyOtherKeys 优先级。Mode 2026 覆盖 `CSI ?2026h/l` 分片、重复 begin/end、DECRQM、2 MiB 缓冲上限、结束和超时后的最终快照与光标状态。现实现采用 150 ms 超时，Contour 文档指出超时长度尚无统一约定，因此本轮验证此项目策略及上限，不将 150 ms 当作跨终端标准要求。 [Kitty Keyboard Protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) · [Contour Synchronized Output](https://contour-terminal.org/vt-extensions/synchronized-output/)
- 再验证 Mouse / Focus 的应用路由。鼠标模式覆盖 1000/1002/1003，坐标编码覆盖 1005/1006/1015/1016，检查 cell 与 physical pixel 坐标、DPI、Bidi 视觉列逆映射和 DEC 双宽/双高行变换。验证 press/release/drag、wheel 在远端报告、alternate scroll 和本地滚动/选区之间的路由；切换模式后新事件必须按当前模式编码。Focus 1004 逐字节核对 `CSI I` / `CSI O`，覆盖重复焦点通知、pane/Tab/主窗口/独立窗口切换、失焦、断线和重连。 [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)
- 应用行为回归组合三组状态：在 Kitty event-types 下切换 pane 或窗口，检查 release 只归属原按键会话且不会向新焦点 Tab 泄漏；在 Mode 2026 hold 期间继续发送键盘、鼠标和 focus report，确认协议输入/应答及 shutdown 不被渲染冻结；两 Tab 分别启用/关闭鼠标与 focus mode，检查 parser、快照和 worker 状态隔离。IME 提交与物理键继续分别断言，确保不重复输入。
- 验证顺序为 `src/terminal/tests/` 的模型/字节矩阵、`src/app/terminal_bridge/tests.rs` 与 `src/app/behavior_tests.rs` 的无窗口路由测试，再进行 macOS、Windows、Linux 原生输入验收。原生矩阵记录系统版本、键盘布局、输入法、窗口类型、终端尺寸/DPI、触发事件、预期和实际字节。Windows 使用原生 runner，其他目标使用 CI 对应原生 runner；交叉编译不替代运行证据。
- 完成条件是所有模式组合均无跨 Tab/window 路由、重复/丢失输入、悬挂同步帧或坐标偏移；自动化验证通过，平台手工项逐项留证。发现实现缺陷时再新增有明确边界的实现步骤，不预先扩大 P1G 的代码范围。P1B 的真实布局、AltGr、IME 与独立窗口复测仍由 P1B 保持跟踪。
