# OSC 兼容性实施计划

目标 ID 为 `20261127-terminal-protocol-base`。各阶段沿用 [当前实施记录](../../current.md) 的状态。

## 已有能力

| 优先级 | 条目 | 当前范围 |
| --- | --- | --- |
| P0 | OSC 通用解析 | 七位 `ESC ]`、BEL/ST、分片、取消、96 KiB 与 16 参数上限。原始八位 C1 另行跟踪。 |
| P1 | OSC 0/2、8、10/11、52 | 标签页标题、网页与会话文件链接、前景与背景 RGB 查询、需授权的系统文本剪贴板。 |
| P2 | OSC 4/104、7、9;4、133 | 调色板、历史工作目录与 SFTP、标签页进度、命令跳转与输出复制。 |
| P3 | OSC 633 | 已支持 A/B/C/D 及目录展示。E 命令文本和 nonce 校验以真实 VS Code 兼容需求决定。 |

各序列的完整边界见 [Base 协议矩阵](../base/plan.md#osc-子项差异与常见扩展)。

## 实施顺序

| 步骤 | 优先级 | 范围 | 验收条件 |
| --- | --- | --- | --- |
| OSC3 | P2 试点 | OSC 22 基本设置与恢复。复用 VTE 的形状名解析，将合适的形状随现有快照交给 Slint。两个屏幕各自维护形状。 | BEL/ST、分片、无效形状、切屏、RIS、重连及仅改变指针的增量快照。链接高亮和本地拖选优先，鼠标按键继续按现有逻辑上报。 |
| OSC4 | P2 | 桌面通知。先实现 iTerm2 `9;消息` 和 rxvt `777;notify;标题;正文`，再实现 kitty OSC 99 的标题与正文子集。 | 同一输入流正确区分通知和 `9;4` 进度，保持其他已知 ConEmu `9;n` 子命令的含义。确认各平台的应用身份、权限与显示行为。 |
| OSC5 | P3 | OSC 66。先核对固定网格中缩放段的占格、硬换行、软重排与复制语义，再决定支持的倍率和占格参数。 | 以真实应用输出和固定网格测试覆盖 CJK、组合字符、Bidi、选区、光标、滚动与三平台呈现。 |
| OSC6 | P3 | iTerm2 `1337;File` 行内图片。先定义尺寸与内存预算、格内锚点、历史淘汰及分片生命周期。 | 校验截断、超限、损坏、不同会话的分片、滚屏、缩放、替代显示与历史清理。文件下载独立评估。 |
| OSC7 | P3 | kitty OSC 5113。以现有 SFTP 为 SSH 上的对照，只有确认终端内传输场景后才确定实现范围。 | 以发送和接收分别验证目标范围、用户确认、覆盖策略、中断、资源上限、会话隔离与临时文件回收。 |
| OSC8 | P3 | kitty OSC 5522。先按平台列出可读写的 MIME 类型，再评估分片状态和剪贴板归属。 | 验证允许、拒绝、超时、不同会话并发、剪贴板变更、取消和大小限制。已有 OSC 52 行为作为回归基线。 |

## 通知的交付步骤

1. 为 `9;消息` 和 `777;notify;标题;正文` 固定字节样本。终端模型输出有界文本事件，测试分片、终止、无效载荷及其与 `9;4` 的交错。
2. 在应用层加入通知开关，默认关闭。分发前核对发起会话、连接代次与当前权限。对每个会话和全局分别限流。先用测试后端验证关闭、断开、多个会话同时发出通知及后端不可用的行为。消息只存在于运行时。
3. 接入平台通知。macOS 验证打包应用的通知权限和身份。Windows 分别验证打包与便携运行的通知身份。Linux 验证桌面通知服务可用和缺失两种情形。用应用名与会话来源标识通知，并确认权限拒绝与投递失败可诊断。
4. 在相同出口接入 OSC 99 的纯文本标题和正文。按 ID 组装并限制并发组装数量、总长度和超时。能力应答以已交付字段为准。点击回报、动作、图标、声音及替换规则由实际兼容需求决定。

协议来源：[kitty 指针形状](https://sw.kovidgoyal.net/kitty/pointer-shapes/) · [iTerm2 通知](https://iterm2.com/documentation-escape-codes.html) · [WezTerm OSC 表](https://wezterm.org/escape-sequences.html#operating-system-command-sequences) · [kitty 通知](https://sw.kovidgoyal.net/kitty/desktop-notifications/) · [kitty 文本尺寸](https://sw.kovidgoyal.net/kitty/text-sizing-protocol/) · [iTerm2 图片](https://iterm2.com/documentation-images.html) · [kitty 文件传输](https://sw.kovidgoyal.net/kitty/file-transfer-protocol/) · [kitty 剪贴板](https://sw.kovidgoyal.net/kitty/clipboard/)
