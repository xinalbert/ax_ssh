[English](development.md) · [文档索引](README.zh.md)

# 开发说明

## 环境要求

使用 Rust 1.95.0 或更高版本。egui 和 eframe 锁定为 0.38.1。在 Ubuntu 上安装
`build-essential cmake pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0 libasound2-dev`；
macOS 使用 Xcode 命令行工具；Windows 使用相应架构的 MSVC 工具链。

## 运行桌面应用

```bash
cargo run --locked
sh scripts/run-macos.sh --build-only  # 仅 macOS，打包 AxSSH.app
```

默认入口及正式打包均使用 egui 的 `ax_ssh`。去掉 `--build-only` 会启动生成的 macOS 应用。
应用使用 eframe 的 wgpu 渲染器。

### 开发版截图接口

在 macOS 或 Linux 上，用 `AXSSH_DEV_SCREENSHOT=1` 启动开发构建。
AxSSH 会在启动终端中打印私有 Unix 套接字的路径。

```sh
AXSSH_DEV_SCREENSHOT=1 cargo run --locked
```

另开一个终端，将 `socket` 设为启动时打印的路径，然后请求 PNG。

```sh
socket='/path/from/launch/output/capture.sock'
umask 077
curl --fail --show-error --silent --unix-socket "$socket" \
  http://localhost/screenshot.png --output axssh.png
```

PNG 包含主窗口的完整渲染区域，包括标签页、侧栏、终端窗格及 egui 弹窗。
加上 `?window=1` 可截取第一个独立窗口，`?window=2` 对应第二个，依此类推。
系统绘制的窗口装饰和 macOS 系统菜单栏在渲染区域之外。窗口最小化后请先恢复，再请求截图。
套接字仅供启动 AxSSH 的用户访问，正式构建不包含此接口。

## 验证边界

```bash
cargo fmt --all -- --check
cargo check --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo tree --workspace --locked --offline -e normal,build,dev --prefix none
python3 scripts/check_repository.py
python3 scripts/generate_system_icons.py --check
```

CI 对发布目标分别执行编译和 Clippy，在目标匹配的 runner 上运行测试。发布前用正式包验证
启动、退出、配置恢复、本地 Shell、真实 SSH/SFTP 和原生输入；由用户确认视觉效果。
Cargo 依赖图不得包含 Slint 或其构建依赖。

## 界面翻译

Fluent 消息位于 `translations/<locale>/egui.ftl`。新增语言时添加 `language.json`，
并在 `app/i18n.rs` 注册目录。应用测试核对完整消息目录、变量、回退与字体覆盖。
详见[翻译说明](../translations/README.zh.md)。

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
Visual Studio 开发环境，为 AWS-LC 选择 LLVM `clang-cl`，并设置 LLVM/libclang 与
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

「关于」可以打开日志目录并复制公开的构建信息。报告崩溃时附上相应时段的日志，
提交前删除私人路径或内容。更多边界见[架构说明](architecture.zh.md)。
