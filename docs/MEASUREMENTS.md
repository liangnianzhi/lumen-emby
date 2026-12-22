# 资源占用实测

## 结论摘要

| 项目 | 原始值 | 换算 |
| --- | ---: | ---: |
| Windows x64 release 可执行文件 | 2,845,184 字节 | 2.713 MiB（约 2.71 MiB） |
| 空载 Working Set | 9,830,400 字节 | 9.375 MiB（约 9.38 MiB） |
| 空载 Private Bytes | 3,186,688 字节 | 3.039 MiB（约 3.04 MiB） |
| 空载 Peak Working Set | 9,830,400 字节 | 9.375 MiB |
| release 构建耗时 | 约 36 秒 | 本机已有依赖缓存，不用于跨机比较 |

这些是**一次真实 release 进程的实测值**，不是目标承诺。Windows 任务管理器的“内存（专用工作集）”与 PowerShell 的 WorkingSet64/PrivateMemorySize64 口径不同，比较时请使用同一口径。

## 二进制

- 产物：<code>target/x86_64-pc-windows-gnu/release/lumen.exe</code>，<code>Get-Item.Length = 2,845,184</code>。
- 配置：<code>opt-level="z"</code>、fat LTO、<code>codegen-units=1</code>、strip symbols、panic abort、无 debug info。
- <code>llvm-objdump -p</code> 导入表只看到系统库：bcryptprimitives、KERNEL32、ntdll、ws2_32、bcrypt、ADVAPI32 以及 UCRT api-ms-win-crt-*，没有 libgcc/LLVM runtime DLL。
- 网页 HTML/CSS/JS、favicon、SQLite 均编入可执行文件；数据文件只有运行时创建的 SQLite 数据库。
- debug 可执行文件约 90 MB，含调试信息，仅开发使用，不计入交付指标。

## 采样条件

- 时间：2026-12-22，本机 Windows 开发环境；目标 <code>x86_64-pc-windows-gnu</code>，release 配置。
- 进程：独立终端启动的 release <code>lumen.exe</code>，监听 <code>127.0.0.1:18097</code>，PID 33548（该 PID 仅本次有效）。
- 全新 <code>LUMEN_DATA_DIR</code>，启动扫描了由真实 ffprobe 生成的 10 个夹具条目（3 个媒体库）。
- <code>LUMEN_FFMPEG=""</code> 显式关闭转码，<code>LUMEN_FFPROBE</code> 指向本地真实 ffprobe，<code>RUST_LOG=warn</code>。
- <code>/health</code> 返回正常，等待启动扫描完成后通过 PowerShell <code>Get-Process -Id 33548</code> 读取原始计数器。

~~~powershell
$p = Get-Process -Id 33548
$p.WorkingSet64
$p.PrivateMemorySize64
$p.PeakWorkingSet64
$p.CPU
~~~

得到 WorkingSet64 9,830,400、PrivateMemorySize64 3,186,688、PeakWorkingSet64 9,830,400、CPU 0.40625 秒。换算以 1 MiB = 1,048,576 字节：9,830,400 / 1,048,576 = 9.375；3,186,688 / 1,048,576 = 3.0390625。

## 口径与未测量项

- Working Set 包含进程映射的共享页，Private Bytes 是提交的私有内存；两者都不是“Rust 堆分配精确总和”。Peak 在空载时与当前 Working Set 相同。
- 以上是**空载空闲**值：启动扫描完成，无浏览器持续轮询、无正在播放、无转码。请求并发、大库扫描、SQLite 页缓存增长、长时运行碎片、音乐/图片批量加载下的峰值**尚未测量**，不要把它当作满载内存上限。
- FFmpeg 是外部子进程，即使启用也**不计入** Lumen 进程 Working Set；其内存取决于编码器与视频输入。
- Linux/macOS 的二进制大小和 RSS 未在本机实测，需在对应平台用 <code>ls -lh target/release/lumen</code> 或 <code>/usr/bin/time -v</code>/<code>ps -o rss</code> 记录；不要直接把 Windows 数字移植成其他平台结果。
- 没有做与 Emby/Jellyfin 的同条件对照，因此只陈述 Lumen 的实测数字，不做无依据的倍数宣传。

## 复现建议

在全新数据目录启动 release 服务并完成扫描，记录 PID 后立即读取计数器；同时用 <code>Get-FileHash -Algorithm SHA256</code> 或 <code>sha256sum</code> 记录产物摘要。若需报告活跃负载，请同时记录客户端数量、请求类型、是否启用 FFmpeg、采样时刻及父/子进程内存，避免把不同口径混在一起。
