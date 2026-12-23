# Lumen 构建指南（v0.5.1）

Lumen v0.5 是单个 Rust 可执行文件：中文网页 HTML/CSS/JS（含链接目录、观看后回收/音乐网关和 v0.5 存储/转存管理模块）在编译时嵌入，SQLite 通过 bundled 特性编译，HTTPS 客户端使用 rustls。新增 `sha1` 用于官方上传摘要，OpenList 与 115 适配均在进程内。**运行和构建 Lumen 本体都不需要 FFmpeg、FFprobe、Node.js 或 Python。** 只有生成测试媒体素材时才另需 FFmpeg 与 Python 标准库。

## 1. 前置条件

- Rust 稳定工具链，项目 Cargo.toml 声明 rust-version = 1.80；本次本地实测使用较新的 stable 工具链。
- 一个可用的 C 编译器和系统链接器。Windows 推荐 MSVC Build Tools 的“使用 C++ 的桌面开发”；Linux 安装 build-essential（gcc、make、libc 头文件）；macOS 安装 Xcode Command Line Tools。
- Git 仅用于克隆仓库；也可以下载源码压缩包。运行时不需要 Git。
- 不需要单独安装 SQLite、OpenSSL 开发包、Node 或媒体工具。若选择 GNU Windows 工具链，见下方特殊说明。

## 2. 标准构建

~~~bash
git clone https://github.com/liangnianzhi/lumen-emby.git
cd lumen-emby
cargo build --release --locked
~~~

产物位置：

- Windows：target/release/lumen.exe
- Linux/macOS：target/release/lumen

直接运行产物即可，例如 Windows PowerShell 中 <code>.\target\release\lumen.exe</code>，Linux/macOS 中 <code>./target/release/lumen</code>。默认监听 0.0.0.0:8096，在 data/ 建立数据。端口、数据目录、本地用户名和种子媒体目录可通过环境变量调整，见 README 与自动化指南。

开发构建：<code>cargo build --locked</code> 得到 target/debug/lumen(.exe)，体积与内存占用明显大于 release，仅用于开发和测试。不要用 debug 数字代表产品占用。

## 3. 项目构建脚本

Windows PowerShell（在仓库根目录执行）：

~~~powershell
./scripts/build-windows.ps1
./scripts/build-windows.ps1 -Target x86_64-pc-windows-gnu
./scripts/build-windows.ps1 -NoPackage
~~~

脚本执行 <code>cargo build --release --locked</code>，检查二进制存在，然后把产物复制到 dist/：默认 dist/lumen.exe；指定 Target 时 dist/lumen-&lt;target&gt;.exe。NoPackage 只构建不复制。

Linux/macOS：

~~~bash
bash scripts/build-unix.sh
~~~

执行 release 构建并复制到 <code>dist/lumen-系统-架构</code>，加执行权限。这些脚本只打包可执行文件，不生成安装器、systemd 服务或 MSI；需要时自行配置开机启动。

## 4. Windows：MSVC 与 GNU/UCRT 的说明

### MSVC（一般用户推荐）

安装 Visual Studio Build Tools 的 C++ 桌面开发组件，使用默认主机三元组：

~~~powershell
rustup default stable-msvc
cargo build --release --locked
.\target\release\lumen.exe
~~~

### GNU/UCRT（本次交付测量所用）

本次 v0.5.1 的 Windows x64 release 由 x86_64-pc-windows-gnu 目标、使用 WinLibs MinGW-w64 GCC 16.2.0（POSIX 线程、SEH、UCRT）构建。该工具链是开发环境下载的临时编译器，不随仓库分发。命令形状：

~~~powershell
cargo +stable-x86_64-pc-windows-gnu build --release --locked --target x86_64-pc-windows-gnu
.\target\x86_64-pc-windows-gnu\release\lumen.exe
~~~

关键是让 Cargo 找到该目标可用的链接器/编译器。本次环境把解压后的 mingw64/bin 放在 PATH 前部；若你的 Cargo 配置未自动找到交叉编译器，可显式设置：

~~~powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = 'D:/path/to/mingw64/bin/x86_64-w64-mingw32-gcc.exe'
~~~

这里 D:/path/to 需替换成自己的实际目录；这不是 Lumen 的固定依赖，也不随仓库分发编译器。普通用户优先用 MSVC，不需要为了运行 Lumen 复现这套交叉工具链。GNU 与 MSVC 生成的 .exe 都是本机 Windows 可执行文件，不能把某个工具链的构建脚本路径当作跨平台保证。

## 5. Cargo 特性与发布配置

Cargo.toml 中主要依赖：

| 依赖 | 用途 |
| --- | --- |
| axum / tokio / tokio-util | HTTP 服务、异步任务、流式响应与后台 worker |
| rusqlite bundled | 内嵌 SQLite 引擎，无需系统 SQLite |
| reqwest（rustls-tls、json、stream、gzip、multipart） | 自动化访问 RSS、Bot API、115、字幕站与下载流 |
| roxmltree、zip、encoding_rs、url | XML 解析、ZIP 内 SRT、编码识别、URL 处理 |
| serde / serde_json、log / env_logger 等 | DTO、配置与日志 |

v0.5 延续无转码模块、无 ffmpeg/ffprobe 调用和外部进程探测；Subsonic、生命周期、存储适配与转存队列均为进程内 Rust 模块，无 Go 或额外 sidecar；OpenList 是可选的外部服务，不是构建/运行 Lumen 的必要组件；媒体信息、容器基础参数和内嵌字幕轨均由纯 Rust 读取。链接条目不做本地媒体探测或持久化缓存。tokio 的 process feature 仍可能出现在依赖特性列表里（通用依赖声明残留），但产品运行路径没有启动外部媒体进程；这不影响“无外部工具依赖”的实际行为。测试生成素材的 FFmpeg 调用位于独立的 scripts/make_fixtures.py，不在可执行文件中。

release profile：

~~~toml
[profile.release]
opt-level = "z"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
debug = false
incremental = false
~~~

目标是体积优先：opt-level z、全 LTO、单代码单元、panic abort、剥离符号。代价是 release 编译较慢、二进制行为与调试构建在 panic 策略上不同。本次 v0.5.1 最终本地 GNU release（--locked，复用依赖缓存）完成耗时 **35.07s**（仅作参考），产物 **5,045,248 字节 ≈ 4.8115 MiB**，SHA-256 `dea53e8d56e45499f8eba0741cd7c25061c83acc150a366608b089a0ed4b0d73`；最终 release 构建无编译 warning。最终源码通过 **115 项**本地测试：GNU debug 的 Rust 库单测 57 项；最终 GNU release 上的 Node 集成核心 E2E 16、自动化 8、链接 8、生命周期/音乐 11、转存 15，共 58 项。自动化使用测试专用短超时环境，v05 最终 run `mxzufc5a`。经用户明确授权，最终 release 另对真实 OpenList 和 115 做了极小规模探针验证（详见[真实验证报告](REAL-VALIDATION.md)），不等同于批量、压力或生产 SLA 验证。v0.5.0 的 112 项、空载内存与历史测量仍见 [MEASUREMENTS](MEASUREMENTS.md)；v0.5.1 未重新做空载内存测量。没有把 cargo fmt/clippy 作为门槛，也不虚称运行过它们。

## 6. 测试素材与本地运行

构建测试素材（可选）：

~~~bash
python3 scripts/make_fixtures.py --out fixtures/generated/media --ffmpeg ffmpeg
~~~

要求 Python 3 标准库，以及支持 libx264、aac、libmp3lame 的 ffmpeg 可执行文件；输出合成 H.264/AAC MP4、MP3、JPEG、NFO、SRT。脚本拒绝覆盖已有目录，需明确加 --force。它只是测试数据生成器，不是 Lumen 运行时依赖。仓库不提交生成后的媒体二进制。

手动启动一个干净测试实例（Linux/macOS 示例）：

~~~bash
export LUMEN_BIND=127.0.0.1:18096
export LUMEN_DATA_DIR=/tmp/lumen-fresh-data
export LUMEN_LOCAL_USER=客厅
export RUST_LOG=info
./target/release/lumen
~~~

Windows PowerShell 用 <code>$env:LUMEN_BIND = '127.0.0.1:18096'</code> 等设置同一进程环境。不要把测试实例指向已有生产数据目录，协议测试会断言精确条目数并清理自己创建的库。

## 7. GitHub Actions

### CI

.github/workflows/ci.yml 配置了：

- unit：ubuntu-latest、windows-latest、macos-latest 三平台执行 cargo test --locked --lib。
- integration：ubuntu-latest 上 protocol、automation、links 三个独立分片，各用全新数据目录启动 debug 服务；安装 Node 22 运行 tests/e2e.mjs、tests/automation.mjs 或 tests/v03.mjs。FFmpeg 与 Python 仅在 CI 准备阶段生成合成测试素材，不进入运行时；链接分片不依赖可选的嵌入式字幕生成素材，因此预期为 8 项（本地设置 LUMEN_TEST_EMBEDDED_DIR 后为 9 项）。失败时上传服务日志。

**状态说明**：这些工作流是本次交付编写的配置，本次在本地 Windows 手动运行了相应测试命令，但没有在 GitHub Actions 实际观察到运行结果。首次推送后请到仓库 Actions 页面查看；跨平台编译或测试若暴露平台问题，应以真实日志为准修复。README 不显示“CI passing”徽章，因为尚无运行证据。

### Release

.github/workflows/release.yml 在推送 v* 标签或手动 workflow_dispatch 时运行，权限 contents: write：

- 矩阵构建 Ubuntu 22.04 → lumen-linux-x86_64、Windows → lumen-windows-x86_64.exe、macOS → lumen-macos，执行 cargo build --release --locked。
- 上传命名后的产物，发布 job 下载合并，生成 SHA256SUMS.txt，用 softprops/action-gh-release 发布标签 Release 与自动生成说明。
- 仅标签推送会发布；手动 dispatch 只构建不发布。**尚未实际触发，仓库目前没有由本工作流产生的已验证二进制 Release。** 本地 Windows GNU release 是独立实测，不等同于工作流成功。

## 8. 常见构建问题

| 问题 | 处理 |
| --- | --- |
| 链接器/编译器未找到 | 安装对应平台 C 工具链并打开新的终端，让 PATH 生效；Windows 首选 MSVC |
| GNU 目标报 linker 或找不到 gcc | 为 GNU 目标安装 MinGW 工具链，并按上文设置 CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER 指向真实 gcc；或直接用 MSVC |
| Windows 覆盖 lumen.exe 失败（Access denied / 文件占用） | 旧服务仍在运行，先正常停止占用该二进制的进程再构建；不要把正在运行的 debug 文件当 release |
| 首次编译很慢或 target 很大 | reqwest/rustls/axum 等依赖首次编译较慢，debug 产物较大属正常；交付只需 release 单文件，target 不提交 |
| 运行时出现乱码 | Windows 终端建议 UTF-8；网页本身声明 UTF-8 且仅中文。日志中文编码取决于终端 |
| 局域网其他设备打不开 | 确认绑定不是仅 127.0.0.1、服务器防火墙允许私有网络入站、访问的是服务器局域网 IP；不要做公网端口映射 |
| 播放无画面/不支持 | v0.4 不转码，浏览器须原生支持该编码/容器；MP4 H.264/AAC 已实测，其他格式用支持它的客户端直连或先自行转成兼容文件 |
| 想启用旧转码变量 | v0.4 没有该功能，设置 LUMEN_FFMPEG 等不会生效；不要混用 v0.1 文档 |

构建完成后的运行验证、测量复现见 [TESTING.md](TESTING.md) 与 [MEASUREMENTS.md](MEASUREMENTS.md)。
