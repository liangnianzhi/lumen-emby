# 构建与发布

## 已验证环境

| 项 | 值 |
| --- | --- |
| 源码包 | <code>lumen-emby</code> / <code>lumen</code> v0.1.0，edition 2021 |
| <code>Cargo.toml</code> 声明 | <code>rust-version = "1.80"</code> |
| 本次实际编译测试 | <code>rustc 1.100.1 (20ddd0171 2026-11-25)</code>，Cargo stable |
| 本次实际产物 | <code>x86_64-pc-windows-gnu</code> 的 debug 与 release |
| release 耗时 | 依赖与 crate 共约 36 秒（本机、已下载依赖） |

建议直接使用当前 stable Rust；版本低于本次验证版本但满足依赖 MSRV 的组合没有逐一实测。<code>Cargo.lock</code> 已提交，构建和 CI 都使用 <code>--locked</code> 保证可复现。

## 依赖

- Rust stable 工具链（rustup 安装）。
- 系统 C 编译器/链接器：rusqlite 的 <code>bundled</code> 特性会从源码编译 SQLite。
- 可选运行时：<code>ffmpeg</code> 与 <code>ffprobe</code>。不安装不影响直接播放；安装后才有媒体探测与 HLS 转码。仓库不分发 FFmpeg 二进制，也不改变其许可证。

Rust 依赖包括 axum/tokio（HTTP）、rusqlite bundled（SQLite）、pbkdf2/hmac/sha2/subtle/rand（密码与令牌）、blake3（稳定 ID）、roxmltree（NFO）、tokio-util（文件流）等，全部由 Cargo.lock 固定。

## Windows

推荐使用默认的 MSVC 工具链：安装 [rustup](https://rustup.rs/) 与 Visual Studio Build Tools 的“使用 C++ 的桌面开发”工作负载，然后：

~~~powershell
rustup default stable
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1
~~~

脚本执行 <code>cargo build --release --locked</code>，把产物复制为 <code>dist\lumen.exe</code> 并打印字节数。传入 <code>-Target x86_64-pc-windows-gnu</code> 可构建 GNU 目标，但需要你自行提供可用的链接器环境；<code>-NoPackage</code> 只构建不复制。

本次会话的特殊情况：宿主没有 <code>link.exe</code>，所以本地验证使用 rustup 的 <code>stable-x86_64-pc-windows-gnu</code> 加 llvm-mingw 20261215 的 <code>x86_64-w64-mingw32-gcc.exe</code>，并以 <code>CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER</code> 指定。这是开发机的替代路径，普通用户不需要。用 <code>llvm-objdump -p</code> 检查 release 产物只导入 Windows 系统 DLL/UCRT API 集（KERNEL32、ntdll、ws2_32、bcrypt、ADVAPI32 等），不依赖 libgcc/llvm-mingw 的运行库 DLL。

## Linux / macOS

Debian/Ubuntu 准备：

~~~bash
sudo apt-get update
sudo apt-get install -y build-essential curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
chmod +x scripts/build-unix.sh
./scripts/build-unix.sh
~~~

脚本执行 release 构建，将 <code>target/release/lumen</code> 复制为 <code>dist/lumen-&lt;os&gt;-&lt;arch&gt;</code>。macOS 需要 Xcode Command Line Tools。macOS/Linux 的实际构建由 CI 配置覆盖，但本次 Windows 会话未本地执行它们。

## 直接使用 Cargo

~~~bash
cargo build --release --locked
cargo test --locked --lib
./target/release/lumen
~~~

可选环境：<code>LUMEN_FFMPEG=/path/to/ffmpeg</code>、<code>LUMEN_FFPROBE=/path/to/ffprobe</code>。所有运行配置都是环境变量，见 README。

## 发布配置

<code>Cargo.toml</code> 的 <code>[profile.release]</code> 面向小体积：<code>opt-level = "z"</code>、<code>lto = "fat"</code>、<code>codegen-units = 1</code>、<code>panic = "abort"</code>、<code>strip = "symbols"</code>、<code>debug = false</code>、<code>incremental = false</code>。代价是 release 链接较慢，且 panic 不带栈展开；调试时请用 debug 构建。

## GitHub Actions

- <code>.github/workflows/ci.yml</code>：在 Ubuntu / Windows / macOS 跑 <code>cargo test --locked --lib</code>；另一个 Ubuntu 作业安装 ffmpeg、生成真实夹具、构建服务并运行 <code>node tests/e2e.mjs</code>，失败时上传服务日志。
- <code>.github/workflows/release.yml</code>：<code>v*</code> 标签触发（或手动 workflow_dispatch 仅构建产物）。三个 runner 构建 release，把文件重命名为 <code>lumen-windows-x86_64.exe</code>、<code>lumen-linux-x86_64</code>、<code>lumen-macos</code>；<code>publish</code> 作业生成 <code>SHA256SUMS.txt</code> 并创建 GitHub Release。

**证据边界：** 工作流文件已编写并经过人工语法检查，但本次会话只有 GitHub MCP 文件接口，没有执行或观察 Actions runner 的权限。不能把“已配置 CI”写成“CI 已通过”。第一次实际运行后请把结果、runner 平台问题与修正记录到 HANDOFF。
