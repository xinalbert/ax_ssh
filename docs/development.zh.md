[English](development.md) · [文档导航](README.zh.md)

# 开发说明

## 环境要求

- Rust `1.95.0` 或更高版本
- Cargo
- Slint winit 后端支持的桌面环境
- 实机 Serial 测试所需的目标平台驱动和设备权限
- Linux 构建需要 CPAL 使用的 ALSA 开发头文件和 pkg-config

Debian/Ubuntu 可执行
`sudo apt-get install pkg-config libfontconfig1-dev libxkbcommon-dev libasound2-dev`
安装桌面和音频构建依赖。Skia 源码构建还需要 C++20 编译器及匹配的 libclang 供
bindgen 使用。Ubuntu 22.04 需要添加 [LLVM 21 软件源](https://apt.llvm.org/)，
安装 `clang-21 libclang-21-dev g++-12`。CI 和 Release 使用的签名软件源配置见
[共用 Linux setup action](../.github/actions/setup-linux-build/action.yml)。本机构建前选择：

```bash
export CC=/usr/bin/clang-21 CXX=/usr/bin/clang++-21
export CLANGCC="$CC" CLANGCXX="$CXX"
export CLANG_PATH="$CC"
export LIBCLANG_PATH=/usr/lib/llvm-21/lib
```

Cargo 回退到 Skia 源码编译时，Ubuntu 22.04 的默认 Clang 可能在 C++20 PDF 代码处失败。
运行时选择 software renderer 仍会编译已启用的 Skia 依赖。

macOS 麦克风测试应运行含麦克风用途声明的打包 `.app`；
设备权限和真实音频行为需在目标平台验收。

七个 workspace package 均位于 `crates/` 下。Cargo 默认选择 `crates/axssh-desktop/`
中的桌面包 `ax_ssh`，从根目录执行 `cargo run --locked` 即可启动应用。
用 `--workspace` 检查和测试全部成员，也可以用 `-p axssh-app` 选择 Slint 应用层，
或用 `-p axssh-terminal` 选择终端 crate。
各 crate 之间的依赖见[架构说明](architecture.zh.md#边界)。
`third_package/axshell` 仅供参考，排除在工作区和构建输入之外。

## 依赖基线

锁文件使用 Tokio 1.54.2、arboard 3.7.0、serde_json 1.0.157、uuid 1.29.3、
notify 9.0.0、russh 0.66.2、russh-sftp 4.0.0、rubato 5.1.1、rand 0.10.5 和
base64 0.23.1。notify 9.0.0 要求 Rust 1.91。Slint 及其 winit 补丁使用 1.19.1，
Rust 最低版本为 1.95。CPAL 保持 0.17.3，以支持 macOS 11。

音频 worker 使用 rubato 的 `Fft`、`FixedSync::Both` 和借用的平面缓冲适配器，
保留预分配处理缓冲、起始延迟移除、尾部排空和最终包补零。测试对照上游整段转换结果检查
分块流式输出，并验证抗混叠、采样率、声道顺序、背压和取消；真实麦克风与剪贴板行为仍需
目标平台原生验收。

## 常用命令

本地构建和性能测试使用[仓库约束](../AGENTS.md#local-temporary-files-and-build-outputs)指定的外接盘路径。
如果 `/Volumes/albert_xin/dev-data/` 不存在，临时工作回退到仓库根目录下由 Git 忽略的
`temp/`。外接盘未挂载时，暂停大型构建和依赖安装。

```bash
cargo run --locked
cargo fmt --all -- --check
cargo check --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
git diff --check
```

离线命令要求本机 Cargo 缓存中已有 `Cargo.lock` 锁定的依赖；需要从 registry 填充
缓存时移除 `--offline`。

仓库整理还执行以下只读检查：

```bash
python3 scripts/check_repository.py
python3 scripts/generate_system_icons.py --check
python3 -m unittest scripts/test_repository.py scripts/test_translations.py scripts/test_release_version.py scripts/test_generate_release_highlights.py -v
```

`check_repository.py` 检查 Markdown 本地目标与中英配对、现代 Rust 模块文件名、唯一 Slint
类型和构建入口。它也检查带限定路径的 egui 引用是否位于 egui 源码中，并检查其中对 Slint 或旧桥接层的限定路径引用。
Markdown 检查跳过 vendor 和参考文档、代码示例、外部 URL 和标题锚点，并拒绝链接到参考 checkout。
CI 在每个构建目标执行该检查及生成图标检查。Rust 语义和依赖由 Cargo 与 Clippy 验证。

较大的测试集放在原 owner 的私有 `tests.rs` 子模块，由一条 `#[cfg(test)] mod tests;` 声明。
保留平台 cfg 和测试辅助函数的私有边界，不为移动测试扩大运行时 API。环境资料采用当前快照
和追加历史；旧实施记录缺失事件具体时分时，保留原始日期，区分有依据的 Git 入库时间与未知
事件时刻，不补造小时/分钟。

CI 的 coverage job 在 Ubuntu 上运行插桩测试，并使用 `cargo-llvm-cov` 生成
`lcov.info`；配置了 `CODECOV_TOKEN` secret 时才上传到 Codecov。在仓库 Settings > Secrets and
variables > Actions 中添加名为 `CODECOV_TOKEN` 的 Codecov repository token。fork 发起的 PR
拿不到该 secret，因此会跳过上传，但仍会生成覆盖率报告。该 job 与跨平台构建矩阵分开，每次 CI
只上传一份覆盖率报告。

CI 和 Release 直接运行 `cargo-audit` 0.22.2，固定安装器版本，仅授予仓库只读权限。
审计以 job 退出码判定结果，不再创建或更新额外的 GitHub Check。本机使用相同工具版本复现：

```bash
cargo audit --file Cargo.lock
```

锁文件使用已修复 `RUSTSEC-2023-0071` 的 RSA 0.10.0。CI 和 Release 对所有公告执行无豁免审计。
漏洞会使 job 失败并阻止发布构建。依赖停止维护的警告仍会输出，级别为非阻断。更新安全公告
数据库和 registry 需要联网。

## 界面翻译

英文为源语言；`translations/` 下所有已登记 PO 目录均由 Slint 编译进可执行文件。
直接修改 PO 文件并生成静态设置搜索表：

```bash
python3 scripts/build_translations.py
python3 scripts/check_translations.py
python3 scripts/build_translations.py --check
python3 -m unittest scripts/test_translations.py -v
```

维护工具需要 Python 3.10+ 和 `rustfmt`，不需要 Python 第三方包。CI 与发布预检执行只读校验。
新增语言和 context、占位符、本名、稳定 locale 的规则见[翻译维护说明](../translations/README.zh.md)。
各目录的 `language.json` 驱动构建期注册表与 Settings 选项，无需逐语言修改 Rust/Slint。

## egui 工作区预览

在 macOS 桌面登录会话的终端里运行下面的脚本。它构建 `ax_ssh_egui`，在 `target/AxSSH egui Preview.app` 生成使用独立 bundle ID 的预览包，然后通过 Launch Services 打开一个新实例。加上 `--build-only` 可以只生成预览包，也可以从 Finder 打开。

```bash
sh scripts/run-egui-macos.sh
```

Windows 和 Linux 从仓库根目录用 Cargo 启动。macOS 上需要查看控制台日志时也可用这条命令。

```bash
cargo run --locked --no-default-features --features egui-preview --bin ax_ssh_egui
```

默认 `cargo run` 和当前发布打包仍通过 `slint-ui` 使用现有 Slint 可执行程序。修改界面或共享代码时，按 [项目约束](../AGENTS.md#frontend-development-on-the-egui-branch) 单独核对 egui 依赖图并运行 Clippy。

预览可以启动真实的本地终端，也可以点击侧栏中的已保存 SSH 会话连接。已接入标签、窗口缩放、回滚、拖选、复制粘贴和 IME 输入。关闭 SSH 标签即可断开连接。字体使用自带 JetBrains Mono，并用 Maple Mono 和 Nerd Font 补字。已保存服务器旁的 SFTP 按钮打开远端和本地两栏，支持目录导航、远端分页、多选和文件或目录树的批量上传下载。传输区提供批次进度、暂停、继续、取消及重名处理。两栏之间可拖放上传下载。从系统文件管理器拖入后可确认目标并上传。拖出到系统文件管理器、文件编辑和传输恢复仍使用 Slint。macOS 系统菜单和 Windows、Linux 窗口内菜单提供当前可用的会话和工作区命令。预览已支持终端分屏、独立窗口和工作区检查点。Telnet 和 Serial 留待后续迁移。焦点、输入法和字符格效果应在原生窗口中与 Slint 对照验收。

## Renderer 选择

AxSSH 同时启用 Slint 的 Skia 和 software renderer。**Settings > Appearance >
Renderer** 会为下一次启动保存 Automatic、GPU 或 Software。Automatic 在 macOS 使用
`winit-skia`，底层走 Metal，并保留 Slint 的 softbuffer 回退；Windows 和 Linux 使用
`winit-software`，保持现有平台行为。GPU 在受支持桌面平台选择 `winit-skia`，Software 选择
`winit-software`。设置会在首个 `AppWindow` 创建前读取，因此仅在重启后生效。

macOS 的 **Settings > Appearance > Software presentation** 另行保存 Software renderer 的
`layer-images` 或 `damage-backing-store`。默认使用 CPU 消耗较低的 `CALayerDelegate` 脏区 backing
store；独立拥有的图层 `CGImage` 路径保留为兼容性回退。两项选择都只对重启后创建的 surface 生效。

`SLINT_BACKEND` 的优先级高于已保存偏好，可显式选择 renderer；例如在 macOS 采集对照 sample 时
强制走 software：

```bash
SLINT_BACKEND=winit-software cargo run --locked
```

未设置 `SLINT_BACKEND` 覆盖时，若配置的 Skia 在 Slint 绑定平台前选择失败，AxSSH 会只重试一次
`winit-software`。应用也会记录在创建窗口、显示窗口或运行 UI 时向上返回的 renderer fault。macOS
Automatic 模式若出现 GPU/Skia/Metal fault，下一次 Automatic 启动会使用 software renderer；一次干净的
Skia 运行会清除该标记，而明确的 GPU 或 `SLINT_BACKEND` 选择仍具有最高优先级。Metal surface 已激活后，
Skia 直接写到 stderr 的 shader 诊断不能被此机制截获，因为此时 Slint 的进程级 renderer 无法安全替换。

**Help > Copy Diagnostic Info** 会包含请求和实际选中的 renderer、选择来源/回退原因、Skia 激活时的
Metal device 名称、实时窗口数，以及有界的应用侧 renderer/shader fault 计数。
`renderer-shader-error-capture: application-errors-only` 表示该计数不包含 Skia 直接输出的原始 shader
source；报告此类故障时，请同时提供对应的 `ax_ssh::diagnostics` 日志行和 stderr 输出。

存在 `AXSSH_EXPERIMENT_CA_BACKING_STORE` 时，它会覆盖已保存的 Software presentation：`1`、
`true`、`yes` 和 `on` 选择脏区 backing store，其它值为当前进程选择图层图像回退路径。

仓库在 `vendor/` 下维护 Slint 1.19.1 winit backend 和 `softbuffer` 0.4.8 的本地补丁。
winit 沿用官方的逐矩形脏区呈现，并补充 surface 失效、整帧回退和原生输入处理。Skia 使用官方发布包。
macOS softbuffer 补丁保留一个持久 CPU framebuffer，并通过固定的
256x128 物理像素 CoreAnimation tile 提交。只有与 damage 相交的 tile 才创建新的、独立拥有的 `CGImage`；
首帧、resize、Retina scale、occlusion 和恢复会刷新全部 tile。补丁位于 Slint 应用 API 之下，因此终端 model
和 UI 契约不依赖 backend 专用类型。升级 Slint 或 softbuffer 时必须重新核对并重新采样，且继续保留这些补丁的
上游许可证和源码。

`softbuffer::Surface::damage_support()` 是这条链路的跨平台能力探针。`Rectangles` 覆盖 Win32、X11
XShm、Wayland 协议 4+ 和 Core Graphics tile；Web 使用 `BoundingRect`，KMS 为
`DriverDependent`。无 XShm 的 X11、Wayland 协议 3 及更早版本、Orbital 与 Android 都明确标记为整帧或
锁定时机回退。winit bridge 会据此在回退路径直接调用 `present()`。该 API 只描述呈现行为；持久化的
Software presentation 选择器和 pane layout hint 仍只属于 macOS。

环境变量和已保存偏好会在首次创建 `AppWindow` 前生效，因此 renderer 初始化失败会在启动阶段直接报告，
并可使用上述有界 software 回退。

开发 profile 禁用 rustc 增量代码生成。AxSSH 较大的 Slint 生成应用单元在 macOS 反复构建后，
可能累积互不兼容的 code-generation 对象，并在最终 arm64 链接时报告内部
`_anon...llvm...` 符号缺失。依赖产物仍会缓存，release profile 继续使用既有 ThinLTO 设置。
旧工作区若已有受影响产物，只清理本 package 的开发输出：
`cargo clean --profile dev --package ax_ssh`。

终端从 `vendor/` 构建本地修补的 VTE 0.15.0（`d1734759ab`）和 alacritty_terminal 0.26.1-dev（`3eb15387ad`）。
源码附带各自的上游 Git 提交、源码归档校验值、许可证和补丁记录。
升级 VTE 或 Alacritty 时，运行 `cargo test -p axssh-terminal --locked --offline`，
并核对 `crates/axssh-terminal/src/terminal/protocol.rs` 转发的回调。

## 修改规则

- Slint 生成类型集中在 `crates/axssh-app/src/app.rs`；领域模块和传输模块不得依赖 UI。
- 不把密码写入 JSON；`crates/axssh-config/src/credentials.rs` 只能按 profile 通过平台系统凭据库读写一份
  密码，并且只向 SSH worker 返回临时 secret。
- 私钥 profile 只能持久化文件路径；私钥内容和 passphrase 必须在 UI 线程外加载，
  且不得记录或持久化。
- SSH agent profile 只能持久化认证方式。运行时 agent client 必须由 worker 独占，只能在精确
  主机密钥校验后打开，保留 5 个 identity/30 秒上限并在认证后释放；socket 路径、identity 注释
  和密钥数据均不得持久化或记录。agent forwarding 与密钥管理不属于该边界。
- 不为了方便而接受未知 SSH 主机密钥；测试应注入确定性的 trust policy。
- 进程持有的日志 guard 必须存活到应用退出，以刷新有界非阻塞队列；不得记录凭据
  或终端内容。
- UI 边界上的 payload 必须是有上限的自有数据；不得把 russh channel 或 Tokio
  receiver 暴露给 Slint。
- 运行实例必须使用终端 Tab UUID，而不是已保存的 profile UUID；已保存连接的输入、
  resize、输出、重试、关闭和迟到事件都按 `tab_id + profile_id + attempt_id` 路由。
- detached 原生窗口只是视图 owner，不是 transport owner。SSH Terminal/SFTP companion
  必须使用只含受限 UUID 的 `WorkspaceTransfer` 移动；snapshot 由 `WindowRouter` 按窗口路由，
  russh handle、receiver、终端缓冲区和秘密仍留在 `AppState`/worker。返回或关闭 detached 窗口
  只能移除路由，不得重连或关闭已转移的 worker。其客户区只能渲染活动 Terminal/SFTP 内容；
  detached 原生标题显示连接名，macOS 同一行标题栏的纯图标返回按钮通过 Tooltip/无障碍描述说明
  用途，并调用既有路由 handler。主窗口
  Tab 内联动作必须把 Tab UUID 直接传入该 handler，不得依赖多个 callback 的调用顺序。
- 终端输入、输出批次、事件队列和 scrollback 都必须有上限。剪贴板粘贴必须作为一个有类型的
  `KeyboardEvent` 事务，编码后上限为 4 MiB；CRLF/LF 规范化为 CR、移除 ESC，DEC 2004 时把完整
  payload 包在 bracketed-paste wrapper 中，各 transport 再按有界 16 KiB 分块写出。
- SFTP 必须使用已认证 SSH worker 的子 subsystem channel；不得把 russh handle 或
  `RawSftpSession` 暴露给应用状态或 Slint。SFTP-only Tab 不得申请 PTY 或交互 shell，但
  必须保留与终端 Tab 相同的主机密钥和凭据门禁。增加文件操作时必须保留入站 packet、路径/名称、
  分页、请求和 shutdown 上限。后台通道预算由 `crates/axssh-transport/src/ssh/sftp_stream.rs` 共享，保留 browser 和文件消费者容量，
  通道/文件重试必须有界且可取消。loopback 回归覆盖服务端会话限制、发现队列满、单文件通道丢失、退避取消和存活 attempt 隔离。
  channel 转为 stream 前必须等待 subsystem 确认；`request_subsystem` 入队成功不代表服务端接受。
  启动超时/取消必须关闭待确认通道。发现任务的临时初始化故障最多重试两次（退避 1/2 秒），
  元数据检查开始后不得重放。回归覆盖明确拒绝、确认超时/取消及许可释放、新通道握手恢复、额度耗尽、
  退避取消和初始化后不重放。诊断只记录阶段/ID/耗时/次数，不输出服务端 stderr 或秘密；
  后续连接成功不能证明历史故障原因。
  下载/发现只在当前已认证 transport 内复用初始化会话，最多保留两个闲置项。只有全部成功且句柄已清理的会话才归还；
  失败、取消、失效时丢弃，断开时清空。通道压力下释放闲置项，准入已满时不得缓存归还会话。
  单文件选择跳过发现但仍实时校验元数据，发现/显式路径请求保留预期大小校验。回归覆盖单次 INIT 复用、
  文件大小/能力变化、失效、取消、清理失败、缓存上限、断开及准入/服务端额度压力。
  传输控制覆盖排队/初始化文件、上传、下载和目录根。传输栏保留勾选项按钮，并提供仅作用当前 SFTP Tab 的
  “全部任务”菜单。token 由 worker 持有，UI 通过单个批量命令提交并保留暂停前阶段；暂停的父项同时控制后续
  子项，全部取消同时使 application producer 失效。本地 loopback 控制测试使用固定主机密钥与合成文件，断言
  字节一致性、发布/清理、有界准入与 Tab 隔离。手工验收应覆盖排队、初始化及上传/下载活动期的单项、勾选和
  全页暂停/继续/取消，目录子项，暂停后新增文件，取消扫描中的批次后再新建批次。
  普通下载不设人为文件大小上限；私有缓存打开保留 512 MiB 上限。必须保持 64 KiB 请求
  chunk、有界 writer/event queue、逐操作与总超时、逐 Tab 并发上限、取消、经过校验的不替换本地
  发布和 owned join。成功下载保留在 Local files；只有用户显式打开本地文件时，才可经私有缓存调用
  平台 opener。
- SFTP 本地文件栏是只读 application bridge 快照。目录读取必须放在有界 blocking task 中，且只返回
  名称、路径、类型、大小和修改时间元数据；Slint 不得访问文件系统。结果回到 UI 前按 Tab 和请求 identity
  丢弃过期项，并保留条目、名称和路径上限。Rust DTO 保留可接受名称的完整文本，Slint 按列宽省略并提供
  可换行的悬浮全文提示；application state 按每页 250 条释放本地快照，默认按 Modified 降序。本地打开意图必须命中当前活动 Tab 快照，并在 blocking
  worker 上打开非 symlink regular file handle，将其平台 identity 和长度、修改时间、创建时间
  fingerprint 与列目录快照核对，再从该 handle 复制到有界私有缓存后调用 detached 平台 opener。该
  fingerprint 只能检测当前平台可观察到的变化，不能作为内容完整性保证；调度时不得重新打开已验证的
  源路径。
- SSH profile 的 `sftp_remote_path` 与 `sftp_local_path` 只是非敏感初始化输入，不得进入凭据、日志或运行中
  Tab 的 mutation；持久化前校验有界文本，远端值交给 worker-owned browser，本地值只用于初始化
  application snapshot。旧 profile 的空值必须继续使用 `~`/平台 home 默认值。
- 文件图标平台 API、主题检测、文件读取和图片解码都必须留在 `crates/axssh-app/src/app/file_icons.rs` 的 blocking
  工作中；Slint 只能接收进程内缓存里的有界自有 RGBA 图片。远端名称只作为扩展名/类型提示，绝不
  当成本机路径；每个平台 resolver 都必须保留内建 fallback 并确定性释放 native handle。
- Telnet 必须明确标记为明文；IAC 协商必须在进入终端前解析和过滤，拒绝不支持的选项，
  只有对端接受后才发送 NAWS。Telnet profile 不得新增凭据持久化。
- Serial 枚举必须只读取元数据并在 UI 线程外运行；自动发现期间绝不打开或探测设备，
  只有用户明确连接后才能解析已保存身份并创建设备 worker。Serial resize 只改变本地终端网格。
- 主屏 Detached 终端在模型 resize 后必须保留有界 display offset。新建 `TerminalPane` 必须先等待布局稳定再发
  首个 resize callback，避免瞬时最小网格重置已保留 Tab 的滚动位置。
- 当前终端模型改动进入 `alacritty_terminal` 集成和 AxSSH 自有 DTO/渲染测试；未使用的历史 vt100 副本已移除。
- `crates/axssh-terminal/src/terminal/input.rs` 不得依赖 Slint 键值；在 `crates/axssh-app/src/app.rs` 完成映射，并在不构造
  窗口的条件下测试普通/application-cursor 终端字节序列；平台可打印键后备转换归
  Slint bridge 所有。
- 所有平台都要把未分配的 Ctrl 组合留给获得焦点的 PTY，包括 `Ctrl+C` 和 tmux 前缀；
  终端剪贴板默认键在 macOS 使用 `Cmd`，其他平台使用 `Ctrl+Shift`。全局 UI 命令使用
  Slint 在终端输入前处理的原生菜单 accelerator；不要把工作流需要的终端控制组合分配给
  UI 命令。锁定的 Slint 1.19.1 会在
  Apple 平台交换 Command/Control 修饰键字段。处理 macOS 键盘事件时，快捷键匹配或
  终端编码前必须在 `crates/axssh-app/src/app.rs` 读取 AppKit 当前物理修饰键状态，避免 Slint 漏掉某一侧
  `flagsChanged` 时左右 Control 语义不一致。
- 持久化菜单快捷键只在 `crates/axssh-app/src/app/input.rs` 转换为 `slint::Keys`；Apple 上 `Cmd` 映射为
  Slint `Control`，物理 `Ctrl` 映射为 Slint `Meta`。菜单 diagnostics 只记录固定 action
  ID；`MenuItem.activated` 无法区分鼠标点击与 accelerator。
- 可见终端保持为渲染网格。隐藏的 Slint `TextInput` 只充当 IME 代理：跟随终端光标
  定位，把未修饰的预编辑按键留给输入法，并确保提交文本只发送一次。
- 本地 PTY 的 child、reader、writer、取消和 join 所有权保留在 `crates/axssh-transport/src/local_shell.rs`，
  不得把阻塞式 PTY 操作移到 UI 线程。
- macOS 必须关闭整窗背景拖动；只有零 Tab 空白条或最右侧专用留白的鼠标左键 down
  可以调用 UI 线程原生拖动 callback，Tab、Activity Bar、侧栏和终端不得成为拖动区域。
- 自带字体必须放在 `assets/fonts/`，并保留独立许可证和声明。JetBrains Mono 四个字重会编译进
  可执行文件，保证应用和 Terminal 默认字体始终可用；Maple Mono NF CN 是唯一汉字回退，必须作为
  运行时资源随包发布，Iosevka Term 和 Monaspace Neon 是可选主字体。发行包必须把字体目录保留在
  可执行文件旁或 `crates/axssh-app/src/app/font_bridge.rs` 解析的平台资源路径中。外部文件读取必须在 Tokio blocking task，
  所有字体字节只能通过 `FontRegistry` 在 Slint UI 线程注册；不得新增渲染器侧回退路径，构建或运行时不得从
  `third_package/axshell` 加载静态资源。
- `assets/ion/terminal_icon.svg` 是应用图标的唯一源文件。PNG、ICO 和 ICNS 必须作为一组从该
  SVG 重新生成。Slint 窗口使用 256px PNG；Windows 通过
  `packaging/windows/axssh.rc` 嵌入 ICO；macOS 通过
  `packaging/macos/Info.plist` 打包 ICNS；Linux 随 desktop entry 安装 hicolor PNG 图标集。
  不得替换或加载参考工程中的图标。
- 顶层菜单可访问的 About 页面必须保留 `AboutSlint`。AxSSH 选择 Slint 的
  `GPL-3.0-only` 许可选项，标准组件直接提供工具包署名。About 的支持操作复用现有
  AppWindow bridge：打开 issue tracker 或日志目录，或复制非敏感构建元数据；不得上传日志，
  不得暴露 profile、主机、路径或秘密字段。
- 修改面向用户的文档时同步维护中英文页面。

## 平台打包

使用以下命令生成 macOS application bundle：

```bash
packaging/macos/build-app.sh
```

本机、单架构发行包和通用包都在资源及可执行文件的架构切片准备完成后使用
`packaging/macos/sign-app.sh`。该入口以固定标识 `com.axssh.AxSSH` 执行并验证临时
（ad-hoc）签名，无需签名证书。原生身份回归命令为
`python3 -m unittest scripts/test_macos_signing.py -v`。

macOS 请求读取已保存凭据时，在系统钥匙串对话框中选择 **始终允许**，即可在重启同一
AxSSH 构建后保留对该条目的访问授权。设备/登录密码只输入系统框；**允许一次** 仅覆盖
当前请求。请继续使用同一个打包应用：临时签名识别具体代码，即使显示版本不变，重新编译或
升级也可能要求再次授权。钥匙串锁定和权限撤销仍按系统策略处理。AxSSH 不修改条目访问
控制，也不写入应用侧授权标记。

### 在 macOS 上交叉编译 Windows

Windows CI 和发布目标为 `x86_64-pc-windows-msvc` 与 `aarch64-pc-windows-msvc`，
两者都在原生 runner 上执行 check、严格 all-target Clippy、build 和 tests。
ARM64 使用 `windows-11-arm`；共用的 `setup-windows-arm64-build` action 初始化原生 ARM64
Visual Studio 开发环境，为 AWS-LC 选择 LLVM `clang-cl`，并为 Skia 设置 LLVM/libclang 与
Visual Studio VC 路径，兼容 VS 2026。
已安装的 ARM64 C++ 工具见[官方 runner 清单](https://github.com/actions/runner-images/blob/main/images/windows/Windows11-VS2026-Arm64-Readme.md)。
下面的交叉编译示例针对 x86_64；ARM64 发行验证由原生 CI job 执行。
依赖 `aws-lc-sys` 在构建 x86_64 Windows 汇编时还需要 NASM。MSVC 交叉链接还需要完整的
Homebrew LLVM 工具链：`llvm-lib` 由 LLVM 提供，`lld-link` 由独立的 `lld` formula
提供。在 macOS 上先安装这些工具、Rust target 和 `cargo-xwin`（只需执行一次）：

```bash
brew install nasm llvm lld
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin --locked
```

Homebrew 的 LLVM 和 LLD 是 keg-only，不会自动加入 PATH。构建前把它们的工具目录
放在 PATH 前面；下面的 `brew --prefix` 写法同时适用于 Apple Silicon 和 Intel macOS：

```bash
export PATH="$(brew --prefix llvm)/bin:$(brew --prefix lld)/bin:$PATH"
```

在仓库根目录构建 Windows release 二进制：

```bash
cargo xwin build --release --locked --target x86_64-pc-windows-msvc
```

第一次执行 `cargo xwin` 可能需要下载 Windows SDK/CRT 文件，因此需要网络连接。
如果出现 `NASM command not found`、`llvm-lib not found` 或 `lld-link not found`，先安装上面的
工具并导出 PATH，再重新执行同一条构建命令。生成的可执行文件位于：

```text
target/x86_64-pc-windows-msvc/release/ax_ssh.exe
```

将运行时字体资源和许可证声明一起打成便携 ZIP：

```bash
stage="AxSSH-windows-x86_64"
rm -rf "$stage" "$stage.zip"
mkdir -p "$stage/assets/fonts"
cp target/x86_64-pc-windows-msvc/release/ax_ssh.exe "$stage/AxSSH.exe"
cp -R assets/fonts/. "$stage/assets/fonts/"
cp LICENSE THIRD_PARTY_NOTICES.md "$stage/"
ditto -c -k --sequesterRsrc --keepParent "$stage" "$stage.zip"
```

把生成的 ZIP 复制到 Windows 主机后解压为目录。必须保持 `assets/fonts/` 位于
`AxSSH.exe` 旁边：Maple Mono NF CN 用于唯一、确定的汉字回退，Iosevka Term 和 Monaspace Neon 仍可选为
主字体。单独测试可执行文件时，内嵌的 JetBrains Mono 仍然可用，但 Terminal 中文回退仍需要 Maple 运行时文件。
交叉编译的二进制仍需在
Windows 上手工验收 ConPTY、原生窗口行为、凭据和真实 SSH 连接。

Windows 由 `crates/axssh-desktop/build.rs` 嵌入可执行文件资源。Linux 用
`cargo deb --package ax_ssh` 读取桌面包 manifest 的 `[package.metadata.deb]` 并安装 desktop entry、可执行文件、各级 hicolor 图标、运行时字体及其许可证、
`LICENSE` 和 `THIRD_PARTY_NOTICES.md`。发布 CI 在 release build 后使用固定版本 `cargo-deb` 3.7.0
和 `--no-build --no-strip --target <target>` 读取相同清单。资产源保留
`target/release/ax_ssh` 前缀，cargo-deb 会解析为目标构建目录；运行库依赖在原生 Linux runner
上自动发现。规则见[上游 asset 合约](https://github.com/kornelski/cargo-deb#packagemetadatadeb-options)。macOS bundle 把两份声明放在 `Contents/Resources`；Windows 发行包
必须把它们放在可执行文件旁或安装器文档中。替换图标后，平台 shell 可能需要刷新缓存才会显示新图标。
[RPM spec](../packaging/linux/axssh.spec) 将同一个 Linux release 可执行文件与桌面入口、hicolor 图标、
字体和许可证打包。在 Rocky Linux 下载对应架构的 RPM 后，运行
`sudo dnf install ./AxSSH-YYYY-MM-DD-linux-x86_64.rpm`，把示例文件名替换成实际下载的文件名。

## GitHub 发布

仓库使用按日期发布。当天首个公开 tag 使用 `YYYY-MM-DD`，当天后续发行使用正整数修订后缀，
例如 `YYYY-MM-DD-1`。首发映射到 Cargo/Debian 的 `YYYY.M.D` 和 macOS build 的
`YYYYMMDD`；修订示例映射到 Cargo `YYYY.M.D+1`、Debian `YYYY.M.D-1` 与 macOS build
`YYYYMMDD.1`，macOS short version 仍为 `YYYY.M.D`。在默认分支使用日期 tag 同步已提交的
发行元数据，再创建并推送 annotated tag：

```bash
python3 scripts/release_version.py sync --tag 2026-08-12
git add crates/axssh-desktop/Cargo.toml Cargo.lock packaging/macos/Info.plist
git commit -m "Release 2026-08-12"
git tag -a 2026-08-12 -m "AxSSH 2026-08-12"
git push
git push origin 2026-08-12
```

直接 push 有效的 annotated `YYYY-MM-DD[-N]` tag 会启动 Release workflow。它会先校验 tag
和已提交的版本元数据，再构建并生成：

- Windows x86_64 与 ARM64 ZIP（`windows-x86_64` 和 `windows-aarch64`），包含可执行文件、自带字体和许可证声明
- Linux x86_64 与 aarch64 TAR.GZ，以及对应的 `.deb` 和 `.rpm`。RPM Version 使用 `YYYY.M.D`，
  Release 从 `1` 开始，有同日 tag 后缀 `-N` 时使用 `N+1`
- macOS Apple Silicon（`macos-aarch64`）、Intel（`macos-x86_64`）和从两个原生
  二进制合并的通用 `.app` ZIP；三种 bundle 都包含相同的图标、运行时字体和许可证声明

CI 只在默认分支成功后写入共享 Cargo cache，失败、PR 和 tag job 不会写入；发布 job 只恢复
该 cache，不会写回。缓存键包含 target triple、Rust 版本和 `Cargo.lock` 指纹，所以锁文件变更
或架构不同都不会复用不兼容的缓存。
Linux job 在恢复缓存前选择 Clang 21，将编译器与 libclang 选择纳入缓存指纹；两个 Linux
架构、coverage、MSRV 以及 Release preflight/正式构建共用该配置。runner 保持
Ubuntu 22.04，沿用其 glibc 基线和系统 libstdc++，避免为构建工具兼容问题提高运行环境基线。
CI 会分别检查、lint 并链接 Windows x86_64/ARM64、Linux x86_64/aarch64 和 macOS arm64/x86_64。
每个 matrix job 都执行 `cargo check --workspace --target`、严格的
`cargo clippy --workspace --all-targets --target` 和 `cargo build --workspace --target`；只有 target 与 GitHub runner
原生匹配时才执行 `cargo test --workspace --target`。因此 Intel macOS job 会编译，但不会在 Apple Silicon
runner 上执行 x86_64 测试。
CI 和 Release 的这些 macOS job（包括通用 bundle 组装）固定使用 ARM64 `macos-15` runner。
GitHub 已于 2026 年 11 月 2 日退役 `macos-14`；继续使用该标签的 job 可能在构建或缓存步骤
运行前就因 runner 配置不受支持而取消。该错误与缓存空间上限是不同问题，见
[官方退役公告](https://github.blog/changelog/2026-10-01-github-actions-macos-14-runner-image-retirement/)。
发布仍会重新执行 `--release --locked` 编译，绝不把 CI 的 check 或 debug 产物作为发行物。

构建前会校验推送的 tag 确实是 annotated release tag，并确认 Cargo package、锁文件和 macOS bundle
元数据一致。不存在 Create 或 Retry workflow、tag CI dispatch 或轮询链路。失败时直接在 GitHub Actions
中重跑同一 tag 的 Release run，tag 不会被创建、覆盖或移动。本地
`packaging/macos/build-app.sh` 只使用已提交的版本，不会修改发布元数据。

创建 GitHub Release 前，workflow 会先从 GitHub 查询最近一个已发布、非草稿、非预发布的 AxSSH 日期 tag，
再显式传给 `scripts/generate_release_highlights.py`。这样，未成功创建 GitHub Release 的失败 tag 不会成为下一次
对比基线。辅助脚本随后生成带不可变 commit 链接和完整变更对比链接的分类 **Highlights** 前缀。它会排除实施跟踪类提交主题，并且每条
选中的提交只出现一次，每个分类最多保留最近 8 条。`softprops/action-gh-release` 通过 `body_path` 读取该文件，同时仍启用
`generate_release_notes: true`，因此 GitHub 会在该前缀下提供完整的自动变更列表。CI 通过
`scripts/test_generate_release_highlights.py` 覆盖该辅助脚本及其 Git tag range 行为。

## 运行日志

`crates/axssh-desktop/src/main.rs` 通过 `crates/axssh-desktop/src/logging.rs` 初始化唯一的全局 tracing subscriber。文件
writer 按 UTC 日期滚动，最多保留 15 个文件，并在进程持有的 guard 释放时刷新。
日志位于平台本地 AxSSH 应用数据目录的 `logs` 子目录。默认过滤规则为
`ax_ssh=info,axssh_app=info,axssh_config=info,axssh_media=info,axssh_terminal=info,axssh_transport=info,russh=warn`，可由 `RUST_LOG` 覆盖。
启动日志记录可执行文件、进程 ID、revision 和 debug/release 模式。
SSH worker span 将 Tab/worker ID、唯一 task ID 与 profile、进程关联；transport 日志区分服务器断开
（reason code 和有界消息）与 transport 错误，并记录 channel 请求/打开被拒绝、远端进程
非零退出和退出信号。SFTP 失败记录 transfer ID 和 recoverable 标志。
应用记录 worker 失败/断开、事件流意外结束、局部 channel/文件重试，以及自动重连的等待时间/次数。
存活 SSH 连接上的单个传输失败不得触发整连接退役；重连计划由 session 终态驱动。这些日志由默认过滤规则启用，不包含凭据或文件内容；技术错误可能包含
受影响路径或有界的服务端消息。
About 从进程边界接收已经创建的目录，并通过 bridge 打开；Slint 线程不执行文件系统操作。
同一目录包含私有的追加写入 `ax_ssh-crash.log`，由进程 panic hook 同步写入。它记录 panic
消息、源码位置、进程/线程/平台元数据、`SLINT_BACKEND` 和强制采集的 Rust backtrace。
若 macOS Objective-C 回调之后发生 abort，应先检查这个文件；它与有缓冲的每日运行日志分开。

单次运行中可用以下命令开启脱敏键盘/UI diagnostics 和 SSH latency 阶段：

```bash
RUST_LOG='ax_ssh=info,ax_ssh::diagnostics=debug,ax_ssh::latency=debug,ax_ssh::sftp_drag=debug,russh=warn' cargo run --locked
```

`terminal-input` 除 UI 到 worker 总耗时外，还记录 `state_lock_us` 和 `worker_request_us`。
多窗口 `workspace-refresh` 记录 `coalesced_refreshes`、`views_built_us`、`ui_queue_us`、
`ui_apply_us` 及可选的 output-to-UI 时间。这些字段均不包含按键文字、终端内容、主机、路径、
profile 标签或凭据。

若滚轮问题只发生在 Windows、macOS 正常，应在两端重新构建同一 revision，短时间开启
滚轮诊断。Windows 在 PowerShell 中启动编译后的程序：

```powershell
$env:RUST_LOG = 'ax_ssh=info,ax_ssh::terminal_scroll=debug,russh=warn'
.\ax_ssh.exe
```

macOS 在 shell 中启动编译后的程序：

```bash
RUST_LOG='ax_ssh=info,ax_ssh::terminal_scroll=debug,russh=warn' ./ax_ssh
```

通过 **About > Copy diagnostics** 记录两端构建 revision，通过 **About > Open log folder**
找到每日日志。保持远端主机、Codex 版本/启动命令及 tmux session/选项相同，分别在输出区与
输入区滚动几格，关闭 AxSSH 刷新日志。按窗口/终端 UUID 与时间比较 `ax_ssh::terminal_scroll`：

- `native-wheel`：Slint 分发前 Winit 的 `LineDelta`/`PixelDelta`、阶段、缩放与修饰键。
  像素余量累计意味着原生事件与终端回调不一定一一对应。
- `local-history`：本地滚动请求、窗口归属、视口/鼠标模式和滚动前后历史偏移。
- `wheel-route`：实时终端模式、有界步数，以及实际选择的 `mouse-report`、`alternate-scroll`
  或 `ignored-by-mode`。
- `wheel-enqueue`：编码后的滚轮输入是否进入 worker 队列；不代表远端程序已收到或处理。

若 Windows 为 `alternate-scroll`、macOS 为 `mouse-report`，先定位鼠标模式为何不同，
再决定是否修改滚轮转换；若两端均为 `mouse-report` 且入队成功，继续排查 transport、tmux 与
CLI 处理。只有原生事件而没有终端回调时，也可能是像素量尚小、鼠标命中其他控件或输入闸门。
记录不含终端文字、编码字节、剪贴板数据、主机、路径或凭据，默认 INFO 过滤时关闭。

Windows CI 原生运行 check、Clippy、build 和 tests；终端滚轮回归从
`MinimalSoftwareWindow` 的 `PointerScrolled` 开始。`app::behavior_tests::terminal_wheel`
继续经过生成的主/独立窗口 UI、生产 callback、编码器和真实 SSH worker，最后断言固定
测试 host key 的 loopback SSH 服务端实际收到的字节。覆盖 SGR/传统鼠标报告、方向与重复次数、
256 步上限、小增量累计、备用屏方向键、可选 Home 后缀、本地历史和 Shift 绕过。FIFO 输入
屏障证明本地操作没有发送滚轮字节，不以安静 socket 超时作为成功依据。夹具的模式输出也经过
真实 SSH 连接和生产终端 parser，再更新 UI 的鼠标模式。

全部接收字节和视口断言通过后，夹具才标记并发起 worker 主动关闭。仅在该标记之后观察到的
服务端 IO `ConnectionReset` 可作为收尾结果；Windows 在同一收尾阶段还接受
`ConnectionAborted`（Winsock 10053），其它平台仍拒绝该错误。提前 reset/abort、其他错误、
任务 panic 或关闭超时仍使测试失败。生产 SSH 生命周期保持不变。

各原生 runner 可单独运行接收端回归：

```bash
cargo test -p axssh-app --locked --offline wheel_bytes_reach_the_ssh_terminal
```

新测试进入既有 CI 矩阵，不需要真实凭据或远端服务。它仍不复现操作系统原生鼠标消息、ConPTY
输入转换或真实 Codex/tmux 会话；原生编译/测试、SSH 接收端覆盖和实际 GUI 复现应分别记录。

`sftp_drag` 记录本地/远程文件面板的内部拖动生命周期、本地到远程上传路由，以及 Finder
原生路径。原生阶段只记录固定事件阶段、外部 hover 数和固定目标结果（`remote`、
`inactive-tab`、`remote-unavailable` 或 `other-region`）；共享上传路由还会记录实时 SFTP
目标已确认或被拒绝。不会记录路径、主机数据、光标坐标、文件内容或凭据。

`terminal-geometry` 只在可见 pane 的几何签名变化时记录一次：包括终端 UUID、活动 Tab 类型、
detached/renderer 状态、scale factor、native 与 logical 窗口尺寸、pane 和 grid 的位置/尺寸、
右侧/底部余量、cell 尺寸、终端列行数，以及未被完整 cell 使用的余量。Rust bridge 会同时采样
Slint 的 physical window size 和 Winit inner size，因此两者不一致时可以在同一条记录中看出。
记录按 0.1 logical pixel 的变化合并，内存去重表最多保留 256 个 pane 条目。payload 不包含终端文字、
主机/路径、profile 标签或凭据。

diagnostics 只使用固定的 `event`、`key`、`route`、`action` 和 `outcome` 字段。F5、
ArrowUp 等特殊键使用稳定名称；所有可打印文字、IME、密码和粘贴值都只记录为 `Text`，
不记录内容或长度。路径、profile 标签、主机、剪贴板内容和凭据不会进入 diagnostics 字段。
debug 事件写入滚动文件，控制台 writer 仍限制为 INFO。

latency 事件只使用本地 `input_sequence`、固定 `stage` 和微秒耗时。`queue_us` 测量有界
worker queue；`call_us` 只表示 russh data 调用完成，不代表服务端已收到。
`first-output-after-input` 明确标记 `association=temporal-only`。UI 字段分别记录输出到调度、
event-loop queue、应用和客户端输出总耗时，不包含终端内容或字节长度。由于滚动 writer 为
非丢弃模式，性能基线应关闭该 debug target；开启后的日志用于定位阶段，不应作为唯一 benchmark。

## 验证边界

可重复的 LCOV 测量和控制器/worker 集成 fixture 见[行为覆盖率](coverage.zh.md)。
设备获取、权限请求和凭据条目提供私有注入点，生产代码保持原生适配；测试不访问真实系统凭据或设备。

自动检查覆盖 profile 校验、JSON round-trip、Slint 编译、保存并连接路由、认证存储选择映射、日志退出刷新，以及
loopback russh 测试服务器上的拒绝式主机密钥探测、受信密码/私钥认证、只有精确主机密钥匹配后
才执行外部签名的内存 agent protocol、PTY shell
输入输出、resize、worker 断开与 join；单元测试还覆盖 ANSI 解析、有界 scrollback、
终端控制/导航键编码、旧版外观到版本化设置的迁移、同 profile 多 Tab 隔离、本机密钥
发现、加密密钥 passphrase、本地 PTY 生命周期、`alacritty_terminal` 字符格渲染、application-cursor
方向键、bracketed-paste 规范化与上限、resize 后 Detached 视口保持、
Shift 可打印键后备转换、原始 C0 控制字节事件、Apple 修饰键还原、Telnet
协商/CRLF/NAWS、Serial USB 稳定身份匹配和直连 attempt 隔离。SFTP 测试覆盖远端
路径/名称校验、分片与超大 packet frame、逐 Tab 快照隔离、浏览事件恢复、regular file
元数据/路径检查、有界分块下载、截断、取消、私有缓存发布/权限/清理、transfer 状态、pending
subsystem 取消和 Tab shutdown join。文件图标测试覆盖有界规范化 key、cache identity、LRU
容量、预热上限和 fallback；本地打开测试覆盖快照归属与 symlink 替换拒绝。
真实平台凭据后端仍需人工验证，并可能触发系统授权提示。
窗口渲染、键盘/焦点、可见的分组/主机密钥/认证弹窗、全屏终端程序，以及真实 SSH/Telnet
服务器仍需 GUI/联机手工验收；其中还包括横向 Tab 滚动、多个真实连接并发、目标平台运行时
SSH agent 选择、解锁/确认、多 identity 与失败行为，以及目标平台
Serial 发现/权限/热插拔与设备输入输出、真实 SFTP 服务兼容性、SFTP 面板焦点/布局、macOS/
Windows/Linux 默认程序调度与文件图标外观/主题变化、协议 resize、切换后的终端焦点保持和原生
标题栏拖动命中区域。
SSH 输入延迟应在同一主机和网络上对比 AxSSH 与系统 `ssh`，优先观察 P50/P95；两者相近通常
说明网络/远端 PTY RTT，占比明显更大的 AxSSH 差值再用上述 latency 阶段定位。

移除入口、共同流程和验证限制见[2026-10-03 重复链路清理记录](duplicate-link-cleanup.zh.md)。
