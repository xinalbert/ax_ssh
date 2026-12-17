# 项目研究记录

2026 年 11 月 28 至 30 日补录的 `00:00 +0800` 表示原记录仅精确到日期。

## 2026-12-17 RustSec 停止维护告警的升级路径

- 时间：2026-12-17 13:49 +0800
- 检索问题：当前锁文件的 7 条停止维护告警分别由哪些依赖引入，能否通过版本升级消除？
- 检索原因：用户要求逐项升级审计涉及的依赖。
- 来源列表：[RustSec 公告库快照](https://github.com/RustSec/advisory-db/tree/34c4348eb368207fb6b5322181ae126a39881ce6)及 crates.io 索引、锁定包的 Cargo 清单、三平台 `cargo tree`。
- 关键结论：7 条公告均未列出修复版本。Jiff 已在锁文件中，可替代 AxSSH 对 Chrono 的直接调用。zbus 6 合并了原有的三个独立包，通知链已使用 zbus 6，Linux 密钥环和 Slint 1.18.1 的桌面设置仍依赖 zbus 5。其余告警来自 Slint 的构建或渲染依赖。
- 对实施计划的影响：迁移 AxSSH 的时间格式化调用，沿用 Rust 1.92。复扫锁文件并记录仍触发告警的上游依赖。
- 未解决问题：Slint 的 Chrono、spin_on 和文本渲染链，以及 Linux 密钥环和桌面设置的 zbus 5 依赖。

## 2026-12-02 OSC 22 指针形状与屏幕状态

- 时间：2026-12-02 21:15 +0800
- 检索问题：指针形状设置、恢复及切屏应该如何解释？
- 检索原因：当前 VTE 已识别形状名，AxSSH 需要定义可交付的界面子集。
- 来源列表：[kitty 指针协议](https://sw.kovidgoyal.net/kitty/pointer-shapes/) · [Ghostty OSC 22](https://ghostty.org/docs/vt/osc/22) · `vendor/vte/src/ansi.rs` 的形状名分派及 Cargo 锁定的 Slint 1.18.1 内置光标列表。
- 关键结论：kitty 定义可选 `=`、空值恢复、分屏状态和 RIS 清理。Ghostty 也使用 CSS 风格名称。Slint 支持其中的常用指针，部分缩放与排版指针缺少对应项。
- 对实施计划的影响：首轮实现单形状设置与恢复，按屏存储并通过终端快照发布。无对应样式时显示文本指针。
- 未解决问题：kitty 形状栈和能力查询的兼容需求，以及三平台的原生指针样式验收。

## 2026-11-30 REP 与字素边界

- 时间：2026-11-30 07:22 +0800
- 检索问题：CSI REP 在零宽附标、控制序列和多码点字素之后应重复什么内容？
- 检索原因：P0I 新增网格字素续接后，VTE 现有 REP 状态会把最后一个零宽码点当作重复源，且重复结果不应意外续接原字素。
- 来源列表：[XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) 的 REP 定义；[ECMA-48 与 VTE REP 行为讨论](https://bugzilla.gnome.org/show_bug.cgi?id=787701)，其中 VTE 维护者记录 xterm 忽略组合附标并重放基础字符的既有行为。
- 关键结论：REP 指向前一个图形字符。VTE 按 xterm 兼容方式忽略零宽组合附标，控制和其他控制序列结束候选，REP 本身也不形成可继续重复的新候选。多码点字素整体重放需要将输入流历史与屏幕格状态分离，本项目继续采用前一个可打印正宽标量的有限行为。
- 对实施计划的影响：锁定宽度表用于区分可打印正宽标量和零宽后缀；每次 REP 都结束网格字素续接。增加附标、控制边界、重复链和 ZWJ 字素测试，不改屏幕状态所有权或 SSH 边界。
- 未解决问题：本轮不实现完整字素 REP，也没有真实终端/TUI 对照；跨行搬移既有主格以容纳晚到的宽度增长仍待单独设计和验收。

## 2026-11-29 DECSCA 与选择性擦除

- 时间：2026-11-29 00:00 +0800
- 检索问题：字符保护由哪种状态控制，选择性擦除与普通 ED/EL 的作用范围及 DECSC 保存关系是什么？
- 检索原因：base D16/D17 相互依赖；需要避免把保护误做成视觉 SGR、影响普通擦除或跨越未选入的矩形擦除协议。
- 来源列表：[DEC VT520 Programmer Reference Manual](https://vt100.net/dec/ek-vt520-rm.pdf) 的 DECSC、DECSCA、DECSED 和 DECSEL 条目；[XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) 对 DECSCA 参数的定义；此前下载的 [xterm 411 源归档](https://invisible-island.net/archives/xterm/xterm-411.tgz) 中 `charproc.c` 的 CASE_DECSCA/DECSED/DECSEL 与 `util.c` 的 ClearInLine2/ClearRight/do_erase_display。
- 关键结论：DECSCA 的 `CSI Ps \" q` 令后续写入字符可擦/受保护，0 与 2 可擦、1 受保护；DECSED `CSI ? Ps J` 与 DECSEL `CSI ? Ps K` 只清可擦字符，Ps 0/1/2 分别选择光标到末尾、开头到光标、全部。DEC 手册明确 DECSC 会保存 Selective erase attribute，且保护属性与 SGR 视觉属性分离。
- 对实施计划的影响：将保护作为 core cell 写入标志，VTE 只分派控制；单独添加 selective erase 操作，保持普通 ED/EL 无条件擦除；SGR 0 不能误清当前 DECSCA 写入状态。选择性擦除包含待换行光标格并清除 pending-wrap，按 xterm 的整字边界处理宽字符。
- 未解决问题：不实现 DECSERA/DECERA、SPA/EPA 或 Erasure Mode；其他 VT level 兼容、vttest 与真实终端仍需后续验证。

## 2026-11-28 DECCOLM 与页宽策略

- 时间：2026-11-28 00:00 +0800
- 检索问题：80/132 列模式的清屏、home、边界复位及与桌面窗口尺寸的关系。
- 检索原因：用户继续 P0F，原实现只清屏且模式查询为不支持，不能据此声明列模式。
- 来源列表：[DEC VT510 DECCOLM](https://vt100.net/docs/vt510-rm/DECCOLM.html)、[DEC DECSCPP](https://vt100.net/docs/vt510-rm/DECSCPP.html)、[xterm 411 源归档](https://invisible-island.net/archives/xterm/xterm-411.tgz) 的 charproc.c DECCOLM 与 set_column_mode。
- 关键结论：DECCOLM 切换 80/132 列并清当前页、home、恢复边界、关闭 DECLRMM；xterm 重复请求仍执行清屏/home，并将原生窗口 resize 作为单独受控动作。DECSCPP 是不同函数，本轮不混用或实现。
- 对实施计划的影响：固定终端页宽，保留本地窗口/字体控制，水平滚动呈现超宽页；同连接 worker/PTY 同步页尺寸，精确格距用于像素回报。DECSTR 保留列模式，RIS 回到最近自动布局，明确这是桌面应用策略。
- 未解决问题：不实现 DECSCPP、DECNCSM、原生窗口控制和双高/双宽；其它平台原生、真实 SSH/vttest 和用户 GUI 继续待验收。

## 2026-11-26 SSH exec、TCP 转发和 OpenSSH 配置

- 时间：2026-11-26 08:44 +0800
- 检索问题：锁定的 russh 是否提供旧版 SSH 客户端常用的 exec、TCP 转发和 Agent 会话绑定接口？
- 检索原因：用户确认先检索再实施首批高级 SSH 工具。
- 来源列表：[RFC 4254](https://www.rfc-editor.org/rfc/rfc4254)、[OpenSSH ssh_config](https://man.openbsd.org/ssh_config)、[OpenSSH Agent 扩展](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.agent)、[russh 0.65.4](https://docs.rs/russh/0.65.4/russh/client/struct.Handle.html)及本机锁定的源码。
- 关键结论：russh 已支持直接 TCP channel、exec 和绑定。Exec 要独立消费确认、数据与退出事件。Agent forwarding 请求的通道回复与 PTY 或 shell 回复使用相同的成功与失败事件。
- 对实施计划的影响：先等待 Agent 请求确认再申请 PTY。导入使用匹配 Host 块的首值规则，遇到 Include 或 Match 停止解析。网络工具继续使用现有 SSH worker 和主机信任。
- 未解决问题：OpenSSH 代理链、其他转发方向、连接复用及批处理仍属后续范围。

## 2026-11-23 russh 0.65.4 与 RSA 正式版

- 时间：2026-11-23 14:06 +0800
- 检索问题：当前 Rust 1.92 基线能否更新 russh 并移除 RSA 审计豁免？
- 检索原因：用户授权应用 Cargo 预演中的兼容更新。
- 来源列表：[russh 0.65.4](https://github.com/Eugeny/russh/releases/tag/v0.65.4)、[RSA 公告](https://rustsec.org/advisories/RUSTSEC-2023-0071.html)、[RustSec 公告库](https://github.com/RustSec/advisory-db)，以及 Cargo registry 中已下载的 russh 0.65.4 manifest 与本机锁文件。
- 关键结论：russh 0.65.4 声明 Rust 1.89，启用 RSA 时依赖 RSA 0.10 和 PKCS#1 0.8。当前锁文件解析到 RSA 0.10.0，满足 RSA 公告的修复版本范围。
- 对实施计划的影响：同时更新五项直接和 24 项传递依赖，CI/Release 恢复无豁免审计。
- 未解决问题：其他平台的编译与链接由原生 CI 验证。

## 2026-11-19 终端文本区与 PTY 像素度量

- 时间：2026-11-19 11:55 +0800
- 检索问题：文本区、单格和 PTY 的像素尺寸应如何区分，混排字形宽度能否作为格坐标？
- 检索原因：对照终端显示链路与协议，定位分数 DPI 下逐格取整造成的偏差。
- 来源列表：[RFC 4254 §6.2](https://www.rfc-editor.org/rfc/rfc4254.html#section-6.2)、[RFC 4254 §6.7](https://www.rfc-editor.org/rfc/rfc4254.html#section-6.7)、[xterm 控制序列](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)、[UAX #11](https://www.unicode.org/reports/tr11/)、[UAX #29](https://www.unicode.org/reports/tr29/)；锁定的 Alacritty Terminal 0.26.0、VTE 0.15.0 以及 Slint 度量源码。
- 关键结论：xterm 区分文本区与单格的像素应答；SSH PTY 的行列尺寸与像素尺寸独立。锁定的 Alacritty 文本区应答按整数单格乘行列，无法保留分数 DPI 下的整个格网范围。Unicode 字符宽度和字素分段不等同于字体渲染宽度。
- 对实施计划的影响：分别取整单格和整个格网；共享格网范围给查询、鼠标边界和 resize，不改变解析器的 Unicode 占格规则或 SSH 信任边界。
- 未解决问题：未扩大 window-operation 查询覆盖范围；分数 DPI 跨屏、截图中的字形显示和真实远端 TUI 仍需实机验收。

## 2026-11-16 五项兼容依赖与 RSA 修复阻塞

- 时间：2026-11-16 11:50 +0800
- 检索问题：哪些直接和间接依赖可在现有 MSRV/平台约束内升级，RSA 旧公告是否已有修复？
- 检索原因：用户要求先核对可升级包，随后授权更新。
- 来源列表：[russh 0.65.1](https://github.com/Eugeny/russh/releases/tag/v0.65.1)、[notify 8.2.2](https://github.com/notify-rs/notify/releases/tag/notify-8.2.2)、[rubato 5.1.0](https://github.com/HEnquist/rubato/releases/tag/v5.1.0)、[uuid 1.29.2](https://github.com/uuid-rs/uuid/releases/tag/v1.29.2)、[rand 0.10.4](https://crates.io/crates/rand/0.10.4)、[RSA 公告](https://rustsec.org/advisories/RUSTSEC-2023-0071.html)、[CPAL 0.18.2](https://github.com/RustAudio/cpal/blob/v0.18.2/README.md#minimum-supported-versions)；registry API 和发布 crate 的 Cargo.toml/变更记录。
- 关键结论：russh 0.65.1 修复 kex_done 先于 host-key 验证等问题并移除 `untrusted 0.7.1`/`generic-array 0.14.9` 依赖（`generic-array 1.4.5` 保留）；notify 8.2.2 修复 Windows watcher 关闭死锁并将 MSRV 提至 1.88；rand 0.10.4 修复反序列化 Uniform Duration 的 panic；rubato 5.1.0 开放 sinc 插值器；uuid 1.29.2 为补丁更新。五项候选 MSRV 最高 1.89。RSA 0.10.0 已发布且 RustSec patched 为 >=0.10.0，但 russh 0.65.1 精确依赖 =0.10.0-rc.18 与 =0.8.0-rc.4 PKCS#1，普通更新不能迁移稳定版；CPAL 最新版仍要求 macOS 14.2。
- 对实施计划的影响：更新五项及可解析兼容间接版本，保留 Rust 1.92/macOS 11/Slint 1.18.1 和既有唯一 RSA 审计例外；修正“RSA 尚无修复”的过时当前说明，不绕过上游 pin。
- 未解决问题：更新后本机 1030 项测试、完整门禁、原生 build 和 Rust 1.92 check 已通过；Windows/Linux/Intel macOS 原生验证和真实音频、watcher、GUI 由 CI/用户完成；RSA 稳定版迁移仍受上游 pin 限制。

## 2026-11-16 Windows 经典旗帜资源与许可

- 时间：2026-11-16 10:55 +0800
- 检索问题：加入经典版本后，哪些小尺寸旗帜资源有明确来源和许可？
- 检索原因：用户确认经典 Windows 也需覆盖；现有 retro 资源与 XP/Vista/7 的旗帜世代不同。
- 来源列表：[Simple Icons 经 Iconify 返回的 windowsxp](https://api.iconify.design/simple-icons.json?icons=windowsxp)、[Simple Icons CC0 许可](https://github.com/simple-icons/simple-icons/blob/develop/LICENSE.md)、[Icon-Icons 样式参考](https://icon-icons.com/zh/icons/windows)。
- 关键结论：Simple Icons 历史 windowsxp 是 24×24 单色旗帜，上游标记 hidden；CC0 许可明确。保留 currentColor 路径/视口并由 SVG 外壳提供蓝色默认值；XP/Vista/7 与 Server 2003/2008 共享此轮廓，不宣称不同版本有独立原图或四色旗帜。
- 对实施计划的影响：经典范围已由用户确认，加入 XP/Vista/7、retro 和早期 Server；资产记录来源、隐藏状态、哈希与蓝色外壳说明。原有 8/11/retro 原图不改。
- 未解决问题：未进行应用截图或用户视觉验收；本机 macOS 编译/数值回归不能替代 Windows/Linux 原生显示确认。

## 2026-11-16 Windows 产品身份与图标版本

- 时间：2026-11-16 10:33 +0800
- 检索问题：Windows 是否应按版本选图，怎样避免误把 Server 或 Windows 11 归入 Windows 10？
- 检索原因：用户提供图标参考并要求区分 Windows 版本。
- 来源列表：[用户参考 Icon-Icons](https://icon-icons.com/zh/icons/windows)、[Microsoft 操作系统版本表](https://learn.microsoft.com/en-us/windows/win32/sysinfo/operating-system-version)、[Win32_OperatingSystem](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-operatingsystem)、仓库 `assets/os-icons/manifest.json` 和 `src/ssh/system_release.rs`。
- 关键结论：Windows 10、11 和多个 Server 产品共用 10.0 版本号，不能单凭该值区分；现有探测返回 Caption 并保留首行，可直接按明确产品名称映射。现有 Windows 8/11 矢量可复用；Server 长名称资源不适合作为 16px 图标。
- 对实施计划的影响：目录接入现代桌面和 Server，未知版本兜底，手动选择优先；自动检测的旧通用 Windows 缓存按已有 release 细化，不新增远端探测。
- 未解决问题：经典版本范围等待用户偏好；本机是 macOS，真实 Windows 和跨平台视觉仍需对应环境验收。

## 2026-11-11 原生 OpenSSH 复现与会话复用边界

- 时间：2026-11-11 10:53 +0800
- 检索问题：握手等待是否只发生在 AxSSH，缓存服务器能力能否跳过后续初始化？
- 检索原因：用户在重试构建中仍观察到约 15 秒启动等待，希望首次获取后保存并自动更新。
- 来源列表：本轮前已完成的原生 OpenSSH INIT-only/只读命令诊断及应用阶段日志；锁定 `russh-sftp 3.0.1` 的 `RawSftpSession::init`、关闭和 server launcher 源码；当前 worker/discovery/download 源码。
- 关键结论：原生 OpenSSH 一次认证约 78 ms、subsystem accepted 约 93 ms，随后 18 秒没有收到任何 VERSION 字节；后两次相同 INIT-only 约 1398/1001 ms 完成。另一只读命令曾 15 秒无输出，后续约 1.3 秒正常；这些现象支持继续检查服务端会话/进程及启动环境，但不能锁定某个初始化脚本或资源为根因。应用日志的 discovery initialization failed 显示单次约 15003 ms，现有 INFO 日志不能反推准确点击到首字节时间。缓存 VERSION 不能代替新通道必需的 INIT/VERSION；当前已认证 transport 内复用已初始化会话可以减少重复触发该阶段，重建时重新取得能力。
- 对实施计划的影响：R1 缓存最多两个成功清理的 ready session，观察 EOF/错误并在额度压力下释放；R2 单文件绕过扫描，仍实时核验路径、类型、大小及 handle，增加请求/就绪/启动/首批数据 INFO 日志；所有缓存仅属本次 transport，不落盘或跨重连复用。测试 server launcher 会派生 detached I/O，新增 fixture bridge 才能可靠验证实际关闭和许可释放。
- 未解决问题：具体服务端原因及用户业务场景优化后的实际启动耗时仍待验证；首个新会话或失效后重建仍可能遇到服务端启动延迟。诊断未查看私钥内容或下载业务文件。

## 2026-11-11 SFTP 握手超时、子系统确认与初始化恢复

- 时间：2026-11-11 09:05 +0800
- 检索问题：递归下载的 handshake Timeout 是否包含服务端 subsystem 拒绝，何时能够安全重试？
- 检索原因：用户日志在 2026-11-10 17:14、17:17、17:19 出现扫描握手超时；17:18 重连后的 browser 已就绪，下一次扫描仍超时。
- 来源列表：[justsftp over russh](https://docs.rs/justsftp/latest/justsftp/#over-russh)、[russh-sftp 请求计时问题 #95](https://github.com/AspectUnk/russh-sftp/issues/95)、[OpenSSH MaxSessions](https://man.openbsd.org/sshd_config#MaxSessions)；锁定 russh 0.65.0 的 channel/stream 生命周期、russh-sftp 3.0.1 初始化/请求源码、本机历史日志与密钥认证诊断。
- 关键结论：`request_subsystem` 只提交请求；必须显式等待 Success/Failure，否则拒绝可能表现为 SFTP 握手超时。Raw Channel 丢弃不关闭，ChannelStream 丢弃会请求关闭，因此待确认状态也需关闭 guard。#95 报告请求在真正写入 socket 前开始计时，只是并发排队的可能线索，不能证明此次根因。OpenSSH 默认 MaxSessions 为 10，当前客户端已限制后台通道。此前原生单次/六通道与实际 Rust 扫描正常；本轮修改后的同一密钥/固定主机指纹复测，browser 和两次扫描初始化通过（约 888/859 ms 到达预期不存在路径的 LSTAT），未下载业务文件、查看密钥内容或关闭主机验证。原生 OpenSSH 默认认证受旧 ssh-rsa 策略限制，逐命令兼容后成功；这是认证阶段的独立问题，不能解释已认证连接的 SFTP 握手超时。
- 对实施计划的影响：H1 显式确认并记录阶段/ID/耗时，超时或取消关闭通道；H2 只对扫描初始化临时故障重试两次，退避 1/2 秒，新开同一连接的 subsystem。元数据检查开始后不重放，明确拒绝立即失败；不因推测提高全局超时或更换依赖。
- 未解决问题：历史故障未在诊断时复现，无法区分当时的服务端进程/资源、网络或客户端写队列延迟；需再次发生时结合新增阶段日志及服务端 sshd/subsystem 日志判断。当前实机通过不等于历史根因已解决。

## 2026-11-05 通道拒绝与循环重连实证

- 时间：2026-11-05 14:03 +0800
- 检索问题：为何一批文件触发反复重连，主流客户端如何限制并发？
- 检索原因：用户已运行诊断构建；13:51:56 同时拒绝多个新 channel，紧接 app 主动退役并在 1 秒后重连。
- 来源列表：[OpenSSH MaxSessions](https://man.openbsd.org/sshd_config#MaxSessions)、[OpenSSH sftp](https://man.openbsd.org/sftp)、[WinSCP transfer queue](https://winscp.net/eng/docs/transfer_queue)；本机诊断日志及 worker/monitor 源码。
- 关键结论：MaxSessions 限制同一网络连接上的并存 shell/subsystem，OpenSSH 默认 10；sftp 的请求流水线并发不是通道数。WinSCP 默认两项后台操作，其余排队，后台连接保留复用。AxSSH 原先最多 8 discovery 加可配置 16 transfer，另有 browser/write/probe，叠加无统一预算。实锤链为 AdministrativelyProhibited -> recoverable transfer -> app retire -> 1 秒重连，无先行心跳超时；服务端的实际 MaxSessions 尚未读取。
- 对实施计划的影响：S6 限制同一连接的后台 subsystem 总量并只并行一个 discovery，保留 browser 容量；通道拒绝在原连接有限退避重试，文件流失败有限重试并重新验证文件；app 只由会话终态驱动 reconnect，持续局部失败明确上报。SSH owner 管预算与重试，app owner 仅映射状态，不改信任或凭据。
- 未解决问题：实际 sshd 策略和初始握手超时需服务端日志才能确定；新行为仍需用户在真实服务器复现。

## 2026-11-05 SSH 心跳与 SFTP channel 恢复边界

- 时间：2026-11-05 12:17 +0800
- 检索问题：已有 SSH keepalive 时，SFTP channel 关闭是否应直接断开整个 SSH 会话？
- 检索原因：用户质疑反复断联处理，要求先核对标准再修改。
- 来源列表：[RFC 4254 §5 与 §5.3](https://www.rfc-editor.org/rfc/rfc4254.html#section-5.3)、[OpenSSH ServerAliveInterval/ServerAliveCountMax](https://man.openbsd.org/ssh_config#ServerAliveInterval)；本机锁定 russh 0.65.0 channel/client 和 russh-sftp 3.0.1 reader/request 源码，以及 `src/ssh.rs`、`src/sftp.rs`。
- 关键结论：SSH 在同一加密连接复用多个 channel，channel EOF/close 只结束对应数据流；ServerAlive 检测对端是否响应，不承诺 subsystem 进程永不退出。AxSSH 已配置 20 秒 keepalive、3 次未响应上限和 90 秒 transport inactivity；browser 另有 15 秒请求/握手超时与 EOF 观察。浏览器关闭后直接退出 SSH worker 会把局部故障放大为整条连接重建。RFC 不规定自动重开次数或退避时长。
- 对实施计划的影响：S5 在 live transport 上优先重开 `sftp` subsystem，恢复最后成功目录且独立传输继续；最多连续两次、1/2 秒退避，首个目录页成功并持续存活 30 秒后恢复额度，参数属于本项目策略。任务仅返回 stream，由 worker 持有 browser 与取消/join；失败/额度耗尽再进入既有 SSH reconnect 和传输意图重放。
- 未解决问题：客户端 EOF 不能证明服务端关闭的具体原因，须结合服务器 sshd/subsystem 日志判断进程退出、策略/资源限制或网络因素；真实服务器和非 macOS 平台仍需手工/原生 CI 验证。

## 2026-11-04 SFTP 断连恢复公共实现检索

- 时间：2026-11-04 09:00 +0800
- 检索问题：SFTP transport 断开后，如何避免排队、活动和等待冲突确认的文件传输被静默丢弃？
- 检索原因：用户反馈 SFTP 报错后传输被漏掉，需要先检索公共客户端的重试语义再确定修复边界。
- 来源列表：[OpenSSH sftp manual](https://man.openbsd.org/sftp)、[OpenSSH sftp(1)](https://man7.org/linux/man-pages/man1/sftp.1.html)、[WinSCP resume](https://winscp.net/eng/docs/resume)、[lftp manual](https://lftp.yar.ru/lftp-man.html)。
- 关键结论：OpenSSH 的 `reget`/`reput`、WinSCP 的 resume 和 lftp 的 `get -c`/`put -c` 都把中断工作保留为可重试意图；临时文件在成功发布前保留，并在续传时校验已有内容或指纹。当前 AxSSH 的 SFTP worker 在 transport 关闭时只清理 task，不为 `queued_requests`、`queued_uploads`、`pending_upload_conflicts`、未启动 discovery 和 deferred discovery 发送终态或保留提交意图；应用层随后 `SftpBrowserState::reset()` 清空传输行，因此会出现“报错就不传输”的漏传现象。
- 对实施计划的影响：第一阶段只实现意图保留和新连接重新入队，继续使用现有私有临时文件、完整性检查和失败清理策略；不直接复用未经校验的旧 `.part` 或远端临时文件。真正的字节级断点续传另列为后续目标。
- 未解决问题：连接断开时活动任务的精确进度不能安全转为续传偏移；重连后的远端目录/冲突状态可能已变化，必须重新发现并重新校验。用户主动断开或关闭 Tab 不应自动重试。

历史时间字段说明：2026-10-20 整理时，缺失的精确时刻优先依据原始标题补齐；否则使用可追溯的 Git 入库时间并逐条标明依据。原始事件日期/时区保留，入库时间不等同事件发生时间，实施内容与结论未改写。允许缺少时间字段的旧月份条目保持原样。

## 2026-11-03 依赖候选与 SSH 安全更新审查

- 时间：2026-11-03 13:21 +0800
- 检索问题：MSRV 兼容刷新后仍落后的 CPAL、PKCS#1、RSA 与 russh 候选中，哪些适合本轮更新？
- 检索原因：`cargo update --dry-run -vv` 报告四项落后版本；需要核对平台下限、SSH 上游安全修复和精确传递依赖约束。
- 来源列表：[notify 8.2.1 release](https://github.com/notify-rs/notify/releases)；[russh 0.65.0 release](https://github.com/Eugeny/russh/releases/tag/v0.65.0)；[russh 0.65.0 crate metadata](https://crates.io/crates/russh/0.65.0)；[CPAL README](https://github.com/RustAudio/cpal/blob/master/README.md)；[CPAL 0.18.2 metadata](https://crates.io/crates/cpal/0.18.2)；[RSA README](https://github.com/RustCrypto/RSA/blob/master/README.md)；[RSA Marvin advisory](https://rustsec.org/advisories/RUSTSEC-2023-0071.html)；[PKCS#1 0.8.0 metadata](https://crates.io/crates/pkcs1/0.8.0)。
- 关键结论：notify 8.2.1 的 MSRV 为 1.85，修复空路径 `unwatch` 崩溃并将 macOS FSEvents 后端从 `fsevent-sys` 迁移至 objc2；russh 0.65.0 的 MSRV 为 1.89，修复 SSH 客户端未限制 EXT_INFO 消息数量和对端声明零最大包大小导致 channel 写入停滞等问题。CPAL 0.18.2 的官方平台表要求 macOS 14.2，不能满足 AxSSH 的 macOS 11 部署目标。虽有 `rsa 0.10.0-rc.20` 和 `pkcs1 0.8.0`，russh 0.65.0 的 crate manifest 仍精确依赖 `rsa 0.10.0-rc.18` 与 `pkcs1 0.8.0-rc.4`；RustSec 对 Marvin timing advisory 仍未列出修复版本。
- 对实施计划的影响：升级 russh 到 0.65.0，并只适配本仓库 loopback 测试服务器的 `VerifiedPublicKey` 回调；保留 CPAL 0.17.3、russh 固定的 RSA/PKCS#1 prerelease 及现有单项审计例外，不用本地 override 绕过上游精确依赖。
- 未解决问题：非 macOS 平台仍依赖原生 CI 验证；RSA timing 风险只有在上游发布可用修复并解除 russh 精确 pin 后才能关闭。

## 2026-10-30 RustSec 修复版本与撤回状态

- 时间：2026-10-30 14:58 +0800
- 检索问题：三个漏洞依赖应选择哪些兼容、未撤回且满足 Rust 1.92 MSRV 的修复版本？
- 检索原因：CI 报 RUSTSEC-2026-0387、0385、0414；Cargo 对最低修复版本 crypto-bigint 0.7.6 发出 yanked 提示。
- 来源列表：[crypto-bigint 公告](https://rustsec.org/advisories/RUSTSEC-2026-0387.html)、[ctutils 公告](https://rustsec.org/advisories/RUSTSEC-2026-0385.html)、[pulldown-cmark 公告](https://rustsec.org/advisories/RUSTSEC-2026-0414.html)、[crypto-bigint registry](https://crates.io/api/v1/crates/crypto-bigint)、[ctutils registry](https://crates.io/api/v1/crates/ctutils)、[pulldown-cmark registry](https://crates.io/api/v1/crates/pulldown-cmark)。
- 关键结论：修复下限分别为 0.7.6、0.4.4、0.13.5，但 crypto-bigint 0.7.6–0.7.8 已撤回；registry 显示同系列 crypto-bigint 0.7.10 和 ctutils 0.4.7 均未撤回且 rust-version 为 1.87，pulldown-cmark 0.13.5 为 1.71.1。
- 对实施计划的影响：F1 最终锁定 0.7.10/0.4.7/0.13.5，仅改三项版本及 checksum，保留其它解析和 CI RSA 例外；用更新后的 RustSec 数据库审计。
- 未解决问题：停止维护的间接依赖和 clipboard-win 已撤回警告不在这三个漏洞修复中；全平台实际编译仍依赖后续验证。

## 2026-10-13 标准光标显隐与有界重绘

- 时间：2026-10-13 17:55 +0800
- 检索问题：如何遵循标准显隐和同步输出语义，同时减少 LLM CLI 分包重绘时的临时光标位置？
- 检索原因：用户确认无 tmux 也会偶发闪跳，并要求改成标准终端实现。
- 来源列表：[xterm DECTCEM](https://www.invisible-island.net/xterm/ctlseqs/ctlseqs.html)；[同步输出规范](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md)；[Alacritty event loop](https://github.com/alacritty/alacritty/blob/master/alacritty_terminal/src/event_loop.rs)；锁定 `alacritty_terminal 0.26.0`/`vte 0.15.0` 的本机源码。
- 关键结论：DECTCEM 只指定显隐，不定义一帧的边界；2026 才保留上一帧直到结束/超时。锁定解析器沿用 150ms 超时；Alacritty 先有界解析可用 PTY 数据再发 redraw wakeup。AxSSH 的 24ms 隐藏等待是额外启发式，无法判断复位指令何时到达。隔离探针验证正常隐藏/复位/显示和未超时同步帧不会暴露临时位置，而未同步可见移动、提前显示或同步超时均可能暴露。
- 对实施计划的影响：删除 24ms 状态；沿用标准同步帧和上游 timeout。在现有 worker channel 内按序处理最多 64 个已到达事件，再让出 Tokio 并优先到期呈现；保留 renderer/FPS/Slint 和协议模型所有权，不扩展公共 API。
- 未解决问题：未获得实际闪跳时的原始控制序列，不能断言原截图命中某个探针条件；实际 LLM CLI 的视觉验收仍需用户确认，标准实现不保证无同步保护的任意应用都无闪跳。

## 2026-10-01 Rust 1.99 原子 API 弃用与 MSRV

- 时间：2026-10-01 23:56 +0800
- 检索问题：Rust 1.99 对 `AtomicUsize::fetch_update` 的弃用和 `try_update` 稳定版本是否允许项目直接替换？
- 检索原因：macOS Intel CI 的 `-D warnings` 报弃用，项目仍声明 Rust 1.92.0 MSRV。
- 来源列表：[Rust 官方 Atomic 文档](https://doc.rust-lang.org/std/sync/atomic/struct.Atomic.html)；[Rust 官方 AtomicUsize 文档](https://doc.rust-lang.org/std/sync/atomic/type.AtomicUsize.html)。
- 关键结论：`fetch_update` 自 Rust 1.99 弃用，`try_update` 自 Rust 1.95 稳定；直接替换会让 MSRV 1.92 编译失败。`compare_exchange_weak` 可保留原有成功/失败内存序和零值行为。
- 对实施计划的影响：使用 compare-exchange 循环，不使用 `allow(deprecated)`、不提高 MSRV；另外移除 Clippy 指出的闭包多余借用。
- 未解决问题：Windows/Linux 原生 CI 的最终结果；本机已安装并验证 Rust 1.99 和 1.92。

## 2026-10-01 标准终端的输入回底与刷新视口链路

- 时间：2026-10-01 20:33 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `779726a691d6`；仅表示记录入库时间，原事件具体时分未记录。

- 原始时间：2026-10-01
- 检索问题：标准 terminal 如何在用户查看 scrollback 时处理持续输出、键盘输入和粘贴，避免视口跳动？
- 检索原因：用户要求按标准 terminal 行为修复历史视口中的输入、回车和粘贴交互，并区分输出刷新与用户输入的滚动责任。
- 来源列表：[xterm.js CoreService](https://github.com/xtermjs/xterm.js/blob/master/src/common/services/CoreService.ts)；[xterm.js Viewport](https://github.com/xtermjs/xterm.js/blob/master/src/browser/Viewport.ts)；[Alacritty event.rs](https://github.com/alacritty/alacritty/blob/master/alacritty/src/event.rs)；[WezTerm scroll_to_bottom_on_input](https://github.com/wezterm/wezterm/blob/main/docs/config/lua/config/scroll_to_bottom_on_input.md)。
- 关键结论：xterm.js 默认 `scrollOnUserInput`，仅在 buffer `ydisp` 不在底部且发生用户输入时回底；Alacritty 在输入开始和 paste 路径调用 `on_terminal_input_start`，检测 `display_offset != 0` 后滚到底部；WezTerm 默认 `scroll_to_bottom_on_input = true`，键盘和 paste 共用该检查。输出到达不强制回底；xterm.js 的同步输出还会延后 viewport sync，降低刷新期间闪动。
- 对实施计划的影响：AxSSH 保留输出到达时的 Detached 位置；在有效键或 paste 已成功编码后调用生产 `scroll_terminal_to_bottom`，视口确实改变时立即发布一次 terminal snapshot。未知键、未连接 tab 和编码失败不触发回底；不改 cursor renderer，因为 detached 位置隐藏 live cursor 是标准语义。
- 未解决问题：Slint/winit 目标平台的真实光标闪烁和连续输出视觉仍需用户验收；本轮不引入 renderer 级同步输出改造。

## 2026-10-01 SFTP 本地目录事件监听

- 时间：2026-10-01 11:34 +0800
- 检索问题：如何在 Rust 2024、MSRV 1.92.0 的跨平台桌面应用中监听当前本地目录变化？
- 检索原因：本地栏需要在 Finder、资源管理器或其他本机程序改动目录后自动更新，并避免 UI 线程轮询和高频重复扫描。
- 来源列表：[notify 8.2.0 官方 API](https://docs.rs/notify/8.2.0/notify/)；[Watcher::watch 契约](https://docs.rs/notify/8.2.0/notify/trait.Watcher.html)；`cargo info notify@8.2.0` 的 rust-version 1.77 声明。
- 关键结论：`recommended_watcher` 提供平台推荐后端，`NonRecursive` 监听目录和直接子项；默认 macOS FSEvents。事件可能合并或漏报，网络文件系统可能不发事件，不能把监听当作唯一正确性来源。
- 对实施计划的影响：锁定 notify 8.2.0；每个已加载 SFTP Tab 只监听当前本地目录，通过容量为 1 的通道合并事件，再复用现有后台目录读取，Tab 关闭时释放 watcher。保留手动 Refresh。
- 未解决问题：Windows/Linux 原生 GUI 与网络挂载目录需目标平台验收；网络目录事件缺失时仍须手动刷新。

## 2026-09-30 交互终端高延迟输入标准

- 时间：2026-10-01 12:47 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `cc31a5355f43`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：标准 SSH/TCP 和主流终端如何处理高 RTT 下的按键延迟，AxSSH 应采用哪些低风险调整？
- 检索原因：用户要求按相关建议调整项目的远端输入体验；需要区分协议标准、TCP 小包优化和预测回显架构。
- 来源列表：[RFC 4254 SSH Connection Protocol](https://www.rfc-editor.org/rfc/rfc4254)；[RFC 896 Congestion Control in IP/TCP Internetworks](https://www.rfc-editor.org/rfc/rfc896)；[RFC 9293 TCP](https://www.rfc-editor.org/rfc/rfc9293)；[OpenSSH ssh_config](https://man.openbsd.org/ssh_config)；[Mosh 官方说明](https://mosh.org/)；[Mosh 论文](https://mosh.org/mosh-paper.pdf)。
- 关键结论：RFC 4254 的交互终端仍是远端 PTY 的 SSH channel byte stream，通道窗口和最大包大小负责流控；RFC 9293 要求 TCP 提供关闭 Nagle 的方式，RFC 896 解释单字符输入的小包问题。OpenSSH 提供交互 QoS 与按键时序扰动选项，但普通 SSH 不提供本地预测回显。Mosh 通过屏幕状态同步和预测模型改善高延迟输入，属于独立传输/协议架构。
- 对实施计划的影响：AxSSH SSH 已有 `TCP_NODELAY`、无输入 batching timer 和首个远端输出立即刷新，保留现状；Telnet 使用同样的交互 TCP 小包模型，因此在连接后补 `TcpStream::set_nodelay(true)`。不在本轮引入本地预测回显或 Mosh 后端，避免破坏密码、readline、vim 和 ANSI 控制序列语义。
- 未解决问题：真实高 RTT 环境的 P50/P95 仍需同一主机上与系统 `ssh`/Telnet 客户端对比；`TCP_NODELAY` 的收益取决于链路和远端实现，不能消除远端回显 RTT。

## 2026-09-29 Windows/Linux 无边框菜单顶栏

- 时间：2026-09-29 17:42 +0800
- 检索问题：锁定的 Slint 1.18.1 能否让 Windows/Linux 以应用菜单替代可见原生标题栏，同时保留快捷键、拖动和缩放？
- 检索原因：用户要求菜单直接占据窗口顶部，去掉单独的标题行，并保持现有多窗口交互。
- 来源列表：[Slint Window 属性与隐藏 MenuBar](https://docs.slint.dev/latest/docs/slint/reference/window/window/)；[Slint WindowMoveArea](https://docs.slint.dev/latest/docs/slint/reference/window/windowmovearea/)；[Slint ContextMenuArea](https://docs.slint.dev/latest/docs/slint/reference/window/contextmenuarea/)；[winit 0.30 Window 接口](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html)；[Windows 自定义标题栏交互](https://learn.microsoft.com/en-us/windows/apps/design/basics/titlebar-design)；本仓库锁定的 `i-slint-compiler 1.18.1` 和 `vendor/i-slint-backend-winit` 源码。
- 关键结论：`no-frame` 与 winit 专用的 `resize-border-width` 可去掉原生框线并保留边缘缩放；`WindowMoveArea` 可让应用绘制的空白区域触发系统拖动；`ContextMenuArea.show()` 可由顶栏按钮主动展开菜单。不可见的 `MenuBar` 不占布局空间，仍保留快捷键；ContextMenuArea 菜单项本身不能声明 `shortcut`。
- 对实施计划的影响：macOS 继续保留屏幕菜单和 AppKit 标题栏。Windows/Linux 使用应用内菜单顶栏，现有 MenuBar 只保留快捷键，两个菜单表面共享根组件命令分发。新顶栏高度必须在终端几何和 SFTP 原生拖放坐标边界补偿。
- 未解决问题：Windows 11 最大化按钮悬停的 Snap Layout、Linux X11/Wayland 窗口管理器行为和真实菜单视觉需在原生平台由用户验收。

## 2026-09-19 终端显示、滚动与查询应答标准化

- 时间：2026-09-19 14:47 +0800
- 检索问题：终端是否应按光标可见性强制帧对齐，鼠标/尺寸/颜色查询应由 UI 猜测还是依协议请求，以及当前实现还缺少哪些影响互操作的显示和回报行为？
- 检索原因：用户要求逐项对照标准终端的显示、滚动、查询上报和对齐语义，判断剩余未实施部分并完成收口。
- 来源列表：xterm 控制序列参考的 [DECSET、窗口操作、OSC 颜色和 DECSCUSR](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)；Contour 的 [synchronized output 扩展说明](https://contour-terminal.org/vt-extensions/synchronized-output/)；锁定的 `alacritty_terminal 0.26.0` 本机 `Processor`、`Event`、`Colors` 和 `WindowSize` 实现。
- 关键结论：`CSI ?25l/h` 只描述光标可见性；呈现事务只能由 `CSI ?2026h/l` 和其超时兜底控制。终端只在应用发出颜色或窗口查询时回答，不会主动请求 UI 对齐。`CSI 14 t` 是文本区像素，`CSI 16 t` 是字符单元像素，二者必须使用最新的实测 cell 尺寸。动态 OSC 调色板既影响查询回复也影响已有和后续 cell 的可见颜色。
- AxSSH 落地：终端模型在 snapshot 边界解析动态颜色，保留 block/空心 block/underline/beam 光标和 SGR 下划线变体/指定颜色；模型为核心未暴露的 `CSI 16 t` 保留分片安全的窄解析器。协议响应、延后布局查询和 renderer 都保持有界，且 UI 不接触 transport 或终端颜色表。标准 xterm 鼠标路由为默认策略，本地选区优先为显式可选模式。
- 安全与未支持项：`OSC 8` 超链接已实现为有界、仅显式 HTTP(S) 打开；`OSC 52` 默认关闭，显式开启后允许有界的远端写入本机默认剪贴板，远端读取必须逐次经过用户确认且只读取默认 clipboard，selection clipboard 仍关闭，不能因远端输出自动取得系统剪贴板读取能力。图形协议和额外设备属性属于后续扩展，不伪造响应。
- 对实施计划的影响：TERMSTD1--3 覆盖协议、渲染和文档边界，完成后维持现有 SSH 信任、凭据和有界 worker 设计，不为未支持扩展增加猜测性响应。
- 未解决问题：真实 TUI、平台字体、光标/下划线视觉和 PTY 像素行为仍需在目标平台手动验收。
- 验证边界：离线单元/状态/Slint 编译验证协议数据流与有界性；真实 TUI、光标与下划线视觉、平台 PTY 像素行为仍由目标平台用户验收。

## 2026-09-15 全应用键盘事件与终端输入协议

- 时间：2026-09-16 08:57 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `7ee3722159e9`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：终端输入、快捷键录制、普通文本/IME、物理数字小键盘和日志是否应共享同一个应用级键盘事件；AxSSH 应如何参考 AxShell 以及其它终端程序的输入分层？
- 检索原因：原实现的 Slint callback 仍拆成多个 `bool` 与原始文本，`log_keyboard_event` 会重新构造终端键，`NormalizedKeyboardInput.key` 也直接使用终端专用 `TerminalKey`，导致物理键身份、逻辑键语义和终端编码边界混在一起。
- 来源列表：W3C UI Events 的 `KeyboardEvent` 模型（`key`、`code`、`location`、`repeat`、`isComposing`）；锁定 `winit 0.30.13` 的 `KeyEvent`（`logical_key`、`physical_key`、`text`、`location`、`repeat`）和 `WindowEvent::KeyboardInput.is_synthetic`；本仓库锁定的 Slint 1.17.1 struct type mapping；本地 `third_package/axshell` 的 `KeyDownEvent.keystroke`、terminal action、key encoding 和 backend input 分层；kitty keyboard protocol 的 progressive CSI-u 事件；xterm.js 的 `onKey` 事件与 `onData` 终端字节边界；Alacritty/WezTerm 的按键绑定到终端输入编码路径。
- 关键结论：应用层应保留通用逻辑键/文本、物理 `code`/`location`、修饰键快照、composing/repeat/synthetic 元数据；快捷键、日志、终端路由和录制器都消费同一个事件对象。终端 emulator 的最后一步才把通用键映射成控制字节、CSI/SS3、application-cursor 或 application-keypad 序列；application-keypad 不能反过来污染应用层键值。
- AxShell 对照：AxShell 的 `KeyDownEvent.keystroke` 是应用内统一入口，workspace keybinding、密码提示、字符直发和 `encode_key` 都消费同一个事件；AxSSH 采用同样的边界思想，但额外保留 Winit physical code/location 以支持 NumLock 与 DEC application-keypad，不引入参考工程代码或依赖。
- 其它终端对照：成熟终端通常把“平台键事件”与“送往 PTY 的字节流”分层；配置快捷键在前，未被消费的键进入终端编码器。普通模式依赖文本/逻辑键，特殊键依赖规范化名称，application modes 决定导航和小键盘的最终序列；Kitty 的扩展键盘协议属于终端协议输出能力，不应成为 UI callback 的参数形状。
- AxSSH 落地：新增 `ui/components/keyboard-input.slint` 的 `KeyboardEvent`、终端上下文 DTO 和日志 DTO；`src/app.rs` 只做一次 UI DTO -> `NormalizedKeyboardInput` 转换；`NormalizedKeyboardInput.key` 改为 `ApplicationKeyboardKey`；只有 `src/app/terminal_bridge.rs` 在调用 `src/terminal/input.rs` 前转换为 `TerminalKey`。物理小键盘通过独立的 `physical_keycode`/`location` 保留，并在所有桌面平台由活动终端的 application-keypad 模式决定是否发送 SS3。
- 对实施计划的影响：将输入协议标准化拆分为应用层规范化事件和终端层字节编码两步，Kitty CSI-u 继续保持默认关闭，并把目标平台 physical key/location 实机验证列为后续验收。
- 未解决问题：Winit/Slint 在各目标平台实际报告的 `physical_keycode`、`location`、IME dead-key 和合成事件细节仍需 Windows/macOS/Linux 实机验证；Kitty CSI-u 等扩展协议暂不默认启用，避免改变现有远端 TUI 兼容性。

## 2026-09-14 macOS SFTP 原生 file-promise 拖放

- 时间：2026-09-14 14:10 +0800
- 检索问题：如何让尚未落地到本机的远端 SFTP 普通文件作为 macOS 原生拖放目标交给 Finder，同时把同一次拖动返回 AxSSH 时安全下载到开始时的 Local files 目录？
- 检索原因：Slint 的进程内 `DataTransfer` 文本 payload 不能成为 Finder 可接收的文件；将内容提前写到公开临时目录会扩大泄露与清理边界。
- 来源列表：Apple `NSFilePromiseProviderDelegate` 的 [`filePromiseProvider:writePromiseToURL:completionHandler:`](https://developer.apple.com/documentation/appkit/nsfilepromiseproviderdelegate/filepromiseprovider%28_%3Awritepromiseto%3Acompletionhandler%3A%29) 文档；锁定的 `objc2-app-kit 0.3.2` `NSFilePromiseProvider`、`NSDraggingSource`、`NSDraggingDestination` 绑定；本仓库 `src/sftp/transfer/{local,}.rs` 的 `LocalDownloadTarget` 和下载 writer。
- 关键结论：AppKit 在目标接受拖放后才由 delegate 获得承诺文件的最终 URL，delegate 应异步完成写入并调用 completion；可指定 delegate operation queue。实现将该队列限定为 AppKit 主队列，使原生对象和 registry 不跨线程；它只快速排入 owned SFTP 请求，网络和文件写入仍由 worker 完成。原生 source 为 copy-only，发起窗口的 destination 只接受同一 source，并使用开始时捕获的 local target。
- 安全与所有权：不产生公开预下载副本；最终路径仍进入既有 `SftpDownloadRequest`/`LocalDownloadTarget`，继续执行目录重验、拒绝符号链接和既有目标、`.part` fsync 与原子无覆盖发布。Slint 只发出路径 intent；AppKit bridge 不接触 russh handle，SFTP worker 不接触 AppKit/Slint 对象。目录、符号链接和被过滤条目不启用 file promise。
- 对实施计划的影响：SFTPDND1 采用单文件 `NSFilePromiseProvider` 与 copy-only source；SFTPDND2 在 worker 排队前将传输 ID 映射到 native drag ID，以回送异步 completion，且将 NSURL 转为绝对 final path 后复用现有安全 writer。
- 未解决问题：Finder 目标、跨应用取消、返回源窗口的命中区域和原生错误显示只能在目标 macOS GUI 中验收；本地测试不代替这些行为。
- 验证边界：离线编译、Clippy 和 Rust 回归可验证类型、队列和本地目标构造；Finder 目标、跨应用取消和将同一拖动返回当前 AxSSH 窗口需要在目标 macOS 上由用户手动验收。

## 2026-08-26 russh 客户端稳定性与主机密钥回调升级

- 时间：2026-08-26 19:00 +0800
- 检索问题：当前锁定的 `russh 0.62.2` 是否仍包含客户端 Curve25519 崩溃/拒绝服务风险；升级到哪个修复版本会改变 AxSSH 的 host-key trust API 或安全边界？
- 检索原因：安全评估发现 `russh` 0.62.2 低于两个 Curve25519 修复版本；随后 0.63.1 又修复客户端 channel-ID 校验和非默认 MAC-none/block-cipher panic，需要在不放宽信任的前提下落地。
- 来源列表：RustSec advisories <https://github.com/advisories/GHSA-g9hv-x236-4qp3>、<https://github.com/Eugeny/russh/security/advisories/GHSA-5xvq-cp9x-6p6r>、<https://github.com/Eugeny/russh/security/advisories/GHSA-47hw-gvq5-r2gm>、<https://github.com/Eugeny/russh/security/advisories/GHSA-p8qx-h547-fjw9>；russh release list <https://github.com/Eugeny/russh/releases>；本机 `russh 0.63.1` `client::Handler`、`PublicKeyOrCertificate` 和 AxSSH `src/ssh.rs`。
- 关键结论：0.62.2 受影响于错误长度/全零 Curve25519 参数导致的客户端 pre-auth DoS/panic，0.62.4 起修复；0.63.1 还修复了客户端 Handler channel-ID 校验问题和非默认 MAC-none/block cipher panic。0.63.1 的 `check_server_key` 参数变为 `PublicKeyOrCertificate`；AxSSH 只匹配 `PublicKey { key, .. }`，证书直接拒绝，避免调用 `public_key()` 将证书隐式降级为普通公钥。
- 对实施计划的影响：`Cargo.toml`/`Cargo.lock` 锁定 0.63.1；profile fingerprint、OpenSSH known_hosts、revoked/changed 决策和认证顺序保持不变。CI 增加严格 Clippy、MSRV 1.92 locked check 与 RustSec audit；Release 的跨平台 build 依赖 Linux 预检和 audit。
- 未解决问题：AxSSH 尚未实现证书颁发机构信任，因此证书服务端仍不可用；`rustsec/audit-check` 需在 GitHub-hosted runner 访问 advisory 数据库，目标平台真实 SSH/agent/SFTP 互操作仍需手工验收。

## 2026-08-25 macOS Software damage-aware tile present

- 时间：2026-08-25 21:35 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `001e9c1e3a5e`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：如何在 macOS Software renderer 中缩小 damage 提交范围，同时保持 CPU framebuffer 复用和 Core Animation 异步读取安全？
- 检索原因：用户 sample 显示完整 `CGImage` clone、CoreGraphics image-data lock 和 vImage color conversion 是 Software 路径主要热点，需要评估 tile 化提交是否能降低成本。
- 来源列表：用户提供的 macOS sample、锁定的 `softbuffer`/winit renderer 实现和本地实验结果。
- 关键结论：持久 CPU framebuffer 配合 256x128 child-layer tiles 可只复制受 damage 影响的区域，旧 tile image 继续由对应 layer 持有，避免把下一帧写入仍被 Core Animation 读取的图像。
- 对实施计划的影响：保留 application 层 `TerminalRenderLine`/`TermDamage` 边界，tile model 只存在 renderer 适配层，并将首帧、resize、scale、invalidate 和恢复都视为完整提交。
- 未解决问题：目标 macOS 仍需同一软件负载复测 CPU/footprint，并人工确认首帧、resize、Retina、隐藏/恢复、滚动、光标和选区。

- 实施原因：用户 sample 显示单 layer 完整 `CGImage` clone、CoreGraphics image-data lock 和 vImage color conversion 是 Software 路径主要热点；需要在保持 CPU framebuffer 可复用和 Core Animation 异步读取安全的前提下缩小提交范围。
- 实施结论：macOS `softbuffer` 仍持有一个持久 CPU framebuffer，但 presentation surface 固定划分为 256×128 物理像素 child layers。winit 转发的每个物理 damage rectangle 映射到相交 tile；每个更新 tile 从 framebuffer 的对应行复制到独立拥有的 `CGImage`，未变化 tile 保留旧图像。
- 安全边界：不把下一帧写入同一 `CGImage` provider；旧 tile image 继续由对应 layer 持有，直到 Core Animation 替换/回收。首帧、resize、scale 变化、surface invalidate 和恢复都使 age 归零并完整提交所有 tile。应用层仍只有 `TerminalRenderLine`/`TermDamage`，没有 tile model 或配置。
- 验证与遗留风险：根 workspace 的 `cargo fmt --all -- --check`、locked/offline check、严格 Clippy、完整测试（209 库、200 应用）和翻译检查通过；vendor 独立 manifest 不能运行 dev-dependency 测试。目标 macOS 仍需用同一软件负载复测 CPU/footprint，并人工确认首帧、resize、Retina、隐藏/恢复、滚动、光标和选区。

## 2026-08-24 macOS Software 持久 framebuffer 与单 layer 提交

- 时间：2026-08-24 14:30 +0800
- 检索问题：撤销 CoreAnimation child-layer slicing 后，macOS Software backend 应保留哪些 buffer 生命周期和 damage 接口行为？
- 检索原因：用户反馈切片路径造成终端、Tab、Settings 坐标错位和空白区域，需要把最终 surface 提交恢复到单 layer，同时保留持久 framebuffer 的正确性前提。
- 来源列表：本地 `vendor/softbuffer/src/backends/cg.rs`、`vendor/i-slint-backend-winit/renderer/sw.rs`、锁定 `softbuffer 0.4.8` 与 Slint 1.17.1 源码，以及用户目标 macOS 验收反馈。
- 实施结论：为修复 Software renderer 的 buffer 生命周期，同时避免坐标错位，macOS `softbuffer` backend 持有持久 CPU framebuffer；有效帧报告 `age() == 1`，首帧、resize、Retina scale 变化、surface invalidate 或窗口恢复后重新建立有效帧状态。不创建 CoreAnimation child-layer tile 网格。
- 提交方式：CoreAnimation backend 每次从持久 framebuffer 创建独立拥有的完整 `CGImage`，设置到唯一的完整 `CALayer.contents`；`present_with_damage` 忽略 damage 参数并走同一完整提交路径。这样不会把 dirty rectangle 误解释成 layer slicing，也保留了已验证的上游坐标和 Retina 几何语义。
- 失效链路：softbuffer 增加跨平台 no-op `Surface::invalidate()`；winit `occluded` 同步使 surface age 失效。若 age 为 0 且本帧 region 为空，winit 仍调用完整 present，保证首帧和窗口恢复后的空白区域不会漏提交。
- 测试：保留 buffer age、resize、失效传播和完整 present 的 focused 覆盖；不再维护 tile 去重、tile 图像或切片坐标测试。vendor 单独 manifest 的测试若缺少离线 dev-dependency 仍不能启动时，以根 workspace 的 locked/offline 生产检查为准并记录原因。
- 兼容性边界：macOS 默认仍优先 Skia/Metal；本 backend 只服务明确选择 Software 的路径。应用层继续使用单层 `TerminalRenderLine` model、`TermDamage` 和 Slint 内部 dirty region，不重新引入应用 tile/partition；winit 的多矩形 forwarding 只保留为跨平台提交接口能力。
- 关键结论：macOS 不再创建 child layer，也不按 dirty rectangle 切片；`age() == 1` 只建立在持久 framebuffer 已由 Slint 绘制完成的前提上，`present_with_damage` 在该 backend 仍是完整 present。
- 对实施计划的影响：BACKEND3 改为持久 framebuffer + 单 CoreAnimation layer 完整提交；应用层保持单层 `TerminalRenderLine`，不恢复 tile/partition；winit 多矩形 forwarding 作为独立跨平台接口保留，但不宣称 macOS 局部提交。
- 未解决问题：Software 仍可能承担完整 framebuffer 的 CPU 拷贝和 `CGImage` 创建成本；需要目标 macOS 在持续输出、resize、Retina、隐藏/恢复、滚动和光标动画下继续做视觉与 CPU A/B 验收。

## 2026-08-23 绕过 Slint 1.17.1 dirty-present 限制

- 时间：2026-08-23 19:20 +0800
- 检索问题：终端已有 dirty row/tile model 更新后，如何绕过 Slint/winit/softbuffer 的限制，把脏区真正提交到窗口 framebuffer。
- 来源列表：本机锁定的 Slint 1.17.1 `i-slint-renderer-software` partial renderer、`i-slint-backend-winit` software renderer、`i-slint-renderer-skia` software surface、`softbuffer` 0.4.8 CoreGraphics backend；上游 PR [#12758](https://github.com/slint-ui/slint/pull/12758) 及其修复 commit `33033ceb103483d4a030a97417a1d371db5809b8`；Softbuffer API 文档和本仓库 macOS sample。
- 关键结论：Slint partial renderer 已经计算多个 dirty rectangles，但锁定的 winit software 代码只提交 `bounding_box_*`；#12758 已在 2026-08-03 合并却晚于 v1.17.1，因此本地 patch 将 `PhysicalRegion::iter()` 逐项转换为 `softbuffer::Rect`。macOS softbuffer 0.4.8 的 `age()` 固定为 0，`present_with_damage` 等价于 `present()`，每帧把完整 `CGImage` 设置到一个 CALayer；仅修 winit 不能改变该行为。
- 复核结论：上游 `softbuffer 0.4.8` 在 macOS 上每帧分配新 buffer、返回 `age() == 0`，并把完整 buffer 作为一张 `CGImage` 设置到单个 `CALayer`；`present_with_damage` 明确等价于 `present()`。Slint 官方 software backend 也把多块 dirty region 合并为 bounding box 后提交。此前新增的 512x64 child layer 网格不是上游契约，可能把旧像素、坐标翻转和 Retina layer 几何问题引入显示链，因此已撤回；当前 macOS patch 仅保留持久 framebuffer、`age() == 1`、失效传播和单 layer 完整 present。保留 winit 的 `PhysicalRegion::iter()` forwarding，因为这是 Slint 后续独立修复，且只影响真正支持 damage 的平台。GPU/Metal 路径仍由 Skia partial renderer 裁剪绘制，但 CAMetalLayer drawable 仍正常 present，不假称为 partial present。
- 风险与边界：本地 patch 只触及 winit 的 damage forwarding；macOS surface 保持锁定上游实现，不触及 AxSSH 的 Slint UI、终端 parser、worker、transport、SSH trust 或凭据。升级 Slint/softbuffer 时必须重新对照上游实现和锁文件。
- 检索原因：该 backend 方案需要确认锁定版本的 dirty-region、buffer age 和 CoreAnimation layer 行为，避免把应用层 tile 更新误认为最终 surface 局部提交。
- 对实施计划的影响：保留本地 winit/softbuffer patch，并将目标平台 Software renderer 的 DPI、resize、闪烁、残影和方向复验列为未完成验收项。
- 未解决问题：目标 macOS 上仍需用户重启当前候选，确认上游兼容的 Software renderer 完整 present 已消除 Settings、Tab、空白区域和终端旧帧错位；GPU/Skia 与 Software 的同负载 A/B 仍待确认。

## 2026-08-23 Fontique 路径字体源与内存占用

- 时间：2026-08-23 11:54 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `7383ae6d226d`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：Maple/Iosevka/Monaspace 是否需要把完整 TTF 读入 `Vec<u8>`，以及改用路径源后能否降低应用侧常驻内存。
- 检索原因：用户提供的 SoftwareRenderer sample 中，Maple Regular/Bold 两个 anonymous malloc 合计约 39.3 MiB，与资源文件大小相符；当前 `src/app/font_bridge.rs` 先 `fs::read` 再通过 Fontique `Blob` 注册。
- 来源列表：锁定 Fontique 0.10.0 的 `Collection::load_fonts_from_paths`、`SourceKind::Path`、`SourceCache`、`font::FontInfo` 实现；Slint 1.17.1 `fontique_010::shared_collection` 文档；用户提供的 2026-08-23 10:04 sample 及 `assets/fonts/` 文件大小。
- 关键结论：Fontique 路径扫描阶段使用 mmap 读取字体元数据，注册结果只保留路径源；字体实际数据在查询时由 `SourceCache` 按路径加载并以共享 `Blob` 复用。把外部 TTF 改为路径列表可以移除 `FontResources` worker 返回的完整 `Vec<u8>` 和其 `Arc<Blob>` 长期持有。JetBrains Mono 仍是 Rust `include_bytes!` 的嵌入式 UI 字体，继续使用 memory source，避免改变启动可靠性。
- 实施边界：只校验路径存在、常规文件和 0 < size <= 24 MiB；只传入 manifest 中声明的字体文件，不扫描整个目录。Maple 注册后通过 `family_id` 设置唯一 Hani fallback；不添加系统 CJK fallback、不做动态注销、不调整字体字重或 renderer。
- 预期收益与风险：Maple 当前约 39.3 MiB 的完整文件副本不再由应用加载任务持有，渲染期间仍可能出现 mmap/字体解析/glyph cache，且 Fontique/Slint shared collection 没有本轮可靠的运行时 family 注销契约；需同条件 macOS sample 验证 `MALLOC_LARGE`、anonymous malloc、footprint 和 `vmmap` 变化，不能仅凭单次 RSS 下结论。
- 对实施计划的影响：MEM6 采用路径 source 作为外部字体的唯一注册方式，保留 JetBrains 嵌入 source；不扩大到系统 CJK fallback、动态字体注销或 renderer 分支。
- 未解决问题：真实 macOS 运行中 Fontique source cache、glyph cache、mmap 和 allocator 的峰值/驻留比例仍需同 renderer、窗口和字体负载复测；软件 renderer 的 framebuffer 仍是独立内存热点。
- 外部链接：<https://docs.rs/fontique/0.10.0/fontique/struct.Collection.html>、<https://docs.rs/fontique/0.10.0/fontique/enum.SourceKind.html>、<https://docs.rs/slint/1.17.1/slint/fontique_010/fn.shared_collection.html>。

## 2026-08-22 macOS Software renderer 对照复核

- 时间：2026-08-22 22:38 +0800
- 检索问题：新的 macOS sample 是否确实使用 SoftwareRenderer，以及它与上一份 GPU/Skia/Metal sample 对内存、线程和刷新成本有什么可比结论。
- 检索原因：用户明确指出新 sample 是 soft renderer，要求继续核对；需要把 renderer 路径差异与应用自有生命周期机制分开。
- 来源列表：用户提供的 2026-08-22 22:38 macOS `/usr/bin/sample` 输出；同日 22:24 GPU sample；两份 sample 的 Mach-O UUID、线程栈和 Slint 1.17.1 backend 符号。
- 关键结论：PID 90375 的 UUID `8178A1BD-6EA8-39C3-94A9-0A12E9AE24AC` 与 GPU sample 相同。22:38 sample 的主线程 2,033 个样本中约 1,320 个 DisplayLink、1,185 个 `WinitSoftwareRenderer`、1,172 个 `draw_contents`、966 个 software `render_buffer_impl` buffer 遍历，确认 SoftwareRenderer 仍走 CPU/softbuffer 整帧热点；约 687 个样本在 CoreFoundation wait。4 个 `axssh-tokio` 线程仍在，且 sample 中同时出现 SSH session/monitor 和 UI refresh 调度。footprint/peak 为 120.4/175.1 MiB，低于 22:24 GPU sample 的 229.4/267.2 MiB，但两次启动时长、窗口/pane、输出量和运行期缓存没有完全固定，不能把差值当作严格 renderer 内存基准或泄漏证据。
- 对实施计划的影响：确认 Software/GPU 的 renderer 区分只影响呈现资源和 CPU/GPU surface 成本，不改变 MEM1-MEM3 的线程、任务、缓存和 drop 生命周期机制。PERF14 仍需同一 release、同一窗口/pane/负载和相同 renderer 的重复采样；Software 侧应单独记录 DisplayLink、`render_buffer_impl`、`vmmap -summary` 与 footprint。
- 未解决问题：当前两份 sample 不是严格同条件 A/B，无法量化 GPU surface 的长期缓存成本、软件 framebuffer 复用和应用缓存释放；后续仅在用户主动要求时复查。

## 2026-08-22 macOS GPU renderer 下的内存与线程生命周期复核

- 时间：2026-08-22 22:24 +0800
- 检索问题：用户提供的 macOS sample 是否证明内存/线程生命周期机制没有生效；这些机制是否应按 Software 或 GPU renderer 分别实现。
- 检索原因：用户要求只在主动提出时复查记录；本次 sample 的 footprint 高于之前 Software sample，需要防止把 renderer 的平台资源误判为应用生命周期失效或泄漏。
- 来源列表：用户提供的 2026-08-22 22:24 macOS `/usr/bin/sample` 输出；当前 `target/debug/ax_ssh` 的 Mach-O UUID；`src/app.rs` 的有界 Tokio runtime 配置；Slint 1.17.1 锁定 GPU/Skia backend 栈。
- 关键结论：PID 89392 的 UUID 为 `8178A1BD-6EA8-39C3-94A9-0A12E9AE24AC`，与当前 debug 二进制一致。physical footprint/peak 为 229.4/267.2 MiB；主线程 2,254 个样本中约 1,952 个在 CoreFoundation 等待、272 个进入 DisplayLink、271 个进入 Skia `MetalSurface::render`、223 个进入 dirty-region `draw_contents`，确认当前为 GPU/Skia/Metal renderer。4 个 `axssh-tokio` 线程仍受 runtime 上限控制且主要等待。Tokio async/blocking 上限、blocking 空闲回收、SFTP 图标缓存清理、`Weak<AppState>`、session/PTY/SSH/SFTP worker shutdown 与 Rust/Slint 对象 drop 都跨 renderer 适用；按 renderer 区分只用于解释 Software framebuffer/softbuffer 与 GPU Skia surface、CAMetalLayer drawable、Metal command buffer、Fontique、CoreAnimation、allocator 等不同的缓存和呈现资源。应用 drop 不承诺这些平台缓存立即降低 RSS。
- 对实施计划的影响：MEM1-MEM3 维持完成，不为不同 renderer 重复实现生命周期逻辑。PERF14 的内存验证必须固定同一 release、renderer、窗口尺寸、pane 数和负载，至少三轮记录 footprint、`vmmap -summary`、线程数以及打开/关闭 Settings、Terminal、SFTP 前后差异；不以单次 footprint/peak 或跨 renderer 对照判断泄漏。
- 未解决问题：该 sample 是 debug 构建且没有同负载 release A/B，尚不能量化应用缓存、Skia/Metal 资源和 macOS allocator 各自的 footprint；后续仅在用户主动要求时按上述条件复查。

## 2026-08-22 Slint 脏区域/脏行刷新上游状态

- 时间：2026-08-22 17:57 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `c5eed6f7c12b`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：Slint 对单行 model 更新、partial rendering 和多矩形 dirty region 的处理是否仍有已知问题，相关修复是否已合并，以及当前锁定版本是否包含修复。
- 检索原因：AxSSH 依赖 Slint 1.17.1，终端输出已在应用层按脏 terminal 和稳定行 model 做增量更新；需要确认上游 renderer 是否仍会扩大脏区域，避免把应用层优化误判为 Slint 已支持按行提交。
- 来源列表：Issue/PR [#2143](https://github.com/slint-ui/slint/issues/2143)、PR [#4268](https://github.com/slint-ui/slint/pull/4268)、PR [#9467](https://github.com/slint-ui/slint/pull/9467)、PR [#9743](https://github.com/slint-ui/slint/pull/9743)、PR [#10725](https://github.com/slint-ui/slint/pull/10725)、PR [#11441](https://github.com/slint-ui/slint/pull/11441)、Issue [#12752](https://github.com/slint-ui/slint/issues/12752)、已合并 PR [#12758](https://github.com/slint-ui/slint/pull/12758)、仍开放 PR [#12656](https://github.com/slint-ui/slint/pull/12656)、仍开放 PR [#12806](https://github.com/slint-ui/slint/pull/12806)、Slint [v1.17.1](https://github.com/slint-ui/slint/releases/tag/v1.17.1)。
- 关键结论：#2143（`set_row_data` 单行更新导致整个布局变脏）已于 2024-02-06 关闭，维护者表示现状已不再复现并指向 partial-renderer 回归测试，但没有一个可单独追踪的修复 PR；#4268、#9467、#9743、#10725、#11441 分别改善 model 依赖追踪、几何/渲染 dirty 分离、可见性、不可见项几何和变换裁剪。更直接的近期 damage bug 是 #12752：多块脏矩形被错误地以 bounding box 提交；其修复 PR #12758 已于 2026-08-03 合并，merge commit 为 `9ea33fdd4c091da7bc670f725f8f5fbaa95c858f`，实际修复 commit 为 `33033ceb103483d4a030a97417a1d371db5809b8`，改为提交 `PhysicalRegion::iter()` 的实际矩形。该修复解决 stale gap，不等于 macOS software renderer 获得按行/按矩形的高效呈现。#12656（对齐 dirty region）和 #12806（model predicate 依赖 O(1)）截至检索时仍未合并。
- 对实施计划的影响：继续保留 AxSSH 自有的 dirty terminal UUID、稳定 nested `VecModel` identity、行 revision 和呈现节流；不能把 Slint #12758 当作 macOS software surface 的整帧成本修复。升级 Slint 前必须先确认 release/changelog 是否包含 #12758，再在目标 renderer 上复测实际 damage 行为。
- 未解决问题：#12758 合并时点晚于 v1.17.1（2026-07-07），当前锁定 v1.17.1 的 `internal/backends/winit/renderer/sw.rs` 仍使用 `bounding_box_size()`；需要在后续 Slint patch/nightly 发布后重新检查源码或锁定 commit，并在 macOS GPU/software 与 Linux Wayland 分别验证。下次复查可用 `curl` 查询 PR `merged_at`、release tag 和 `raw.githubusercontent.com/slint-ui/slint/<ref>/internal/backends/winit/renderer/sw.rs` 是否已改为 `region.iter()`。

## 2026-08-14 终端纵向扩容与 scrollback 语义

- 时间：2026-08-14 08:07 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `7461716660cc`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：普通 shell 终端在纵向放大、光标位于原底行且没有可恢复历史时，新增的空行应位于顶部还是底部？
- 检索原因：用户截图显示 AxSSH 将普通输出下推至窗口底部并在顶部留下大面积空白，需要判定这是否符合主流终端行为后再修改缓冲区层。
- 来源列表：Alacritty `Grid::grow_lines` <https://github.com/alacritty/alacritty/blob/master/alacritty_terminal/src/grid/resize.rs>；xterm.js `Buffer.resize` <https://github.com/xtermjs/xterm.js/blob/master/src/common/buffer/Buffer.ts>；WezTerm `Screen::resize` <https://github.com/wezterm/wezterm/blob/main/term/src/screen.rs>；kitty `screen_resize` <https://github.com/kovidgoyal/kitty/blob/master/kitty/screen.c>。
- 关键结论：高度增长可从 scrollback 恢复真实历史行，届时提示符可相对下移；历史不足时，各实现都在底部补空行并保留现有可见输出的顶部位置。Alacritty 的注释明确区分这两种情况。将已有内容下移来制造顶部空行不是普通 shell 的 resize 语义。
- 对实施计划的影响：删除 AxSSH 在 `Term::resize` 后的 `scroll_down` 与强制 cursor-to-bottom 补偿，直接交给锁定的 `alacritty_terminal` 处理主/备用屏与 reflow；回归按“无历史顶部对齐”和“有历史恢复历史”分别断言。
- 未解决问题：目标 macOS 的连续窗口拖动、极小 pane 裁剪和 IME 坐标仍需用户视觉验收；它们属于 UI 几何，不能用缓冲区补偿掩盖。

## 2026-08-04 VS Code Terminal 最小对比度语义

- 时间：2026-08-04 11:52 +0800
- 检索问题：VS Code Terminal 所谓的亮度/对比度调节是否会重写所有 ANSI 颜色，AxSSH 应采用何种兼容语义？
- 检索原因：当前 AxSSH 的 Brightness 以 RGB 混合无条件改变前景和背景，用户观察到颜色整体漂移且效果不佳，需要以官方行为作为替换依据。
- 来源列表：VS Code 官方 Terminal Appearance 文档 <https://code.visualstudio.com/docs/terminal/appearance#_minimum-contrast-ratio>；VS Code `terminalConfiguration.ts` 的 `minimumContrastRatio` 设置定义；xterm.js `Color.ts` 的 `ensureContrastRatio`、WCAG 相对亮度和前景修正实现。
- 关键结论：VS Code 没有同语义的亮度滑块，而是 `terminal.integrated.minimumContrastRatio`，默认 4.5、1 表示不修正、21 表示最高目标。它只在每个单元格的前景低于实际背景对比度时调整前景；dim 单元使用半目标，并保留背景与已经达标的颜色。修正朝黑/白方向搜索，可能轻微降低饱和度但不会把全部 ANSI 色无条件重映射。
- 对实施计划的影响：AxSSH 将 Brightness 替换为 1.0–21.0、0.5 步长的最小对比度设置，持久化使用 tenths 固定精度；渲染实现标准 WCAG 相对亮度、实际 cell background 和仅前景修正，schema v17 放弃旧亮度数值而迁移到 4.5 默认。
- 未解决问题：xterm.js 的 powerline glyph 特殊豁免尚未映射到 AxSSH 的 run DTO；目标平台仍需用户确认字体、dim、反色和彩色背景的实际观感。

## 2026-07-30 主题明暗与控件 palette 统一

- 时间：2026-07-30 21:12 +0800
- 检索问题：应用明暗模式、主题配色和标准控件 palette 应如何分层，并怎样避免自定义主题导致控件不可读或下拉颜色错配？
- 检索原因：用户要求参考 AxShell 和网络规范检查主题结构，并继续实施 AxSSH、Slint 标准控件和终端的统一解析。
- 来源列表：AxShell 固定提交的 `src/app/theme.rs` 与 `docs/features/appearance-settings.zh.md`；W3C WCAG 2.2 Contrast Minimum、Non-text Contrast 和 Use of Color；Microsoft Fluent 2 Color；Cargo.lock 锁定的 Slint 1.17.1 `widgets/{cupertino,fluent,material}/style-base.slint` 与 `styling.slint`。
- 关键结论：显示策略、Light/Dark 模式和 palette 是独立维度；标准控件必须与应用最终明暗状态一致。Slint `Palette.color-scheme` 可写，`ColorScheme.unknown` 会让内置 palette 使用后端系统状态；因此 System 模式应保留 `unknown`，手动模式再显式写 Light/Dark。正文和关键控件状态仍需分别满足 WCAG 4.5:1 与 3:1。
- 对实施计划的影响：本轮先建立单一 `resolved-dark` 并同步标准控件与终端；后续 schema 重构再把模式和 palette 拆开，并为自定义颜色增加成对 token 与对比度校验。
- 未解决问题：原生 `ContextMenuArea` 的具体色值仍由目标平台决定；自定义 Light/Dark 双 palette 和完整对比度门禁需要后续独立迁移。

## 2026-07-29 Rust 与 Slint 工程规范依据

- 时间：2026-07-29 09:34 +0800
- 检索问题：当前 Rust 文件模块布局和 Slint 1.17.1 的文件拆分、生成代码、UI 线程、弱引用、异步调度、Model 与可访问性规范是什么？
- 检索原因：根 `AGENTS.md` 和项目 skill 将长期指导后续实现，必须区分上游当前建议、项目锁定 API 和本仓库架构约束。
- 来源列表：Rust Book 的模块文件章节 <https://doc.rust-lang.org/book/ch07-05-separating-modules-into-different-files.html>；Cargo targets <https://doc.rust-lang.org/cargo/reference/cargo-targets.html>；Slint latest 文件、properties、callbacks、globals、models 与 accessibility 指南；Slint 1.17.1 本地 crate 的 `ComponentHandle`、`invoke_from_event_loop`、`spawn_local` 和 `slint_build::compile` API 文档。
- 关键结论：Rust 当前惯用布局是 `foo.rs` 配合 `foo/bar.rs`，`mod.rs` 是仍支持的旧布局；Slint 组件和 event loop 必须保持 UI 线程亲和，callback 应捕获弱组件引用，后台结果通过 owned `Send + 'static` 数据回到 event loop；Tokio I/O 不应直接交给 Slint local executor；`.slint` 应保持声明式并使用 Model/虚拟化视图承载重复数据。
- 对实施计划的影响：根指令固定不可违反的架构、安全和验证门禁；项目 skill 负责工作流，Rust/Slint 细则拆入按需读取的 references；执行时以 Cargo.lock 中 Slint 1.17.1 为 API 基线，依赖升级时重新核对 latest 指南和迁移说明。
- 未解决问题：Slint `latest` 会随上游更新；未来升级 Slint、renderer/backend 或 Rust MSRV 时必须重新验证本文结论，不能仅沿用当前版本规则。

## 2026-07-29 会话分组与系统凭据方案

- 时间：2026-07-29 10:23 +0800
- 检索问题：参考项目如何组织保存会话并跳过密码提示，当前 Rust 跨平台系统凭据 API 能否在项目 MSRV 下替代明文密码持久化？
- 检索原因：用户要求复现参考项目的分组和免重复输入密码行为，但 AxSSH 安全契约禁止在配置或日志中保存明文凭据。
- 来源列表：本仓库只读参考 `third_package/axshell/src/session.rs`、`third_package/axshell/src/app/actions/saved_sessions.rs`、`third_package/axshell/src/app/views/sidebar.rs` 和 `third_package/axshell/src/app/session_ui.rs`；crates.io 的 `keyring 4.1.5` 元数据；本机下载的 `keyring 4.1.5` `README.md` 与 `src/v1.rs`。
- 关键结论：参考项目以规范化 `group_name` 聚合并折叠会话，但免输密码来自序列化的明文 `password`；`keyring 4.1.5` 默认 API 可用同一 `Entry` 接口访问 macOS Keychain、Windows Credential Manager 和 Unix Secret Service，MSRV 为 `1.88.0`。
- 对实施计划的影响：沿用会话级组名和运行期展开状态，不复制参考源码；新增独立系统凭据模块，以 profile UUID 作为稳定 account，只在 JSON 保存非敏感的凭据启用标记，所有系统凭据调用通过 Tokio blocking 边界执行。
- 未解决问题：当前环境只能真实验证 macOS Keychain；Linux Secret Service 和 Windows Credential Manager 仍需对应平台运行验收，系统服务不可用时必须回退临时密码弹窗。

## 2026-07-29 Slint Apple 修饰键映射

- 时间：2026-07-29 16:31 +0800
- 检索问题：为什么 macOS 物理 Ctrl 在终端和 tmux 中被应用识别为 Cmd？
- 检索原因：终端编码器已支持 C0 控制字节，但实际 macOS `Ctrl+B/C` 仍表现为 Command 组合，需要确认事件进入应用前的映射。
- 来源列表：Cargo.lock 锁定的 `i-slint-backend-winit 1.17.1` 本机源码 `event_loop.rs` 键盘事件转换；`i-slint-core 1.17.1` 本机源码 `input.rs` 修饰键状态；本仓库 `ui/app.slint`、`ui/terminal-pane.slint` 与 `src/app.rs` 输入路径。
- 关键结论：Slint winit 后端在 Apple 平台为兼容 Qt，明确把物理 Command 映射为 Slint Control、把物理 Control 映射为 Slint Meta；直接使用 `event.modifiers.control/meta` 会反转终端 Ctrl 与 macOS Cmd 快捷键。
- 对实施计划的影响：在 `src/app.rs` 唯一应用边界恢复物理修饰键语义；顶层 Slint shortcut capture 使用 `apple-platform` 属性执行同样的物理 Ctrl 优先判断；终端编码模块保持与 Slint 解耦。
- 未解决问题：该映射属于锁定版本行为；升级 Slint/winit 时必须重新核对，真实物理键和系统 IME 仍需目标平台手工验收。

## 2026-07-29 macOS 窗口拖动区域

- 时间：2026-07-29 16:45 +0800
- 检索问题：macOS 自定义统一标题栏中哪些区域应允许移动窗口，如何避免 Tab、侧栏和终端背景触发窗口拖动？
- 检索原因：当前窗口在任意背景拖动，破坏 Tab、侧栏和终端的常规交互；用户要求对齐常见代码编辑器。
- 来源列表：Apple Developer Documentation 的 `NSWindow.isMovableByWindowBackground`；Cargo.lock 锁定的 `objc2-app-kit 0.3.2` 本机 `NSWindow` API；锁定 Slint 1.17.1 `Flickable`/scroll-event 本机实现；用户提供的两张代码编辑器布局参考图。
- 关键结论：`isMovableByWindowBackground=true` 明确定义为任意窗口背景均可拖动，不适合终端；AppKit `performWindowDragWithEvent` 应在命中的 mouse-down 期间接收原始事件。常规代码编辑器把窗口拖动限制在标题栏未被 Tab/按钮占用的空白，Tab 条溢出通过横向 viewport 滚动处理。
- 对实施计划的影响：关闭全背景拖动，只在 macOS 红绿灯旁和 Tab 后方空白注册 Slint pointer-down callback；Tab、关闭按钮、侧栏和终端不注册该 callback；用现有有界 Tab 模型驱动 Flickable 横向滚动，不新增框架。
- 未解决问题：系统辅助功能权限关闭，无法自动完成真实拖动手势；最终需结合窗口截图和目标平台手工拖动验收。

## 2026-07-30 会话侧栏的 Group 折叠层级

- 时间：2026-07-30 11:27 +0800
- 检索问题：数据密集型会话侧栏应如何保留 Group，同时让服务器条目保持可扫描的单行，并避免 `v / >` 形式的折叠符？
- 检索原因：用户要求恢复 Group 折叠、以组名而非文件夹图标区分分组，并保持服务器单行与隐私遮蔽。
- 来源列表：Apple Human Interface Guidelines 的 Sidebars <https://developer.apple.com/design/human-interface-guidelines/sidebars>；Material Design 的 Lists <https://m3.material.io/components/lists/overview>；Fluent 2 Tree <https://fluent2.microsoft.design/components/web/react/core/tree/usage>。
- 关键结论：Sidebar 适合提供顶层集合导航，垂直列表适合连续可扫描的条目；Tree 的父项承担层级展开/收起，叶子项不承担该动作。因此 Group 是唯一的可折叠 parent，服务器是单行连接 leaf。
- 对实施计划的影响：以组名的前两个字符生成 Group 文字徽标，采用 `⌄ / ⌃` 上下尖角而非 `v / >`，并使 Group 具备可聚焦、Enter/Space 等价于点击的操作；运行期 `BTreeSet` 仅保存已展开的规范化 Group 名称。
- 未解决问题：不同目标平台字体对 `⌄ / ⌃` 的视觉字重、基线和辨识度仍需用户在实际窗口中确认。

## 2026-07-30 vt100 宽字符缩窄越界

- 时间：2026-07-30 12:10 +0800
- 检索问题：`vt100 0.16.2` 在缩窄终端列数、宽字符续位格被截断时是否已有可安全升级的修复？
- 检索原因：本地 Shell 缩放后触发 `Row::clear_wide` 的越界 panic；共享终端模型也服务远程 SSH，不能只绕过本地 PTY。
- 来源列表：锁定的 `vt100 0.16.2` `src/grid.rs`、`src/row.rs` 和 `CHANGELOG.md`；crates.io sparse index 的 `vt100` 发布记录；上游 <https://github.com/doy/vt100-rust> 主分支 `src/row.rs`、发布记录和 commits API。
- 关键结论：`0.16.2` 是当前最新发布版本；其 `Grid::set_size` 直接以 `Row::resize` 截断 cells，可能保留最后一格的宽字符首格。后续 `clear_wide` 访问不存在的下一格而 panic。上游主分支仍包含该实现，故没有可安全升级版本。`Row::truncate` 已包含预期修复：缩窄后清除新的行尾宽字符首格。
- 对实施计划的影响：保持 `vt100 0.16.2` API 与依赖版本，使用保留 MIT 许可的 `vendor/vt100` 受控 patch，只在列数缩窄时改为 `Row::truncate`；新增普通与备用屏幕回归，不以重建 parser、丢弃 scrollback 或 `catch_unwind` 规避问题。
- 未解决问题：需要在 macOS 实机对本地 Shell 以及真实 SSH 会话反复缩放验收；上游发布修复后应删除本地 patch。

## 2026-07-30 终端缩放的渲染状态顺序

- 时间：2026-07-30 12:48 +0800
- 检索问题：主流终端在窗口缩放和异步 PTY 输出交错时，如何确保终端不会在变宽后重新显示旧列数的渲染结果？
- 检索原因：用户提供的截图显示窗口内容区已变宽，但 `ls -l` 仍按约 40 列排版，说明 UI event loop 中较晚执行的旧输出 snapshot 覆盖了已经 resize 的模型。
- 来源列表：xterm.js `BufferService` <https://github.com/xtermjs/xterm.js/blob/master/src/common/services/BufferService.ts>；xterm.js `RenderService` <https://github.com/xtermjs/xterm.js/blob/master/src/browser/services/RenderService.ts>；WezTerm `termwindow/resize.rs` <https://github.com/wez/wezterm/blob/main/wezterm-gui/src/termwindow/resize.rs>。
- 关键结论：xterm.js 在 `BufferService.resize` 内先同步更新 buffer 的 `cols`/`rows`，随后才发送 resize 通知；其 renderer 在排队渲染前后均核对当前 viewport 尺寸。WezTerm 在同一窗口 resize 路径中计算 canonical `TerminalSize`、写入 window state、对所有 tab 执行 resize，随后使相关渲染失效。两者都不把过期的已序列化渲染快照作为之后事件的权威状态。
- 对实施计划的影响：AxSSH 的 Local PTY 与 SSH worker 事件只请求活动终端 UI 刷新；`slint::invoke_from_event_loop` 实际执行时才从 `AppState` 复制当前活动 snapshot。这样先排队的旧 Output 无法在 resize 后覆盖新网格，且保持 worker 不直接接触 Slint。
- 未解决问题：仍需在目标 macOS 上对高频 PTY 输出、连续窗口拖动和真实 SSH 输出组合进行人工验收；若快照复制成为性能热点，再按测量结果增加有界刷新合并，而不改变状态所有权。

## 2026-07-30 Slint 扁平右键与下拉动作菜单

- 时间：2026-07-30 20:22 +0800
- 检索问题：Slint 1.17.1 能否用一个扁平动作组件同时支持右键菜单和按钮触发的下拉菜单，并由 model 动态生成菜单项？
- 检索原因：用户要求把当前重复的 Group/服务器右键菜单抽成扁平组件，并同时覆盖下拉菜单触发方式。
- 来源列表：Slint 1.17.1 `ContextMenuArea` 官方文档 <https://docs.slint.dev/1.17.1/docs/slint/reference/window/contextmenuarea/>；Slint latest 组件组合文档 <https://docs.slint.dev/latest/docs/slint/guide/language/coding/file/>；本机锁定 `i-slint-compiler 1.17.1` 的 `builtins.slint`、`passes/lower_menus.rs` 和 `tests/syntax/elements/menu-shortcuts.slint`。
- 关键结论：`ContextMenuArea` 自动处理右键/Menu 键/长按，并允许通过 `show(Point)` 主动显示同一原生菜单；每个 area 必须有且仅有一个非条件/非重复的根 `Menu`，但根菜单内部支持 `if` 和 `for` 动态生成 `MenuItem`。Slint 组件适合通过组合复用；当前项目实测继承 `ContextMenuArea` 会触发 1.17.1 inlining panic，因此必须组合而非继承。
- 对实施计划的影响：新增普通 Rectangle 组件持有 `[ActionMenuItem]` 和内部 `ContextMenuArea`，暴露 action ID callback 与 `show-at(Point)`；会话导航只负责把 Group/服务器/空白区域语义映射为扁平 action 列表和既有 callback。
- 未解决问题：原生菜单的屏幕边缘定位和 macOS/Windows/Linux 平台外观需目标平台验收；可搜索或富内容下拉不在本轮范围内。

## 2026-07-31 Telnet 与 Serial transport 依赖

- 时间：2026-07-31 21:12 +0800
- 检索问题：哪些 Rust crate 能在当前 Tokio/三平台边界内提供异步串口和非裸 TCP 的 Telnet 协议解析？
- 检索原因：新增依赖会改变 Cargo.lock；仓库要求在修改 Tokio 或 transport 依赖前核对上游元数据、MSRV 和协议能力。
- 来源列表：crates.io `tokio-serial 5.5.0` 元数据与下载源码 <https://crates.io/crates/tokio-serial/5.5.0>；crates.io `nectar 0.4.0` 元数据、README 与下载源码 <https://crates.io/crates/nectar/0.4.0>；两者的 Cargo manifest 和公开 API。
- 关键结论：`tokio-serial 5.5.0` 默认 feature 不启用 Linux `libudev`，公开 `available_ports`、USB 元数据、异步 `SerialStream` 与标准串口参数，package metadata 记录 MSRV 1.71。`nectar 0.4.0` 是 Rust 2021 的 Tokio 0.7 codec，解析 DO/DONT/WILL/WONT、NAWS 和未知 subnegotiation，并对出站 IAC 转义；它只声明 partial RFC 854 且未声明 MSRV，因此应用只启用最小协商并以项目 MSRV/loopback tests 约束行为。
- 对实施计划的影响：锁定 `tokio-serial 5.5.0` 和 `nectar 0.4.0`，直接声明 `tokio-util`/`futures-util` codec 边界；Serial 枚举不启用 `libudev`，Telnet worker 使用 character mode 保留入站字节并只接受应用生成的有效 UTF-8 输入。
- 未解决问题：`nectar` 没有稳定 `rust-version` 声明；真实 legacy Telnet server 的非标准协商和各平台串口权限仍需目标环境验证。

## 2026-07-31 Telnet 流解析器复审

- 时间：2026-07-31 22:16 +0800
- 检索问题：`nectar 0.4.0` 暴露真实流边界后，现有 Rust Telnet parser 中哪一个能满足 TCP 分片、转义 IAC、选项协商、NAWS、MSRV、许可证和有界内存要求？
- 检索原因：`nectar` 字符模式除 LF 不消费外，还会在转义 IAC、两字节命令和不完整 subnegotiation 上丢字节、停滞或越界；继续用窄补丁不能形成可靠的 RFC 854 transport。
- 来源列表：crates.io 与下载源码：`libmudtelnet-rs 2.0.10` <https://crates.io/crates/libmudtelnet-rs/2.0.10>、`libmudtelnet 2.0.2`、`libtelnet-rs 2.0.0`、`telnet-codec 0.1.0`、`telnet 0.2.5`、`mini-telnet 0.1.8`、`safe-telnet-parser 0.1.0`、`rfc2217-rs 0.1.0`；对应 manifest、parser、事件、协商表与测试源码。
- 关键结论：`libmudtelnet-rs 2.0.10` 声明 Rust 1.66、MIT，继承 Blightmud/libtelnet 系列生产历史，提供 typed events、选项状态、自动接受/拒绝、IAC escaping 与 subnegotiation 编码；但当前 `receive` 不能直接接收跨调用的不完整 IAC/协商帧，且 `IAC IAC` 后跟数据时与文档不一致。其它候选分别存在不完整帧、无界缓冲、subnegotiation panic/编码错误、同步 I/O 或许可证问题，不能直接替代。
- 对实施计划的影响：用 `libmudtelnet-rs` 负责完整帧的 RFC 854 事件、协商状态和编码；AxSSH 在 socket 与 parser 之间维护最大 64 KiB 的有界分帧适配，只把完整 IAC 命令/协商/subnegotiation 交给 parser，并将转义 `IAC IAC` 明确还原为终端数据。删除旧 codec 专用直接依赖，新增逐字节分片、CRLF、IAC、NOP、未知选项和 NAWS 转义回归。
- 未解决问题：真实 legacy Telnet server 的非标准命令仍需目标网络验收；若上游修复跨调用分片与 `IAC IAC`，可删除本地分帧适配并保留同一回归集。

## 2026-08-01 SFTP 参考行为、协议库与共享 SSH 生命周期

- 时间：2026-08-01 00:25 +0800
- 检索问题：AxSSH 第一阶段 SFTP 应采用什么用户范围和 worker ownership；`russh 0.62.2` 与当前 `russh-sftp` 能否在同一已认证 transport 上安全建立远端文件浏览？
- 检索原因：用户明确要求参考 AxShell 并联网检索；依赖选择、SSH handle 所有权、目录内存上限和关闭语义会直接改变跨模块实现。
- 来源列表：AxShell 公开 SFTP 文档与源码树 <https://github.com/xinalbert/axshell/blob/main/docs/features/sftp.zh.md>、<https://github.com/xinalbert/axshell/tree/main/src/sftp>；`russh-sftp` README、manifest 和 client API <https://github.com/AspectUnk/russh-sftp>、<https://github.com/AspectUnk/russh-sftp/blob/master/src/client/session.rs>；SFTP v3 draft <https://datatracker.ietf.org/doc/html/draft-ietf-secsh-filexfer-02>；本机锁定 `russh 0.62.2` channel/client 源码和缓存的 `russh-sftp 2.3.0` 源码。
- 关键结论：AxShell 将远端文件浏览、传输和受管编辑拆成独立状态，并对目录采用 250 条/page、2,000 条或 2 MiB 名称/路径预算；其传输完整范围明显大于 AxSSH 的第一阶段。`russh` 认证 handle 可在同一 transport 上继续 `channel_open_session` 并请求 `sftp` subsystem。`russh-sftp 2.3.0` 实现常见 SFTP v3 和高层文件 API，但未声明 MSRV，client packet writer 使用 unbounded channel，高层 `read_dir` 会读完整目录后才返回。
- 对实施计划的影响：第一阶段只交付当前 SSH Tab 的远端浏览，并由现有 SSH worker 统一拥有 shell 与 SFTP channel；不建立第二套认证，不把 handle 送进 `AppState`。AxSSH 自设 bounded command/event channel、请求超时、250 条/page、2,000 条与 2 MiB 总预算，使用 raw directory cursor 分页而不调用会一次读完的高层 `read_dir`。上传/下载/删除/编辑留到有独立确认、进度与取消模型的后续阶段。
- 未解决问题：`russh-sftp` 未声明 MSRV，需用项目 MSRV/CI 约束；其内部 unbounded packet sender 无法由外层替换，本轮通过单 session、串行请求和外层有界入口限制风险。真实 OpenSSH/非 OpenSSH SFTP 服务兼容性与 GUI 交互仍需目标环境验收。
## 2026-08-01 SSH 交互输入延迟与预测回显

- 时间：2026-08-01 12:10 +0800
- 检索问题：russh/Tokio 交互 SSH 是否默认启用 `TCP_NODELAY`，远端 PTY 回显的 RTT 下限是什么，高 RTT 下有哪些经过验证的改善方案？
- 检索原因：用户要求检索并评估 SSH 远程输入延迟，随后授权按建议在 AxSSH 中实施低风险方案。
- 来源列表：russh 0.62.2 client config/source <https://docs.rs/russh/0.62.2/src/russh/client/mod.rs.html#981-988> 与 <https://docs.rs/russh/0.62.2/src/russh/client/mod.rs.html#2093-2116>；Tokio `TcpStream::set_nodelay` <https://docs.rs/tokio/latest/tokio/net/struct.TcpStream.html#method.set_nodelay>；PuTTY interactive Nagle 设置 <https://the.earth.li/~sgtatham/putty/latest/htmldoc/Chapter4.html#config-nodelay>；RFC 4254 Sections 5.2/6.2/8 <https://www.rfc-editor.org/rfc/rfc4254.html>；POSIX terminal ECHO <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap11.html#tag_11_02_05>；Mosh Technical Info <https://mosh.org/#techinfo>。
- 关键结论：russh 0.62.2 默认 `nodelay: false`，其 `connect()` 只在显式启用时调用 `set_nodelay(true)`；Tokio 说明该选项使小量数据尽快发送，PuTTY 也默认为交互连接禁用 Nagle。普通 SSH 的输入需到达远端 PTY 后由 ECHO 返回，网络 RTT 无法由客户端 socket 选项消除。Mosh 的状态同步与预测回显能改善高 RTT 体感，但需要预测确认、状态校正和不同 transport/server 架构。
- 对实施计划的影响：本轮明确设置 `Config.nodelay = true`，保留输入立即发送，加入脱敏的 UI/queue/russh/output-dispatch 阶段耗时；不实施朴素本地回显、Mosh、TCP_QUICKACK、压缩或 keepalive 伪优化。
- 未解决问题：真实网络收益取决于 RTT、服务端和中间网络；russh 调用完成与远端回显不能一一关联，需在同主机上与系统 `ssh` 做 P50/P95 手工对比。

## 2026-08-01 终端横向 resize 重排语义

- 时间：2026-08-01 19:05 +0800
- 检索问题：为什么终端窗口放宽后右侧旧内容不能恢复，AxShell 的终端模型采用何种 resize 语义？
- 检索原因：用户在反复横向 resize 后仍观察到文字被裁切，并要求参考 AxShell；终端模拟器选择会直接决定内容保留与软换行语义。
- 来源列表：AxShell 锁定提交的终端依赖和 `TerminalTab::resize` 参考实现 <https://github.com/xinalbert/axshell/tree/57246689>；Alacritty Terminal 0.26.0 `Term::resize` 与 grid resize 源码 <https://github.com/alacritty/alacritty/tree/v0.16.0/alacritty_terminal/src>；本机锁定 `vt100 0.16.2` 的 `src/grid.rs`。
- 关键结论：`vt100::Grid::set_size` 列缩窄时会截断每一物理行，右侧 cell 已被删除，之后扩宽无法恢复。AxShell 使用的 `alacritty_terminal` 在普通主屏调用 `Grid::resize(true, ...)`，将软换行的连续逻辑行重新分列；备用屏调用 `Grid::resize(false, ...)`，保持全屏程序期望的非重排语义。其高度 shrink 同时把顶部内容送入有界历史区，保持底部交互内容可见���
- 对实施计划的影响：以 `alacritty_terminal 0.26.0` 替换 `vt100` 作为 `TerminalModel` 私有实现，保留既有 DTO、UI、worker 和输入编码边界；新增主屏软/硬换行、宽字符、宽窄往返、备用屏与纵向往返回归。
- 未解决问题：目标平台需用户在真实本地 shell/SSH 全屏程序中确认布局与焦点；本轮不复制 AxShell 或 Alacritty 源码，也不把参考项目加入 Cargo 图。

## 2026-08-06 SFTP 图标与双击打开实现路线

- 时间：2026-08-06 10:33 +0800
- 检索问题：WinSCP、Cyberduck、VS Code、Qt 及三平台系统 API 如何实现远端文件图标、临时副本、默认应用打开和编辑回传；AxSSH 的 SFTP 双击应先交付哪一层能力？
- 检索原因：用户要求参考 AxShell，并检索其他软件的实现方式后制定 AxSSH 实施计划。当前 AxSSH 只有目录浏览，不能把远端路径直接交给本机程序，Transfers 也尚未有真实传输契约。
- 来源列表：详见 `docs/benchmark-grounded-method-research/sftp-icons-local-open/source-tracking.md`；核心来源包括 WinSCP `task_edit`/`temp_folders`、Cyberduck `edit`、Apple `NSWorkspace`/`UTType`、Microsoft `SHGetFileInfoW`、freedesktop MIME/Icon Theme、Qt `QFileIconProvider`、VS Code File Icon Theme/Remote Extensions 和 Rust `open::that_detached`。
- 关键结论：未检索到直接对应的统一公开 benchmark，所有产品和平台文档均为 proxy evidence。WinSCP/Cyberduck 都先下载临时副本再交给外部应用，编辑回传还需要 watch、进程复用处理、后台队列、冲突/版本和清理；VS Code 采用远端文件系统代理，不适合 AxSSH 当前的系统默认应用目标。系统图标应由平台 provider 统一转成缓存位图：macOS 优先核对现代 `iconForContentType`/UTType，Windows 可用 `SHGFI_USEFILEATTRIBUTES` 查询不存在的合成扩展名路径，Linux 采用 MIME + icon theme + hicolor 回退。
- 对实施计划的影响：建立目标 `20260806-sftp-icons-local-open`，分 P1-P9 执行。首版只做 regular file 的本地重验证后 detached open，以及远端 regular file 的有界 chunked download -> 私有 ProjectDirs cache -> fsync/rename -> detached open；目录继续导航，symlink 首版拒绝，失败/取消不打开半文件。远端下载在同一已认证 SSH worker 中开独立 SFTP subsystem task，由 worker 统一拥有取消、并发、进度和 Tab 关闭回收；图标 provider/cache 与 Slint `SftpEntryRow` DTO 分离，列表渲染不调用平台 API。
- 未解决问题：Apple 新 API feature/最低系统版本、Windows Shell/GDI 句柄到 PNG 的 DPI 与释放、Linux 主题依赖的 MSRV/系统环境、远端大文件上限、symlink 策略、缓存占用清理和真实三平台默认应用行为需要 P1/P5-P9 验证；受管编辑/上传/冲突另建目标，不在本轮。

## 2026-08-14 GitHub Actions Retry And Same-Day Release Tags

- 时间：2026-08-14 10:29 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `1666d166cc50`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：同一日期已有 release tag 时，CI 或平台打包失败需要安全地重试；若需要第二个同日发行，应如何命名并保持包版本可区分？
- 检索原因：已有 `2026-08-14` 的 CI 和 Release 失败后不能安全地覆盖 tag；需要确定能重试已有 tag、又能创建当天第二个独立发行的 GitHub Actions 约定。
- 来源列表：GitHub Docs, [Triggering a workflow](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow), [Reusing workflows](https://docs.github.com/en/actions/how-tos/sharing-automations/reusing-workflows), [Using concurrency](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)；用户指定的 AxShell 参考仓库近期 tag 使用 `v2026.7.16-1`。
- 关键结论：`workflow_dispatch` 应接收显式 tag input，`workflow_call` 可复用同一验证/CI 等待链路，concurrency group 应按 tag 串行化。创建新 tag 与重试已有 tag 必须分离；重试路径不应拥有 tag 写权限。第二次同日发行采用 `YYYY-MM-DD-1`，而不是覆盖首个 tag。
- 对实施计划的影响：Create workflow 保留新 tag 创建职责并调用可复用 retry flow；Retry Existing Release 只验证/dispatch 既有 tag。版本工具接受可选正整数 revision，将第二个 tag 映射为区分的 Cargo、Debian 与 macOS build 版本；Highlights 同时识别修订日期 tag。
- 未解决问题：GitHub-hosted tag CI、平台构建和 Release 附件仍需远端执行；已发布的 tag 不得移动，后续修复应创建下一个修订 tag。

## 2026-08-18 xterm 鼠标能力与事件修饰键时态

- 时间：2026-08-18 16:05 +0800
- 检索问题：xterm 的 1007 alternate-scroll 是否应激活按钮 reporting；SGR/传统 release 和 motion 的 modifier bits 应取按下时还是各事件发生时的状态；主流终端如何区分所需 mouse event 类型。
- 检索原因：当前 AxSSH 将备用屏 1007 合并进单一 `mouse_reporting_active`，并在 release/cancel 复用按下时修饰键，可能造成按钮 owner 误判和事件语义偏差。
- 来源列表：xterm control sequences <https://invisible-island.net/xterm/ctlseqs/ctlseqs.txt>；xterm `button.c` <https://github.com/ThomasDickey/xterm-snapshots/blob/master/button.c>；xterm.js `MouseStateService.ts` 与浏览器 `MouseService.ts` <https://github.com/xtermjs/xterm.js/tree/master/src/common/services>、<https://github.com/xtermjs/xterm.js/blob/master/src/browser/services/MouseService.ts>。
- 关键结论：DECSET 1007 只在备用屏将滚轮转换为 cursor up/down，不启用 button press/release/drag；1000/1002/1003 分别决定 button、drag 和 all-motion。xterm 的 `BtnCode` 直接读取当前 X event `state`，xterm.js 也从当前 `mouseup`/`mousemove` 读取 Shift/Alt/Ctrl。xterm.js 按协议暴露 DOWN/UP/WHEEL/DRAG/MOVE 独立事件位，而不是一个总布尔值。
- 对实施计划的影响：Rust snapshot 拆分 button 与 wheel reporting；Slint 按 button capability 决定 owner/右键菜单、按 wheel capability 决定滚轮；release 使用 pointer-up modifier，cancel 使用最后 pointer motion modifier。高频 motion 采用最新值合并并允许背压丢弃，press/release 保持可观察。
- 未解决问题：Slint 在三平台窗口失活时提供的 cancel modifier 完整性需要用户实机确认；xterm.js 的 DOM 监听实现只作事件能力参考，不复制其源码或引入依赖。
## 2026-08-21 Slint 静态行缓存与终端节点削减

- 时间：2026-08-21 15:25 +0800
- 检索问题：Slint 1.17.1 的 `cache-rendering-hint` 能否由运行时配置控制、哪些 renderer 会实际缓存，以及终端行应缓存哪些内容。
- 检索原因：用户要求把降低 item 数量和行级缓存同时实现为配置项；缓存范围和默认值会直接影响 CPU、GPU 内存、光标闪烁与选区正确性。
- 来源列表：Slint 1.17.1 Skia `visit_layer`/`LayerRenderer` <https://github.com/slint-ui/slint/blob/v1.17.1/internal/renderers/skia/itemrenderer.rs>；Slint 1.17.1 FemtoVG item renderer <https://github.com/slint-ui/slint/blob/v1.17.1/internal/renderers/femtovg/itemrenderer.rs>；Slint 1.17.1 partial renderer 回归 <https://github.com/slint-ui/slint/blob/v1.17.1/api/rs/slint/tests/partial_renderer.rs>；本机锁定的 `i-slint-renderer-{skia,femtovg,software}` 与 `i-slint-core` 1.17.1 源码。
- 关键结论：`cache-rendering-hint` 是可绑定的 bool 属性；Skia/FemtoVG 在启用时为该 Layer 创建并复用离屏图像，software renderer 没有等价 layer image cache。若整个终端行同时包含光标、选区或目标反馈，这些高频交互依赖会使缓存反复失效；缓存层应只包含行背景、文字和固定装饰。默认背景矩形和每 run 的透明包装 Rectangle 可以在不改变终端模型、字形内容或交互覆盖顺序的前提下省略。
- 对实施计划的影响：增加两个独立且可预览的 Appearance 设置；紧凑节点默认开启，静态行缓存默认关闭。TerminalGrid 在紧凑分支只为非默认背景创建 Rectangle，并直接放置 Text/装饰；缓存只包住该静态分支，光标、选区、目标高亮和 IME 保持在层外。
- 未解决问题：Skia cache 的实际 CPU 收益和 Retina 纹理 footprint 必须用相同窗口、pane 数和持续输出 A/B；software 模式不预期从 layer cache 获益，目标平台视觉一致性由用户验收。

## 2026-08-23 连续窗口 resize 的合并与刷新范围

- 时间：2026-08-24 07:32 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `38b3a2a1d445`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：Slint/Winit 及成熟终端在连续窗口 resize 期间如何避免重复 surface/model 重排和闪烁？
- 检索原因：用户观察到改变窗口大小时画面闪烁、不流畅，需要确认应用层 resize 请求与 renderer surface 重配置的低风险处理顺序。
- 来源列表：Winit `WindowEvent::Resized` 与 `RedrawRequested` 文档 <https://docs.rs/winit/latest/winit/event/enum.WindowEvent.html>；Slint issue #12730 <https://github.com/slint-ui/slint/issues/12730>；Slint PR #12733 <https://github.com/slint-ui/slint/pull/12733>；Slint PR #12490 <https://github.com/slint-ui/slint/pull/12490>；WezTerm resize 路径 <https://github.com/wezterm/wezterm/blob/main/wezterm-gui/src/termwindow/resize.rs>；Kitty `pause_resize_notifications_to_child` <https://github.com/kovidgoyal/kitty/blob/master/kitty/window.py>；Alacritty display resize <https://github.com/alacritty/alacritty/blob/master/alacritty/src/display/mod.rs>；Alacritty issue #7898 <https://github.com/alacritty/alacritty/issues/7898>；Slint issue #6259 <https://github.com/slint-ui/slint/issues/6259>。
- 关键结论：窗口 resize 事件会连续到达，Winit 的 redraw 合并不会自动合并应用层 PTY/model resize；成熟终端保存最新尺寸并只在行列实际变化时提交。Slint 的 surface hold/150ms settle 方案仍未形成已合并、跨 renderer 的稳定 API，相关 PR 已关闭或未解决全部 lag，因此先修正 AxSSH 自身的 full workspace refresh 和重复 worker resize。
- 对实施计划的影响：RZ2 将 resize 成功后的刷新改成当前 terminal-only 请求；RZ3/RZ4 在模型与 worker watch/pending 层去重相同行列。平台原生 live-resize 状态、暂停 PTY reflow 和 renderer surface hold 暂不引入，待同负载测量后再决定。
- 未解决问题：Alacritty 的 macOS compositor/vsync 闪烁问题仍开放；目标 macOS 需要人工确认 Software/GPU renderer 下连续拖动、IME、选区、焦点和真实 PTY NAWS/窗口变更表现。
## 2026-08-23 终端按区更新与 macOS software present

- 时间：2026-08-24 12:10 +0800
- 检索问题：Slint software renderer 的终端内容是否适合按固定行区分组更新，应用层 tile 优化能否避免 macOS 最终整帧 surface 提交？
- 检索原因：现有终端已经做了可见行级增量 model 更新，但用户仍观察到 dirty/repaint 时 CPU 较高，需要区分 Slint item/model/glyph 成本与平台 surface present 成本。
- 来源列表：Slint issue #7432 <https://github.com/slint-ui/slint/issues/7432>、#8737 <https://github.com/slint-ui/slint/issues/8737>、#10370 <https://github.com/slint-ui/slint/issues/10370>、#12173 <https://github.com/slint-ui/slint/issues/12173>、#12752 <https://github.com/slint-ui/slint/issues/12752>；Slint PR #12758 <https://github.com/slint-ui/slint/pull/12758>；softbuffer PR #99 <https://github.com/rust-windowing/softbuffer/pull/99>；锁定依赖 `softbuffer 0.4.8` macOS CoreGraphics backend。
- 关键结论：固定 8/16 行 tile 可以减少顶层重复项树遍历、model/property 通知和静态行文字绘制的重复成本；但锁定的 macOS softbuffer backend 报告 `age=0`，`present_with_damage` 忽略 damage 并设置完整尺寸 `CGImage`，所以 tile 不能单独解决最终整帧提交。不能只把 buffer age 改为 1，因为当前 buffer 没有持久 framebuffer，可能产生脏数据。
- 对实施计划的影响：固定 8/16 行 tile 方案已撤回；当前只保留单层 `TerminalRenderLine` model 的 source/render revision 复用、上游 `TermDamage` 和 Slint 自身 dirty-region 追踪。macOS surface 仍按上游完整单 layer present，不把应用层行更新当作 framebuffer partial present。
- 未解决问题：同负载 GPU/Skia 与 Software 的 CPU/footprint A/B 仍需目标平台采样；若热点仍集中在 `WinitSoftwareRenderer`/CoreAnimation，应单独评估 renderer/backend，而不是重新引入应用层 tile。

## 2026-08-26 Core Animation 局部失效与 sRGB 实验

- 时间：2026-08-26 14:00 +0800
- 检索问题：`CALayer` 的 `setNeedsDisplayInRect` 是否能把当前每 tile `setContents(CGImage)` 路径变成真正的局部 backing-store 更新，以及显式 sRGB 是否可能减少 Core Animation 的 ICC/vImage 转换。
- 检索原因：用户采样显示 `present_tiles -> CATransaction::commit -> CA::Render::copy_image` 和 `CGColorTransformConvertUsingCMSConverter` 为主要主线程热点，需要先拆分色彩空间因素，再评估 delegate/backing-store 方案。
- 来源列表：Apple `CALayer.draw(in:)` <https://developer.apple.com/documentation/quartzcore/calayer/draw%28in%3A%29>；Apple `CALayerDelegate` <https://developer.apple.com/documentation/QuartzCore/CALayerDelegate>；Apple `CALayer.setNeedsDisplay`（含 `setNeedsDisplayInRect:`）<https://developer.apple.com/documentation/quartzcore/setneedsdisplay>；Apple `CALayer.display()` <https://developer.apple.com/documentation/quartzcore/calayer/display%28%29>；Apple `IOSurface` <https://developer.apple.com/documentation/IOSurface>；本机 `objc2-quartz-core 0.3.2` 和 `objc2-core-graphics 0.3.2` 生成 API。
- 关键结论：公开 API 支持对 layer 的矩形区域失效，并在 delegate 的 `drawLayer:inContext:` 中使用被裁剪的 CGContext；但 `setContents(CGImage)` 没有图片内部的 patch 语义，直接写 provider 后备内存不安全。持久 backing-store 可能减少应用侧每 tile image 创建，但不保证 Core Animation 内部完全不复制；必须用 delegate 生命周期、不可变帧快照和目标机 sample 验证。显式 `kCGColorSpaceSRGB` 可作为独立低风险 A/B，不能预先假设会消除 ICC 转换。
- 对实施计划的影响：新增 COLOR1（只切换 `DeviceRGB` -> `kCGColorSpaceSRGB`）和 COLOR2（同负载 release sample）；COLOR3 的 `setNeedsDisplayInRect` 原型仅在 COLOR2 之后实施，保持当前 tile 路径可回退。
- 未解决问题：macOS 目标 layer 的实际色彩空间、`CA::Render::copy_image` 是否因显示器 profile 或 pixel format 触发、delegate backing-store 的异步读取/撕裂风险，以及 IOSurface 在 CPU-only softbuffer 路径中的公开可移植性仍需目标机实验。

## 2026-08-26 sRGB release sample 复核

- 时间：2026-08-26 14:32 +0800
- 检索问题：显式 sRGB release 候选是否减少了 `CA::Render::copy_image` 下的 ICC/vImage 驻留。
- 检索原因：需要用同一二进制 sample 决定是否继续实施普通 `CALayer` backing store。
- 来源列表：用户提供的 Instruments sample、当前 `target/release/ax_ssh` Mach-O UUID/SHA-256、锁定的 macOS softbuffer 提交路径。
- 样本：`/Volumes/albert_xin/2026/Download/Sample of ax_ssh-srgb-10s.txt`，macOS 15.7.7 ARM64，PID 66769，10 秒/1 ms；UUID `75D434E2-B1D0-3C6A-ABFB-7504F41A0663` 与当前 `target/release/ax_ssh` 一致，当前 SHA-256 为 `f838a4c3b9893f93b143091622f7e212e534d1438c52b7bab1347eb9addaacd4`。
- 主线程 8317 个采样中，有 2933 个驻留在 DisplayLink 回调栈；其中 1666 个驻留在 `CA::Transaction::commit`，1635 个驻留在 `CA::Render::copy_image`，1613 个驻留在 `CGContextDrawImage`，1087 个驻留在 `CGColorTransformConvertUsingCMSConverter`，984 个驻留在 `vImageConverterConvert`。这些是调用树驻留次数，不是实际回调次数或独立 CPU 百分比，且子项有嵌套关系。
- 关键结论：显式 sRGB 没有消除 Core Animation 的 ICC/vImage 路径；当前 `setContents(CGImage)` 仍让 CA 在提交时准备/复制图像。应用侧 damage 只决定哪些 layer 被替换，尚未形成 CGImage 内部的矩形 patch。worker/PTY 线程主要停在 `read`、信号量或条件变量等待，不是本次热点。
- 对实施计划的影响：COLOR2 完成；COLOR3 需要单变量原型验证，并保留安全 snapshot、残影/撕裂和目标机 CPU 验收。
- 未解决问题：sample 没有独立 CPU meter，且不能从嵌套驻留次数推导总 CPU 降幅；CA 内部格式选择仍不公开。

## 2026-08-26 macOS dirty backing-store 实施检索

- 时间：2026-08-26 15:00 +0800
- 检索问题：`CALayer.setNeedsDisplayInRect`、普通 delegate 和 `CATiledLayer` 中，哪条 CPU-only 路径适合 AxSSH 当前 pane-aware softbuffer layer。
- 检索原因：sRGB sample 仍由 `CA::Render::copy_image`、ICC/vImage 主导，需要避免把失效标记误认为公开保证的局部提交。
- 来源列表：Apple `CALayer`、`CALayerDelegate`、`drawLayer:inContext:`、`drawInContext:`、`setNeedsDisplay`、`contentsFormat`、`CATiledLayer`、`CGDataProvider` 和 Quartz 2D bitmap image 文档；锁定 objc2 0.3.2 生成源码与当前 vendor backend。
- 需求定义：CPU-only software renderer 已经把 Slint damage 映射到窗口内的 presentation layer，但当前每个 dirty layer 仍通过 `setContents(CGImage)` 提交，目标是减少应用侧整块 image 构造并观察是否降低 `CA::Render::copy_image`/ICC/vImage；不能牺牲终端顺序、Retina 坐标、窗口关闭安全和帧一致性。
- 官方 API 事实：`CALayer.setNeedsDisplayInRect:` 只标记指定区域失效；layer 有 delegate 时，Core Animation 可通过 `drawLayer:inContext:` 请求绘制，传入的 CGContext 可能已经按需要绘制的区域裁剪，实际 clip 可用 `CGContextGetClipBoundingBox` 查询。`contentsFormat` 只是期望存储格式提示，默认值为 `RGBA8Uint`，不能当作局部 patch API。来源：Apple `CALayer`、`CALayerDelegate`、`drawInContext:`、`setNeedsDisplay` 和 `contentsFormat` 文档。
- `CATiledLayer` 事实：官方说明它会在需要时于一个或多个后台线程调用绘制回调，并允许用 `setNeedsDisplayInRect:` 使区域失效；更新是异步的，下一次显示可能仍是旧内容。官方还明确禁止直接修改 `CATiledLayer.contents`，否则会失去 tiled behavior。来源：Apple `CATiledLayer` 文档。
- ownership 事实：`CGDataProvider` 的 direct-access pointer 只向 Core Graphics 提供只读访问；应用不能在 Core Graphics 释放 pointer 前移动或修改数据。因此不能把当前可复用的 `softbuffer::PixelBuffer` 直接作为长期 provider 后备并继续写入；当前独立 `Vec<u32>` provider 的所有权边界是正确的。
- 候选方案比较：
  - `CALayer` delegate backing store：与当前主线程 layer 生命周期最接近；保留一个 layer backing store，由 `setNeedsDisplayInRect` 合并脏矩形，`drawLayer:inContext:` 只从不可变 snapshot 绘制 clip 区域。优点是失效语义清晰、可保留完整帧；缺点是 Core Animation 仍可能在提交时复制/色彩转换，公开 API 没有保证零 copy。
  - `CATiledLayer`：由 Core Animation 管理 tile cache，适合大 surface/异步绘制；需要设置固定 `tileSize`、`levelsOfDetail=1`、`fadeDuration=0`（若 API 可用），并接受至少一帧的异步可见延迟。不能同时调用 `setContents`，也不能把最新 framebuffer 当作可变共享内存直接读写。
  - 继续 `setContents(CGImage)`：实现最小、当前视觉语义稳定，但 `damage` 只能减少替换 layer 数量，不能阻止每张替换图像在 CA 内部被准备/转换；本次 sRGB sample 已验证该限制。
- 推荐实施顺序：
  1. 保留当前路径作为基线，先单独测试 `contentsFormat`/像素排列变量并重新 sample。
  2. 实现普通 `CALayer` delegate 原型：固定 layer geometry；由 `CGImpl` 保留两个有界 frame snapshot（front/back），提交前完成 framebuffer -> back snapshot 的脏矩形复制，交换后只在主线程调用 `setNeedsDisplayInRect`；delegate 只读取 front snapshot，使用 CGContext 的 clip 绘制。
  3. 处理 resize、scale、invalidate、空 damage、窗口关闭和 delegate weak lifetime；在任何 snapshot 正在被 CA 使用时禁止写入，必要时丢弃/合并过期 frame。
  4. 用同负载 sample 对比 `CA::Render::copy_image`、ICC/vImage、主线程驻留和外部 CPU meter；只有确认收益后再考虑 `CATiledLayer` 独立异步实验。
- 证据缺口：Apple 文档没有承诺 `setNeedsDisplayInRect` 一定避免 backing-store 全量复制，也没有公开 CA 内部 `copy_image` 的格式选择规则；因此“减少应用侧 copy”是可合理验证的目标，“消除 CA copy/ICC”只能作为待测假设。当前 COLOR3 原型已为 objc2 0.3.2 启用普通 `CALayerDelegate` 所需的 `CGContext` 接线；`CATiledLayer` 和 `CGBitmapContext` feature 仍未启用，避免在同一次 A/B 中引入异步 tile 或另一种像素所有权模型。
- 关键结论：普通 `CALayer` delegate 与当前 layer 生命周期最接近，可以保留同步、低延迟和明确的 weak delegate 所有权；`CATiledLayer` 是异步 cache，不能直接沿用 `setContents`，不适合作为首个终端实验。
- 对实施计划的影响：先用环境变量实现普通 delegate 原型并保留默认基线；只有目标机视觉一致且 sample 有收益时才考虑默认启用，`CATiledLayer` 后置。
- 未解决问题：Apple 不保证局部失效会消除内部 backing-store copy/颜色转换；目标 macOS 的实际 clip、方向、Retina、残影和性能必须实测。

## 2026-08-26 macOS dirty backing-store 光标错位复核

- 时间：2026-08-26 18:06 +0800
- 检索问题：为什么实验 backing-store 连续输出时约每 4 行出现一次白色光标错位，以及 `setNeedsDisplayInRect` 与 delegate clip 应使用哪套 tile-local Y 坐标。
- 检索原因：目标机截图中的错位间隔与默认 4 行 presentation block 完全一致；默认 `setContents(CGImage)` 不出现该问题，需要区分 Slint cursor damage、layer 排序和局部坐标转换。
- 来源列表：[Apple Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html)、[Apple CALayer setNeedsDisplay](https://developer.apple.com/documentation/quartzcore/calayer/setneedsdisplay(_:))、[Apple CALayer geometryFlipped](https://developer.apple.com/documentation/quartzcore/calayer/isgeometryflipped)、当前 `vendor/softbuffer/src/backends/cg.rs` 与用户提供的目标机截图。
- 关键结论：Slint/softbuffer damage 和 CPU framebuffer 使用左上原点物理像素，而 macOS standalone `CALayer` 自身坐标默认使用左下原点。原型只除以 Retina scale，未在 `setNeedsDisplayInRect` 和 delegate clip 读取之间翻转 tile-local Y，因此完整 block 首帧正常，局部 cursor damage 在 block 内上下镜像；`geometryFlipped` 不改变 layer 内容渲染，不能代替本次局部矩形转换。
- 对实施计划的影响：只在实验 delegate 边界双向转换 tile-local Y；完整矩形、底边、顶部和 Retina clip 往返由 focused tests 覆盖。默认 `setContents`、pane/fallback layer 顺序、Slint dirty region、终端模型和 SSH 边界不变；目标机重新验收连续输出、光标 blink、1/4/8/16 行、跨 block、Retina/resize 和分屏后，才进行 CPU/sample A/B。
- 未解决问题：静态坐标往返已验证，但目标机 Core Animation 实际 clip 合并、连续 blink 残影和性能收益仍需用户视觉复验与同负载 sample。
## 2026-09-17 SFTP 原生拖放目标路由

- 时间：2026-09-17 00:00 +0800
- 检索问题：当前外部文件拖入按活动 SFTP 目录上传、macOS promise 回拖在整个窗口接收，如何与标准拖放的目标协商语义对齐。
- 检索原因：用户要求删除旧的目录猜测上报并按标准接口处理 SFTP 上传、下载拖动，以避免跨平台和跨窗口的不兼容行为。
- 来源列表：[Winit 0.30.13 WindowEvent](https://docs.rs/winit/0.30.13/winit/event/enum.WindowEvent.html)；[Slint DragArea](https://docs.slint.dev/latest/docs/slint/reference/drag-and-drop/dragarea/)；[Slint DragAction](https://docs.slint.dev/latest/docs/rust/slint/language/enum.DragAction)；[Apple Drag Destinations](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/DragandDrop/Concepts/dragdestination.html)；[Apple draggingLocation](https://developer.apple.com/documentation/appkit/nsdragginginfo/dragginglocation)；[Apple file promise destination](https://developer.apple.com/documentation/appkit/nsfilepromiseproviderdelegate/filepromiseprovider%28_%3Awritepromiseto%3Acompletionhandler%3A%29?changes=l_3&language=objc)。
- 关键结论：标准流程由实际 drop target 在拖入/悬停时协商 copy 或拒绝，并在释放位置生成意图；Winit 的 `DroppedFile(PathBuf)` 没有坐标，必须使用同一外部文件悬停期间最新的 `CursorMoved` 坐标，缺失时不能猜测。Slint `DropArea` 已对进程内拖放提供目标局部位置和 action 协商。AppKit destination 应只覆盖可接受区域并在 enter/update/perform 都拒绝区域外的操作。
- 对实施计划的影响：UI 声明 Remote/Local files 的纯命中与几何契约。Winit bridge 只在有效外部 hover 坐标命中 Remote files 时调用现有上传 queue；macOS promise destination 的原生子视图仅附着到启动时的 Local files 矩形，区域外的回拖由 AppKit 拒绝。既有有界 intent、worker 和同名文件拒绝策略不变。
- 未解决问题：Winit 无法向所有平台原生文件拖入提供 Slint `DropArea` 同等的 hover 光标反馈；需要用户在目标平台手工确认 Remote/Local 区域、分离窗口、窗口缩放和 Finder 回拖的视觉与交互反馈。

## 2026-10-02 备用屏幕滚轮与复制光标行首

- 时间：2026-10-02 22:59 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `f5dda6afb0f9`；仅表示记录入库时间，原事件具体时分未记录。

- 原始时间：2026-10-02 +0800
- 检索问题：保持通用终端行为时，能否在滚轮移动复制光标后固定行首？
- 检索原因：用户确认滚轮修复可用，进一步要求避免光标在不同行尾左右跳动。
- 来源列表：[xterm alternateScroll](https://www.invisible-island.net/xterm/manpage/xterm.html)；[tmux start-of-line](https://man.openbsd.org/tmux#start-of-line)；本机 tmux 3.6a 隔离 socket 默认配置实验。
- 关键结论：alternate-scroll 发送上下方向键，未规定额外 Home；光标列由远端程序决定。本机复制模式在 Home 前坐标为 49,5，Home 后为 0,5，之后 Up/Up/Down 分别为 0,4 / 0,3 / 0,4。AxSSH 已支持普通/application-cursor Home 序列。
- 对实施计划的影响：保持既有标准输入可先按一次 Home；用户进一步澄清为“滚轮时一直在行首”，因此启用策略必须对每个方向键发送 `Home + Up/Down`，不能在整批方向键结束后才发送 Home。不识别 tmux 名称，也不改绘制层光标。
- 未解决问题：实际远端自定义 key binding 可能不同；用户已于 2026-10-02 选择默认关闭的通用逐步行首选项，实施见当前计划。

## 2026-10-02 滚轮移动后的目标行首复核

- 时间：2026-10-02 22:59 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `f5dda6afb0f9`；仅表示记录入库时间，原事件具体时分未记录。

- 原始时间：2026-10-02 +0800
- 检索问题：怎样让每一步行首动作作用于上下移动后的目标行？
- 检索原因：用户要求修正滚轮行首行为；前置 Home 作用于原行，不能仅凭发送字节断言目标行位置。
- 来源列表：沿用前轮核查的 [xterm Wheel mice](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h2-Wheel-mice)；本机 tmux 隔离 socket、空配置和 emacs copy-mode 的坐标实验；`src/app/terminal_bridge.rs`。
- 关键结论：每步使用 `Up/Down + Home` 请求目标行首。不同长度行和空行的本机 copy-mode 实验从 14,4 开始，上移三步为 0,3 / 0,2 / 0,1，下移三步为 0,2 / 0,3 / 0,4；每一步均为第 0 列。测试 server 已清理，无用户 tmux 配置修改。
- 对实施计划的影响：本条替代此前前置 Home 的实施结论；输入策略按完整组合逐步重复，不保留旧顺序分支，不覆盖本地绘制光标。设置保留默认关闭，本轮无新增联网检索。
- 未解决问题：实际远端自定义按键绑定或应用模式可能改变 Home 含义；GUI 和目标程序行为仍需用户验收，不能承诺所有程序效果相同。

## 2026-10-09 系统图标官网与社区来源补查

- 时间：2026-10-09 08:56 +0800
- 检索问题：Iconify 未覆盖的发行版和非发行版系统，能否取得无文字图标及上游原生配色变体？
- 检索原因：用户允许全网搜索并扩展到 BSD、NAS、路由、虚拟化等系统/平台。
- 来源列表：[openKylin 品牌资源](https://www.openkylin.top/about/brand-cn.html)、[Bazzite 官方仓库](https://github.com/ublue-os/bazzite)、[Ubuntu Studio 品牌资源](https://ubuntustudio.org/wiki/content/ubuntu-studio/UbuntuStudio/Artwork/)、[DietPi 原始图片目录](https://dietpi.com/images/)、[IPFire 品牌页](https://www.ipfire.org/docs/press/branding)、[Volumio 媒体包](https://volumio.com/media-kit/)、[CNCF artwork](https://github.com/cncf/artwork)、[Papirus](https://github.com/PapirusDevelopmentTeam/papirus-icon-theme)、[Font Logos](https://github.com/lukas-w/font-logos)。逐项原始链接和版本将保存在 `assets/os-icons/manifest.json`。
- 关键结论：可补齐此前多项遗漏；官网部分只提供 PNG 或带完整名称的标志。Papirus/Font Logos 可提供更多社区系统符号，但不代表官方或系统仍维护。品牌资源不能沿用 Iconify 集合许可证；原生配色名称和主题含义也必须分别记录。
- 对实施计划的影响：扩展到 SVG/PNG，保留原文件及哈希，按系统/平台/桌面环境分类；单列官方品牌条款与社区许可；新增检索覆盖和缺口资料，不裁字或自行配色。
- 未解决问题：Amazon Linux 与 RancherOS 暂未确认专用系统图形，通用 AWS/Rancher 品牌不得标成专用系统标志；最终选择和检查见资源清单。

## 2026-10-10 SSH Tab 延迟探测

- 时间：2026-10-10 14:42 +0800
- 检索问题：如何使用锁定 russh 0.64.1 的已认证连接连续测量 SSH 响应时间，且不污染终端或堆积无响应请求？
- 检索原因：用户要求评估 Tab 状态点按延迟配色的检测方式，随后授权按建议实施。
- 来源列表：[固定版本 client Handle](https://github.com/warp-tech/russh/blob/e5d80a07dc554480b6ea3b2e14adfc190407b627/russh/src/client/mod.rs)、[固定版本 global request 入队](https://github.com/warp-tech/russh/blob/e5d80a07dc554480b6ea3b2e14adfc190407b627/russh/src/client/session.rs)、[RFC4254 全局请求](https://www.rfc-editor.org/rfc/rfc4254.html#section-4)；本机 Cargo.lock 和对应依赖缓存源码。
- 关键结论：`keepalive@openssh.com` 配合 want-reply 可使用现有 SSH transport；REQUEST_FAILURE 也是有效往返响应，未知请求须按协议拒绝；全局响应按顺序匹配，没有请求 ID。固定版本 send_ping 忽略 oneshot 关闭，因此直接使用 send_global_request 区分拒绝与断线。既有保活仅在无入站数据时运行，不能独立提供持续 RTT。
- 对实施计划的影响：RT2 使用拥有单个 pending future 的 worker 内 sampler，展示超时后保留该请求；成功或拒绝返回测量，断线错误停止采样。RT3 只保存临时延迟，复用代次 guard 和有界 Tab 刷新，不引入 ICMP、新连接或远端 exec。
- 未解决问题：数值包含 SSH 队列、传输和服务端处理时间；真实高延迟、不同服务端、前后台/重连与各平台视觉仍需用户原生验收。

## 2026-10-10 终端语义高亮的标准分类与匹配实现

- 时间：2026-10-10 23:53 +0800
- 检索问题：哪些成熟匹配实现和有出处的等级/HTTP 规则可以替代手写词表及三位数字扫描？
- 检索原因：用户要求按标准化方案替换旧识别器，需要区分协议/等级定义与产品显示规则。
- 来源列表：[regex 1.13.1 API](https://docs.rs/regex/1.13.1/regex/)、[iTerm2 Highlight Text](https://iterm2.com/documentation-triggers.html)、[OpenTelemetry 日志等级](https://opentelemetry.io/docs/specs/otel/logs/data-model/#severity-fields)、[RFC 5424 等级表](https://www.rfc-editor.org/rfc/rfc5424#section-6.2.1)、[RFC 9110 状态码类别](https://www.rfc-editor.org/rfc/rfc9110.html#section-15)、[RFC 9112 状态行](https://www.rfc-editor.org/rfc/rfc9112.html#section-4)、[OpenTelemetry HTTP 属性](https://opentelemetry.io/docs/specs/semconv/registry/attributes/http/)、[Apache Common/Combined Log Format](https://httpd.apache.org/docs/2.4/logs.html#common)。
- 关键结论：regex 返回字节区间，可预编译复用；RegexSet 仅返回命中的规则编号，不能独自提供着色区间。OpenTelemetry 定义 TRACE/DEBUG/INFO/WARN/ERROR/FATAL；syslog 等级表补充 Emergency/Alert/Critical/Warning/Notice/Informational。HTTP 合法类别为 1xx–5xx，普通三位数不构成 HTTP 上下文；状态行、访问日志请求字段后的码以及明确 HTTP 状态属性提供上下文。不存在由这些标准规定的统一终端配色或普通状态词词典。
- 对实施计划的影响：HL1 以预编译 regex 的命名捕获区间替代旧关键词/短语/数字扫描和逐字节标记；等级映射为现有 Information/Warning/Error，HTTP 1xx/3xx 为 Information、2xx 为 Success、4xx 为 Warning、5xx 为 Error。这些显示颜色映射为 AxSSH 产品选择，非协议要求。HTTP/2、HTTP/3 的文本状态摘要作为显示约定，不宣称其线上帧是 HTTP/1 状态行。
- 未解决问题：不跨样式段或物理行拼接，非 ASCII 字词不在此层识别；真实 GUI 效果需用户验收，不引入用户规则执行动作。


## 2026-10-11 URL 目标识别与中文行文边界

- 时间：2026-10-11 08:22 +0800
- 检索问题：如何标准化 URL 候选识别与语法校验，并隔离终端行文标点？
- 检索原因：用户原文 `https://www.rfc-editor.org/rfc/rfc9110.html#section-15)。HTTP` 被旧 parser 作为完整 URL 返回。
- 来源列表：[Alacritty 终端 hints](https://alacritty.org/config-alacritty.html#hints)、[rust-url 2.5.8](https://docs.rs/url/2.5.8/url/)、[Url::parse](https://docs.rs/url/2.5.8/url/struct.Url.html#method.parse)。
- 关键结论：成熟终端将 regex 候选识别、启发式尾部后处理和显式 OSC 8 metadata 分开；rust-url 实现 WHATWG URL 标准，提供主机/端口/IPv6 校验。合法 URL 语法本身不能判定行文中的中文句号或引号是否属于链接，因此明确中文行文分隔是 AxSSH 提取规则，非 URL 标准的禁用字符声明。
- 对实施计划的影响：HL6 预编译 HTTP(S) matcher，再处理平衡括号/尾随标点并使用 Url::parse 验证；保留原始文本及字节到字符/cell 区间，保留 Unicode 路径、IPv6、查询与片段，不修改 OSC 8 提供的 URI。
- 未解决问题：包含中文行文标点的字面 URL 需要 percent encoding 才能避免与 prose 边界冲突；GUI 双击/悬停效果仍由用户验收。

## 2026-10-11 终端 agent 的剪贴板与麦克风链路

- 时间：2026-10-11 10:23 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `94f6a10eb536`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：文本/图片剪贴板、SSH 远端麦克风和 Codex CLI 的标准能力如何接合？
- 检索原因：用户要求核对标准实现，原有协议尺寸/授权有缺口，音频与图片未实现。
- 来源列表：[xterm OSC 52](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)、[arboard](https://docs.rs/arboard/3.6.1/arboard/struct.Clipboard.html)、[RFC 4254](https://www.rfc-editor.org/rfc/rfc4254.html)、[CPAL 0.17.3](https://docs.rs/crate/cpal/0.17.3/source/README.md)、[PipeWire pipe source](https://pipewire.pages.freedesktop.org/pipewire/page_pulse_module_pipe_source.html)、[Apple 麦克风用途](https://developer.apple.com/documentation/bundleresources/information-property-list/nsmicrophoneusagedescription)、[whisper.cpp CLI](https://github.com/ggml-org/whisper.cpp/tree/master/examples/cli)、[Codex configuration](https://learn.chatgpt.com/docs/config-file/config-reference)。
- 关键结论：OSC 52 只承载文本；arboard 错误可报告且 Linux owner 要保持存活；独立 SSH session 可承载 PCM 至用户级 FIFO 音源；CPAL 0.18 提高 macOS 要求因此固定 0.17.3；/voice 属上游实验功能。
- 对实施计划的影响：CM1–CM7；使用私有 SFTP 附件和明确启停的独立音频通道，不引入第二 SSH/UI 框架。
- 未解决问题：真机系统权限、远端音频服务及各 CLI 对文件附件/音源的选择须 CM7 验收。

## 2026-10-11 SFTP 外部编辑流程

- 时间：2026-10-11 17:58 +0800
- 检索问题：主流 SFTP 客户端如何选编辑器、检测保存、回传及处理文件生命周期。
- 检索原因：用户要求检索后采用系统关联程序，并完全移除内置编辑器。
- 来源列表：[WinSCP 编辑](https://winscp.net/eng/docs/task_edit)、[WinSCP 冲突检查](https://winscp.net/eng/docs/ui_pref_editor)、[FileZilla](https://filezillapro.com/docs/v3/advanced/how-to-set-text-editor-in-three-different-ways/)、[Cyberduck](https://docs.cyberduck.io/cyberduck/edit/)、[Windows ShellExecute](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shellexecutew)。
- 关键结论：内置/外部没有统一强制要求；外部模式为本地临时副本、关联/指定程序、保存检测、后台回传。FileZilla 可提示上传，Cyberduck 保存上传。WinSCP 不把复用进程的启动器退出当作文件关闭，并提供远端时间戳冲突检查。
- 对实施计划的影响：采用用户要求的系统文件关联打开；删除内置文本 API；监听目录以兼容原子替换；自动上传可关闭；冲突/失败保留副本，迟到结果不得改写其他编辑上下文。
- 未解决问题：系统文件关联与权限需目标平台人工验收；size/mtime 无法提供服务器端锁定或精确内容冲突检测。

## 2026-10-11 23:21 +0800 原会话精确中断接口

- 时间：2026-10-11 23:21 +0800
- 时间依据：原始标题已明确记录的时间；本轮只补机器字段。

- 检索问题：如何只中断指定原会话的执行，并确认接手后不再同时修改项目。
- 检索原因：用户明确授权中断原会话；本机控制 socket 的原始 JSONL 请求未成功，需要确认其真实传输协议。
- 来源列表：[OpenAI Codex App Server](https://learn.chatgpt.com/docs/app-server)；本机已安装 Codex 的 CLI help 与生成的 TurnInterruptParams/ThreadReadParams schema。
- 关键结论：Unix socket 使用 WebSocket HTTP Upgrade；初始化后可按 threadId 和 turnId 发送 turn/interrupt，thread/read 的 runtime status 可确认是否 idle。实际中断请求成功，原会话由 active 变为 idle；其遗留本项目构建进程另行按已核实的 PID 和 cwd 停止。
- 对实施计划的影响：WI2 的最终验证由本会话独立执行，保留既有已落盘源码。工程实现本身不依赖外部资料，不改变依赖或平台接口版本。
- 未解决问题：无；用户视觉与 Windows/Linux 原生验收仍按 WI3 保留。

## 2026-10-12 标准系统录音请求与按需 SSH 音频

- 时间：2026-10-12 08:42 +0800
- 时间依据：本文件首次收录该标题的 Git 提交 `f359a9713a6d`；仅表示记录入库时间，原事件具体时分未记录。

- 检索问题：如何让任意使用系统音频接口的 CLI 触发采集，避免匹配某个 CLI 的命令或显示文本。
- 检索原因：用户明确要求 CLI 自动调用及标准化，现有手动媒体行和连续采集不符合该要求。
- 来源列表：[PulseAudio FAQ](https://wiki.freedesktop.org/www/Software/PulseAudio/FAQ/)；[PulseAudio stream/source 定义](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/def.h)；[pactl 官方实现](https://github.com/pulseaudio/pulseaudio/blob/master/src/utils/pactl.c)；[PipeWire Pipe Source](https://pipewire.pages.freedesktop.org/pipewire/page_pulse_module_pipe_source.html)。
- 关键结论：Pulse 客户端使用 PULSE_SOURCE 或默认系统音源；录音流有 source 与 corked 状态；pipe-source 支持固定 PCM/FIFO。以所属音源的非暂停录音流为需求边界，避免用整个设备 RUNNING 状态推断用户录音。音频接口能力不等于某个 CLI 已实现转写。
- 对实施计划的影响：Slint 移除媒体手动入口；本地 CLI 使用原生 OS 输入，Linux SSH 会话准备标准虚拟音源并监听录音需求，只有请求期间采集，有界 PCM 与可观察清理继续由 worker 所有。
- 未解决问题：真实 OS 录音权限、远端 Pulse/PipeWire、ALSA default 路由和多平台设备验收需用户环境；直接使用硬件设备或不支持音频接口的 CLI 不属于虚拟音源能力。

## 2026-10-12 内嵌多语言与类似工具标准

- 时间：2026-10-12 14:14 +0800
- 检索问题：如何新增界面语言而尽量不增加运行时加载、解析或常驻任务？类似桌面工具如何分发翻译？
- 检索原因：用户明确要求低运行负担并对照同类工具，再授权实施。
- 来源列表：[Slint 翻译指南](https://docs.slint.dev/latest/docs/slint/guide/development/translations/)；[Slint 语言选择](https://docs.slint.dev/latest/docs/rust/slint/fn.select_bundled_translation)；锁定 Slint 1.18.1 的 compiler/core translations.rs；[GNOME Console Gettext](https://github.com/GNOME/console/blob/main/po/meson.build)；[Qt 翻译](https://doc.qt.io/qt-6/i18n-source-translation.html)；[VS Code language packs](https://code.visualstudio.com/docs/configure/locales)。
- 关键结论：Slint 官方内嵌在构建期解析 PO 并生成静态数组，运行时按 language index 读取；GNOME 使用 Gettext 目录，Qt 加载 QTranslator，VS Code 安装语言扩展。无可直接比较的统一性能 benchmark，不声称零 RSS 或跨工具速度排名。
- 对实施计划的影响：沿用 bundled translations、不启用 Gettext feature；PO 译文统一来源，维护期生成 search arrays；新增 ja，保留事务/locale 同步与静态 UI 边界，并测量 binary 增量。
- 未解决问题：用户的日语用词、实际字体/窄窗口和 GUI 焦点验收；Windows/Linux 原生 CI；二进制分段实际驻留内存没有测量。

## 2026-10-12 22:15 +0800 LLVM coverage 本机复现

- 时间：2026-10-12 22:15 +0800
- 检索问题：如何复现 CI 的 LLVM/LCOV 测量并生成同平台前后报告？
- 检索原因：本机没有 cargo-llvm-cov，测量工具及独立 target/cache 管理影响验证路径。
- 来源列表：[cargo-llvm-cov 官方项目](https://github.com/taiki-e/cargo-llvm-cov)。
- 关键结论：使用 cargo install cargo-llvm-cov --locked；工具依赖匹配 Rust 的 llvm-tools-preview；支持 LCOV/JSON/report 和独立 coverage target directory；no-run/report 时须防止旧 profraw 混入。
- 对实施计划的影响：补齐工具，先测未修改源码基线，最终清理 profile 后同命令重测，输出至 target，不排除业务源码来提高比例。
- 未解决问题：本机与 Linux Codecov 平台不同；最终 Linux 指标仍需原生 CI。

## 2026-10-13 14:36 +0800 macOS 文件承诺事件与回调契约

- 时间：2026-10-13 14:36 +0800
- 检索问题：Slint 延后 moved 回调能否使用 AppKit currentEvent 启动拖拽，文件承诺失败后如何收尾？
- 检索原因：用户授权修复 SFTP 拖出偶发失败，原生事件和 completion 契约影响实现。
- 来源列表：[Apple beginDraggingSession](https://developer.apple.com/documentation/appkit/nsview/begindraggingsession%28with%3Aevent%3Asource%3A%29)；[Apple currentEvent](https://developer.apple.com/documentation/appkit/nsapplication/currentevent)；[Apple file promise completion](https://developer.apple.com/documentation/appkit/nsfilepromiseproviderdelegate/filepromiseprovider%28_%3Awritepromiseto%3Acompletionhandler%3A%29)；锁定 Slint 1.18.1 的 `vendor/i-slint-backend-winit/{winitwindowadapter,event_loop}.rs` 和本机 Winit 0.30.13。
- 关键结论：AppKit drag 使用起始 mouse-down，currentEvent 只指最近事件；Slint 会先补发 moved 再处理 release，因此后读 currentEvent 不可靠。写 promise 后须调用 completion；断线/重复/非法目标应保留一次性 owner，不可静默丢弃回调。
- 对实施计划的影响：原生 press hook 保存事件；启动按窗口和实际按键校验；promise 绑定 SSH attempt 并由 monitor 生命周期清理，错误映射到 SFTP 状态。
- 未解决问题：实际 Finder 操作和用户的目标目录/文件系统尚未人工验证；无截图或真实远端连接验证。

## 2026-10-14 09:23 +0800 Slint 平台文本编辑边界

- 时间：2026-10-14 09:23 +0800
- 检索问题：如何补充 macOS Control 编辑并让多种输入框复用，且保持其他平台、Unicode、IME、撤销和密码保护？
- 检索原因：用户授权实现通用编辑；Slint 公开选区接口不足以安全重建完整编辑行为，平台修饰键含义影响实现。
- 来源列表：[Slint 键盘与平台修饰键](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/overview/)；[Slint TextInput API](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/textinput/)；[锁定 1.18.1 标准编辑映射](https://github.com/slint-ui/slint/blob/v1.18.1/internal/core/input.rs)；本机锁定 core/compiler 源码与仓库现有 Slint 集成。
- 关键结论：macOS Control 对应 Slint meta，Command 对应 control；标准输入缺少 A/E 等 Control 字母映射。标准事件已有段落、grapheme、删除、行移动、选区、IME 和撤销；游标 offset getter 被 compiler 标为内部测试用途，不用于生产光标状态。
- 对实施计划的影响：共享 EditingTextInput 只传按键事件，应用集中读取真实聚焦输入策略并通过 item 标准事件执行已匹配动作；Windows/Linux/macOS 主快捷键原样处理，密码内核和适配器均保留保护。
- 未解决问题：平台真实键盘/IME 和原生 popup 行为仍需用户验收；升级 Slint 时必须核对版本适配。Windows/Linux 本机 SDK 不可用，原生 CI 保留。

## 2026-10-14 15:28 +0800 Slint Tab 标准控件与悬浮提示

- 时间：2026-10-14 15:28 +0800
- 检索问题：Slint 标准控件能否直接替代现有工作区 Tab，并扩大 SSH RTT hover 的触发区域？
- 检索原因：用户要求核对切换/关闭标准实现并展示 hover 延迟，控件契约决定是否重构工作区。
- 来源列表：[Slint TabWidget](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/views/tabwidget/)；[Slint Tooltip](https://docs.slint.dev/latest/docs/slint/reference/window/tooltip/)；项目锁定 Slint 1.18.1 的 Cargo 编译结果。
- 关键结论：TabWidget 提供 Tab/title/current-index 等基础页面切换，公开契约没有现有关闭、重排和窗口分离意图；Tooltip 可在元素上提供延时悬浮提示和自定义单子元素内容。编译确认 Tooltip 不能直接挂 HorizontalLayout，需使用非布局容器。
- 对实施计划的影响：保留已有工作区生命周期和指针路径，在透明主体容器上复用标准 Tooltip；组合已有摘要与译文，不增加依赖、网络请求或计时器。
- 未解决问题：GUI 视觉、平台原生 hover/焦点和真实 SSH 更新由用户验收；本机编译与无窗口指针测试不能代替其他平台原生验证。

## 2026-10-14 17:12 +0800 连接等待期终端几何与焦点约定

- 时间：2026-10-14 17:12 +0800
- 检索问题：连接前的终端展示和侧栏 Enter 激活应由哪一层控制，能否独立于 transport 更新布局？
- 检索原因：用户截图与确认表明窄列只存在于连接期间，Enter 则因焦点仍在侧栏而重复新建连接。
- 来源列表：[Slint FocusScope](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/focusscope/)；[WAI Tree View 键盘交互](https://www.w3.org/WAI/ARIA/apg/patterns/treeview/)；[RFC 4254 PTY 与窗口尺寸](https://www.rfc-editor.org/rfc/rfc4254.html)。
- 关键结论：Slint 键盘事件沿聚焦元素链分发；WAI 将 Enter 定义为聚焦节点的默认激活，选择与焦点不同。RFC 定义远端 PTY 尺寸和 window-change，但不要求本地历史展示等待连接。将新终端作为等待焦点目的地是本应用的交互选择，不是 RFC 强制规则。
- 对实施计划的影响：移除本地实测尺寸上报的 connected 前提，保留有界 resize 路径；新终端以非文本 FocusScope 承接焦点，IME/网络输入仍要求 connected，安全覆盖层优先；不禁止主动创建多连接。
- 未解决问题：真实 SSH 连接期间的 GUI、键盘/IME 手感仍需用户验收；其他平台原生行为交 CI 和人工验证。


## 2026-10-15 09:15 +0800 Windows 扩展路径的地址栏展示边界

- 时间：2026-10-15 09:15 +0800
- 检索问题：为何本地路径出现内部前缀，何时可以提供常见盘符/UNC 格式？
- 检索原因：用户 Windows SFTP 截图中本地地址显示 canonicalize 返回的扩展路径，需避免格式化改变路径语义。
- 来源列表：[Rust canonicalize](https://doc.rust-lang.org/stable/std/fs/fn.canonicalize.html)；[Microsoft 文件命名与命名空间](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file)。
- 关键结论：Rust Windows canonicalize 使用扩展长度格式；Microsoft 说明扩展前缀会关闭部分 Win32 解析，特殊命名空间、末尾点/空格与设备保留名不能简单裁去前缀。普通盘符与 UNC 地址提供可读格式是本应用的展示选择。
- 对实施计划的影响：只在本地地址栏的纯格式化中转换普通盘符/UNC；编辑和复制使用同一完整可读值，特殊路径保留前缀；不修改原始状态、刷新/历史/文件身份/传输或远端路径。
- 未解决问题：macOS 上的无窗口回归可覆盖文案和意图路由，Windows 原生文件系统/GUI 仍需 CI 和用户验证。


## 2026-10-15 09:41 +0800 macOS 与 Slint 标准快捷键和窗口归属

- 时间：2026-10-15 09:41 +0800
- 检索问题：独立窗口的 Command 编辑快捷键应由何处注册、派发和消费？
- 检索原因：子窗口排除 MenuBar，现有终端局部 key-pressed 不能替代完整的原生菜单链路。
- 来源列表：[Apple Event Architecture](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/EventArchitecture/EventArchitecture.html)；[Slint Window/MenuBar](https://docs.slint.dev/latest/docs/slint/reference/window/window/#menubar)；[Slint FocusScope](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/focusscope/)；锁定源码 `vendor/i-slint-backend-winit/{muda,event_loop,winitwindowadapter}.rs`。
- 关键结论：AppKit 区分 key equivalent、文本绑定和普通输入，菜单 action 依 target/响应链派发；Slint 每窗口声明一份 MenuBar，隐藏可保留快捷键，FocusScope 的 capture/焦点/父链决定普通按键消费。锁定后端原生菜单项携带所属窗口 ID，窗口激活时切换菜单。
- 对实施计划的影响：保持每窗口菜单和生成回调作为应用快捷键入口；终端局部处理继续兜底并保持单次消费；主页面动作在子窗口禁用，Settings/About 由主窗口承接，新分离/恢复注册同一原生输入 hook。
- 未解决问题：无窗口测试可验证生成菜单和当前窗口意图，不能替代用户在 macOS 原生菜单、IME、窗口激活及拖出/恢复过程中的验收。

## 2026-10-15 10:41 +0800 分段重绘的帧合并与协议边界

- 时间：2026-10-15 10:41 +0800
- 检索问题：同版终端解析器为何会显示不同的重绘中间光标，如何兼顾稳定性与输入响应？
- 检索原因：用户确认刷新期间临时跳位，并指出参考软件中没有相同现象，需要区分解析语义与应用呈现策略。
- 来源列表：[xterm 控制序列](https://www.invisible-island.net/xterm/ctlseqs/ctlseqs.html)；[同步输出规范](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md)；[xterm.js RenderDebouncer](https://github.com/xtermjs/xterm.js/blob/master/src/browser/RenderDebouncer.ts)；[Tmux 同步能力探测](https://github.com/tmux/tmux/blob/master/tty-keys.c)；[Alacritty 读取后唤醒](https://github.com/alacritty/alacritty/blob/master/alacritty_terminal/src/event_loop.rs)；锁定 Alacritty 0.26.0/VTE 0.15.0 源码和当前应用呈现逻辑。
- 关键结论：DECTCEM 只定义显隐，不定义重绘事务；2026 才声明同步更新，能力可用 DECRQM 探测。xterm.js 合并到下一动画帧；立即发布一个输出 chunk 并不代表完整逻辑画面。只读行为比较表明参考软件额外保留已提交快照并以显隐启发式延迟提交，当前项目没有这种兼容等待；这足以解释差异，但不证明实际会话是哪组控制序列触发。
- 对实施计划的影响：保留标准解析与同步输出，采用短且不滑动延期的帧调度合并跨批输出；软件路径也按显示节奏提交，输入/协议应答不等待。新增真实时间分片和长期隐藏/真实位置更新回归，不引入参考源码、框架或猜测输入行。
- 未解决问题：缺少用户实际控制流，有限时间窗口不能承诺合并任意长分段；真实 SSH/tmux 与视觉手感需用户在修复构建中验收。

## 2026-10-15 15:18 +0800 清空型终端输入代理与撤销历史

- 时间：2026-10-15 15:18 +0800
- 检索问题：终端按 Command+Z 为何会导致进程退出，如何保留普通文本字段和远端 Control 输入？
- 检索原因：用户确认 14:56 的退出由终端 Command+Z 触发，需要在应用输入所有权边界修复而非吞掉所有平台控制键。
- 来源列表：[Slint 撤销崩溃问题 #9024](https://github.com/slint-ui/slint/issues/9024)；[Slint TextInput](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/textinput/)；锁定 Slint 1.18.1 的 TextInput::key_event/undo、InternalKeyEvent::shortcut 与本项目输入链路。
- 关键结论：上游记录过程序清空输入后撤销访问旧位置的问题；本地锁定版本的独立无原生窗口程序仍能复现空字符串索引越界。终端代理编辑后清空，但未处理 Command+Z 会进入 TextInput 标准撤销；macOS Slint control 对应 Command，物理 Control 经终端编码器生成控制字节。
- 对实施计划的影响：既有应用快捷键和可编码终端输入优先；仅在终端代理的未处理编辑组合键 fallback 消费撤销/重做，保持 IME 提交、普通字段撤销和传输契约。
- 未解决问题：安装版原始第一层 panic 未保留，系统报告只保留最终 abort 链；真实 AppKit、IME、主/独立窗口手感由用户在修复构建中验收。

## 2026-10-15 16:39 +0800 Windows 滚轮原生证据与模式分发

- 时间：2026-10-15 16:39 +0800
- 检索问题：为什么 macOS 可滚动 Codex 输出而 Windows 切换输入历史，现有跨平台测试覆盖了哪一段？
- 检索原因：用户要求各平台原生复现，并确认在另一台 Windows 主机运行编译产物；源码共同分支不能直接解释平台差异。
- 来源列表：[Windows 原生 CI job](https://github.com/xinalbert/ax_ssh/actions/runs/38677130493/job/116233176549)；[xterm Wheel mice](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h2-Wheel-mice)；锁定 Winit 0.30.13 Windows WM_MOUSEWHEEL、仓库 Slint 后端及 TerminalPane/TerminalModel 源码。
- 关键结论：Windows 原生 CI 在 `25335e0` 通过 check/严格 Clippy/build 和 814 项测试，但实际组件滚轮测试绕过操作系统鼠标输入。备用屏无鼠标上报时滚轮产生方向键符合 xterm Alternate Scroll；该分支跨平台共用，只能作为现象候选，不能据此确认故障主机根因。Windows LineDelta 与 macOS 可用的 PixelDelta 进入共享 cell 累计链路。
- 对实施计划的影响：补齐 native-wheel、local-history、wheel-route 和 wheel-enqueue 的脱敏元数据；保持滚轮策略不变，按同一构建与远端运行条件比较首次分歧。环境与可执行能力另记于环境审计，不用 CI 通过代替 GUI/Codex 复现。
- 未解决问题：当前无故障 Windows 主机访问方式，实际启动模式、鼠标模式及 tmux 路由尚待两端日志确认；最终修复必须以现场证据决定。

## 2026-10-16 10:48 +0800 Windows 主动收尾的 ConnectionAborted 证据边界

- 时间：2026-10-16 10:48 +0800
- 检索问题：Windows 10053 与已放行的 ConnectionReset 是否为同一错误？
- 检索原因：用户 CI 全部字节断言后在主动关闭阶段返回 IO ConnectionAborted，现有 helper 不放行。
- 来源列表：[Microsoft Windows Sockets Error Codes](https://learn.microsoft.com/en-us/windows/win32/winsock/windows-sockets-error-codes-2)；用户本轮原生 Windows CI 日志；当前滚轮接收夹具。
- 关键结论：10053 为 WSAECONNABORTED，10054 为 WSAECONNRESET；10053 本身也可能表示超时或协议问题，不能只凭错误码宣称正常。此次错误出现在全部断言通过并显式开始关闭之后，可在该测试夹具的 Windows 收尾边界内处理。
- 对实施计划的影响：保留显式关闭标记与严格错误分类；仅 Windows 放行收尾后的 ConnectionAborted，提前断线与其它错误仍失败，不改生产 transport。
- 未解决问题：没有该 CI run/revision，当前会话也没有 Windows 执行环境；修改后原生 CI 与实际 OS 鼠标/Codex 复现分别记录。

## 2026-10-16 指定依赖更新与 rubato 5 接口迁移

- 时间：2026-10-16 11:08 +0800
- 检索问题：六项指定新版是否保持 Rust 1.92/macOS 11，并如何保持流式重采样和 base64 行为？
- 检索原因：用户在依赖审计后授权四项兼容更新及 rubato/base64 跨约束迁移。
- 来源列表：[Tokio 1.53.3](https://github.com/tokio-rs/tokio/releases/tag/tokio-1.53.3)、[arboard 3.7.0](https://github.com/1Password/arboard/releases/tag/v3.7.0)、[serde_json 1.0.154](https://github.com/serde-rs/json/releases/tag/v1.0.154)、[uuid 1.28.0](https://github.com/uuid-rs/uuid/releases/tag/v1.28.0)、[rubato 5.0.1](https://github.com/HEnquist/rubato/tree/v5.0.1)、[base64 0.23.1](https://github.com/marshallpierce/rust-base64/blob/v0.23.1/RELEASE-NOTES.md)、[CPAL 平台下限](https://github.com/RustAudio/cpal/blob/v0.18.2/README.md#minimum-supported-versions)；本机下载的 rubato/audioadapter API 与 Cargo manifest。
- 关键结论：rubato 5.0.1 MSRV 1.87，Fft + FixedSync::Both 替代 FftFixedInOut；重导出 SequentialSliceOfVecs 可借用已有平面缓冲，无需自建 adapter 或新直接依赖。process_all 自动裁剪延迟，可独立对照分块处理。base64 新增 SIMD 引擎，现有 GENERAL_PURPOSE STANDARD/STANDARD_NO_PAD 调用不改引擎或 padding。CPAL 新版 CoreAudio 下限 14.2，因此保留 0.17.3。
- 对实施计划的影响：D2 仅更新六项及 rubato 必要传递依赖；D3 对照整段转换验证尾部、延迟、空/短输入、非整数比例和声道，另检抗混叠；D4 保留 native CI 和既有安全公告边界。
- 未解决问题：Windows/Linux 原生 CI、真实麦克风/剪贴板验收；RSA 无上游修复版本及 bincode/ttf-parser 停止维护提示不由本次更新消除。

## 2026-10-16 14:44 +0800 X11 cookie 与本机启动的隔离边界

- 时间：2026-10-16 14:44 +0800
- 检索问题：其他远端进程能否触发当前 SSH 的 X11 通道，以及如何防止错误 cookie 在被拒绝前启动本机 X server？
- 检索原因：用户报告未使用 X11 时软件启动，提出服务器其他用户请求触发的可能性并要求隔离。
- 来源列表：[RFC 4254 §6.3](https://datatracker.ietf.org/doc/html/rfc4254#section-6.3)、[OpenSSH clientloop.c](https://github.com/openssh/openssh-portable/blob/master/clientloop.c)、[OpenSSH channels.c](https://github.com/openssh/openssh-portable/blob/master/channels.c)、[sshd_config X11UseLocalhost](https://man.openbsd.org/sshd_config#X11UseLocalhost)、[XQuartz FAQ](https://www.xquartz.org/FAQs.html)、[Apple launchd socket activation](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingLaunchdJobs.html)；本机 x11 transport、两次拒绝日志及 XQuartz launch agent 只读核对。
- 关键结论：X11 转发不是广播；进程连接当前会话的服务器 DISPLAY 代理端口后，sshd 转为所属 SSH 的 X11 channel，再由客户端校验 cookie。来源 IP/port 不能证明 UID/PID，loopback 不等于按用户隔离。OpenSSH 也先连接本机 display 再校验 cookie，RFC 未强制这一先后；launchd socket 连接可启动 XQuartz，因此只关闭显式 launch 不足以阻止副作用。Untrusted 需要在请求前生成本机受限授权，不能照搬 trusted 的全部惰性准备。
- 对实施计划的影响：XI2 在 SSH channel 确认后先限时/限长读取并核验当前连接 cookie，通过前不做任何本机准备；拒绝只关闭该 relay。XI3 用假本机 peer 和注入准备步骤验证顺序、流完整性及取消；保留 untrusted 预授权与到期检查。
- 未解决问题：无法从现有日志识别触发者，也不能保证阻止持有正确 cookie 的合法后台程序；真实 XQuartz 启动行为与 Windows/Linux 原生链路需用户/CI 验收，服务器 UID 级隔离需要管理员边界。

## 2026-11-02 持续 TUI 跨帧光标合并

- 时间：2026-11-02 11:04 +0800
- 检索问题：无显式同步边界的持续重绘如何减少临时光标呈现，同时保留延迟上限？
- 检索原因：用户要求先调研，再修复已有持续重绘时序缺口。
- 来源列表：[st 参数](https://git.suckless.org/st/file/config.def.h.html)、[st 事件循环](https://git.suckless.org/st/file/x.c.html)、[kitty input_delay](https://sw.kovidgoyal.net/kitty/conf/#opt-kitty.input_delay)、[Contour 同步输出](https://contour-terminal.org/vt-extensions/synchronized-output/)；完整处理记录见 [方法调研](../benchmark-grounded-method-research/terminal-redraw-cursor/research.md)。
- 关键结论：静默等待需要硬期限；过早绘制可暴露部分更新。显式 2026 是独立语义，不能把光标显隐当作事务。未找到直接统一 benchmark，采用官方机制证据与本仓库确定性回归。
- 对实施计划的影响：R2 在每轮聚焦 pending 输出加入 nominal 一帧静默/两帧硬期限，继续遵守配置 FPS；每次新准入刷新单槽 pending 并合并旧 damage。参数为工程选择，parser/输入/协议应答不等待。
- 未解决问题：实际 TUI 和 transport 待用户补充；超过有限预算的非同步输出仍存在中间态边界，GUI 视觉由用户验收。

## 2026-11-06 macOS SFTP 目录 Promise 与标准落地边界

- 时间：2026-11-06 10:30 +0800
- 时间依据：Git commit d2e3be9 的入库时间；原检索事件具体时分未知，仅用于补齐历史格式。
- 检索问题：系统文件管理器的目录拖放是否应由 AppKit promise 负责目标路径，而由应用的 SFTP worker 负责实际递归传输；空目录和目标冲突如何处理？
- 检索原因：目录原生拖放已接入，但递归下载原先只在写入文件时创建父目录，会漏掉空目录；Promise 还需要防止远端类型变化与本地覆盖。
- 来源列表：Apple `NSFilePromiseProvider`/`NSFilePromiseProviderDelegate` API（系统 SDK）、现有 AxSSH `src/app/macos_file_drag.rs`、`src/sftp/transfer/discovery.rs` 与 `src/sftp/transfer/local.rs`。
- 关键结论：AppKit file promise 的 delegate 只应接收目标 URL 并异步完成 promise；网络传输和文件落盘必须由应用 worker 控制。目录目标应在 discovery 确认远端目录并成功打开后再创建；本地创建使用 `create_dir`/`symlink_metadata`/canonical 边界，首次传输拒绝同名最终目录，重连重放可复用已创建的真实目录；远端目录变成普通文件必须失败。
- 对实施计划的影响：在 `local.rs` 增加可复用的目录目标创建 helper，discovery 为根和每个嵌套目录调用；为空目录、嵌套空目录、已有目标和类型变化增加回归；不让 AppKit delegate 直接访问文件系统，不引入第二套 SFTP 实现。
- 未解决问题：Finder 实际拖放、取消、同名目录、断线重连和其它平台原生 CI 仍需目标平台人工验收。

## 2026-11-09 10:04 +0800 macOS CI runner 退役诊断

- 时间：2026-11-09 10:04 +0800
- 检索问题：为何两个 macOS CI job 自动取消，是否与 10 GB 缓存配额有关？
- 检索原因：用户澄清是运行时自动取消，需要依据真实运行错误定位。
- 来源列表：[CI #153](https://github.com/xinalbert/ax_ssh/actions/runs/42431769062)、[Intel target job](https://github.com/xinalbert/ax_ssh/actions/runs/42431769062/job/128582031694)、[ARM64 target job](https://github.com/xinalbert/ax_ssh/actions/runs/42431769062/job/128582031758)、[GitHub macOS 14 退役公告](https://github.blog/changelog/2026-10-01-github-actions-macos-14-runner-image-retirement/)、[官方 runner 标签](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)、[缓存淘汰策略](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manage-caches)。
- 关键结论：2026-11-08 的两个 job 都提示 macos-14-arm64-us-default 配置不受支持；macos-14 已在 11 月 2 日退役。官方 macos-15 是受支持的 ARM64 标签；此配置错误与缓存上限不同，缓存满时 GitHub 按淘汰策略删除旧条目。
- 对实施计划的影响：仅将 CI/Release 五处 macos-14 更新为 macos-15，维持五 target、ARM64 原生测试、Intel 交叉编译、Universal 打包和原缓存。撤销此前误解导致的移除 macOS/cache 策略调整。
- 未解决问题：完整日志需 GitHub 登录；缓存 API 限流未取得大小。真实新 runner、远端构建及发行打包需变更推送后验证，旧提交重跑不会使用本地修复。


## 2026-11-09 14:35 +0800 Linux Skia C++20 编译器边界

- 时间：2026-11-09 14:35 +0800
- 检索问题：Skia 0.153.3 的 PDF/ranges 编译错误如何修复，同时保留 Ubuntu 22.04 的运行环境基线？
- 检索原因：Release 两个 Linux 架构构建失败，用户要求修复；不应从错误尾部推断为 GCC 12 标准库本身不支持 ranges。
- 来源列表：[失败 Release](https://github.com/xinalbert/ax_ssh/actions/runs/42569322308)、[Skia 构建要求](https://skia.org/docs/user/build/)、[Clang C++ 支持表](https://clang.llvm.org/cxx_status.html)、[LLVM 官方软件源](https://apt.llvm.org/)、[Jammy LLVM 21 Release 索引](https://apt.llvm.org/jammy/dists/llvm-toolchain-jammy-21/Release)、[rust-cache 环境指纹](https://github.com/Swatinem/rust-cache/blob/v2/src/config.ts)；锁定 skia-bindings 0.153.3 的 build_support/skia/config.rs 与 skia/src/pdf/SkPDFTag.cpp；本机 Ubuntu 22.04 ARM64 容器。
- 关键结论：Skia 文档要求 C++20 并给出 Clang 21；聚合圆括号初始化 P0960R3 从 Clang 16 支持。Clang 14 + GCC 12 头文件对实际 SkPDFTag.cpp 产生 6 个错误，首条为第 146 行 optional.emplace(ci, ci)，包括用户提供的第 488 行 ranges::reverse 错误；相同头文件、源码和 -std=c++20 -O3 -DNDEBUG -DSK_RELEASE -I. -c 参数换 Clang 21.1.8 后成功生成 AArch64 object。实际执行新 action 后工具链和 libclang 安装/选择正常，glibc 仍为 2.35；LLVM Jammy 21 索引提供 amd64/arm64。rust-cache 默认已识别 CC/CXX，额外纳入 CLANGCC/CLANGCXX/CLANG_PATH/LIBCLANG_PATH，并确保恢复前设置。
- 对实施计划的影响：所有 Linux Cargo 入口共用显式 Clang 21/libclang 配置及系统 GCC 12 标准库，不升级 runner 或删除渲染器；覆盖普通 CI、coverage、MSRV、Release preflight 与正式构建。已有 2026-11-09 tag 不包含该修复，不能通过移动或复用来发布。
- 补充源码核对：clang-sys 1.9.1 的 Clang::find 优先使用 CLANG_PATH；bindgen 0.72.1 通过它发现 include paths，因此额外显式指定 CLANG_PATH，避免 LLVM 14 的默认发现路径混入。
- 未解决问题：完整远端 job 日志 API 要求认证，因此远端精确 Clang 版本与为何进入 source build 尚未取得；本次完整复现限 ARM64 的失败编译单元，并未声称整个 Linux Cargo/Skia、x86_64 或多平台发行打包通过。

## 2026-11-10 Windows ARM64 原生构建支持

- 时间：2026-11-10 12:35 +0800
- 检索问题：是否可以加入原生 Windows ARM64 CI/Release，锁定 SSH/图形依赖需要哪些工具？
- 检索原因：用户要求增加 Windows ARM，同时已有 Windows 字体行为测试超时。
- 来源列表：[GitHub ARM64 runner 正式可用公告](https://github.blog/changelog/2025-08-07-arm64-hosted-runners-for-public-repositories-are-now-generally-available/)、[当前 Windows 11 ARM64/VS 2026 软件清单](https://github.com/actions/runner-images/blob/main/images/windows/Windows11-VS2026-Arm64-Readme.md)、[Rust Windows MSVC 平台说明](https://doc.rust-lang.org/stable/rustc/platform-support/windows-msvc.html)、[rust-skia 支持目标](https://github.com/rust-skia/rust-skia)、[Microsoft 开发 Shell](https://learn.microsoft.com/en-us/visualstudio/ide/reference/command-prompt-powershell?view=visualstudio)；Cargo.lock 和本机锁定 aws-lc-sys 0.47.0 / skia-bindings 0.153.3 构建源码。
- 关键结论：windows-11-arm 为原生 ARM64 runner，目标为 aarch64-pc-windows-msvc。AWS-LC 的 ARM64 MSVC 构建要求 clang-cl；Skia 支持该目标，但本版本自动 VC 路径只含 VS 2019/2022，需通过 VCINSTALLDIR 显式提供当前 VS 路径。runner 含原生 ARM64 LLVM 和 VC 组件；Skia 0.153.3 已有匹配 ARM64 D3D/GL 特性的预编译资源，无须改变应用依赖。共用 action 初始化开发 Shell 并保留 SDK/头文件/库/工具路径，避免仅设置 VCINSTALLDIR 后让 C/C++ 自动发现误判环境完整。字体现有流程把自带字体注册阻塞在全系统扫描之后；确定性阻塞扫描可在 macOS 复现相同超时，但不能据此断言 Windows 原始失败只有这一原因。
- 对实施计划的影响：W2 增加原生 CI 四项门禁与 ARM64 ZIP，CI/Release 共用工具环境；自带字体 UI 注册成功后才继续扫描并应用系统回退。W3 保留原生 Windows CI/GUI 验证的限制。
- 未解决问题：Windows ARM64 的实际构建、链接、全量测试与 GUI 尚需原生 CI 和 Windows 设备验证。

## 2026-11-10 三平台保存密码授权与标准流程

- 时间：2026-11-10 15:07 +0800
- 检索问题：AxSSH 密码框与系统授权框为何会先后出现，其他平台是否存在同样问题？
- 检索原因：用户要求核对标准做法并修复跨平台重复输入体验。
- 来源列表：[Apple Keychain 流程](https://developer.apple.com/documentation/security/using-the-keychain-to-manage-user-secrets)、[Microsoft CredReadW](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credreadw)、[Secret Service 提示规范](https://specifications.freedesktop.org/secret-service/latest/prompts.html)、[Transmit 认证顺序](https://help.panic.com/transmit/transmit5/sftp-authentication/)；锁定 Tokio 1.54.1 和 keyring 4.2.0 及三平台适配器源码。
- 关键结论：已有有效密码应读取后直接连接；首次密码与本机授权用途不同。Windows 当前适配器用 CredReadW 通用凭据，通常无额外授权框；Linux 服务负责解锁提示。Tokio 已运行的 blocking 任务不可取消，原读取硬超时会停止等待却留下系统请求；原错误分支把授权失败直接转成服务器密码提示。
- 对实施计划的影响：C1 使用软期限保留等待、lookup ID 和预期 profile 隔离旧结果；错误后保留凭据并显示选择，缺失才直接手动输入；C2 解释服务器密码与设备登录授权，保留系统安全边界。
- 未解决问题：原用户现场触发原因尚未实机复现；三平台原生系统授权、取消和真实 GUI 仍需目标平台验证，系统窗口不能通过 Tokio 硬取消。

## 2026-11-10 同一构建的钥匙串授权连续性

- 时间：2026-11-10 17:26 +0800
- 检索问题：没有正式证书，能否在重启同一版本后保留已允许的钥匙串访问？
- 检索原因：用户保留临时签名，并要求同一版本重启后记住授权。
- 来源列表：[Apple 钥匙串访问选项](https://support.apple.com/en-gb/guide/mac-help/kychn002/26/mac/26)、[Apple 代码签名 requirement](https://developer.apple.com/library/archive/documentation/Security/Conceptual/CodeSigningGuide/RequirementLang/RequirementLang.html)、[Apple 代码签名与钥匙串身份跟踪](https://developer.apple.com/library/archive/documentation/Security/Conceptual/CodeSigningGuide/AboutCS/AboutCS.html)；锁定 keyring 4.1.5、apple-native-keyring-store 1.0.2 和 security-framework 3.7.0 源码。
- 关键结论：Always Allow 由钥匙串保存针对具体条目的访问决定；Allow Once 只覆盖当前请求。ad-hoc 签名仅识别一个具体程序，默认 requirement 包含代码 hash，因此只保留固定 bundle ID 并不保证重新编译后延续授权。当前只读路径没有重建凭据，系统 adapter 修改密码时原位更新条目；无需新增应用授权标记或修改系统 ACL。
- 对实施计划的影响：K1 让本机打包和三类 Release 包共用完整 bundle 临时签名入口；用原生 codesign 验证复制、重复签名和代码改变的身份边界。K2 按 macOS 平台展示“始终允许”操作指引。K3 明确同一版本指同一实际构建，升级或重新编译仍可能再授权。
- 未解决问题：真实钥匙串的系统窗口、用户选择及重启后的读取仍需用户实机验证；签名测试不读取用户凭据或更改系统授权。

## 2026-11-11 RustSec 审计的 GitHub Check 回写失败

- 时间：2026-11-11 16:08 +0800
- 检索问题：为什么审计已扫描依赖却立即失败，能否让 CI/Release 直接使用漏洞扫描退出码？
- 检索原因：用户发现推送后的 CI 提前失败并要求修改 workflow。
- 来源列表：[失败 CI](https://github.com/xinalbert/ax_ssh/actions/runs/42982775517/job/130396833418)、[同 commit Release](https://github.com/xinalbert/ax_ssh/actions/runs/42982855201)、[锁定 audit-check reporter](https://github.com/rustsec/audit-check/blob/858dc40f52ca2b8570b7a997c1c4e35c6fc9a432/src/reporter.ts)、[锁定 Check API helper](https://github.com/clechasseur/rs-actions-core/blob/v3.0.5/src/checks.ts)、[固定安装器文档](https://github.com/taiki-e/install-action/blob/cfdb7ed4ccc7c7dce37759eae89dc5674b469b39/README.md)、[支持工具清单](https://github.com/taiki-e/install-action/blob/cfdb7ed4ccc7c7dce37759eae89dc5674b469b39/TOOLS.md)；本机 cargo-audit 0.22.2 的 CLI 帮助及实际退出码。
- 关键结论：失败 annotation 为更新 Check 时返回 Not Found，job 原已有 checks: write；reporter 会额外创建/更新 Security audit Check，并把 API 失败作为 action 失败。6 条 unmaintained 警告本身不是漏洞失败。同 commit Release audit 成功，且其开始晚于失败 CI audit 结束，不能归因为两次审计同时更新。本机直接 CLI 保留唯一 RSA 例外时退出 0、输出同样 6 条警告；不传例外并复用已更新数据库时检出 RUSTSEC-2023-0071，退出 1。
- 对实施计划的影响：CI/Release 一致使用固定 SHA 的 install-action v2.90.3 安装 cargo-audit 0.22.2，禁止 fallback、保留默认下载校验，直接审计 Cargo.lock 并移除 Check 写权限；保留漏洞失败、联网失败和现有 RSA 例外，发布构建仍依赖 audit 成功。
- 未解决问题：GitHub 404 的具体服务端原因未证明；公共 API 后续请求受未认证限流影响。新 workflow 的 Ubuntu 执行需推送后验证，本机通过不替代远端运行；已有 tag/run 不会使用本地修改。

## 2026-11-12 Xming/VcXsrv 非默认位置与 XLaunch 配置

- 时间：2026-11-12 09:08 +0800
- 检索问题：如何保留非默认安装位置的 provider 参数，并读取 .xlaunch 的显示号和服务器设置？
- 检索原因：用户要求修复 Xming 路径被忽略、Custom 丢失启动参数及不能加载 .xlaunch 的限制。
- 来源列表：[VcXsrv 官方使用说明](https://sourceforge.net/p/vcxsrv/wiki/Using%20VcXsrv%20Windows%20X%20Server/)、[上游配置读写](https://github.com/marchaesen/vcxsrv/blob/master/xorg-server/hw/xwin/xlaunch/config.cc)、[上游启动实现](https://github.com/marchaesen/vcxsrv/blob/master/xorg-server/hw/xwin/xlaunch/main.cc)、[Windows C 参数引号规则](https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments?view=msvc-170)。
- 关键结论：XLaunch 保存 XML，包含 WindowMode、ClientMode、Display、Clipboard、ClipboardPrimary、Wgl、DisableAC、ExtraParams；它除启动服务器外，还能启动本地/远端程序。Display=-1 采用自动显示号。直接运行 XLaunch -run 会让 AxSSH 无法可靠获取自动显示号，因此读取本机服务器字段并构造独立参数更符合现有 endpoint/信任所有权。
- 对实施计划的影响：增加独立 windows_app_path 与 xlaunch_config_path，保留旧 Custom 字段；明确选择 Xming/VcXsrv 才应用覆盖。只接受 NoClient 配置，固定显示号参与候选，自动显示号在启动前选择；附加参数按 Windows C 规则解析，无 shell，no-auth 仍需显式选择。XML parser 复用锁文件中已有 roxmltree 0.21.2，无版本升级。
- 未解决问题：Xming 官网本次返回 502；依据共享格式及上游 VcXsrv 实现，Xming 的不同版本和 Windows 原生启动仍需实机验证。本机配置解析/参数测试不替代 GUI 或真实 X server 验收。

## 2026-11-19 Windows 拖窗状态卡死与边缘缩放守卫

- 时间：2026-11-19 17:32 +0800
- 检索问题：Windows 上窗口拖动为何整体失效且必须重启应用才恢复，锁定依赖内的边缘缩放路径能否预防？
- 检索原因：用户实机报告 Windows 菜单栏拖不动、重启恢复；需核对上游已知缺陷与锁定 winit/vendor 源码，再决定 vendor 补丁守卫范围。
- 来源列表：[winit issue 4821](https://github.com/rust-windowing/winit/issues/4821)、[winit PR 4825](https://github.com/rust-windowing/winit/pull/4825)（由主控已读，本轮未重复检索，PR 是否合入/发布不作确定）；锁定 winit 0.30.13 源码 `src/platform_impl/windows/window.rs:492-528` 与 `src/platform_impl/windows/event_loop.rs:1207-1216`；`vendor/i-slint-backend-winit/drag_resize_window.rs:13` 与 `winitwindowadapter.rs:1257-1306`。
- 关键结论：issue 4821 记录 winit 0.30.x Windows backend 的 `dragging` 标志只在 `WM_EXITSIZEMOVE` 复位，错过该通知后 `drag_window`/`drag_resize_window` 持续早退，进程内窗口拖动直到重启前失效；PR 4825 是上游修复方向，其合入与发布状态未确认。本地 vendor backend 的 `!is_decorated() && is_resizable()` 条件在窗口最大化/全屏时仍缓存缩放方向并在 press 时吞掉按下调用 `drag_resize_window`，属于 vendor 层可守卫的已知触发路径。
- 对实施计划的影响：W1 在 `vendor/i-slint-backend-winit/` 补丁边界内加入最大化/全屏守卫，并要求 cursor-move 与 press 两侧双重校验方向；macOS/Linux 与正常状态行为不变。守卫定义为已知触发路径预防，不声明覆盖用户现象的全部根因，也不治愈已卡死进程。
- 未解决问题：用户环境具体在哪一 OS 版本/窗口状态下错过 `WM_EXITSIZEMOVE` 未实机复现；PR 4825 的最终状态与将随哪个 winit 版本发布未确认；Windows 实机验证必须由用户设备与原生 CI 完成。

## 2026-11-26 SOCKS5、远程 TCP 和 StreamLocal 转发

- 时间：2026-11-26 09:45 +0800
- 检索问题：锁定 russh 的远程转发回调、StreamLocal 扩展和 SOCKS5 CONNECT 是否能在当前 SSH worker 中有界实现？
- 检索原因：用户要求继续支持 -D、-R 和 Unix socket 转发。
- 来源列表：[RFC 4254](https://www.rfc-editor.org/rfc/rfc4254)、[RFC 1928](https://www.rfc-editor.org/rfc/rfc1928)、[OpenSSH StreamLocal](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)、[OpenSSH sshd_config](https://man.openbsd.org/sshd_config)及本机锁定的 russh 源码。
- 关键结论：tcpip-forward 端口为 0 时服务端返回实际端口，远程连接使用 forwarded-tcpip。StreamLocal 使用 direct-streamlocal@openssh.com、forwarded-streamlocal@openssh.com 和对应全局请求。SOCKS5 仅启用无认证 TCP CONNECT，地址支持 IPv4、IPv6 和域名。
- 对实施计划的影响：监听、规则、入站通道和取消操作全部归 terminal worker，remote handler 只接受已登记规则。TCP 远端规则要求 loopback address 和 origin，Unix 本地 listener 检查 owner-only parent 和文件 identity。
- 未解决问题：真实 OpenSSH server 的 GatewayPorts、AllowTcpForwarding、AllowStreamLocalForwarding 策略和 GUI 原生操作仍待实机验收。


## 2026-11-27 SFTP 字节级续传语义

- 时间：2026-11-27 13:05 +0800
- 检索问题：OpenSSH `sftp -a` 的续传假设以及 AxSSH 如何实现安全的偏移恢复。
- 检索原因：P2 要求补充失败传输的字节级续传、内容校验和应用重启恢复。
- 来源列表：
  - [OpenBSD sftp manual](https://man.openbsd.org/sftp.1#-a)
  - [OpenSSH protocol extensions](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)
- 关键结论：OpenSSH `-a` 会尝试从已有部分或完整文件继续，但假设已有内容与源内容一致，内容不同可能产生损坏结果。AxSSH 因此保留自有部分文件身份，记录连续确认 offset，并在恢复前读回远端或本地前缀计算 SHA-256。`fsync@openssh.com` 可用于服务端文件句柄同步，但普通续传不依赖该扩展。
- 对实施计划的影响：R1 先实现下载断点和前缀验证，R2 复用同一任务的远端临时文件并截去未确认尾部，R3 使用私有 checkpoint 目录在应用启动后提供恢复行。远端 rename 回复不确定时进入人工检查。
- 未解决问题：真实 OpenSSH daemon、断网时系统文件锁行为及 GUI 文案需要人工验收。

## 2026-11-27 终端协议兼容性 base 参考

- 时间：2026-11-27 14:34 +0800
- 检索问题：当前工作区对 CSI/SGR、DEC VT、XTerm Control Sequences、OSC 与 Unicode 的实际覆盖范围，以及 parser 识别和应用端到端支持的差别。
- 检索原因：用户要求将本次逐项核对结果放入 base 计划，供后续模型参考，并明确先别施工。
- 来源列表：[base 计划的 S1–S9 来源表](notes/base/plan.md#标准与上游来源)，包括 xterm、固定 VTE/Alacritty crate、OSC 8/厂商扩展及 UAX 29/11/9；[E1–E7 源码入口](notes/base/plan.md#源码与所有权入口)为当时工作区的实现与已有测试。
- 关键结论：常用 VT/ANSI 和部分 xterm 扩展已接通，但 SGR 21 为取消粗体而非 xterm 双下划线，备用屏 47/1047/1048 未分派，DCS/图形/8 位 C1 不完整。OSC 的颜色查询同批时序、剪贴板参数和链接 id 存在边界；其中时序问题仅为静态推导。Unicode 支持 UTF-8/中文双格/零宽附着，Emoji 排字合并不改变按码点累计的格宽；已有测试将 👩‍💻 记作 4 格，不能宣称完整字素/Bidi 合规。策略限制与语义差异分开记录。
- 对实施计划的影响：新增 [base 计划](notes/base/plan.md)，B0 仅文档归档完成，B1–B7 均 pending、暂缓开工；当前 SFTP 目标和活动步骤不变，不创建 Worker。
- 未解决问题：没有本次运行的协议专项、vttest、UAX 一致性、真实 transport/GUI 或跨平台验收；未来用户授权后先重读锁文件与源码、复现差异并决定支持范围，不自动补齐所有历史或厂商指令。

## 2026-11-27 P0 基础终端范围与完成判定

- 时间：2026-11-27 17:46 +0800
- 检索问题：UTF-8/Unicode、C0/ESC、CSI、SGR、光标、屏幕、16 色、滚动如何依据 ECMA-48、DEC VT、xterm 和 Unicode 定义可验收的 P0，而不是以 B 阶段完成推断全面兼容。
- 检索原因：用户确认这些类别尚未全部完成后，要求根据项目和各标准写入计划；本次授权仅文档。
- 来源列表：[ECMA-48 第 5 版官方说明](https://ecma-international.org/publications-and-standards/standards/ecma-48/)、[DEC VT100 User Guide 第 3 章原手册转录](https://vt100.net/docs/vt100-ug/chapter3.html)、[xterm](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)、[RFC 3629](https://www.rfc-editor.org/rfc/rfc3629)、[UAX #29](https://www.unicode.org/reports/tr29/)、[UAX #11](https://www.unicode.org/reports/tr11/)、[UAX #9](https://www.unicode.org/reports/tr9/)、[VTTEST](https://invisible-island.net/vttest/)，以及当前 `src/terminal/`、本地 VTE/Alacritty 补丁与 base B7/B8 记录。DEC 页面在网页工具中不支持 XHTML，本次通过标准库读取原页面正文核对。
- 关键结论：ECMA-48 允许按用途选择子集，但支持范围和偏离必须明示；DEC VT 应具体到功能/型号，VT100 手册将文字闪烁列入基本属性。当前 SGR 21/LNM/1048/OSC 时序及宽字符修复已记录，但文字闪烁、部分屏幕模式、完整字素/Bidi 仍有缺口。UTF-8、字符宽度表、字素分段和双向布局不能互相代替；已有总测试数、交叉构建或旧 B 阶段完成都不能证明 P0 整体验收。
- 对实施计划的影响：base 新增 P0 八类当前判断、建议必选检查、范围待决定项、证据格式和关闭条件；新增 pending 的 P0A–P0J。保留 B0–B8 历史状态与 B7 人工验收待办，不实施功能、不自动扩大远程权限。
- 未解决问题：P0 的最终支持清单及字素/宽度/Bidi 目标仍待冻结；本次未运行新增协议或一致性用例，真实 SSH、vttest、UAX、原生平台及用户 GUI 验收仍待完成。

## 2026-11-28 P0 文字闪烁与备用屏语义

- 时间：2026-11-28 00:00 +0800
- 检索问题：SGR 5/25 和 DEC 47/1047/1049 的具体语义。
- 检索原因：实施必须区分文字属性、保留备用屏和清除/保存恢复，不能复用 1049 冒充所有模式。
- 来源列表：[XTerm Control Sequences patch 411](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)，SGR、DECSET/DECRST 和 Alternate Screen Buffer 节。
- 关键结论：SGR 闪烁是文字属性；1047 退出清理备用屏，47 保留内容，1049 另有进入清理及保存恢复行为。
- 对实施计划的影响：冻结字节场景并扩展当前锁定网格/呈现路径，不增加 UI 框架、传输权限或外部依赖。
- 未解决问题：真实 TUI/vttest、用户视觉和其他原生平台需后续独立验收；完整 Unicode 仍未完成。

## 2026-11-28 DECSC 状态与 CPR 原点

- 时间：2026-11-28 00:00 +0800
- 检索问题：保存/恢复光标是否包括模式与字符集；原点开启时查询坐标应采用何种边界。
- 检索原因：新增原点/保存联动用例复现只保存位置/格模板的缺口。
- 来源列表：[DEC VT510 DECSC](https://vt100.net/docs/vt510-rm/DECSC.html)、[DEC VT510 DSR-CPR](https://vt100.net/docs/vt510-rm/DSR-CPR.html)、[XTerm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)。
- 关键结论：DECSC 保存位置、文字属性、活动字符集、自动换行和原点模式。原点/上下边界影响定位，查询需与后续定位一致。
- 对实施计划的影响：补主/备用屏各自的保存模式状态，DSR 回归以原点相对坐标验证。
- 未解决问题：完整 G2/G3/GR/保护属性不在当前已实现字符集范围；不声明完整 VT510。

## 2026-11-28 DECSCNM 与 DECSTR 范围

- 时间：2026-11-28 00:00 +0800
- 检索问题：反显的颜色范围和软重置应恢复/保留的状态。
- 检索原因：P0F 继续实施 D13/D15，需区分屏幕呈现与格数据、软重置与 RIS。
- 来源列表：[DEC VT510 DECSCNM](https://vt100.net/docs/vt510-rm/DECSCNM.html)、[DEC VT510 DECSTR 表 5–9](https://vt100.net/docs/vt510-rm/DECSTR.html)、[xterm 411 源归档](https://invisible-island.net/archives/xterm/xterm-411.tgz) 的 util.c ReverseVideo 与 charproc.c ReallyReset、[XTerm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)。
- 关键结论：反显不改页内数据；xterm 交换默认色及 ANSI 0/7、8/15。DECSTR 的模式/字符集/SGR/保存槽有明确恢复表；xterm 的软重置恢复初始自动换行，并保留屏幕/历史、活动缓冲和其余无关协商。
- 对实施计划的影响：按已实现模式选择 xterm 子集、记录自动换行差异；以只读投影处理反显，逻辑 OSC 调色板不交换，不扩远程权限。
- 未解决问题：完整 DEC 字符集/保护属性尚未实现；其它屏幕模式及原生 GUI/真实 SSH 验收仍保留。

## 2026-11-28 DECLRMM 与 DECSLRM

- 时间：2026-11-28 00:00 +0800
- 检索问题：左右边界的启停、默认/无效参数、ANSI 保存光标歧义，以及与原点/编辑/滚动的组合。
- 检索原因：用户继续授权 P0F，需要核对行为后实施矩形操作。
- 来源列表：[DEC DECSLRM](https://vt100.net/docs/vt510-rm/DECSLRM.html)、[DEC DECLRMM](https://vt100.net/docs/vt510-rm/DECLRMM.html)、[xterm 411 源归档](https://invisible-island.net/archives/xterm/xterm-411.tgz) 的 charproc.c、cursor.c、util.c 和 tabs.c。
- 关键结论：至少两列，模式关闭后恢复全页左右边界；`CSI s` 在关闭模式且只有默认参数时保存光标。DECOM 影响两维绝对坐标，普通相对移动不应重复偏移。插删字符只操作左右边界内，EL/ED/ECH 仍使用物理边界；DECSTR 重置左右边界模式。
- 对实施计划的影响：增加 core 私有矩形模块；窄滚动不进入整行历史，修复被切中的宽字符，矩形换行保持物理行复制/重排；复用现有 snapshot 与有界应答，不扩权限或 UI 合约。
- 未解决问题：80/132 列、双高/双宽、完整字素/Bidi、外部 vttest 和原生 GUI/真实 SSH 验收继续保留。

## 2026-11-28 DEC 双尺寸行

- 时间：2026-11-28 00:00 +0800
- 检索问题：双宽和双高上下半是否共享内容、影响哪些坐标，以及和左右边界的关系。
- 检索原因：P0F 实施 ESC #3/#4/#5/#6 必须同时定义网格容量、行生命周期和呈现。
- 来源列表：[DEC DECDWL](https://vt100.net/docs/vt510-rm/DECDWL.html)、[DECDHL](https://vt100.net/docs/vt510-rm/DECDHL.html)、[DECSWL](https://vt100.net/docs/vt510-rm/DECSWL.html)、[xterm 411 源归档](https://invisible-island.net/archives/xterm/xterm-411.tgz) doublechr.c/charproc.c；联网工具未返回文档，改用 HTTPS 读取原始 DEC 页面和此前已核对的上游归档。
- 关键结论：单宽转双宽时丢弃右半文字，新行单宽；双高顶部/底部各占一个独立物理行，需要远端自行重复字符。xterm 在左右边界模式开启时忽略双尺寸行请求。
- 对实施计划的影响：新增行级元数据，禁止双尺寸行 reflow，所有逻辑列与可见行度量保持一致，采用标准 Slint transform 和裁剪，无 GUI 截图验收。
- 未解决问题：完整 VT 型号、字素/Bidi、真实 SSH/vttest 与原生 GUI 验收仍未完成。

## 2026-11-29 D23 私有模式保存与恢复

- 时间：2026-11-29 00:00 +0800
- 检索问题：XTSAVE/XTRESTORE 的保存深度、别名和恢复副作用。
- 检索原因：确定与现有 DEC 模式切换和扩展鼠标状态的接合方式。
- 来源列表：[XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)、[xterm 411 charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/xterm-411/charproc.c) 的 savemodes 与 restoremodes。
- 关键结论：每个支持的模式状态用单层槽，多参数按顺序处理。47/1047/1049 共享活动缓冲槽，恢复时切换缓冲。1000/1002/1003 和 1005/1006/1015/1016 各共享相应组的槽。原点模式恢复后归位，1048 调用现有光标保存/恢复。
- 对实施计划的影响：按 AxSSH 已支持模式选定子集。保留 AxSSH 的鼠标像素选择与固定页宽行为，明确无保存值和数据生命周期策略。
- 未解决问题：其余 P0F 屏幕扩展和外部原生验收待后续处理。

## 2026-11-29 D14 VT52 兼容模式

- 时间：2026-11-29 00:00 +0800
- 检索问题：VT100 软件兼容模式的进出命令、地址边界、应答及按键。
- 检索原因：将 D14 接入 AxSSH 的 ANSI/VTE、网格和实际终端输入。
- 来源列表：[DEC VT100 User Guide 第 3 章](https://vt100.net/docs/vt100-ug/chapter3.html#S3.3.5)、[xterm VT52 Mode](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h3-VT52-Mode)、[xterm 411 charproc.c](https://github.com/ThomasDickey/xterm-snapshots/blob/xterm-411/charproc.c)。
- 关键结论：DECANM reset 进入，ESC < 返回。ESC Y 接收两个加 32 的坐标字节，VT100 兼容身份回复 ESC / Z。xterm 的模拟模式保留超界坐标对应的轴，方向键与 PF 键使用 ESC 前缀。
- 对实施计划的影响：采用当前网格尺寸与 VT100 兼容图形字符，对暂停的 ANSI 状态做显式恢复。把物理小键盘映射留在现有输入策略。
- 未解决问题：原生 GUI、真实 SSH 和 vttest 仍属外部验收。

## 2026-11-29 D20 DEC 矩形编辑

- 时间：2026-11-29 00:00 +0800
- 检索问题：DECCRA、DECFRA、DECERA 与 DECSERA 的默认值、属性和 DECOM 坐标。
- 检索原因：冻结活动页范围并补齐 P0F。
- 来源列表：[DEC DECCRA](https://vt100.net/docs/vt510-rm/DECCRA.html)、[DEC DECFRA](https://vt100.net/docs/vt510-rm/DECFRA.html)、[DEC DECERA](https://vt100.net/docs/vt510-rm/DECERA.html)、[DEC DECSERA](https://vt100.net/docs/vt510-rm/DECSERA.html)、[xterm 411 screen.c](https://github.com/ThomasDickey/xterm-snapshots/blob/xterm-411/screen.c)。
- 关键结论：四种操作维持活动光标位置和目标行尺寸。源复制保留字符与属性，选择性擦除保留保护字符和原视觉属性。DECOM 偏移原点，xterm 的矩形坐标最终按物理页裁切。
- 对实施计划的影响：固定活动页，定义双格原子处理和窄行裁切。本轮覆盖复制、填充与擦除。
- 未解决问题：矩形属性变更及校验和可按单列指令另行评估。原生 GUI、真实 SSH 与 vttest 等待外部验收。

## 2026-11-30 P1 交互式工具补齐依据

- 时间：2026-11-30 00:00 +0800
- 检索问题：Kitty 键盘协商、xterm modifyOtherKeys、PTY Raw Mode 与 ConPTY 的契约。
- 检索原因：确定缺失功能的实施顺序、状态归属及平台验收。
- 来源列表：[Kitty 键盘协议](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)、[xterm 修饰键](https://invisible-island.net/xterm/modified-keys.html)、[RFC 4254 §6.2 与 §8](https://datatracker.ietf.org/doc/html/rfc4254#section-6.2)、[termios(3)](https://man7.org/linux/man-pages/man3/termios.3.html)、[Microsoft ConPTY](https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session)。
- 关键结论：Kitty 用逐项 flags 协商能力。repeat/release、全键编码与关联文本各有对应条件。modifyOtherKeys 独立协商并有自己的编码格式。Unix Raw Mode 涉及行规程、回显、信号和输入输出处理。SSH 的 PTY 申请带初始终端模式，远端程序可改变会话内的 TTY。ConPTY 使用 Windows 控制台及独立输入输出通道。
- 对实施计划的影响：先接通 Kitty 模式和事件，再实施 xterm 模式。Raw Mode 先验证程序控制与字节往返。ConPTY 与渲染沿用现有后端并补原生验收。
- 未解决问题：当前键盘栈满分支误访问标题栈，需要在启用 Kitty 前复现并修复。平台事件及 Raw Mode 的真实 SSH/ConPTY 验收留在 P1。

## 2026-11-30 P1 键盘协议实现复核

- 时间：2026-11-30 00:00 +0800
- 检索问题：Kitty 设置与栈的关系、事件布局、xterm 模式查询与默认修饰键格式。
- 检索原因：确定切屏及 pop 后状态、修饰键编码和同键对照样本。
- 来源列表：[Kitty 键盘协议](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)、[Kitty screen.c](https://github.com/kovidgoyal/kitty/blob/master/kitty/screen.c)、[xterm 控制序列](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)、[xterm 修饰键](https://invisible-island.net/xterm/modified-keys.html)、[xterm input.c](https://github.com/ThomasDickey/xterm-snapshots/blob/master/input.c)。
- 关键结论：Kitty 直接设置更新当前栈顶，主屏和备用屏分别维护状态。已经没有已知物理键的提交使用键码 0。xterm 通过 CSI ? 4 m 查询 modifyOtherKeys，传统按键格式为 CSI 27 ; modifiers ; code ~。
- 对实施计划的影响：按当前生效状态返回 Kitty flags，xterm 状态后备，使用当前会话已有的有界请求与应答通路。
- 未解决问题：独立窗口、键盘布局、输入法与软件/Skia 实际平台表现仍需要各原生平台验收。

## 2026-11-30 CI 严格 Clippy 与 RustSec 审计

- 时间：2026-11-30 06:44 +0800
- 检索问题：CI #183 的严格 Clippy 和 RustSec 审计失败是否可在本机复现。
- 检索原因：跨平台测试步骤被跳过，阻塞 P0/P1 原生验收。
- 来源列表：[CI #183](https://github.com/xinalbert/ax_ssh/actions/runs/46318472245)、[Rust 1.100.1 发布说明](https://doc.rust-lang.org/stable/releases.html#version-11001-2026-11-27)、[RustSec 公告库快照](https://github.com/RustSec/advisory-db/blob/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc/crates/curve25519-dalek/RUSTSEC-2026-0620.md)、[Curve25519-dalek Cargo 索引](https://index.crates.io/cu/rv/curve25519-dalek)。
- 关键结论：Rust 1.100.1 的严格 Clippy 在 macOS ARM64 复现 16 色断言的两处 `needless_range_loop`。公告库快照 `05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc` 报告 `curve25519-dalek 5.0.0` 命中 RUSTSEC-2026-0620。`5.1.0` 提供修复且声明 Rust 1.85.0，满足项目 MSRV 1.92。
- 对实施计划的影响：按切片枚举保留 256 项颜色组合断言。SSH 传递依赖只调整 `curve25519-dalek` 的锁定版本。
- 未解决问题：目标平台 CI 与用户现场验收仍需要新构建的运行记录。

## 2026-11-30 P0I 分段与宽度数据复核

- 时间：2026-11-30 06:44 +0800
- 检索问题：现有锁定 Unicode 库能覆盖哪个官方分段版本，字符串格宽和码点累加有哪些差异。
- 检索原因：为 P0I 的网格实现冻结测试基线和样本。
- 来源列表：[UAX #29 Unicode 17](https://www.unicode.org/reports/tr29/tr29-47.html)、[分段样本 17.0.0](https://www.unicode.org/Public/17.0.0/ucd/auxiliary/GraphemeBreakTest.txt)、[分段样本 18.0.0](https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt)、[UAX #11 Unicode 18](https://www.unicode.org/reports/tr11/tr11-46.html)、[UAX #9](https://www.unicode.org/reports/tr9/)，以及锁定两个 Unicode crate 的源码和数据表。
- 关键结论：`unicode-segmentation 1.13.3` 的 17.0.0 分段表通过 766/766 条官方 17.0.0 样本，在 18.0.0 样本上通过 843/853。文件 SHA-256 分别为 `e2d134d2c52919bace503ebb6a551c1855fe1a1faec18478c78fff254a1793ec` 和 `b0cf047ee94485bbdc846de2b902f5f8a815f6b674f9d04223cddadd91c9df31`。`unicode-width 0.2.3` 的表为 18.0.0，字符串接口在 ZWJ、肤色、键帽和 VS16 样本上的格宽与当前逐码点累加不同。
- 对实施计划的影响：分开记录分段和格宽的数据版本。先验证网格续接、编辑、重排与复制，再验证 Bidi 的视觉映射。
- 未解决问题：库级分段样本已核对，终端网格行为、Bidi 和原生呈现仍待验证。

## 2026-11-30 P0I Unicode 18 双向算法探针

- 时间：2026-11-30 08:14 +0800
- 检索问题：锁定的 Bidi 算法能否配合 Unicode 18.0 字符属性通过官方 UAX #9 一致性集，终端需要怎样定义逻辑/视觉坐标。
- 检索原因：P0I 已接入字素和格宽策略，Bidi 仍缺官方数据证据及供后续终端映射实现遵循的坐标契约。
- 来源列表：[UAX #9 rev. 52](https://www.unicode.org/reports/tr9/tr9-52.html)、[Unicode 18.0 BidiTest](https://www.unicode.org/Public/18.0.0/ucd/BidiTest.txt)、[Unicode 18.0 BidiCharacterTest](https://www.unicode.org/Public/18.0.0/ucd/BidiCharacterTest.txt)、[BidiBrackets](https://www.unicode.org/Public/18.0.0/ucd/BidiBrackets.txt)、[BidiMirroring](https://www.unicode.org/Public/18.0.0/ucd/BidiMirroring.txt)、Terminal Working Group 草案的[段落](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/paragraphs.html)与[显示映射](https://terminal-wg.pages.freedesktop.org/bidi/recommendation/display-only.html)，以及锁定 crate 源码。
- 关键结论：Unicode 18 官方 BidiTest 的 770,241 个方向用例和 BidiCharacterTest 的 91,707 个码点用例均通过。后者使用应用的 ICU4X 适配器。Unicode 18 新增 U+2E62、U+2E63 配对。对照官方属性表，130 个配对字符的镜像字形均对应其配对字符，适配器对所有 Unicode 标量逐项核对括号类型与配对结果通过。
- 对实施计划的影响：`unicode-bidi 0.3.18` 执行 UBA，ICU4X `icu_properties 2.4.0` 提供 Unicode 18 类别、括号与镜像数据。UAX #9 先按段落解析，再逐行重排。采用草案的软换行续段与显示映射设计，显示光标和鼠标坐标经映射，编辑与复制沿用逻辑列。
- 未解决问题：官方测试集覆盖到 L2。Slint 原生字体成形、样式边界上的复杂文字连续排字、真实 TUI 与其他平台呈现仍待验收。

## 2026-12-01 P0I Unicode 18 字素边界差异核对

- 时间：2026-12-01 06:54 +0800
- 检索问题：Unicode 18 GraphemeBreakTest 中相对锁定 segmentation 版本的 10 条失败属于哪些字素边界规则。
- 检索原因：为当前 Unicode 17 网格续接策略补充版本差异分类，并挑选实际 Indic 连字进入 TerminalModel 回归。
- 来源列表：[Unicode 17 GraphemeBreakTest](https://www.unicode.org/Public/17.0.0/ucd/auxiliary/GraphemeBreakTest.txt)、[Unicode 18 GraphemeBreakTest](https://www.unicode.org/Public/18.0.0/ucd/auxiliary/GraphemeBreakTest.txt)、[UAX #29 rev. 47](https://www.unicode.org/reports/tr29/tr29-47.html)、[UAX #29 rev. 52](https://www.unicode.org/reports/tr29/tr29-52.html) 和锁定的 `unicode-segmentation 1.13.3` 源码。Unicode 18 文件 SHA-256 为 `b0cf047ee94485bbdc846de2b902f5f8a815f6b674f9d04223cddadd91c9df31`。
- 关键结论：使用锁定库直接执行官方 18.0.0 用例得到 843/853。10 条差异均为 Unicode 18 新增 GB9c 类 Indic conjunct linker 连接边界，涉及 U+094D、U+1CF5/U+1CF6、U+1B44、U+17D2 和 U+11A3A。库与官方 Unicode 17.0.0 的 766 条均一致。`unicode-segmentation 1.13.3` 将 Gurmukhi `ਕ੍ਕ` 分为两个字素，故本轮 UAX17 EGC 交叉样本限定在 Devanagari、Bengali、Gujarati；Gurmukhi ANSI 成形仍由现有跨格排版回归覆盖。
- 对实施计划的影响：终端分段目标仍明确为 Unicode 17，不将 10 条 Unicode 18 扩展静默算作当前兼容承诺。新增 Devanagari、Bengali、Gujarati 端到端样本验证字节分片、ANSI 模型边界、Unicode 18 字符串格宽及整簇复制；样式分割后的应用成形单独验证。
- 未解决问题：Unicode 18 GB9c 全量网格语义未纳入当前 segmentation 数据版本。其他 Indic 脚本、真实 TUI 与用户原生呈现继续待验收。
