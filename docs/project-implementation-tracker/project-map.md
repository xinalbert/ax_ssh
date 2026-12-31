# 项目地图

旧版 Slint 的界面实现与归属可在 Git 提交 `a9a1d3e` 的项目地图中查阅。

## 项目概览

- 默认 `ax_ssh` egui 桌面入口 提供本地 PTY、SSH、Telnet、串口和独立 SFTP 标签。`crates/axssh-app/src/app.rs` 负责工作区布局和主题，`app/session.rs` 负责有界终端会话和快照发布，`app/session/ssh.rs` 与 `app/ssh_prompt.rs` 接线终端和 SFTP 的临时主机信任、认证和弹窗。`app/sftp.rs` 接入 SFTP 标签并分派交互，`app/sftp/{browser,split,transfer_panel}.rs` 负责双栏、分隔线和传输面板，`app/sftp/{directory,worker}.rs` 负责有界列表、目录请求和 SFTP worker 生命周期，`app/sftp/transfers.rs` 负责批次入队、进度、控制和有界结果历史，`app/sftp/preview.rs` 负责本地打开与远端限长临时副本，`file_open.rs` 负责共享的系统打开检查，`app/sftp/drag.rs` 负责双栏命中与系统拖入确认。`crates/axssh-app/src/credential_reads.rs` 为两个前端提供同一后台凭据读取入口。默认入口与发布流程走 Slint。
- egui SFTP 地址栏和复制路径共用 sftp_paths.rs 的盘符格式转换。new_folder.rs 记录目标连接和目录版本，worker.rs 复核后提交有界写队列，按操作 ID 接收结果并在当前目录仍是目标时刷新。 worker 按目录合并下载完成后的刷新请求，等已有读取结束再应用。浏览器保留同目录地址草稿。本地和远端行菜单与工具栏共用选区传输请求。右击已选项采用当前选区，右击未选项采用该行。传输视图共享有界的待下载条目，使用稳定任务 ID，成功记录采用实际落盘路径。批次结束时清除活动状态，传输和扫描错误记入 **Failed**。

- `crates/axssh-app/src/app/menu.rs` 定义工作区菜单命令和启用条件。Mac 系统菜单由 `crates/axssh-app/src/app/menu/macos.rs` 接入，窗口内菜单共用命令。
- `app/desktop_titlebar.rs` 为 Windows/Linux 主窗口和独立会话窗口共用窗口按钮、标题区拖动、双击和边缘缩放；`app/tab_bar.rs` 将独立窗口的会话名称、分栏和返回按钮放进同一行，并在各平台的标签名称后绘制连接状态点。
- `app/terminal_fonts.rs` 注册界面比例字体、语言回退与独立的终端字体链。窗口内菜单和标签使用比例字体；`sidebar/rows.rs` 按侧栏宽度排版本地 Shell 说明，`sidebar/icons.rs` 按当前 viewport 的物理像素对齐位图。
- `crates/axssh-app/src/session_transfer.rs` 管理服务器与分组剪贴板格式、导入校验、命名和脱敏。egui 主窗口拦截显式导入的粘贴事件，由 `app/saved_sessions.rs` 在后台写入会话配置。
- `app/saved_sessions/profile_tab.rs` 管理服务器编辑标签及后台操作结果路由。`editor.rs` 提供 SSH 编辑草稿和 SFTP 默认项，`editor/direct.rs` 提供 Telnet、串口参数及设备选择，`editor/private_keys.rs` 在后台复用本机私钥发现并提供路径候选。保存复用凭据写入及回滚，主机指纹由编辑器独立保存。
- `app/session/reconnect.rs` 管理重连退避、帧版本校验和磁盘配置复核，`session/backend.rs` 适配本地、SSH、Telnet 和串口 worker；不同连接尝试使用独立终端输入队列。`app/recovery_prompt.rs` 在所属终端窗格或 SFTP 标签内显示断线原因与重连操作。
- `app/sftp/edit.rs` 管理单个远端编辑及明确上传，复用 `remote_edit_files.rs` 和 `local_file_identity.rs`。SFTP worker 按标签检查点 ID 启用传输恢复，transport 用实际认证身份和原始目标复核记录。
- `crates/axssh-app/src/app/tab_bar.rs` 负责窗口空白区拖动、标签排序、拖出手势与分离和返回按钮。macOS 的 `app/macos_window.rs` 将标签手势交给 egui，并补回内容区外的释放位置。`app/detached.rs` 负责独立 viewport、输入分派、worker 唤醒、归还标签与原生窗口焦点。
- `crates/axssh-app/src/app/workspace.rs` 与 `app/workspace/files.rs` 管理 egui 检查点、显式工作区文件操作和恢复。复用配置层的快照版本、校验和原子写入，恢复连接沿用常规 SSH 认证。终端和 SFTP worker 通过各自持有的接收端报告生命周期，工作区在替换和退出时等待清理完成。超出布局校验范围时保留上一份有效检查点。
- `crates/axssh-app/src/app/panes.rs` 管理单个终端标签的窗格树、比例、焦点和窗格关闭。标签栏与 Pane 菜单发送分屏意图，工作区为新增窗格创建独立会话，各会话的命令队列有界。本地或 SSH Shell 退出时移除所属窗格，最后一个窗格退出时由工作区关闭标签或独立窗口。
- `crates/axssh-app/src/app/shortcuts.rs` 负责快捷键解析、终端控制键还原和粘贴焦点校验，`app/shortcuts/editor.rs` 提供快捷键字段映射和冲突检查。
- `crates/axssh-app/src/app/session/clipboard.rs` 负责手动粘贴时的后台剪贴板读取、PNG 附件及清理，远端图片沿用当前 SSH worker 上传，路径交回发起窗格。
- `crates/axssh-app/src/app/session/links.rs` 将可见字符格映射到网页、本地与 SSH 文件链接，保留源码行列。终端模型解析 OSC 8 文件 URI 和 Markdown 路径，并为主屏和备用屏的文件链接保留目录归属。`app/terminal/mouse.rs` 处理悬停、OSC 8 普通左击和纯文本链接的修饰键点击。会话 worker 校验实时连接及帧版本。工作区核对 SSH 端点后路由到 SFTP，由 `app/sftp/location.rs` 按目录请求分页定位。有源码位置的远端文件由 `app/sftp/preview.rs` 管理系统临时目录，复用普通 SFTP 下载队列，完整落盘后按行列打开。
- `crates/axssh-app/src/app/terminal/mouse.rs` 按窗格和字符格累计本地连击。向终端程序上报拖动时，按字符格或 SGR 像素坐标跳过重复位置。`app/session.rs` 复用共享目标区间和终端模型生成选区，双击优先选中路径或网页链接，三击按逻辑行展开。复制沿软换行拼接，按硬换行断开。
- `crates/axssh-app/src/app.rs` 跟踪应用激活状态，并向终端会话发布已保存的帧率策略。`app/session.rs` 调度前台、后台和隐藏标签的快照。前台普通输出用静默窗口和固定期限合并重绘片段，Mode 2026 继续按协议边界发布。输入焦点由原生窗口及终端窗格管理。
- `crates/axssh-app/src/app/terminal/emoji.rs` 负责终端彩色 Emoji 的有界共享缓存、后台排字与解码，并按快照给出的字符格裁剪。彩色字体内嵌自 `assets/egui/`，许可证随 `assets/fonts/` 打包。显示偏好由共用外观设置存储。
- `crates/axssh-app/src/app/settings.rs` 与 `app/settings/` 负责设置标签、分类导航、搜索、草稿和后台保存。应用层合并已编辑字段，通过 `ConfigStore` 写原有配置。
- `crates/axssh-app/src/app.rs` 将内置 AxSSH 图标交给 eframe。`app/settings/about.rs` 复用图像并管理构建信息、后台支持动作和诊断剪贴板；macOS 应用菜单与窗口内帮助菜单进入同一设置页。
- `crates/axssh-app/src/app/i18n.rs` 内嵌 `translations/<locale>/egui.ftl`，为设置、菜单、标签、侧栏、会话表单、SSH 提示、终端右键菜单和 SFTP 控件提供 Fluent 文案。配置层的 `UiLanguage` 解析 locale。保存成功后，工作区更新 egui 语言资源及 macOS 原生菜单，设置搜索匹配当前语言和英文。

- 2026-12-15：`axssh-app` 的 `state/sftp.rs` 在目录替换时核对选区，追加时合并有序条目。`view/sftp.rs` 与状态共享目录快照，单独勾选只修改选中状态。保留本地完整目录和远端原有加载方式。`window_router.rs` 从工作区快照复用标签 ID。第二轮共享选区快照，通过路径索引更新勾选，缓存 Unicode 排序键，自动保存空闲采样间隔为一秒。

- 用途：基于 egui/Tokio 的跨平台桌面终端工作区，支持 SSH、Telnet、Serial、本地 shell，以及带平台文件图标、递归下载和三状态传输页的独立 SFTP Tab。
- 主要入口：`crates/axssh-desktop/src/main.rs`、`crates/axssh-app/src/lib.rs` 和 `crates/axssh-app/src/app.rs`。

## Rust crate 所有权与依赖

- `crates/axssh-app/src/app/controls.rs` 提供工作区控件主题、强调按钮和模态弹窗布局。SSH 认证、SFTP 拖入确认和 `app/sftp/conflict.rs` 的重名确认共用弹窗底部操作区。重名确认读取所属标签的传输快照，SFTP worker 按传输 ID 处理决定。

- 默认成员 `crates/axssh-desktop/` 下的 `ax_ssh` 包提供桌面可执行文件、进程入口和日志。应用组合、egui 集成和应用状态由 `axssh-app` 负责。
- 七个 workspace 成员的生产依赖如下。

```text
ax_ssh           -> axssh-app, axssh-core, axssh-config, axssh-media, axssh-terminal, axssh-transport
axssh-app        -> axssh-core, axssh-config, axssh-media, axssh-terminal, axssh-transport
axssh-config     -> axssh-core
axssh-media      -> axssh-core
axssh-terminal   -> axssh-core
axssh-transport  -> axssh-core, axssh-config, axssh-media, axssh-terminal
```

- `crates/axssh-desktop/src/lib.rs` 重新导出现有库模块以兼容应用调用路径；SSH 与 SFTP 共用 transport crate 的认证连接、通道池和 worker 生命周期。
- `third_package/axshell` 不属于 workspace 成员。

## 索引范围

- 根目录：`<repo-root>`
- 覆盖：`AGENTS.md`、`.agents/`、`LICENSE`、`THIRD_PARTY_NOTICES.md`、`Cargo.toml`、`Cargo.lock`、`vendor/`、`crates/`、`translations/`、`assets/`、`packaging/`、`scripts/`、`docs/`、`.github/workflows/`、根 README 和 `.gitmodules`。
- 排除：`.git/`、`target/`、`third_package/axshell` 内部文件和本机 Cargo 缓存。

## 目录地图

| Path | Purpose | Open When | Notes |
| --- | --- | --- | --- |
| `LICENSE`、`THIRD_PARTY_NOTICES.md` | AxSSH GPL 主许可证与独立第三方许可边界 | 修改授权、分发或打包声明时 | 原创软件使用 GPL-3.0-only；Slint/OFL 字体/MIT vendor/平台文件图标依赖保留各自声明 |
| `crates/axssh-desktop/` | 桌面入口、日志和发布元数据 | 修改进程启动、日志或打包时 | 默认成员，Cargo 包和二进制均名为 `ax_ssh`；`src/lib.rs` 重新导出现有库模块 |
| `crates/axssh-app/` | egui 工作区、共享应用状态、平台 UI 集成和 Slint 兼容入口 | 修改窗口、UI 映射或功能接线时 | egui 使用 `src/app.rs`。启用 `slint-ui` 时，`build.rs` 编译 `ui/app.slint`，生成类型由 `src/app.rs` 引入 |
| `crates/axssh-core/` | 终端尺寸与有界输入输出值、音频格式 | 修改基础跨 crate 契约时 | 基础类型和上限由终端、媒体、配置和传输共享 |
| `crates/axssh-config/` | 会话和设置、校验、私有持久化与系统凭据 | 修改 profile、工作区快照、语言元数据或凭据时 | 自有 build script 生成语言注册表 |
| `crates/axssh-media/` | 音频采集与转换、转录载荷、图片与剪贴板数据 | 修改设备采集、转换或内容编码时 | CPAL 与平台音频权限在这里处理 |
| `crates/axssh-terminal/` | 终端模拟、网格快照、协议解析与按键编码 | 修改终端模型、视口或协议时 | Alacritty 网格和 VTE 解析器由这个 crate 使用 |
| `crates/axssh-transport/` | SSH、SFTP、Telnet、Serial、本地 PTY 和 X11 | 修改连接、通道、认证、传输或关闭时 | SSH 和 SFTP 共享连接及通道池 |
| `translations/` | 构建时内嵌的 Slint 界面翻译目录与语言元数据 | 增加或修改静态文案、locale 或语言选择时 | PO 目录为 `de`/`en-GB`/`es`/`fr`/`ja`/`ko`/`pt-BR`/`ru`/`uk`/`zh-CN`/`zh-TW`，键数由翻译校验器验证；`en` 仅保存源语言元数据；每个目录的 `language.json` 驱动 build 注册表与 Settings model；PO 为译文来源，维护脚本生成静态搜索数组并校验完整性，旧 build_zh 命令兼容；远端内容、用户值、日志与技术错误详情不进入翻译键 |
| `assets/fonts/`、`scripts/subset_nerd_font.py`、`scripts/subset_egui_terminal_fonts.py` | 自带字体、许可证和回退子集生成 | 修改字体选择、字形覆盖或打包资源时 | Slint 从发行包路径载入 Maple、Iosevka 和 Nerd Font 回退。egui 内嵌常规、粗体和 Emoji 三条终端字体回退链，复用 Maple、韩文及 Nerd Font 子集，补充 JuliaMono、Noto Han、多个 Noto 文字体系与音乐符号子集和 Noto Emoji。生成脚本按码位范围精简 OFL 子集，保留 OpenType 布局和上游声明 |
| `assets/ion/` | 用户提供 Terminal 图标的跨平台资源集与说明 | 接入应用图标、打包或替换品牌图标时 | `terminal_icon.svg` 是唯一源；Slint/winit 使用 256px PNG，Windows 嵌入 ICO，macOS Dock/Bundle 使用 PNG/ICNS，Linux package 安装 hicolor PNG 集 |
| `assets/os-icons/` | 官网/Iconify/社区系统与平台 SVG/PNG、原生变体和来源许可清单 | 为系统标识选图、核对身份或 light/dark 命名时 | 343 个系统图标、179 个系统/平台条目；`macos/releases/` 收录十个 AxSSH 版本 SVG；`ui/folder/` 另存连接分组的 Iconify 文件夹 UI 资源 |
| crates.io 的 `i-slint-renderer-skia` | Slint 1.19.1 的 GPU renderer | 修改 GPU 资源释放、行缓存或升级 Slint 时 | 官方 `free_graphics_resources` 已清理销毁组件的 layer cache |
| `vendor/alacritty_terminal/` | 基于上游 Alacritty `3eb15387ad`（0.26.1-dev）的终端网格与协议补丁 | 核对重排、编辑/原点、47/1047、闪烁、反显/重置、左右边界、物理行尺寸、DECSCA/DECSED/DECSEL 时 | `src/term/margins.rs` 持有矩形操作和宽字符边界修复，`src/term/line_size.rs` 持有 DEC 行尺寸/逻辑列，`src/term/selective_erase.rs` 持有保护字符的选择性擦除；行属性随完整 Row 移动并且不 reflow；保留上游许可证，格属性经 owned DTO 进入 UI |
| `vendor/vte/` | 基于上游 VTE `d1734759ab`（0.15.0）的终端解析补丁 | 核对 UTF-8 分片、SGR 颜色参数、Mode 2026、OSC、DEC 模式或更新解析器时 | 2026 由 CSI 分派更新状态和期限，应用层负责发布快照。记录上游源码归档校验值并保留许可证。终端模型拥有实际调色板、格度量和 OSC 授权策略 |
| `.agents/` | 项目级 Codex skills 和按需加载的工程规范 | 修改 Rust、Slint、应用边界或 SSH 安全契约时 | 根 `AGENTS.md` 保留硬约束，细则放入 references |
| `docs/` | 架构、开发、审计和实施记录 | 修改边界、命令或计划时 | 双语页面保持结构对齐 |
| `docs/egui-migration/` | egui 前端迁移计划 | 核对迁移阶段、交付物或验收范围时 | 中英文计划共用 E0–E7 阶段编号。 [中文计划](../egui-migration/plan.zh.md) |
| `.github/workflows/`、`.github/actions/` | 三平台 CI、日期 tag 自动发布和多平台 GitHub Release | 修改工具链、缓存、版本或打包/发布门禁时 | 发布者用版本脚本同步元数据并推送 annotated 日期 tag；匹配 `20*-*-*` 的 tag push 直接进入 Release，先校验 annotated tag 和版本元数据，再构建 Windows/Linux/macOS 资产并发布；CI 只为默认分支保存共享 cache，不 checkout 或打包参考子模块 |
| `scripts/` | 发布日期解析、Highlights、Cargo/lock/plist 同步及原生临时签名回归 | 调整 tag 格式、发布日期、发行元数据或 macOS 签名时 | 公开 tag 为 `YYYY-MM-DD[-N]`；首发 Cargo/Debian/macOS short 为 `YYYY.M.D`、macOS build 为 `YYYYMMDD`，修订 Cargo 为 `YYYY.M.D+N`、Debian 为 `YYYY.M.D-N`、macOS build 为 `YYYYMMDD.N`；Highlights 接收已成功发布的上一日期 tag 作为优先基线，并回退到 tag Git 历史推断 |
| `third_package/axshell` | 仅供产品/行为参考的 Git 子模块 | 需要核对参考行为时 | 不进入 Cargo workspace 或 build graph |

## 关键文件

| Path | Role | Key Symbols / Sections | Read For |
| --- | --- | --- | --- |
| [notes/base/plan.md](notes/base/plan.md) | 终端协议 base、选定子集与 P0 验收计划 | P0 八类能力、标准/源码映射、B0–B8 与 P0A–P0J | 2026-11-28 已授权继续实施；先读当前范围与关闭条件，B 阶段 completed 不代表完整标准覆盖 |
| [P1 计划](notes/p1/plan.md)、[P1 验证](notes/p1/verification.md) | P1 交互式工具缺口与验收 | P1A–P1G | Kitty/CSI-u、modifyOtherKeys、Raw Mode、ConPTY、差分呈现，以及 Kitty / Mode 2026 / Mouse / Focus 跨层生命周期 |
| `crates/axssh-terminal/src/terminal/protocol.rs`、`crates/axssh-terminal/src/terminal/tests/protocol_base.rs` | VTE 回调、扩展模式及有界协议样本 | `ProtocolHandler`、`ExtendedMouseModes`、`terminal::tests::protocol_base` | 共用终端的事件队列和格模型；应用负责连接、授权和同一 worker 的应答；通过 `TerminalModel` 核对字素格、字节分片、复制与光标 |
| `crates/axssh-terminal/src/terminal/{notifications,text_size,inline_images,file_transfer,mime_clipboard}.rs` | OSC 扩展协议和会话内有界状态 | `TerminalModel`、`terminal::tests::protocol_osc_extensions` | 通知、文字和图片的运行时数据随快照或 effect 出口发送。文件和剪贴板通过同连接应答和应用授权，平台副作用由 terminal bridge 处理 |
| `crates/axssh-terminal/src/terminal/graphics.rs`、`crates/axssh-app/src/app/terminal.rs` | Kitty APC、Sixel DCS、tmux 虚拟放置 | `TerminalGraphics`、`terminal::tests::protocol_graphics`、`Textures` | 会话按屏管理像素与放置，网格格引用随滚动。egui 绘制可见快照并复用有界纹理缓存。本地和 SSH 通过 TERM_PROGRAM 公布 Kitty Graphics 能力 |
| `crates/axssh-terminal/src/terminal/bidi.rs`、`crates/axssh-terminal/src/terminal/bidi/data.rs`、`crates/axssh-terminal/src/terminal/render.rs` | 软换行段落、Unicode 18 双向数据、终端视觉列 | `UnicodeBidiData`、`VisualColumns`、`refresh_snapshot_lines` | 按已有字素和列范围生成有界映射。Slint 行 DTO 消费映射显示光标、选区、链接和返回鼠标坐标，协议和复制使用逻辑格 |
| `vendor/alacritty_terminal/src/term/graphemes.rs`、`vendor/vte/src/lib.rs` | 字素续接、格宽变化和控制边界 | `extend_printed_grapheme`、`wrap_printed_grapheme`、`escape_start` | 网格持有主格与有界后缀，行尾扩宽复用自动换行与宽字占位。VTE 通知控制边界。字节与重排回归在 `crates/axssh-terminal/src/terminal/tests/protocol_base.rs` |
| `crates/axssh-terminal/src/terminal/tests/protocol_core.rs` | P0 基础字节场景 | `terminal::tests::protocol_core` | C0/CSI、原点、16 色、滚动、UTF-8、闪烁、反显与软重置 |
| `crates/axssh-terminal/src/terminal/tests/protocol_margins.rs` | 左右边界与矩形字节回归 | `terminal::tests::protocol_margins` | 参数/分片、原点/相对坐标、滚动/编辑、宽字符、复制、历史、缓冲/重置/resize、样式/链接及外侧行缓存 |
| `crates/axssh-terminal/src/terminal/tests/protocol_columns.rs`、`crates/axssh-terminal/src/terminal/tests/protocol_line_size.rs` | DECCOLM 固定页宽及 DEC 物理行尺寸回归 | `terminal::tests::protocol_columns`、`terminal::tests::protocol_line_size` | 固定列 worker/查询/布局及 ESC #3/#4/#5/#6 半宽逻辑列、双高独立行、编辑/擦除/滚动/缩放/复制/历史/备用屏/重置/宽字符边界 |
| `crates/axssh-terminal/src/terminal/tests/protocol_protection.rs` | DECSCA 写入保护和 DECSED/DECSEL 选择性擦除字节回归 | `terminal::tests::protocol_protection` | 参数/分片、保护与普通擦除差异、DECSC、DECSTR/RIS、备用屏、SGR 0 和双格字符 |
| `crates/axssh-terminal/src/terminal/tests/protocol_private_modes.rs` | DEC 私有模式保存与恢复字节回归 | `terminal::tests::protocol_private_modes` | 参数顺序、分片、模式组、屏幕与光标槽、DECCOLM/DECLRMM、DECSTR/RIS |
| `vendor/alacritty_terminal/src/term/vt52.rs`、`crates/axssh-terminal/src/terminal/tests/protocol_vt52.rs` | VT52 网格模式与字节回归 | `enter_vt52`、`exit_vt52`、`terminal::tests::protocol_vt52` | ANSI 状态恢复、地址分片、键盘、应答及同步输出重放 |
| `vendor/alacritty_terminal/src/term/rectangles.rs`、`crates/axssh-terminal/src/terminal/tests/protocol_rectangles.rs` | DEC 活动页矩形编辑与字节回归 | `copy_cells_in_rectangle`、`erase_cells_in_rectangle` | 顺序、原点、保护、软换行和双格边界 |
| `scripts/check_repository.py`、`scripts/test_repository.py` | 仓库文档的本地链接与中英配对、Rust 源码入口和前端边界检查 | `validate_markdown`、`validate_source_layout` | 现代 Rust 文件名、egui 限定路径的源码归属、单一 Slint build/type 入口 |
| `scripts/run-egui-macos.sh` | 构建和启动 macOS 本地 egui 应用包 | `--build-only`、`CARGO_TARGET_DIR` | 构建优化版 `ax_ssh_egui`，通过 `AXSSH_BINARY_PATH` 交给通用打包器，生成 `target/AxSSH.app` |
| `packaging/macos/build-app.sh`、`packaging/macos/sign-app.sh`、`scripts/test_macos_signing.py` | 本机/单架构/通用包共用最终临时签名与原生身份回归 | `com.axssh.AxSSH`、默认 code-hash requirement | 资源与切片准备完成后签名并严格验证；复制、重复签名、进程重新启动保持同一代码身份；代码变化不能继承旧 requirement，不修改钥匙串 ACL 或读取真实秘密 |
| `crates/axssh-transport/src/local_shell/tests.rs`、`crates/axssh-transport/src/sftp/tests.rs`、`crates/axssh-terminal/src/terminal/input/tests.rs`、`crates/axssh-transport/src/ssh/x11/tests.rs` | transport/domain owner 私有回归 | 父模块的 `cfg(test) mod tests` | PTY 生命周期、SFTP 协议边界、终端键盘编码及 X11 认证隔离；辅助类型不进入运行时 API |
| 同上 `terminal_typography.rs` | 延迟字体注册后的既有文本缓存回归 | `late_font_registration_refreshes_existing_text_metrics_and_paint_bounds` | 在主/独立窗口及两种模式先缓存文本，再注册未知宽字形字体并推进代次/刷新；核对实际 advance 和绘制边界，不截图 |
| `crates/axssh-transport/src/ssh/worker/behavior_tests.rs` | loopback SSH/SFTP 协议 peer 与 worker 回归 | `Peer`、`FilePeer`、`Fixture` | 显式信任快照、冲突/编辑/取消、真实 Handler 的默认拒绝 |
| `crates/axssh-media/src/audio/worker_tests.rs`、`crates/axssh-transport/src/serial/worker_tests.rs` | 注入设备边界的实际 worker | `CaptureSource`、`DeviceLease`、`BrokenPort` | 音频租约/取消/错误，串口背压/输入/EOF/关闭 |
| `crates/axssh-config/src/credentials/behavior_tests.rs`、`crates/axssh-desktop/src/logging/behavior_tests.rs` | 内存凭据与隔离日志生命周期 | `MemoryKeyring`、`LoggingGuard::init_in` | 无真实 keyring、密文备份/AAD、子进程 panic/flush |
| `docs/coverage.md`、`docs/coverage.zh.md` | 双语 coverage 复现与边界说明 | 测试边界、测量记录 | 同平台 LCOV、原生未覆盖项与 artifact 位置 |
| `crates/axssh-transport/src/ssh/sftp_stream.rs`、`crates/axssh-transport/src/ssh/worker/sftp.rs` | SFTP 通道预算、子系统确认与局部恢复 | `request_subsystem`、`SftpStream`、`BACKGROUND_CHANNELS`、`channel_open_can_retry` | 六个后台许可随 stream 生命周期释放；待确认通道超时/取消关闭；一个 discovery、最多四个 transfer，browser 独立；有限重试不退役活连接 |
| `crates/axssh-transport/src/sftp/transfer/discovery.rs`、`crates/axssh-transport/src/sftp/transfer/tests/startup.rs` | 下载扫描初始化恢复与不重放边界 | `discover_download_requests` | 借用已初始化会话；临时初始化错误最多重试两次，退避 1/2 秒；元数据检查前结束重试边界，取消关闭 stream |
| `crates/axssh-transport/src/sftp/transfer/session.rs`、`crates/axssh-transport/src/sftp/transfer/session/tests.rs`、`crates/axssh-transport/src/ssh/worker/behavior_tests/session_reuse.rs` | 逐 transport 初始化会话缓存、失效观测与下载启动回归 | `SftpSessionCache`、`SftpSession`、`single_file_request` | 最多两个闲置项；成功清理后归还，错误/取消/EOF 丢弃；额度压力释放、断开清空；单文件直传实时核验，日志记录复用与首批数据 |
| `crates/axssh-transport/src/ssh/worker/sftp/operations.rs` | 有界串行后台写操作 | `SftpWriteWorker` | 编辑/元数据操作不阻塞主调度；取消和 join |
| `crates/axssh-transport/src/sftp/transfer/pipeline.rs` 与 `crates/axssh-transport/src/sftp/transfer/tests/performance.rs` | 有序分块请求窗口及模拟协议回归 | `RequestWindow`、`REQUEST_WINDOW`、`delayed_peer` | 16 × 64 KiB、短读/乱序、完整性和有界取消 |
| `crates/axssh-transport/src/sftp/transfer/upload.rs`、`crates/axssh-transport/src/sftp/transfer/tests.rs` | 上传冲突、编号名称和安全发布 | `upload_initialized`、`find_keep_both_path`、`inspect_remote_upload_target` | 普通同名文件的三种选择；共存跳过已被任意条目占用的候选名称；原目标仍拒绝目录/链接，覆盖仍校验 fingerprint 和原子替换能力 |
| `AGENTS.md` | 全仓库持久指令 | 项目边界、所有权、安全和验证 | 开始任何 Rust/Slint/SSH 变更 |
| `.agents/skills/ax-ssh-rust-egui/SKILL.md` | AxSSH 实施与评审工作流 | reference 路由、架构决策、安全门禁 | 修改或评审工程代码与边界 |
| `.agents/skills/ax-ssh-rust-egui/references/recording.md` | 经验维护与归档 | 归属、证据、去重、失效处理 | 有可复用经验时读取 |
| `.agents/skills/ax-ssh-rust-egui/references/lessons/` | 按主题保存的错误与验证经验 | 按现象、符号或错误关键词搜索标题 | 仅打开匹配小节 |
| `LICENSE` | AxSSH 主许可证正文 | GNU GPL version 3 | 发布源码或二进制、核对 GPL 条款时 |
| `THIRD_PARTY_NOTICES.md` | 第三方许可入口 | Slint、OFL 字体、平台文件图标 API/依赖、Cargo 依赖 | 修改依赖、字体、vendor 或发行声明时 |
| `Cargo.toml` | 虚拟 workspace、共享依赖和构建 profile | `default-members`、`workspace.package`、`workspace.dependencies`、`patch.crates-io`、`profile.dev`、`profile.release` | dev 禁用增量代码生成，release 保留 ThinLTO |
| `crates/axssh-desktop/Cargo.toml` | 桌面包版本和 Debian 安装清单 | `[package]`、`[package.metadata.deb]` | Release 使用固定的 cargo-deb 选择 `ax_ssh`，清单安装 binary、desktop entry、图标、字体和许可证 |
| `packaging/linux/axssh.spec`、`scripts/release_version.py` | Linux RPM 安装清单与日期版本映射 | `rpmbuild`、`RELEASE_RPM_VERSION`、`RELEASE_RPM_RELEASE` | Release 为 x86_64/aarch64 打包现有原生二进制、桌面入口、hicolor 图标、字体和许可证。RPM Release 为 tag 修订号加一，与 TAR.GZ、DEB 一起上传 |
| `.github/workflows/{ci,release}.yml` | 默认分支/PR CI、tag 触发的跨平台发行与 GitHub Release | `push.tags`、target matrix、native-test gate、coverage、annotated tag/metadata verify、release preflight/audit、release matrix、Highlights | CI 在 Windows x86_64/ARM64、Linux x86_64/aarch64 和 macOS arm64/x86_64 上分别执行 target `check`、严格 all-target Clippy 和链接 `build`；只在 runner 原生 target 上测试，Intel macOS job 只编译；独立 Ubuntu coverage job 使用 `cargo-llvm-cov` 生成 `lcov.info` 并上传 Codecov。Release 直接监听 `20*-*-*`，校验 annotated tag 与版本元数据，先通过 Linux fmt/check/Clippy/test、Python helper 回归和 RustSec audit，再发布 Windows x86_64/ARM64、Linux x86_64/aarch64 及 macOS arm64/x86_64 app bundles，再从两个原生 bundle 合成 Universal bundle，并以最近成功发布的日期 tag 作为 Highlights 基线；CI 另有 Rust 1.92 MSRV check；没有 Create、Retry 或 CI dispatch 链路 |
| `.github/actions/setup-linux-build/action.yml` | Ubuntu 22.04 的共用 Linux 构建环境 | LLVM 21 签名软件源、Clang/标准库/libclang、Cargo cache 前的环境选择 | Linux x86_64/aarch64、coverage、MSRV、Release preflight/正式构建；保留 glibc 基线 |
| `.github/actions/setup-windows-arm64-build/action.yml` | 原生 Windows ARM64 C/C++ 构建环境 | `clang-cl`、`LLVM_HOME`、`LIBCLANG_PATH`、`VCINSTALLDIR` | CI/Release 共用；用 vswhere 定位并初始化原生 ARM64 VC/SDK 环境，避免 Skia 固定 VS 2022 路径遗漏 VS 2026；环境选择在恢复缓存前完成 |
| `scripts/generate_release_highlights.py` 与 `scripts/test_generate_release_highlights.py` | Git-backed Release Highlights 生成和回归 | `generate_release_body`、`render_release_body`、临时 annotated tags | 修改发布描述分类、比较/commit 链接、tag range 或跟踪提交排除时；只依赖 Python 标准库和已检出 Git 历史 |
| `assets/ion/terminal_icon.svg` | AxSSH Terminal 图标的 canonical 矢量源副本 | 更换或重新生成各平台位图/容器时 | 所有 PNG、ICO、ICNS 从此 SVG 生成，保持 RGBA 透明背景 |
| `assets/os-icons/{README.md,README.zh.md,manifest.json,search-coverage.json,preview.html,validation.json}` | 系统/平台图标目录、来源、检索覆盖/缺口和离线预览/检查 | kind、preferred_asset、source_class、variant、text_kind、SHA-256 | 选图时核对官方/社区来源、专用系统/通用品牌和许可；selfh.st 按图形明暗，Skill Icons 按徽章背景，官网原生变体另有说明 |
| `crates/axssh-desktop/build.rs` | 可执行文件资源和构建修订号 | Windows 资源嵌入、`AXSSH_BUILD_REVISION` | 桌面可执行文件将版本与修订号传入应用 crate |
| `crates/axssh-app/build.rs`、`crates/axssh-config/build/languages.rs` | 单一 Slint 编译入口与语言注册表生成 | `prepare_translations`、`slint_build::compile_with_config`、`languages::generate` | `prepare_translations` 将 PO 同步到 `OUT_DIR/slint-translations`，保留内容相同的文件及目录时间戳，清理已移除的语言；目录元数据只在构建期读取 |
| `crates/axssh-desktop/src/main.rs` | 进程入口 | `LoggingGuard`、`app::run` | 启动、退出和进程级生命周期；启动日志含 executable/process ID/revision/debug 模式 |
| `crates/axssh-app/src/app/dev_screenshot.rs` | Unix 开发构建的窗口截图接口 | `AXSSH_DEV_SCREENSHOT`、`GET /screenshot.png` | 私有 Unix 套接字按请求读取主窗口或一个独立窗口的 eframe 渲染帧，在后台编码 PNG |
| `crates/axssh-media/src/audio.rs` / `crates/axssh-media/src/audio/transcription.rs` | 跨平台音频采集、格式与本机转写 | `AudioFormat`、`capture`、`PcmConverter`、`transcribe_pcm` | 录音需求先于设备访问、共享物理采集租约、固定回调 block/有界队列、rubato 抗混叠/尾部排空、TCC；旧 hound WAV + whisper-cli argv/超时/取消，无 Slint/SSH handles |
| `crates/axssh-media/src/media.rs` | 剪贴板图片与私有临时媒体 | `encode_clipboard_png`、`PrivateMediaFile` | 4096² / 16 MiB PNG，独占创建、权限与只清理自有文件 |
| `crates/axssh-transport/src/ssh/worker/media.rs` 与 `crates/axssh-transport/src/ssh/worker/media/tests.rs` | 已认证连接的辅助媒体通道 | `upload_image`、`forward_microphone`、`cleanup_attachments` | 私有 SFTP 附件，独立 exec PCM FIFO，默认 Pulse 音源有条件恢复与限时清理；模拟 SFTP/实际 POSIX helper 回归 |
| `crates/axssh-transport/src/ssh/worker/media/automatic.rs` 与 `crates/axssh-transport/src/ssh/worker/media/automatic/tests.rs` | 标准系统录音流驱动的 SSH 音频桥接 | `forward_automatic_microphone`、`CaptureController`、`DemandDecoder` | PulseAudio/pipewire-pulse 私有音源、source-output/source identity/non-corked 判断；空闲无采集、PCM 八包、停止清队列、取消 join、EOF/TERM 子进程/模块/FIFO 清理及默认输入条件恢复；不匹配 CLI/命令/输出，真实 POSIX helper fixture 回归 |
| `crates/axssh-desktop/src/lib.rs` | 可测试库入口 | `audio`、`media`、`config`、`credentials`、`logging`、`ssh`、`sftp`、`telnet`、`serial` | 领域、系统服务、进程服务和传输公共边界 |
| `crates/axssh-app/src/app/panes.rs` | 有界 Terminal Tab 内 pane 布局 | `PaneTree`、`PaneLayout`、`PaneDividerPlacement`、`PaneDirection`、`MAX_TERMINAL_PANES` | 稳定 workspace Tab UUID、0.1-0.9 split ratio、前序 divider、终端分行/分列、相邻方向焦点和最多 8 pane 限制；只保存 UUID、volatile 布局和焦点，不保存 Slint、worker、buffer 或秘密 |
| `crates/axssh-app/src/app/workspace.rs` | 工作区 application bridge 私有 facade | `SessionEditorContext`、profile mutation/credential commit helpers、`wire_workspace_tabs`、`wire_workspace_file_actions`、`wire_session_editor`、`wire_session_management`、`close_workspace_tab`、`close_terminal_child_pane` 的窄 re-export | 只声明现代子模块和维持 `crates/axssh-app/src/app.rs` 既有调用面；不承载 callback 实现；coordinator 所有权归 `AppState` |
| `crates/axssh-app/src/app/workspace/tests.rs` | workspace application bridge 回归 | editor credential、mutation ordering、group/profile CRUD 和 transfer tests | 修改 workspace callback、凭据事务、导入导出或 profile 删除语义后 |
| `crates/axssh-transport/src/ssh/worker/tools.rs`、`crates/axssh-transport/src/ssh/agent_forwarding.rs` | 终端 SSH 工具与 Agent 桥接 | 远程 exec、多规则转发控制、会话绑定 | 终端 worker 管理任务与多个 forwarding socket。规则可独立启动/停止，配置导出清除 Agent 转发授权 |
| `crates/axssh-transport/src/ssh/forwarding.rs`、`crates/axssh-transport/src/ssh/forwarding/{socks,unix}.rs` | TCP、SOCKS5 和 Unix socket 转发 | `ForwardRule`、`RemoteDispatcher` | 监听和 relay 由终端 worker 独立拥有。确认后才注册远端监听，检查地址、端口、路径和回环来源。Unix 本地监听校验目录权限及文件身份 |
| `crates/axssh-app/src/app/saved_sessions/openssh.rs` | egui OpenSSH 导入对话框 | 路径输入、文件拖入、预览及结果 | 复用 `read_openssh_import` 和已保存会话后台任务，确认后才追加会话并刷新侧栏 |
| `crates/axssh-app/src/app/remote_command.rs`、`crates/axssh-app/src/app/session/backend.rs` | egui 远程命令面板与会话适配 | `Dialog`、`Request`、`Outcome` | 面板归已认证 SSH 窗格所有，向现有 worker 提交确认后的单次命令和取消请求，显示有界输出和退出状态 |
| `crates/axssh-app/src/app/forwarding.rs`、`crates/axssh-app/src/app/forwarding/manager.rs`、`crates/axssh-app/src/forwarding_rules.rs` | egui 转发弹窗和管理器、双前端规则校验 | `Dialog`、`Manager`、`parse_forwarding_preset` | 弹窗绑定发起窗格，管理器按已保存 profile 编辑规则、按已认证窗格选择在线会话。服务器选择器复用标签栏「+」菜单的图标。SSH worker 负责已分配端点和取消清理 |
| `crates/axssh-app/src/app/settings/x11.rs`、`crates/axssh-app/src/app/saved_sessions/editor.rs`、`crates/axssh-app/src/app/saved_sessions/editor/form.rs`、`crates/axssh-app/src/app/session/ssh.rs` | egui Agent 和 X11 转发设置与启动适配 | 服务器编辑、后台 X 服务器发现、终端连接与状态 | 终端 worker 获得保存的转发选项。SSH Agent 转发失败在所属窗格显示。共享传输层等待服务端回复并负责授权和转发生命周期 |
| `crates/axssh-app/src/terminal_targets.rs` | 有界可点击终端目标 parser | `TerminalTarget`、`TerminalTargetSpan`、`terminal_target_match_at_context`、`terminal_target_span_at_cell`、`prepare` | 启动预编译 regex 提取 HTTP(S) 候选，中文行文边界/括号后处理及 url 标准语法校验，保留原文字符区间；共享软换行/宽字符映射供目标点击与本地选择；Unix 路径继续移除诊断后缀，拒绝控制字符和超限内容，不存储文本、不联网、不接触 worker |
| `crates/axssh-config/src/config/system_icons.rs`、`crates/axssh-config/src/config/system_icons/catalog.rs` | 内置图标领域选择和逐服务器识别缓存 schema | `SystemIconChoice`、`SystemDetection`、`system_icon_id`、目标匹配 | schema v35；可选值无效时回退自动，成功缓存绑定 SSH host/port/username/主机指纹；没有 Slint、transport 或资源路径 |
| `crates/axssh-transport/src/ssh/worker/latency.rs`、`crates/axssh-transport/src/ssh.rs` | 认证 transport 上的单请求 SSH RTT 采样 | `LatencyMonitor`、`measure_latency`、`set_latency_foreground` | 10/30 秒节奏，5 秒展示超时后保留 pending future，90 秒过期；成功/失败均计响应，receiver 关闭为错误；与 worker 生命周期共用取消，不改变存活/信任或执行远端命令 |
| `crates/axssh-app/src/app/session/latency.rs`、`crates/axssh-app/src/app/tab_bar.rs` | egui RTT 更新、状态点和悬停提示 | `Latency`、`Publisher`、`show_x11_status` | 复用共享延迟摘要，终端与 SFTP 通过独立 watch 更新标签。前台窗口的聚焦会话选择快速探测，分屏标签和独立窗口使用根会话的延迟摘要。标签页和独立窗口的悬浮框也读取所属标签内各活跃窗格的 X11 状态，优先显示去重的失败原因。提示使用 Fluent |
| `crates/axssh-app/src/app/system_detection.rs` | egui SSH/SFTP 自动系统图标 | `Inbox`、`Probe`、`save` | 连接成功后复用 transport release 探测，有界结果交给会话保存任务，按当前连接目标校验并刷新图标 |
| `crates/axssh-app/src/system_icons.rs`、`crates/axssh-app/src/system_icons/catalog.rs` | 系统/发行版图标身份映射和本机 Linux/macOS 有界发现 | `local_platform`、`discover_local_platform`、`platform_for_release`、`platform_for_detection`、生成的 family/distro alias 表 | 启动 blocking worker 有界读取 Linux os-release 或 macOS 产品版本；支持 openSUSE Leap、Tumbleweed、Ubuntu Studio 以及 Windows/macOS 按版本选图；从已保存 release 细化旧自动缓存（含通用 Windows Server 到 2003、2008 或 2008 R2），手动选择优先 |
| `crates/axssh-app/src/file_icons.rs` 与 `crates/axssh-app/src/file_icons/platform/` | 跨平台文件图标 provider/cache | `FileIconKey`、`FileIconProvider`、`clear_global_cache`、`prewarm_async`、platform `Resolver` | 根模块保留 24x24 owned RGBA、128 项 LRU、64-key 预热与 fallback；清理返回释放的扩展图标数量；平台目录隔离 macOS NSWorkspace/UTType、Windows Shell/GDI（COM/句柄恢复保护）、Linux MIME/freedesktop 解析；不得把远端名称当本机路径 |
| `crates/axssh-app/src/app/sftp/icons.rs` | egui SFTP 双栏的文件图标 | `Icons` | 预热可见类型、复用有界纹理、唤醒标签所在窗口 |
| `crates/axssh-app/src/app/sidebar.rs`、`crates/axssh-app/src/app.rs` | egui 会话侧栏和标签路由 | `Sidebar::panel`、`Sidebar::show`、`Tab::sidebar_link`、`Workspace::select`、`Workspace::close` | profile UUID 决定归组，标签 ID 决定切换和关闭。宽窄栏共享展开状态，搜索使用临时展开状态。宽窄模式和分组、服务器折叠状态变化时提交本机状态保存，并在首帧前恢复。搜索行按栏宽给清除按钮留位，悬停保持宽度，拖动分隔线调整宽度。连接状态从 SSH 终端和 SFTP 的最新快照读取 |
| `crates/axssh-app/src/app/sidebar/rows.rs` | egui 侧栏布局、绘制和行内交互 | `header`、`search`、`Tree::group`、`Tree::server` | 对齐 Slint 的头部尺寸、图标、分支线与展开侧栏行高。连接、展开和活动标签分别保留独立点击区域。服务器和分组选中由侧栏维护。 |
| `crates/axssh-app/src/app/tab_bar.rs`、`crates/axssh-app/src/app/tab_bar/picker.rs` | egui 标签栏、拖动排序和连接选择器 | `TabBar::show`、`Workspace::tabs`、`Sidebar::connection_options` | 视图发出标签 ID 或 profile UUID，工作区负责切换、排序和会话生命周期。宽度沿用工作区设置，OSC 标题从现有有界终端快照获取。 |
| `crates/axssh-app/src/app/sidebar/menu.rs`、`crates/axssh-app/src/app/saved_sessions.rs`、`crates/axssh-app/src/app/saved_sessions/profile_tab.rs` | egui 侧栏右键命令、服务器编辑标签和管理弹窗 | `Management`、`Workspace::manage_saved_session`、`Operation::execute` | 界面派发明确操作，后台经 `ConfigStore` 校验和写入。改动提交后刷新侧栏。 |
| `crates/axssh-app/src/session_transfer.rs`、`crates/axssh-app/src/credential_tasks.rs` | 共用会话配置导出、创建配置副本与凭据清理 | `export_session_profile`、`export_session_group`、`duplicate_profile`、`remove_password` | 导出移除凭据引用和主机指纹，创建配置副本不复用原条目的密码，配置写入失败可恢复删除的凭据。 |
| `crates/axssh-app/src/app/sidebar/icons.rs`、`scripts/generate_system_icons.py` | egui 侧栏系统图标资源 | `Icons::load`、`Icons::upload` | 共用系统图标目录，按已保存的图标覆盖与检测缓存选择图标。进入事件循环前解码实际使用的资源，创建应用时上传纹理 |
| `crates/axssh-app/src/app/macos_window.rs` | macOS 原生窗口/菜单 bridge | `with_main_window_attributes`、`window_attributes`、`DetachedTitlebarStyle`、`configure_detached_titlebar_buttons`、`update_detached_titlebar_style`、`update_detached_system_icon`、`current_modifier_state`、`current_cursor_position`、`configure_application_menu` | 主窗口构造时的一次性隐藏标题/透明背景/FullSizeContentView 属性，失败清理且不污染独立窗口/popup；主窗口客户区始终禁止 AppKit 自动拖窗，空白区由 Slint 实际逻辑几何显式启动 Winit 拖窗；标准红绿灯和弱引用动作；共用 Slint SVG/Theme 尺寸/间距/颜色，无底座原生按钮及有界 raster；系统身份图像保留 source cache；菜单幂等绑定及主线程生命周期 |
| `crates/axssh-app/src/session_groups.rs` | 会话分组/展示/编辑辅助逻辑 | `session_groups`、`group_options`、`profile_endpoint`、`profile_sidebar_endpoint`、`profile_sidebar_details` | 持久化空 Group 与 profile 聚合、编辑器组选项、行内脱敏 sidebar endpoint 与完整非秘密悬停详情 |
| `crates/axssh-app/src/terminal_render.rs` | 终端色表、亮度、语义 span 和行渲染缓存 | `TerminalRenderer`、`render_line`、`semantic_highlight_spans`、`SemanticColorOverrides`、`prepare_semantic_highlighting` | 有界默认 ASCII cell 的 span 着色；保留 ANSI/特殊样式、四类颜色及行缓存；呈现 DTO 扩展字体角色、连续符号间距与几何路径，不修改终端源模型 |
| `crates/axssh-app/src/terminal_render/typography.rs` | 终端文字/emoji 字体角色与安全批量排字 | `FontRole`、`prepare`、`shape_complex_text`、`fixed_symbol` | 常规单格按键符号、方向/换行箭头、树状连接符及 U+2800–U+28FF 盲文由矢量路径绘制；非单格呈现与 OSC 66 缩放文本保留字体；ICU 的 Unicode Emoji_Presentation 属性与 VS15/VS16 决定默认和显式呈现，`ℹ`、`ⓘ` 以及 U+1FB00–U+1FB8B 的旧式块图形和 U+1FBF0–U+1FBF9 的七段数字使用内置 Iosevka Term，ZWJ/肤色/旗帜保留组合及各自边界；支持的复杂文字脚本按脚本、方向和字体属性合并相邻 run，ANSI 前景色以富文本 span 保留 |
| `crates/axssh-app/src/terminal_render/highlighting.rs` | 标准等级词及 HTTP 上下文的 regex 识别 | `RULE_PATTERN`、`HighlightSpan`、`prepare`、`spans` | 启动预编译；OpenTelemetry/syslog 词和响应/访问日志/HTTP 属性码；无旧词表或裸数字回退 |
| `docs/benchmark-grounded-method-research/sftp-icons-local-open/report.md` | SFTP 图标、临时副本和双击打开的公开实现对标 | 需求定义、候选方法、推荐结论、不可比项 | 规划阶段证据；不承载功能代码，不把 proxy evidence 当 benchmark 排名 |
| `docs/benchmark-grounded-method-research/sftp-icons-local-open/source-tracking.md` | 该主题的来源登记 | source/status/evidence use 表 | 记录官方来源、本机锁定 API 和 AxShell 参考边界 |
| `docs/benchmark-grounded-method-research/terminal-redraw-cursor/` | 持续 TUI 光标的呈现策略调研与来源登记 | `research.md`、`source-tracking.md` | 官方 st/kitty/Contour 机制、无直接统一 benchmark 的边界、三项修改前后确定性对照及有界合并参数依据 |
| `crates/axssh-config/src/config.rs` 与 `crates/axssh-config/src/config/` | 稳定 config 入口及 session、settings、theme、persistence、回归测试模块 | `ConnectionProfile`、`SessionProfile::validate`、`ForwardingPreset`、`SshConfig::record_forwarding_preset`、`SshConfig::set_forwarding_preset_enabled`、`RendererPreference`、`SoftwarePresentationMode`、`TerminalSemanticColors`、`SessionStore::validate`、`ConfigStore`、`MAX_CONFIG_FILE_BYTES`、profile/store 共享上限 | SSH profile 保存最多 16 条经校验的 forwarding mode/listen/target 历史，每条有独立 enabled 状态，重复规则提升到顶部；历史是可选字段，旧 `sessions.json` 默认空列表兼容，不保存凭据或 live worker 状态；enabled 规则在 SSH 连接成功后自动启动；schema v36 增加远程编辑上限 remote_edit_max_file_mib（默认 4 MiB，1–64 MiB）；schema v34 增加配置文件专用的 `settings.appearance.system_icons_follow_theme`，默认 false 保留系统图标原色，Settings 预览/保存保留该值；schema v30 增加最多 8 条经过校验的 workspace 路径 MRU；旧历史只保存非敏感路径，不保存 snapshot/凭据；schema v29 保存默认 `encrypted-vault` 和应用私有自动解锁标记（兼容旧 keyring 字段名）；schema v27 保存 macOS CPU `layer-images`/`damage-backing-store` 呈现偏好，缺失/无效值默认使用 damage backing store，显式 `layer-images` 为兼容性回退；schema v25/v26 保存紧凑渲染、行 cache 和刷新上限；旧 `terminal_partition_strategy` JSON 字段作为未知字段忽略；schema v24 保存 `automatic`/`gpu`/`software` renderer 偏好；两个启动偏好只在首个 Slint window/surface 前应用；profile/store 上限、私有原子写入和 SSH-only 安全字段隔离不变 |
| `crates/axssh-config/src/config/sidebar.rs` | 本机侧栏状态与旧宽窄模式读取 | `SidebarState`、`ConfigStore::load_sidebar_state`、`ConfigStore::save_sidebar_state` | 有界读取，复用私有文件原子写入，按分组名称及 profile UUID 保存折叠状态 |
| `crates/axssh-config/src/config/workspace.rs` | 版本化、有界 workspace snapshot DTO 与 Tab/window/PaneTree 引用校验 | `WorkspaceSnapshot`、`WorkspaceTabSnapshot`、`WorkspaceWindowSnapshot`、`PaneNodeSnapshot`、`WindowPlacement` | 独立 `workspace.json` 或用户选定文件的运行时布局/文本路径边界；不保存 worker、live handle、凭据或临时 host-key 状态 |
| `crates/axssh-config/src/config/language.rs`、`crates/axssh-config/src/config/language/tests.rs` | 静态语言策略与无 UI 的 locale 回归 | `UiLanguage`、`resolve_locale_in`、构建期注册表 include | 稳定 locale 配置、旧值兼容、精确/script/region/语言/英文回退；无 Slint、目录扫描、PO 解析或 worker |
| `crates/axssh-config/src/credentials.rs` | 系统凭据和加密保险库边界 | `CredentialStore`、`PasswordEntry`、`with_entry_factory` | 系统密码及自动解锁密钥使用 Keychain/Credential Manager/Secret Service；旧本地解锁文件迁移失败保留；另含 Argon2id + XChaCha20-Poly1305 profile 记录；回滚期间清零系统密码副本 |
| `crates/axssh-terminal/src/terminal.rs`、`crates/axssh-terminal/src/terminal/model.rs`、`crates/axssh-terminal/src/terminal/render.rs`、`crates/axssh-terminal/src/terminal/selection.rs` 与 `crates/axssh-terminal/src/terminal/input.rs` | 有界终端 DTO、模型生命周期/scrollback、增量可见行 snapshot、cell 样式/光标、选区映射、按键与 mouse/focus reporting 编码 | `TerminalModel`、`TerminalSnapshot`、`TerminalStyledLine`、`TermDamage`、`selection_text`、`size`、`resize`、`encode_focus_event`、`TerminalMouseEvent`、`TerminalMouseReporting` | shell 输出原样解析、主屏 reflow、soft-wrap/hard-break 选区提取、规范化尺寸比较、光标和宽字符安全映射；`cursor_visibility_requested` 无损读取 `CSI ?25l/h` 可见性供 application 合并，不触发 parser 缓冲；`CSI ?2026h/l` 才在结束或上游 deadline 前进行协议级同步输出，首帧也不发布局部内容；协议应答经单个有界队列回写原 transport，覆盖 DSR、动态 OSC 颜色、`CSI 14 t` 文本区像素和 `CSI 16 t` 单元像素查询；鼠标按程序选择默认 X10、1005、1015、1006 或 1016 格式，1016 使用实测物理文本区坐标；DEC 1004 仅在实际启用时生成固定 `CSI I`/`CSI O`。快照解析终端局部 OSC 颜色、光标形状/闪烁及 SGR 隐藏/单/双/曲/点/虚线样式，并复用稳定 `Arc` 行 identity，以 64-bit revision 标记变更；application-keypad 不再作为当前输入能力。 |
| `crates/axssh-core/src/terminal_input.rs` | 跨 transport 的有界 motion 入队策略 | `try_queue_tokio_motion`、`try_queue_sync_motion` | motion 队列满时静默丢弃中间帧，closed/disconnected 仍返回错误；Tokio command queue 为 press/release 等可靠事件保留一个槽位 |
| `crates/axssh-core/src/terminal_dimensions.rs` | 终端模型、设置和后端共享的尺寸契约 | `TerminalSize`、`TerminalGridMetrics`、`MIN_TERMINAL_*`、`MAX_TERMINAL_*` | 统一 `10x3..300x100` UI/模型边界与 worker 的 `300x100` 最大值；PTY 入口仍单独允许 `1x1`；文本区先将小数物理格距乘以行列数再取整，供 PTY、`CSI 14 t` 和像素鼠标共用；单格查询独立取整。 |
| `crates/axssh-terminal/src/terminal/input.rs`、`crates/axssh-terminal/src/terminal/input/extended.rs` | 与 UI 无关的终端按键编码 | `TerminalKey`、`TerminalKeyEvent`、`encode_key` | legacy/VT52 保留既有编码，协商启用 Kitty/CSI-u 或 xterm modifyOtherKeys；网格按会话持有模式、同队列回应查询 |
| `crates/axssh-transport/src/local_shell.rs` | 本地 PTY 进程与线程生命周期 | `LocalShellHandle`、`force_kill_child`、`terminate_child`、`send_event_with_cancellation`、`configure_local_pty_output_modes`、`configure_local_shell_terminal_environment`、`configure_local_shell_command`、`configure_local_shell_locale` | 每个 Tab 独占 child/killer/process-group、reader/writer、取消感知的有界事件反压和 owned joins；本地 PTY 子进程获得 `TERM=xterm-256color` 与 `COLORTERM=truecolor`；Unix 在 native PTY 创建后、shell 启动前启用 `OPOST | ONLCR`，由 PTY 行规程将普通输出的 `LF` 映射为 `CRLF`；输入/resize/shutdown/reader close 通过有界命令通道唤醒，空闲 child 每秒兜底检查，reader EOF 后最多一秒使用 25ms 快速确认；相同行列不唤醒 worker，取消优先放弃未投递事件，process-group 终止成功后不等待 child-killer，shutdown 不遗留 detached blocking join；shell 启动按平台判断：macOS 缺失 `SHELL` 时回退 `/bin/zsh`，zsh 使用 `-l` 加载 login 配置并按需补 Homebrew PATH；Unix 子进程的 C/空 locale 在启动前规范化为 UTF-8，已有 UTF-8 locale 保持不变；Linux/其他 Unix 不强制 login 参数，Windows 保留 cmd/PowerShell 原生 profile 行为 |
| `crates/axssh-desktop/src/logging.rs` | 进程级 tracing 与 crash 诊断生命周期 | `LoggingGuard`、滚动 writer、panic hook | 日志目录、过滤、保留、退出 flush、私有 `ax_ssh-crash.log` 同步报告，以及向 About 提供已创建目录 |
| `crates/axssh-transport/src/x_server.rs` 与 `crates/axssh-transport/src/x_server/windows.rs` | 跨平台本机 X server 选择、位置快照与启动边界 | `provider_options`、`provider_index`、`discovered_provider_locations`、`discovered_xlaunch_configurations`、`XServerPlan`、`WindowsLaunchConfig` | macOS bundle/Windows PATH 与 Program Files 系统发现、显式 Xming/VcXsrv 程序路径覆盖、独立 Custom 路径、程序/桌面/文档非递归 .xlaunch 发现、唯一采用/多候选选择及有界本机 server 配置解析、显示号和直接启动；Trusted 在首个通过 cookie 校验的 X11 channel 时准备，Untrusted 在请求前准备受限授权；不持有 SSH channel、cookie 或 UI 状态，不执行 XLaunch 的程序/远端登录 |
| `crates/axssh-transport/src/ssh.rs` | russh 0.65.4 传输、host-key trust 与受限系统 release 探测 | `ClientHandler`、`PublicKeyOrCertificate`、`SshConnection`、`SshSessionHandle`、`read_system_release`、`probe_host_key`、known_hosts append/remove helpers | `TCP_NODELAY`、交互 PTY 的 `OPOST/ONLCR`、`xterm-256color` PTY 和无回复 `COLORTERM=truecolor` 环境请求、profile 指纹与系统 OpenSSH `known_hosts` 快照、unknown/changed/revoked 分类、证书 deny-by-default、密码/私钥/运行时 agent 认证、最多 5 个 agent identity 与 30 秒总上限、独立 exec channel 的四秒/2 KiB release 探测，os-release 缺省版本时仍保留发行版 NAME、默认拒绝/有界转交服务端 X11 channel、取消和连接 worker；不保存 agent 端点/identity、X11 cookie、release 原文之外的秘密或凭据 |
| `crates/axssh-transport/src/ssh/known_hosts.rs` | OpenSSH known_hosts 解析与显式记录管理 | `Snapshot`、`TrustDecision`、atomic append/remove | 有界文件读取、host/port/alias/wildcard/negative/hashed 匹配、multiple keys、`@revoked` 优先拒绝、坏行只收窄信任；不接触 Slint、凭据或 live russh handles |
| `crates/axssh-transport/src/ssh/private_keys.rs` | 本机私钥边界 | `discover_private_keys`、`load_private_key` | `.ssh` 发现、blocking 加载和 `Zeroizing` passphrase |
| `crates/axssh-transport/src/ssh/worker.rs` 与 `crates/axssh-transport/src/ssh/worker/{shell,sftp}.rs` | SSH/SFTP-only worker 与 transfer 生命周期 | `SshSessionHandle`、`SshTerminalSettings`、`SshSessionMode`、`SshSessionEvent`、`run_terminal_session`、`run_sftp_session`、`PendingSftpOpen`、`PendingDiscovery` | 根模块保留有界连接/认证、命令/resize 管道与 mode 路由；shell 不再持有旧 SFTP browser，SFTP-only worker 独占浏览/传输；Terminal 在已认证后限时五秒准备标准音源，失败仍可开 shell，SFTP-only 不准备音频；录音失败按原代次显示连接状态并保持 SSH；SSH 输出只在缓冲区非空时启动一次性 16ms flush，16 KiB 上限和输入后首输出即时 flush 不变；Terminal 的 Off 不建立 X11 relay，`-X`/`-Y` 都在 host key 与认证完成后才进入 X11 准备；明确的 shell EOF/close 报告正常 shell 结束，无 EOF/close 消息的 stream 结束仍规范为断开，两者都退出 worker；resize watch 只在尺寸变化时通知，SFTP 子模块独占递归发现、明确 local path 的单文件下载、独立 subsystem opening、暂停/继续/取消和 shutdown join；每 Tab 并发设置只控制同时处理数量，剩余请求等待而不丢弃，认证前普通命令仍被忽略 |
| `crates/axssh-transport/src/ssh/x11.rs` | SSH X11 forwarding 协议与本机 X server relay 边界 | `X11Forwarding`、`authenticate_then_prepare`、DISPLAY/xauth 解析、`X11Session`、setup cookie rewrite、local endpoint connect、relay | Trusted (`-Y`) shell 创建只生成单次 fake cookie；SSH channel 确认后先在五秒/332 字节内验证 setup 与逐连接 cookie，通过才解析本机 DISPLAY/xauth/端点并按需启动，避免无效请求唤醒 socket-activated server；Untrusted (`-X`) 在已认证后预建私有短时受限授权，channel 确认前及 setup 后检查 20 分钟到期，且不得退回 no-auth 或可信 cookie；显式兼容也先验证 fake cookie。测试覆盖错误/跨连接 cookie、分片、截断/超时/取消及假本机端点双向字节；所有读取、连接、队列与 relay 有界且可取消 |
| `crates/axssh-terminal/src/terminal/tests/protocol_keyboard.rs`、`crates/axssh-core/src/terminal_input/raw_probe.rs`、`crates/axssh-transport/src/ssh/tests/raw_pty.rs` | P1 回归 | 逐字节协商、termios 脚本、受信 loopback 真正 Unix PTY | 栈容量与会话隔离、按键格式、Raw Mode 恢复、停止和重连 |
| `crates/axssh-transport/src/ssh/tests.rs` | 确定性 SSH 回归 | loopback russh server、内存 agent protocol | 主机密钥、密码/私钥认证、agent 外部签名、identity 尝试上限、固定脱敏错误、PTY shell、静默 shell 和 worker 生命周期测试 |
| `crates/axssh-transport/src/sftp.rs` | SFTP v3 浏览与 transfer domain 入口 | `SftpBrowserHandle`、`SftpBrowserEvent`、`SftpTransferEvent`、`SftpDownloadRoot`、`snapshot_local_file_for_open`、`PacketLimitedStream`、`ReadEditFile` | 安全路径组件/控制字符校验及 packet/page 流程控制；不设客户端名称、路径、目录文本或递归遍历上限，并保持浏览/transfer 的窄导出边界；本地文件打开使用私有 open cache，选中远端条目则下载到当前 local directory |
| `crates/axssh-transport/src/sftp/transfer.rs`、`crates/axssh-transport/src/sftp/transfer/local.rs`、`crates/axssh-transport/src/sftp/transfer/resume.rs` 与 `crates/axssh-transport/src/sftp/transfer/cache.rs` | 远端递归下载、本地安全发布、字节级续传与私有 open cache | `discover_download_requests`、`SftpDownloadRequest`、`SftpDownloadHandle`、`ResumeStore`、`SftpRecovery`、`LocalDownloadTarget`、`snapshot_local_file_for_open`、`enforce_cache_quota`、`cleanup_stale_sftp_open_cache` | 根模块保留协议下载、metadata 重验、迭代递归发现且无文件数/深度上限、明确 final local path 的单文件请求、暂停/从 offset 继续、取消/超时；resume 子模块以有界私有 checkpoint 保存 transfer identity、source metadata、owned partial identity、连续 offset 和 SHA-256 前缀摘要，重连/重启前校验并恢复本地 `.part` 或远端临时文件；local 子模块验证组件/符号链接，并以 `.part` fsync 和无覆盖原子发布写入当前 local directory，取消或失败清理；cache 仅保留本地/旧远端 open snapshot 的私有 namespace、按本地打开设置协调的 quota 和 stale cleanup；Finder 拖出走 local writer，不走 cache |
| `crates/axssh-transport/src/telnet.rs` | Telnet transport 与 worker | `TelnetFrameBuffer`、`TelnetSessionHandle`、`TelnetSessionEvent` | 明文 TCP、64 KiB 完整帧组装、IAC 过滤、选项拒绝、NAWS、有界队列、同尺寸 watch 去重；输出非空时才启动一次性 16ms flush，空闲连接不循环 tick；保留取消和分片/loopback 回归 |
| `crates/axssh-transport/src/serial.rs` | Serial 发现、身份解析与 worker | `discover_serial_ports`、`resolve_serial_port`、`SerialSessionHandle` | 只读枚举、稳定 USB 匹配、歧义拒绝、串口参数、设备 I/O 和有界关闭；发现不得自动打开 |
| `docs/architecture.zh.md` | 当前架构契约 | 模块职责、事件流、安全契约 | 跨模块设计和扩展 |

| `crates/axssh-config/src/config/persistence.rs` | 私有配置和用户工作区导出 | `write_private_file_atomically`、`write_user_file_atomically`、`write_file_contents_atomically` | 包装保留父目录权限差异，共同内核负责唯一私有临时文件、fsync/关闭句柄、原子替换和失败清理 |
| `docs/duplicate-link-cleanup.md`、`docs/duplicate-link-cleanup.zh.md` | 本轮清理交付记录 | 三批处理表、移除方法和验收边界 | 对应 tracker 当前计划与月度历史 |

| Path | Role | Key Symbols / Sections | Read For |
| --- | --- | --- | --- |
| `crates/axssh-transport/src/ssh/worker/sftp/controls.rs`、`crates/axssh-transport/src/ssh/worker/sftp/controls/tests.rs`、`crates/axssh-transport/src/ssh/worker/behavior_tests/transfer_controls.rs` | 每 SFTP 页有界传输控制及真实 worker 回归 | `TransferControls`、`ControlSftpTransfers`、`ControlState` | 页/目录/文件控制继承、排队与初始化暂停、上传字节一致性/取消清理、迟到提交、容量和跨 worker 隔离 |
| `crates/axssh-transport/src/ssh/worker/sftp/conflicts.rs`、`crates/axssh-transport/src/ssh/worker/behavior_tests/download_conflicts.rs` | 当前 SFTP worker 的下载冲突等待与批次策略 | `DownloadConflicts`、`SftpConflictChoice`、`DownloadConflict` | 只持有 owned request/fingerprint；冲突计入 512 窗口并释放网络任务；同批次已等待/后续文件选择，取消/目录聚合和重连失效回归；主动跳过单独计数且不导致整目录失败；最多保留 32 个批次策略 |
| `crates/axssh-transport/src/sftp/transfer/{control,upload,download,discovery,local,tests}.rs` | 流式传输功能、安全本地发布与回归 | limiter、upload_initialized、stream_remote_file、`prepare_local_directory` | 修改传输控制、上传/下载协议、递归发现或本地落盘；目录发现仅在远端目录成功打开后创建本地根与子目录；普通下载合并真实目录并逐文件询问同名冲突，显式 native promise 保留首次目标不覆盖；拒绝链接/路径逃逸，覆盖前两次核对目标 identity，保留空目录；有界队列通过背压等待，不截断文件清单 |
| `crates/axssh-app/src/sftp_uploads.rs` | 无 UI 的本地上传扫描 | discover_local_uploads_streaming、PreparedLocalUpload | 修改完整目录树发现、路径安全校验或逐文件上传入队 |
| `crates/axssh-config/src/config/settings/` | 分类设置 schema/规范化 | appearance/audio/sftp/shortcuts/terminal/workspace/x11 | 分类字段修改；settings.rs 保留 aggregate 与显式导出 |

## 常用定位

- 修改 SSH 输入回显合批：在 `crates/axssh-transport/src/ssh/worker/shell.rs` 检查发送输入、批次期限和有界事件队列，保持诊断时间关联与真实回显匹配的区别。

- 修改 RustSec 审计：检查 `.github/workflows/{ci,release}.yml` 的 `security-audit`。两处通过固定安装器使用 cargo-audit 0.22.2，对 Cargo.lock 执行无豁免审计。CLI 退出码决定 job 结果，Release build 依赖审计通过。
- 终端滚轮/鼠标失效：检查 `crates/axssh-app/ui/workspace-shell.slint` 主/独立窗口两条 `terminal-pointer-input` 转发链；`crates/axssh-app/src/app/view/tests.rs` 用相同 Slint 滚轮事件覆盖两种布局。
- 终端路径能定位文件但界面停留在终端：检查 `crates/axssh-app/ui/terminal-pane.slint` 的 `pointer-down`。目标处理成功后跳过源 pane 焦点回调；`crates/axssh-app/src/app/behavior_tests.rs` 从窗口鼠标事件验证文件选择和 SFTP 标签切换。

- 滚轮时保持行首选项：`TerminalSettings::alternate_scroll_to_home` 默认关闭，经设置 callback 即时预览/保存；`crates/axssh-app/src/app/terminal_bridge.rs::encode_terminal_mouse_input` 对有界 alternate-scroll 每步发送 `Up/Down + Home`，请求目标行首，reporting 优先；最终位置取决于程序按键绑定，双语 UI、搜索与目录生成脚本须一起维护。
- 修改 Tab 生命周期或排序：`crates/axssh-app/src/app/state.rs`、`crates/axssh-app/src/app/state/transitions.rs` 和 `crates/axssh-app/src/app/workspace.rs`；运行实例键及 SSH/SFTP companion 配对保持为 Tab UUID，不能退回 profile UUID，位置序号只由 Slint 列表索引派生。关闭一端必须解除另一端 companion 引用但不得联动关闭；SSH probe、host-key 确认、认证与 stored-credential loading 也必须随 Tab 迁移，并让迟到 completion 重验 Tab/profile/attempt/phase。
- 修改本机私钥发现或加载：`crates/axssh-transport/src/ssh/private_keys.rs`，不得持久化私钥内容或 passphrase。
- 新增界面语言：先读 `translations/README.zh.md`，加入 `<locale>/language.json` 与 `LC_MESSAGES/ax_ssh.po`，补全 UI/search 译文并运行维护脚本。`crates/axssh-config/build/languages.rs` 自动生成注册表，`crates/axssh-config/src/config/language.rs` 负责稳定 locale/旧值兼容与 script/region 匹配，`crates/axssh-app/src/app/{settings_bridge,view/settings}.rs` 将静态清单映射到 `crates/axssh-app/ui/` model 和临时索引；无需逐语言改 Rust/Slint。语言必须先持久化再在 UI 线程切换，普通 Settings preview/save 不得覆盖已提交语言。
- 修改 GitHub 发布或版本：先检查 `Cargo.{toml,lock}`、`packaging/macos/Info.plist`、`scripts/{release_version,generate_release_highlights}.py`、对应 Python 回归和 `.github/workflows/{ci,release}.yml`；发布者先用版本脚本同步并提交元数据，再推送 annotated `YYYY-MM-DD[-N]` tag，Release 在 build 前再次校验 tag 和三种包元数据一致。保持 CI 仅在默认分支按 target 写 cache、Release 仅读对应 cache 的边界，发布 job 始终重新执行 `cargo build --release --locked`，并保留字体、图标和独立许可证声明。Highlights 只读已检出 tag 历史、作为 `body_path` 前缀，必须继续保留 GitHub 自动说明。不得把 `third_package/axshell` 加入 checkout、缓存、构建或发行物。
- 修改 Rust/Slint 工程规则：先读根 `AGENTS.md`，再由项目 skill 选择 Rust 或 Slint reference。
- 修改工程边界：同步根 README、`docs/architecture*.md` 和本项目地图。

## 忽略与未索引

- `target/` 是生成产物，不纳入源码地图。
- `third_package/axshell` 的内部地图由其自身仓库维护；这里只记录引用边界。
- 本机 Cargo registry/cache 只用于验证，不属于仓库事实。

## 刷新规则

- Base 参考入口：2026-11-27 归档并实施 B 子集，2026-11-28 起用户持续授权继续 P0。新增 protocol_core、文字闪烁、47/1047、DECSCNM/DECSTR、DECLRMM/DECSLRM、DECCOLM、DEC 双尺寸行及字符保护/选择性擦除验证入口；当前范围和未完成项见 [base](notes/base/plan.md#p0-基础终端核心) 与 [current.md](current.md)。
- 刷新触发：新增/删除模块、入口、跨层契约、构建/CI 或持久化事实时更新相应路径和定位；功能实现和验证历史追加到月度记录。
- 最近依据：2026-11-26 新增独立 Forwarding Manager 工作区页，按 saved SSH profile 聚合 forwarding 规则并持久化 enabled 状态；沿用已有 SSH 工具、OpenSSH 配置迁移入口和 SOCKS5/远程/Unix socket 转发。2026-11-19 网格像素度量统一，`⌘`、`⌃` 改为所选字体/系统/内置覆盖回退试验，移除固定缩字号；2026-11-17 三平台共享 SFTP 系统杂项预设、可复制只读列表及独立过滤计数，避免正常目录误报失败；同日 Settings/SFTP 共用轻量 ActionButtonSurface、统一间距与图文居中，保留标准文本按钮事件语义；2026-11-16 上传共存候选名跳过各类已占用条目、原目标精确类型校验及协议回归；同日五项兼容依赖升级与 RSA 稳定修复受上游 pin 限制的说明；同日 Windows 版本目录、历史旗帜及自动缓存展示细化；同日 Settings 标签复用内置 SVG 齿轮；灰底汉字预编辑覆盖层的状态/damage 数值回归；2026-11-13 Windows SFTP 盘符地址展示/复制与原生绝对路径粘贴，保留原始文件身份和 POSIX 字面路径；同日下载冲突逐文件覆盖/跳过/自动改名、本批次策略和共享弹窗，普通目录合并，原生 promise 维持不覆盖。保留 Tab/窗口拖动隔离、原生 macOS 标题栏及主窗口创建/首个事件初始化、Windows/Linux 既有布局；保留 Xming/VcXsrv 独立程序路径、.xlaunch 发现和配置导入、CI/Release 与传输/签名/凭据边界。
- 地图只保留当前路由，不继续累积旧任务的“当前/最近”段落。此前地图逐字保存在[历史地图快照](project-map-before-2026-10-20.md)，实施状态见 [current.md](current.md)，历史见 [changes/2026/11.md](changes/2026/11.md)。

## 最后更新时间

- 2026-12-14：桌面入口、应用层和五个领域 crate 均位于 `crates/`。虚拟 workspace 默认选择桌面包 `ax_ssh`，CI 用 `--workspace` 验证全部成员，Release 构建默认成员。 [架构说明](../architecture.zh.md#边界)
- 2026-12-03：OSC 9/99/777 通知交由平台通知服务。OSC 66/1337 使用网格格属性。OSC 5113 接收在应用层写 Downloads，OSC 5522 复用剪贴板权限。 [OSC 实施范围](notes/osc/plan.md#osc4osc8-已接入范围)
- 2026-12-02：OSC 22 指针由 `crates/axssh-terminal/src/terminal/protocol.rs` 按屏接收，随快照进入 `crates/axssh-app/src/app/view/terminal.rs` 和 Slint 网格。 [后续 OSC 计划](notes/osc/plan.md)

- 2026-12-02：`crates/axssh-terminal/src/terminal/shell.rs` 负责 OSC 7/133/633/9;4 字节解释、目录/命令归属与输出选区；`crates/axssh-app/src/app/terminal_bridge/targets.rs` 和 `crates/axssh-app/src/app/sftp_bridge/navigation.rs` 做窗口、实时 SSH 端点核对及 SFTP 列表定位。
- 2026-12-02：`crates/axssh-terminal/src/terminal/hyperlinks.rs` 提供 OSC 8 URI 校验和可见网格命中。应用从 `crates/axssh-app/src/app/terminal_bridge/targets.rs` 按会话选择本地文件打开或同端点 SFTP。阻塞文件检查与打开位于 `crates/axssh-app/src/app/local_files.rs`。
- 2026-12-19：`sftp_bridge/navigation.rs` 在同端点 companion 分页查找终端文件链接的目标。应用按当前连接的运行时传输 ID 打开已完成的副本。`config/settings/sftp.rs` 保存缓存父目录及保留天数，`sftp/transfer/cache.rs` 管理专用子目录、下载预留和到期清理。
- 2026-11-29：P0F D20 活动页矩形编辑、共用双格边界与回归入口。
- 2026-11-30：新增 P1 交互式工具核心计划入口。
- 2026-11-30：复杂文字排版回归加入古木基文跨 ANSI 前景色样本。
- 2026-11-30：复杂文字排版回归加入古吉拉特文及 Slint 真彩色范围检查入口。
- 2026-12-01：加入复杂文字块光标与 DEC 行文字起点对齐的回归入口。
- 2026-12-01：增加 Indic virama 连字格跨度和 ANSI 跨色成形回归路由。
- 2026-12-01：P1 增加 Kitty、Mode 2026、Mouse / Focus 跨层集成验收路由，复用现有协议、应用 bridge 和窗口生命周期入口。
