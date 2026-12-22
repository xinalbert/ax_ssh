[English](usage.md) · [项目首页](../README.zh.md)

# 使用 AxSSH

## 启动应用

AxSSH 需要 Rust `1.92.0` 或更高版本，以及 Slint winit 后端支持的桌面环境。
在仓库根目录运行：

```bash
cargo run --locked
```

### 从 egui 预览连接

启动 [egui 工作区预览](development.zh.md#egui-工作区预览)，点击侧栏里已保存的 SSH 服务器即可连接。支持密码、私钥、SSH agent，以及系统凭据库或加密保险库里已保存的密码。连接首次见到的主机时，核对显示的指纹，再选择 **Trust once and connect**。确认只用于当前连接。主机密钥变更或撤销时，请在 Slint 前端处理。关闭标签即可断开连接。

点击标签栏右侧的 **+** 可查找已保存的连接或打开 **Local Shell**。搜索只有一个结果时，按 Enter 即可打开。拖动标签可排序，在标签栏上滚动可浏览被遮住的标签。悬停标签可查看完整标题和连接状态。标签宽度沿用工作区设置，终端标签标题可随 Shell 更新。

拖动标签栏空白处可移动窗口。点击本地终端、SSH 或 SFTP 标签上的重叠窗口按钮，或将标签拖离标签栏后松开，可将该标签移到独立窗口。会话保持连接，正在进行的传输会继续。拖动中按 Esc 可取消。点击独立窗口里的返回按钮或关闭窗口，标签会回到主窗口。分屏终端在窗口间移动时，会恢复上次聚焦的窗格。macOS 独立窗口的会话图标、当前窗格标题和会话控制按钮与原生窗口按钮共用一行。拖动图标与会话控制按钮之间的标题栏可移动窗口。

在终端标签中，点击 **+** 旁的两个分屏图标，或使用 **窗格 > 向右分屏 / 向下分屏**。快捷键为 `Alt+Shift+L` 和 `Alt+Shift+J`，macOS 上使用 Option。新窗格会打开独立的本地 Shell，或使用同一已保存配置建立独立的 SSH 会话并完成认证。点击窗格后可在该窗格内继续分屏。拖动分隔线调整比例，双击恢复等分。新增窗格右上角的 **×** 只关闭该窗格及其会话。标签移出和合回时会保留分屏布局及比例。

SSH 提示和 SFTP 拖入确认的主操作都在弹窗右下角，旁边是 **Cancel**。按 Esc 可取消。

macOS 使用系统菜单栏，Windows 和 Linux 使用窗口顶部菜单。**File** 可新建 SSH 服务器和分组。**Edit** 跟随当前输入框或终端焦点，终端里的 **Select All** 选中当前可见文本。**View** 可切换侧栏和全屏，按 `Cmd/Ctrl+Shift+L` 可聚焦连接搜索。**Pane** 可用 `Cmd/Ctrl+Shift+T` 新开本地 Shell，也可在同一已保存连接的 SSH 和 SFTP 标签间切换。**Window** 可切换、关闭标签或最小化窗口。发行版还提供配置导入和端口转发等 SSH 工具。

在主窗口的 **文件** 菜单选择 **打开工作区** 或 **打开最近的工作区**。文件通过校验后会替换当前标签和窗口。**保存工作区** 更新当前文件，首次保存会询问路径。**工作区另存为** 可指定一个 JSON 文件。预览版也能打开 Slint 发行版保存的工作区文件。

布局稳定后和正常退出时，预览版会自动保存到私有的 `egui/workspace.json`。下次启动会恢复标签顺序、活动标签、分屏布局及焦点、独立窗口和尺寸，以及 SFTP 目录。本地 Shell 会新开并显示保存的可见终端文本。SSH 和 SFTP 按正常流程验证主机密钥和认证。运行中的 Shell 进程、SFTP 传输队列和窗口坐标暂未纳入预览版快照。终端窗格与 SFTP 标签合计最多使用八个 worker。可在 **设置 > 工作区** 调整侧栏宽度、标签宽度和侧栏地址的遮蔽字符。

在 macOS 上，从左上角的应用菜单选择 **设置**（位于 **关于** 下方），或按 `Cmd+,`。在 Windows 和 Linux 上，选择 **文件 > 设置** 或按 `Ctrl+,`。从独立会话窗口打开设置时，主窗口会切到前台。可用当前语言或英语搜索所有设置分类。修改后点 **保存** 写入共享配置，点 **撤销更改** 放弃草稿。通用分类提供 12 种内置语言和 **跟随系统**，保存后立即更新设置、菜单、标签、侧栏、会话表单、SSH 提示、终端右键菜单和 SFTP 控件。主题、图标和栏宽也在保存后更新，新建的终端和 SFTP 标签读取保存后的默认值。记住密码的默认存储方式与 X11 转发设置供发布版使用。

在 macOS 上选择 **AxSSH > 关于 AxSSH**，在 Windows 和 Linux 上选择 **帮助 > 关于 AxSSH**，也可点击设置左下角的 **关于**。页面显示应用图标、版本、构建修订、界面、传输组件、运行时与许可证，并可打开问题反馈页面和本地日志文件夹。**复制诊断信息**只复制构建和系统信息到剪贴板，不包含日志、路径或连接数据。

打开 **Help > Keyboard Shortcuts** 直接进入 **Settings > Shortcuts**，可查看固定快捷键，并修改打开设置、新建 SSH 服务器、切换侧栏、切换 SSH/SFTP、终端复制和粘贴的绑定。macOS 终端默认用 `Cmd+C` 复制、`Cmd+V` 粘贴，Windows 和 Linux 默认用 `Ctrl+Shift+C`、`Ctrl+Shift+V`。文本框使用系统编辑快捷键。终端里即使有选区，默认的 `Ctrl+C` 仍会发送中断。在 Windows 和 Linux 上，默认的 `Ctrl+V` 也交给 Shell 处理。剪贴板为空时，按住 `Ctrl` 再松开 `V`。

把鼠标悬停在 SSH 或 SFTP 标签上，或移到独立窗口标题栏的状态点，可查看 SSH 往返延迟和最近更新时间。状态点随延迟档位变色，提示会显示测量中、超时、数据过期或不可用。前台窗口里聚焦的连接每 10 秒采样一次，其余连接每 30 秒采样一次。分屏标签显示根会话的读数。

在运行中的本地或 SSH 终端里，滚轮可翻阅历史，拖动可选字，双击选词，三击选中逻辑行。右键菜单提供复制、粘贴和 **Select visible text**（选中当前可见文本）。

tmux 或 Vim 等程序开启鼠标报告后，会按它请求的模式接收鼠标点击、移动和滚轮事件。按住 **Shift** 可临时滚动历史、选字或打开 AxSSH 菜单。如果开启了终端鼠标本地选择优先，按住 **Alt/Option** 可把鼠标按键交给程序，滚轮仍遵循终端请求的模式。

在 macOS 按住 **Cmd**，或在 Windows/Linux 按住 **Ctrl**，把鼠标移到终端链接上即可看到下划线和目标网址。保持按键并左击，由本机默认浏览器打开。预览版识别纯文本 HTTP(S) 网址、软换行的网址，以及 OSC 8 附在文字上的 HTTP(S) 链接。文件与目录链接可在 Slint 发布版使用。

系统输入法的候选窗跟随当前聚焦窗格的终端光标。组字在终端行内显示，确认后文字才发送给会话。

egui 终端使用 Painter 绘制 Sixel 和 OSC 1337 图片，忽略 Kitty Graphics 指令。仅支持 Kitty Graphics 的程序不会显示内嵌图片。本地 Shell 与 SSH 请求使用 `TERM_PROGRAM=AxSSH`，SSH 服务器可能拒绝环境变量。

在 SFTP 两栏双击文件或聚焦后按 Enter，由操作系统选择默认应用。支持常见图片、文本、PDF、办公文档和音视频格式。本地打开原文件。远端文件最多 8 MiB，先下载到随机命名的临时副本，修改不会回传。每个标签保留最近八份，断开连接时尝试清理。需要长期保存或打开更大的文件时请使用下载。可执行文件、快捷方式和符号链接不能直接打开。

在本地或 SSH 终端运行 `python3 scripts/axssh-img.py photo.png --width 24` 可用 OSC 1337 显示图片。[脚本](../scripts/axssh-img.py) 和图片都要位于执行命令的机器上。支持小型 PNG 和常见 JPEG，文件上限 768 KiB，每边最多 1024 像素，显示宽度为 1–32 列。若 tmux 等程序过滤控制序列，请先在普通 Shell 测试。

展开侧栏显示各组的服务器数量，服务器图标、名称和遮蔽后的地址排在同一行。悬停服务器可看完整连接信息，悬停标签可看完整标题、协议和连接状态。点击服务器旁的箭头可展开或收起已打开的标签，点击标签行可切换，右击标签选择 **Close tab** 可断开并关闭。窄栏显示系统图标和标签编号，两种模式都可使用右键菜单。点击分组选中并展开或折叠它。切换到另一台服务器的标签时，侧栏会高亮对应服务器。拖动分隔线可调整展开侧栏的宽度。**Search connections...** 支持分组、服务器、地址、标签标题和 `#2` 这样的标签编号。清空搜索会恢复原来的展开状态。

右击侧栏列表空白处可新建分组或 SSH 服务器。右击分组可添加服务器、复制配置、复制为新分组、重命名或删除分组。删除分组后，组内服务器移到「未分组」。右击服务器可连接、打开 SFTP、复制地址或配置、创建副本、编辑或删除。复制配置使用 AxSSH JSON 格式，移除凭据引用和主机指纹。编辑可保存 SSH 的名称、分组、主机、端口、用户名和认证方式。已有保存密码的服务器在修改连接身份时需勾选 **Remove saved password on save**。删除前会弹窗确认。聚焦侧栏菜单对应区域后可按 Shift+F10 打开。

右击已保存的服务器并选择 **Open SFTP**，在左侧浏览远端文件，右侧浏览本地文件。双击文件夹可进入目录，也可用后退、前进和上一级按钮，或点击路径编辑后按 Enter。悬停在截断的路径或文件名上可查看全文。两栏都能通过 **Hidden** 显示以点开头的条目，也可复制当前路径或刷新。远端有后续页时可点击 **Load more**。用复选框勾选条目，或用表头的复选框全选当前已加载且可见的条目。Cmd/Ctrl 点击可切换单项选择，Shift 点击可连续多选。点击 **Upload** 或 **Download** 将选区传到另一栏正在显示的目录。目录上传按扫描到的文件创建所需的相对目录。

拖动分隔线可调整面板大小。下方 **Transferring** 显示当前批次进度，有足够数据时显示速度和剩余时间。**All tasks** 可暂停、继续或取消批次。**Failed** 和 **Success** 显示该标签最近 100 条文件传输结果，悬停可看失败原因，通过 **…** 菜单清除记录。遇到重名，可选择 **Skip**、**Keep both** 或 **Overwrite**。勾选 **Apply to this batch** 后，本批次的其他重名沿用该决定。关闭标签会断开连接并取消批次。

把文件、文件夹或已选条目拖到对侧文件列表即可开始传输。从 Finder 或其他系统文件管理器上传时，先打开 SFTP 目标目录，将条目拖入窗口，再核对服务器和目录并点击 **Upload**。

## 创建并连接会话

点击服务器旁的箭头可展开或收起已打开的连接。切换侧边栏宽窄模式或折叠分组时，每台服务器会保留自己的展开状态。点击服务器行可新建连接，点击下方的连接子项可切换到对应标签页。窄栏的连接子项显示标签页编号，悬停可查看标题。侧边栏搜索也匹配已打开的连接标题，并展开匹配项所在的服务器。

1. 选择 **File > New Server**，在 macOS 按 `Cmd+N`、Windows/Linux 按 `Ctrl+N`，
   或右击侧栏列表空白区域并选择 **New Server**。可在 **Settings > Shortcuts** 修改该快捷键。
2. 选择 **SSH**、**Telnet** 或 **Serial**，再填写对应字段。SSH 使用 host、port、
   username 和密码、私钥或 **SSH agent** 认证；每个服务器的 **X11 forwarding** 专用字段可选择
   **Off**、**Untrusted (-X)** 和 **Trusted (-Y)**；新 profile 默认 Trusted，以保持原有已开启行为；Telnet 使用 host、port，并显示未加密警告；Serial 使用
   端口名、baud rate、data bits、stop bits、parity 和 flow control。会话编辑器进入 Serial
   模式时才列出已检测端口；设备插入后可点 **Refresh**，也可以手工输入端口路径或名称。SSH-only 的
   **SFTP directories** 区域可以设置新 SFTP Tab 首次打开的远端和本地目录；默认分别是 `~` 与平台 home 目录。
3. 保存会话并在会话导航中选择它。新建 SSH profile 时，也可以点击 **Save & connect**，
   保存成功后立即进入正常的主机密钥流程。编辑器密码是可选项：留空可只保存 profile，不保存密码；
   非空值可只供本次连接使用。勾选 **Save password (optional)** 才保存密码。选择加密保险库且保险库口令留空时，
   AxSSH 会生成逐服务器的随机隐藏解锁密钥，将其保存到系统凭据后端；该密钥只用于后台解锁，绝不会显示，系统可能在保存或读取时请求授权。重复打开同一个已保存会话会创建彼此独立的终端
   Tab，每个 Tab 都有自己的连接与输出。每个 SSH Tab 都可以独立等待主机密钥确认或认证；
   安全提示始终对应活动 Tab，切换 Tab 后其它等待提示仍会保留。
4. 使用 SSH 首次连接时，先通过可信来源核对界面显示的 SHA-256 主机密钥指纹，再确认信任。
   主机密钥发生变化时必须再次明确确认，并应在接受前调查原因。
5. 使用 SSH 密码或私钥认证时，根据提示输入临时密码或私钥 passphrase；私钥 passphrase 永远不会持久化。若要记住
   SSH 密码，先在 **Settings > General** 选择 **System credential store** 或
   **Encrypted application vault**。密码弹窗会以该设置为初始值，也可以在 **Credential
   storage** 菜单中只为本次提示改选后端，再勾选 **Save password (optional)**。只有认证成功后才会
   保存密码；请求加密保险库但保险库口令留空时会使用隐藏随机解锁密钥，提供非空保险库口令则继续创建用户管理的
   加密保险库记录。之后使用用户管理的保险库记录仍需输入其保险库口令，自动生成的记录会在后台解锁。
   密码、保险库口令和私钥 passphrase 字段不能复制、剪切或选择，但可通过键盘或右键菜单粘贴；应用接收已提交的秘密后
   或用户取消提示时会清空它们。
   当前版本支持 RSA 私钥和 RSA agent identity，以兼容现有服务器。
   关闭正在探测或等待认证的 Tab，只会取消或丢弃该 Tab 自己的连接流程。
6. 使用 **SSH agent** 时，AxSSH 在连接开始时访问当时可用的 agent，不显示密码或 passphrase
   弹窗。Unix/macOS 读取当前 `SSH_AUTH_SOCK`；Windows 优先使用该变量，未设置时使用 OpenSSH
   agent 默认 named pipe。profile 只保存认证方式，不保存 socket 路径、identity 注释、公钥、私钥或
   passphrase。AxSSH 在 30 秒 agent 认证总上限内最多尝试 5 个 identity，认证完成或取消后立即释放
   agent 连接；锁定的 agent 仍可能显示自身的系统确认。agent 不可用、没有 identity、超时或所有
   identity 被服务端拒绝时，解锁或更新当前 agent 后重新连接该 Tab。首次或主机密钥变化后的连接仍
   必须先完成明确的主机密钥确认。

在 **Settings > X11** 选择本机 server。macOS 提供 Auto、XQuartz、MacXServer、Custom；
Windows 提供 Auto、VcXsrv、Xming、Custom；Linux 提供 System DISPLAY、Custom。已知 provider
由 macOS 应用数据库或 Windows executable 搜索路径与 Program Files 自动定位，设置页显示检测到的安装位置。
Windows 非默认安装位置可直接选择 **Xming** 或 **VcXsrv**，在 **X 服务器可执行文件**
中填写完整 `.exe` 路径，例如 `D:\Tools\Xming\Xming.exe`；留空继续自动发现。路径不需要
外加引号，也不要附加命令参数。Custom 的“自定义可执行文件”继续使用独立路径。
可选在 **XLaunch 配置文件** 中填写使用 **Start no client（不启动客户端）** 保存的 UTF-8
`.xlaunch` 文件路径。AxSSH 读取其中的服务器设置和附加参数，支持固定或自动显示号，
不依赖 XLaunch.exe，也不启动配置中的其它程序。若文件关闭访问控制，还需要显式开启下方的
无 X authority 兼容选项。配置路径留空时，先在实际 Xming/VcXsrv 程序目录查找 `.xlaunch`；
该目录没有候选时，再查系统桌面和文档目录。搜索只枚举当前目录，不递归或扫描全盘。
唯一候选会自动使用；找到多个时，在 **检测到的 XLaunch 配置** 下拉框中明确选择，或手动填写路径。
手动路径优先，未找到文件时使用 AxSSH 的默认 provider 参数；搜索有界，候选过多或目录过大时需填写路径。这些 Windows 覆盖只对
明确选择的 provider 生效，Auto 保持自动发现。

Trusted（`-Y`）模式的首个 X11 application 时启动
默认开启：打开 SSH shell 只向服务端申请 forwarding，不会启动本机 X server。Untrusted（`-X`）模式在 host-key 验证和 SSH 认证完成后、发送 X11 forwarding request 前要求本机 X server 生成短时受限 authorization，
因此可能在 shell 打开前准备或启动选中的本机 server；它绝不回退到 no-auth 或真实的 trusted cookie。Trusted 模式仍要求
`xauth` 中存在精确的 `MIT-MAGIC-COOKIE-1`，XQuartz 和系统 X.Org/Xwayland 应使用该模式。
**Allow local connections without X authority** 默认关闭，仅在 MacXServer 或由 AxSSH 启动的
VcXsrv/Xming 确实需要时开启；这些兼容启动只连接 loopback，Windows server 也只有在用户明确
选择后才接收 `-ac`。

Trusted 转发会先验证传入图形程序的 X11 cookie，之后才读取本机 display 配置、探测 socket、
运行 `xauth` 或启动本机 server。错误 cookie、其它 SSH 连接的 cookie，以及不完整或超时的
握手只会关闭对应图形 channel。持有正确 cookie 的程序（包括后台程序）仍能触发本机启动。
这隔离的是转发授权，不能识别远端程序属于哪个用户；服务端 `X11UseLocalhost yes` 只限制
服务器 loopback 访问，不能隔离同一服务器上的不同用户。

远端 SSH server 还必须允许 X11 forwarding，通常需要 `X11Forwarding yes` 和可用的服务端
`xauth`；AxSSH 不修改 `sshd_config`。远端 `DISPLAY` 为空表示 forwarding request 没有建立，
常见原因是 `sshd` 拒绝。如果远端图形应用打开时本机准备失败，AxSSH 只拒绝该图形 channel；
Terminal shell 仍保持连接并提示 X11 不可用。Untrusted authorization 在 20 分钟后过期；只有信任远端程序可以完整访问本机 X display 时才应选择 Trusted。关闭 Tab 会取消全部活动 X11 relay。

Telnet 流量不加密，在终端中输入的登录信息也会明文传输；AxSSH 不会自动填写 Telnet
凭据。Serial 扫描只读取操作系统提供的可用端口元数据，不会打开端口、发送探测字节、
切换 modem line 或猜测通信参数。用户明确连接后，AxSSH 会再次扫描，并用已保存的 USB
vendor/product/serial-number 元数据跟踪被操作系统改名的设备；找不到或出现歧义时会拒绝
打开，要求用户重新选择目标设备。

右击 Group 可新增服务器、复制或 Duplicate Group、重命名或删除 Group。新建和重命名 Group
时，弹窗会自动聚焦名称输入框。重命名时会选中旧名称，可以直接输入替换。按 Enter 保存，按 Esc
取消。右击 Ungrouped 可新增服务器。右击服务器可复制地址、复制 AxSSH 配置或 Duplicate。SSH 服务器还可选择
**Open SFTP**，直接新建独立的 SFTP Tab，不会创建终端 shell；Telnet 和 Serial 服务器的
该操作保持禁用。服务器菜单仍可连接、编辑或删除，编辑操作复用同一会话编辑器。

选择 **File > Import from Clipboard** 可导入版本化 AxSSH 配置；默认快捷键在 macOS 上为
`Cmd+Shift+I`，在 Windows/Linux 上为 `Ctrl+Shift+I`。先在展开或收起侧栏中选中 Group
或服务器，再选择 **File > Export Selected to Clipboard**；默认快捷键在 macOS 上为
`Cmd+Shift+E`，其它平台为 `Ctrl+Shift+E`。两组快捷键都可在 **Settings > Shortcuts**
修改。没有选中持久化 Group 或服务器时，导出只显示状态提示，不修改剪贴板。

**Copy Server** 与 **Copy Group** 会把版本化 AxSSH JSON 写入剪贴板；单次限制为 256 KiB
和 128 台服务器，并移除 profile identity、已记住密码的引用和已信任主机指纹。导入只新增
配置：重新生成 UUID、处理名称/Group 冲突，并在写盘前再次清除凭据引用和主机信任。密码、
保险库口令、私钥 passphrase 或已信任主机决策都不会被导入。

修改 SSH host 或 port 会清除
已确认的主机密钥指纹，下次连接必须重新明确确认；把 SSH profile 切换为 Telnet 或 Serial
会移除其已记住的 SSH 凭据引用。会话编辑器不会显示已保存密码，密码留空会保留原凭据；
修改服务器名称、host、port 或 username 也会保留密码，因为凭据按 profile 的固定 UUID 定位。
新输入的密码可以由 **Save & connect** 使用一次，也可以勾选 **Save password (optional)** 并选择后端后保存；
选择加密保险库但保险库口令留空时会生成隐藏的逐服务器解锁密钥并保存到系统凭据后端。
修改 **Settings > General** 的默认后端只用于初始化之后的保存选择，不会迁移或破坏既有 SSH profile
所引用的后端。

选择 **Pane > New Local Shell** 或 Local Shell 控件可打开独立的本地终端。通过 Tab
关闭控件或 **Window > Close Current Tab** 关闭终端。

活动 Tab 是 SSH 或 SFTP 时，选择 **Pane > Switch SSH/SFTP Tab**。默认快捷键为 `Ctrl+M`，
可在 **Settings > Shortcuts** 修改。从尚未配对的 SSH Terminal 触发时，会紧接其后新建独立
SFTP Tab；从独立 SFTP Tab 触发时，会紧接其前新建 SSH Terminal。新 Tab 使用自己的 SSH
transport，并重新走正常的主机密钥和认证流程。配对建立后，在任一端再次触发只会激活另一端。
关闭任一 Tab 会保留另一端并清除配对，之后再次触发可重新创建对应 Tab。

SFTP Tab 随后只打开 `sftp` subsystem，绝不申请 PTY 或终端 shell。上方区域将远端和本地
文件浏览器并排显示，并使用一致的名称、大小和修改时间列。拖动纵向分隔条可调整两栏宽度，双击可恢复
等宽；拖动横向分隔条可调整文件区与 Transfers 高度，双击可折叠或展开 Transfers。两个分隔条都可通过
Tab 获得焦点，并接受对应方向键、Home 和 End；Enter 或 Space 执行其双击动作。当前应用运行期间切换
Tab 不会丢失布局，应用重启后恢复默认。本阶段不支持单独拖动文件表格列宽。

没有传输记录时，Transfers 会保持为紧凑栏，把可用高度留给文件浏览器。有传输记录后，可点击栏末的箭头
展开或收起传输列表；横向分隔条仍可用于手动调整区域高度。

标题行将远端到本地的 **Download** 或本地到远端的 **Upload** 作为主操作；箭头标明方向，
选中条目后显示数量。仅在选中项及目标目录就绪时允许传输。**Refresh** 使用图标；复制路径和远端
**Edit** 在空间允许时作为次要操作显示。**Hidden** 在对应栏显示点文件，宽栏放在标题行，窄栏移到状态行。

本地和远端路径行都在地址前提供**后退**、**前进**和**上一层目录**按钮，右侧保留**路径：设置**齿轮，
路径占据剩余宽度。能放下时显示原文；
放不下时只在中间使用 `…`，空间允许时保留两端，并将约四分之三的保留字符留给末尾。
省略根据实际字体宽度计算，改变栏宽或字体后重新适配；悬停缩略路径可查看完整路径。

点击路径，或在齿轮菜单选择 **Edit path**（编辑路径），进入完整路径编辑；Enter 或菜单中的
**Open** 提交，Escape 返回当前路径。路径控件有焦点时，macOS 使用 `Cmd+L`，Windows/Linux 使用 `Ctrl+L` 开始编辑。
齿轮菜单还包含**复制当前路径**、**后退**、**前进**和**上一层目录**。复制和导航使用完整路径，
显示用的省略号不会进入文件系统目标。

Windows 本地地址在显示、编辑和复制时使用常见盘符或网络共享格式，例如
`D:\software\Xming` 或 `\\server\share`；只有保留特殊路径含义所必需时才显示内部 `\\?\` 前缀。
目录刷新、历史和传输继续使用原始规范路径，远端地址仍按服务器返回值显示。

后退和前进沿各自栏的访问历史移动；
上一层从当前显示的路径进入父目录，即使上一次访问的是其他位置。成功进入父目录后，可用后退返回。
到达文件系统根目录或目录加载期间，上一层菜单项会禁用。
刷新只重读当前目录，不改变前进或后退历史；
先后退后，前进按钮才会可用。

通过 **Edit path** 输入远端绝对路径、相对当前目录的路径或 `~`，再按 Enter 或 **Open**；双击
文件夹可进入该目录。远端栏首次打开 profile 中设置的默认目录。本地栏首次打开设置的目录；为空时使用
平台 home 目录，且只读取有界文件元数据。点击 **Name**、**Size** 或 **Modified** 可切换文件列表排序，
默认按修改时间最新优先。
**More** 释放本地下一页（每页 250 条）或请求远端下一页目录。
远端首批条目到达即显示，每页最多 250 条，不等待慢连接凑满整页；在下一次请求确认目录末尾前，
**More** 可能仍可用。上传和下载每个文件最多并发 16 个 64 KiB 分块请求，与 Settings 中的同时传输文件数分别计量。
进度更新按 100 ms 节流，传输期间未变化的文件行复用 model。远程编辑操作进入有界后台队列，浏览与取消仍可响应。
过长名称会按列宽省略，鼠标悬浮在被省略的名称上即可看到完整名称，提示内容会自动换行。
文件行优先显示目标平台提供的文件类型图标；平台无法解析时使用内建的目录、链接或通用文件图标。

双击本地栏中的 regular file 会使用平台默认程序打开当前快照条目的只读副本。目录仍用于导航，符号
链接不会打开。AxSSH 会在 UI 线程外核对已打开文件的平台 identity，从该精确 handle 复制到私有有界
缓存，完整发布后再请求操作系统打开；验证后替换原路径不能重定向这次打开请求。
可在 **Settings > SFTP** 设置这份本地打开快照的单文件上限（默认 512 MiB，有限值范围 1 MiB 至 20 GiB）。
设为 0 会同时取消单文件上限和私有缓存总字节配额，可能占用大量本地磁盘空间。有限值下私有缓存配额
会随单文件上限提高；打开大文件仍需足够的本地磁盘空间，也需要时间完成复制。

右击本地文件行可打开文件或目录、在本地文件夹中显示非链接条目，或上传当前选中的文件与目录。本地和远端
列表的行勾选框及表头勾选框都会先更新活动 SFTP Tab 的选中状态，再执行菜单动作。

右击远端文件或目录后选择 **Download**。右击未选中的行会先把它设为唯一选中项；右击已选中的行会保留
当前多选集合，因此菜单动作作用于这组选择。每个文件会写入当前 **Local files** 目录；下载目录时会
递归保留所选目录树，绝不覆盖已有本地文件。目录发现通过有界队列逐项流动，队列满时等待空位，
不会因文件数、目录深度或批次大小而截断。无法读取、不支持或被显式过滤的条目会显示在结果中，
其余文件继续传输。常规 SFTP 上传和下载没有客户端人为设置的单文件大小上限；服务器或操作系统自身限制导致的失败会显示在对应文件上。

SFTP 传输可以过滤系统生成的文件。在 **Settings > SFTP** 中开启
**Filter system files** 后，会使用当前平台的默认规则（macOS 包含 `.DS_Store`、
`._*`、`.Spotlight-V100`、`.Trashes` 和 `.fseventsd`；Windows、Linux 使用各自常见的
系统元数据名称）。自定义过滤规则每行填写一个文件名模式，`*` 匹配任意字符。同一规则
同时用于本地上传、系统文件管理器拖入、远端下载以及递归目录传输的每一层。点击
**Restore platform defaults** 会清空自定义规则并重新启用平台默认值；配置仍遵循设置页
草稿和保存流程。

Transfers 区分 **Transferring**、**Failed** 和 **Success** 三个页面。可用勾选框选择活动行并批量暂停、继续或取消，操作位于 **Transferring** 页签栏右侧，不再单独占用一行。暂停/继续会由仍存活的 worker 保留已下载前缀并从该 offset 续传。AxSSH 还会为已接受的文件传输保存权限受限的私有断点记录。重连或应用重启后，队列可能显示 **Ready to resume**。继续前会核对源文件元数据、自有部分文件以及已确认前缀的 SHA-256 摘要。下载会先读取远端前缀，上传只复用匹配的 AxSSH 远端临时文件并截掉未确认的尾部。源文件或前缀发生变化时会停止并要求重新传输，远端发布状态不确定时保留人工检查状态。每个 SFTP Tab 默认最多同时运行两个传输，可在 **Settings > SFTP** 的 **Transfers per SFTP tab** 中设置为 1-16；**Global simultaneous uploads** 设置所有 SFTP Tab 共享的上传上限，可设置为 1-32，默认值为 8。其余文件在队列中等待或按现有传输状态处理。取消会删除该任务的未验证部分内容，包括刚发布但取消已生效的文件。等待恢复的任务会标记私有断点，下次认证的 SFTP worker 会清理其部分数据。成功文件保留在所选本地目录。关闭 SFTP Tab 会先取消并 join待发现、待打开 subsystem 和活动下载，再关闭浏览器和 SSH transport。

每条 transfer 的文件名之前都会显示 **Upload** 或 **Download**，排队中、进行中、失败、取消和成功记录都保持该方向标识。
进度列继续显示百分比，终态则显示 **Uploaded** 或 **Downloaded**。
上传遇到同名远端文件时，弹窗提供 **Skip**、**Keep both** 和 **Overwrite**。勾选
**Apply this choice to this upload batch** 后，同一次上传/拖入批次的剩余文件沿用该选择；下一批次仍会询问。
跳过的文件以 `Skipped` 终态显示。覆盖要求服务器支持原子替换；上传期间远端文件发生变化时会失败并保留原文件。

右击活动 transfer 可执行其适用的暂停、继续或取消操作。右击 Failed、Cancelled 或 Success 记录可移除
记录；在该记录仍有本地源文件或下载文件路径时，也可直接在本地文件夹中显示。远端新建文件夹、上传、删除、重命名或
外部编辑回传成功后，若 **Remote files** 仍显示受影响的目录或其祖先目录，AxSSH 会自动刷新该列表。
下载成功后，若 **Local files** 仍显示下载目标目录或其祖先目录，也会自动刷新。目录正在加载期间的成功事件
会合并为该目录的一次后续刷新；切换到其他目录不会被打断，旧目录的待刷新请求会被丢弃。失败、取消或跳过的操作
不触发自动刷新。
当前远端目录自身刷新时仍可向该目录上传；切换到其他远端目录期间，待新目标确定后才能继续上传。
重新打开 SFTP Tab 或 SFTP 断线重连后，会保留已加载的 Local files 列表和选择。Finder、资源管理器或其他本机程序
修改当前本地目录时，Local files 会自动重读；网络挂载等无法提供文件系统通知的位置仍可点击 **Refresh**。
SFTP 浏览器即使空闲也会发现 SSH 连接或 SFTP 子通道断开；重连会恢复上一次显示的远端目录，若尚未加载目录则保留该 Tab 的初始目标。
未完成的传输不会自动重放。远端目录权限错误只影响该次请求；正常 SSH 安全流程仍可能要求输入密码或确认主机密钥。

远端文件行右键菜单提供 **Download**、**Rename** 和 **Delete**（删除目录不递归）。**Rename** 只操作单个条目，弹窗预填当前名称，Enter 确认、Escape 取消。在未选中行执行文件操作会仅选中该行。多选时，已选中行的 Rename 禁用。
右击远端文件行或列表空白处，选择**新建文件夹**，输入一个文件夹名称并确认。文件夹创建在当前显示的远端目录，成功后刷新列表。
空白处右键菜单也提供**刷新**。顶部工具栏保留 **Edit**。
Edit 下载私有本地副本，并调用 Windows、macOS 或 Linux 中该扩展名关联的程序；AxSSH 不再提供内置 SFTP 编辑器。文本编码和二进制字节保持原样，下载和保存的副本统一使用 **Settings > SFTP > 远程编辑文件大小上限（MiB）**，默认 4 MiB，可设置为 1–64 MiB；超过所设上限的文件可使用常规下载、系统编辑、上传流程。文件关联由操作系统设置，启动失败会报告错误，不回退到内置编辑器。

在外部程序中保存副本后，AxSSH 经 500 ms 防抖上传变化。**Auto upload** 默认开启，对当前 Tab 的全部编辑文件生效；关闭后，使用 **Upload changes** 回传编辑状态栏中显示的文件。再次对同一远端文件点击 Edit 会重新打开已有副本，保留待上传改动。每 Tab 最多编辑 8 个文件。**Show local copy** 在系统文件管理器中显示副本；**Stop editing**、断线、重连或关闭 Tab 会停止监听，但保留本地副本，重连不会重放旧编辑。应用缓存的 `sftp-edit` 目录最多保留 128 份副本；达到上限后，请保留需要的文件并在系统文件管理器中清理旧副本。外部程序另存为其他本地文件名不会改变监听文件或远端目标，新文件可通过常规上传操作回传。

上传前和发布前都会核对原远端文件的 size/mtime。冲突或上传失败时保留本地改动并停止自动重试；暂时性错误可点击 **Upload changes** 重试。原子替换要求服务器支持 `posix-rename@openssh.com`，否则保留原远端文件。相同大小且相同时间戳的远端原地改写无法检测，当前没有三方合并或跨进程编辑恢复。

本地上传按钮会上传全部选中项。拖动已选中的本地行会带上当前选择，拖动未选中行仅带上该行；本地文件和目录，以及从 Finder、Windows Explorer 或 Linux 文件管理器拖入的文件和目录，放到 Remote files 区会上传到当前远端目录。目录递归发现普通文件并保留相对路径，按需创建远端目录。上传发现通过有界队列逐项流动并等待空位，不设文件数、
目录深度或批次大小上限。链接、无法读取和显式过滤的条目会显示在结果中，扫描继续。常规传输默认
没有客户端人为设置的单文件大小上限；服务器或操作系统自身限制导致的失败会显示在对应文件上。目录行会保持活动状态，直到发现完成且所有子文件都进入终态；最终摘要会包含失败、跳过或取消的子文件。将远端文件或目录拖到 Local files 区会下载到当前本地目录，并进入同一个 Transfers 队列。成功下载保留在该目录，不会自动打开。在 macOS 上，远端普通文件还可作为原生文件拖到 Finder；只有目标接受拖放后 AxSSH 才会下载。将同一次拖动返回发起它的 AxSSH SFTP 窗口时，文件会下载到开始拖动时可见的 Local files 目录。链接和被过滤条目仍采用应用内拖动。

没有可上传文件的空目录不会单独创建远端目录。

## SSH 工具

在主窗口选中已连接的 SSH 终端分屏，通过 **Pane > Run Remote Command** 运行单条远程命令。AxSSH 在独立 SSH 通道中运行命令，并分别显示标准输出、标准错误和服务端提供的退出码。每个终端同时可运行一条命令，通道打开后最多等待 60 秒，合计保留 64 KiB 输出。取消命令或关闭对话框会关闭通道。远端进程能否继续运行由服务器决定，重连后命令不会自动重跑。

在 Windows 和 Linux 上选择 **Pane > Port Forwarding**。在 macOS 上从屏幕顶部的系统菜单栏选择 **Pane > Port Forwarding**。当前分屏为已连接的 SSH 终端时，可在此启动和管理当前连接的转发。

每台已保存的 SSH 服务器最多可保存 16 条转发规则。在 **Port Forwarding** 中成功启动规则后，若还有容量，AxSSH 会保存该规则。打开 **最近的转发规则** 下拉框可以回填并编辑模式、监听端点和目标。动态 SOCKS5 规则只回填本地监听端口。在该对话框关闭活动规则时，只停止所选规则。规则会跨应用重启保留，导出服务器配置时会清除。

选择 **Pane > Forwarding Manager**，或在 macOS 按 `Cmd+Shift+F`、在 Windows/Linux 按 `Ctrl+Shift+F`，可打开或切回转发管理页。可在 **Settings > Shortcuts > Forwarding Manager** 修改快捷键。若旧配置已占用默认组合键，AxSSH 会保留原绑定，转发管理的快捷键初始为空。表格按规则显示服务器、模式、监听端点、目标、连接状态和启用状态。修改 **Enabled** 会保存到对应服务器 profile，并在下一次 SSH 连接建立时生效。鼠标悬停在转发管理标签上可查看说明。

右击表格空白处，选择 **新建转发**，再选择已保存的 SSH 服务器，填写模式、监听端点和目标。保存勾选 **启用** 的新规则时，如果该服务器已有 SSH 终端连接，AxSSH 会立即启动转发并显示结果。如果服务器离线，规则会在下次连接时启动。如果启动失败，规则仍会保存，对话框会显示错误。右击规则或打开该行的 **…** 菜单，可以在已连接的终端上启动或重试，也可检查、编辑、删除规则，或新建并预选该行的服务器。保存会校验端点并拒绝重复规则，删除前需确认。**检查转发** 会验证配置并查询当前监听状态。TCP 监听端口填 `0` 时会显示实际分配的端口。要验证目标服务能否通过隧道访问，请用对应客户端连接监听地址。

在转发管理页编辑、删除规则或修改 **启用** 状态，会在下次 SSH 连接时生效。可通过已连接终端的 **Pane > Port Forwarding** 停止当前监听。

| 模式 | 监听位置 | 目标 |
| --- | --- | --- |
| **-L 本机 → 远端** | 本机 | SSH 服务器解析地址并连接 |
| **-R 远端 → 本机** | SSH 服务器 | AxSSH 在本机解析地址并连接 |
| **-D SOCKS5 代理** | 本机 | 由本机 SOCKS5 客户端为每条 TCP 连接指定 |

选 **-L 本机 → 远端** 并填入固定本机端口，例如 `18080`，表单会提示 SSH 服务器自身的默认目标 `127.0.0.1:18080`。留空即可使用该地址。要访问 SSH 服务器所在网络的其他设备，可填写服务器能访问的地址和端口，例如 `192.168.1.50:8080`。本机客户端仍连接 `127.0.0.1:18080`。监听端口填 `0` 或 Unix socket 路径时，需明确填写目标。

选 **-R 远端 → 本机** 时，假设你的电脑有服务运行在 `8080`，可以把 **远端监听端点** 填为 `18080`，**本机目标** 填为 `127.0.0.1:8080`。在 SSH 服务器上访问它自己的 `127.0.0.1:18080`，就会连到你电脑上的服务。

TCP 监听填端口，填 0 可自动分配。结果会显示实际分配的端口。固定 TCP 目标填 `主机:端口`，IPv6 地址用方括号，如 `[::1]:5432`。本地 TCP 监听绑定 `127.0.0.1`。远程转发请求绑定服务器的回环地址，AxSSH 只接受监听地址、端口相符且由服务器报告为回环来源的通道。OpenSSH 服务器的 `GatewayPorts` 可以覆盖实际绑定地址。SOCKS5 支持无需认证的 TCP CONNECT，接受 IPv4、IPv6 和主机名，域名由服务器解析。同一台机器上的其他用户可访问本机回环监听。 [OpenSSH 服务端配置](https://man.openbsd.org/sshd_config#GatewayPorts)

本地和远程转发的任一端可填写绝对 Unix socket 路径。AxSSH 本机一端使用 Unix socket 时需要 macOS 或 Linux。本地监听 socket 的父目录必须归当前用户所有，且只允许当前用户访问，例如权限为 `0700` 的目录。AxSSH 保留原有文件，停止监听时移除自己创建的 socket。SSH 服务器一端的 socket 需要 StreamLocal 支持，其文件归服务器管理。 [OpenSSH StreamLocal 协议](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)

关闭对话框后转发继续。选择 **Stop forwarding**、关闭终端或连接中断会停止规则并关闭相应的转发连接。SSH 重连后，AxSSH 会启动已保存且勾选 **Enabled** 的规则。远程监听的设置或取消结果无法确认时，AxSSH 请求关闭对应 SSH 连接，让服务器释放监听。

如果受信任的服务器需要使用本机 SSH Agent，可在服务器编辑器打开 **Forward SSH agent** 后重新连接。AxSSH 只在服务端确认转发请求并且本地 Agent 接受 OpenSSH 会话绑定后接通转发。桥接允许查询身份、请求签名和绑定会话。SSH 连接存活期间，能访问远端转发 socket 的程序可以向本地 Agent 请求签名，具体限制由 Agent 执行。转发不可用时，连接状态显示提示。

**File > Import OpenSSH Configuration** 可读取 `~/.ssh/config` 或手工指定的文件。点击 **Preview** 查看别名、目标和认证方式，再点击 **Import** 新增会话，同名会话会生成新名称。导入按文件顺序应用匹配的 `Host` 段，识别 `HostName`、`User`、`Port`、第一条 `IdentityFile`、`ForwardX11` 和 `ForwardX11Trusted`。未设置身份文件时使用运行时 SSH Agent。含 `Include` 或 `Match` 的配置需要先整理成独立文件。依赖自定义代理、认证提供者或主机信任文件的 Host 会在预览中标记跳过。端口转发、Agent 转发及命令钩子会列为跳过项。导入阶段没有网络连接，主机密钥仍按正常连接流程验证。

## 工作区与终端操作

AxSSH 在布局变化稳定后自动保存，并在退出时再次保存到独立的私有 `workspace.json`。
重新启动后会恢复主窗口/独立窗口的位置、大小及最大化状态、Tab 顺序、活动 Tab、终端分屏
结构与比例、有界终端文本以及 SFTP 浏览路径。不会自动进入全屏或最小化；副屏拔出后窗口
会调整到当前可见屏幕，Wayland 的绝对定位由系统管理。停止移动/调整窗口约一秒后自动保存，
强制退出仍可能丢失尚未写盘的最后变化。
连接会作为新的 worker 重建，不会持久化活动连接；SSH 仍需经过正常的已信任
host key 和认证流程，已删除的 profile 会跳过。

使用 **File > Save Workspace** 可把同一个有界快照写入弹层中的路径。默认路径是
私有 `workspace.json`，保存到这里也就确定了 AxSSH 下次启动时恢复的内容。
**File > Open Workspace** 会先校验选中的 JSON，再停止当前 worker、恢复全部有效
Tab 与 pane/window 布局，并通过正常的信任与认证流程启动新 worker。自定义路径可
用于保存命名快照。成功打开的路径会保存在 **File > Open Recent** 中，最多保留
八条。下次启动优先恢复私有 `workspace.json`；只有快照不存在或无效时，才依次尝试最近
文件，并移除不可用记录。自动保存不会覆盖命名工作区文件，更新它们需要使用 Save Workspace。
**Clear Recent** 只清除路径历史。
保存快照不会改变最近打开顺序，Save 弹层仍默认使用私有 `workspace.json`，避免误覆盖。

展开的会话导航以可折叠的 Group 行组织服务器；右击列表空白区域可在没有 profile 时
创建空 Group 或 Ungrouped 服务器。搜索框可按组名、服务器名称或连接详情查找，匹配组
会展开以显示结果。Group 显示文件夹图标、名称、数量和展开尖角。点击 Group 行，或
聚焦后按 Enter/Space，可切换展开状态。两种侧栏模式的箭头都在文件夹左侧，展开向下，折叠向右。
分组展开后，引导线连接到缩进的服务器行。宽栏的每个服务器行显示系统图标、名称和遮蔽后的 endpoint。
SSH 或 SFTP 成功连接后，AxSSH 会尝试读取短的远端 release，
用于标签和侧栏系统图标；release 不可用时保持连接可用，并显示通用服务器图标。

**View > Toggle Session Sidebar** 可在展开侧栏和图标窄栏之间切换。用侧栏按钮、菜单或快捷键
展开时，搜索框会自动聚焦，可以直接输入。Group 使用文件夹图标，已识别的
服务器使用识别到的系统图标。Ubuntu、Debian、Fedora、Rocky Linux、openSUSE 等 Linux
发行版优先使用自己的图标；Linux 未识别到专用图标时才使用 Tux。自动模式从 openSUSE Leap 15.6、
Tumbleweed 快照 20241024 和 Ubuntu Studio 22.04 起使用新版图标，识别到更早的版本时使用旧版。
缺少版本时显示新版。Ubuntu Studio 的版本规则以 release 明确报告该发行版为前提，只报告 Ubuntu
的安装使用 Ubuntu 图标。两代图标也都可以手动选择。
Local Shell 入口和标签使用本机操作系统图标，
不受所选 shell 或标签名称影响；不支持的系统回退为终端图标。悬停可查看名称
和连接详情；键盘焦点和无障碍标签保留各操作身份。窄栏仍支持 Group 展开和相同行右键
菜单。Settings 移除旧的收起组名文字选项，
已有保存值保持兼容，收起栏始终保持窄宽度。
系统图标（包括 Local Shell）默认保留资源彩色，不随主题重新着色。在应用关闭时编辑 `sessions.json` 中的
`settings.appearance.system_icons_follow_theme`：默认 `false`；改为 `true` 后重新启动，
侧栏、标签栏、独立窗口标题栏和 `+` 连接列表的系统图标才会使用当前主题颜色。Settings 没有对应开关，其预览和保存会
保留该配置值。文件夹、终端和通用服务器等界面符号继续使用主题色。
侧栏的 Group 文件夹、服务器和 Local Shell，以及 `+` 连接列表的服务器共用 20px 图标与占位框，
通过缩进和展开箭头表达侧栏层级；标签栏和独立窗口标题栏保留紧凑的 16px 图标。

点击右上角 `+` 打开已保存连接列表后，可以直接在自动聚焦的搜索框中输入。搜索按连接名称和
列表中显示的地址匹配，忽略大小写。只有一条匹配结果时可按 Enter 连接，按 Esc 关闭列表。
重新打开列表时搜索框为空。

服务器编辑页的**系统图标**使用紧凑下拉控件，显示当前图标和系统显示名称。点击后打开独立搜索弹层，
最多同时显示六行；图标居中，当前选项带勾选标记，展开不会撑大表单。可按名称、标识或别名搜索，
使用方向键和 Enter 选择，Escape 或点击弹层外部关闭；**自动**选项恢复自动选择，手动选择优先。
**自动**固定在最前，后面优先排列常用系统，其中最前六项为 Ubuntu、Debian、Windows、macOS、CentOS
和 Rocky Linux；其他系统按显示名称字母顺序排列，不区分大小写。服务器和 Local Shell 选择器、搜索
结果均使用同一顺序。
profile 的可选 `system_icon_override` 保存规范标识。SSH/SFTP 成功识别后，将有界 release 标签和
图标标识写入对应 profile 的 `detected_system`，后续连接、关闭 Tab 和重启均复用，不再探测。
缓存绑定 host、port、username 和主机密钥指纹；失败不缓存，成功读取的未知系统保存结果并使用
通用图标。服务器更换系统后，可在自动模式下勾选**下次连接时重新识别**，保存并重新连接。
手动指定时跳过图标探测；修改连接目标使自动缓存失效，仍保留手动选择。导出保留手动选择，
移除已识别元数据。

**Settings > General > 本地终端图标**使用同一个选择器，更改后立即保存到
`settings.appearance.local_shell_icon_override`；选择**自动**恢复本机判断。配置中无效或未知的
图标标识回退自动。Local Shell 在打开 shell 前就有本机系统图标；Linux 上在后台一次性读取本机 os-release，
选择发行版图标，信息不可用或无法识别时保留 Tux。
[系统名称索引](../assets/os-icons/names.zh.md) 统一列出规范标识、显示名称、识别别名和共用图标路径。选中的
Group 或服务器在展开与收起视图中持续高亮，release 更新也会保留当前 Group 的展开状态。
删除 Group 会把服务器移入 Ungrouped；删除 profile 也会删除记住的密码，但不会关闭
已经打开的终端 Tab。

带文字的按钮根据实际字体预留宽度，空间允许时完整显示，包括会话编辑器的取消、保存并连接和
保存会话。受限时使用省略号，鼠标悬浮可在有界 tooltip 中查看完整内容。表单标签/说明、下拉值和
选项、菜单标签与 SFTP 列文字使用同一方式。空字段的占位说明也可显示全文提示，密码正文不会。
纯图标控件继续使用已有的用途 tooltip 和无障碍名称说明操作。

侧边栏默认遮蔽用户名与 IPv4 地址：用户名尽可能保留前后各两个字符，
`192.168.1.202` 显示为 `192.*.202`。可在 **Settings > Workspace** 中修改单个遮蔽
字符。主机名保持可见，便于快速区分目标服务器。新建会话编辑器与终端共用工作区
Tab 条，Settings 则打开为独立的工作台页面。Tab 条最右侧的 `+` 会列出全部已保存连接的系统图标、
名称和遮蔽 endpoint，选择后连接对应 profile。图标与侧栏共用手动指定、有效识别缓存、当前 release、
通用图标的优先级，尚未打开 Tab 时也能使用已保存的图标；打开列表不会探测服务器。
**File > New Server** 和侧栏列表空白区域的右键菜单
仍只打开会话编辑器。连接或打开新编辑器时，键盘焦点会同步到当前工作区 Tab，并自动滚动至
可视区域；随后编辑器会将焦点落在**会话名称**字段。工作区 Tab 也可通过 Tab 键导航，按 Enter 或 Space 激活
当前获得焦点的 Tab。
在不同主机对应的工作区 Tab 之间切换时，侧栏会选中并高亮对应的服务器行；切换到非主机
Tab 时保留侧栏当前选择，终端和编辑器的键盘输入焦点不会被侧栏抢走。

已连接的 SSH 和 SFTP Tab 使用状态点表示平滑后的 SSH 往返响应时间：低于 100 ms 为绿色，
100 至不足 250 ms 为黄色，250 至不足 500 ms 为橙色，500 ms 及以上为红色。
悬停 Tab 标题、图标、序号或状态点可查看完整标题、已知系统信息、延迟和最后更新时间，标题未截断时也可查看。
测量中、超时、过期或不可用时显示相应状态，断开后移除连接数据。拖动期间暂时隐藏提示，关闭和窗口按钮保留
各自的操作区域。数值使用权重为 20% 的指数移动平均；连续两次平滑值
落入同一新档位才切换颜色，首个样本和超时恢复则立即采用新值。

连接完成后立即使用已认证的 SSH 连接发送需要回复的 keepalive，活动窗口中聚焦的会话每 10 秒
采样，其余会话每 30 秒采样。测量包含传输和服务器处理的 SSH 响应时间，不使用 ICMP、不新建
连接，也不执行远端命令。5 秒未回复会将状态点变红，但不会据此断开连接；保留这一个请求，
收到迟到响应后才恢复采样。尚未测量、不可用或 90 秒未更新的数据显示灰色。延迟只保留在内存，
重连后清空。Local Shell、Telnet 和 Serial 仍使用普通的绿色已连接状态点。
分屏时，可见 Tab 状态点属于根会话，各 pane 按自身焦点采用前后台采样节奏。

可拖拽工作区 Tab 调整顺序。前置数字会随当前位置变化，而 `#1` 这类实例后缀保持不变。
可通过 **Window > Previous Tab** / **Next Tab** 按当前顺序循环切换，首尾相接。固定快捷键
在 macOS 上为 `Cmd+Shift+[` / `Cmd+Shift+]`，在 Windows 和 Linux 上为
`Ctrl+Shift+[` / `Ctrl+Shift+]`。至少打开两个 Tab 时才可用；录制快捷键或处理安全提示时
会暂时禁用。
如果激活的 Tab 超出当前可见范围，Tab 条会自动滚动到该 Tab，而不需要手动滚动。
激活已连接的 Terminal Tab 后，应用会在 Tab 布局更新完成后恢复原生输入焦点，
选中的会话可以直接接收下一次按键。
连接期间新终端页面就会接过焦点，Enter 不会继续触发侧栏服务器并重复打开连接。
等待期间的键入直接丢弃，不会在登录后补发。恢复的历史内容也会在连接成功前按实际 pane 宽度重排。
再次主动激活侧栏服务器仍可打开独立连接。
从其它应用或 AxSSH 窗口返回时，也会自动恢复活动 Terminal Tab 的输入焦点；
打开阻塞式对话框时不会抢占该对话框的输入。
在既有分屏 pane 之间切换时，目标 pane 会立即取得输入焦点。

要把已连接 Terminal 及其当前工作区中的 terminal pane 作为独立原生窗口使用，可点击连接
Tab 上的重叠窗口按钮，或选择 **Window > Move Current Workspace to New Window**。所有 terminal pane
及其 SSH/SFTP companion 会作为一个工作区组移动，保留已有终端输出、SFTP 目录状态、传输队列、
主机密钥提示和认证阶段。SSH、Telnet、Serial 在非主动断开后会自动重连，最多 5 次，退避为 1、2、4、8、16 秒并封顶 30 秒。当前活动 pane 的连接错误和重试提示在窗口中央显示，详情可滚动，不阻止切换其他 Tab。detached Terminal 窗口只显示 terminal pane，detached
SFTP 视图只显示 SFTP。macOS 的 detached 窗口原生标题栏显示连接的系统图标，并匹配当前 Terminal 或 SFTP 客户区表面色；点击同一行的重叠窗口
返回图标可把同一份工作区布局合并回主窗口，悬停时会显示 **Return workspace to main window**。直接关闭 detached
窗口也会执行合并，worker 继续运行。Settings 和会话
编辑器 Tab 保留在主窗口。
主窗口和 macOS 独立窗口共用分屏及重叠窗口图标，分屏图标尺寸、按钮间距保持一致。
独立窗口按钮不显示系统默认底座，图标颜色随 AxSSH 主题更新。
Windows/Linux 独立窗口的控件行也使用同一返回图标。

Windows、Linux 和 macOS 的应用内弹出菜单统一跟随所选 AxSSH 配色，包括终端、会话、
SFTP 和文本编辑菜单。Up/Down 或 Home/End 选择可用动作，Enter/Space 激活，Escape 或
点击外部关闭；“最近打开”可通过悬停、点击或 Right 展开子菜单，Left 返回父菜单，长菜单
可以滚动。秘密输入仍只提供 Paste。macOS 屏幕顶部菜单栏保留系统外观。

SFTP、Settings、会话编辑器和弹窗中的文本框使用平台标准编辑快捷键：macOS 为 `Cmd+A/C/X/V/Z`，
Windows/Linux 为 `Ctrl+A/C/X/V/Z`。macOS 还支持 `Ctrl+A/E` 到当前段落首尾（单行输入即整个字段首尾），
`Ctrl+B/F` 前后移动，`Ctrl+H/D` 向后/向前删除；多行输入支持 `Ctrl+P/N` 到上一/下一可视行。
普通输入中的移动命令可加 Shift 扩展选区。密码框允许移动和粘贴，仍禁止全选、复制和剪切，
Control 移动不会扩展密码选区。只读输入允许移动但禁止删除；新增 Control 动作在 IME 组合态期间禁用。
这些字段快捷键不改变终端按键处理。

Windows/Linux 主窗口的菜单和窗口按钮共用顶部一行，不再显示单独的系统标题栏。拖动该行空白处可移动窗口，
双击空白处可最大化或还原。独立窗口也使用无边框控件，并在顶栏左侧提供 Return；拖动其顶栏空白处也可移动独立窗口；关闭独立窗口仍会把工作区合并回主窗口。
原生 Wayland 上，拖动标题栏并松开后即可继续点击窗口内的控件。
独立窗口标题栏图标复用手动选择和已有识别结果，不会再次探测服务器；Local Shell 使用本机图标或已保存的手动选择。
Windows/Linux 顶栏显示同一图标和连接名称。独立 Terminal 分屏切换焦点时，名称和图标一起跟随活动 pane；
已连接服务器的图标修改或系统信息返回后也会更新。图标默认保留彩色，使用与标签栏相同的配色配置；悬停可查看名称和系统信息。
Windows/Linux 的 Tab 条空白处不移动窗口。
右侧按钮依次显示最小化横线、最大化窗口（最大化后切换为双窗口还原图标）和关闭叉号。
这些矢量图标不依赖应用字体；悬停可查看动作名称，也可用 Tab 聚焦后按 Enter 或 Space 执行。
窗口名称仍供任务栏和窗口切换器识别。

终端 Tab 顶部管理栏、保存连接按钮左侧有两个分屏图标；macOS 的独立 Terminal 窗口会将同一组图标
放在原生标题栏、紧邻返回图标左侧，客户区保持全高 pane：左侧为纵向分屏，在右侧新建 pane；右侧为横向
分屏，在下方新建 pane。
它们始终作用于当前活动的终端 pane。分屏不会新增顶部 Tab：一个可见 Terminal Tab 管理整套 pane 布局。
也可在终端中使用
`Alt+H`、`Alt+J`、`Alt+K`、`Alt+L` 聚焦左、下、上、右 pane；
使用 `Alt+Shift+H`、`Alt+Shift+J`、`Alt+Shift+K`、`Alt+Shift+L` 在对应方向创建独立终端会话。
每个 pane 都有自己的 local PTY 或 profile connection；SSH pane 会重新执行正常的信任与认证，
包括可能需要的密码或 passphrase 提示。SFTP 不能拆成 terminal pane，并继续作为独立可见 Tab。
每个非根 pane 的右上角都有一个小型关闭控件；点击后只关闭该 pane 及其会话，并自动折叠剩余布局，
根 pane 不提供独立关闭控件。根 local 或 SSH shell 正常执行 `exit` 会关闭其可见 Terminal Tab，随后优先
聚焦后一个可见 Tab；若原 Tab 已在末位则聚焦前一个。子 pane 收到同一正常退出时只关闭该 pane。SSH 只有在
服务器明确发送 shell channel EOF/Close 时才将其识别为正常退出。主动 Disconnect 会执行相应关闭。没有
EOF/Close 的 SSH transport 断开，以及非主动 Telnet/Serial 断开，都会保留 Tab 和终端回滚内容、显示当前
重试倒计时，并用新的 worker 重试。没有可读凭据的 password SSH 会话会停留在认证提示；encrypted-vault
会话要求解锁。未知或变化的 host key 始终会停在已有的显式确认流程。达到重试上限后，Tab 保持打开并显示
手动恢复提示。

每个 split 都有可见分隔线。拖动竖线可调整 pane 宽度，拖动横线可调整 pane 高度；双击会恢复
等分。分隔线可通过 Tab 聚焦，并接受对应方向键、Home、End，以及用 Enter 或 Space 复位。
两侧分别限制在该 split 的 10%-90%。比例在当前运行期的 Tab 切换和 detached 窗口往返中保留，
应用重启后恢复等分。即使嵌套分屏让某一侧异常狭小，终端行、光标、预编辑文本和原生输入代理也会
裁剪在各自 pane 内；每个 pane 的第一个完整行都从顶边开始。高度不足一个完整字符格的部分会保留在
最后一行下方而不裁切它；超过最大行数后的空间也保留在网格下方。只有高度低于三行保底的 pane 才会
裁切较旧的顶部行。
这种裁剪和顶部起始网格会在 pane 首次布局时建立，而不必等待第一次窗口或分隔线 resize。鼠标拖动 release 或 cancel 后，
焦点会返回当前 focused terminal pane 的输入目标，连接期间则返回等待区域；
键盘和无障碍分隔线操作继续保留分隔线焦点。
窗口客户区不再额外绘制应用框线；单个 Terminal pane（包括分屏 pane）也不绘制自己的框线。

终端支持有界回滚、ANSI 颜色、文本选择、原生输入法、F1-F24 和常见 xterm 风格
控制/导航序列。本地 Shell 会设置 `COLORTERM=truecolor`；SSH 会话在保留
`TERM=xterm-256color` 的同时请求传送相同变量。OpenSSH 服务器需通过 `AcceptEnv COLORTERM`
允许该变量，默认策略会拒绝额外的客户端环境变量。依赖 terminfo 的程序可能还需要远端安装
`xterm-direct` 条目。AxSSH 保留兼容性更广的 `xterm-256color`，以便远端没有该条目时仍能识别终端。
终端启动时使用传统按键序列。前台程序可协商 Kitty/CSI-u，取得无歧义键码、重复和释放事件、
备用键值、小键盘和修饰键事件及关联文本。输入法提交的文字只发送一次。程序也可以启用 xterm `modifyOtherKeys` 模式 1 或 2，
Kitty 标志生效时优先采用 Kitty。终端输入沿用应用快捷键和 Option-as-Meta 设置。标准终端事件也会保留：OSC 0/2 可更新运行时 Terminal Tab 标题，CSI 22/23
恢复标题栈，BEL 产生短暂视觉提示。动态标题只存在运行时，不写入 profile 或 workspace。
标题开头的盲文转圈字符在当前和后台标签页使用相同字形。OSC 颜色查询按查询时的
调色板应答，同批包含多次颜色设置也按输入顺序处理。OSC 8 超链接的 URI 上限为 2 KiB，用户显式操作才能打开
HTTP(S) 和受支持的 `file://` 目标。SGR 21 绘制双下划线并保留粗体。应用启用 LNM（`CSI 20 h`）后，Return 发送 CRLF，
LF、VT、FF 移到下一行行首。DEC 私有模式 1048 在当前屏保存和恢复光标。
程序可用 `CSI ? Pm s` 保存支持的 DEC 私有模式，再用 `CSI ? Pm r` 恢复。每个列出的模式或模式组保留最近一次保存值。
例如，`CSI ? 1 ; 2004 s` 保存应用光标键和括号粘贴模式。软重置保留这些模式值，完整重置清空。
旧终端程序可用 `CSI ? 2 l` 进入 VT52 兼容模式，用 `ESC <` 返回 ANSI。该模式处理远端的 7 位输出、
VT52 光标与擦除指令，并为方向键和 F1–F4 发送 VT52 序列。`ESC c` 完整重置并返回 ANSI。
SGR 5/6 让文字及装饰线慢闪/快闪，SGR 25 或 0 恢复稳定显示，背景和复制文本保持不变。
选择文本、移走输入焦点或断开连接时，闪烁文字保持可见。47/1047 切屏保留当前光标位置，
47 保留备用屏内容，使用 1047 退出时清理备用屏。
`CSI ?5 h/l` 开启/关闭屏幕反显，复制原文不变；默认色和 ANSI 黑白对交换，其余显式颜色及逻辑
OSC 设置/查询调色板保持不变。`CSI ! p` 软重置已支持的输入/字符模式与滚动边界，保留屏幕、历史、
当前光标位置、标题和剪贴板策略，自动换行恢复初始启用状态；`ESC c` 执行完整重置。F13-F16 使用 xterm
标准的 Shift-F1-F4 形式（`CSI 1;2P` 到 `CSI 1;2S`），F17-F24 使用标准扩展 tilde 形式。
程序可用 `CSI ?69 h` 开启左右边界，再用 `CSI Pl;Pr s` 设置；换行与滚动受左右/上下边界组成的
矩形约束，两侧内容受保护，窄区域滚动不进入历史。原点模式的定位和光标报告相对两个边界。
关闭 69、软/完整重置或 resize 恢复全宽；69 关闭时，默认 `CSI s` 仍保存光标。
矩形换行按物理行复制，擦行/擦页仍作用于物理行/页的完整范围。
`CSI ?3 h/l` 选择固定 132/80 列页面，清屏、恢复全页边界和 home 光标。窄面板可水平滚动查看整页，
光标会保持可见；桌面窗口和字号仍由本地控制。调整面板更新行数和像素，选定列数继续固定。
`CSI ! p` 保留该选择，`ESC c` 回到最近的自动面板宽度；同一页尺寸用于当前 SSH/本地 PTY、Telnet 和尺寸查询。
程序可用 `CSI 1 " q` 将后续文字设为保护，`CSI 0 " q` / `CSI 2 " q` 恢复可擦。
`CSI ? Ps J` 与 `CSI ? Ps K` 只擦可擦文字：Ps 0 从光标到末尾，1 从开头到光标，2 为整页/整行。
普通 ED/EL/ECH 仍可擦除保护文字。SGR 重置不改变保护；光标保存/恢复包含写入保护属性，软/完整重置恢复可擦输出。
程序还可在活动屏用 DECCRA 复制矩形、DECFRA 填充矩形或 DECERA 擦除矩形。DECSERA 只擦除矩形内的可擦文字，
并保留原有文字属性。复制的页号 0 或 1 指活动页。
终端根据实测文本区和单格尺寸应答 `CSI 14 t` 和 `CSI 16 t`，按当前行列数应答 `CSI 18 t`。远端 OSC 52
剪贴板访问默认关闭；要允许远端程序访问本机默认剪贴板，请在 **Settings > Terminal > Allow remote terminal clipboard access**
中开启。远端写入默认剪贴板使用单个 `c` 或空目标，解码文本上限为 64 KiB。远端读取会在对应 Tab 显示 Allow/Deny 提示，只有 Allow 才读取默认剪贴板，Deny、20 秒超时、断开、重试或关闭 Tab 都会取消请求。此开关同时控制 OSC 52 与 OSC 5522 的默认剪贴板访问。普通终端纵向放大时，可用的真实 scrollback 会显示在当前视图上方；没有历史时，
已有输出保持在顶部，新增空行留在底部。调整宽度使双格字符换到下一行时，光标会保留在文字中的位置，后续输出从该位置继续。
`CSI Ps b` 会重复前一个可打印 Unicode 码点，零宽附标不会替换重复目标。控制/转义序列和 REP 本身会结束重复链。
多码点 emoji 只重复其中最后一个可打印码点，不会重放整个字素。
全屏程序的 application-cursor 模式会正确影响 Home 与 End。普通
启用 xterm mouse reporting 的全屏程序可以收到按下、释放、滚轮、拖动和 cell motion，编码按程序选择的
SGR、UTF-8 或传统格式发送。macOS 按住 `Cmd`，Windows/Linux 按住 `Ctrl`，再用左键点击可识别的 URL、Unix 路径或 OSC 8 链接，可优先由 AxSSH 打开。
`Shift` 跳过目标打开并绕过 reporting 进入本地选区。默认使用 **标准 xterm 鼠标路由**：
其它普通点击、释放、拖动和 motion 按 reporting 转发，`Alt`/`Option` 只作为上报的 modifier bit。在
**Settings > Terminal** 开启 **Local selection priority** 后，其它普通左键单击、双击、三击和拖选都留在本地；
按住 `Alt`（macOS 为 `Option`）可将普通鼠标手势交给已启用鼠标上报的 TUI。AxSSH 用这个键切换鼠标路由，
上报时省略它的修饰位，让 TUI 能按普通点击处理。
本地点击不会在释放时补发给远端，因此同一次双击不会同时创建本地和远端选区。
两种模式下滚轮在 reporting 开启时都交给 TUI，`Shift` + 滚轮
滚动本地历史。即使没有 mouse reporting，处于备用屏幕的程序也可通过 alternate-scroll 收到转换为上下方向键的滚轮输入。
例如 tmux 保持 `mouse off`，按 `Ctrl+B`、`Page Up` 进入 copy mode 后，滚轮即可移动其光标；AxSSH 无需按 tmux 程序名做特殊设置。
**设置 > 终端 > 鼠标 > 滚轮时保持光标在行首** 默认关闭。开启后，每个滚轮步先发送上下键，再发送一次无修饰 Home，请求回到目标行首；
多步滚轮重复完整的 `Up/Down + Home` 组合。Home 按当前 application-cursor 模式编码；该行为适用于所有备用屏幕程序，包括编辑器。
最终光标位置由程序的按键绑定决定；此设置不改变键盘输入，也不在本地修改绘制光标的位置。启用鼠标上报的程序仍接收原鼠标事件，不追加 Home。
设置立即生效，并在关闭设置页时保存。
这些鼠标和滚轮规则在主窗口、独立 Terminal 窗口及其分屏中一致生效。
在普通屏幕且没有 reporting 时，直接左键拖选和滚轮由本地处理。
点击未打开可识别目标时，左键双击会按终端核心的标点、空白、宽字符和匹配括号边界选中一个语义词；
选区留在当前 pane。远端程序开启鼠标上报时，可以按住 Shift 双击或三击来选择文字。
既有 copy-on-select 偏好会对语义选区生效。同一短点击序列内第三次左键点击会选中完整的逻辑终端行，
包括软换行 cell；行边界仍由终端核心计算。行选区留在本地，并沿用语义选区相同的 reporting、修饰键、焦点、刷新和复制规则。
终端会有意保持未实现上报无响应：DA3/tertiary device attributes、除状态和光标位置外的 DSR 查询，以及没有对应设备或几何数据时的窗口位置/完整屏幕查询。Telnet 通过 TTYPE 回报 `xterm-256color`，只在协商后发送 NAWS；Serial 是原始字节流，没有 TERM/PTY/NAWS 契约。前台程序通过本地或远端 PTY 控制 Raw Mode，AxSSH 通过对应传输转发终端输入字节。
一次指针手势从按下到释放或 cancel 始终沿用按下时确定的 owner，指针移出 grid 后也不会切换链路。release
上报当时的修饰键状态，cancel 使用最近一次 pointer 状态；高频 motion 每个显示帧只保留最新 cell，并在 release
前刷新最后一帧。alternate-scroll 是终端默认模式，DEC 1007 可显式切换它；它只转换备用屏滚轮，不接管 button 手势。焦点移到另一 pane、
分隔条或其他窗口控件时会清除终端选区；真实字符格 resize 或实际本地滚动会在坐标不再对应同一视口时清除选区。
屏幕输出刷新只更新网格，不取消选区；**Copy** 会按保持不变的选区坐标读取最新 cell。终端上下文菜单会保留选区至
**Copy** 动作完成。reporting 开启时，
标准模式使用 `Shift` + 右键打开本地菜单；本地选区优先模式使用普通右键，`Alt`/`Option` + 右键仍转发远端。
`Ctrl+C` 会向获得键盘焦点的终端发送中断信号。**Edit > Copy**、**Paste** 和 **Select All** 跟随键盘焦点。
焦点在侧栏搜索、已保存连接搜索或其他文本框内时，使用系统文本快捷键，macOS 为 `Cmd+A/C/V`，
Windows 和 Linux 为 `Ctrl+A/C/V`。终端窗格获得焦点时使用终端快捷键。终端 Copy/Paste 默认快捷键在 macOS 上为
`Cmd+C` / `Cmd+V`，在 Windows 和 Linux 上为 `Ctrl+Shift+C` / `Ctrl+Shift+V`，并可在
Settings 中修改；Select All 固定为 macOS `Cmd+A`、其它平台 `Ctrl+Shift+A`。
Windows/Linux 中普通 `Ctrl+A`、`Ctrl+C`、`Ctrl+V` 继续作为终端输入。独立 Terminal
窗口使用相同快捷键。macOS 屏幕菜单跟随当前活动窗口。主/子窗口来回激活、新分离与 Workspace 恢复均保留各自的命令归属。
仅适用于主页面的管理动作在独立窗口中禁用，macOS 应用菜单的 Settings/About 由主窗口承接。
阻塞弹窗期间终端菜单动作禁用。普通非秘密文本字段继续使用原生编辑快捷键和右键菜单；
秘密字段可粘贴但仍不可复制。
在 macOS 按住 `Cmd`，或在 Windows/Linux 按住 `Ctrl`，再用左键点击终端中的 URL、路径或 OSC 8 链接。
按住修饰键会给识别出的完整目标加下划线。由 AxSSH 打开时优先于发给远端程序的鼠标点击，直接显示或经 tmux 显示都适用。
Shift+点击跳过目标打开并按原有 Shift 本地选区规则处理。
松开修饰键或开始文本选择时提示消失。AxSSH 识别 `http://` 和 `https://` URL，并交给本机默认程序；不会自行请求这些 URL。
它也识别以 `/`、`./` 或 `../` 开头的 Unix 远端路径，包括
`/srv/app/main.rs:42:7` 这类诊断位置。点击绝对路径会激活对应 SSH Tab 的 SFTP companion，
下载后打开文件或直接进入目标目录。Shell 尚未上报工作目录时也支持绝对路径。
没有 companion 时，AxSSH 会以该位置作为初始目录新建独立 SFTP Tab，仍执行常规 SSH host-key 与
认证流程。Shell 尚未上报目录时，`./` 或 `../` 路径仍可按当前 SFTP 目录解释并用于目录导航。如果 companion 仍在主机密钥确认、
认证或 browser 启动阶段，路径只保留在该运行时 Tab，正常流程就绪后再处理。
本地 shell 的绝对路径交给本机默认文件应用打开；相对路径依据 shell 上报的本地工作目录解析。
在 Windows 上，本地 shell 通过 OSC 7 上报 `file://localhost/C:/project` 后，AxSSH 可在 `C:/project` 下解析 `./report.md`。

Shell 可以通过 OSC 7（`file://host/path`）上报工作目录。AxSSH 按输出产生时的目录解释路径，滚屏和调整终端宽度后仍能定位。例如在 `/srv/a` 输出 `./error.log`，再切到 `/srv/b`，点击旧路径仍会从 `/srv/a` 下载 `error.log` 后打开；点击目录会在 SFTP 中进入该目录。上报主机需与当前 SSH 连接使用的配置主机匹配。嵌套 SSH 上报的其他主机目录和缺少主机的目录（包括 VS Code 的 `OSC 633;P;Cwd=`）可在右键菜单查看。选择**在 SFTP 中打开目录**可进入当前上报的匹配目录。右键已用于粘贴或由远程应用接管时，请用 **Shift+右键**。

Shell 发送 OSC 133 或 633 的 `A/B/C/D` 标记后，右键点击命令或它的输出，可选择**上一条命令**、**下一条命令**或**选择命令输出**。复制选区会包含视口外仍保留的输出。失败命令在提示符行侧边显示色标。菜单显示退出码，shell 省略退出码时显示 `exit ?`。跳转和选择向每个方向最多查找 4,096 行。单次选择的命令输出须在 1 MiB 以内，按 UTF-8 字节计数，含换行。

程序可通过 OSC 9;4 上报标签页进度。例如运行 `printf '\033]9;4;1;47\007'` 显示 47%，运行 `printf '\033]9;4;0\007'` 清除进度。这些功能由 shell 或程序主动发送的序列驱动。

文字 URL 的识别与打开共用同一范围，中文句号、逗号和引号等行文标点会结束该范围：
`https://www.rfc-editor.org/rfc/rfc9110.html#section-15)。HTTP` 识别出的 URL 截止于 `#section-15`。
支持平衡的 ASCII 括号、IPv6 方括号、Unicode 主机/路径、查询参数及片段；需要在 URL 中使用中文行文
标点时可采用 percent encoding。显式 OSC 8 链接继续使用程序提供的 URI。

OSC 8 可以把文件或目录绑定到任意文字，包括一个符号。下面的命令输出一个指向带空格文件名的链接。

```sh
printf '\033]8;id=report;file:///srv/project/my%%20report.md\033\\↗\033]8;;\033\\\n'
```

按住所用平台的 `Cmd` 或 `Ctrl` 再点击符号，即可由 AxSSH 打开。Shift+点击沿用本地选区规则。
本地终端用系统默认程序打开文档或目录。Windows 本地路径采用 `file:///C:/project/report.md`。
SSH 终端通过匹配当前连接的 SFTP 下载普通文件，完成后用系统默认应用打开本地副本。目录在 SFTP 面板中打开。
可在 **设置 → SFTP → 终端文件链接** 输入临时下载目录的绝对路径，留空则使用 AxSSH 缓存目录。
副本存入专用的 `axssh-terminal-links` 子目录，默认保留 7 天，可设置为 1–365 天。AxSSH 启动及新下载前
按副本下载完成时间清理当前设置目录中到期的副本。缓存上限为 128 份、合计 1 GiB，单份上限为 512 MiB。
对副本的本地修改不会自动上传。URI 省略主机名时沿用输出所在会话。
如果写了主机名，本地终端要求匹配本机名或 `localhost`，SSH 则要求匹配连接主机。
在 SSH 终端中，OSC 7 已标记为其他主机的输出需要在文件 URI 中明确填写当前连接主机。
路径中的空格、`#` 和 `?` 要做百分号编码。可见区域里 `id` 和 URI 相同的链接会一起高亮。

tmux 若未把 OSC 8 转发给 AxSSH，可在远端 `~/.tmux.conf` 加上
`set -as terminal-features ',xterm-256color:hyperlinks'`，然后重新挂接 tmux 客户端。
OSC 8 的绝对文件 URI 自带路径。对于 `src/app.rs:42` 这类普通文本，AxSSH 需要该文字所在字符格有与 SSH 会话匹配的工作目录。
在上述配置下，tmux 3.6a 会丢弃未包装的 OSC 7，备用屏也可能缺少逐字符格目录记录。
启用鼠标上报后，Codex 仍可处理自己的文件引用。若启用了本地选区优先，按住 Alt/Option 再点击可将点击转发给 Codex。

程序可用 OSC 22 设置终端网格内的鼠标指针。运行 `printf '\033]22;crosshair\007'` 切换到十字指针，
运行 `printf '\033]22;\007'` 恢复文本指针。主屏与备用屏分别保留形状。链接悬停和本地拖选时优先显示对应指针。
Slint 无对应样式的形状回退为文本指针。每条序列可设置一个形状。

### 终端图像

Slint 发布版支持 Codex CLI 图片缩略图、侧栏预览和 `/pet` 使用的 [Kitty Graphics Protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/) 子集，包括分片 PNG、原始 RGB/RGBA（含能力查询）、按 ID 保存、直接和虚拟放置及删除。图像只能通过终端字节流提交，文件路径和共享内存模式不开放。[DEC Sixel](https://vt100.net/docs/vt3xx-gp/chapter14.html) 支持方形像素位图、RGB/HLS 索引色、重复指令和透明背景。两种协议的原图上限为 1024 × 1024 像素，单条控制串或组装后的 Kitty 传输上限为 2 MiB，主屏和备用屏各保留最多 16 MiB 图像像素。DA1 暂不声明通用 Sixel 能力。

Slint 发布版的本地 Shell 设置 `TERM_PROGRAM=AxSSH-KittyGraphics` 并保留 `TERM=xterm-256color`。Codex 0.179.0 会从程序标识识别 Kitty Graphics。SSH 会请求传递 `TERM_PROGRAM`。远端未收到时，可在远端 Shell 执行 `TERM_PROGRAM=AxSSH-KittyGraphics codex`。在 tmux 中，Codex 全屏模式需要 tmux 的 `allow-passthrough all` 才会走 Kitty 虚拟放置。AxSSH 在外层接收该包装内的 Kitty Graphics 序列。[Codex 图像能力识别](https://github.com/openai/codex/blob/rust-v0.179.0/codex-rs/tui/src/terminal_capabilities/images.rs)

### 扩展 OSC

| 协议 | AxSSH 支持范围 |
| --- | --- |
| OSC 9 / 99 / 777 | 纯文本桌面通知。在 **设置 > 终端 > 允许终端桌面通知** 中开启。OSC 99 支持标题与正文分片及能力查询。每个标签页每 5 秒最多投递一次，整个应用每 2 秒最多投递一次。macOS 使用已注册的 AxSSH 应用包，并需在系统设置允许通知。Windows 便携运行时沿用后端的 Windows PowerShell 通知身份。 |
| OSC 66 | 单行分数缩放和对齐。文字可按 Unicode 正常占格，也可显式指定 1 或 2 格。 |
| OSC 1337 | 支持单包和分片传入的 PNG/JPEG 行内图片。源图片上限 1024 × 1024 像素，显示上限 32 × 16 格，每个终端含滚动历史最多保留八张。 |
| OSC 5113 | 每次确认接收一个未压缩的普通文件，上限 4 MiB。按文件名保存到本机下载目录，同名文件会拒绝。请求在 90 秒后过期。 |
| OSC 5522 | 支持默认剪贴板的 `text/plain` 和 `text/html`，合计上限 1 MiB。开启**允许远端终端访问剪贴板**后，读取内容仍需逐次确认。格式枚举只返回类型名，写入 HTML 时可同时提交纯文本备选。 |

在 AxSSH 的终端中逐条运行下面的命令。两次通知间隔至少五秒。

```sh
printf '\033]9;AxSSH notification test\007'
printf '\033]99;i=check:d=0;AxSSH\007\033]99;i=check:p=body;Done\007'
printf '\033]777;notify;AxSSH;Done\007'
printf 'Normal \033]66;n=1:d=2;Half size\007 Normal\n'
printf '\033]5522;type=write\007\033]5522;type=wdata:mime=dGV4dC9wbGFpbg==;QXhTU0g=\007\033]5522;type=wdata\007'
```

将剪贴板粘贴到编辑器中，应得到 `AxSSH`。当前目录有小尺寸 PNG 时，可以测试行内显示。

```sh
printf '\033]1337;File=inline=1;width=8;preserveAspectRatio=1:%s\007\n' "$(base64 < small.png | tr -d '\r\n')"
```

在安装了 Kitty `kitten` CLI 的 SSH 会话中运行
`kitten transfer --compress=never small.txt axssh-osc-test.txt`，在提示中选择允许，
检查本机下载目录是否出现该文件。再次发送同名文件应保留原文件。

可选语义高亮使用 regex 规则识别标准日志等级词和有明确上下文的 HTTP 状态码；该功能默认关闭。
`TRACE`、`DEBUG`、`INFO`、`NOTICE`、`INFORMATIONAL` 使用 Information；`WARN`/`WARNING` 使用
Warning；`ERROR`、`FATAL`、`CRITICAL`、`ALERT`、`EMERGENCY` 使用 Error。识别完整 ASCII 单词，
不区分大小写，等级名称依据 [OpenTelemetry 日志等级](https://opentelemetry.io/docs/specs/otel/logs/data-model/#severity-fields)
和 [syslog 等级表](https://www.rfc-editor.org/rfc/rfc5424#section-6.2.1)。
HTTP 状态码可出现在 `HTTP/1.1 200 OK`、`HTTP/2 200` 等响应摘要、Common/Combined 访问日志的
`"GET / HTTP/1.1" 404` 请求字段之后，以及 `http.response.status_code=503`、`http.status_code=503`
或 `http_status=503` 等明确 HTTP 属性中（也支持 `http_status_code`）。`1xx`/`3xx` 使用 Information，
`2xx` 使用 Success，`4xx` 使用 Warning，`5xx` 使用 Error。类别依据
[HTTP 语义](https://www.rfc-editor.org/rfc/rfc9110.html#section-15)，颜色映射由 AxSSH 定义。
裸数字、IP 分段及 `OK`、`connected`、`pending`、`timed out` 等普通状态词不再着色。
识别仅限不超过 512 字节的默认样式 ASCII 文本段，不跨不同样式段或软换行屏幕行拼接。
URL 和路径点击时由 AxSSH 打开，并保持原有前景色；按住平台主修饰键时会短暂显示下划线。
开启语义高亮后，状态颜色默认跟随所选 Terminal 色表，Settings 可分别覆盖各类颜色；
已经指定 ANSI 或真彩色前景的输出不会被语义高亮替换；非默认背景、反色、dim 和 hidden 样式也保留程序样式。
**Settings > Terminal** 的 **Local selection priority** 是可选的本地选区优先交互；标准 xterm
鼠标路由保持默认。**Copy selection on select** 默认关闭。开启后，完成鼠标选区和
**Select All** 会立即复制，直接右击始终粘贴。
默认 **New Server** 快捷键在 macOS 上为 `Cmd+N`，其它平台为 `Ctrl+N`。
File 菜单导入默认使用 `Cmd/Ctrl+Shift+I`，导出所选 Group 或服务器默认使用
`Cmd/Ctrl+Shift+E`。macOS 菜单会把当前配置显示为原生 accelerator；Windows/Linux 的自绘菜单顶栏
仍保留相同快捷键。录制快捷键或处理安全提示时会暂时禁用这些快捷键。

macOS 默认让 Option 输入原生字符、死键和 IME 文本。只有需要将 Option 组合键作为带
Escape 前缀的终端 Meta 输入时，才在 **Settings > Terminal** 开启 **Option acts as Meta**。
Windows/Linux 继续保持 Alt 作为终端 Meta 输入；本地键盘布局的 AltGr 字符则通过文本输入
路径提交。

终端不提供本地撤销历史。macOS 的 `Cmd+Z` 和 `Cmd+Shift+Z` 未分配给应用动作时，不会撤销或重新发送
终端输入；各平台的物理 `Ctrl+Z`、`Ctrl+Y` 仍作为控制输入发送给终端。普通文本字段保留平台标准撤销、
重做快捷键。

macOS 的 Settings 与 About 位于标准 AxSSH 应用菜单，Settings 项会跟随其配置快捷键；
Windows 和 Linux 分别在 Edit
和 Help 菜单中提供 Settings 与 About。Settings 包含 General、Appearance、Terminal、X11、SFTP、
Workspace、Shortcuts 和 About 页面。Shortcuts 页面同时列出可配置快捷键和 Select All、Previous Tab、
Next Tab 等固定的平台快捷键。打开或切回 Settings 时，焦点会自动进入顶部搜索框。
搜索可跨所有页面查找分类名、设置标题和说明，选择结果会打开对应分类。每个分类的详情内容
超过窗口时都可独立滚动。除 renderer 外，修改会立即作用于
当前应用，关闭 Settings Tab 的 `x` 后才会持久化；renderer 只在重启后生效。
Settings Tab 已经打开时再次按其快捷键，只会激活这个单例 Tab。
About 标明 AxSSH 使用 `GPL-3.0-only`，并包含 Slint 标准的可点击署名组件。
About 还提供 **Report a bug**、**Open log folder** 和 **Copy diagnostics**：前者打开 AxSSH
issue tracker，中者打开本机滚动日志目录，后者只复制版本、构建 revision、系统、架构和构建类型。
这些操作不会上传数据。
**Settings > General** 可为 AxSSH 界面选择 **Follow system**、**English**、**Deutsch**、
**Español**、**Français**、**日本語**、**한국어**、**Português (Brasil)**、**Русский**、
**Українська**、**English (United Kingdom)**、**简体中文** 或 **繁體中文**，并负责选择以后
连接时主动记住密码的默认后端。语言设置先成功持久化，
再即时同步到主窗口和独立窗口；保存失败时保持原选择。**Follow system** 在 `zh`、`zh-CN`、
`zh-SG`、`zh-Hans` 下使用简体中文，`zh-TW`、`zh-HK`、`zh-MO`、`zh-Hant` 使用繁体中文。
其它已支持系统 locale 匹配对应内嵌语言，包括法语、西语、德语、日语、韩语和葡萄牙语的地区
变体；葡萄牙语使用巴西版本。未支持语言回退英文。
俄语系统和乌克兰语系统分别选择 **Русский** 与 **Українська**；英国 `en-GB` 使用英式英语，
其它英语地区保留原英文选项。选项按语言及地区版本组织；`uk` 是乌克兰语代码，英国使用 `en-GB`。
AxSSH 会翻译应用自有的
Slint 界面；远端终端内容、用户提供的名称/路径、日志和运行时技术错误详情保持原文。
可在独立的 **Settings > SFTP** 页面配置可选的传输过滤规则、
每个 SFTP 连接上传与下载共享的带宽上限
（0-1024 MiB/s，0 为不限速）以及每 Tab 同时传输数。在 SSH 服务器编辑页勾选
**Use server-specific limits** 后，该服务器的带宽和每 Tab 并发覆盖全局值；
全局同时上传数始终由应用统一控制。策略在新建或重连该服务器的 SFTP worker 时生效，
不会中断已在运行的传输。
常规流式上传与下载默认不限制文件大小，包括把远端文件拖到 Finder。
独立可配置的本地打开快照上限只影响从 SFTP 本地栏打开文件时的缓存复制，不限制这些传输。
**远程编辑文件大小上限（MiB）** 单独控制远端 Edit 的下载和外部保存回传，默认 4 MiB，范围 1–64 MiB。修改后，下一个下载或本地保存检查使用新值，无需重连；已排队的网络操作保留排队时的限制。降低上限会保留已有副本并暂停超限回传，提高后会重新检查。此值不受服务器专属传输策略或“本地文件打开快照”设置影响。

在 **Settings > Appearance** 中，Font family 只修改应用界面字体，不改变 Terminal 字符格度量；Renderer 可为
下一次应用启动选择 **Automatic**、**GPU** 或 **Software**：Automatic 在 macOS 使用 GPU/Skia，在
Windows/Linux 使用 software；GPU 使用 Skia，Software 使用 software renderer。当前进程设置
`SLINT_BACKEND` 时会覆盖这个已保存选择。macOS 的 **Software presentation** 为下一次启动选择 CPU renderer
的呈现路径：**Damage backing store（默认）** 使用 CPU 消耗较低的 `CALayerDelegate` 脏区失效路径，
**Layer images（回退）** 保留独立拥有的 `CGImage` 兼容路径。当前 renderer 不使用 macOS software surface
时会忽略该值；它也不改变
FPS 策略。Display mode 单独选择 **Follow system**、**Light** 或 **Dark**；Color palette 单独选择
**AxSSH**、**Solarized**、**Arctic**、**Tokyo**、**Ember**、**Forest** 或 **Custom**，因此
所有固定配色都能同时用于浅色和深色。Arctic 偏冷色技术感，Tokyo 偏夜间，Ember 偏暖色，
Forest 使用绿色高对比。在 Dark 模式中，所有配色共用 axshell 的高饱和 ANSI-16 色，同时保留
各自的终端背景、默认前景和选区色；Light 模式保留可读的浅色 ANSI 色表。Custom 会展开
Light/Dark 两套语义色。即时预览和持久化时，
无效十六进制值或会让文字、必要边框、焦点/状态及终端文字看不清的颜色，会回退到对应明暗侧的
可读默认。

**Compact terminal rendering** 默认开启，会移除多余的 run 包装和默认背景 item；只在对照旧 item 树时关闭。
**Cache unchanged terminal rows** 默认关闭；在 GPU/Skia 下可复用静态行图层，但会增加图形内存，Software
模式没有等价缓存。两个选项都会立即预览，并在关闭 Settings Tab 时持久化。

同一 RENDERING 分组中的 **Focused refresh rate** 和 **Unfocused refresh rate** 用帧率设置所有 renderer 的终端呈现
上限，范围为 1-120 FPS；聚焦窗格默认 60 FPS，可见但未聚焦窗格默认 4 FPS。non-software 聚焦终端的持续输出仍按
16/33/50 ms 自适应，更低的设置值会进一步限制这些阶段。Software 按配置的聚焦帧率呈现，不采用持续输出降档。
每轮聚焦输出都会短暂等待相邻重绘片段和光标复位：静默窗口最多约 16.7 ms，从本轮首段起的合并预算最多约
33.3 ms；配置更高帧率时两个窗口都会缩短。配置帧率仍作为上限，持续无静默输出在默认合并预算下可能接近
30 FPS。其它 UI 刷新在下一输出帧就绪前保留已准入的终端画面；UI 处理较慢时保留最新已准入帧。
更长的分段间隔仍可能暴露中间位置，完整原子更新需要应用使用同步输出。
AxSSH 原生窗口失去激活时，该窗口内所有可见 pane（包括最后保持焦点的 pane）都会使用 Unfocused 刷新上限。隐藏 Tab 不发布终端帧，parser 应答、错误、
断开和 shutdown 仍立即处理。修改会即时预览，并在关闭 Settings Tab 时持久化。

**Settings > Terminal** 中的 **Software block rows** 控制 macOS CPU 路径中终端 pane 的 presentation block 高度，
范围为 1-16 个终端行，默认 4 行。backend 会按实测行高的倍数对 pane 的 presentation 边界对齐；sidebar 和 tab 区域
继续使用 fallback presentation grid。这只是呈现提示，不限制 FPS，也不改变终端内容、输入或 Slint 行 model。修改会即时
预览，并在关闭 Settings Tab 时持久化。

同一 RENDERING 分组中的 **Blink terminal cursor** 默认开启。关闭后，聚焦终端的光标会持续显示，不会改变终端自身的
cursor visibility、IME 输入或选区行为。修改会即时预览，并在关闭 Settings Tab 时持久化。

**Settings > Terminal** 独立控制 Terminal 字体、字号、行高、software presentation block 行数、文字亮度、
粗体亮 ANSI 色、可选语义高亮、
scrollback、鼠标行为以及平台相关的 Option-as-Meta。文字亮度范围为 60%-120%，步长 5%，默认
100%；100% 会逐值保留解析后的 ANSI/256/真彩色前景。渲染先解析程序颜色和反色状态，再选择已启用的
语义前景，最后只对可见文字应用一次亮度调整；`dim` 也合并在这一次最终调整中。背景、选区和光标不调整。
启用语义高亮后，Success、Information、Warning 与 Error 都可填入不透明
`#RRGGBB`；留空时跟随当前 Terminal 色表。URL/路径目标不提供颜色设置，因为提示只使用交互时的
下划线。两个字体列表都先显示软件自带字体，
再显示自动发现的系统等宽字体。AxSSH 实测所选 Terminal 字体的字符格 advance；不等宽时使用
JetBrains Mono 绘制网格，不改写保存的选择。缺失的汉字优先使用自带 Maple Mono NF CN；
方向与换行箭头、`↳`、`⎿` 等树状输出连接符、盲文动画，以及部分按键符号的单格文字形态由 AxSSH 绘制，
并保留程序输出的 ANSI 前景色和复制的原始字符。盲文按字符编码绘出圆点，八点全亮的 `⣿` 仍保留点间间隙。U+2800 显示为空白格。
其他文字符号（包括 `ℹ` 和 `ⓘ`）使用 Iosevka Term，缺字时继续回退到自动发现的系统等宽字体及平台字体。
显式 emoji 序列及默认 emoji 保持 emoji 呈现。`◾ ◽` 默认显示为 emoji。在各自后面加上 U+FE0E（`◾︎ ◽︎`），可以请求使用终端前景色绘制的单色字形。
恢复已有终端或重试终端时也会自动初始化相同的字体回退。

``、`` 和 `` 等超出字体声明宽度的 Nerd Font 图标，使用内置 Maple Mono NF CN 的字形等比缩放并居中到一格。
随程序提供的回退字体补齐 231 个图标，使覆盖范围达到 Nerd Fonts v3.5.1 目录的全部 10,617 个码点。
打开终端时会自动加载该字体，这 231 个图标在普通和粗体文字中均使用常规字形。
相邻文字仍按原列显示，复制保留原字符。

旧式计算机图形中的六分块、斜线拼块、细分块和七段数字使用内置 Iosevka Term。
macOS 自带的 zsh 在命令编辑时可能把这些字符回显为反白的 `<0001fb00>` 等码位。
在使用 UTF-8 的 zsh 中运行下面的命令，可以查看程序输出中的实际字形。

```zsh
printf '%b\n' '\U0001FB00 \U0001FB40 \U0001FB70 \U0001FB80 \U0001FBF0'
```

基础箭头 `← ↑ → ↓ ↔ ↕` 的箭杆等长。长箭头 `⟵ ⟶ ⟷ ⟸ ⟹ ⟺`、开口循环箭头 `⟳ ⟲` 和弯折箭头 `⤴ ⤵` 都各占一格。
在常规字号下，这些箭头与 `➜ ➝ ➞ ➟ ➠ ➧ ➨` 的字形在不同终端字体中保持一致。

按键符号 `⌘ ⌃ ⌥ ⇧ ⇪`、`↵ ⏎ ⌤`、`⎋ ⌫ ⌦` 和 `␣ ⎵` 各有独立的单格轮廓。
`⌨` 显示单色键盘，添加 U+FE0F（`⌨️`）可请求 emoji 字形。

`• ◦ ● ○ ◉ ◎ ◌ ◍ ◯ ⦿ ⏺`、部分填充的圆形（`◐ ◑ ◒ ◓ ◔ ◕`）和象限圆（`◴ ◵ ◶ ◷`）由 AxSSH 在各自的字符格里居中绘制。实心 `•` 和空心 `◦` 的外径相同，约占字符格绘制宽度的 60%。
方向箭头、换行箭头、`↳`、`⎿`、盲文动画及 `⌘`、`⌃` 也采用字符格路径，因此换终端字体后位置和线条仍一致。形状与 ANSI 前景色继续跟随程序输出。

`👩‍💻`、`👋🏽` 和 `🇨🇳` 等组合 emoji 占两格，并作为一个字形复制。键帽和 emoji 呈现选择符可将字素扩为两格。
行尾扩宽时，若已启用自动换行且下一行有足够空间，整簇会换到下一行。无法扩宽时保留原占格。东亚模糊宽度字符按窄字符处理。
希伯来文或阿拉伯文与拉丁文、数字混排时，终端根据文本确定段落方向和各字形的视觉位置。光标与指针跟随显示位置。
选区可分成多个视觉片段，复制仍按逻辑格顺序保留网格中的原始 Unicode 文本。
阿拉伯文、孟加拉文、天城文、古吉拉特文（Gujarati）和古木基文（Gurmukhi）相邻字符的字体属性与闪烁模式一致时，可以跨 ANSI 前景色连续成形。
其中的终端标点按原文字面呈现。块光标位于成形段内时保留连写字形，只重绘光标覆盖的部分。
天城文、孟加拉文和古吉拉特文 virama 连字会按一个字素复制，选区选中其任一占格时都保留完整原文。
细线、粗线、粗细混合、双线、单双混合、圆角和虚线盒线均沿终端网格绘制，拐角和交叉点在不同行及 ANSI 样式之间对齐。虚线保留规则间隔。
块字符和 Powerline 分隔符也按字符格几何绘制。普通文字按实际字体的排字宽度
分配绘制范围，使宽回退字形不被较窄的逻辑格裁掉。终端程序仍按原有逻辑格寻址。

**Settings > X11** 控制当前平台的本机 X server provider、首个 X11 application 时启动和显式的
loopback-only no-auth 兼容模式。已知 provider 的检测位置会以只读方式显示；应用路径只在 Custom
时可提供，且必须指向可执行文件。这些设置都不是秘密；X11 cookie 仍只短暂存在且永不保存。

## 本地数据与凭据

AxSSH 把 profile、非敏感 Group 名称和设置写入平台应用配置目录中的版本化
`sessions.json`。Linux 默认会解析到 `~/.config/ax_ssh/sessions.json`，同时遵守
`XDG_CONFIG_HOME`；macOS 和 Windows 使用各自的标准应用目录。每个 profile 明确包含一份
SSH、Telnet 或 Serial 配置；只有 SSH 可以
包含已确认的主机密钥指纹、私钥路径、指向已记住密码后端的非敏感引用，以及非敏感的逐服务器 X11
forwarding 方式；X11 cookie 永远不会保存。Serial 可以保存
用于稳定匹配的非敏感 USB 身份元数据。profile 不包含密码、保险库口令、私钥 passphrase、
私钥内容、终端输出或运行中的进程状态。

只有选择 **System credential store** 才会通过 macOS Keychain、Windows Credential
Manager 或 Unix Secret Service 保存密码。默认后端为 **Encrypted application vault**，应用会在
配置目录中为每个 profile 保存一个私有加密记录。保险库口令留空时，随机解锁密钥保存在系统凭据后端且不会显示；用户输入的保险库口令不会保存。系统可能请求授权；旧本地解锁文件仅在受保护后端保存成功后删除，迁移失败时保留源文件并报告错误。每日日志单独写入
平台本地应用数据目录的 `logs` 子目录，最多保留 15 个文件。`RUST_LOG` 可以覆盖默认的
`ax_ssh=info,russh=warn` 过滤规则。凭据和终端内容不得写入日志；运行日志仍可能包含 host、
port、session ID 或主机指纹等连接元数据，附加到 issue 前应先检查。

管理单台服务器的密码时，打开其编辑页，查看 **Authentication > Saved password**
（身份验证 > 已保存密码）。这里显示 profile 引用的保存后端，不读取密码内容。点击
**Clear saved password**（清除已保存密码），再确认 **Clear**（清除），立即删除该后端中的
密码并清空保存引用；应用保险库的受保护自动解锁条目及旧本地解锁文件也会一并删除。取消确认则保留密码。
其他未保存的编辑、已信任主机密钥、私钥文件和已连接终端会保留。profile 写入失败时会恢复
删除的凭据。输入新密码并勾选 **Save password (optional)** 可以重新保存。系统中手工删除的
条目会在下次连接时发现；编辑页状态来自 profile 引用，不是对凭据库进行枚举。

系统密码条目使用 service `com.axsoft.ax_ssh` 和 account `session:<profile UUID>`，
不依赖服务器名称或连接地址。macOS 可打开“钥匙串访问”搜索该 service，再查看 account，
与 `sessions.json` 中对应 profile 的 `id` 匹配。默认应用保险库位于应用配置目录的
`credentials/<UUID>.json`；自动解锁密钥使用同一 service 的系统 account `vault-unlock:<UUID>`。
旧本地 `credentials/<UUID>.unlock` 文件会迁移到该受保护条目，保存成功后才删除源文件；
既有系统条目继续有效。AxSSH 不会枚举或清理失去引用的系统条目。手工移除 UUID 或凭据引用前，应先在
编辑页清除密码；只修改 JSON 不会触发凭据删除。

已连接的终端可以合法地长时间没有 shell 输出。AxSSH 使用 SSH 传输层的 keepalive 和
inactivity 策略，而不是 shell 输出计时器，来判断连接何时不再存活。

## 当前限制

SFTP 外部编辑大小上限在 Settings > SFTP 中配置（默认 4 MiB，范围 1–64 MiB）；超过所设上限的文件使用常规下载、系统编辑、上传。远端变化采用 size/mtime 乐观检查，当前不提供三方合并或跨进程编辑恢复。后台下载/上传支持多文件和目录；文件读取不在 UI 线程执行。
Serial 的端口可见性、权限和参数支持取决于目标操作系统与硬件；Telnet 不提供加密或自动登录。
主动点击 Disconnect 或关闭 Tab 不会触发自动重连。非主动断开会保留 Tab 和终端滚动内容，显示当前倒计时并为每次尝试创建新的 worker。没有可读取凭据的密码 SSH 会停在认证输入；encrypted-vault 需要解锁；未知或变更主机密钥始终进入既有明确确认流程。达到次数上限后 Tab 保持打开并提示手动恢复。AxSSH 同时读取平台用户的 OpenSSH `~/.ssh/known_hosts`（Windows 使用对应用户路径），支持别名、非默认端口、hashed host、多个密钥和 `@revoked`。有效且未撤销的匹配可直接进入认证；变更密钥仍需确认，撤销密钥始终拒绝。明确确认后，观察到的公钥会以原子方式追加到共享文件，不替换其它记录；读取失败和坏行只会收窄信任，普通确认按钮不能绕过撤销记录。

## 终端 agent 的剪贴板图片与语音

粘贴会报告系统剪贴板错误。文本继续走已有 bracketed paste 路径，上限 4 MiB。剪贴板有图片时，后台编码 PNG（最多 4096 × 4096 像素、16 MiB）；SSH 终端通过同一认证连接的独立 SFTP 通道上传，成功后插入远端路径。本地 Shell 插入本机临时路径；Telnet/Serial 明确提示不支持图片附件。服务器须启用 SFTP。图片通过文件路径作为附件传入。CLI 需要支持粘贴图片路径或如 `codex -i <路径>` 的图片参数；插入路径不保证所有 CLI 都自动识别附件。

Unix 的附件目录/文件权限为 `0700`/`0600`；Windows 继承用户临时目录 ACL。每个会话最多 32 个附件，关闭时删除自己创建的文件。断网后的远端清理属于尽力而为，远端 home 中可能残留 `.axssh-attachment-*`。OSC 52 仍只传文本、默认关闭且每次读取需要确认；读写都限制 64 KiB，关闭设置立即撤销待确认请求。

在 **设置 > 终端 > 麦克风** 保存远端采样率和声道数，点击 **保存音频设置** 后，新 SSH 连接使用保存的格式。远端采用有符号 16-bit little-endian PCM，支持 8/16/22.05/24/32/44.1/48/96/192 kHz 与 1/2/4/6/8 声道，默认 48 kHz 双声道。优先匹配硬件格式，否则后台转换；单声道平均设备各声道，更多输出声道重复已有声道。

直接使用 CLI 自身的录音操作。本地 Shell 程序通过操作系统原生音频接口录音；Linux SSH 终端在认证后准备独立 PulseAudio/pipewire-pulse 音源，监听连接到该音源的标准录音流。非暂停录音流出现时才采集本机麦克风，所有录音流关闭或暂停后停止采集。此流程不识别 CLI 名称、命令或终端文本。终端不保留手动麦克风/转写按钮或转写面板；语音识别由 CLI 处理，无需给 AxSSH 配置 whisper-cli 或语音模型。[PulseAudio 录音 API](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/def.h)

远端 Linux 用户需要运行中的 PulseAudio 或 pipewire-pulse、`pactl` 与 `module-pipe-source`，AxSSH 不自动安装。私有 FIFO 和独立认证 SSH 通道负责 PCM；应用向 shell 请求 `PULSE_SOURCE`，同时临时选为该用户默认输入，兼容拒绝环境变量请求的服务器。默认输入回退会影响该远端用户使用默认输入的其他应用。指定其他音源或直读硬件的程序不会接入；ALSA 的 `default` 必须路由到 Pulse/PipeWire。音频服务不可用时普通 SSH 终端仍可使用；开始录音后发生的错误通过连接状态反馈，修复权限或设备问题后重新连接以准备新音源。[PipeWire pipe source](https://pipewire.pages.freedesktop.org/pipewire/page_pulse_module_pipe_source.html)、[PulseAudio FAQ](https://wiki.freedesktop.org/www/Software/PulseAudio/FAQ/)

AxSSH 同时只允许一个音频桥接持有本机麦克风。空闲终端不请求录音权限、不打开设备。关闭、断开或重试会停止桥接，卸载自有模块、删除 FIFO；仅当默认输入仍指向本桥接时恢复旧值，保留外部修改。硬崩溃或连接丢失可能留下需手动清理的远端资源。

macOS 请运行打包 `.app`，在 CLI 开始录音后按系统提示授权；拒绝后在 **隐私与安全性 > 麦克风** 中启用 AxSSH。Windows 需开启桌面应用麦克风访问；Linux 需有可用本机 ALSA 输入。远端 CLI 仍需支持对应的系统音频接口。

验收时检查主/独立窗口空闲时均无媒体行；用标准录音客户端打开、暂停、恢复和关闭生成的音源。验证单/双声道、较高采样率、权限拒绝及采集/上传中断线；关闭会话后确认自有音源/FIFO 删除且保留外部默认输入修改。Windows/Linux 原生 CI、真实设备和远端服务仍需验收。
