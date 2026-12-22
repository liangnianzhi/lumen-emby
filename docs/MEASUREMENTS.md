# Lumen v0.2 实测记录

本文只记录 v0.2.0 的本地实际测量。v0.1 的旧数字（更小二进制、旧空载值）不属于本版本，不能拼接引用。所有数值是单机一次采样，用于说明量级与复现方法，不是跨平台性能保证。

## 1. 被测对象

| 项目 | 值 |
| --- | --- |
| 版本 | Lumen v0.2.0，纯中文免登录、无转码自动化版本 |
| 构建 | cargo build --release --locked，目标 x86_64-pc-windows-gnu，LLVM-MinGW UCRT 工具链 |
| 产物 | target/x86_64-pc-windows-gnu/release/lumen.exe |
| 主机 | Windows x64 本机，非容器、非虚拟机专项基准 |
| 数据 | 启动时扫描 10 个合成测试条目（电影/剧集/音乐），全新 v0.2 release 数据目录 |
| 运行环境 | 正常局域网开放配置，RUST_LOG=warn；后端自动化 worker 已启动，但没有配置任何来源、下载或字幕任务 |
| 外部工具 | 无 FFmpeg/FFprobe/Node/Python 参与运行；v0.2 代码不启动外部媒体进程 |

Cargo release profile：opt-level = "z"、lto = "fat"、codegen-units = 1、panic = "abort"、strip = "symbols"、debug = false、incremental = false。没有使用 UPX 或额外壳压缩。本次 release 构建输出显示约 36.98 秒；依赖缓存状态会影响时间，这不是干净环境基准。

## 2. 二进制体积

| 单位 | 值 |
| --- | --- |
| 字节 | 4,460,544 |
| MiB（1048576 字节） | 4.25390625，约 4.25 MiB |
| MB（十进制） | 4.460544，约 4.46 MB |

单个可执行文件内已包含 HTTP 服务、SQLite、TLS 客户端、自动化 worker、纯 Rust 探测与中文网页静态资源。无需随附 Node、Python、FFmpeg、DLL 插件目录或前端 node_modules。运行环境不要求安装 SQLite 或 OpenSSL 开发库；Windows 正常系统运行库由工具链目标决定，本次 GNU 构建使用 UCRT。此数字是 Windows x64 特定编译产物；其他平台/优化选项可能不同，本次未实测。

## 3. 空载内存与 CPU

扫描完成并保持空闲后，用 PowerShell <code>Get-Process</code> 读取 release 进程原始计数器：

| 计数器 | 字节数 | 换算 | 含义 |
| --- | --- | --- | --- |
| WorkingSet64 | 9,306,112 | 8.875 MiB | 进程工作集，含可共享/可分页物理页，任务管理器常显示的当前内存量级 |
| PrivateMemorySize64 | 2,818,048 | 2.6875 MiB | 进程私有提交内存，不含共享页 |
| PeakWorkingSet64 | 9,306,112 | 8.875 MiB | 启动至采样时工作集峰值；本次空载峰值与采样值相同 |
| PagedMemorySize64 | 2,818,048 | 2.6875 MiB | 可分页内存计数 |
| CPU 累计时间 | — | 0.15625 秒 | 启动扫描后累计 CPU 时间，非百分比、非持续负载 |

因此对外可简洁写作：**空载工作集约 8.88 MiB，私有内存约 2.69 MiB，release 可执行文件约 4.25 MiB**。这些是二进制字节的二进制单位换算，不使用容易混淆的 GB/MB 小数近似。

## 4. 测量口径与不能外推的边界

- **只测空载**：启动扫描 10 个测试条目后无活跃下载、无字幕搜索/解压、无大量并发请求、无媒体客户端持续播放。自动化 worker 存在但空闲，不代表它处理任务时的内存。
- **工作集不是全部物理内存**：WorkingSet64 包含共享页；PrivateMemorySize64 是另一口径。不能把两者相加，也不能把工作集当成所有系统缓存。不同 Windows 版本、工具链、页面缓存和采样时刻可能波动。
- **不是峰值容量承诺**：活跃下载会按流式块处理并写盘，不把整个大文件载入内存；字幕下载有上限并需要解码/ZIP 解压，仍可能提高瞬时内存。并发客户端、超大库扫描、系统文件缓存均未测，不声明“任何情况下不超过 10 MiB”。
- **没有转码内存**：v0.2 已移除 FFmpeg/转码，不存在转码子进程或分片缓存；这减少了外部进程开销，但不代表可直接播放任意编码。
- **调试二进制不是指标**：本地 debug 构建工作集约 22 MiB（22,958,080 字节），是未优化开发产物，不用于宣传 release 占用。
- **没有与其他软件同机基准比较**：本文不给未经同环境测量的“比某软件省多少倍”结论。v0.1 数字与 v0.2 不同版本，不混用。
- **单次本机结果**：未做几十次采样统计、Linux/macOS 测量或 CI 产物测量；这些是后续工作，不是已经完成的证据。

## 5. 复现步骤

1. 构建 release（工具链示例见 [BUILD.md](BUILD.md)）：

~~~powershell
cargo +stable-x86_64-pc-windows-gnu build --release --locked --target x86_64-pc-windows-gnu
(Get-Item ./target/x86_64-pc-windows-gnu/release/lumen.exe).Length
~~~

2. 准备干净的数据目录与合成测试媒体，启动 release 服务。首次启动会扫描并建库；等日志稳定、health 正常后再测量，避免把启动峰值误当稳态。
3. 确认进程路径，不要误测同机其他 lumen 或旧 debug 实例：

~~~powershell
$p = Get-Process lumen | Where-Object { $_.Path -like '*x86_64-pc-windows-gnu*release*' }
$p | Select-Object Id, Path, WorkingSet64, PrivateMemorySize64, PeakWorkingSet64, PagedMemorySize64, CPU
~~~

4. 重复采样多次并记录同一进程，而不是轮询时重建进程。若要用任务管理器核对，注意不同工具对工作集/私有内存的命名不同。

本次本地交付在 Windows x64 GNU release 上观察到的结果：二进制 4,460,544 字节；空载 Working Set 9,306,112 字节；空载 Private 2,818,048 字节。其他场景尚未测量，文档保持这一边界。
