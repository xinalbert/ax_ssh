# 当前项目环境状态

## 项目类型

- 根目录：`<repo-root>`；独立 Rust 2024/Slint 桌面应用，Cargo package 为 `ax_ssh`。
- 当前范围：终端协议 base 与 P1 的 CI 修复。终端网格和解析器使用锁定版本的本地补丁。

## 运行环境

- MSRV 为 Rust 1.92.0，edition 2024；Cargo.lock 是可复现依赖来源。
- 锁定 Slint 1.18.1、Tokio 1.54.2、russh 0.66.2、RSA 0.10.0、curve25519-dalek 5.1.0、russh-sftp 4.0.0、notify 9.0.0、rubato 5.1.1、rand 0.10.5 和 uuid 1.29.3。CPAL 0.17.3 支持 macOS 11。
- 应用和桌面 crate 复用锁定的 Jiff 1.1.1 处理时间显示和崩溃日志。Windows 系统时区解析使用 Jiff 的平台时区数据库。
- Alacritty 0.26.0 和 VTE 0.15.0 经 `[patch.crates-io]` 解析到 `vendor/alacritty_terminal/` 与 `vendor/vte/`，Unicode 宽度库锁定 0.2.3。
- 终端双向布局直接使用锁文件中已有的 `unicode-bidi 0.3.18` 与 `icu_properties 2.4.0`，后者启用 `unicode_bidi` 适配并提供 Unicode 18 数据。
- `crates/axssh-app/build.rs` 编译 `crates/axssh-app/ui/app.slint`，生成类型只在 `crates/axssh-app/src/app.rs` 声明。
- 2026-11-30 本机 macOS ARM64，默认 Rust/Cargo 1.99.0、Python 3.14.6。另装 Rust 1.100.1 以复现 CI 的稳定版诊断，并保留 Rust 1.92.0 供 MSRV 检查。
- 默认工具链安装 `aarch64-apple-darwin`、`aarch64-unknown-linux-gnu` 和 `x86_64-pc-windows-msvc`。Rust 1.100.1 安装 macOS ARM64、Intel 与 Windows x64 target。Windows 交叉编译使用本机缓存的 SDK/CRT 与 cargo-xwin。

## 测试环境

- Rust 内置测试，SSH/SFTP 使用显式信任的隔离 loopback peer、注入凭据和临时目录；不连接用户服务器或真实 keyring。
- CI 对 Windows x86_64/ARM64、Linux x86_64/ARM64、macOS ARM64/Intel 执行 target check、严格 all-target Clippy 和 build；仅原生 target 运行测试。
- 终端协议与平台验证结果见[实施记录](../project-implementation-tracker/current.md)。Windows 原生输入与 ConPTY、Linux 原生呈现及真实 SSH 需要对应运行环境。

## 关键命令

```bash
cargo fmt --all -- --check
cargo check --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
python3 scripts/check_repository.py
git diff --check
```

- CI 按 target 使用 `cargo check --workspace --locked --target <TARGET>` 和 `cargo clippy --workspace --all-targets --locked --target <TARGET> -- -D warnings`。
- 更多开发、翻译、图标和发布 helper 命令见[开发说明](../development.zh.md)。

## 外部依赖

- macOS 编译需 Apple SDK；Windows/Linux 验证需相应 SDK、C 工具链和系统库。
- Linux 使用 Fontconfig、XKB、ALSA 开发包，具体安装命令由 CI 和开发说明维护。
- 2026-12-17 核对 RustSec 公告库提交 `34c4348eb368207fb6b5322181ae126a39881ce6` 并扫描当前锁文件。未命中已知漏洞或撤回版本，保留 7 条传递依赖停止维护告警。依赖链见[实施记录](../project-implementation-tracker/changes/2026/12.md)。
- [历史环境快照](history-before-2026-10-20.md)仅用于追溯；环境变化追加到 [changes.md](changes.md)。

## 证据文件

- `Cargo.toml`、`Cargo.lock`、`crates/axssh-desktop/Cargo.toml`、`crates/axssh-desktop/build.rs`、`.github/workflows/ci.yml`、`AGENTS.md` 和本机 `rustup show` / `rustc -Vv` / `cargo -V` / `python3 --version`。

## 最后确认时间

- 2026-11-30：复核默认工具链和 CI 复现工具链、锁文件与公告库快照。
