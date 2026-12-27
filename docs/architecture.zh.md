[English](architecture.md) · [文档导航](README.zh.md)

# AxSSH 架构说明

## 边界

AxSSH 是一个独立的 Rust 二进制项目。`third_package/axshell` 仅用于参考，
故意排除在构建图之外；可以参考它的产品行为和评审问题，但不得导入其中的
源码、类型或依赖。

终端输入/输出在应用边界使用统一的脱敏契约：Local PTY、SSH、Telnet 和
Serial 都发送有界的 `TerminalOutputChunk`，其中包含输出字节和 transport
接收时间；应用 monitor 统一记录字节数、来源和 worker 到 monitor 的等待时间，
再交给同一套终端解析、协议响应和展示节流链路。输入则由应用层分配序列号并
标记为 key、paste、pointer、focus、protocol 或 command，日志只记录类型、字节数、
结果和耗时，不记录终端内容。

应用状态拥有有界的 SFTP 目录 request ID，并将同一个 ID 经 SSH worker 传递给
浏览器。Tab 状态只接受当前 request ID 的目录页或失败事件；首个浏览器目录页明确
不关联导航请求。过期异步响应会被丢弃，避免快速导航时旧目录覆盖新目录。

`crates/axssh-desktop/` 下的 `ax_ssh` 包提供桌面可执行文件和日志，是虚拟 workspace
的默认成员。七个 workspace 成员的生产依赖关系如下。

```text
ax_ssh           -> axssh-app, axssh-core, axssh-config, axssh-media, axssh-terminal, axssh-transport
axssh-app        -> axssh-core, axssh-config, axssh-media, axssh-terminal, axssh-transport
axssh-config     -> axssh-core
axssh-media      -> axssh-core
axssh-terminal   -> axssh-core
axssh-transport  -> axssh-core, axssh-config, axssh-media, axssh-terminal
```

`axssh-app` 管理 Slint 源文件、应用状态和回调接线。启用默认 `slint-ui` feature 时，它的构建脚本编译
`crates/axssh-app/ui/app.slint`，`crates/axssh-app/src/app.rs` 引入生成类型。
仓库根目录提供共用资源、翻译和打包输入。桌面包初始化进程和日志，将可执行文件的
版本号和构建修订号传给 `axssh-app`，并通过自身的 `src/lib.rs` 重新导出现有库模块。
传输 crate 统一管理 SSH 和 SFTP 共用的已认证连接、通道池和 worker 关闭流程。

## egui 工作区预览

egui 在启动终端时禁用 Kitty Graphics，并通过传输层的 `TerminalProgram` 选择 AxSSH 标识。SFTP 文件打开操作由标签持有，远端读取复用会话的限长只读操作。后台任务通过共享的 `file_open` 模块检查文件并调用系统默认应用。

`egui` 分支的新界面功能和迁移工作以 egui 为目标。现有 Slint 前端提供行为参照，当前发行版仍从该入口打包。新增 egui 功能须在关闭 `slint-ui` 时能够构建和验证。共享的应用、领域和传输代码使用自有快照、操作指令和设置类型，与两套 UI 框架解耦。发行切换时，让 `ax_ssh` 使用 egui，同步更新打包输入和验证流程。验证 egui 发行包的入口后，再移除 Slint。 [迁移计划](egui-migration/plan.zh.md#e7-平台验收与发布评估)

`egui-preview` feature 提供独立的 `ax_ssh_egui` 可执行程序，用当前 AxSSH 工作区评估 egui。`crates/axssh-desktop/src/egui_main.rs` 负责进程启动和日志。`crates/axssh-app/src/egui_preview.rs` 及其 `egui_preview/` 子模块负责 egui 布局、键盘焦点、剪贴板手势和会话协调。默认 `ax_ssh` 入口依赖 `slint-ui`。只启用 `egui-preview` 时，构建图中没有 Slint 的运行时依赖或构建依赖。两个前端共用 `axssh-app` 的会话分组、终端配色和行渲染逻辑。Slint 的富文本转换、字体度量生成和 UI 编译由 `slint-ui` 控制。

预览沿用 Slint 的窗口尺寸、侧栏和标签布局、AxSSH 色板，以及终端字号和行高。它经 `axssh-config` 读取会话配置，可为已保存的 SSH 会话打开终端或独立 SFTP 标签。已保存的 Telnet 和串口会话也可在工作区中打开。

侧栏按已保存的 profile UUID 归组 SSH 和 SFTP 标签，工作区按标签 ID 处理切换和关闭。切换侧栏宽窄模式时保留分组和服务器的展开状态，搜索时临时展开匹配结果。

egui 编辑器复用 Slint 的凭据库和回滚逻辑。服务器编辑器可保存单独核验的主机密钥指纹，连接弹窗只固定当前连接观察到的指纹，传输层继续执行系统主机信任检查。Telnet 与串口复用现有 worker。终端意外断开后，重连前读取最新保存的配置，每次尝试创建独立的输入队列。

egui 子模块负责侧栏菜单、服务器编辑标签和确认弹窗。各编辑标签持有自己的草稿，并按标签 ID 接收保存和串口发现结果。切换标签时草稿保留在内存中。私钥选择器在阻塞任务池复用传输层的发现逻辑，只接收当前账户 `~/.ssh` 中可用的路径。保存会话时，后台任务重新读取配置，通过 `ConfigStore` 校验和写入，成功后再交回侧栏数据。`session_transfer.rs` 为两个前端统一管理剪贴板格式、校验、脱敏和导入命名。egui 文件菜单通过 eframe 请求粘贴，主窗口的输入适配层消费对应的剪贴板事件，并将有界文本交给会话配置的后台任务。删除保存的凭据和配置写入共用一次后台操作，写入失败时恢复凭据。

删除服务器时若凭据清理失败，egui 保留配置并允许重试。用户也可以明确选择仅删除配置，后台会重新核对配置并删除，无需访问凭据存储。

两个前端共用 `crates/axssh-app/src/system_icons.rs` 的版本选图逻辑。SSH 或 SFTP 成功连接后，egui 为自动模式且没有有效缓存的服务器请求有界版本探测。会话保存任务重新核对连接目标后写入结果，并刷新侧栏和标签图标。Local Shell 图标在启动时识别本机系统。

egui 工作区菜单的命令类型定义在 `egui_preview/menu.rs`。macOS 在主线程安装 AppKit 菜单，并通过有界队列提交命令。窗口内菜单共用命令和启用条件。工作区命令复用现有标签和会话操作，Edit 作用于获得焦点的终端或文本框。

`egui_preview/session/clipboard.rs` 响应用户主动粘贴，在阻塞任务池读取剪贴板和编码图片。发起窗格的会话一次处理一项粘贴并持有本地临时 PNG，远端图片复用当前 SSH worker 的有界 SFTP 附件上传。会话按终端当时的粘贴模式编码路径，退出时清理临时文件。

桌面入口向 egui 传递构建信息和已有日志目录。eframe 使用内置 AxSSH PNG 作为原生 viewport 图标，「关于」页复用同一份解码图像。AppKit 和窗口内的「关于」命令都打开该设置页。支持入口由后台任务打开，剪贴板内容仅由版本、构建修订、平台、构建类型和界面信息组成。

macOS 上，egui 本地启动脚本将优化后的二进制交给现有 macOS 打包脚本，生成 `target/AxSSH.app`，并通过 Launch Services 启动。eframe 显示主窗口，主窗口获得原生键盘焦点后，初始本地终端接收键盘输入。

标签栏只有空白区响应窗口拖动，标签排序在松开鼠标时提交。macOS 上，`egui_preview/macos_window.rs` 关闭主窗口内容视图的 AppKit 自动拖窗，并补回拖动标签时在内容区外释放的位置。红绿灯按钮仍由各自的 AppKit 视图接收输入。点击重叠窗口按钮或拖出标签，会将原视图连同标签 ID、终端窗格和 SFTP 状态移入 eframe 的独立 viewport。worker 更新只唤醒当前承载会话的窗口。点击返回按钮或关闭独立窗口，会将标签放回主工作区。目标窗口激活后恢复上次聚焦的终端窗格。独立窗口单独处理输入和文件拖入。macOS 的独立 viewport 在透明原生标题栏上绘制会话标题、系统图标、分屏和返回按钮，背景沿用终端或 SFTP 的主题色。Shell 标题更新由独立 viewport 同步到可见标题和原生窗口标题。

egui 的窗格树管理单个终端标签的布局、焦点和分隔比例。分屏会使用本地 Shell 或已保存的 SSH、Telnet 配置启动独立会话。关闭新增窗格会合并其所在分支并取消对应 worker。本地或 SSH Shell 退出时，worker 发布独立于连接失败的结束状态，即使标签不可见也会唤醒主工作区。工作区移除已退出的窗格，并在最后一个窗格退出时关闭标签或独立窗口。

`egui_preview/workspace.rs` 将窗口尺寸、标签 ID、分屏树和 SFTP 目录映射为共用的版本化 `WorkspaceSnapshot`。单个后台写入任务合并布局变化，并在退出时将最后一份快照写入私有配置目录下的 `egui/`。布局超出快照格式允许的范围时，保留上一份有效检查点。终端 worker 发布有界纯文本，并在快照接收端关闭后提交最后一次文本更新。手动打开和保存使用阻塞任务池，先校验文件再替换工作区，等原有 worker 清理完毕后再启动新会话。每个终端窗格和 SFTP worker 从连接、重连到清理结束均持有用于跟踪生命周期的接收端。工作区用这些接收端等待任务完成，无需会话配额。手动保存的工作区文件与 Slint 共用格式。首次启动且没有 egui 检查点时，读取共用格式的 Slint 快照。应用启动恢复和手动打开均按现有主机验证和认证流程建立新会话。SFTP 标签在重新连接和恢复工作区时沿用其检查点 ID，传输层按本次实际认证的服务器身份过滤原有检查点。 侧栏宽窄变化立即提交给同一后台任务，另存到私有的 `egui/sidebar-state`。正常关闭时可随最后一次检查点重试，启动时在创建窗口前读取。macOS 的退出菜单请求 eframe 关闭主窗口，以便完成检查点保存。布局超出快照格式允许的范围时仍会保存侧栏状态。

获得焦点的 egui 终端窗格把系统输入法候选窗锚定到光标所在的字符格。候选窗锚点和行内组字共用终端网格和裁剪区域，远端程序隐藏光标时仍可组字。调整尺寸期间，锚点保留在窗格内，终端命令队列接收已提交的文字。

egui 终端在构建时嵌入回退字体。字符格度量取自 JetBrains Mono，文字段的列号与占格数取自终端快照。常规与粗体族先尝试 JuliaMono 子集，再尝试 Maple Mono NF CN 及内嵌的韩文、Nerd Font、汉字和其他 Noto 文字体系及音乐符号子集。终端默认用 Noto Color Emoji 绘制受支持的 Emoji 字素。egui 窗口共用有界缓存，阻塞池处理排字及位图解码，界面将纹理限制在快照分配的字符格内。文字呈现、缺少彩色字形的序列和单色模式走文字绘制路径。偏好保存在共用外观设置中。非 ASCII 文字段的字形轮廓超出占格范围时，视图将其调整到对应格内。 [字体来源与许可证](../assets/fonts/README.md)

egui 终端视图根据可见快照里的终端模式和每个事件发生时的指针位置分派鼠标手势。窗格记录同一字符格内连续的本地左键点击，并在选择时把显示列转换为逻辑列。窗格保存滚动累积量，并在向程序发送按下事件前为松开事件预留一个有界队列槽位。会话 worker 按实时终端模式编码事件，并依据请求的帧版本解析选区。双击优先使用共享的文本目标解析器，再回退到终端词边界，三击使用终端逻辑行边界。

会话 worker 使用终端元数据和与 Slint 共用的纯文本识别器，将网页和 SSH 路径链接映射到可见字符格。悬停与点击使用所属窗格同一帧的链接映射。修饰键点击时，worker 校验实时连接、字符格和帧版本。网页由阻塞任务池打开，远端路径带所属 SSH 端点交给工作区。工作区核对已保存配置后切换或打开匹配的 SFTP 标签，由 SFTP worker 使用当前目录列表和既有分页导航定位目标。

每个终端窗格使用有界的命令队列，并接收最新的自有终端快照。后台任务持有 `TerminalModel` 和现有的本地 PTY 或 SSH worker 句柄。输出解析和协议应答独立于帧发布。工作区向所有终端会话发布实时刷新策略。macOS 读取 AppKit 的应用激活状态，其他平台依据 AxSSH 各窗口的原生焦点。可见窗格使用配置的前台或后台帧率，关闭后台节流后统一使用前台帧率。保存设置后现有会话立即采用新策略。隐藏标签以 4 FPS 合并快照，纯文本输出无需唤醒窗口。重新显示标签或激活应用时，待发布的可见输出可以立即呈现，并遵守终端的同步输出模式。连接状态和标题变化仍会唤醒窗口。关闭终端标签时，UI 释放其所有窗格的快照接收端，取消连接流程，并关闭和回收对应 worker。应用在事件循环退出后等待 worker 清理。

egui 在物理像素网格上绘制单格框线和块字符，相邻单元格用同一网格坐标计算公共边界。对于已经占两格的 ZWJ 序列，若后续符号加上 VS16 时仍占两格，共享模型允许变体选择符跨读取到达。宽度探测不会往原文插入选择符。

前台普通输出会在发布下一份快照前短暂等待相邻重绘片段。60 FPS 时，等待下一段的时间约为 16.7 毫秒，从第一段起最多合并 33.3 毫秒。配置更高的帧率时，两个窗口都随之缩短，配置的帧率上限仍然生效。Mode 2026 在同步更新结束或超时前保留上一份快照。在同一次读取中开始且结束的同步更新直接按帧率上限发布。

终端断线时，后台任务随退出帧发布重连状态。所属窗格在自己的裁剪区内显示弹层，并经独立的有界通道发送带帧版本的操作。后台任务重读已保存配置，保留终端模型，连接成功后为新尝试分配输入队列。SFTP 在自己的标签内复用弹层，沿用原 worker 路由和目录检查点。SSH 每次尝试都经过既有的主机密钥校验和认证流程。

SSH 预览使用 transport 的主机密钥探测，正式握手仍由 worker 验证主机密钥。首次确认将精确指纹绑定到当前连接的 profile 副本，保存的 profile 和 `known_hosts` 保持原状。发现不匹配或已撤销的密钥时阻止认证。弹窗通过有界回复通道传递短期凭据，两个前端共用后台凭据读取逻辑。预览支持已保存的密码、手工密码、私钥和运行时 agent 认证。

egui SSH 终端启动时把已保存的服务器转发选项与当前 X11 设置交给既有 worker。worker 负责确认服务端应答和转发授权。窗格展示所属 worker 的转发事件，设置页在后台阻塞任务中查找本机 X 服务器。SFTP 专用 worker 不发起这些转发请求。

每个 egui SFTP 标签单独认证并持有自身的 SFTP worker。适配器保留 worker 就绪前发送的远端首屏目录，后续分页通过目录请求 ID 匹配。本地目录由阻塞任务池读取。适配器向 egui 提交有界列表，每栏最多显示 2,000 项。按钮传输和投放到对侧文件列表的操作均绑定当前目录版本。内部拖放载荷保留来源标签和选区。系统拖入事件只提供路径，当前 SFTP 标签先确认服务器和远端目录，再提交上传。批次适配器会在扫描前复验目标目录。本地上传扫描通过有界通道逐文件提交，远端下载目录交由现有 worker 递归处理。传输沿用相对目录结构、策略、过滤规则和重名校验。目录收到最终汇总后才从传输列表移除。暂停、继续和取消作用于当前批次，重名决定可应用到单文件或当前批次。关闭标签会取消待完成的认证，或回收扫描任务和传输 worker。

启动命令和当前范围见 [开发说明](development.zh.md#egui-工作区预览)。

## 共同应用流程

- 会话复制、导入和分组变更共用串行 blocking 事务：短时间持应用状态锁取得 profiles/groups，
  释放锁后读取已提交设置并通过 `ConfigStore` 写盘，成功后只合并 profiles/groups。owned 持久化
  gate 随 blocking 操作保留，即使异步调用者取消也不会提前放行；Settings 预览既不随之写盘，也不被完成结果覆盖。
- `crates/axssh-app/src/app/worker_shutdown.rs` 独立于可见 Tab 持有清理任务。关闭 Tab 先取消重连/媒体/剪贴板意图与
  probe，并请求断开，再删除 Tab 路由。registry 回收已完成任务，进程退出在既有 25 秒期限内统一等待
  先前关闭的 Tab 与剩余 worker；工作区替换和本地 shell 收尾可等待 completion receipt，任务所有权仍属 registry。
  worker 从 Tab 状态移出与清理登记在同一次状态锁内完成，并发退出排空不会漏掉正在转交的 worker。
- `SettingsPane` 的预览和保存共用 `submit-draft`；Tab ID 和关闭标志决定是否持久化。
  自带字体读取在 Tokio blocking task 中执行，字体注册仍留在 Slint UI 线程。
- SFTP 本地和远端目录共用有界历史状态转换；目录读取、路径校验和 request ID 仍由
  原模块负责。每个原生窗口只创建可见的 `SftpPane`，独立窗口不创建隐藏主布局副本，
  也不让该副本上报几何。
- Telnet 和 Serial 保留各自 worker，事件适配后进入同一个应用监控循环，保留 attempt
  校验、接收时间戳、协议应答、呈现 deadline 和重连规则。
- SSH 新建与恢复共用可取消的主机密钥探测；只有匹配 Tab、profile、目标和 probing phase
  的结果才可推进状态。未知、变更、撤销密钥仍受现有信任规则约束；transport 的
  `check_server_key` 独立执行信任校验。
- 窗口 router 在 callback 接线前仅安装一次，UI 更新统一经过有界刷新 gate。
  SFTP-only worker 独占 browser/transfer 任务；终端 worker 负责 shell 和 X11。
- SSH session 报告 `Connected` 后，worker 可以通过独立且有界的 exec channel 读取短的远端
  release 标签。每个 worker 只探测一次，有四秒超时和 2 KiB 输出上限，不会把命令写入交互终端；远端 shell 或
  release 来源不可用时返回空值。应用按 profile 合并 SSH/SFTP 探测，手动指定或有效缓存时跳过；
  成功元数据绑定当前目标和 attempt。config 独占持久缓存 schema，blocking task 在进程级持久化
  gate 下等待 profile/凭据事务完成，只保存识别元数据并保留未保存的 Settings 预览；即使结果来自
  独立窗口，也会刷新主窗口的连接模型。原有已连接状态继续作为回退。
- 用户导出和私有配置共用临时文件写入、fsync、关闭句柄、原子替换与清理；各自包装仍
  保留父目录权限差异：导出不改已有目录权限，私有存储收紧目录权限。

## 模块职责

| 区域 | 负责 | 不得负责 |
| --- | --- | --- |
| `crates/axssh-app/ui/` | 主窗口组合、功能组件、Settings 分类页面、视觉状态、用户手势和生成的 callback 契约 | 文件系统、Tokio task、russh handle |
| `crates/axssh-app/src/app.rs` | 生成 Slint 类型声明、进程级 UI 启动和 callback 编排 | renderer/runtime 配置、窗口生命周期、平台辅助、功能实现、SSH 协议细节或 JSON schema 细节 |
| `crates/axssh-app/src/app/runtime.rs` | renderer 选择、有界 Tokio runtime/thread 配置和启动自带字体读取 | 生成 Slint 类型、功能 callback、传输或持久化 |
| `crates/axssh-app/src/app/window_bridge.rs` | detached workspace 创建/恢复/返回/关闭、窗口激活 hook、原生标题栏动作和显式 Slint 窗口资源释放 | transport 所有权、持久化 schema 或 worker 内部实现 |
| `crates/axssh-app/src/app/platform_support.rs` | 剪贴板、仅构建元数据诊断、外部打开器和 macOS application menu 接线 | 秘密、session 持久化或 SSH/worker 状态 |
| `crates/axssh-app/src/app/window_state.rs` | UI 线程普通窗口几何采集、屏幕/DPI 适配和最大化恢复 | 文件系统、worker、凭据或生成组件声明 |
| `crates/axssh-app/src/app/workspace_autosave.rs` | 防抖快照、单槽最新待写状态、后台串行写盘与退出排空 | 原生窗口所有权、凭据或 SSH 状态 |
| `crates/axssh-app/src/app/worker_shutdown.rs` | worker 清理任务所有权、完成通知和有总期限的退出 drain | Slint 类型、可见 Tab 状态、transport 实现或持久化 |
| `crates/axssh-app/src/app/window_router.rs` | 私有多窗口路由、detached transfer 与 pane tree 所有权 | 生成类型声明、功能实现、SSH 协议细节或 JSON schema 细节 |
| `crates/axssh-app/src/app/macos_window.rs` | 主线程 AppKit 标题栏、运行中应用图标和标准应用菜单 action 绑定 | 生成的 Slint 类型、持久化设置、SSH 或 worker 状态 |
| `crates/axssh-app/src/app/native_file_drop.rs` | Windows 与 Linux 系统文件管理器拖入时的原生光标查询、逻辑坐标转换和安全回退边界 | 文件系统访问、SFTP 状态、transfer queue 或目标选择 |
| `crates/axssh-app/src/app/workspace.rs` 与 `crates/axssh-app/src/app/workspace/` | 私有 workspace facade，以及按职责拆分的 Tab 生命周期、Session Editor 事务和 profile/group 管理接线 | 生成类型声明、传输实现、持久化 schema 或更宽的公共 API |
| `crates/axssh-app/src/app/{connection,connection_monitor,terminal_bridge,settings_bridge,view,serial_bridge,sftp_bridge}.rs`、`crates/axssh-app/src/app/{connection,view,sftp_bridge,terminal_bridge}/` | 私有 application bridge 功能接线与内聚的 snapshot/Slint 映射模块，包括协议分发、SSH 信任/认证、直连 worker、串口发现、SFTP 意图、detached opener 调度、pane model 和 settings/options 映射 | 生成类型声明、传输实现或持久化 schema |
| `crates/axssh-app/src/file_icons.rs` 与 `crates/axssh-app/src/file_icons/platform/` | 有界的进程内文件图标 key/cache 和自有 RGBA fallback；受 cfg 限定的平台 resolver | Slint model、SFTP session、任意路径检查或持久化缓存状态 |
| `crates/axssh-app/src/app/local_files.rs` | 无 UI 状态的本地目录元数据与 regular file 重验 | Slint 类型、文件修改、持久化或 SSH handle |
| `crates/axssh-app/src/sftp_uploads.rs` | 两套前端共用的流式本地上传扫描 | UI 状态、worker 句柄或网络 I/O |
| `crates/axssh-app/src/app/state.rs` 与 `crates/axssh-app/src/app/state/` | 与 UI 无关的工作区 Tab、逐 Tab 终端/worker 状态、attempt 转换及测试 | Slint component/model 类型或 russh 协议细节 |
| `crates/axssh-app/src/{session_groups,terminal_render}.rs` 与 `crates/axssh-app/src/app/{input,credential_tasks}.rs` | 可测试的输入/分组/渲染映射、主题化终端默认色和阻塞式凭据 task 边界 | 窗口所有权、传输 handle 或可变 UI 状态 |
| `crates/axssh-app/src/app/diagnostics.rs` | 脱敏键盘分类、固定 diagnostics route/action 字段和专用 tracing target | 原始终端/剪贴板文本、路径、profile 标签、主机、凭据或传输状态 |
| `crates/axssh-core/` | 有界终端输入输出值、网格尺寸、输入上限与音频格式 | UI 类型、运行时任务、传输 handle |
| `crates/axssh-media/` | 音频采集与转换、转录载荷以及图片与剪贴板数据准备 | Slint 状态、传输 handle |
| `crates/axssh-config/src/config.rs` 与 `crates/axssh-config/src/config/` | 稳定的 config 入口和显式导出；session/profile 领域、设置、主题规范化、旧配置迁移、私有 JSON 持久化和原子替换 | Slint 类型、网络连接、明文密码存储 |
| `crates/axssh-config/src/credentials.rs` | 按 profile 访问系统凭据库和加密保险库记录 | UI 状态、明文配置、SSH 传输 handle |
| `crates/axssh-terminal/src/terminal.rs`、`crates/axssh-terminal/src/terminal/model.rs`、`crates/axssh-terminal/src/terminal/render.rs`、`crates/axssh-terminal/src/terminal/selection.rs`、`crates/axssh-terminal/src/terminal/input.rs` 与 `crates/axssh-core/src/terminal_dimensions.rs` | 有界终端 DTO 与模型、共享尺寸契约、字符格样式/快照、视口与选区行为以及终端按键编码 | Slint 类型、网络 handle、凭据 |
| `crates/axssh-transport/src/local_shell.rs` | 跨平台 shell 发现，以及每个 Tab 一个由有界 worker 独占的本地 PTY 子进程 | Slint 状态、SSH 信任、持久化终端内容 |
| `crates/axssh-transport/src/x_server.rs` | 平台 X server provider 选项、系统应用发现与标准路径兜底、本机 display 候选和有界进程启动 | SSH channel、UI 状态、cookie、profile 修改或远端服务器配置 |
| `crates/axssh-transport/src/ssh.rs` | russh handler、主机密钥决策、密码/私钥/运行时 agent 认证、shell 与服务端发起的 X11 channel 边界 | 窗口更新、持久化会话修改、UI 格式化、agent identity 管理 |
| `crates/axssh-transport/src/ssh/private_keys.rs` | 本机 `.ssh` 私钥发现和阻塞式密钥加载 | passphrase 持久化、UI 状态、主机信任决策 |
| `crates/axssh-transport/src/ssh/x11.rs` | X11 认证门禁、本机 DISPLAY/xauth 解析、委托 `XServerPlan` 的有界准备、setup 替换、端点连接和 relay | UI 状态、profile 修改、cookie 持久化、provider 专用进程启动实现或远端访问控制修改 |
| `crates/axssh-transport/src/ssh/worker.rs` 与 `crates/axssh-transport/src/ssh/worker/` | 有界 session 启动/命令，以及私有 shell/X11 和 SFTP-only 生命周期模块；合并式 resize、批量事件、取消和关闭 | UI 状态或 profile 持久化 |
| `crates/axssh-transport/src/sftp.rs`、`crates/axssh-transport/src/sftp/transfer.rs` 与 `crates/axssh-transport/src/sftp/transfer/cache.rs` | 有界 SFTP v3 packet 适配、目录浏览、worker 所有的分块下载/上传、文本编辑、重命名/删除和私有临时文件发布/清理 | Slint 类型、凭据、profile 持久化、detached opener 调用或 russh 信任决策 |
| `crates/axssh-transport/src/telnet.rs` | 明文 TCP 生命周期、RFC 854 选项过滤、NAWS、有界输入输出、取消和关闭 | 凭据、SSH 信任、UI 状态或终端渲染 |
| `crates/axssh-transport/src/serial.rs` | 不打开设备的端口发现、稳定 USB 身份匹配、串口参数映射和单设备有界 worker | 自动打开/探测设备、UI 状态或持久化 profile 修改 |
| `crates/axssh-desktop/src/logging.rs` | 全局 tracing subscriber、日志目录、按日滚动、保留和 flush guard | 凭据、功能状态、UI 或 SSH handle |
| `crates/axssh-desktop/src/main.rs` | 进程启动和日志 guard 生命周期 | 功能逻辑 |

SFTP facade 组合私有 `sftp_bridge/{navigation,files,drag,transfers}.rs`；本地上传扫描由两套前端共用的 `crates/axssh-app/src/sftp_uploads.rs` 负责。terminal facade 按输入、原生事件、几何、输出、剪贴板、链接目标、pane 动作和本地 shell 监控组合子模块；`workspace/startup.rs` 负责 checkpoint 恢复与最近文件清理。生成 Slint 类型仍只在 `crates/axssh-app/src/app.rs` 声明。

`config/settings.rs` 聚合分类设置并显式导出；`state/tabs.rs` 保留生命周期，其子模块负责刷新、快照和终端状态。SFTP transfer 子模块负责控制、上传、下载和递归发现，worker handle 与 public DTO 保持原 facade。`crates/axssh-app/ui/sftp/{types,directory,transfers}.slint` 由 pane 显式导入；schema、callback payload、布局和 transport 所有权保持原契约。

较大的回归集位于原 owner 的私有子模块：`local_shell/tests.rs`、`sftp/tests.rs`、
`ssh/x11/tests.rs`、`terminal/input/tests.rs`，以及应用 input、font、settings、presentation、
rendering 的 `tests.rs`。父模块在 `cfg(test)` 下只声明一次；测试辅助代码保持私有，不扩大
运行时 API，也不改变 UI、领域或 transport 的职责归属。

`CredentialStore::with_entry_factory` 和 `PasswordEntry` 是受保护 provider 与应用隔离测试所需的显式 library 边界，该 adapter 返回自有值与通用错误，平台错误留在 credentials 内部，避免测试访问真实 keyring 或替换进程全局后端。私有持久化在替换前确认临时文件权限，父目录同步失败带上下文返回；替换后的同步失败意味着新文件可能已发布，不能报告持久化成功。上传发布必须等待写入、源验证和远端 CLOSE 成功；发布前观察到取消不得返回 `Published`。

SFTP 文件系统状态保留原始规范路径，用于目录历史、刷新、文件身份和传输。本地地址栏
使用无状态的 `PathPresentation.local-path` 格式化：普通 Windows 扩展盘符路径显示为
`D:\...`，扩展 UNC 路径显示为 `\\server\share\...`。该完整可读值同时用于编辑初值、
无障碍标签和两处复制操作；设备/卷命名空间及依赖 verbatim 语义的组件保留前缀。
Slint 远端地址栏通过 `PathPresentation.remote-path` 将 Windows SFTP 盘符地址 `/G:/work`
显示为 `G:\work`，编辑、无障碍标签和两处复制使用同一值。`crates/axssh-app/src/sftp_paths.rs`
负责纯展示与输入转换：仅当服务器当前目录或 home 已确认 `/X:/` 格式时，直接导航才把
Windows 绝对盘符路径转换为 `/X:/...`，接受两种分隔符及资源管理器“复制为路径”的成对引号。
POSIX 会话保留引号和反斜杠原文，远端 UNC 不映射为盘符路径；仍通过已有校验的目录请求提交，
两套界面共用转换。egui 保留远端 home，使地址栏在服务器根目录也能接收盘符路径。
新建文件夹弹窗记录所属 SFTP 标签的连接和目录版本，应用 worker 复核后提交写入，并按操作 ID 匹配结果。

Slint 使用与可见文本相同的字体测量有界候选文本，在布局绑定之外执行有界二分适配。
中间省略保持 UTF-8 字符边界并优先保留末尾，单个候选最多 4096 字符；栏宽/字体变化后重新适配。
本地和远端地址前均提供后退、前进和父目录按钮，由已有历史能力和加载状态控制可用性。
省略后的文本不会进入导航目标。标题上传/下载保持既有选择/readiness 契约，持久化、transport
和凭据仍由原所有者负责。

## 应用图标归属

`assets/ion/terminal_icon.svg` 是唯一的 canonical 图标源。由它生成的 PNG、ICO 和 ICNS
是构建/打包输入，不属于 UI 或 transport 状态。`crates/axssh-app/ui/app.slint` 选择 256px PNG 作为
Slint/winit 窗口图标；Windows 从 `packaging/windows/axssh.rc` 把多尺寸 ICO 编译进
可执行文件；macOS application bridge 在 UI 线程设置运行中的 Dock 图标，`.app` bundle
则使用 `Info.plist` 指定的 ICNS；Linux package metadata 把 desktop entry 和对应尺寸的
PNG 安装到 hicolor 目录。所有路径都不读取参考工程，也不绕过字体资源加载契约。

## Slint 组件状态归属

`crates/axssh-app/ui/app.slint` 导出的 `AppWindow` 是 Rust 唯一直接访问的 Slint 契约。它只负责顶层组合、
跨平台菜单树以及生成的 property/callback；根组件会声明式地把既有 Rust 扁平快照组装成小型
UI DTO，而不是让 Rust 直接访问任意内部 component 实例：

```text
Rust
  <-> AppWindow property / callback
  <-> WorkspaceShell / OverlayHost
  <-> TerminalPane / SettingsPane / SessionEditorPane
```

`SessionNavigation` 管理侧栏展开和收起。`WorkspaceShell` 负责侧栏、Tab 与内容的编排，以及已保存连接选择器的开关。
`ConnectionPicker` 持有本次打开期间的搜索词及初始焦点，并调用纯 Rust 回调按显示名称和遮蔽后的
端点过滤已有只读列表。
`WorkspaceShell` 通过只读 `WorkspaceViewState` 接收 Tab、Profile、终端和设置数据，并用 callback 向上发送
激活、关闭、连接、保存和取消等用户意图。`TerminalPaneGroup` 渲染有界、按窗口保存的标准化
`TerminalPane` placement 与内部 split divider 列表。每个 `TerminalPane` 接收只读 `TerminalViewState`，只拥有
终端局部焦点、IME proxy、选区、光标闪烁和尺寸测量；逻辑 pane 或透明原生输入失焦时其选区会清除，
但终端上下文菜单会将选区保留至 Copy 动作完成。真实的标准化 resize 或实际本地滚动改变
视口身份时，`AppState` 会发布一个有界 selection revision，`TerminalPane` 在它变化时清除局部坐标。
终端输出 snapshot 只更新网格，不推进 revision，因此屏幕刷新期间选区可以继续存在；Copy 会按不变的局部
选区坐标读取最新 cell。重复的同尺寸 resize、零增量/已夹位滚动和空输出不会推进 revision。该 revision
不携带选区坐标或文字，pane 也不拥有 worker、终端缓冲区或连接状态。进行本地选区或拖选时，
`TerminalPane` 会暂停闪烁 Timer 并把光标相位重置为可见，避免光标在选区高亮上闪动。
两种鼠标路由模式下，按住平台主修饰键并左键点击可识别目标时，都会由 AxSSH 优先打开。按住 `Shift` 时进入本地选区。
未命中目标的点击在 Local selection priority 模式下由本地处理普通左键单击、双击、三击和拖选，只有
Alt/Option button 手势交给启用 mouse reporting 的 TUI，释放时不再补发点击。
AxSSH 在上报时省略作为路由键的 Alt/Option 修饰位。
`TerminalPane` 在按下时记录 owner，后续双/三击回调沿用该归属，即使释放前修饰键或 reporting
发生变化也不重新分配。远端 owner 的按下事件先清除本地选区，再转发，避免旧 overlay
继续覆盖新的远端选区。
`TerminalModel` 在上游 `display_offset` 旁维护显式的 `Follow`、`Detached` 和
`AlternateScreen` 视口策略。输出到达时保持 Detached 的历史位置；有效键盘输入和粘贴会回到底部的
Follow 视口。进入或退出备用屏幕会清理本地 scrollback 跟随状态，mouse reporting 不改变本地视口。快照只携带有界的 offset
和 mode，UI 不需要从几何值猜测用户意图，也可以据此提供返回底部或未读输出提示。
Rust 模型在 Tab 激活和 pane 重建之间仍是视口状态的 owner；主屏 Detached 视口发生 resize 后会在
`Term::resize` 完成后恢复有界 `display_offset`，不会把用户重置到实时底部或最旧可用行。新建
`TerminalPane` 会等待两个 frame 再首次上报 resize，避免布局稳定前的最小网格先改写终端模型。
工作区文本恢复会先在最小终端网格中重放，再等待真实 pane 尺寸进行首次 resize。这样恢复的逻辑行会随 pane
增大正常 reflow，不会先创建大段空白默认屏幕、缩小时把开头内容送进 scrollback。
对于 identity 不变的可见终端，`TerminalModel` 使用上游 `TermDamage` 和稳定的
`Arc<TerminalStyledLine>` identity，只重建受损的可见行。resize、scrollback offset 变化和上游 full
damage 仍检查完整的有界 viewport，并且只在 styled run 相等时复用旧行。UI renderer 按 64-bit 行
revision 与覆盖全部渲染设置的 64-bit key 缓存结果，再复用已有外层 `TerminalRenderLine` model 及其
嵌套 run model；只更新来源或设置确实变化的行，只有可见行数变化时才 reset 同一 model，不会在每次
输出 snapshot 时替换动态行 repeater。该优化只属于 UI model 所有权，不改变选区、worker 或 transport 契约。
终端网格保留 Tab 单元格和上游 Tab stop 位置，内容与选区提取仍读取原始字符。文字 run 与光标文字
在显示快照中把 Tab 单元格映射为一个空格，避免将控制字符交给 Slint 字形绘制；后续单元格列位置不变。
手势由本地 pane 处理时，左键双击会创建语义选区。遇到可识别的目标或远端已开启鼠标上报时，按住 Shift
可将手势交给本地 pane 选择文字。
双击会优先选中完整、有效的 HTTP(S) URL：连续软换行会合并，末尾终端标点不会纳入选区。若当前位置不是 URL，
`TerminalModel` 临时创建 `alacritty_terminal::SelectionType::Semantic`，只返回有界、相对当前视口的范围 DTO，
不保留上游 `Selection`；终端核心负责标点、空白和配对括号等语义边界。相同短点击序列中的第三次左键点击会改用
临时 `SelectionType::Lines` 范围：连续软换行的物理行会合并为一条逻辑行，硬换行仍保持边界，范围在进入 application callback 前裁剪。
`TerminalPane` 另持有显式的局部有效位，因此单字符选区即使 anchor/focus 坐标相同也仍可 Copy。Slint 的
`double-clicked` 会覆盖此前普通 click 的状态，既有 copy-on-select 偏好会分别对最终语义/URL 或逻辑行范围执行一次。
`TerminalGrid` 按字符格记录连续点击，并在双击间隔后清除计数。同一字符格的左右两半都算作同一点击位置，按下期间的拖选仍使用插入边界。
Terminal pane 不绘制自身框线；`AppWindow` 也不在整个应用窗口客户区额外绘制框线。
Rust 拥有的终端 snapshot 还可以携带一条小型、按 Tab/pane 归属的连接 notice。连接失败、非主动断开、
重连倒计时或达到重试上限时，当前窗口（包括分屏和 detached Terminal 窗口）中央会显示
限宽限高的非阻塞提示卡片，内容归属当前活动 pane；Tab/pane 仍可切换。详情在卡片内换行和滚动，
窄窗口的动作按钮纵向排列，提示不压缩终端网格。
其中的 Retry 与 Close 意图会把 pane UUID 交回 application；application 在重新启动既有 worker 路由或关闭对应
Tab 前，会先重验窗口路由。host-key 或认证安全 phase 活跃时不显示该 notice，既有的阻塞式安全覆盖层仍是唯一权威。
snapshot 只携带提示类型、稳定 action ID 和技术详情；Slint 负责标题、重试/重新启动/关闭及 OSC 52
允许/拒绝问题和按钮的翻译与可访问文案。切换语言会更新已有提示，不改变授权或重试决策。
只有新建的 `TerminalPane` 会把一次输入焦点重试排到首次布局完成后，并重新核验其仍可见、focused 且没有阻塞提示。
已连接 pane 聚焦原生 IME proxy；连接中的 pane 聚焦不接受文本的 `FocusScope`，承接 Enter/Space 而不缓冲或发送输入，
避免旧侧栏焦点再次打开连接。IME proxy 和远端输入仍要求 `connected`，安全覆盖层继续优先持有焦点。
组件身份不变时，terminal identity、分屏聚焦、连接、可见性及 divider release 请求会同步使用同一焦点选择。
终端输入、resize、滚动和选区 callback 都携带终端 Tab UUID，应用只在该 UUID 属于当前窗口
pane tree 时才处理。
鼠标输入遵循同一所有权边界。`TerminalModel` 从当前私有 mouse mode 分别暴露 button 与 wheel 能力，
并按程序选择的格式生成有界事件：默认 X10、UTF-8 1005、URXVT 1015、SGR 1006 或 SGR 像素坐标 1016。
原始 DEC 私有模式跟踪器可跨 transport read，并在编码前应用同一序列中的全部 mode 参数。SGR 1016 使用实测的
物理指针位置，绝不把字符格坐标冒充像素。SGR 1006 的
release 保留按下时的按钮、读取 release 事件发生时的修饰键，并以小写 `m` 结束；传统 X10 release 使用按钮码 3。
纵向滚轮映射 xterm 按钮 4/5，横向滚轮映射 6/7，Winit 可跨平台识别的 Back/Forward 侧键映射 8/9。领域编码器
也有界支持标准辅助按键 10/11，但没有可移植身份的平台 `Other` 按键绝不猜测映射。协议编码与 UI 交互策略分离。
Settings 提供两种策略：标准 xterm 模式按 reporting
原样转发未命中目标的 button 手势，`Shift` 作为本地选区绕过键，`Alt`/`Option` 只作为 xterm modifier bit；识别到目标时先处理目标，按住
`Shift` 则跳过目标打开。默认即为标准
xterm 模式。选择加入的 **Local selection priority** 模式让普通左键拖动保持本地选区，按住 `Alt`/`Option`
才开始远端 button 手势。`TerminalPane` 在该手势的所有上报中省略 Alt/Option 修饰位，按同一键转发的无按键指针移动也使用该规则。
两种模式下滚轮都继续遵循 reporting，`Shift` + 滚轮使用本地 scrollback；每个归一化
滚轮单位都会生成一条标准 xterm wheel report，UI 到 application 的单一源事件最多有界为 256 条。`TerminalPane` 在 button down
时确定唯一 owner；Slint pointer capture 使指针离开 grid 后的 motion/release 仍沿用该 owner，cancel 时则在
最后一个有界 cell 使用最近一次 pointer 事件的修饰键发送匹配 release，再清理 owner。motion 每个显示帧只
保留最新 cell；bridge 重验 pane UUID 后才把字节发送给对应 worker，motion 队列满属于可丢弃的正常背压，
press、release、worker 关闭和路由失败仍保持可观察。Tokio command queue 会为这些可靠事件保留一个槽位。
关闭 reporting 时，既有的直接本地选区和滚动 fallback 继续生效。
焦点移到另一 pane、分隔条或其他窗口控件时会清除该局部选区；终端上下文菜单的 Copy 会将选区保留至动作完成。
reporting 开启时只为本地 owner 显式打开该菜单：标准模式使用 `Shift` + 右键，本地选区优先模式使用普通右键；
后者的 `Alt`/`Option` + 右键仍属于远端。
alternate-scroll 是终端默认模式，只在确实处于备用屏时启用 wheel 能力，绝不会启用 button reporting。没有 mouse reporting 时，
每个滚轮单位按当前 application-cursor 模式转换为上/下方向键序列；tmux 在 `mouse off` 的 copy mode 中由此接收滚轮，
模型与 bridge 都不按 tmux 程序名识别。`TerminalSettings::alternate_scroll_to_home` 为用户选择加入的 application 输入策略，
新配置和旧配置缺省均为 false。bridge 每次 pointer 事件读取当前设置，alternate-scroll 输入最多重复 256 组完整的 `Up/Down + Home`，
每个上下键之后发送一次无修饰 Home，请求目标行的行首；实际结果由接收程序的按键绑定决定。Home 复用支持 application-cursor 模式的编码器，
全部字节通过同一条 worker command 发送。鼠标上报保持优先；主屏、横向、被拒绝的事件及非滚轮输入不追加 Home。
此策略不识别程序名，不改绘制层光标坐标，也不改变键盘输入。
主窗口和独立窗口的 `TerminalPaneGroup` 都通过 `WorkspaceShell` 将 `terminal-pointer-input`
转发给 application bridge，原样保留终端 UUID 和 pointer DTO。无窗口 Slint 回归将同一个滚轮事件
分别投递两种布局；仅测试独立窗口不能覆盖主窗口的 callback 连接。
焦点跟踪与 pointer reporting 分离。终端请求 DEC 私有 mode 1004 时，只有活动且非 modal 窗口中可见、
已连接且 focused 的 pane 才会在 focus-in 上报 xterm `CSI I`、在 focus-out 上报 `CSI O`。`TerminalPane`
只发布 terminal UUID 和布尔值。application bridge 在变更焦点或清理按键记录前，重验 FocusIn 的目标 pane 仍归属
发出通知的窗口且已连接。通过校验的焦点变更经可靠 worker 路径发送固定字节。
终端视图同时跟踪当前连接标识。即使 UI 刷新合并了中间的断开帧，重连后也会向新 worker 上报 FocusIn。
bridge 在应用状态锁内核对连接身份。可识别的物理键只有在当前焦点连接已接收其按下事件后，才会上报扩展协议的重复和松开。
切换 Tab 或 pane、窗口失去激活、打开阻塞 modal、断开连接或移除 detached workspace 都会清理此前已上报的焦点状态。
Terminal Edit 菜单意图以经过校验的 command + 有界 revision 留在 Slint。所有 pane 都观察该信号，
但只有 focused pane 调用既有局部复制、粘贴或全选操作；菜单路由不会把选区坐标或文字提升到
应用状态。
divider 手势只携带稳定的前序 divider ID 和标准化比例；`WindowRouter` 会对当前活动 `PaneTree`
重验，比例及重新发布的叶节点/divider 几何都由该树拥有。当 pane UUID、divider identity 和行数
仍匹配时，bridge 会原地更新既有 Slint model 行，保留 divider 的 repeater 实例和 pointer capture；
不匹配时才回退到常规全量 snapshot 刷新。
pane 焦点 callback 也使用同一套 identity 重验的原地布局更新，因此点击分屏 pane 后不会在下一次
按键前替换其 repeater 或透明 IME proxy；模型过期或结构变化时才回退到全量 snapshot 刷新。
worker 驱动的多窗口刷新共用有界、基于 generation 的 `AppState` pending gate。输出请求携带脏终端
UUID；一次 UI 事件只为当前可见 pane tree 中匹配的 pane 生成 snapshot，结构或非终端请求才回退到
完整路由视图。snapshot 构造前到达的请求并入当前批次，只有构造后到达的请求补排一次。隐藏终端的
输出因此留在 Rust 状态，直到后续完整路由刷新，而不会进入 Slint event queue。
`crates/axssh-app/src/app/terminal_presentation.rs` 为每个 Local、Serial、SSH 或 Telnet monitor 拥有独立、只由 dirty
输出驱动的呈现判定。当前 `WindowRouter` 路由把活动 `PaneTree` 中的终端动态分类为 focused 或
可见未聚焦；不属于任何活动 tree 的终端为 hidden。聚焦终端每轮 pending 输出都合并跨批次重绘：
等待最多一帧 60 Hz 的静默时间（约 16.7 ms，配置更高帧率时更短），从本轮首段到达起最多等待
两倍该时间（默认约 33.3 ms）。后续片段可推迟静默期限，但不能延长该硬期限；连续输出无需
停止也会发布。最终准入仍不能早于现有帧率期限，因此这些是合并预算，不是 GUI 显示延迟保证。
安静 250 ms 后重置 burst。GPU 和其它 non-software renderer 的后续连续输出在 500 ms 和 2 秒后
按 16/33/50 ms 自适应；软件 renderer 使用配置的聚焦周期，不采用该降档。持续无静默输出在
默认合并预算下可能接近 30 FPS，配置 FPS 是上限而非最低帧率。`AppearanceSettings` 以 FPS 持久化独立的聚焦和可见未聚焦刷新上限，范围为 1-120 FPS，默认分别为
60 FPS 和 4 FPS；设置值限制所有 renderer 的后续呈现节奏。可见未聚焦的 split pane 按设置后的周期
最多呈现一次，隐藏 Tab 不设置呈现 deadline。

`AppState` 只允许一个已排入或执行中的 UI refresh batch；UI 取走 batch 前的输出合并到该 batch，
snapshot 构造后的输出最多只补排一个 follow-up。终端保留一个有界 pending snapshot；解析输出后标记下一帧待提交，
其它 UI 刷新在呈现期限前继续使用已准入的快照，避免中间光标泄漏。每次新准入都会以最新快照
替换单槽 pending 的状态并合并旧 damage；慢 UI 不会因更晚的未准入输出而退回更早的已准入光标。
尚未准入的片段仍等待自己的期限；合并 damage 时不丢失先前脏行。初始 snapshot 若 `dirty_rows` 为空，且 cursor、
viewport 与 mouse-reporting 状态均与最近一次已发布 snapshot 一致，就不进入 Slint queue，因此只有控制序列的输出
不会触发重绘。Settings 预览和保存会通过 `WindowRouter` 发布新策略，并立即唤醒仍有 pending 输出的
monitor。路由 revision 只唤醒仍有 pending 输出的 monitor，使 pane 焦点或 Tab 变化立即采用新策略且无需轮询。
任一路由/策略 watch sender 消失时，receiver 会在这一次唤醒后移除，不会重试已关闭的等待分支。
原生窗口激活状态只在运行时维护：Slint
`WindowActiveChanged` 事件钩子通过 native window handle 将事件精确匹配到对应 `AppWindow` 路由，并通过同一路由
revision 发布变化；macOS UI 线程另以 500ms 间隔读取每个 `NSWindow.isKeyWindow()` 作为兜底，避免平台事件或句柄暂不可用
时遗漏激活变化。窗口失去激活时，该窗口内所有可见终端
（包括最后保持 pane 焦点的终端）都使用配置的可见未聚焦 FPS 上限。隐藏终端仍没有呈现
deadline。没有脏输出时没有 timer 唤醒。parser、协议应答、worker
错误、断开和 shutdown 仍立即处理；SSH 会在合并呈现批次中保留最早的 worker 接收时间。

光标可见性遵循 [DECTCEM](https://www.invisible-island.net/xterm/ctlseqs/ctlseqs.html)：
`CSI ?25l` 隐藏模型光标，`CSI ?25h` 在当前协议位置显示光标，两者直接进入下一次普通呈现，
没有独立光标 timer 或旧帧保留窗口。显隐独立于本地闪烁偏好，也不表示重绘事务。
普通帧合并之外，[同步输出](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md)
在 DEC 私有模式 2026 开启期间保留上一发布帧。同一个 VTE 解析器继续处理文本和控制序列，
DSR 和 DECRQM 按当前协议状态通过会话 worker 即时应答。独立或组合的 DEC 模式复位、
RIS、进入 VT52，以及从首次开启起算的 150 ms 期限均结束冻结。同一次冻结期间重复开启
沿用原期限。选区读取和链接激活在更新帧发布后恢复。

四协议 monitor 在安排终端重绘前，按顺序处理最多 64 个已经到达的 worker 事件，随后让出 Tokio，
并让已经到期的重绘优先于接收更多事件。此策略在 AxSSH 的 worker channel 边界内采用 Alacritty
的有界读取后唤醒方式：已到达的重绘片段有机会在发布前复位光标，持续输出也不会使呈现或其它任务
一直得不到执行。队列读取不在既定帧期限之外增加等待，不创建额外输出队列，已有聚焦/未聚焦/隐藏呈现策略继续生效。
应用若在未同步的绘制中保持光标可见、跨独立到达批次先显示再复位，或超过同步超时，仍可能暴露中间
位置；AxSSH 不根据屏幕内容推断最终输入位置。

对于 identity 匹配的 pane，bridge 还会保留已有 render-line 与 run `VecModel` 的身份：先通过
这些已被订阅的 model 原地写入新行，行数变化时也只 reset 同一 model，最后再更新外层 pane 行。
未变化的 pane/divider 行不会发送父 model 通知，terminal-only 批次也不会重建 SFTP 或无关 workspace
属性。因此可见 `TerminalGrid` 会直接收到输出 model 通知，不需要等待下一次焦点变化。
光标基于相同原因使用一个保留 identity、有界单行的 model。每份 snapshot 通过该 model 更新
行、列、可见性、形状、闪烁请求、颜色和显示字符。它是 `TerminalViewState` 唯一的光标状态，
没有并行标量字段或回退读取；全量和增量刷新共用同一份 snapshot 到光标的转换。
Slint 从保留的 model 派生网格光标、预编辑位置和透明 IME 代理位置，因此仅有光标协议状态的
变化不依赖焦点变化触发外层 DTO 刷新，也不替换已聚焦的输入代理。
终端专用批次应用 pane model 更新后，application bridge 还会调用 native winit 窗口的
`request_redraw()`。这只负责呈现唤醒，不改变 `TerminalSnapshot`、脏行选择、parser 行为、传输时序或有界刷新闸门。
它覆盖 Windows 和 Linux software surface 可能出现的情况：Slint model 已收到通知，但下一次 native frame 没有被排入，
持续输出因此不再需要点击窗口或重新获得焦点才能显示。其它平台也使用同一个小型请求，以保持 application-side contract 一致。
进程同时编译 Slint 的 Skia 和 software renderer。`AppearanceSettings` 拥有持久化的
`RendererPreference` DTO：Automatic 在 macOS 选择 `winit-skia`、在 Windows/Linux 选择
`winit-software`；GPU 选择 `winit-skia`，Software 选择 `winit-software`。配置读取与 renderer
选择会在首个 `AppWindow` 创建前结束，因此 Settings 草稿可保存并显示偏好，但不能热切换已运行的
renderer；它会在重启后生效。显式 `SLINT_BACKEND` 的优先级更高，选择权交给 Slint，因此仍可用
`SLINT_BACKEND=winit-software` 做有界诊断回退，且不会改变终端 model 或 worker 链路。macOS 的
Skia 默认表面使用 Metal，并由 Slint 的 softbuffer 提供回退。未设置环境变量覆盖时，若 Skia 在
Slint 绑定全局 platform 前选择失败，会只重试一次 `winit-software`。窗口创建、显示或 event loop
启动向上返回的 renderer fault 会写成有界的 `ax_ssh::diagnostics` 记录；macOS Automatic 仅在
GPU/Skia/Metal fault 后持久化一个不含秘密的本地回退标记，并在下一次 Automatic 启动时使用 software。
一次干净的 Skia 运行会清除该标记。这里明确不宣称能捕获 Skia 仅写到 stderr 的生成 Metal shader source：
Slint 的 renderer 是进程全局状态，Metal surface 存活后不能安全热切换。可复制诊断因此会把 shader
fault count 标记为 application-errors-only，并包含 renderer 来源、回退原因、Metal device 和实时窗口数。
`RendererPreference` 选择进程级 Slint backend；独立的
`TerminalDrawingPreference` 选择该 backend 内的终端网格绘制实现。当前唯一已实现且实际生效的路径是
`item-tree`，继续使用既有 `TerminalGrid` 保留式 Slint item tree。持久化枚举中的 `canvas` 只为未来批量
custom-paint 路径预留；在绘制实现及兼容性验证完成前，Settings 将其显示为不可用，不允许用户选择或保存。
该偏好不改变 `TerminalModel`、parser、PTY 几何或 Slint backend 选择。
`AppearanceSettings::software_presentation` 独立选择 macOS CPU 呈现实现。启动过程在首个窗口创建
surface 前将 `layer-images` 或 `damage-backing-store` 映射到进程内 softbuffer 开关。已有 surface
绝不热切换，其它平台 backend 不读取该值。
只有 `PaneTree` 的非根叶节点可以单独关闭。关闭意图会按所属窗口路由重新校验，随后折叠该叶节点、
只移除对应运行时 Tab、取消 pending probe，并异步 shutdown 仍存在的 worker。子 pane 中 local shell
正常退出，或 SSH shell 收到明确的协议 EOF/close，都会复用同一路径。workspace 根节点收到同一正常退出
会关闭其可见 Terminal Tab 及整棵 pane 树；随后复用普通 Tab 关闭选中规则，优先聚焦后一个 Tab，没有
后一个时聚焦前一个。SSH event stream 没有 EOF/close 即结束时仍是 transport 断开，因此连接、认证和
transport 失败状态继续可见；关闭可见 Terminal Tab 仍负责关闭整棵树。
其内部 `TerminalGrid` 接收更小的 `TerminalGridView` 和 `TerminalSelectionView` DTO：它绘制
有界 snapshot，并把指针、语义双击、逻辑行三击、滚动和上下文菜单手势转换成 callback；焦点、IME 输入、选区草稿和
resize 生命周期仍由 `TerminalPane` 保留。指针 callback 同时携带所在单元格和最近的插入边界；
`TerminalPane` 将鼠标拖选保存为行优先、左闭右开的边界范围，因此跨过一个单元格只会选中一个单元格，
再统一将该草稿规范化成绘制和剪贴板读取共用的包含式首末格。Rust 边界返回的语义单词和逻辑行范围仍为
包含式，并显式转换到同一本地半开表示。
终端目标激活遵循相同边界。按住平台主修饰键时（macOS 为 `Cmd`，其它平台为 `Ctrl`），指针移动或
按下主修饰键会让 application bridge 检查当前可见行和单元格并显示完整目标的下划线，远端鼠标上报开启时也适用。
左键点击时，application bridge 使用同一修饰键检查。识别出的目标交给本地 URL/文件处理器或 SSH SFTP companion，并消费该次点击。
目标处理成功后跳过源终端的焦点回调，让 companion 标签保持激活。
私有 parser 返回完整、有界目标的字符区间，`TerminalModel` 再将其映射回半开 cell 区间；`TerminalPane` 只短暂保存
`TerminalTargetHighlight`，`TerminalGrid` 在完整目标下绘制 accent 下划线并切换鼠标指针。松开
修饰键、指针离开、开始文本选择或滚动时会清除提示。目标点击仍会再次校验 pane UUID，并从
终端模型读取这一行后解析。私有 parser 只接受 `http://`/`https://` URL，以及以 `/`、`./` 或
`../` 开头的 Unix 风格远端路径；会移除终端常见尾随标点和 `:line[:column]` 诊断后缀，并拒绝
控制字符和过长文本。文字 URL 使用启动预编译的 `regex` 提取候选，经平衡 ASCII 括号/尾随标点处理后，
交给 [rust-url 的 WHATWG parser](https://docs.rs/url/2.5.8/url/) 校验。中文行文标点和引号即使没有空格
也会结束候选，因此 `#section-15)。HTTP` 截止于 `#section-15`；这是 AxSSH 文字提取策略，独立于 URL
语法有效性，percent-encoded 标点仍可保留。支持 Unicode 路径/主机、IPv6、查询及片段，返回原文而非
规范化 URL。同一字符范围用于目标打开和下划线提示，继续由终端已有的宽字符/软换行逻辑映射
到 cell。显式 OSC 8 链接优先于从可见文字推断目标。HTTP(S) 和本地 PTY 的文件链接在 blocking worker 中交给系统默认程序。
本地文件链接先核对主机名和规范化路径，并检查目标是否为可打开的普通文件或目录。
本地 PTY 输出的文字路径也交给系统默认程序；相对路径只依据经过主机匹配校验的本地 shell 工作目录解析。
SSH 文件链接要求当前连接与已保存端点匹配，并核对 URI 主机名。无主机名的文件 URI 使用当前 SSH 连接，
但单元格的 OSC 7 目录指向其他主机时拒绝定位。
远端路径始终复用现有 SSH/SFTP companion 路由：可用 companion 会被激活并导航；仍在主机信任、认证或
SFTP browser 启动阶段的 companion 会把有界路径保留在该运行时 Tab，待正常流程就绪后处理；没有
companion 时，新 SFTP Tab 只在运行期保存初始路径，随后仍执行独立且正常的 SSH 认证。目标文本和该
初始路径都不会持久化、写日志，或作为完整终端缓冲传给 Slint。
终端文件链接由匹配的 SFTP companion 列出目标并确认普通文件后进入有界下载队列。运行时传输 ID
标记可以调用系统默认程序的下载，连接代次检查和 SFTP worker 继续管理生命周期。
配置保存缓存父目录及保留天数。SFTP 缓存将私有副本原子发布到带标记的专用子目录，按完成时间计算有效期。
`src/app.rs:42` 这类文字路径要求对应字符格有可验证的工作目录。
私有终端渲染映射只在显式启用后，对可见、默认样式的普通 cell 添加有界语义色。
私有 `crates/axssh-app/src/terminal_render/highlighting.rs` 使用带命名捕获的单个 `regex` matcher，首次创建窗口前
预编译一次；有序、不重叠的字节 span 替代逐字节分类数组。
等级名称依据 [OpenTelemetry](https://opentelemetry.io/docs/specs/otel/logs/data-model/#severity-fields)
和 [RFC 5424 等级表](https://www.rfc-editor.org/rfc/rfc5424#section-6.2.1)：
TRACE/DEBUG/INFO/NOTICE/INFORMATIONAL 映射为 Information，WARN/WARNING 为 Warning，
ERROR/FATAL/CRITICAL/ALERT/EMERGENCY 为 Error，使用 ASCII 完整词边界、不区分大小写。
该表仅作为词汇来源；此覆盖层不解析 syslog PRI，也不推断整条日志的实际等级。
HTTP 捕获要求响应协议/版本前缀、[Common/Combined 访问日志](https://httpd.apache.org/docs/2.4/logs.html#common)
中的带引号请求字段，或明确的 `http.response.status_code`、旧 `http.status_code`、`http_status`、
`http_status_code` 属性。HTTP/1 响应语法依据 [RFC 9112](https://www.rfc-editor.org/rfc/rfc9112.html#section-4)；
HTTP/2、HTTP/3 前缀仅作为诊断文字摘要识别，不视为线上状态行。
[RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html#section-15) 定义 1xx–5xx 类别；AxSSH 将
1xx/3xx 映射为 Information，2xx 为 Success，4xx 为 Warning，5xx 为 Error。仅状态码捕获区间着色，
上下文保留原色；裸数字和旧普通状态词/短语没有回退识别器。
识别条件仍是不超过 512 字节、每字节对应一格的 ASCII run，默认前景/背景且无 inverse/dim/hidden 样式，
不拼接不同 run 或软换行行。编译失败只报告一次并关闭可选覆盖，不记录终端内容。URL 和可操作的 Unix
路径不参与常驻覆盖；目标点击交给 AxSSH 处理，平台主修饰键负责短暂 accent 下划线。默认颜色从当前 Terminal
色表派生；Settings 中的规范化 `#RRGGBB` 可按状态类别覆盖。语义高亮不会替换显式 ANSI 16/256/真彩色前景。
渲染器先解析程序颜色和反色，再选择可选语义前景，最后只对最终可见前景执行一次 HSL lightness 调整；
`dim` 合并进同一次调整，背景、选区和光标保持不变。
它的 `key-pressed` 仍作为特殊键和终端控制组合键的 Slint fallback；可打印字符、Shift 文字和已提交的
IME 文本继续通过原生 `TextInput.edited` 路径。已显示的 Winit 窗口还会在 Slint 分发每个按键前记录
原生修饰键快照。macOS 的物理 Control 终端组合键从这个原生边界直接分发并阻止再次进入透明文本代理，
而已配置的应用快捷键继续走原生菜单路径。这样能保留合成 System Events 输入的事件级修饰键，同时不绕过
普通文本或 IME 组合。
透明终端输入代理会发送并清空已提交文字，不拥有可编辑文档。在已配置的终端编辑动作和正常终端按键路径
优先处理后，两个 fallback 都会消费未处理的主修饰键 Z/Y（包括 Shift+Z），防止 TextInput 的撤销/重做
访问已清空文字的旧位置。物理 Control+Z/Y 继续由终端编码器处理，普通文本字段保留 Slint 原生编辑历史；
主窗口与独立终端共用这条规则。
`AppWindow.log-keyboard-event` 在排除快捷键录制和安全提示后，只上报已处理的临时控件按键。
原生菜单命令改走独立的固定 ID menu-action 路由，因为 Slint 不提供鼠标或 accelerator 来源。
diagnostics 边界把所有文字键或粘贴统一转换为固定 `Text` 标签，只接受白名单 route/action；
原始文本和文本长度都不会成为 tracing 字段。

`SettingsPane` 接收只读 `SettingsViewState`，复制到私有可编辑草稿，并把每轮修改合并为
即时内存预览。预览只更新当前应用、Theme、终端和布局，不读取字体文件或写入配置；关闭意图才
携带稳定的 Settings Tab ID，Rust 在异步资源注册和持久化成功后关闭该 Tab，失败时保留草稿与当前预览。
每个分类详情区都可独立滚动，Settings 导航和搜索标题保持固定。未持久化的全局搜索对分类名、
设置标题和说明执行大小写无关匹配；选择结果会清空查询、打开对应分类并回到该分类顶部。查询和
结果模型只属于 UI，不会进入 `AppSettings`、持久化、diagnostics、worker 或 transport。
菜单或原生平台只提供只读的目标 section；用户在设置页导航时的当前 section 由组件自身持有。
`SessionEditorPane` 对 `SessionEditorViewState` 使用同样模式：只有传入的
draft identity 改变时才重置私有字段，用户输入不会反向修改 Rust 快照。其滚动视图根据编辑内容的
preferred height 显式设置 viewport height，因此内容高于当前窗口时，所有字段仍可通过滚动访问。`in-out` 仅保留给
同一局部草稿的嵌套编辑控件；显示文案、dialog 文本和视觉状态都用绑定计算，不重复保存。
密码和保险库口令是编辑器私有的秘密草稿：每次打开都为空，提交后立即清空，绝不进入只读
source snapshot。保存 profile 时密码可以留空；保存密码开关和凭据后端只是明确的保存意图，
未启用保存时后端选择不参与处理。
编辑器的“已保存密码”状态只读取当前非敏感后端引用。“清除已保存密码”复用管理确认弹窗，
确认后携带 profile UUID 单独提交 `clear-saved-password` 命令，立即执行，不提交或重置本地草稿。
`AppSettings` 还持有有界的 `SftpTransferFilterSettings`：共享系统杂项预设、启用开关和用户文件名
模式。由于任一传输端都可能采用其它操作系统，所有客户端均包含 Windows、Linux 和 macOS 的预设名称。
Settings > SFTP 通过可滚动、只读且可复制的列表展示内置规则。
application bridge 将生效的 basename 模式传入上传和下载 intent，SFTP 领域用同一个 `*`
匹配器处理直接条目和递归发现，因此传输过滤与浏览器的 Hidden 显示开关保持分离。SFTP 草稿
中的恢复操作会启用共享预设并清空自定义模式。
编辑器还包含 SSH-only、非敏感的 `sftp_remote_path` 和 `sftp_local_path` 字段。
它们只是本地草稿：修改时不会打开任一目录，保存时也不会改变已经运行的 Tab。

`OverlayHost` 拥有 Group/Profile 管理弹层的开关和草稿，并从单个 action 派生标题、消息和
按钮表现；只有确认后才向上发送管理命令。所有阻塞式 dialog 共用 `ModalFrame`：一层遮罩、
居中的 surface、响应式尺寸上限、焦点转交和 Escape 取消行为。带文本输入框的弹窗打开时会聚焦主要
输入框。认证弹窗按提示类型聚焦密码、私钥口令或保险库密码输入框。SSH 主机密钥与认证弹层仍是
刻意保留的例外：可见性和 prompt identity 仍是 Rust 安全 phase 的只读输入。UI 只能提交
confirm/reject/authenticate/cancel 意图，不能在 Rust 接受状态转换前自行隐藏弹层。

`OverlayHost` 同一时刻最多呈现一个 dialog。安全提示优先于本地管理或 workspace-file
dialog；被覆盖的本地 dialog 与其草稿保持不变，安全决策结束后恢复。任一 dialog 打开时再次
请求本地 dialog 会被忽略，避免替换未保存输入。派生的 `modal-open` 会禁用 application
菜单动作并回传 `WindowRouter`。当前活动 pane 的非阻塞 notice 也由该窗口层显示，但不设置
`modal-open`；阻塞式 dialog 会暂时覆盖它。
Router 还独立把 active Tab 的 pending security phase 视为
locked，因此 Tab 激活、循环、排序、关闭、pane command 和 workspace 转移都不能与 UI 状态
callback 竞争。按 Tab 归属的 terminal connection notice 刻意继续保持非阻塞。

## 事件流

1. Slint callback 只产生已保存 profile ID、唯一 Tab ID、终端按键/修饰键、
   草稿字段、保存并连接意图、信任决策或一次性临时秘密等小值。认证秘密经专用
   `SecretTextInput` 传递，应用接收后或用户取消提示时都会清空 UI 中的值。
2. 每次打开 profile 或本地 shell 都会创建新的终端 Tab UUID，即使另一个 Tab 使用
   相同目标。已保存连接的输入、resize、输出、重试和关闭按 `tab_id + profile_id +
   attempt_id` 路由；本地操作按 `tab_id` 路由。未知 SSH 主机会启动绑定该 Tab 的可取消
   探测，但传输仍拒绝。
   工作区 Tab 顺序是仅在内存中的展示状态：拖拽释放会把 Tab UUID 和受限目标位置交给
   `AppState`，它只重排现有 Tab 列表。按住期间 Slint 保留半透明的源槽、高亮目标槽，
   并在指针位置绘制不可交互的 Tab 副本；不会创建第二个运行时 Tab。前置 UI 序号从当前
   列表位置派生，而 `#1` 这类实例后缀仍是稳定标题的一部分。Previous/Next Tab 意图会让
   `AppState` 在同一列表中激活相邻 UUID 并首尾循环；零个或一个 Tab 时状态不变。每个
   Slint Tab 条会通过调整本地 `Flickable.viewport-x` 保持激活 Tab 可见；这项仅用于呈现的
   滚动不会持久化，也不会跨越应用边界。激活快照到达时 Tab 条不主动夺取键盘焦点；其
   `FocusScope` 仍可通过键盘导航到达，并在直接指针操作时获得焦点。选中的终端 pane 则在布局
   完成后将焦点交给透明 IME 输入框。
   SSH Tab 还独占当前
   连接阶段：idle、可取消的主机密钥探测、等待主机密钥确认、等待认证或读取已存凭据；不再
   存在全局的 probe、信任或认证等待槽位。
3. 用户明确确认后，控制器才原子持久化精确指纹。密码 profile 通过 Tokio blocking
   边界读取已记住的凭据或打开密码弹窗；会话编辑器也可以直接提交新的内嵌密码，空值
   保留既有后端引用；非空值可作为 **Save & connect** 对应 Tab 的一次性秘密，只有勾选
   **Save password (optional)** 时才会在 profile 保存前更新所选后端。若请求加密保险库但未提供
   保险库口令，保存会为该 profile 生成随机解锁密钥并保存到系统凭据后端，SSH 密码仍保存在加密保险库中；密钥不会暴露给 UI；系统凭据后端可能请求授权。既有用户管理的保险库记录仍是保险库记录，解锁时仍需要
其保险库口令。私钥 profile 在 UI 线程外加载
   所选路径，只有加密密钥无法空口令打开时才请求一次性 passphrase。SSH agent profile 不读取
   凭据存储，也不打开秘密输入弹窗；主机信任建立后由 worker 连接当前运行时 agent。安全覆盖层只渲染活动
   Tab 的等待阶段；非活动 Tab 保留自己的提示直到被激活，认证提示切换时会先清空其中的秘密输入。阻塞式
   dialog 显示期间当前窗口保持在该 Tab，直到 dialog 被处理；非活动 Tab 的后台 prompt 不会抢占焦点。
   SSH transport 还会读取平台用户的有界 OpenSSH `known_hosts` 文件。未撤销的精确匹配属于共享信任；
   profile 冲突、变更密钥、坏记录和文件不可读都不会放宽信任。精确匹配 `@revoked` 时在认证前拒绝，
   普通确认不能绕过。未知确认追加观察到的公钥；变更确认原子替换匹配 host 的非撤销记录，同时保留
   注释、无关主机和撤销记录。移除撤销记录是独立的显式动作，不能作为 profile 指纹回退。
4. Settings > General 持有新记住 SSH 密码的默认后端：默认是应用加密保险库，也可以显式选择平台系统凭据库。
   普通密码弹窗会以该设置初始化后端选择，也可以只为本次提示覆盖选择；未勾选 **Save password (optional)**
   时不会使用该选择。会话编辑器只用既有后端或 Settings 默认后端初始化选择器；未勾选
   **Save password (optional)** 时，内嵌密码只供 **Save & connect** 使用一次，单独保存会丢弃该密码。
   勾选后才把密码与 profile 事务性写入所选后端；缺少保险库口令时会把随机隐藏解锁密钥保存到系统凭据后端，不会把 SSH 密码后端改为系统凭据库，也不会创建无法解锁的保险库记录；
   秘密不会返回 source snapshot 或写入 profile。修改默认值不会迁移或破坏既有凭据。删除 profile、切换为私钥或 SSH agent 认证，或拒绝已
   保存密码时，会事务性删除该引用的凭据，但不会停止已经打开的终端 worker。
   明确的“清除已保存密码”操作共用后台凭据删除与回滚，包括受保护的自动解锁条目及旧本地解锁文件；只在原 profile
   副本上清空后端引用和解锁标记并提交，不改变编辑器 draft UUID、主机信任、系统识别缓存或 worker。
   只更新持久化 store 中该 profile 的字段，内存中尚未保存的 Settings 预览不会随之写盘或被重置。
   只读状态刷新不会重置局部输入；回滚持有执行该次变更的同一 CredentialStore 实例。
   所有 `SessionStore` 持久化路径
   共享一个进程级异步闸门，profile 保存和删除另为每个 profile 保留互斥 mutation token；在修改凭据前和替换
   `SessionStore` 前都会重新核验原 profile。已被后续操作取代的事务会在释放闸门前恢复自己的
   凭据备份；凭据后端引用也必须用同一个 token 提交，且只有密码认证 profile 才能写入。
   主机密钥确认同样占用共享异步闸门及其 profile mutation token：known_hosts 和配置文件操作都在
   Tokio blocking task 中执行，每个提交点都会重新核验 profile。普通确认先记录 known_hosts，再写入 profile 指纹；
   撤销密钥确认先清除并提交 profile 指纹，再尝试删除 `@revoked` 记录。删除失败时撤销记录仍是
   权威拒绝来源，已清除的 profile 指纹不能绕过它。两个文件不属于同一个操作系统事务，因此该
   顺序保证部分失败时仍保持默认拒绝。保存完成后也只关闭发起该操作且 Tab/draft identity 仍匹配的编辑器。
   重连计时器只保留 profile UUID；延迟结束时重新读取当前 profile，SSH、Telnet 和 Serial worker 启动都会拒绝已经不再与该定义相等的旧 snapshot。
   Serial 在异步串口发现完成后、真正创建 worker 前还会再次校验；凭据读取有明确的超时，凭据写入的超时只作为可观测的软截止，仍会等待不可取消的 blocking 操作完成后才释放持久化闸门，以保持写入顺序。
5. 终端表面让 Slint 与原生 Winit 输入共用一个应用层键盘边界。归一化事件
   保留逻辑键/文本、物理 `KeyCode`、`KeyLocation`、修饰键快照、composing、repeat
   和 synthetic 状态。Slint 的 `key-pressed`、已提交的 `edited` 与粘贴事件和 Winit
   `KeyEvent` 构造同一种边界对象；已提交文本和粘贴故意不携带物理身份。终端表面把
   Slint 特殊键（包括 F1-F24）转换成与 UI 无关的终端键值；平台对 `Shift+-` 仍上报
   `-` 时只在该映射层后备转换为 `_`。`crates/axssh-terminal/src/terminal/input.rs` 生成控制字节、普通 CSI、
   application-cursor SS3 方向/Home/End 序列，以及带修饰键的 xterm 导航/功能键序列。物理
   数字小键盘不再为终端私有的 application-keypad 模式单独拦截；其文本或逻辑键与其他键盘输入一样
   走标准 Slint/Winit 路径，物理 `KeyCode`/`KeyLocation` 只作为事件元数据保留。NumLock、IME
   和带修饰的小键盘输入因此继续使用平台标准行为。透明、随光标定位的 `TextInput` 是原生文字和 IME 代理：特殊键
   与终端控制组合键优先走原生 Winit 边界，未被原生截获的事件再走 `key-pressed`，可打印字符、Shift
   文字和 IME 提交只通过 `edited` 进入；预编辑保留在局部 UI 状态。应用边界先记录 Winit
   `ModifiersChanged` 的事件级状态，再还原物理 Control、Command、Option、Shift 语义。macOS 物理
   Control 终端组合键使用这份快照，并跳过已配置的应用菜单 accelerator；缺失修饰键更新时才把 AppKit
   当前聚合状态作为 fallback。这样合成输入与左右 Control 保持一致，又不会让普通文字走终端编码器；
   已提交的 IME 和粘贴文本显式使用空修饰键，不能继承仍按住的快捷键。
   所有跨越 Slint 边界的键盘 callback 都使用
   `crates/axssh-app/ui/components/keyboard-input.slint` 中的有类型 DTO：`KeyboardEvent` 统一承载逻辑/物理事件，
   终端路由和诊断只增加各自所有的上下文。Rust 每次只把 DTO 转换一次为
   `NormalizedKeyboardInput`；快捷键格式化、终端直发判断、日志和终端编码不再从独立的文本与修饰键参数重构事件。
   `TerminalSettings.option_as_meta` 默认关闭，因此 Option
   文字和死键走文本路径；开启后 Option 组合键按终端 Meta 编码。`TerminalGrid` 只会在
   已连接且局部 preedit 非空时显示它，不依赖远端光标可见性或闪烁相位。TUI 隐藏协议光标并自行绘制
   光标时，本地拼音组合仍可见；只有已提交文本进入终端输入 callback，组合文本不会经由网格的手势 callback 跨越组件边界。
   Windows/Linux 保持 Alt
   终端输入，同时 Ctrl+Alt 的可打印文字可保留为 AltGr 文本。普通 `Ctrl+C` 保留为 PTY
   输入；终端获得焦点时 Ctrl 组合优先。剪贴板操作在 macOS 保留 `Cmd+C/V`，其他平台
   使用 `Ctrl+Shift+C/V`。工作区命令使用平台主修饰键。选区复制留在 UI，粘贴内容作为有界 shell 输入发送。
   粘贴是一个 `KeyboardEvent` 事务：终端模型移除 ESC 字节，把 CRLF/LF 规范化为 CR；DEC 2004 激活时，
   将完整 payload 包在 `CSI 200~`/`CSI 201~` 中。空 payload 和超过 4 MiB 的 payload 会被拒绝；worker
   队列只接收一次有界事务，各 transport 再按 16 KiB 分块写出，因此分块不会破坏 bracketed-paste 的完整包围语义。
   默认的可选右键行为根据是否存在选区选择复制或粘贴。启用
   `copy_selection_on_select` 后，完成鼠标选区和 Select All 都在本地复制，直接右击始终粘贴；
   此模式覆盖独立的右键偏好，选区和剪贴板文字仍不会离开 Slint。
   Winit 原生过滤器在 UI 线程为当前事件保留一份带窗口 ID 的键盘快照。获得焦点的 TerminalPane 在处理快捷键后
   分派该快照，输入法预编辑交由 TextInput，提交后才走终端输入。Rust bridge 在发送前再次检查 pane 所有权和连接状态。
   有界的物理按键集合把释放事件关联到发出按下事件的 pane。`TerminalModel` 为主屏和备用屏各维护一个有界 Kitty 模式栈，
   按会话维护 xterm `modifyOtherKeys`。模型选择协商后的编码，查询应答进入现有有界协议事件队列，完整重置清除协商状态。
   活动终端报告 connected 前，原生文字/IME 和应用终端按键路由都不可交互；Rust bridge 会再次
   检查连接状态，因此焦点变化或迟到 callback 也不能在建连期间排入终端输入。
   键盘路由和主要 application callback 使用专用 `ax_ssh::diagnostics` debug target。特殊键
   使用稳定名称，所有可打印、IME、密码和粘贴文字只记录为 `Text`。功能调用事件只包含固定
   action ID 与结果，不记录 callback 的路径、名称、主机或秘密值。默认 INFO 过滤规则关闭
   该 target，仅在排障时显式开启。
   独立的 `ax_ssh::latency` debug target 只记录本地序号、固定阶段、结果和单调时钟微秒耗时，
   用于测量 UI 到 worker 请求、SSH command 排队、russh 调用，以及远端输出到 UI 调度/应用；
   不记录输入/输出内容或长度。`first-output-after-input` 只是时间上的后续输出观察，不能证明
   异步输出 chunk 就是该按键的服务端回显。
6. 每个已保存连接的终端 Tab 最多持有一个 transport worker。SSH 只在完成信任和认证后
   启动；Telnet 直接启动明文 TCP worker；Serial 先枚举元数据并解析已保存的 USB 身份，
   只有用户明确要求连接后才打开选定设备。同 profile 的重复 Tab 使用彼此独立的有界命令/
   事件队列。关闭 Tab 时先取消本地意图/probe 并请求断开，再移除 attempt 路由；清理任务继续由应用
   shutdown registry 持有，迟到事件不会更新其他 Tab，立即退出也会等待该 worker。
   SSH 信任与认证仍在进行时，worker 会继续等待并丢弃已经排队的 shell/SFTP 操作；只有明确的
   `Disconnect` 或 controller 被释放才会取消该连接尝试，普通操作必须等到 `Connected` 后生效。
   共享 russh client config 明确启用 `TCP_NODELAY`，避免少量交互 channel data 等待 Nagle
   聚合。Telnet 在 TCP connect 后也立即为 socket 设置相同选项。有界输入队列不设置 batching
   timer；worker 取出输入后立即发送。这些传输设置能消除客户端附加等待，但不能消除远端 PTY
   或 Telnet 服务端回显必需的网络往返。交互 SSH PTY 请求同时启用 `OPOST` 和
   `ONLCR`，使远端普通换行回到第 0 列，避免裸 line feed 在本地终端模型中逐行累积列偏移。
   SSH PTY 使用 `xterm-256color`，并通过 channel environment 请求 `COLORTERM=truecolor`。
   OpenSSH 服务器需通过 `AcceptEnv` 显式允许该变量；拒收不会导致 shell 请求失败。
7. 本地终端 Tab 持有一个 `portable-pty` worker 线程；它在 Tab 生命周期内独占 child、reader、
   writer、resize 状态、有界命令/事件队列、取消标记、child-killer handle 和所有线程 join。
   shutdown 会设置取消、唤醒 worker、强制终止隔离的 Unix PTY 进程组或平台 child、关闭 PTY
   资源，并异步等待 worker 可 join。与最后已应用行列数相同的重复尺寸会在调用平台 PTY resize
   前丢弃；满事件队列的反压可响应取消，不会卡住 reader。worker shutdown 使用固定超时，不会
   无限等待；controller 会保留 child-killer 兜底，直到 worker 收尾明确清除它。
   子进程启动前，本地 PTY 设置 `TERM=xterm-256color` 和 `COLORTERM=truecolor`。Unix 上，native PTY
   创建后、shell 启动前，AxSSH 会在 PTY 行规程中启用
   `OPOST | ONLCR`。普通子进程输出的 `LF` 因而以 `CRLF` 到达终端；刻意将
   terminal 切换为 raw 输出的程序仍自行负责控制字节。
   shell 启动按平台判断：`SHELL` 不可用时 macOS 默认使用 `/bin/zsh`；macOS 的 `zsh` 会收到 `-l`，
   由 zsh 正常加载系统/用户的 login 与
   interactive 启动文件；Linux 和其他 Unix shell 保持普通 interactive 启动模式，不强制增加 login
   参数。子进程启动前，如果 Unix 的有效 locale 是 `C` 或为空，会规范化为平台 UTF-8 locale
   （macOS 使用 `en_US.UTF-8`，其它 Unix 使用 `C.UTF-8`）；已有 UTF-8 locale 保持不变。Windows 的
   `cmd.exe`/PowerShell 不覆盖 profile 参数，保留各自原生启动行为。macOS 的
   `zsh` 还会检查标准 Homebrew 前缀中的可执行 `bin/brew`，仅将已存在的 `bin`/`sbin` 目录前置到
   该 PTY 子进程的 `PATH`。未发现前缀时继承的 PATH 保持不变；AxSSH 不会自行调用 `brew shellenv`，
   也不会修改用户的 shell 启动文件。
8. 每个真正渲染终端的 Tab 持有一个有界 `TerminalModel`。纯 SFTP Tab 从不渲染终端字符格，
   因此不创建该模型，只保留独立的浏览状态。`alacritty_terminal` 负责行、字符格样式、光标、
   scrollback、宽字符和 application-cursor 模式。终端生成的协议应答（包括 Windows
   ConPTY 启动依赖的光标位置报告、颜色查询和文本区尺寸查询）进入私有有界队列，并且只通过产生该输出的 Tab 当前 transport
   worker 写回；这些应答不进入 Slint、持久化或日志。未使用的历史终端解析器副本已移除。
   `TerminalModel` 将宽度和高度变化交给锁定的
   `alacritty_terminal::Term::resize`：放大时只能把真实 scrollback 行恢复到视图顶部。主屏 Detached
   视口在 resize 后也恢复有界 display offset；Follow 和备用屏继续保留各自的底部/备用屏语义。
   历史不足时，已有主屏内容保持顶部对齐，新增空行留在底部；模型不得向下滚动内容或伪造
   空白历史来强制将光标置于新底边。缩小时、备用屏、活动滚动区域、非底行光标和用户正在查看
   scrollback 时都走终端网格的 resize 路径。Alacritty 本地补丁按源格数映射软换行后的光标。
   行末宽字符占位只占显示格。`TerminalSnapshot` 只携带有样式的可见行及光标/mouse 元数据，
   transport 输出会原样进入该模型：裸 `LF` 只推进到下一行而不复位列，reflow 保留由此产生的状态。
   AxSSH 不会在终端 renderer 或 presentation 路径改写终端输出。
   不再重复构造扁平纯文本副本。非活动 Tab 的输出留在 Rust 状态；每个可见 pane 只把自己的有界字符格
   snapshot 送入 Slint event loop；更新统一使用
   `slint::invoke_from_event_loop` 和 `Weak<AppWindow>`，避免退出时保活窗口。
   DEC 光标可见性（`CSI ?25l` 与 `CSI ?25h`）立即改变模型中的光标可见性，独立于上述应用层有界重绘合并。
   只有同步输出（`CSI ?2026h` 与
   `CSI ?2026l`）可以控制呈现事务：parser 持续消费输出，UI 保留最后已发布的有界帧，直到标准结束序列或
   上游同步 deadline 释放；没有旧帧时不发布局部首帧。它不缓存无界输出，也不改变软换行/reflow、mouse reporting、worker 或 SSH transport
   语义。snapshot 保留协议光标形状和闪烁请求，以及隐藏文字和每种已支持的 SGR 下划线样式及颜色，Slint 不再用固定
   block 光标或本地对齐启发式替代它们。空白 run 压缩会保留反色空格：SGR 7 把前景色交换成可见背景，
   因此 TUI 隐藏协议光标并用该字符格自行绘制光标时不会丢失色块。SGR 21 使用双下划线并保留粗体。
   LNM（`CSI 20 h/l`）控制 LF、VT、FF 和 Return，IND 保持当前列。DEC 私有模式 1048 保存或恢复当前屏的
   光标，1049 用于切屏。47/1047 切屏不保存光标，47 保留备用屏内容，1047 退出时清理备用屏。
   SGR 5/6/25 的慢闪/快闪/稳定属性逐格进入 owned snapshot 和呈现 DTO。可见闪烁行使用本地
   250 ms、四步循环的 Slint timer，慢闪每 500 ms 切换、快闪每 250 ms 切换；背景、格几何、选区、
   原文和 Rust model 保持稳定。本地选区活动、终端输入失焦或断开时暂停闪烁并显示文字，与光标闪烁独立。
   DCH 的计数限制在光标及右侧字符格；DECOM 开启时 CPR 使用滚动区相对原点。
   DECSC/1048 还逐屏保存原点、自动换行和活动 G0/G1 字符集，1049 退出恢复主屏保存状态。
   XTSAVE（`CSI ? Pm s`）与 XTRESTORE（`CSI ? Pm r`）由终端模型为每个支持的开关或模式组保留一层保存槽。
   VTE 按参数顺序分派，协议处理器复用现有模式切换。47/1047/1049 共享活动缓冲槽，恢复时保留两屏内容。
   鼠标跟踪与坐标编码各有一组共享槽。1048 使用当前屏的光标槽。DECSTR 保留模式槽，RIS 清空，未保存的模式跳过。
   同步输出 2026 继续由 VTE processor 管理独立生命周期。
   `CSI ? 2 l` 进入 VT100 的 VT52 兼容模式。VTE 在该指令结束时切换字节解析，`ESC Y` 的两个地址字节可跨批到达。
   `ESC Z` 经当前连接的响应队列回送 `ESC / Z`。网格暂存 ANSI 边界、字符集和写入属性，使用全页坐标。
   模型编码 VT52 方向键和 PF 键，期间暂停 ANSI 鼠标、焦点上报及括号粘贴。`ESC <` 在同一屏恢复 ANSI 状态，
   `ESC c` 沿完整重置路径返回 ANSI。页面沿用当前面板或固定列宽，调整尺寸后保存的 ANSI 边界恢复全页。
   DECSCNM（`CSI ?5 h/l`）通过 core 显示投影交换默认前背景及 ANSI 黑白对（0/7、8/15），
   不改字符格、原文、SGR 反色属性或逻辑 OSC 调色板。其余索引和显式 RGB 保留身份。
   无新文本时也刷新 snapshot 的画布、光标和已有行；配置调色板改变时使反显默认色投影失效。
   OSC 设置/查询继续使用逻辑颜色，明确区别于 xterm 在反显时物理交换调色板的策略。
   DECSTR（`CSI ! p`，也接受零/默认参数）恢复已支持的光标、插入/原点/application-key 模式、
   字符集、新输出 SGR 和全页滚动边界并关闭 DECLRMM，当前屏保存光标回到 home；保留当前位置、两个缓冲及历史、
   自定义制表位、标题、逻辑调色板、LNM、DECSCNM 和鼠标/焦点/粘贴协商。
   自动换行遵循 xterm 411 回到 AxSSH 初始启用状态，明确区别于 DEC 表中的 no-autowrap。
   RIS 继续执行完整重置。
   DECCOLM（`CSI ?3 h/l`）在解析时立即选定固定 132/80 列页面，清当前页、home，恢复两个边界并关闭
   DECLRMM；重复请求仍清屏/home。两个缓冲按列截断/扩展，不把待清页面重排进历史。DECSTR 保留固定列，
   RIS 回到最近实测的自动布局；模式 3 查询报告选定宽/窄状态，与自动布局列数独立。
   该选择只改变终端页宽，不调整桌面窗口/字体或持久化设置。`TerminalSnapshot.fixed_columns` 驱动两种窗口的
   水平滚动和光标显露；IME 代理、指针及选区使用同一滚动网格，完整行下方预留滚动条空间。
   普通布局仍更新行数与格度量，固定列持续生效。application 先向同一 worker 排入尺寸更新再发送查询应答，
   重复同尺寸清屏也撤销页面选区。精确实测格距随页宽重算，使 PTY 像素、像素鼠标和 `CSI 14/16/18 t`
   一致；已有实测值时，查询在解析到达时冻结尺寸。
   DEC `ESC #6` 选择双宽单高行；`ESC #3/#4` 选择相互独立的双高上/下半行，`ESC #5` 恢复普通行。
   尺寸只作用于当前物理行，逻辑列容量减半，超出部分清除，光标/编辑/复制坐标同步裁剪。
   行属性随滚动历史和主/备用屏移动，不与相邻行重排合并。DECALN、RIS 和 DECCOLM 恢复普通行；启用
   DECLRMM 会将活动页恢复为普通行，模式启用期间忽略行尺寸请求。UI 按行缩放并裁剪文字/装饰，光标显露、IME、
   指针映射均使用同一行宽。
   DECSCA（`CSI Ps " q`）设定后续写入 cell 的保护属性：1 为保护，默认/0/2 为可擦。
   保护由 core cell flag 持有，与视觉 SGR 分离；SGR 0 保留它，DECSC/DECRC 保存恢复它，DECSTR/RIS
   重置后续写入属性。DECSED（`CSI ? Ps J`）与 DECSEL（`CSI ? Ps K`）仅擦除未保护字符，Ps 0/1/2
   对应光标到末尾、开头到光标、全部，包含光标格；按物理行的逻辑容量操作，不受滚动边界限制。
   受保护文字的样式/链接和行尺寸保留，选择性清屏不将可见行推入历史；触及双格字符时整字保留或清除。
   新插入/擦除的空格无保护并使用当前背景；普通 ED/EL/ECH 仍可擦除保护文字。保护标记随编辑、重排、历史
   和主/备用屏内容移动。活动页支持 DECCRA、DECFRA、DECERA 与 DECSERA。VTE 校验标量参数后分派，
   网格按 DECOM 偏移原点，再按每行的逻辑宽度裁切。复制按安全顺序遍历，只暂存一行，保留重叠源区的文字、样式、
   保护属性、组合符和链接。切中双格字符时按整字处理。DECERA 用当前背景清除字符和属性，DECSERA 略过受保护字符
   并保留被擦格的视觉属性。目标行尺寸与光标位置保留。
   DECLRMM（`CSI ?69 h/l`）启停 DECSLRM（`CSI Pl;Pr s`）；关闭时左右边界回到页边。
   模式关闭时，只有默认参数的 `CSI s` 保存光标；非默认或异常参数不会覆盖保存槽。
   core 将左右和上下边界组合用于换行、IND/RI、滚动和插删字符/行；DECOM 下 CUP/HPA/VPA、
   CPR 相对两个边界，相对移动不会重复加偏移。窄矩形滚动保护两侧格、不生成历史，露出格使用当前背景。
   插删字符、ECH 或矩形边缘切中双格字符时清掉整个字符；矩形换行在复制/重排时保持物理行，EL/ED/ECH 仍擦物理行/页。
   边界跨主/备用屏切换共享，resize、DECSTR 和 RIS 恢复全页；不新增 UI/持久化状态或远程权限。
   每个 DECRQM 查询按到达时报告 1015、1016，1016 在同时选中 SGR 鼠标模式时使用物理像素。
   `OSC 4`、`OSC 10`、`OSC 11` 与 `OSC 12` 以解析查询时的调色板应答，并沿用查询的 BEL 或 ST 终止符。
   `CSI 14 t` 回报文本字符格的物理像素范围，`CSI 16 t`
   回报取整后的物理单格高宽；布局度量就绪前两种查询共用有界的延后容量。小数物理格宽/高先乘列数/行数再取整；同一文本区
   像素范围用于 SGR 像素鼠标边界及本地/SSH PTY resize。窗口操作查询 `CSI 13 t`、`CSI 15 t`
   和 `CSI 19 t` 因模型不拥有窗口位置或完整屏幕几何而保持不应答，绝不把文本区尺寸冒充这些值。协议 callback
   共用容量为 16 的有序队列，队列满时记录诊断，超出上限的应答可能丢弃。VTE 0.15.0 本地补丁等待完整 BEL
   或 7 位 ST，丢弃已取消、负载超过 96 KiB 或参数超过 16 个的 OSC 字符串。
   终端模型处理 OSC 7 目录和 OSC 133/633 命令阶段。写入的格通过运行时编号共享上下文，随滚动、重排和网格编辑移动，模型最多保留 2,048 条上下文和 2,048 个命令退出记录。应用层核对当前 SSH 连接及已保存目的地，再处理用户点击。没有 OSC 7 目录上报时，终端中的绝对路径也走相同的定位流程；SFTP 按目标连接和目录请求匹配一次定位，在返回的列表中选中文件或进入目录。OSC 9;4 进度进入运行时标签摘要。替换连接会清除元数据与尚未接收完整的输入序列。
   `OSC 0` 和 `OSC 2`
   只更新运行时 Terminal Tab 标题；`CSI 22 t` 与 `CSI 23 t` 保存和恢复标题栈，空标题也是合法值。
   动态标题不会写入 profile 或 workspace。`BEL` 只产生短暂视觉提示。`OSC 8` 链接进入字符格前限制 URI 为
   2 KiB、可选 ID 为 256 字节。修饰键高亮按 ID 和 URI 分组，最多覆盖 128 个可见区间。省略 ID 时，每个开始序列拥有独立身份。
   链接由按住平台主修饰键的左键点击激活。文件链接的运行时代次在重连和恢复工作区时失效。
   `OSC 22` 按屏幕保存单个鼠标指针形状，通过终端快照传给 Slint。仅改变指针时复用现有渲染行。
   Slint 只在终端网格内应用该形状，链接悬停和本地拖选使用各自的指针。RIS 与输入流替换会清除两个屏幕的请求。
   `OSC 52` 剪贴板访问必须在 **Settings > Terminal** 中显式开启。有效目标为单个 `c` 或空目标别名，
   解码文本上限为 64 KiB，畸形负载被忽略。远端读取默认剪贴板时，先在对应 Tab 显示确认提示。
   只有 Allow 会读取默认剪贴板并向当前 worker 回写有界响应；Deny、20 秒超时、断开、重试或关闭 Tab 都会使请求失效。selection clipboard 访问仍关闭。
   有界事件由终端 monitor 取得后投递到 Slint UI 线程，worker 不直接调用平台剪贴板 API，剪贴板内容也不会写入日志或持久化配置。其余终端协议边界也是有意保留的：tertiary device attributes、除状态/光标（`5`/`6`）以外的 DSR 查询，以及窗口位置/完整屏幕查询（`CSI 13 t`、`CSI 15 t`、`CSI 19 t`）在 AxSSH 不拥有对应设备或几何时保持不应答。即使开启默认剪贴板访问，OSC 52 selection 目标也仍关闭。

   OSC 9、99、777 产生有界文本通知，应用按标签页和全局限流，并在交给桌面服务前复查开关及连接代次。
   OSC 9;4 继续更新标签页进度。OSC 66 单行缩放属性随字符格和样式段进入 Slint。OSC 1337 在终端输出路径解码
   有界的 PNG/JPEG，图片分块随网格滚动和编辑，Slint 只消费可见片段与共享像素。
   VTE 负责 Kitty APC、Sixel DCS 和 tmux DCS 分帧。终端模型按屏管理图片 ID、放置 ID 和像素预算。
   直接放置用随网格滚动的格引用，虚拟放置由可见 Unicode 占位符解析。输出 monitor 解码像素并通过原 worker 应答查询，
   发布沿用同步输出的暂停机制。Slint 复用共享的行片段，在文字上方合成 Kitty 和 Sixel 图像。
   tmux 包装仅接收 Kitty Graphics APC，两种协议均无权读取本机文件或共享内存。输入流替换和 RIS 使未完成传输和图像状态失效。
   OSC 5113 在当前标签页确认后接收一个普通文件。模型在内存中组装负载，应用核对连接及请求令牌，
   将临时文件发布到本机下载目录并阻止覆盖。OSC 5522 复用默认关闭的剪贴板开关、标签页读取确认和代次校验，
   支持纯文本和 HTML，格式枚举只回传可用类型。更换输入流时清除未完成的 OSC 会话。
   小屏窗口下限为 `520x360`；终端布局、持久化默认尺寸和模型统一使用非零的 `10x3`
   网格下限。Rust 的 `terminal_dimensions` 模块是模型、设置和各后端最大值的共享来源；由于
   Slint 不能导入 Rust 常量，Theme 保留编译期镜像。PTY 和 worker 入口继续保留独立的非零
   `1x1` 最小值，但共享 `300x100` 最大值，既允许窗口紧凑缩小，也不会向 PTY 发出非法的零尺寸 resize。窄屏时可通过
   现有侧栏收起动作优先为终端让出列数。
   `TerminalPane` 会把测得的网格、配置字体度量、终端 Tab 身份和连接状态变化合并到
   下一次 UI 轮转后，再请求一次最终 PTY 尺寸。初始化也会安排同一合并同步，并等待两个 frame
   后再发送，因此已连接 pane 在首次稳定布局时不会先用瞬时最小尺寸 resize 模型。Settings 修改
   字体后返回已连接终端时，与窗口缩放仍走同一条当前网格更新路径。列数为
   `floor(grid-content-width / cell-width)`，并夹位到共享的 10–300 范围。
   `grid-content-width` 指 pane `VerticalLayout` 中横向 stretch 的 `grid-clip` 内容项宽度，
   已扣除该布局左右 padding；它不是外层窗口、Tab 或标准化 `PaneTree` 的宽度。这样分屏与
   detached pane 都只按自身真实可绘制终端区测量。
   `TerminalPane` 在同一轮合并布局后还会发出有界的 `terminal-geometry` callback，携带 pane/grid
   坐标、实测 cell 尺寸和最终列行数；`WorkspaceShell` 使用与 presentation geometry 相同的主窗口/独立窗口
   offset 转发。Rust bridge 会把 Slint physical window size 与 Winit inner size 放在一起比较，并仅在签名变化时
   通过 `ax_ssh::diagnostics` 记录；右侧/底部余量和 fractional cell remainder 可以区分真正的空白条与正常的
   cell 取整。该诊断 payload 不包含终端文字、主机/路径、profile 标签或凭据。测得的尺寸只经 UUID 定向的
   `resize-terminal` callback 送至 `AppState`、对应 worker 与下一份有界 terminal snapshot；
   worker 和 router 都不推导 UI 字符格几何。
   纵向行数向下取整为完整行。网格从 pane 顶边开始；不足一格的高度和超过最大行数后的空间
   都保留在最后一行下方。只有 pane 低于三行保底时才裁切较旧的顶部行。同一内容区原点
   同时用于字符格、光标/IME 预编辑和指针行映射，完整行数也会沿既有 PTY resize 请求发送。
   `AppState::resize_terminal_with_metrics(tab_id, ...)` 是 UI 网格变化的单一应用入口：它同时携带字符网格
   和实测的小数物理 cell 尺寸，先请求指定可见 pane 对应 worker 的 resize，再立即调整该 Tab 的本地
   `TerminalModel`。本地与 SSH worker 同时接收字符和物理 PTY 尺寸；Telnet 只在对端接受选项后发送 NAWS；Serial
   没有远端终端尺寸契约，因此 worker 请求为 no-op，同一入口只调整本地模型。任何 UI resize 被接受后，应用都会安排可见 pane 刷新。
   该 UI 任务实际执行时才从 `AppState` 复制当前快照，而不应用先前
   worker 事件已捕获的旧快照；因此已经排队的 Output 不会在用户持续拖动窗口时把界面
   恢复为旧网格。worker 随后到达的 `Resized` 仍只作为传输确认。
   几何上报不要求 transport 已连接。恢复的 `10x3` 历史模型在连接/认证期间就会按实测 pane 尺寸重排，
   尚无 worker 时也可更新本地模型；已有 worker 时复用有界 resize 路径传递最新尺寸。
   键盘和 IME 输入仍必须等待连接完成。屏幕缩放或字体度量变化时，即使字符行列数不变，也可更新物理尺寸。
   SSH 与 Telnet 输出以有界的 16 KiB 批次跨越 worker 边界；只有输出缓冲区从空变为非空后才启动
   一次性 16ms flush，因此空闲连接没有循环输出 timer。终端输入后观察到的首个 SSH 输出会立即
   刷新当前批次，降低交互回显的本地绘制等待，同时不做本地预测或重复回显；持续的无关输出仍
   保留批处理。本地 PTY owner 通常阻塞在有界命令通道，仅每秒兜底检查一次子进程退出；PTY reader
   关闭会立即唤醒 owner，并在最多一秒内使用 25ms 快速确认，输入、resize 和 shutdown 复用同一事件
   唤醒路径。Local、Serial、SSH 与 Telnet monitor 都会立即解析每个 worker 事件并回送终端
   协议应答；只有 UI publication 按上述 focused 自适应、配置后的可见未聚焦 FPS 或 hidden 策略合并。
   错误、断开、shutdown 和 worker 清理不会等待呈现 deadline。
9. macOS 主窗口保留原生红绿灯控件，隐藏原生标题文字，并将 Slint 内容延伸到透明的
   原生标题栏。Winit 属性 hook 在主窗口 adapter 创建时设置这些属性，早于原生窗口显示；
   一次性作用域在组件构造失败时也会清理，独立窗口和 popup 不继承主窗口的标题栏属性。
   renderer 的所有选择与回退路径共用此 hook。原生视图、独立窗口标题栏动作、应用图标/
   菜单初始化和位置恢复均在首个真实原生事件内执行，先于几何采集，不再依赖固定启动 timer。
   工作区 Tab 条占用这一行，在红绿灯旁保留固定 80px 前沿，不随侧栏宽度改变；
   另外保留 36px 尾部间距，位于终端分栏按钮之前。
   侧栏和收起控件从标题栏下方开始。标题栏底部分隔线横贯主窗口，包括红绿灯留空；
   其他平台的分隔线仍从侧栏右侧开始。主窗口 Winit 内容视图禁用 AppKit 的自动客户区
   标题栏拖动。红绿灯留空、Tab 下层空白区和分栏按钮前的间距在按下左键时，通过 Slint
   命中区显式调用 Winit 系统拖窗；区域使用 Theme 的实时行尺寸和 Slint 逻辑坐标，不再
   根据移动中的鼠标位置以 AppKit 固定矩形重新分类手势。Tab 与标题栏按钮仍独占各自的
   点击和重排手势，原生红绿灯继续由 AppKit 处理。
   Windows 和 Linux 的主窗口 Tab 条位于应用菜单顶栏下方并从侧栏右缘开始；其未覆盖空白区
   只处理 Tab 选择和重排，不会移动窗口。
   macOS 独立窗口保留原有的原生标题栏布局；Windows/Linux 独立窗口使用紧凑的无边框返回/窗口控件行。
10. 平台菜单的 Settings 和 About 意图分别把同一个单例 Settings 工作台 Tab 打开到
    General 或 About。它与正在运行的 SSH/本地终端 Tab 一起留在可见工作区 Tab model
    中，因此激活 Settings 不会移除返回活动终端的路径。Settings Tab 已存在时再次按其快捷键，
    只激活既有 Tab，不会创建第二个 Settings 实例。Close 会在草稿持久化成功后移除该单例
    Tab，绝不影响任何终端 worker。页面切换时未保存草稿仍由 Slint 持有；只有 Settings Tab
    关闭会跨入应用边界。About 展示产品用途、package 版本和构建 revision 只读元数据，标明
    应用使用 `GPL-3.0-only`，并嵌入 Slint 标准 `AboutSlint` 署名组件。其支持操作只通过现有
    AppWindow callback：Report a bug 打开 AxSSH issue tracker，Open log folder 打开进程持有的
    滚动日志目录，Copy diagnostics 只把版本、revision、系统、架构和构建类型写入剪贴板。
    不上传数据，也不把配置、主机、路径或凭据字段暴露给 Slint。会话侧边栏不再重复 Settings/About，
   并从平台窗口顶栏下方贯穿工作区高度；
   macOS 标题栏内的 Tab 条不随侧栏展开或收起移动；Windows/Linux 的 Tab 条在应用菜单顶栏下方从侧栏右缘开始。
   `+` 固定在最右边缘，打开由 Slint 本地持有的
    选择器，显示全部已保存连接 profile 的遮蔽只读快照。`ConnectableSessionRow` 同时携带有界的规范
    平台标识，应用与侧栏共用手动指定、有效缓存、运行时 release、通用图标的解析优先级。
    `ConnectionPicker` 在名称/endpoint 旁使用侧栏共用尺寸 token 绘制 20px `SidebarPlatformGlyph`，
    沿用已有主题选项，不探测服务器或读取文件；选择后只将 profile UUID 传入
    现有连接 callback。File > New Server、可配置的 `Cmd+N`/`Ctrl+N` 快捷键与侧栏列表
    空白区域的右键菜单仍是独立的新建会话编辑器动作。File 还统一持有剪贴板导入和所选对象
    导出，默认快捷键分别为可配置的 `Cmd/Ctrl+Shift+I` 与 `Cmd/Ctrl+Shift+E`。
11. 每个 `AppWindow`（包括独立窗口）无条件声明一份 Slint `MenuBar`。
    后端随窗口激活切换 macOS 屏幕菜单，并把原生菜单事件派发给所属窗口；生成菜单快捷键
    同时提供焦点控件派发前的 Slint 标准兜底，不另设全局键盘监听。菜单回调和终端局部
    按键处理只消费一次动作。菜单在 macOS 屏幕菜单栏可见，在 Windows/Linux 隐藏；这两个平台由 `DesktopMenuTitlebar` 在无边框客户区顶部绘制 File/Edit/View/Pane/Window/Help。
    每个菜单按钮用主题化 `FlatActionMenu` 弹层展开，两个菜单表面共同调用
    `execute-menu-command`，使动态启用状态和动作保持同一应用路由。六像素 winit 缩放边缘、
    菜单顶栏空白区的 `TouchArea` 和最小化/最大化/关闭按钮替代原生窗口边框交互。
    该空白区的左键按下经 AppWindow 路由到当前主窗口或独立窗口的 Winit `drag_window()`；菜单、
    Return 与窗口按钮保留各自动作。
    窗口控件使用固定且居中的矢量路径，不依赖字体字形；最大化后显示双窗口还原图标。
    共用 Theme token 为每个控件保留完整点击区域，Tooltip、键盘焦点、Enter/Space 和
    无障碍默认动作都触发同一个命令。Windows/Linux 的
    独立窗口显示 Return 按钮而非主窗口业务菜单；其关闭按钮仍走 Slint 常规
    close-requested 路由并合并工作区。AppWindow 边界为终端呈现坐标和导出的 SFTP 拖放区域加上
    顶栏高度，并在原生拖放命中检测中减去该高度。macOS 的 `crates/axssh-app/src/app/macos_window.rs` 复用后端已创建的标准
    应用菜单；现有 About 项存在时把它接到内部页面，同时不依赖 About 是否存在而安装
    `Settings...`。其 key equivalent 跟随实时可配置的 Settings 快捷键，不再写死显示值。AppKit
    target 只在主线程运行且只捕获 `Weak<AppWindow>`；由于 target 为弱引用，菜单项用
    represented object 保持其生命周期。应用边界用单一解析器把配置字符串转换为
    `slint::Keys`；Apple 上持久化的 `Cmd` 映射为 Slint `Control`，物理 `Ctrl` 映射为
    Slint `Meta`，因此 Muda 负责绘制和激活原生 accelerator，不在标题后拼接文字。Edit 菜单
    只为 Terminal 提供 **Copy**、**Paste** 和 **Select All**，并移除永久 disabled 的 Undo
    占位。Copy/Paste 复用可配置的终端快捷键；Select All 固定为 macOS `Cmd+A`、
    Windows/Linux `Ctrl+Shift+A`，从而保留这些平台终端内普通 `Ctrl+A`、`Ctrl+C`、`Ctrl+V`
    的输入语义。非 Terminal Tab 中这些命令保持 disabled，因此普通非秘密文本字段继续使用原生 Copy、Cut、Paste、Select All
    快捷键和右键菜单；秘密字段提供粘贴入口但仍不可复制。本轮不增加通用文本焦点 bridge、Cut 或 Undo。
    macOS
    的 **Previous Tab** / **Next Tab** 通过同一解析器使用固定 `Cmd+Shift+[` /
    `Cmd+Shift+]`，Windows/Linux 使用 `Ctrl+Shift+[` / `Ctrl+Shift+]`。它们只在多于一个
    Tab 时启用，并共用快捷键录制/安全提示禁用闸门。macOS
    的关闭 Tab 菜单项与跨平台固定的 **Switch SSH/SFTP Tab** 菜单项刻意不绑定动态活动 Tab
    属性，其应用 callback 只在命令触发时解析当前运行时 Tab。Terminal Edit、前后 Tab、
    移动和关闭的 enabled 状态只消费 Rust 发布的三个小布尔值：当前是否 Terminal surface、
    是否多于一个 Tab、是否存在活动 Tab。这些值只在底层 workspace snapshot 状态真实变化时写入，
    因此终端输出、notice、状态刷新和替换 workspace Tab model 不再让已打开的原生菜单被重建。
    快捷键/安全状态变化以及真正影响菜单的 workspace 变化仍会让既有 AppKit bridge 幂等重绑
    当前 Settings/About；重绑会扫描当前 native menu
    tree 的应用 submenu 和 About 标题，兼容平台使用的省略号写法，并在 AppKit 尚未发布重建菜单时
    短暂重试。有界重试预算内的瞬时查找失败保持静默；只有预算耗尽后才输出一条带总尝试次数的
    warning。后台窗口不会重绑当前 AppKit 菜单；窗口重新激活后，在后端完成菜单切换后
    调度 Settings/About 接线。这两个应用页面统一由主窗口承接（包括来自独立窗口的命令），
    源窗口与主窗口的模态禁用条件都必须允许；必要时取消主窗口最小化并聚焦主窗口。
    独立窗口禁用仅主页面可用的 File/View/Help 和 New Local Shell；终端 Edit、SSH/SFTP
    companion 切换、窗口内前后 Tab、Return 和 Close 保留当前窗口路由。固定 Tab 快捷键
    在共用的窗口设置映射中初始化。主窗口启动、独立窗口恢复和手动分离均在 show 后注册
    同一原生输入 hook，保留修饰键快照、失焦清理、原生文件拖放与终端 Control 键处理。
    Windows/Linux 仍保留动态关闭 Tab，并在 Edit/Help
    提供 Settings/About；其他菜单复用已有的
    新建会话、侧栏、本地 shell、关闭 Tab、剪贴板传输和快捷键意图。Import 固定进入自动
    识别的有界传输路径；Export 从 `SessionNavigation` 读取当前选中的持久化 Group/服务器
    对象，没有有效选择时只显示固定状态提示。菜单激活只记录固定 action ID；Slint 的
    `MenuItem.activated` 不提供鼠标或 accelerator 来源。
12. 会话导航持有 Slint 本地的侧边栏展开/收起状态、每个 Group 自己的展开状态，以及当前
    选中 kind/ID/Group 名称。展开与收起行共享这份本地选择身份，因此切换侧栏模式后仍保持
    选中高亮，hover 和焦点则是独立的瞬时状态。选择身份不序列化、不进入 `AppState`、不把目标值
    写入日志，也不发送到 transport。Rust
    提供按搜索过滤的只读 `SessionGroupRow` 快照及嵌套的有界 profile model，不保存
    展开 Group 集合，也不接收 Group 切换 callback。两种模式共用一个列表，每个 Group
    由持续存在的 `SessionNavigationGroup` 持有唯一展开状态；点击或 Enter/Space 改变这份状态，
    侧栏切换只替换 Group 内部布局，保留已展开和已收起的组。两种模式默认都收起 Group；非空搜索
    自动展开匹配组，随后手动调整的状态在侧栏切换时保留，直到下一次搜索内容变化。
    点击 Group 会先让组行取得焦点，再切换展开状态，后续 Enter/Space 继续操作该组。
    系统 release 返回时复用同身份的外层 Group
    model，以保留当前展开状态。持久化 Group 名称仍由 `SessionStore` 持有，空 Group
    也能跨重启保留。展开态依次渲染独立侧栏切换行、Local Shell 卡片、有界连接搜索输入、
    可折叠的 Group 父行和单行服务器子项；搜索匹配组名、服务器名称和连接详情。
    Group 显示文件夹图标、名称、数量和展开尖角。两种侧栏形态共用 `SidebarGroupGlyph`，
    统一使用 20px 文件夹、8px 间隔及右侧 7px 箭头：展开向下、折叠向右。窄栏将整个
    文件夹/箭头组合在卡片中居中；展开栏移除前置箭头槽，服务器使用派生的 25px 缩进，
    子项名称与组名对齐。服务器显示系统图标、名称和遮蔽后的
    endpoint；非秘密完整详情仍用于悬停提示。
    收起态固定使用 52px 图标窄栏：Group 显示文件夹图标和展开指示，服务器按已读取的
    release 显示 Linux 发行版、Windows 或 macOS 图标，未知/未读取系统显示通用服务器图标。
    名称与连接详情保留在 tooltip 和无障碍标签中，不在窄栏常驻显示。
    应用将 Local 终端来源映射到 `std::env::consts::OS`，同时用于侧栏入口和主窗口/独立窗口
    标签；不支持的本机系统保留终端 glyph。运行时标签名称和所选 shell 名称不决定系统身份，
    Linux 上在启动时通过单个 blocking worker 有界读取 `/etc/os-release`，不可用时尝试
    `/usr/lib/os-release`，每个来源最多读取 8 KiB；缓存规范图标标识后通过 UI dispatch 更新
    Local Shell 入口及全部路由窗口的标签。macOS 复用启动后台任务，从
    `kern.osproductversion` 有界读取本机产品版本。本机 Linux 发行版按
    `ID` 识别，不按 `ID_LIKE` 继承母发行版图标。远端 release 中可识别的发行版/版本名
    优先选择自己的图标，已知 Linux 但无法识别专用图标时才使用 Tux。
    openSUSE Leap、openSUSE Tumbleweed 和 Ubuntu Studio 依据本机 `VERSION_ID` 或远端及缓存
    release 选择图标。SSH 解析在 `PRETTY_NAME` 等于无版本的产品名称时保留数字 `VERSION_ID`。
    应用层以 Leap 15.6、Tumbleweed 快照 20241024 和 Ubuntu Studio 22.04 为新图标的起点，
    版本不可用时使用新版图标。
    `assets/os-icons/catalog.json` 统一保存三类系统家族、116 个 Linux 条目和 12 个 Windows
    版本/世代选项及十个 macOS 版本的规范标识、显示名称、识别别名及图标路径。macOS 自动模式按
    本机或已认证 SSH 返回的产品版本选择 High Sierra、Mojave、Catalina、Big Sur、Monterey、
    Ventura、Sonoma、Sequoia、Tahoe 或 Golden Gate。未知版本和只有 Darwin 内核版本时显示
    通用 macOS 图标。Windows 根据明确产品名区分
    XP、Vista、7、8、8.1、10、11 与 Server；Server 2003/2008 使用经典旗帜。
    同一图形世代共用资源并保留具体 release。未知版本和本机尚未探测版本时使用通用标识，
    不根据内核 `10.0` 猜测桌面版本，Linux/WSL 身份优先。支持区分版本的 Windows、macOS 和 Linux 旧缓存按
    已保存 release 细化侧栏、标签、聚焦会话摘要和编辑器预览，手动选择仍优先，不改写缓存。
    离线 `scripts/generate_system_icons.py` 生成私有 Rust
    识别常量、config 校验与有界可搜索选择器共用的领域选择表、侧栏/标签共用的 `SystemPlatformIcon`
    和双语名称索引；`--check` 校验资源
    存在、别名唯一及生成结果一致。运行时不读取该目录，原图和归属记录保持不变。
    标签模型比较包含 release 和 platform 字段，使 Connected
    之后返回的系统信息能更新既有行而不替换 model。
    系统图标（包括 Local Shell）默认使用资源原始彩色；schema 版本 34 新增默认关闭的
    `settings.appearance.system_icons_follow_theme`，只在配置文件中编辑。config 独占该布尔值，
    应用映射到 Theme 的只读展示属性，同时控制侧栏和标签栏的 Image `colorize`；关闭时使用
    transparent 保留资源颜色，开启时使用当前主题的正文/强调色。Settings 预览与保存从当前
    AppState 保留该隐藏配置。文件夹、终端和通用服务器等界面符号仍使用主题色。
    schema 版本 35 增加 profile 可选的 `system_icon_override`、`detected_system`，以及
    `settings.appearance.local_shell_icon_override`。显示优先级为手动选择、有效识别缓存、运行时
    release 映射、通用图标；未知/无效可选值回退而不阻止 profile 加载。成功识别保存最多 96 字符的
    release 和内置规范图标标识，失败不缓存。缓存绑定 host、port、username 和主机密钥指纹；
    profile 探测租约拒绝旧 attempt 结果，并合并 SSH/SFTP 请求。成功缓存跨 Tab 关闭和重启保留。
    编辑器显式重置只在保存成功后清除缓存与在途元数据，下次自动模式连接重新探测；修改目标使
    识别失效并保留手动选择。删除 profile 清理瞬时元数据；导出移除识别数据、保留手动标识。
    Local Shell 图标独立立即保存，Settings 预览/保存保留该值。`SystemIconPicker` 保持 32px 控件高度，
    居中显示 20px 图标、系统显示名称和展开箭头；独立的 360px `PopupWindow` 包含搜索、自动选项及
    六行虚拟列表，并标记当前选项。展开不改变表单或 Settings 行高；Settings 弹层右边缘对齐，编辑器
    在紧凑控件下方展开。内置 `is-open` 驱动展开反馈，点击外部或 Escape 不提交选择，显式关闭/选择后
    恢复控件焦点。纯 `system-icon-choice` callback 从内置领域目录按规范标识或别名查询单个有界显示 DTO，
    不依赖子串搜索结果，不执行 I/O。
    应用层 `system-icon-choices` callback 统一展示排序：固定常用系统列表优先，其余按显示名称排序、
    不区分大小写，再以规范标识消除同名排序的不确定性；筛选结果保持同一顺序，Slint 将自动选项固定
    在其上方。生成的领域目录和持久化标识保持不变。Slint 持有选择 draft 与手势，
    config 提供有界领域选择，不持有生成 UI 类型、网络句柄、凭据或资源路径。旧的组名字符数配置继续兼容读取和
    保存，不再影响侧栏宽度或图标；Settings 移除对应的文字徽标选项。
    自定义 Group 行可通过键盘获得焦点，Enter/Space 与点击执行
    相同的本地展开动作；独立、可聚焦的侧栏切换行负责展开或收起侧栏，展开态位于 Local Shell
    上方，收起态保持在顶部，而 Local Shell 位于其下方；两者在两种模式中都使用独立行和独立触控区域。原生行右键菜单可在 Group 内
    新增服务器、复制或 Duplicate Group、重命名或删除 Group，以及连接、复制地址、复制配置、
    Duplicate、编辑或删除服务器；Ungrouped 只提供新增服务器。右击列表空白区域可
    新建空 Group 或 Ungrouped 服务器；剪贴板导入/导出只属于 File 菜单。`SessionActionMenu` 把四种菜单形态
    映射为扁平 `ActionMenuItem` 列表；`FlatActionMenu` 组合消费 Theme 的 `PopupWindow`，叶菜单发出
    action ID 与有界子菜单行索引，并暴露 `show-at(Point)`，使同一动作列表也能由按钮触发为下拉菜单。Group/Server
    复制与 File 菜单导出使用版本化 JSON envelope，限制为 256 KiB 和 128 个 profile；导出会移除 identity、凭据
    引用和主机密钥指纹。导入总是生成新 UUID、处理名称/Group 冲突、校验有界字段，并在保存候选
    `SessionStore` 前再次清除凭据/信任字段。Group Duplicate 与现有 Server Duplicate 保持一致：
    profile ID 全部更新、已记住密码引用被清除，但同一 endpoint 的信任指纹保留。删除 Group
    会把 profile 移入 Ungrouped；删除 profile 只移除持久化定义和凭据。展开/收起态的 Group 文件夹、
    服务器和 Local Shell 共用 20px 图标占位框，通过缩进、展开箭头和间距表达层级；标签栏保持 16px。
    Settings 标签通过 `Theme.workspace-settings-icon` 复用 SFTP 的内置描边齿轮 SVG，颜色跟随标签的
    选中/未选中前景色；形状不依赖系统字体或 Emoji 呈现。应用层
    formatter 会在数据进入 Slint model
    前遮蔽用户名和 IPv4 的中间段。静态尺寸进入 `crates/axssh-app/ui/theme.slint`，持久化的单字符遮蔽设置
    由 `WorkspaceSettings` 持有；旧收起组名字符数字段仅用于存储兼容。

## 工作区快照恢复

运行时工作区与 `sessions.json` 分离，保存在私有目录中的
`workspace.json`，并通过原子替换写入。版本化快照只保存有界的 Tab 顺序和
身份、窗口与分屏结构、活动/焦点 Tab、纯文本终端内容以及 SFTP 远程/本地
路径。不会保存 Tokio/russh/PTY worker、活动连接句柄、密码、保险库解锁
材料、私钥口令或临时 host key 决定。启动时，已保存的 profile Tab 会通过
正常 host key 和认证流程创建新 worker；未知 host key 仍必须由用户确认。
终端恢复只是有界文本回放，不会恢复远端进程或 alternate screen 状态。
已删除的 profile 会跳过，其余工作区继续恢复。

主窗口和独立窗口还可保存普通状态下的逻辑客户区尺寸、可取得的物理外框坐标及最大化标志。
缺少可选 placement 的旧版 v1 快照仍可加载。全屏、最小化和零尺寸事件不覆盖普通几何，
重启时不自动进入全屏或最小化。UI bridge 根据旧坐标选择当前显示器；副屏拔出时回退到主屏/
当前屏，并按屏幕范围限制尺寸和位置，给平台窗口顶栏和桌面栏留出空间。逻辑尺寸适配显示器缩放，
应用最小尺寸仍为 520x360。Wayland 的绝对定位交给 compositor；macOS 主/独立窗口在首个
原生事件内完成标题栏设置后、几何采集前恢复尺寸。主窗口创建属性已设置 FullSizeContentView，
保证采集与恢复的客户区尺寸口径一致。快照不保存
显示器身份或原生句柄。

500ms UI timer 仅比较布局元数据，不反复复制终端文本。变化停止一秒后保存，连续拖动时最多
等待五秒；终端文本每 30 秒采样一次。单一 Tokio writer 只保留一份最新待写快照，原子替换
在 blocking pool 执行，相同快照不重复写盘；写入失败记录日志，后续 checkpoint 再尝试。
退出时采集最终快照并通知 worker 停止，再并行等待自动保存和 worker 收尾，最后停止 runtime。
串行 writer 保证旧写入先于最终快照完成。强制终止可能丢失最后一次成功 checkpoint 后的变化。自动保存只写私有文件，
手动工作区文件只在显式 Save 时覆盖。纯 SFTP 独立窗口无需 terminal pane tree 也能恢复；
主窗口非活动 Tab 的分屏树与比例保留，窗口级焦点只应用到包含该 pane 的树。

私有 `sessions.json` 另外保存最多八条经过校验的非敏感最近工作区路径。
用户成功打开工作区后，该路径会移到有界 MRU 列表首位；**File > Open Recent**
和 **Clear Recent** 只操作这些路径。启动时优先读取私有 `workspace.json` 恢复快照，
避免旧的手动工作区文件覆盖最新布局；快照不存在或无效时，才按最新到最旧尝试最近文件，
并移除不可用路径。历史元数据
不会保存工作区内容、凭据、活动句柄或终端输出。

File 菜单通过用户指定的 workspace 路径复用同一契约。Slint 只拥有路径输入弹层并
发送用户意图；`crates/axssh-app/src/app/workspace/files.rs` 校验路径，在 Tokio blocking pool 中执行
有界文件 I/O，并在 UI 线程应用已加载快照。只有快照校验通过后才停止当前 worker 和
待处理 host-key probe；随后丢弃 detached window 对象与 route，替换 Tab/pane tree，
再通过既有连接边界启动新 worker。并发打开请求会被拒绝，弹层和快照都不能携带凭据
或活动 transport 状态。

## 多窗口工作区转移

SSH Terminal/SFTP Tab 上的内联按钮和 Window 菜单都可以把对应工作区转移到第二个原生
Slint 窗口。detached 窗口保留活动连接名作为系统窗口元数据；macOS 还将其显示在原生标题栏，并将该栏设为透明、使用当前
客户区表面色：Terminal 使用终端背景，SFTP 使用应用背景，使两者保持连续。macOS 同一行的仅图标返回按钮
与 Slint Tab 动作共用内置重叠窗口 SVG，移出和返回通过交换前景窗口表达。
Theme 提供 14px 转移图标、16px 分屏图标、26px 按钮宽度、4px 间距和 muted 前景色。
原生按钮高度按标题栏限制为最多 26px，保证图标保持居中。
AppKit 只在安装无底座按钮时解码有界 raster，并设置相同逻辑图像尺寸；不选择 SF Symbols 或系统图像 fallback。
Windows/Linux 在无边框控件行使用同一 Return SVG。按钮通过 Tooltip 或无障碍描述说明返回主窗口的用途。
macOS 在红绿灯控件后显示连接的 16px 系统图标，Windows/Linux 无边框顶栏显示同一图标和连接名称。
`WindowView.active_session` 只携带当前聚焦 pane 的已有 Tab summary（包括标签栏隐藏的子 pane），
不使用根 Tab 的身份替代活动连接；view 共用标签栏的手动/缓存/本机/release 优先级，仅发布图标 ID 和 release。
Slint 复用侧栏平台 glyph 和 `SystemPlatformIcon`；未知系统使用通用服务器符号，并以同类内置单色 SVG 供原生绘制。
macOS 使用内置图像源，按比例编码最大 64x64 的 raster，
原生标题栏拥有单个 `NSImageView` 和 source cache。完整 workspace 刷新更新身份，terminal-only 输出不转换图标。
主题预览/保存同时按既有 `system_icons_follow_theme` 更新原生 template tint，默认保持资源彩色。
原生窗口销毁时释放图像控件与缓存；不重新探测服务器，不访问凭据，不伪造 represented file URL，不修改应用图标。
其客户区使用专门的精简组合，只含当前 `TerminalPaneGroup`
或 `SftpPane`，不包含 Tab 条、
会话 sidebar、已保存连接选择器、Settings、会话编辑器或客户区菜单。`AppState` 仍是 Tab 运行对象、终端模型、待处理的
信任/认证阶段和 transport worker 的唯一 owner。`WorkspaceTransfer` 只携带源窗口 ID、
终端 pane UUID、其 SSH/SFTP companion 与活动 Tab UUID；不会携带 Slint component、russh handle、
Tokio receiver、终端缓冲区或秘密。
主题预览和保存会把既有 `AppSettings` 值同步到每个仍存活的 detached UI，再从该 UI 已解析的
客户区表面色和动作图标颜色更新其 AppKit 标题栏。此纯外观路径保持各窗口本地 Slint theme 一致，
不会把 AppKit 状态写入 `AppState`。
独立 Terminal 虽然不增加客户区菜单，仍保留相同的 Copy/Paste/Select All 直接键盘处理。
主布局仅在非 detached 窗口创建自己的 `TerminalPaneGroup`。仅隐藏布局不会停止终端计时器，
其扣除侧栏后的较窄几何仍可能按同一个 UUID 覆盖可见子窗口终端的尺寸。因此每个窗口只为
当前工作区创建一份终端组，由它负责尺寸、焦点和几何回调。Slint 数值回归通过调整窗口与
侧栏宽度检查 resize 回调，不打开原生窗口。

`WindowRouter` 按转移后的 Tab UUID 映射当前窗口的 weak UI handle。刷新时每个路由
得到过滤后的 Tab model 和对应 snapshot，因此 worker 的迟到事件仍会更新当前拥有该
工作区的窗口。内联和菜单动作直接把选中的 Tab UUID 传给 Rust 路由 handler；它先验证
UUID 属于发起窗口并设为活动 Tab，再创建或返回原生窗口。转移和返回只修改路由表；关闭
detached 窗口会把 transfer 返回主路由并隐藏原生窗口，不会断开或重新认证 SSH/SFTP。
配对的 Terminal/SFTP UUID 总是一起移动，但两端原本独立的 russh worker 仍保持独立。

`WindowRouter` 在每个窗口路由中为每个可见 Terminal Tab 保存一棵 volatile `PaneTree`。树保存稳定的
工作区 Tab UUID，以及最多 8 个 terminal 叶节点 UUID、有界 split 比例、布局和焦点，不保存 Slint handle、worker、
终端 buffer 或秘密。顶部 Tab model 只发布稳定的工作区 UUID；子 pane 会话仍由 `AppState` 独立管理，
但不会进入 Tab 条。关闭这个可见 Terminal Tab 会关闭树中的全部 terminal 会话，SFTP companion 则
继续作为独立可见 Tab。detached 窗口 Return 或关闭时，会把同一份 pane tree 和子 pane 焦点恢复到
主窗口，不会重连或停止 worker。
detached component 隐藏并从强引用 map 移除前，应用会清空其 Slint model（包括 Terminal、SFTP
和 transfer 行）、编辑器文本、状态/提示字符串和安全提示字段。进程退出时所有 detached 窗口也走
同一条释放路径。
detached 初始化时不再填充 sidebar、连接选择器、Settings、会话编辑器以及两套字体选项 model，
因为这些 surface 不会出现在 detached 组件中；只有当前 Terminal/SFTP model 会由路由刷新填充。
主题和选中的字体属性仍会同步到 detached 窗口，但不会在那里保留重复的 Settings 选项列表。

每个内部 split 只发布一个 divider overlay。普通态使用语义 divider 色的 hairline，hover、拖拽和
键盘焦点使用 accent 色与较粗线条，但不改变命中区域尺寸。鼠标拖动、对应方向键、Home/End、
无障碍 slider 操作，以及双击或 Enter/Space 复位都会映射到 0.1-0.9 的比例。比例变化复用每个 pane
按 UUID 定向的 terminal resize 路径，因此 PTY/NAWS/本地模型尺寸会跟随新几何。比例在 Tab 切换和
detached/return 转移中保留，并随 workspace 快照恢复；不进入设置、worker 或 transport 状态。
divider 会把局部 drag 状态保持到 pointer release 或 cancel，随后只请求当前 focused terminal pane 的输入目标
取得焦点：已连接时为 IME proxy，连接中则为非文本等待区域。键盘和无障碍 divider 操作继续保留自身焦点。

主窗口 Tab 顶部管理栏、保存连接按钮旁放置一组固定尺寸且可键盘聚焦的纵向/横向分屏控件。
它们通过既有 `pane-command` callback 携带当前活动 pane UUID 并发出 `split-right` 或 `split-down`；
Slint 不创建 worker、不直接修改布局，也不会新增顶部 Tab。macOS 的独立 Terminal 将同一组仅图标控件
放在原生标题栏、紧邻返回图标左侧，客户区保持为全高 pane 表面。每个原生动作只捕获 weak `AppWindow`
并调用同一 callback，仍由 `WindowRouter` 校验当前 focused pane。
两条路径都使用 Theme 中的 `crates/axssh-app/ui/icons/` 图像；主题预览/保存只更新原生 tint，不重新编码图标。
AppKit 保留原生按钮的键盘、焦点和无障碍行为。
终端 pane 还可用 `Alt+H/J/K/L` 聚焦左/下/上/右相邻 pane，用
`Alt+Shift+H/J/K/L` 在对应方向创建新的独立终端会话。Local Shell 会创建新的 PTY；SSH、Telnet 和
Serial 会重新走对应 profile 的常规连接流程。SSH child 会重新执行 host-key/认证，绝不继承一次性密码或
私钥 passphrase。SFTP 保持独立表面，不能作为 terminal pane 分屏。只有路由成功受理时 UI 才消费这些
Alt 组合，因此不支持的方向或已达 pane 上限时，普通终端 Meta 输入不会被吞掉。

## SSH 安全契约

`russh::client::Handler::check_server_key` 是信任边界。应用锁定 `russh 0.66.2`，显式启用
既有的 RSA、密钥加密、密码算法和密钥交换支持。锁定的 RSA 0.10.0 已修复 `RUSTSEC-2023-0071`，
因此 CI 和 Release 对锁文件执行无豁免审计。
应用对 `PublicKeyOrCertificate` 回调只接受具体的 `PublicKey` 变体。服务端证书会被拒绝，
因为当前 profile/known_hosts 契约尚未实现证书颁发机构校验。未知和不匹配的主机密钥都在
认证前拒绝。首次拒绝握手可以把 SHA-256 指纹交给确认 UI，但只有用户明确决定后，
该精确指纹才进入 profile；密钥变化需要再次明确确认。密码只作为 callback 的临时
输入，不进入 `SessionStore`。密码 profile 只包含以稳定 UUID 为键的可选
`credential_storage` 后端引用，以及自动生成解锁密钥的非敏感标记，绝不包含密码或保险库密钥。编辑器中的密码和保险库口令每次
打开都为空，提交后立即清空；非空密码默认只由对应 Tab 短期持有，主机密钥确认完成并由 SSH worker
接管后即清除。只有勾选 **Save password (optional)** 才会额外通过所选后端写入，profile 持久化失败时回滚。
若选择加密保险库但未提供保险库口令，保存会为该 profile 生成解锁密钥并保存到系统凭据后端，不会把 SSH 密码后端改为系统凭据库，也不会创建空口令保险库记录；既有用户管理的保险库记录仍需要其保险库口令才能解锁。Settings > General 初始化以后保存密码时使用的
后端：系统后端使用 macOS Keychain、Windows Credential Manager 或 Unix Secret Service；保险库
后端使用按 profile 分隔的应用记录；自动生成的保险库密钥随机、按 profile 分隔，保存到系统凭据后端的 `vault-unlock:<UUID>` 条目；系统可能请求授权。旧本地 `.unlock` 文件仅用于有界迁移，受保护后端保存成功后才删除源文件，失败时保留恢复能力；旧系统条目继续使用原 account。保险库对每条记录用 Argon2id 派生密钥、用
XChaCha20-Poly1305 加密并将 profile UUID 绑定为附加认证数据，保险库口令始终是短期输入。私钥
profile 只持久化路径；私钥内容和可选 passphrase 只在一次 blocking 加载/认证任务中短暂存在，
不进入配置、tracing 字段或 UI model。独立的非秘密 `.ssh` 候选路径扫描只有在 Session Editor
进入 Private key 模式时才启动；离开该模式或关闭编辑器会清空选项 model 并推进代次，在途扫描
不能重新写回已经释放的 UI 状态。

保存密码的读取和写入均在 UI 线程外执行，20 秒为软期限：运行中的阻塞请求及系统授权框无法由
Tokio 取消，因此继续等待真实结果。读取失败或用户取消系统授权时保留凭据引用，先显示没有秘密输入框的
选择：重试读取、手动输入服务器 SSH 密码或取消。只有条目确实缺失或服务器拒绝旧密码时才直接请求新的
服务器密码；读取成功直接启动 SSH。每次读取携带唯一 lookup ID 和预期 profile，关闭、断开、编辑或
新读取替换后拒绝迟到结果，等待持久化 gate 后也重新校验。无 transport worker 时也可断开待处理的读取；
原生授权框仍由操作系统管理。密码字段明确标为 SSH 密码，保存控件说明设备登录授权只在系统框中完成。
Windows 使用通用 Credential Manager 读取，通常无授权界面；macOS Keychain 和锁定的 Linux
Secret Service 集合可能要求授权或解锁。
macOS 编辑器和凭据弹窗说明：在系统钥匙串对话框选择 **始终允许**，可在重启同一构建后
保留对该凭据的访问。该决定由系统管理，应用不保存授权标记、不修改 ACL，也不把一次读取
成功视为持久授权。本机和发行包共用最终临时签名入口，标识为 `com.axssh.AxSSH`，保留
默认的代码 hash requirement；未变化的打包程序在重新启动后身份一致，代码变化则可能
再次要求授权，即使显示版本相同。

SSH agent profile 只持久化 `AuthMethod::SshAgent`，不能包含密码凭据引用，也不保存 agent
socket 路径、identity 注释、公钥、私钥或 passphrase。真实 SSH 握手通过上述同一精确主机密钥
校验后，`crates/axssh-transport/src/ssh.rs` 才为本次连接访问运行时 agent。Unix/macOS 使用当前
`SSH_AUTH_SOCK`；Windows 使用该变量或 OpenSSH agent 默认 named pipe。agent 负责列出
identity 和签署认证请求，client 始终由 russh worker 独占。AxSSH 最多尝试 5 个 identity，并用
一个 30 秒总上限覆盖 agent 连接、identity 列举、算法协商、签名和认证；成功、失败、取消或超时
都会释放 client。应用自身只返回固定错误类别，不包含 socket 路径、identity 注释或密钥数据；
解锁或确认界面仍由系统 agent 自己拥有。这只是客户端认证，不包含 agent forwarding 或 agent
密钥管理。

X11 forwarding 是逐 SSH profile 的方式：`off`、`untrusted`（`-X`）或 `trusted`（`-Y`）。新 profile
默认 `trusted`；旧配置缺失字段和 legacy `true` 迁移为 `trusted`，legacy `false` 迁移为 `off`。它只适用于 Terminal mode，SFTP-only、Telnet 和 Serial
worker 永远不会申请 X11。全局 `X11Settings` 只保存非秘密的 provider、仅供 Custom 使用的
应用路径、显式 Windows provider 的程序路径覆盖、可选 XLaunch 配置路径、启动偏好和显式 no-auth 兼容选择。`crates/axssh-transport/src/x_server.rs` 负责按平台解析 Auto：macOS 通过
`NSWorkspace` 和 bundle identifier 发现应用，Windows 先搜索进程 `PATH` 再检查 Program Files；
同时向 Settings 返回有上限、只读的已知安装位置快照。标准安装路径仍作为存在性检查后的兜底。
macOS Auto 依次选择 XQuartz、MacXServer；Windows Auto 依次选择 VcXsrv、Xming；Linux 提供系统
`DISPLAY` 和 Custom。所有已知 provider 都忽略保存的 Custom 路径，AxSSH 不下载或安装任何
provider。Custom 不经命令 shell 启动，且必须是普通文件；Unix 上还必须具有 executable 权限。

显式选择 Xming 或 VcXsrv 时优先使用 `windows_app_path`，留空仍搜索 PATH/Program Files。
Auto 忽略该覆盖和 `xlaunch_config_path`，也继续忽略独立的旧 Custom 路径。
显式配置路径优先；留空时，先非递归查实际程序目录，有候选则不降级到用户目录；否则查系统
Desktop/Documents。每个目录最多枚举 4096 项、最多八个候选，超限或枚举失败不猜测结果。
唯一候选自动采用，多个候选必须在设置下拉框或路径字段明确选择。设置发现仅枚举文件名，
后台有 150ms 去抖和三秒超时，并在查找前及 UI 发布前重验当前 X11 设置/Settings 生命周期；
不解析 XML、不探测端点。关闭设置或窗口会清空候选模型。
`crates/axssh-transport/src/x_server/windows.rs` 在本机 server 准备的 blocking task 中读取可选 UTF-8 `.xlaunch`
文件（最多 64 KiB，XML 和参数均有界），将窗口模式、剪贴板、Wgl、DisableAC 与 ExtraParams
转换为直接传给 server 的参数，不依赖 XLaunch.exe。固定显示号选择相应 loopback endpoint；
`-1` 在启动前选择可用显示号。文件必须使用 `ClientMode=NoClient`，不启动其它程序或 XDMCP，
也不接受覆盖 endpoint 的附加参数。no-auth 仍要求用户显式开启兼容选项。设置只保存路径，
不保存或记录 XML 内容、凭据。

Trusted 模式只会带着随机 128-bit fake cookie 发送 X11 forwarding request，不读取本机
`DISPLAY`、不运行 `xauth`、不探测本机端点，也不启动 X server。只有远端 X11 channel 提供完整
setup 且通过当前连接的 cookie 校验后，relay 才解析本机 display 候选、在超时和输出上限内执行 `xauth list <DISPLAY>`，并在
需要且启用时启动选定 provider、轮询其就绪状态。Untrusted 模式在完成 host-key 验证和 SSH
认证后、发送 X11 forwarding request 前准备：它运行 `xauth -f <private-file> generate <DISPLAY> MIT-MAGIC-COOKIE-1 untrusted timeout 1260`，只读取该临时 authority，随后删除私有目录。
AxSSH 在 20 分钟后拒绝 untrusted channel；多出的 60 秒可避免 X server 的 fail-open timing。Untrusted 模式要求本机 X server 支持 X11 SECURITY，且绝不回退到 no-auth 或真实 cookie。MacXServer 只有在显式开启 no-auth 兼容时才会以
`127.0.0.1:6000` 启动；VcXsrv/Xming 也只有在该选择下才接收 `-multiwindow -clipboard -ac`。
relay 仍只连接本机端点，并先验证 SSH fake cookie，之后才为兼容 server 去除 X authority。
无效 setup、其它连接的 cookie 或 setup 超时只关闭自己的 relay，不触碰本机 server，也不误报
本机准备失败。本机准备或服务端请求失败时，SSH shell 仍保持连接并显示 X11 不可用。
AxSSH 不修改远端 `sshd`；远端必须独立允许 X11 forwarding 并接受请求，才会设置
远端 `DISPLAY`。

每个 Trusted Terminal 为 SSH request 创建随机 128-bit fake cookie；Untrusted Terminal 使用短时受限 cookie。`ClientHandler` 默认拒绝
服务端发起的 X11 channel，只有 forwarding 请求成功后才允许进入有界分发。等待队列和活动
relay 都最多 8 个；禁用/已关闭时按 administratively prohibited 拒绝，资源超限时明确返回
resource shortage。relay 先确认 SSH channel 以允许 setup 字节到达，该确认并不代表 X11 认证
成功；随后在五秒内读取最多 332 字节的 setup，验证字节序、授权协议及当前连接的 cookie，
通过前不执行任何逐通道本机准备或端点连接。因此无效请求也不会通过探测 socket 唤醒按需启动
的 X server。Untrusted 在确认 channel 前和 setup 校验后各检查一次到期时间。验证成功后才
准备/连接本机端点、替换为本机授权，在独立的五秒写入上限内发送 setup，再执行使用固定内部
缓冲的双向复制。
fake/real cookie 只存在于 worker 拥有的可清零内存，不持久化、不记录日志；SSH worker 关闭前
会取消并 join 全部 relay task。

cookie 只能证明持有此转发连接的授权，不能证明远端 UID/PID。能访问服务端代理端口的其它
进程可以打开 channel，但没有正确 cookie 就不能触发 Trusted 的本机准备；持有该 cookie 的
程序仍可触发启动。服务端 `X11UseLocalhost yes` 只限制代理监听 loopback，不能单独隔离同机
不同用户。服务器按用户隔离属于管理员策略，不由客户端修改。

认证秘密使用 `crates/axssh-app/ui/components/secret-text-input.slint`，而不是通用文本输入。它保留
原生密码遮蔽、IME、焦点和密码输入可访问性语义，但不发布 `accessible-value`、不提供
复制/编辑右键菜单、不允许复制/剪切快捷键，也不允许鼠标选择进入平台 selection clipboard；
它只提供粘贴右键操作，便于输入而不让秘密变得可复制。
其可访问性契约允许设置值，不允许读取值。Slint 到应用边界会立即把已接收的
`SharedString` 复制到 `Zeroizing<String>`；SSH worker、私钥加载、保险库任务和凭据
回滚会在 drop 时清零 AxSSH 自己拥有的秘密缓冲区。这只能缩短 AxSSH 拥有的秘密寿命，
不宣称能清除 Slint、输入法、russh 或平台凭据后端内部的临时副本。

认证后连接遵循以下生命周期：

- 每个终端 Tab 有唯一运行时 UUID，并由一个 worker 在完整生命周期内独占 russh handle；
- 有界命令 channel 传递 shell 输入、断开、取消和 SFTP 浏览意图；watched terminal size 合并
  高频 resize 更新；
- 启用 X11 的 Terminal 拥有一个有界服务端 channel receiver 和最多 8 个 relay task；
  SFTP-only mode 不创建 X11 dispatcher；
- 终端输出按批次限制大小，并通过有界事件 channel 反压后进入有界终端模型。输入后的首块输出立即交付，发送输入后的 80 ms 内后续批次使用 4 ms 期限，空闲时使用 16 ms。
- 没有 EOF 或 close 消息即结束的 terminal channel 会规范化为 `Disconnected`，worker 会释放会话，
  而不会轮询一个永久关闭的 stream；
- worker 事件报告 connected、resize、output、disconnected、host-key rejection、
  凭据失败或截断后的错误；
- 每个 SSH Tab 独立拥有 probe 取消和认证阶段；每个 UI callback 以及迟到的 probe、凭据
  或 worker 结果都必须重新核验 Tab、profile、attempt 和预期 phase 后才能转换状态；
- 认证完成前，已排队的 shell/SFTP 操作会被忽略且不会结束连接尝试；`Disconnect` 仍立即生效；
- 取消既能中断连接/认证，也能断开已建立会话；
- 20 秒 keepalive 和三次未响应上限、以及 90 秒传输 inactivity 边界共同判定连接
  存活；安静的 shell 数据通道是有效状态，绝不单独按无输出超时；
- worker 内的 latency monitor 在同一认证 transport 上发送需要回复的
  `keepalive@openssh.com` 全局请求；成功和拒绝都是有效响应，receiver 关闭则是错误。
  未完成 future 跨 worker select 取消和 5 秒展示超时保留，完成前不追加探测；monitor 与
  Terminal/SFTP worker 一同释放，只在 `Connected` 后开始，合并的前后台 watch 选择
  10/30 秒节奏，90 秒过期产生有界 stale 事件。探测不负责断开、信任、认证、profile 保存或
  既有存活判定；
- 共享应用层 `connection_latency.rs` 保存有界临时样本、20% EWMA 和连续两次样本的颜色切换缓冲。
  monitor 的 attempt guard 拒绝旧路由事件，重连清空数据；Tab-only 刷新共用现有合并门控，
  router 只构造摘要，不重建终端/SFTP snapshot。Slint 只接收档位、毫秒和有界本地更新时间。
  Local/Telnet/Serial 没有 SSH 测量，分屏可见 Tab 表示根会话。
  标准 Slint `Tooltip` 覆盖 Tab 的图标、序号、标题和状态点，即使标题未截断，也显示完整标题、
  已知系统版本、SSH RTT 和更新时间；测量中、超时、过期及不可用状态替代数值，断开后不显示
  连接数据。关闭/窗口操作保留独立指针区域，拖动期间（包括预览）禁用摘要提示；
- egui 终端和 SFTP 适配器通过独立的 watch 通道发布同一套摘要。RTT 更新唤醒会话所在窗口，
  终端和目录快照按各自的事件更新。前台原生窗口里聚焦的窗格使用更快的采样节奏。
  分屏标签和移出的独立窗口显示根会话的 RTT；
- SFTP-only worker 观察 SSH transport，浏览器观察 SFTP subsystem channel；即使没有界面命令，
  浏览器 channel 在 SSH transport 仍存活时会先在同一条已认证连接上重新打开 `sftp` subsystem，
  并恢复最后成功显示的远端目录，独立的传输 channel 继续运行。最多连续重开两次，分别退避 1/2 秒；
  只有目录页成功且该浏览器连续存活 30 秒后才恢复重试额度。transport 已关闭、重开失败或额度耗尽后，
  才进入既有有界 SSH 重连流程。退出时取消并 join 待完成的重开任务；恢复期间无法提交的浏览命令只报告
  请求级错误。目录请求遇到传输或协议故障时会结束该浏览器，
  路径或权限状态错误则只影响该次请求；
- 关闭 Tab 先取消并请求断开，再使 Tab/attempt 路由失效，清理任务转交应用 shutdown registry；
- 窗口退出对所有剩余 worker 请求断开，与先前正在关闭的 worker 一起在 25 秒应用总时限内并发等待 join，超时后中止剩余任务，显式
  释放所有 detached/主窗口 Slint model 和窗口强引用，最后再关闭 Tokio。

## SSH 工具与 OpenSSH 导入

终端 worker 持有一个命令任务和一个有界的转发规则集合。每个转发任务持有一个监听和最多 16 条活动连接。本地和动态 TCP 监听绑定 IPv4 回环。收到全局请求的服务端确认后才注册远端监听，handler 仅接受匹配该规则的通道。TCP 通道另校验服务器报告的回环来源。每条规则停止时先撤销自己的路由并关闭自己的活动转发，再等待服务端取消确认。远程监听状态不明时关闭对应 SSH transport。 [RFC 4254](https://www.rfc-editor.org/rfc/rfc4254)

SOCKS5 在有界握手中处理 TCP CONNECT，并用 `direct-tcpip` 连接目标。Unix socket 端点使用 OpenSSH StreamLocal 扩展。本地 Unix 监听依赖当前用户的私有父目录，清理前验证 socket 文件身份。 [RFC 1928](https://www.rfc-editor.org/rfc/rfc1928) · [OpenSSH StreamLocal 协议](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)

egui 的远程命令对话框由已认证的 SSH 终端窗格持有。菜单打开面板时确定目标窗格，之后的执行和取消交给该窗格的会话任务。任务向对话框返回结果并唤醒所属窗口。关闭面板会清除输入和结果，关闭窗格或断开连接会清理待完成的命令。命令入口在现有 SSH worker 完成主机密钥验证和认证后启用。

egui 端口转发弹窗向打开它的 SSH 终端窗格发送有界请求。转发管理器是主窗口的单例标签，通过后台会话存储事务编辑规则，并将在线操作派发给选中的已认证窗格。工作区快照跳过管理器标签。Slint 和 egui 共用端点解析及规则保存校验。egui 保存配置供后续连接使用，当前会话由显式操作控制。新建或从工作区恢复的 SSH 终端在认证后应用已启用规则。监听启动、取消和回收由 transport worker 管理，停止中的监听由所属连接追踪至清理结束，取消远程监听使用实际分配的端点。

转发成功启动后，由 application 将所属 `SshConfig` 更新为最多 16 条有界、按 profile 保存的模式/监听/目标预设，每条预设拥有独立的 enabled 状态。相同规则去重并把最近使用项置顶，列表不包含凭据或 live worker 状态，启用预设会在新 SSH 连接建立后自动重放。转发对话框只接收自有标签和小型选中行 DTO，选择预设只回填可编辑字段，开关只修改当前预设。profile 导出脱敏会清空该列表，因为本地 Unix socket 路径及其他端点历史属于本机环境。

独立的 Forwarding Manager 工作区页面接收由已保存 SSH profile 生成的有界表格和服务器选项。新建、编辑、删除和启用开关沿用 session store 事务。编辑和删除在事务闸门内比对提交时的规则与已保存值，确保重排和并发修改不会作用到其他行。保存复用传输层端点校验，拒绝重复规则，达到每台服务器上限时保留已有规则。启用的新规则保存后，管理页向对应 profile 的一个已认证终端 worker 请求启动监听。行菜单也可以为已保存的规则请求监听。SSH 连接成功事件读取当前已保存的 profile。管理页和连接初始化向同一个终端请求相同规则时，worker 会复用该监听。启动失败时保留规则供重试。检查通过有超时的只读 worker 请求获取指定规则的监听状态和自动分配的 TCP 端口。Slint 只接收状态和展示数据，worker 句柄和转发生命周期由 Rust 管理。

两个转发对话框共用端点字段。选择本地转发时，表单通过纯 Rust 回调从固定 TCP 监听端口生成远端回环目标，在目标输入框显示默认值，并在留空时提交具体地址。现有校验和持久化流程接收明确的端点。

`ServerComboBox` 接收一个 `ServerOption` 模型，包含服务器 ID、名称和平台标识。选择、键盘导航及滚动由共用的主题弹层处理。`ServerListItem` 在选中项、下拉选项和顶栏连接选择器中绘制图标及名称，顶栏另外显示端点。图标沿用侧栏的解析规则，未知平台使用通用服务器图标。

**Forwarding Manager** 的可配置快捷键复用 Pane 菜单动作，激活主窗口中唯一的转发管理标签。`ShortcutSettings` 提供平台默认值，旧配置已占用该组合键时优先保留原绑定。Slint 菜单和 macOS AppKit 桥接共用同一份绑定，并沿用快捷键录制和模态状态的拦截。该动作只切换活动工作区标签。

Agent 转发按服务器设置，默认关闭，配置导出和导入会清除此选项。已验证并完成认证的终端连接才发送转发请求。服务端确认后，handler 将入站通道交给有界队列。每条转发连接重新打开本地 Agent、绑定已验证的 SSH 会话，只传递身份查询、签名请求和后续的会话绑定。 [OpenSSH Agent 协议扩展](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.agent)

配置层在 blocking task 中读取有界的 OpenSSH 配置子集。应用持有导入预览，使用现有串行写入流程保存用户确认的会话。新增会话使用新的 ID，主机密钥沿用现有信任流程。 [OpenSSH 客户端配置手册](https://man.openbsd.org/ssh_config)

egui 导入对话框位于 `crates/axssh-app/src/egui_preview/saved_sessions/openssh.rs`。已保存会话的后台任务按所选路径读取预览，确认后将审核过的会话以唯一名称追加到当前会话存储，并返回更新后的侧栏数据。对话框打开期间接收拖入的文件。

## SFTP 浏览与写操作契约

每个 SFTP Tab 拥有一条 SSH transport，认证完成后 worker 只打开独立的 `sftp` subsystem
channel，绝不申请 PTY 或终端 shell。SSH worker 仍是该 russh connection 的唯一所有者；应用
状态和 Slint 只接收自有的目录 DTO 与短小浏览意图。配对的 Terminal 与 SFTP Tab 也绝不共享
russh handle 或 worker。

服务器右键 **Open SFTP** 会创建无配对来源的独立 SFTP Tab。可配置的
**Switch SSH/SFTP Tab** 命令则使用仅由 `AppState` 持有、不会持久化的运行时 Tab UUID 配对。
从未配对的 SSH Terminal 触发时，会在其后创建并独立认证 SFTP Tab；从未配对的独立 SFTP Tab
触发时，会在其前创建并独立认证 Terminal。两条路径都复用默认拒绝的主机密钥与凭据流程。
配对建立后，命令只激活对应 Tab，不会再次连接或认证。关闭任一端只解除配对，并只关闭该 Tab
自己的浏览器、subsystem、worker 和 transport；另一端继续保留，之后可重新创建配对 Tab。

只有 SFTP Tab 报告 connected 后，远端导航和选择控件才可交互。SFTP-only worker 仅在 subsystem
握手和首个目录页成功后报告 connected，不会仅凭 SSH channel 打开就报告成功。独立的认证成功事件
保留原有凭据保存流程，但不会提前标记浏览器就绪。此前 `AppState`
不发布 available 的远端 snapshot，application bridge 也会独立拒绝来自未连接或非 SFTP Tab 的操作。

所有 SFTP 界面意图都会在 callback 执行时，按其来源窗口从 `WindowRouter` 解析活动 Tab。
随后 bridge 始终把该路由 Tab UUID 传入状态变更或 worker 请求；进程级 `AppState` 的活动 Tab
不再作为操作上下文。工作区标题栏的动作同样携带每一行的 Tab UUID，因此其它窗口的焦点切换
或异步刷新不会把 SFTP 操作重定向到错误的 Tab。

创建新的 SFTP Tab 时，SSH profile 会把初始远端目录交给 worker 所有的浏览器，把初始本地目录
交给 application-owned 的本地 snapshot。旧 profile 缺少远端值时使用 `~`，本地值为空时解析为
平台 home 目录。进程内重连时，SFTP Tab 会保留上一次成功显示的远端目录作为下一次初始路径；首个
目录页尚未成功时，则保留该 Tab 指定的目标路径。重连不会将路径写回 profile；本地目录导航仍属于
各自 Tab，未完成传输的旧 worker 任务会取消；可恢复传输意图会按下方传输契约在重连后重放。

第一阶段提供双栏目录浏览。Slint 拥有两个受约束的 splitter：一个调整远端/本地宽度，另一个调整
文件区/Transfers 高度。`WorkspaceShell` 只在当前进程生命周期内保留两个比例和 Transfers 折叠状态，
`SftpPane` 则按响应式最小尺寸限制两侧。splitter 提供 resize 光标、键盘焦点与方向键调整，以及 slider
可访问操作；双击目录 splitter 恢复等宽，双击 Transfers splitter 折叠或展开队列。分栏状态不进入
Rust、配置 schema 或 SFTP transport，Name/Size/Modified 列保持响应式布局；点击标题会排序当前快照，默认按
Modified 降序（最新优先），并在完整目录快照到达后由应用状态重新应用。
进入有界行 DTO 的名称保留完整文本；UI 会按名称列可用宽度省略，只有发生溢出时才在鼠标悬浮提示中按字符换行显示完整名称。
传输区的三个状态标签按当前翻译和数量计算宽度。工具栏空间不足时允许省略，悬停可查看完整内容。
两个目录标题栏还只会通过既有 clipboard callback 发出当前已受限路径；复制按钮不读取目录，也不会接触
SFTP worker。

远端仍使用有界 SFTP 浏览器，`crates/axssh-app/src/app/local_files.rs` 仅在 Tokio blocking 边界读取本机目录元数据。
本地结果带 Tab 内请求 identity，迟到读取不会覆盖较新的路径；blocking 读取完整枚举可读取条目，
不设客户端人为的名称、路径或文本总量上限；无法读取的条目单独计数。blocking 读取完成后，application state 一次展示完整快照。
本地和远端浏览器各自在应用状态中为每个 Tab 保留有界的
前进/后退路径历史；上一层以当前显示目录为基准，在根目录禁用，只有目录页成功返回后才写入历史。
失败请求不会消耗导航步骤，加载期间导航按钮会禁用。远端和本地行都拥有真实的 Tab 内选中状态，
表头可以全选或清空；目录刷新后
只保留仍存在于当前快照的条目，选中本身不会启动传输。命令/事件 channel 有界，目录请求串行执行
并带超时；入站 SFTP frame 在进入 `russh-sftp` parser 前拒绝超过 256 KiB 的 packet；raw
目录游标每次协议读取最多处理 250 条，worker 会把批次合并为一个目录快照后再发布。
不要求点击 **More**。单目录不设文本总量预算，也不设客户端人为的路径/名称字符数上限；路径逃逸、控制字符等不安全条目仍会校验。
目录页面一次展示完整快照，不显示 More 控件。`russh-sftp` 4.0 的文件和目录句柄以不透明字节保存在 transport crate。
它内部使用无界 packet sender，因此 AxSSH 把浏览器暴露范围限制为一个 session 和一个在途请求。

每行从 `crates/axssh-app/src/file_icons.rs` 接收 24x24 的自有 RGBA 图标。UI 只读取内存结果或内建的目录、
链接、通用文件 fallback；平台查询与图片解码都在 blocking worker 中运行，每批最多预热 64 个
唯一 key，进程内最多保留 128 项。macOS 通过 NSWorkspace 查询 UTType 图标，Windows 使用
合成文件属性调用 Shell API，Linux 将扩展名映射为 MIME 与 freedesktop 图标主题。两个前端都
根据类型提示匹配远端条目的图标。文件列表首次需要图标时初始化 provider。

egui 的 SFTP 双栏共用有界纹理缓存，由后台 worker 预热可见文件类型，完成后刷新标签当前所在窗口。
关闭标签时释放纹理和待处理批次。Slint 在关闭最后一个 SFTP 标签时清除扩展名图标并使待处理预热代次失效。

Slint bridge 在像素缓存未变化时复用最多 128 个 UI 线程图像值；未变化的文件/传输行及选择/进度更新
保留 model identity，只通知变化行；文件源快照、选择和图标代次均未变化时直接跳过行格式化与图像转换。
导航或重新排序替换 model；未解析出新图标的预热批次不会额外刷新工作区。
`crates/axssh-transport/src/ssh/worker/sftp/operations.rs` 为每个连接持有一条有序后台写 worker 和最多 16 项操作队列；远程编辑、
目录创建、重命名、删除与元数据轮询不再暂停 SFTP 主命令/事件循环。关闭先取消并 join 此 worker，再回收连接。
上传 subsystem 在可取消的 upload task 内打开，等待期间占用正常的每 Tab/全局传输额度。

双击本地 regular file 行只产生只读打开意图。bridge 先要求该精确路径仍位于活动 SFTP Tab 的
当前本地快照；blocking worker 再使用不跟随链接的元数据重验目录和条目，拒绝目录与符号链接，
打开只读 handle，并要求其平台文件 identity 和列目录时记录的长度、修改时间、创建时间 fingerprint
完全一致。该 metadata fingerprint 只能发现当前平台可观察到的变化，不能作为内容完整性保证。AxSSH
从这个已验证 handle 复制到有界私有 open cache，原子发布快照后才通过
`open::that_detached` 调用平台默认程序；不会再次打开已验证的源路径。过期 Tab、目录 request、路径、
identity 或 fingerprint 不匹配的条目都会在调度前被拒绝，验证后的路径替换也无法把 opener 重定向到另一个
文件 identity。
Settings > SFTP 保存应用级本地打开快照上限（默认 512 MiB，有限值范围 1 MiB 至 20 GiB）。
精确值 0 同时取消单文件上限和私有缓存总字节配额，可能占用大量本地磁盘空间。应用在打开意图中
捕获该值，blocking worker 再执行缓存复制；有限值的私有缓存字节配额取 1 GiB 与该设置的较大值。
为腾出空间可清退已完成快照；活动 partial、128 个文件的数量边界、有界扫描及过期清理仍保留。
等待复制的 30 分钟超时会向 blocking 任务发出取消信号，使其在下一次有界读取前停止并清理 partial 文件。
该设置不影响常规流式 SFTP 传输，也不限制远端文件拖到 Finder；后者走明确目标路径的普通本地 writer。

文件行菜单按所属栏的本地/远端身份选择，与目录导航能力独立。远端行提供 Download、Rename、Delete 和新建文件夹。
本地行提供 Open（目录为 Open folder）、Show in Folder 和 Upload。

每个远端文件行持有只属于 Slint 的右键菜单，并复用共享 `FlatActionMenu`。在未选中行触发下载或删除时，
先把远端选择替换为该行；在已选中行触发时保留当前多选集合。重命名仅在单项已选中，或未选中命中行将成为唯一选择时可用。
`OverlayHost` 保存重命名草稿及原始 Tab/路径；Enter 确认、Escape 取消，SSH 安全提示仍优先。
应用层在提交重命名操作前重新校验原窗口的活动 Tab、稳定目录、可见路径和唯一选择。
远端列表空白处提供新建文件夹和刷新。新建弹窗记录原标签页、连接代次和目录。
应用层在确认时复查这些值和单层名称，使用有序 SFTP 写入 worker 执行 mkdir，成功后通过既有写入完成流程刷新目录。
Slint 不持有网络 handle，也不执行文件系统操作。为下载选择远端文件或目录后，会向 worker 发送
小型下载根 intent。worker 对目录借用 SFTP 会话进行递归发现，单文件直接进入传输校验，
拒绝链接及不安全/非 regular 条目，并生成以当前 Local files 目录为根的自有文件请求。目录会保留相对
目录树。发现采用迭代目录遍历，并通过有界队列逐项发送文件请求；队列满时等待空位，不截断后续文件。
文件数、目录数、目录深度、批次总大小和常规传输单文件大小均没有客户端人为上限。远端和本地文件浏览只按页呈现，不会因目录文本总量达到固定预算而停止枚举。文件名和路径不设客户端字符数上限；服务器和操作系统自身的限制仍然有效，相关失败会记录在对应条目。无效、不支持、无法读取或被显式过滤的条目会在扫描结果中说明，其余文件继续处理。每个 SFTP Tab 的并发 transfer 偏好可设置为 1-16（默认 2）；并发设置只控制处理速度和排队，不丢弃已接受文件。worker 的准入队列有界；递归根队列满时会报告明确的不可恢复失败，不会静默覆盖较早的根。每个 transfer 独占单独的 SFTP subsystem stream。

SSH owner 为后台 SFTP 共用六个准入许可，覆盖目录发现、文件传输和串行写操作；许可随 stream 存活，直到库内部 I/O 释放它。
目录发现一次一个，文件有效并发取设置值与四的较小值，为 discovery producer 和 write worker 保留空间，避免子项队列满时消费者无法取得通道。
browser 另有保留通道，best-effort release probe 最多再占一个。SFTP 无法协商服务器会话限制，服务端可能设置更低值。
新通道被 `AdministrativelyProhibited` 或 `ResourceShortage` 拒绝时，在原 transport 上最多重试两次，退避 250/500 ms，也覆盖旧通道异步关闭的短暂间隔。

SSH owner 交出 SFTP stream 前，必须在既有 15 秒启动期限内等到服务端 subsystem 成功/失败回复。
明确拒绝会立即上报；超时或取消会关闭待确认通道。启动日志区分 SSH 通道打开、subsystem 确认与
SFTP 协议初始化，记录通道/传输 ID、耗时及尝试次数，不包含凭据或服务端 stderr。

每个已认证 transport 最多缓存两个闲置且已初始化的 SFTP 会话，包括协商得到的 VERSION/extensions。
下载和发现独占借用会话，仅在操作成功且远端句柄全部成功关闭后归还；错误、取消、EOF 或句柄清理失败时丢弃。
本地准入不足或服务端拒绝新通道时，闲置会话释放通道许可；归还时若准入已满则关闭，避免等待中的 opener 无法推进。
断开清空缓存并禁止活动借用再次归还。新 transport 重新协商能力，live 协议状态不落盘、不跨重连、账号或信任决定复用。
上传和串行写操作仍使用新会话路径；活动 transfer 独占会话，完成后可供下一项下载复用。

符合条件的单文件选择直接排入下载队列，省去递归发现；大小由新鲜 LSTAT 获取，已发现文件及显式本地路径请求仍校验预期大小。
类型、符号链接、已打开 handle、EOF 和最终元数据校验继续生效；过滤、排除和目录 intent 保留发现路径。
INFO 日志记录请求接收、会话就绪（含是否复用）、校验完成开始传输及首批数据，通过 ID/时间戳量出启动耗时，不输出路径或内容。
复用减少重复初始化，但新开的通道仍需真实握手，无法用旧能力信息跳过。

递归下载发现的临时打开/握手故障最多重试两次，退避 1/2 秒，在同一 SSH 连接上新开 subsystem。
明确的 subsystem 拒绝不重试。该额度只用于元数据检查和枚举开始前；初始化成功的扫描不做局部重放，
避免重复发出文件请求或创建目录。取消能够中断初始化和退避。

文件 stream 的临时 I/O 故障最多重试两次，退避 1/2 秒，重验元数据并使用新的私有临时数据。失败只中止本次 local writer，不把用户整个 transfer 标记为取消；用户取消仍能停止打开、退避及活动 I/O。
上传重试使用新的临时 execution ID；若最终发布未确认则明确提示检查目标，不自动重放，因为丢失 rename 回复不能证明远端是否已发布。
局部重试耗尽会明确结束对应文件/根任务，其余文件继续。仅 transport 已关闭时才将传输失败标为等待重连；application 等待 worker 的 session 终态，不再因单个传输错误退役存活 SSH attempt。
既有 browser 有界恢复耗尽后仍可报告 session failure。

所有 SFTP Tab 共享的同时上传数也可在 Settings > SFTP 中设置为 1-32（默认 8）。降低该值不会取消已经取得许可的上传，只会限制后续上传。下载根 intent 携带用户配置的 basename 文件名过滤模式；application bridge 和递归 worker 使用同一大小写敏感的 `*` 匹配器。
新配置和恢复默认会启用窄范围系统杂项预设：macOS 的 `.DS_Store`、`._*`、`.Spotlight-V100`、`.Trashes`、
`.fseventsd`、`.TemporaryItems`、`.DocumentRevisions-V100`、`.VolumeIcon.icns`、`.apdisk`、`__MACOSX`；
Windows 的 `Thumbs.db`、`ehthumbs.db`、`ehthumbs_vista.db`、`desktop.ini`、`Desktop.ini`、`$RECYCLE.BIN`、
`System Volume Information`；Linux 的 `.directory`、`.Trash`、`.Trash-*`。
不包含通用点文件模式，`.ssh`、`.git`、`.env` 等用户隐藏内容仍可传输；过滤条目计入发现摘要。
保留已保存的关闭/仅自定义选择和现有 schema 37 之前的迁移；已有用户可通过“恢复平台默认值”启用预设。
浏览器的 Hidden 开关仍只控制显示。`AppSettings` 持久化过滤启用状态、预设选择和规范化后的自定义模式。
发现过程单独统计按规则过滤的条目，与无法读取或不支持的条目区分；worker 通过 `DiscoveryFinished`
传递该计数，正常文件成功下载的目录显示 Completed 并保留跳过数量，全部内容被过滤时显示 Skipped。
实际扫描/子文件错误仍使根任务失败。macOS 原生目录 promise 接受按规则排除子项，入队时重新核对根目录过滤规则。
`AppSettings::sftp_transfers` 保存每 Tab 并发和每连接带宽的全局默认值；`SshConfig::sftp_transfer_policy` 可为单个服务器覆盖这些值，进程级同时上传上限仍为全局值。
新 SFTP worker 启动时复制生效策略，因此修改设置不会改变进行中的连接。共享异步限速器在
同一连接的全部上传/下载任务之间计量 64 KiB 的读写块；0 表示不限速。Slint 不接触秘密或 russh handle。

每个请求都会重验远端路径和 handle 元数据，每次最多读取 64 KiB，writer queue 只容纳两个 chunk，
每个操作 15 秒超时、传输总期限 30 天，并报告自有的队列、状态、进度和终态事件。递归发现对单次 SFTP 操作设超时，并在部分条目无法读取时继续扫描、报告部分结果。
每个传输同时轮询最多 16 个有序 chunk 请求，包括已完成但等待前序的回复；窗口 chunk 数据最多 1 MiB。
短读只补读自身 offset 范围；丢弃窗口会取消借用的请求 future，不派生游离任务。即使字节数已满，EOF、路径及
handle 复核也必须成功，本地 writer 才能发布。进度最多每 100 ms 更新一次并报告最终字节数，生命周期事件及时报告。目录根的终态事件只会在发现结束且所有已发现子传输都进入终态后发出，因此目录不会在文件仍排队或传输时显示成功；取消会先传播到发现任务、待打开项和活动子项，再结束根任务。应用状态拥有有界行，
分为活动、失败（包括已取消）和成功快照；Slint 只渲染这些 DTO，并发送勾选/批量暂停、继续或取消 intent。
勾选项按钮与“全部任务”菜单共用 transfer 页签栏右侧，菜单包含“全部暂停”“全部继续”“全部取消”。
“全部”仅指当前 SFTP Tab，包括未勾选条目和 application 仍在发现的批次；其他 Tab、窗口保留各自 worker。
worker 拥有有界控制注册表，每项从准入、通道初始化到上传/下载共享同一控制状态。目录子项继承根任务控制，
根任务继承页控制；暂停全部也暂停后续入队任务。条目不能覆盖继承的暂停，需继续所属目录或使用全部继续；
全部继续同时清除单项暂停。控制确认保留字节计数和暂停前阶段，因此排队项恢复后仍是排队，迟到进度不会抹掉暂停。
暂停在操作/chunk 边界生效，已发出的有界请求可完成确认，后续操作和最终发布等待恢复；不会中断并重放已经执行
一部分的远端 rename。取消唤醒暂停任务并清理。勾选和全页控制通过一条有界命令原子提交，入队被拒绝不修改 UI 状态。
全部取消推进 application 提交代次，停止并 join 本地上传发现，并用有界的启动前取消记录拦截迟到的已接受请求。
后续用户新建批次获得新的页控制。自动重连重放前恢复页及单项暂停意图；主动断开清除暂停并使旧 producer 失效。
上传和下载任务在异步侧等待队列容量或数据，只向 blocking pool 提交有界的读写批次。断点和工作区保存可以在文件流等待期间使用线程池。
暂停/继续是 worker 生命周期内的契约：writer 保留部分文件，流只在该 worker 仍运行时从当前 offset 继续。SFTP 文件传输另使用每个 Tab 的私有断点目录。每条断点记录有大小限制并原子替换，只保存传输身份、源文件元数据、自有部分文件身份、已确认 offset 和已确认前缀的 SHA-256 摘要。下载恢复前重验源文件、本地部分文件和远端前缀，然后从已确认 offset 继续。上传恢复前重验本地源和自有远端临时文件，截掉未确认的远端尾部，再从最后确认的写入位置继续。发布回复丢失会标记为需要人工检查，不会自动重放。SSH transport 断开时，application 会保留每个已接受且未完成的传输意图，只保存自有路径、大小、过滤规则和批次元数据。活动、排队、目录发现和等待冲突确认的行会进入等待重连状态；worker 准入保持有界，新的 SFTP attempt 报告 `Connected` 后，application 按顺序重放保留的意图。应用重启时会从相同私有断点目录读取未完成文件，完成既有主机密钥和认证流程后，在队列中显示 **Ready to resume**。目录根会重新发现，子项 ID 由根 ID 与远端路径稳定派生，因此旧子项不会重复出现。旧 worker 的事件仍由 attempt ID 隔离。只有自有 `.part` 或远端临时文件通过身份、源元数据和前缀摘要校验时才会复用。用户主动断开或关闭 Tab 会清除意图并标记断点已取消。


每条有界 transfer 行只在应用状态中保留可选的本地路径和远端目标。终态记录可由 blocking 平台 opener 显示
非符号链接的本地路径；Slint 只得到布尔能力和不透明 transfer ID。上传、远端写操作或下载成功时，只有
相应远端或本地栏仍显示受影响目录或其祖先目录，才会发起新的列表请求。目录正在加载期间的成功事件合并为
该目录的一次后续刷新；若导航到其他目录则丢弃待刷新请求。刷新复用普通目录导航且不写入历史；取消、失败、
跳过或迟到的完成事件不会触发刷新。
上传目标就绪状态取决于最后打开的远端路径和待处理导航，与目录列表加载状态分离；同路径刷新不阻止
继续上传，导航到其他路径期间则暂停新上传。本地列表在新路径成功返回前保留旧行和选择，SFTP 面板仅在首次
成功加载前自动读取本地目录；之后重新激活复用原状态，本地 Refresh 可主动重新读取。
SFTP 会话重置保留本地目录和选择，同时使尚未完成的本地读取结果失效；远端浏览和传输状态仍重置。
每个已加载的 SFTP Tab 由 application bridge 持有一条原生文件系统监听任务，只监听当前本地目录。
容量为 1 的通知信号与短时防抖合并事件突发，再复用现有后台目录读取；成功导航后切换监听路径，Tab 关闭后
监听任务尽快退出。监听器只保留弱 Slint UI 引用，不持有 SSH handle 或凭据；文件系统不提供通知时仍可手动刷新。

本地 writer 会校验每个路径组件，拒绝符号链接穿越和非普通文件目标；Unix 上创建该任务专属的 `0600` `.part`
文件。普通下载遇到同名普通文件时进入 worker 所有的冲突队列，与上传共用 `ModalFrame` 弹窗，逐文件提供跳过、覆盖、
保留两者。可选的“应用到本批次”覆盖本次选择/拖入中已等待及后续文件，包括递归目录内的文件；新批次重新询问。
运行时重连 intent 保留批次归属，但关闭或重连会丢弃 worker 的选择策略和目标 fingerprint。普通下载合并已有真实目录树，
再逐文件处理冲突；链接及文件/目录类型冲突仍拒绝。等待选择计入有界队列容量，并释放网络任务；单文件、目录和整页取消均清理待定选择。主动跳过的文件进入 Skipped，并从目录重连重放中排除。目录汇总分别计数用户跳过与发现错误；全部跳过时目录为 Skipped，完成与主动跳过混合时仍算成功。

完整下载后先 flush、fsync，再发布最终名称。未授权覆盖时不会替换并发创建的文件；保留两者在扩展名前添加序号，
并在其它下载抢占该名称时重新选名。覆盖在用户选择后及原子替换前分别核对目标 identity、大小和时间戳；观察到目标元数据变化则失败并保留现有本地文件。
下载不完整或取消时删除部分文件并保留原文件；替换成功后，即使发生迟到取消、事件投递失败或目录 sync 失败，也不会删除已发布的替换文件。
其它新文件下载保留发布后观察到取消时删除最终目标的既有清理行为。成功的本地下载会保留。关闭 Tab 会取消并 join 待发现、待打开 subsystem
和活动 transfer。远端文件行右键菜单负责有界下载、单项重命名和删除 intent；远端工具栏保留系统关联程序的外部编辑。全部选中的本地文件和目录、内部拖动根及系统拖入根进入流式发现。本地递归发现在线程池中保留相对路径，通过有界通道发送文件并等待空位，不设文件数、目录数、目录深度或批次大小上限。链接、无效、无法读取和显式过滤的条目会记录结果并继续扫描。单文件按配置的大小策略校验（默认不限）。worker 使用自己的 SFTP session 创建缺失的远端目录，并拒绝链接等非预期类型；每 Tab 的上传和下载并发偏好可设置为 1-16（默认 2），有效并发仍受上述通道预算限制，其余已接受文件在有界队列等待。application 只传递经过校验的路径和大小；worker 会重新校验源文件，
本地 blocking task 只打开源文件一次，每块复核路径与已打开文件的 identity，经两个 chunk 的队列交给 16 请求窗口；
全部写入 ack 成功后才发布。所有 Tab 共享的同时上传数可设置为 1-32（默认 8），此边界每个活动上传
的分块数据约 1.2 MiB，不随文件大小增长。关闭接收端会释放阻塞 reader，并按期限 join。
同名远端普通文件进入 Rust 所有的冲突队列，并由共享 `ModalFrame` 弹窗询问跳过、覆盖或两者都保留。
可选的“应用到本批次”只作用于本次上传/拖入意图中的文件及当前 SFTP worker 生命周期；新上传仍默认询问。
覆盖发布前重新核对远端 size/mtime fingerprint，并要求服务器支持 `posix-rename@openssh.com` 原子替换扩展；
扩展缺失或目标变化时失败且保留原文件。两者都保留时寻找带序号的空闲名称，跳过已被文件、目录或符号链接占用的名称，
不跟随或替换这些条目；请求的原上传目标若已存在，仍只接受普通文件。待传上传意图和冲突提示均有界，
关闭 Tab 会丢弃这些决策。
拖放只接受有界路径 intent，随后复用 bridge 校验与 transfer queue。进程内拖动载荷带明确的本地/远端来源前缀：已选中的本地行携带当前选择，未选中行只携带自身；本地路径拖到 Remote files 会排队上传，远端文件或目录拖到 Local files 会排队下载。外部系统文件管理器上传遵循同一目标契约：macOS 每次收到 `DroppedFile` 都读取当前 AppKit 光标坐标；Windows 查询 Win32 屏幕光标并转换为客户区坐标；Linux X11 查询实时 Xlib 窗口指针；Wayland 和其他平台使用当前外部文件 hover 的最新 Winit `CursorMoved` 坐标。bridge 再询问声明式 SFTP 几何该坐标是否位于可见的 Remote files 目标。该几何只负责选择目标；在排队前，application bridge 会重新校验活动 SFTP Tab 的当前连接和稳定的远端目录。这样 Slint 的陈旧 presentation snapshot 不会静默拒绝有效的原生 drop，同时缺少原生/hover 坐标、落在其他目标或实时状态尚未就绪时仍会拒绝，绝不按活动目录猜测；Slint `DropArea` 仍负责进程内路径。连续送达的原生文件事件共用短生命周期上传批次，使同名冲突的本批次选择作用于该次拖动的文件。

在 macOS 上，从可见远端普通文件或目录开始拖动会改为创建 copy-only 的 AppKit `NSFilePromiseProvider`（文件使用 `public.data`，目录使用 `public.directory`）；目标接受拖放后，主线程 delegate 才取得目标最终 URL，并把这个 owned 路径交给常规的有界 SFTP 下载请求。delegate 不读取远端内容也不写本地文件；网络 stream 和安全本地 writer 仍由 SFTP worker 独占。该拖动存活期间，临时 AppKit destination 是裁剪到拖动开始时已启用 Local files 几何的子视图，并且只接受同一个发起原生 source。回拖到 AxSSH 窗口的其他位置会被拒绝；只在 Local files 区域释放才使用已捕获的 Local files 目录，因此焦点或导航变化不能重定向目标。该区域不可用时，拖到 Finder 仍可工作，但回到 AxSSH 会被拒绝。它作为普通的 `Downloaded` transfer 完成，不会自动打开结果文件。目录 Promise 只有在递归发现和所有子传输完成后才完成；发现阶段会重新确认远端目标仍是目录，若它已经变成普通文件则 Promise 失败。远端目录成功打开后，worker 通过与文件下载共用的 canonical、拒绝符号链接和不覆盖本地目标的安全 helper 创建根目录及每个发现的子目录，因此空目录和嵌套空目录也会保留。首次传输拒绝已经存在的最终目录；重连重放只允许复用仍为真实目录的既有目录树，仍不会替换文件或链接。链接、被过滤条目和全部非 macOS 平台仍走进程内拖动路径。请求成功排入 worker 后，临时 native destination 会立刻从窗口移除，因此下载进行时不会拦截 AxSSH 的普通输入；provider 和 delegate 只保留到该 terminal transfer 事件完成 promise。

原生输入 hook 在 Slint 分发前捕获并校验真实的左键按下事件。启动拖拽只消费该事件一次，并复核原生窗口和实际按键状态；松开、失焦和窗口关闭会先清理快照，防止合并后的 Slint moved 重用已结束的手势。moved 回调不再读取 AppKit 后来的 `currentEvent`。鼠标快照和待完成原生 promise 各限制为 64 项。

每个 promise 绑定 Tab UUID 和 SSH attempt UUID。下载入队时重新校验该连接代次；session monitor 在终态事件、接收端关闭或任务释放时取消本代次的 promise，不影响新连接。每个 Finder completion 只有一个 owner，在成功、失败或取消时调用一次，非法目标和迟到请求也返回失败。重复请求只拒绝自己的回调，不替换原回调。启动和入队错误显示在发起 SFTP 栏的状态中，旧代次的迟到错误不能覆盖新连接的状态。显式原生目标继续使用不覆盖契约，不弹出普通下载的同名文件提示。

### 外部文件编辑

`crates/axssh-app/src/app/remote_edit.rs` 持有每 SFTP Tab 最多 8 个编辑上下文、私有本地副本、系统关联打开和父目录监听。下载和回传复用有界、有序的 SFTP 写 worker；`ReadEditFile`/`WriteEditFile` 与 `crates/axssh-transport/src/sftp/edit.rs` 保持任意编码/二进制字节，采用 `settings.sftp_transfers.remote_edit_max_file_mib`（schema v36，默认 4 MiB，规范化范围 1–64 MiB，旧配置缺失时默认 4）。主窗/独立窗口 Settings 的预览和保存传递该值；每个编辑网络操作携带自己的字节上限，SFTP 在文件访问前复核。本地副本创建、打开、有界读取和回传入队读取当前设置；设置变化时监听器强制重新检查，即使文件元数据未变化。已排队网络操作保留当时的上限；超限本地副本保留，已有更大的远端原文件可以回传符合新上限的缩小版本。下载前后核对路径和 handle 的 size/mtime，要求预期 EOF，并复用 16 请求窗口。回传独占创建私有远端临时文件，保留普通权限位，发布前复核原文件 size/mtime 和权限，再使用 `posix-rename@openssh.com` 原子替换。扩展缺失、冲突或写失败保留原文件；断线后无法保证远端临时文件清理。远端 inode 替换不保留 hard-link identity 或 ACL。

Slint 只接收路径、状态和动作标记；内置文本框、文本草稿、Save As 和文本变化回调全部移除。本地副本创建、读取和 opener 均在线程池执行。Windows 等待系统 launcher 的启动结果，其他平台使用 detached 系统打开；编辑器进程退出不代表文件关闭。监听使用单槽合并信号、500 ms 防抖和 5 秒元数据兜底，未变化的兜底检查不读内容；监听父目录兼容原子替换保存。每个文件最多一个回传在途，仅匹配的 operation ID 更新远端基线后才能回传下一次保存。内容摘要只去重本地保存，不承担信任校验。自动上传默认开启，可关闭。

停止编辑、断线、重连或关闭 Tab 按 Tab/attempt/edit ID 使监听失效，保留副本且不重放旧编辑。同一远端路径再次 Edit 复用已有副本。缓存达到 128 项后拒绝新增，不自动删除可能尚未回传的内容；只有取消准备且尚未交给 opener 的副本会清理。另存为其他本地文件名不改变监听映射。远端 size/mtime 是乐观检查，无法检测同大小且同时间戳的改写；跨进程恢复和合并冲突仍是独立工作。

## Telnet 与 Serial 传输契约

Telnet 被明确标记为明文，且绝不共享 SSH 凭据或信任字段。RFC 854 事件、选项状态、协商
响应、IAC 转义和 subnegotiation 编码由 `libmudtelnet-rs` 负责。本地 64 KiB 有界分帧
适配器先组装完整命令、协商与 subnegotiation 再调用 parser，并把成对的 `IAC IAC`
还原为终端数据；它只隔离已确认的跨调用分片边界，不重新实现选项语义。协商命令不会进入
`TerminalModel`；Echo、Suppress-Go-Ahead、Binary、NAWS 和终端类型（TTYPE）等受支持选项得到明确响应。
AxSSH 回报 `xterm-256color`，收到 `IAC SB TTYPE SEND IAC SE` 时发送
`IAC SB TTYPE IS xterm-256color IAC SE`；未知选项被拒绝，且只有对端接受后才发送 NAWS。
Telnet 输入是经过 IAC 转义的字节流，不是远端 PTY 行规程：使用终端模型已经编码的字节，不把裸
`LF` 自动改为 `CRLF`，也不在 `CR` 后自动删除或追加 Telnet `NUL`。TCP connect、协议帧、输入输出批次、错误、
队列和 shutdown 等待都有上限。连接建立后 Telnet socket 启用 `TCP_NODELAY`，避免交互按键写入
额外等待客户端的 Nagle 聚合；它不提供本地回显，也不能消除远端处理和网络 RTT。Telnet ENVIRON、LINEMODE、压缩/MCCP、CHARSET、GMCP/MSDP
和其它可选扩展仍明确关闭。

Serial 是原始字节流传输，不是远端终端协议：没有 `TERM` 协商、PTY、NAWS、window-change 或远端终端尺寸上报契约。其本地 `TerminalModel` 仍会跟随界面 resize，但不会伪造远端能力。Serial 发现通过 Tokio blocking 边界调用操作系统枚举 API，只返回 descriptor；不会打开
候选设备、切换 modem line、写入探测字节或推断 baud/parity。Session Editor 只有在用户选择
Serial 或明确刷新列表时才请求扫描；应用启动不会枚举串口。用户发起连接后再次扫描；存在 USB 身份时必须解析到唯一设备，
然后才启动由 worker 独占的串口 handle。找不到或出现歧义时默认拒绝；仍支持手工端口名。
Serial 参数和可选的非敏感 USB 身份元数据可以持久化，设备 handle 和通信内容不能持久化。
离开 Serial 模式或关闭编辑器会同时清空 descriptor 和 Slint 选项 model；代次检查会丢弃迟到
的发现结果。

## Runtime 与资源生命周期

`crates/axssh-app/src/app/runtime.rs` 在应用生命周期内创建一个 Tokio runtime，但 worker 池是显式有界的：按主机并行度使用 2 至 4 个异步 worker，最多 8 个 blocking worker，blocking 线程空闲 2 秒后允许退出。这样不会按逻辑 CPU 数使用 runtime 默认的异步线程数，也不会让短暂的文件、字体、图标或平台任务留下无界的 blocking 池。Session worker、SFTP transfer 和本地 PTY 线程仍由各自 Tab 或 worker 独占，并在应用退出前取消、join 或按超时终止。

SFTP 图标预热只在需要时运行，每批最多 64 个唯一 key，进程内最多保留 128 项。关闭最后一个 SFTP Tab 会清除扩展图标、使排队代次失效；预热目标只保存 `AppState` 的弱引用，因此迟到任务不会延长状态生命周期。Rust 会丢弃缓存中的 RGBA buffer，但 provider、Slint image、Fontique collection、CoreAnimation surface 和 macOS allocator 仍可能保留进程级缓存。已注册的 Fontique 字体没有可靠的运行时卸载 API，不能把 RSS 立即下降当作契约。排查泄漏时，应在相同 Settings、Terminal、SFTP 打开/关闭流程后重复采集 `footprint`/`vmmap -summary`；单次 sample 或峰值不能证明泄漏。

应用拥有的窗口资源与 renderer 无关。在 detached 返回、detached 关闭和进程退出时，
`release_window_resources` 将所有有界 Slint model 替换为空 model，清空编辑器/SFTP/安全提示文本
和计数，然后移除 `AppWindow` 强引用。Slint 启动任何线程之前，AxSSH 会启用 winit backend 的
`SLINT_DESTROY_WINDOW_ON_HIDE` 生命周期选项。随后的 hide 会 suspend renderer 并销毁原生 Winit
window，释放 detached 窗口的 Metal/CAMetalLayer drawable，而不是只让它不可见。原生关闭会先移除
workspace route 并释放应用 model，再返回 `HideWindow`，由 Slint 恰好执行一次销毁。SSH/SFTP worker
仍由各自 Tab 拥有；detached 窗口返回或关闭不会断开连接，也不会重新认证。共享的 Skia、Fontique、
CoreAnimation、Metal 和 macOS allocator cache 仍可能保留进程级内存，因此不承诺 RSS 会立刻下降。

## 日志生命周期

`crates/axssh-desktop/src/main.rs` 在创建 UI 前建立唯一的 `LoggingGuard`，并保持到 Slint 与 Tokio 生命周期
结束之后。`crates/axssh-desktop/src/logging.rs` 通过有界无损队列写入按 UTC 日期滚动的文件，最多保留
15 个，同时把 `INFO` 及以上事件镜像到 stderr。stderr 接收原始日志字节；`crates/axssh-desktop/src/logging.rs`
不规范化行结束符。guard 释放时先写退出事件，再排空队列、刷新当前文件并 join writer 线程。运行字段可以包含 session ID、host、port 和主机指纹；禁止记录
凭据和终端内容。About 只接收 guard 已创建的日志目录 owned path，通过应用 bridge 打开它，
不改变日志模块的所有权。
同一目录还由 `LoggingGuard` 创建私有的 `ax_ssh-crash.log` 并安装进程级 panic hook。
hook 会在转交 Rust 默认 panic hook 前同步写入 panic 内容、源码位置、线程/进程/平台元数据、
renderer 环境变量和强制采集的 Rust backtrace。它与有缓冲的滚动 writer 分离，因而 Objective-C
回调触发 abort 时仍尽量保留第一段 panic；该文件同样禁止记录凭据和终端内容。

## 持久化设置与字体资源

`assets/fonts/` 保存随程序提供的 Maple Mono NF CN、Iosevka Term、JetBrains Mono、
Monaspace Neon 和 AxSSH Nerd Font Fallback 及各自许可证声明。JetBrains Mono 四个字重会编译进
可执行文件，作为始终可用的应用和 Terminal 默认字体。Tokio blocking task 只解析并校验 AxSSH 资源路径中
已选中的其他自带字体，再由 Slint UI 线程把嵌入字节或 Fontique 路径 source 注册到共享 collection；外部
TTF 不再由应用长期持有完整 `Vec<u8>`。第一个 Terminal 或
本地 shell Tab 只通过一条应用层加载路径，确保已选的自带主字体（如适用）、Maple Mono NF CN、
Iosevka Term 和 AxSSH Nerd Font Fallback 已注册。恢复已有终端也执行相同初始化。启动恢复和打开工作区文件共用
`ConnectionContext::resume_restored_terminals`，恢复 profile 终端和重试本地终端都会在启动 worker 前
请求相同字体加载器。只有 SFTP Tab 的工作区不请求终端字体。自带字体先完成注册、推进字体代次并刷新工作区，
使已存在文本的测量与绘制边界重新计算。加载任务收到 UI 注册成功的确认后，才通过独立的 blocking
调用扫描系统字体；系统扫描缓慢不会推迟自带字体可用，完成后再次推进代次并刷新。
`FontRegistry::register_loaded_font` 是唯一自带字体注册边界：共享 Fontique 的
`Hani` 回退以 Maple 为首，Common script 以 Iosevka 为首。两个列表均先安排这两个字体，随后使用 AxSSH Nerd Font Fallback。
第一个 Terminal 加载任务还会从 blocking worker 的系统扫描结果中保留最多 256 个等宽字体族名，即使自带字体
均已注册也会执行。UI 把这些已安装字体合并到自带字体之后、平台原有回退之前；替换列表前先读取平台
默认值，按字体 ID 去重，并在后续自带字体注册时保留系统候选。一般缺字由排字器的真实覆盖查询处理；
快捷键字形单独采用下述所选/系统/内置顺序，不替换字符或硬编码平台字体名；剩余覆盖取决于已安装字体。
终端呈现层按 Unicode `Emoji_Presentation` 属性和显式呈现选择符选择字体角色。
`ℹ` 这类默认文字呈现的符号、`ⓘ` 这类带圈字母，以及 U+1FB00–U+1FB8B 和 U+1FBF0–U+1FBF9 的旧式计算机块图形与七段数字优先请求 Iosevka。
未明确指定字体时，排字器可能在 Common 回退前尝试 Emoji 通用字体族。之后在 Settings 即时预览中首次选到的
自带字体也经同一 registry 按需加载。候选设置先立即应用，注册
完成后再读取当前内存设置重新应用，避免迟到字体读取恢复旧选择。Appearance 只拥有应用字体、显示模式与配色；Terminal
拥有自己的字体、字号、行高、
文字亮度、粗体亮色、可选语义高亮及其状态颜色覆盖和终端交互设置。两个字体列表都固定先显示自带字体，随后显示由 `fontdb` 在
Tokio blocking task 中发现、按大小写无关去重并按字母排序且有数量上限的系统等宽字体。
`Theme.application-font-family` 统一驱动窗口默认字体和非终端等宽标签，
`TerminalViewState.font_family` 是请求的终端主字体。Slint 实测重复 `M`、`i`、`W`、`0` 和空格样本的
advance，末尾保留非空格哨兵。实测不等宽时，网格、光标和 IME 使用嵌入的 JetBrains Mono，
不改写已保存的选择。构建和运行时都不会从
`third_package/axshell` 加载字体；发行包必须把
`assets/fonts/` 保留在可执行文件旁或平台资源路径中。Maple Mono NF CN、Iosevka Term 和
AxSSH Nerd Font Fallback 提供内置汉字和符号覆盖，发行包应保留其许可证声明。
Monaspace Neon 是可选主字体。Nerd Font 子集由终端自动调用，设置中的字体列表隐藏该子集。
Slint 测量实际主字体的
1000 个 Latin cell；其 `Text.preferred-width` 会向上取整到整数逻辑像素，用长样本取平均将单格
取整误差限制在 0.001 逻辑像素以内，避免长盒线字形与独立竖线逐列累积错位。终端网格使用该主字体的
Latin 等宽 advance 作为逻辑单元格宽度。Han fallback 从分配的两格 span 左边缘绘制，不扩大所有列。
`crates/axssh-app/src/terminal_render/typography.rs` 保留原始 Unicode 与协议列，并将部分单格符号改为字符格矢量绘制。
绘制范围包括方向与换行箭头、`↳` 和 `⎿` 等树状输出连接符、U+2800–U+28FF 全部盲文图案，
以及 `⌘`、`⌃` 的文字形态。盲文按编码中的八位点阵逐点绘制，空白 U+2800 不产生可见墨迹。
VS15 仍请求文字呈现；VS16、键帽序列、默认 emoji、连接的象形字符和 OSC 66 缩放文字继续由字体排字。
块状光标复用源字形的几何路径或字体角色。

Rust 终端网格持有跨输出分片的字素续接。Unicode 17 字素分段和 Unicode 18 字符串宽度使 ZWJ、
肤色修饰与旗帜序列共用一个主格及两格跨度。单格字形可在当前逻辑行内扩到下一格，包含插入模式。
行尾扩宽时，若自动换行能到达可容纳两格的行，网格会搬移整簇并保留样式、保护属性和链接。普通全宽软换行在原格保留宽字占位，
供重排和逻辑复制使用。缩窄或无法扩宽时保留原占格。Escape、C0/C1 控制、调整网格尺寸和切换缓冲区都会结束续接。
每个主格最多保存 63 个附加码点。呈现层和逻辑选区使用同一格宽，复制双格字形任一半时均保留该字形的原始码点一次。
天城文、孟加拉文和古吉拉特文 virama 连字跨字节分片保留 Unicode 17 字素边界，
按 Unicode 18 字符串格宽占位，选中任一格都会复制原文一次。ANSI 样式边界保留网格列，成形层再合并相邻文本。

终端快照使用 ICU4X Unicode 18 属性和 UAX #9 算法计算双向文字的显示位置。软换行续接同一段落，
可取相邻历史行作为上下文。每个物理行在已占格范围内重排，超过 64 行或 64 KiB 的段落按逻辑顺序显示。
主字与附加码点一起移动。左边界的方向标记跨输出分片等待下一个可打印字符，终端控制边界会清空待写入的标记。

重排行的快照携带视觉列与逻辑列的双向映射及各格方向。应用用映射定位显示光标，Slint 用它处理指针命中、
选区、链接高亮和鼠标格坐标与像素坐标。编辑、光标查询和复制沿用网格逻辑顺序。
相邻的强 RTL 文字段或从左向右的孟加拉文、天城文、古吉拉特文、古木基文段，在脚本、字体属性和闪烁模式一致时可以共用一个成形项。
应用检查逻辑顺序和文字方向是否与已解析的视觉格一致。
成形项保留逐段 ANSI 前景色，并替换对应的分段文字项。终端原文进入 Markdown 富文本解析器前会转义标点。
镜像标点采用 ICU4X 数据。块光标位于成形段内时，应用按视觉列选取已有成形段。
Slint 从同一行内起点以光标文字色重绘整段，沿用字体属性和 DEC 行尺寸变换，并裁剪到光标覆盖的格。
DEC 尺寸行的文字、选区、光标和指针以网格左缘为起点。

REP 重复前一个可打印 Unicode 码点。零宽附标不会替换重复目标；C0 控制、转义/控制序列和 REP 本身会清除目标。
因此 REP 遇到多码点字素时只重复最后一个可打印码点。

Hermes 嵌套输出回归在主窗口和独立终端、两种文字模式下检查 `⎿` 与 `↳` 的单格路径，
并保留原字符、ANSI 颜色、协议列和选区文本。

ASCII 继续批量排字；只有在自带 Iosevka 的常规、粗体、斜体及粗斜体中均与 Latin cell 等宽的
单格符号，才允许同样式连续合并。真实 Parley 回归检查覆盖和 advance，Slint 以 letter spacing
补偿符号字体与主字体的实测宽度差；样式、字体角色、超链接、宽字符和组合字符边界仍保持独立。
每个普通 Text run 都测量实际不换行排字宽度；绘制框取实测宽度与协议 cell span 中较大者，
并限制在 pane 剩余宽度内，使宽回退字形可以越出较窄的逻辑 cell 完整绘制。run 原点、后续列、
光标、选区及复制继续使用终端模型的格坐标。
应用在构建时从内置 Maple Mono NF CN 常规和粗体文件提取超出 advance 的私用区字形水平轮廓范围，
同时提取 AxSSH Nerd Font Fallback 的全部 231 个字形轮廓。子集来自 Nerd Fonts v3.5.1 的
Symbols Nerd Font Mono 常规体，补齐目录中的缺字。视图将单格图标的轮廓范围和回退字体选择传给 Slint。
两种文字模式均按实测格宽等比缩放并居中，块光标复用轮廓范围及字重。回退子集始终按常规字重绘制。
Powerline 分隔符和 OSC 66 缩放文字沿用各自的绘制路径。

单格的 `⌘`、`⌃` 文字形态与箭头、盲文共用宽 128 单位的字符格坐标，笔画随终端单元格缩放，列宽仍为一格。
主动请求 OSC 66 缩放的文字继续由字体排字。Shortcut 字体 bridge 为这种排字保留各样式字形覆盖查询，
按所选终端字体、平台 Monospace 与 Common/Han 候选、有界后台发现及内置回退顺序解析，并按字体和注册代次缓存。
两条绘制路径都保留协议列、输入及原始复制内容。
`crates/axssh-app/src/terminal_render/geometry.rs` 独立生成宽 128 单位的有界字符格路径，覆盖细线、粗线、粗细混合、双线、单双混合、圆角和虚线盒线、
块字符和 Powerline U+E0B0–U+E0B7。`• ◦ ● ○ ◉ ◎ ◌ ◍ ◯ ⦿ ⏺`、U+25D0–U+25D5、U+25F4–U+25F7、换行箭头、树状连接符、全部盲文图案以及按键符号均可用字符格几何绘制，块光标复用源路径。
六个基础箭头的箭杆等长，长箭头 `⟵ ⟶ ⟷ ⟸ ⟹ ⟺` 在单格内延伸得更远。开口循环箭头 `⟳ ⟲`、弯折箭头 `⤴ ⤵` 和装饰箭头 `➜ ➝ ➞ ➟ ➠ ➧ ➨` 也使用字符格路径。
`⌘` 绘制四个闭合环，`↵ ⏎ ⌤` 和 `␣ ⎵` 各用独立轮廓。普通 `⌨` 绘制键盘轮廓，带 VS16 的 `⌨️` 使用 emoji 字体。
盲文在 128 × 192 的视框中绘制直径 36 单位的圆点，点心横向间距为 44 单位，纵向间距为 48 单位。
Unicode 八位编码决定点位，空白帧没有可见墨迹。同心圆和部分填充的圆形用反向轮廓保留空白。填充路径使用完整绘制区域，描边路径为线宽预留边距。Emoji 呈现、组合字符及 OSC 66 缩放文字使用字体。
`TerminalGeometryGlyph` 使用物理像素对齐的绘制段边界、解析后的前景色及阴影密度透明度。
盒线横坐标使用网格实测列宽，使绘制段长度或 ANSI 样式不同的相邻行在同一列接合。
双线沿两条平行线绘制，混合交点把单线接到双线上。圆角和直线在格边相切，虚线沿网格保持规则间隔。
路径与文字共用既有稳定 run model 和可选静态行缓存，选区、光标、目标高亮与预编辑保持在缓存之外。
`TerminalPaneGroup` 通过追踪 pane 行的读取绑定视图，使 Settings 更新时的标量字体信息与内部 model 同步推进。
grid 的每个 run 都从视觉格列开始。该共享 cell 宽度和配置的行高百分比统一计算渲染、选区、
光标和向下取整的 PTY 尺寸；光标快照会把落在宽字符续格上的位置归一化到首格，并携带一格或两格的光标跨度，
避免中文 glyph 被单格覆盖层裁剪。选区背景在选中逻辑列对应的视觉位置逐个绘制固定单 cell 矩形。
`TerminalPane` 只计算一个内容区光标 cell y 坐标，
网格、预编辑覆盖层和原生 IME proxy 共同使用它，pane clip 是唯一的
垂直溢出边界。每个 pane 的完整行都向下对齐：不足一格的高度保留在第一行上方，超过最大行数后的空间也保留在网格上方；
只有低于三行保底的 pane 才裁切较旧的顶部行。IME 和指针坐标使用同一原点。pane group 会把每个终端 surface 裁剪到分配的 split 矩形，pane 自身再裁剪网格、光标、
预编辑覆盖层和透明 IME proxy，确保尺寸过小的嵌套分屏不能绘制到相邻 pane 或工作区之外；终端只会在这些度量和布局稳定后合并发送 resize。

首次打开 Settings 时会单独在 blocking worker 中发现本地 shell、供选项 model 使用的系统等宽字体和
已知 X server 安装位置；Terminal 回退发现不会打开 Settings 或创建它的选项 model。
再次激活现有单例 Tab 不会重复扫描。关闭 Settings 会释放发现出的系统字体与 X server
选项 model，同时保留自带字体选项和有界的内存 shell 列表。已经注册到 Fontique/Slint 的字体族
没有可靠卸载 API，会保持进程级可用；平台字体/应用/图标数据库和 allocator 也可能在 AxSSH 丢弃
引用后继续持有自身缓存，因此不能预期进程 RSS 立即下降。

`UiLanguage` 是 config 拥有的策略，保存 `system` 或规范的内嵌 locale（如 `en`、`fr`、`zh-CN`、`zh-TW`）。
schema v36 保持，旧 `english`、`simplified-chinese`、`japanese` 别名仍可读取，未知值规范化为
跟随系统。配置 crate 的构建脚本调用 `crates/axssh-config/build/languages.rs` 发现 PO 目录，校验各目录 `language.json`，并在
`OUT_DIR` 生成静态注册表。英文源语言只有元数据，无需 PO。config 拥有匹配策略，应用 bridge
将注册表本名和临时索引映射到 Slint model；两层都不再枚举各语言。

系统匹配顺序为精确 locale/别名、明确或按地区推导的书写系统、地区、语言、英文。书写系统
不兼容时，不会把繁体系统 locale 选成简体中文；`zh-TW`、`zh-HK`、`zh-MO`、`zh-Hant` 使用
内嵌 `zh-TW`，只有 `zh` 时默认 `zh-CN`。法语、西语、德语和韩语跨地区使用对应语言目录，
葡萄牙语默认 `pt-BR`；缺少兼容书写系统或语言时仍回退英文。
俄语和乌克兰语分别使用 `ru` 和 `uk` 目录；`en-GB` 使用英式显示拼写，其它英语地区保留默认
`en` 源目录。国家和语言标识不同：`uk` 表示乌克兰语，英国使用 `en-GB`。
新增目录与元数据无需加入语言专属 Rust/Slint 分支。语言名使用本名，
跟随系统标签仍使用 Slint 的响应式翻译。

`crates/axssh-app/build.rs` 在构建时通过 Slint 编译器内嵌 PO 目录。
目录也保存 `translations/settings-search.json` 的 `settings-search` context 译文。
`scripts/build_translations.py` 生成签入仓库的静态搜索数组，按原始行索引读取译文，保留英文
路由 ID 并避免逐行扫描翻译映射。`build_zh_catalog.py` 保留为兼容命令。通用校验器遍历所有
目录，检查缺失/过期/空译文/fuzzy、重复键、locale/复数头部及参数身份/次数；CI 与发布预检
验证翻译和生成数组。流程见[翻译维护说明](../translations/README.zh.md)。

Slint 只提交当前注册表内的临时选择索引；应用 bridge 在 blocking 事务成功持久化 locale 后，才在 UI 线程切换
进程级内嵌 locale，并同步所有存活主窗口与独立窗口。普通 Settings 预览/保存保留最后提交的
语言，避免并发预览覆盖。远端 Terminal 内容、用户值、日志和运行时技术错误详情不进入翻译键。

egui 工作区从 `translations/<locale>/egui.ftl` 内嵌 Fluent 目录，由配置层解析语言和别名。
`egui_preview/i18n.rs` 通过 egui 上下文共享当前语言资源，缺少的消息逐条回退到英文。
后台保存提交成功后，工作区在 UI 线程替换语言资源并更新 macOS 原生菜单文案。
设置搜索匹配当前语言及英文消息，消息 ID、菜单命令标识和快捷键在切换语言时保持稳定。

发行自动化只拥有发行元数据，不拥有应用运行时状态。发布者在默认分支创建 annotated 日期 tag：当天首发
公开 tag 为 `YYYY-MM-DD`，正整数修订后缀形成 `YYYY-MM-DD-N`。基础日期映射为 Cargo/Debian 的
`YYYY.M.D` 和 macOS build 的 `YYYYMMDD`；
修订映射为 Cargo `YYYY.M.D+N`、Debian `YYYY.M.D-N` 和 macOS build `YYYYMMDD.N`，macOS short
version 保持 `YYYY.M.D`。`scripts/release_version.py sync` 会在提交前更新桌面包 manifest、workspace 锁文件和 macOS bundle 元数据。
匹配候选模式 `20*-*-*` 的直接 tag push 会启动唯一的 Release workflow。它先校验 ref 是 annotated tag，
再由 `scripts/release_version.py` 严格校验日期和所有版本表示后构建。不存在 Create 或 Retry workflow、tag CI
dispatch 或轮询链路；失败时可在 GitHub Actions 中重跑同一 tag 的 Release run，tag 不会被移动。
发布 workflow 构建 Windows x86_64/ARM64、Linux x86_64/aarch64，以及 arm64/x86_64 macOS 二进制；随后合并
macOS 通用 bundle，并在适用的发行包中保留 `assets/fonts/`、图标和独立许可证声明。Linux 发布任务为每个架构
的原生二进制生成 TAR.GZ、DEB 和 RPM，安装包使用从已验证 tag 解析的版本元数据。CI 会分别检查、
lint 并链接 Windows x86_64/ARM64、Linux x86_64/aarch64 和 macOS arm64/x86_64 target。每个 matrix job
执行 target 专属的 `cargo check`、严格的 all-target Clippy 与 `cargo build`；仅当 target 与 GitHub
runner 原生匹配时运行测试，因此 Intel macOS job 会编译，但不会在 Apple Silicon runner 上执行。
Windows ARM64 的 CI 和发布均使用原生 `windows-11-arm` runner，发行文件为 `windows-aarch64` ZIP。
共用 setup action 在恢复缓存前初始化原生 Visual Studio 开发环境，并选择 `clang-cl`、LLVM/libclang 和 VC 路径，
这些环境选择纳入缓存指纹。
CI 只在默认分支成功后写入按 target 隔离的共享 Cargo cache，失败、PR 和 tag job 不会写入；发布 job
只恢复该缓存，并重新构建锁定的 release 二进制。构建前会校验所有版本表示一致，且不会读取或打包
`third_package/axshell`。
发布前，workflow 只向 `scripts/generate_release_highlights.py` 提供已检出的 tag 历史和仓库 URL；
该脚本只返回 Markdown，不拥有应用状态或发行资产。其去重的分类提交摘要作为 Release 正文前缀，
GitHub 自动生成的 notes 继续保留完整提交列表。

`SessionStore` 在现有私有 `sessions.json` 中写入版本化 profile、非敏感 Group 名称和
`settings` 对象，包括分别经过约束的应用字体与 Terminal 字体、终端字号、行高、文字亮度、粗体亮色、可选语义高亮及其状态颜色覆盖和鼠标复制/粘贴偏好、
scrollback、默认 PTY 尺寸、本地 shell 选择和有上限的发现缓存、macOS 的
    Option-as-Meta 偏好、侧栏/Tab 宽度、会话遮蔽字符、收起组名字符数、快捷键、`ThemeSettings`、
    非秘密的 X11 provider/path/启动/兼容设置、SSH 认证方式（可选择 agent，但不包含 agent 端点或
    identity），以及记住密码的默认后端和界面语言策略。schema 版本 23 新增
    `terminal_mouse_local_selection_priority`；默认值与缺失的旧字段均使用标准 xterm 鼠标路由，显式保存的 `true`
    则保留本地选区优先行为。
    schema 版本 22 新增
    `terminal_text_brightness_percent`，保存范围为 60-120、默认 100，并新增默认关闭的
    `terminal_semantic_highlighting`。版本 21 及更早文件会丢弃旧最小对比度字段并迁移为 100，
因为二者不存在安全数值映射；已保存的语义覆盖色会保留，但启用前不生效。schema 版本 21 新增跟随系统的界面语言策略；缺失或无效值默认跟随系统。schema 版本 20 增加五项可选 Terminal 语义色字段；空值或无效值跟随活动 ANSI 色表，非空值规范化为不透明 `#RRGGBB`。历史版本中的 link/path 字段仍保留以兼容配置，但不再参与 renderer 或 Settings 表面。schema 版本 19 增加 SSH SFTP 默认目录字段；缺失远端值
    默认为 `~`，本地值为空表示平台 home 目录。schema 版本 18 增加默认关闭的
    `copy_selection_on_select` 偏好；旧配置保持既有右键行为。
    应用调用方通过 `AppSettingsInput` 提交原始值，并按 Appearance、Terminal、Workspace 和
    Shortcuts 所有权域分组。这些输入类型不包含 Slint 值，规范化后仍写入同一个持久化
    `AppSettings`，不会把 Slint 值泄露到 JSON schema。schema 版本 25 增加默认开启的
    `terminal_compact_rendering` 和默认关闭的 `terminal_row_render_cache`。前者移除多余的逐 run
    Slint item 和默认背景矩形；后者启用 renderer 持有的静态行图层，并可能增加图形内存。旧文件缺失时采用这两个默认值。schema 版本 26 增加独立的聚焦和可见未聚焦终端刷新上限
    `focused_terminal_refresh_fps` 与 `unfocused_terminal_refresh_fps`，保存范围为 1-120 FPS，默认分别为 60 和 4；
    缺失或无效值会限制到该范围。它们限制所有 renderer 的呈现节奏；软件 renderer 保留有界最新帧合并，
    仅不采用 non-software 的持续输出降档。Appearance 中的 `terminal_cursor_blink` 默认开启，旧文件缺失时保持该默认值；关闭后仅让聚焦终端光标常显，不改变终端/IME 的光标状态。Appearance 的
    已撤回的 `terminal_partition_strategy` JSON 字段在读取旧设置时会作为未知字段忽略，不再属于设置 schema 或运行时状态。schema 版本 29 增加逐 SSH profile 的可选 `credential_vault_key_saved` 标记，用于表示应用自动生成的加密保险库密钥；读取旧 profile 时仍接受 `credential_vault_key_in_keyring` 名称，旧 profile 默认是 false。新的应用设置默认使用 `encrypted-vault`，选择 `system-keyring` 仍是显式选项。schema 版本 30 增加私有 session store 的有界 `recent_workspaces` 路径列表；旧文件默认为空，列表不包含工作区内容或秘密。schema 版本 31 将 SSH profile 的 X11 布尔值改为 `off`、`untrusted` 或 `trusted`；legacy `false` 和 `true` 分别迁移为 `off` 和 `trusted`，profile 不含任何 X11 cookie。schema 版本 27 增加
    `software_presentation`，稳定值为 `layer-images` 和 `damage-backing-store`；缺失或无效值采用默认的脏区
    backing store，显式保存的 `layer-images` 仍作为兼容性回退。schema 版本 24 增加
    `RendererPreference`，稳定值为 `automatic`、`gpu` 和 `software`；缺失或无效值使用
    Automatic。该偏好只在首个窗口创建前读取，绝不会热切换已运行的 renderer。schema 版本 16 新增
    收起 Group 徽标字符数设置，`0` 表示完整组名，
    旧文件缺失时保持默认的两个字符。schema 版本 15 新增独立的应用字体；旧文件默认使用 JetBrains Mono，
不会改变已有 Terminal 字体。schema 版本 14 把原有 SSH-only 平铺 profile 字段替换为显式带 tag 的
`ConnectionProfile::{Ssh,Telnet,Serial}`；旧平铺 profile 自动迁移为 SSH，且只有该 variant
可以包含信任或凭据引用。schema 版本 13 新增 `terminal.option_as_meta`；旧文件缺失该字段时
保持 `false`，所以 Option 默认仍产生原生字符、IME 和死键输入。schema 版本 12 将旧
`credential_stored: true` profile 标记迁移为 `credential_storage: "system-keyring"`；
没有已记住密码的 profile 省略该字段。另一种加密保险库记录单独位于私有应用配置目录，
从不包含保险库口令。显示策略独立保存为 System、Light 或 Dark，配色方案独立选择 AxSSH、
Solarized、Arctic、Tokyo、Ember、Forest 或 Custom。固定方案各自提供 Light/Dark 语义色；
配色解析为 Dark 时，共用一套与 axshell 兼容的 ANSI-16 色表，同时保留各自的终端背景、默认前景
和选区色。Custom 分别保存 Light/Dark
两套 13 个语义 UI/终端默认色，并规范化为 `#RRGGBB` 或 `#RRGGBBAA`。schema 版本 11 会
拆分旧的组合模式：Solarized Dark 迁移为 Dark + Solarized；旧 Custom 按背景明暗进入对应的
一侧，另一侧使用安全 AxSSH 默认。主题规范化会保证 Light 表面保持浅色、Dark 表面保持深色；
正文、焦点/强调和状态色至少 4.5:1，必要边框至少 3:1，不安全的终端前景/选区组合回退到
相同明暗侧的安全默认。
schema 版本 10 会把旧 profile 中的 Group 值提升为规范化、去重后的 Group 列表，从而
持久化空 Group 和重命名结果。schema 版本 9 会把旧终端配色迁移到对应的固定主题，以保持
升级前的外观。首次打开 Settings 时才会验证并追加 shell 发现项，结果先留在内存，下一次明确
保存设置时再持久化有界列表；更早的迁移继续只将 schema
版本 7 的旧默认 260px 侧栏改为紧凑 220px，并增加 schema 版本 8 默认 `*` 的遮蔽设置，
不覆盖用户自定义值。密码、passphrase、私钥内容、终端输出、Tab 运行时 ID、子进程和
worker 永远不会序列化。

config 领域会拒绝控制字符，并对 profile 名称、host、username、私钥路径、主机密钥指纹、
串口标识和 Group 名称应用共享字符上限。单个 store 最多包含 1,024 个 profile 和 256 个 Group；
`sessions.json` 在反序列化前与编码后都不得超过 8 MiB。每个反序列化 profile 和每次 store 保存
都会经过同一套领域校验。私有配置与保险库写入使用同目录隐藏 UUID 临时文件、`create_new`、Unix
`0600` mode 和普通文件校验；写入或替换失败时由 guard 删除临时文件。文件同步、平台原子替换、
替换前私有权限检查和父目录同步仍属于同一次提交，不再跟随固定 `.tmp` 路径。

即使没有已保存 profile，展开会话侧栏也会保留列表空白区域的右键菜单，用于新建空 Group
或添加第一台服务器。用户手动收起后切换为窄栏，窄栏仍保留 Local Shell 和相同的行/列表
右键菜单。Settings/About 只保留在平台菜单和快捷键中，不再进入左侧栏。

`crates/axssh-app/src/app/view.rs` 将已选 palette 经过校验的 Light/Dark 两侧同时送入 `crates/axssh-app/ui/theme.slint`。
System 模式把标准控件 `Palette.color-scheme` 保持为 `ColorScheme.unknown`，由 Slint 跟随
运行时平台 palette；手动 Light/Dark 则显式设置。唯一的 `resolved-dark` 同时选择对应 palette
侧、标准控件方向、AxSSH 自绘表面和终端 ANSI palette。Theme 还显式命名 divider、frame/
control border、focus、hover 和 selected 状态 token，避免共享组件各自重新解释基础色。
应用内菜单在 Windows、Linux 和 macOS 统一使用 `FlatActionMenu`，直接消费 Theme 色值；
macOS 屏幕顶部菜单栏继续由 AppKit 系统绘制。主题
还统一字号层级、间距、圆角、标准工作区尺寸、Settings 控件尺寸、编辑器宽度和覆盖层尺寸。
`crates/axssh-app/ui/components/themed-combo-box.slint` 统一拥有所有需要 AxSSH 精确配色的应用内选择控件；
控件表面、弹层、hover/选中行、焦点边框、箭头和滚动指示全部消费语义 `Theme` token，不再
使用 Slint 标准控件 palette。组件保留有界字符串 model、current-index、selected callback、
键盘导航、点击外部关闭和 combobox 可访问性契约。其它标准控件继续使用已同步的 Slint
`Palette`。
`crates/axssh-app/ui/components/flat-action-menu.slint` 统一拥有顶部、终端、会话、SFTP 和文本编辑菜单的表面、
标签、分隔线、禁用、hover 与滚动，最多同时显示十行。Up/Down 和 Home/End 跳过分隔线与
禁用项，Enter/Space 激活，Escape 或外部点击关闭。“最近打开”通过 hover、点击或 Right
打开主题化子菜单；Left 关闭子菜单并恢复父菜单焦点。父子菜单共用一个 popup 生命周期，鼠标可返回父菜单。
既有 TouchArea owner 转发右键，左键选择和文件拖动仍留在原局部 owner。
`MenuActions` 只提供无状态 UI helper；Rust callback 最多扫描 128 行且不保留 model；最近工作区使用固定动作 ID 与有界行索引，
路径名称不会被当作菜单命令。
秘密输入菜单只提供 Paste。
终端和传输菜单 model 只依赖稳定的动作状态标量，输出或进度 snapshot 不会替换打开中的菜单行。

`crates/axssh-app/ui/components/flat-text-edit.slint` 拥有过滤设置的非秘密多行输入，保留
TextInput 选区、IME、键盘编辑和光标可见滚动，编辑动作使用相同主题菜单，替代标准 TextEdit
内含的原生菜单。

`crates/axssh-app/ui/components/elided-controls.slint` 统一拥有单行文本按钮的呈现契约。`ElidedLabel` 将配置
字体的自然宽度测量与可见省略标签分开，并输出 `natural-width`、`line-height` 和
`overflowed`；仅在标签真实溢出时创建有最大宽度且可换行的全文 tooltip。`ElidedButton`
继续让 Slint 标准 `Button` 拥有焦点、键盘、enabled、pressed、可访问性和点击语义；原生绘制透明，
由被动 `ActionButtonSurface` 和测量后的标签统一呈现，外围 hover 观察层把点击留给标准按钮。
SFTP 操作按钮共用该表面，保留自身的上下文菜单和键盘路由。两类按钮从 Theme 统一读取 32px 最小高度、
横向 12px/纵向 6px 内边距、16px 图标和中等字重；字体较高时可增高，限宽文字仍可省略。
普通操作使用轻量边框，主要/选中操作使用浅强调色，hover、按下、焦点和禁用状态分别可辨；
SFTP 工具栏上下各留 2px，图标与文字作为整体居中。调用方显式传入显示 `text`、可选 `tooltip-text`、独立的
`accessible-name`、`enabled` 和 `clicked()`；纯图标按钮保留自身的用途 tooltip。
按钮 preferred-width 同时满足覆盖标签的实测自然宽度加横向内边距，以及平台按钮的最小宽度；
字体和内边距通过共享参数与 Theme 默认值管理。显式限宽按钮仍可缩小并使用同一溢出 tooltip。
会话标题/字段标签、Settings 标签、下拉值/选项、菜单标签、SFTP 列、弹窗标签和空输入占位说明
统一复用 `ElidedLabel`；占位提示只传说明，绝不传入编辑正文或秘密值。标签放在重叠的指针
处理层之上，让 Tooltip 观察 hover 而不接管点击或焦点。`ElidedTooltipContent` 从同一份有界文字
测量和内边距派生最小、首选与最大尺寸，实际尺寸遵循这些约束。Slint 1.19.1 会给自定义内容包装标准 tooltip
外框。内容在与外框完全相同的尺寸上使用应用主题的 tooltip 背景、边框和文字 token，完整覆盖标准
widget 表面，避免出现平台默认颜色的边缘；长路径、多行摘要和短标签的外框都遵循同一内容尺寸上限。这些 UI
局部值不会进入 Rust、持久化、diagnostics、worker 或 transport。
`crates/axssh-app/ui/components/flat-text-input.slint` 统一提供与主题一致的非秘密单行扁平文本输入，供
Settings、会话编辑器和管理弹窗复用。底层原生 `TextInput` 仍独占光标定位、文本选择、
IME、键盘焦点、可访问性以及 Copy、Cut、Paste、Select All 快捷键和标准文本编辑右键菜单。
三类文本 wrapper 共用 `crates/axssh-app/ui/components/editing-text-input.slint` 的 TextInput 内核。
无状态 `TextEditing.handle-key` 只传 KeyEvent；`crates/axssh-app/src/app.rs` 为主/独立窗口通过弱句柄各注册一次。
`crates/axssh-app/src/app/text_editing.rs` 从聚焦输入的实际平台、input type、只读/单行属性和 IME preedit 派生统一策略。
macOS 物理 Control（Slint 的 meta）将 A/E、B/F、H/D、多行 P/N 转成标准段落、grapheme、删除和可视行事件；
普通移动的 Shift 保留原生选区锚点。Windows/Linux 事件以及 macOS Command/Option 继续由原生编辑处理。
密码的复制/剪切/全选保护在 callback 注册前仍由共享内核执行，适配器再次校验秘密策略并禁止扩展选区。
只读删除和 IME 组合态中的新增动作会被消费且不编辑。适配器集中使用锁定 i-slint-core 1.19.1 的焦点/item
事件边界，只调用聚焦 TextInput，不重新分发全局事件、不走终端路由，也不另存文本、光标或撤销栈。
升级 Slint 时必须核对该边界并重跑 Unicode、反向选区、撤销、IME 和密码剪贴板回归。
`crates/axssh-app/ui/components/secret-text-input.slint` 是 SSH 密码、保险库口令和私钥 passphrase 专用的
密码输入，提供粘贴右键操作但不继承普通字段的选择或复制/剪切行为。数值输入继续使用标准 `SpinBox`，不重复
实现范围与增减语义。
`crates/axssh-app/ui/components/settings-controls.slint` 使用这些 token 提供共享的 Settings 图标、导航、
页面、右对齐紧凑字段、设置行、开关、快捷键和操作标题栏。设置行保持稳定的标题/元数据
列，标准控件统一使用 Theme 配置的高度；设置搜索框和结果行也复用这里的基础控件。
`SettingsPage` 提供统一的详情滚动容器，较长的 Appearance、Terminal 和 About 页面保留等价的
页面内滚动容器。`crates/axssh-app/ui/settings.slint` 在只读 `SettingsViewState` 边界后持有统一草稿、未持久化的
分类选择和搜索查询，并接收 application bridge 生成的有界结果列表；编辑继续合并为即时内存预览，
关闭 Tab 时才启动独立的关闭即保存事务。各分类布局拆到 `crates/axssh-app/ui/settings/*.slint`，只接收本分类需要的
局部草稿属性和 callback。
`crates/axssh-app/ui/settings/appearance.slint` 将 Display mode 与 Color palette 分开，并用一个共享
`ThemePaletteEditor` 组件渲染 Custom Light/Dark 字段，避免两套编辑器结构漂移。
`crates/axssh-app/src/app/view.rs` 将当前内存设置的主题映射进 Slint global，并在解析色变化时只重新渲染当前终端
快照。终端渲染使用解析后的默认前景、背景和选区色，同时保留 ANSI 16/256/真彩色语义。
显式启用时，有界语义覆盖层只改变符合条件的可见默认样式 cell，并从当前终端色表派生不同的成功、信息、警告和错误色；存在规范化的 Settings 覆盖时使用该颜色。URL/路径保持终端原有前景色，只在按住 Cmd/Ctrl 时显示临时下划线。
唯一前景链路依次解析 ANSI/索引/真彩色、粗体亮色与反色，选择可选语义前景，最后只应用一次
0.60-1.20 的 HSL lightness 系数。1.00 会逐值保留所有非 dim 的解析前景；`dim` 乘入同一个最终系数；
背景、选区和光标绕过该调整。全部 Slint 设置属性应用后，只调度一次合并的外观刷新。
主题刷新不会 resize PTY、发送 worker 命令或改变 SSH/本地 shell 生命周期。
默认的紧凑终端渲染会分别发布合并后的非默认背景 span 和装饰 span，直接绘制 Text，不再给每个 run
增加透明包装 Rectangle；Settings 开关仍保留旧 item 树供 A/B。独立的行缓存开关只把静态行背景、文字和
装饰放入 `cache-rendering-hint` layer；选区使用固定的逐行 overlay，每个选中列绘制一个固定逻辑单元格 fill；
选区变化只重建这个有界 overlay model，不从混合 Unicode 文字 advance 推导范围；光标闪烁、目标反馈和 IME/preedit 都在缓存层外。
紧凑与非紧凑文字内容也固定保留两套子树，设置切换时只改变可见性，避免重建整行 item tree。
Skia/FemtoVG 可保留行图像，software renderer 没有等价 layer cache；因此该选项默认关闭，需同时测量
CPU 和图形内存后再决定是否启用。
官方 Skia 1.19.1 renderer 在 `free_graphics_resources` 中与 image、path、text 缓存一起清除
被销毁组件的 `layer_cache`。这覆盖窗口仍打开、终端行 repeater 已销毁的场景。
终端网格现在只使用一个有界的 Slint repeater，直接遍历 `TerminalRenderLine`。
Rust 保留外层行 model 以及嵌套的 run/background/decoration model。`TerminalSnapshot` 携带实际变化的可见行号，
因此普通输出只渲染并通知这些行；首帧、视口几何变化、full damage 和渲染 key 变化才回退到有界的整行更新。
不再存在应用层 tile/partition model 或第二层行 repeater。`Software block rows` 只是 backend 的有界提示值
（每块 1-16 行终端行，默认 4），不会改变 Slint 行 model，也不会改变 sidebar/tab 布局，因此 UI 几何和交互覆盖层
仍共用一套行坐标；行 model 更新也不等于 framebuffer partial present。`TerminalModel` 的上游 `TermDamage` 负责
产生变化行列表，Slint renderer 仍会访问保留的 item tree 并维护自身 dirty region。

Slint 1.19.1 的 winit software backend 逐个转发物理脏矩形。`vendor/i-slint-backend-winit/`
保留与本地 softbuffer 的呈现适配和窗口补丁。macOS `softbuffer` CoreGraphics backend 持有
一个持久 CPU framebuffer，并把 presentation surface 划分为安全的 Core Animation layer。`TerminalPane` 以逻辑坐标
发布终端 pane 几何，backend 边界再转换为物理像素；pane 区域内的 layer 覆盖整个 pane 宽度，垂直边界落在设置的
终端行高倍数上。pane 只上报从顶边开始的完整顶部对齐终端行，底部小数余量留给 fallback；sidebar、tab 和未上报区域使用固定 256×128 物理像素的 fallback grid。`present_with_damage` 将
Slint 的物理矩形映射到相交 layer；每个被选中的 layer 只为自身的行创建新的、独立拥有的 `CGImage`，未变化的 layer
则继续保留旧的不可变图像。因此 Core Animation 在 transaction commit 后仍可安全读取图像，无需为一次很小的终端更新
clone 或色彩转换整个 framebuffer。首帧、resize、Retina scale、surface invalidate 和窗口恢复都会重置 buffer age
并提交全部 layer。backend 会在 render/present 前检查容器 scale；scale 变化时重建几何并进行同样的完整提交。winit
bridge 在窗口 occluded 时使 surface 失效，即使新 buffer 没有 dirty rectangle 也会提交首帧。该路径只使用 CPU，不增加
应用 FPS 上限；大面积 damage 仍可能刷新全部 layer。Slint API、终端所有权和 SSH 边界不变。GPU/Metal 仍只把 Skia
绘制裁剪到脏区域，但 drawable 仍按普通完整 drawable 提交，应单独采样评估。

Windows 窗口重新获得键盘焦点时也会使 winit renderer 失效并请求重绘，因为被其它窗口遮挡的 Win32
窗口可能丢失可见像素却没有收到 occluded 事件。Win32 softbuffer surface 在失效时重置 buffer age，
使 software renderer 先整窗重绘并呈现，再恢复局部脏区更新；其它 renderer 保持原有重绘行为。

`vendor/i-slint-backend-winit/` 中的无边框窗口边缘缩放路径在窗口未装饰且可缩放时，由 `CursorMoved`
缓存一个 `ResizeDirection`；左键按下若命中已缓存方向，则直接调用 `drag_resize_window` 并吞掉该次按下，
不再分发进场景。锁定的 winit 0.30.13 Windows backend 在投递 `WM_NCLBUTTONDOWN` 时设置 `dragging`
标志，标志未清除前后续拖动请求直接早退，且只有 `WM_EXITSIZEMOVE` 会复位它；上游 issue 4821 记录了错过
退出通知会使进程内窗口拖动永久失效。本地 backend 补丁在 Windows 最大化与全屏时禁止边缘缩放，
同时在 cursor-move 与 press 两侧复检；press 使用当前原生窗口状态，不盲信旧方向。阻断时清除缓存方向并
恢复默认光标，继续分发普通 Slint 按下事件，而不是进入原生 resize。Windows 普通窗口与非 Windows 行为不变。
桌面包的 `crates/axssh-desktop/tests/window_resize.rs` 刻意将 backend 私有缩放源码作为补丁测试接缝，通过应用锁定依赖编译，
不新增应用公共 API；现有各原生 CI 的 test 步骤自动
运行回归，不依赖 backend 独立的 GUI 测试入口。守卫只预防这一已知触发路径，不能治愈标志已卡死的进程
（需重启一次）；Windows 原生移动/缩放行为仍待实机验证。上游来源记录在 `docs/project-implementation-tracker/research.md`。

winit 后端将原生 Wayland 窗口上的 `CursorLeft` 视为指针取消。拖动标题栏时，compositor
接管指针焦点，左键释放可能由 compositor 消费。适配器清除按下状态并向 Slint 分发离开事件，
使下一次点击重新按位置命中控件。后端通过原生窗口句柄识别 Wayland，XWayland 保持 X11 的指针处理。

补丁后的 `softbuffer::Surface::damage_support()` 暴露原生呈现契约，但不改变
`present_with_damage` 调用方式。Windows、支持 `wl_surface.damage_buffer` 的 Wayland
surface（协议版本 4+）、X11 XShm 与 Core Graphics tile 会报告直接矩形或 tile 处理；Web
报告 bounding rectangle 上传，KMS 报告由驱动决定，X11 Wire、旧版 Wayland、Orbital 与 Android
报告整帧或锁定时机回退。winit software bridge 在 backend 无法消费局部 damage 时不再构造
无意义的 damage 列表。这样应用层 damage model 可以复用，同时明确平台收益边界；macOS
`SoftwarePresentationMode` 仍然只属于 macOS。

macOS 的 `SoftwarePresentationMode::DamageBackingStore` 设置只把 Software presentation 边界切换到默认的
低 CPU `CALayerDelegate` 路径，`LayerImages` 保留为显式兼容性回退。存在
`AXSSH_EXPERIMENT_CA_BACKING_STORE` 时，真值为当前进程选择脏区 backing store，其它值选择图层图像路径；
保存值和覆盖值都在 surface 创建前读取。默认路径不改变现有
pane/fallback layer 的几何、顺序和边界。每个 layer 持有同步的 CPU
backing store；present 只复制物理 damage 与该 layer 的交集，并按 layer point 调用
`setNeedsDisplayInRect`。macOS 下会先把 tile-local、左上原点的 framebuffer 矩形转换为独立 layer 的左下原点
坐标；delegate 读取 Core Graphics clip 后执行严格逆变换，再为该裁剪矩形创建独立拥有的图像并绘入 layer
context。delegate 与 layer 一同保留，并在重建或析构前清除。`setContents(CGImage)` 路径仍作为直接 A/B
基线和视觉回退。backing-store 路径不承诺零拷贝合成：Core Animation 仍可能复制或色彩转换 backing store，
因此 Retina/resize、残影、撕裂、CPU 和 sample 仍属于发布验收项。
pane 几何 bridge 只在 macOS Software renderer 下启用。它保存的是按窗口 key 索引的有界逻辑几何提示，
不保存 terminal、session 或 SSH 状态。pane 移动以及 notice/grid-clip 变化会重新发布相关几何；原生
scale-factor 事件会用新物理 scale 重新发布窗口的全部区域。detached 窗口关闭、返回或创建失败时主动注销
布局。应用在调用 Slint 或 softbuffer 前释放自身锁；CoreGraphics surface 每个 buffer/present 周期只读取一次
layout generation，仅在 generation 或 layer scale 要求重建时 clone region snapshot。其它 renderer 不运行
presentation-layout revision、timer 或 callback 链路。
运行时终端几何与用户选项仍进入版本化 `AppSettings`；Theme global 只作为视觉解析器，不拥有持久化状态。

## 分阶段范围

当前应用可校验并持久化 SSH、Telnet 与 Serial profile，读取用户的 OpenSSH
`~/.ssh/known_hosts` 作为有界共享信任来源，并确认逐 profile 的 SSH 主机指纹，
使用临时密码、本机私钥或有界运行时 SSH agent 完成 SSH 认证，为已认证 SSH Tab 提供有界远端 SFTP、本地元数据目录浏览和下载到所选 Local files 目录的 regular file，并持有多个逐 Tab 隔离的 transport 或本地 shell
终端，相同目标也可重复打开。新建会话编辑器和单例 Settings 工作台都属于可见工作区 Tab；只有短期信任和
secret 提示保留为覆盖层。
以下内容仍作为独立步骤：

- 超出共享解析器的 known_hosts 管理（应用内撤销/替换 UI 与系统级策略编辑）；
- 更完整的 SFTP 冲突解决与跨进程编辑恢复；
- 跨进程重连任务持久化和工作区恢复；
- 更完整的全屏终端兼容和鼠标上报。

## 终端媒体所有权

`crates/axssh-app/src/app/platform_support.rs` 在 UI 线程串行使用常驻 arboard 剪贴板 owner，保留 Linux 剪贴板内容并在事件循环退出后释放，错误可见。OSC 52 撤销同时清除模型/应用待确认项，Base64 格式化前检查读取大小；完整协议响应借已有有界 raw-data paste 队列原子排队，不添加 paste 标记。排队的写操作重新核对原连接代次和权限代次，关闭后再开启也不复用旧授权。

`crates/axssh-media/src/media.rs` 拥有有界 PNG 编码与私有临时文件。`crates/axssh-app/src/app/terminal_media.rs` 拥有剪贴板附件意图、会话/代次 token、音频设置持久化和小型 `MediaSnapshot`。旧转写/配置保留内部兼容，终端和设置页不提供手动录音/转写入口，语音识别由 CLI 处理。后台完成 PNG、文件读写/删除和持久化；Slint 不接收设备或 stream handle。音频设置保持 serde 默认兼容，并保留旧存储的转写字段。

`crates/axssh-media/src/audio.rs` 持有 CPAL 输入生命周期。自有录音请求必须先于权限和设备访问；共享 semaphore 租约由实际采集 worker 持有至 stream 关闭，异步取消也不提前释放。固定原生 block 与有界回调队列使回调无堆分配、等待、日志或文件操作；后台 rubato FFT 抗混叠重采样和声道转换生成约 20 ms s16le 包，PCM 队列为 8 包。溢出终止采集，不积累无限音频。正常停止排空尾部输入/重采样帧，移除滤波延迟，仅补齐最后一包；优先匹配硬件格式。macOS AVFoundation 通过 oneshot 返回授权，unsafe 仅涉及系统常量与 block 生命周期。固定 CPAL 0.17.3 保持已有 macOS 部署下限。

`crates/axssh-media/src/audio/transcription.rs` 保留旧有界本机转写 API 和取消回归，与自动录音独立，终端无调用入口。自动桥接不调用识别器，也不匹配 CLI 名称、命令、版本或终端输出；本地 Shell 程序直接使用操作系统原生录音。

`crates/axssh-transport/src/ssh/worker/media.rs` 打开独立的已认证 SFTP/exec 通道，不向 PTY 写 PNG/PCM。附件使用 UUID 目录、独占创建和私有权限，每块确认后才返回路径；worker 在 transport 关闭前清理所拥有目录。

`crates/axssh-transport/src/ssh/worker/media/automatic.rs` 拥有标准录音桥接。Terminal worker 在主机密钥校验和认证完成后、打开 shell 前准备 Linux PulseAudio/pipewire-pulse 私有 FIFO 音源；准备限时五秒并响应断开，不可用时仍可使用普通 SSH。`SshTerminalSettings` 只传 owned X11/音频配置；shell 请求 `PULSE_SOURCE`，helper 同时选为用户默认输入，兼容拒绝环境变量请求的服务器，因此也影响其他默认输入客户端。helper 订阅标准 source-output 事件，并查询所属 source 与 `Corked: no`；音源设备处于运行状态本身不触发采集。只有自有音源的非暂停录音流启动 CPAL；空闲、暂停或关闭时停止，并丢弃已排队 PCM。准备失败不显示空闲提示；录音请求后失败发送有界 MicrophoneUnavailable 事件，应用校验原连接代次后更新状态，SSH 保持可用。[PulseAudio 录音语义](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/def.h)、[pactl 接口](https://github.com/pulseaudio/pulseaudio/blob/master/src/utils/pactl.c)

固定 POSIX helper 只插入已校验的数值格式与随机音源名称；控制解析有界，附件任务另有限额，本机麦克风同时只允许一个桥接 owner。EOF/TERM 回收自有子进程、模块及 FIFO，仅在默认输入仍属自有时恢复旧值。辅助任务显式取消、限时 join 后再回收 transport；worker 总 shutdown 上限 20 秒，应用退出预算为 25 秒。连接丢失后不能保证远端清理。没有引入第二套 SSH、音频监听端口、远端安装器、凭据持久化或参考项目耦合。

Linux 原生 CI/release 增加 libasound2-dev；Windows 桌面麦克风权限及 macOS 打包 app TCC 由平台处理。远端自动转发当前支持 Linux PulseAudio/pipewire-pulse 客户端，包括路由至 Pulse 的 ALSA 默认输入；直读硬件与其他远端系统需对应系统音频支持。FIFO/模块、权限和真实设备选择仍须验收。
