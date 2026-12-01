# P1 交互式工具验证记录

2026-11-30，macOS ARM64，Rust 1.97.1，Slint 1.18.1，portable-pty 0.9.0。

| 步骤 | 已取得的证据 | 待验收 |
| --- | --- | --- |
| P1A Kitty 模式 | CSI 设置、加位、减位及查询；4096 项有界栈淘汰与标题栈隔离；主/备屏、RIS、不同模型 | 无 |
| P1B 键盘事件 | flags 1/2/4/8/16 的组合编码，逐字节回归；应用回调的 press/repeat/release、IME 单次提交、失焦过滤与同会话 worker 输入 | macOS、Windows、Linux 的真实键、AltGr 与 Option-as-Meta、NumLock、非美式布局和 IME，以及主/独立窗口切换 |
| P1C xterm | 模式 0/1/2、查询、Ctrl+C 对照、Kitty 优先和 pop 后 xterm 恢复；采用默认 CSI 27 格式 | xterm 可选 formatOtherKeys 另外登记，当前只提供默认格式 |
| P1D Raw Mode | 使用本地 shell worker，另经认证的 loopback SSH worker 转发给服务器端原生 Unix PTY；输入和恢复逐字节验证，Raw Mode 中停止后重开 | 部署在另一台主机的 SSH 客户端/服务器组合由 P0J 验收 |
| P1E ConPTY | CI 矩阵含 Windows x64/ARM64；原生测试涵盖启动、resize、输入、退出、重开与停止 | 在 Windows runner 执行测试，原生键、IME、粘贴和控制台输入模式 |
| P1F 差分呈现 | Rust 可见行快照、Slint 行 model identity 和光标测试；隔离运行 CoreGraphics/softbuffer 13 项单测 | 软件与 Skia 在真实窗口中的单行、光标、resize、DPI、遮挡恢复及用户视觉验收 |
| P1G 协议集成 | 同步输出重复 begin/end、150 ms 超时发布、2 MiB 缓冲释放和 DECRQM 分片；同 profile 双 Tab 状态隔离；真实 Telnet loopback 在 hold 期间转发 Kitty 键盘、粘贴、SGR 鼠标 press/release 与 1004 focus；双 worker Tab 切换及重复/迟到 focus 通知 | macOS、Windows、Linux 原生键盘/IME、鼠标与焦点矩阵尚未人工验收；Windows x64 缺 Windows SDK，Linux ARM64 缺交叉 pkg-config sysroot |

## 字节与呈现证据

- Kitty flags 31 时，`a` 按下、重复、释放依次为 `CSI 97;1;97u`、`CSI 97;1:2;97u`、`CSI 97;1:3u`。独立提交的“你”产生一次 `CSI 0;1;20320u`。应用回归同时覆盖既有焦点上报、传统 Ctrl+C 与 bracketed paste。
- Ctrl+C 的原始键字节为 `03`。xterm 模式 1 保留该行为，模式 2 产生 `CSI 27;5;99~`。Kitty disambiguate 生效时产生 `CSI 99;5u`。
- Raw Mode 探针发送 `78 1b 0d 0a e4 bd a0 03 00`，两条通路读取到相同的九个字节。前台 shell 核对退出前的 `stty -g` 与保存值相同。停止场景在进入 Raw Mode 后主动关闭会话，随后开新会话再完成探针。前台程序维持本地或远端 termios 的所有权。
- 局部行更新保留未修改行及其 runs 的 identity。软件后端验证独立脏矩形只选中相交 CoreGraphics 图层及跨图层边界的映射。源码中的 Skia/Metal 仍按脏区裁剪绘制，再提交整个 drawable。 [双渲染器架构](../../../architecture.md)
- 仓库全量自动化为 1,198 项。macOS ARM64 和 Intel 的目标级 Cargo check、严格 Clippy 和构建通过，两个产物架构已核对。其余平台的原生构建和运行以相应 runner 的实际记录为准。
