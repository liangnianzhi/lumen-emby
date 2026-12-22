# Lumen v0.4.0 测量记录

测量日期：2026-12-22（Asia/Shanghai）。对象是修复“撤回回收权限后租约暂停”之后**重新构建的最终 v0.4.0 Windows x64 release**。旧版本或修复前构建的数字仅留作历史参考，不与本表混用。未运行跨语言基准或大规模并发压测。

## 1. 构建与产物

~~~text
cargo +stable-x86_64-pc-windows-gnu build --release --locked --target x86_64-pc-windows-gnu
Finished release profile [optimized] target(s) in 32.00s
0 warnings（最终库和 release）
~~~

编译器为开发机临时解压的 WinLibs MinGW-w64 GCC 16.2.0（POSIX/SEH/UCRT），Rust GNU 目标 x86_64-pc-windows-gnu；已有依赖缓存，32 秒只是该机器本次增量参考，不是首次冷编译保证。Cargo.toml release 配置：opt-level z、LTO fat、codegen-units 1、panic abort、strip symbols、debug false、incremental false。Node/Python/FFmpeg/Go 不在产品运行路径或运行时依赖中。

| 产物 | 字节 | MiB |
| --- | ---: | ---: |
| <code>target/x86_64-pc-windows-gnu/release/lumen.exe</code> | **4,790,272** | **4.568359375**（约 4.568） |

SHA-256：<code>dc8c2061f673fb881820938bc5956e0f85574b8e6b39414d20be65a3172b5d97</code>。交付副本位于被忽略的 <code>dist/lumen-windows-x86_64.exe</code>。

## 2. 运行条件与空载采样

全新数据目录，RUST_LOG=warn，只设置本地种子库环境指向开发用的临时合成素材目录（Movies/TVShows/Music）。启动扫描得到 10 个索引条目：2 Movie、2 Episode、2 Audio、1 Series、1 Season、1 MusicAlbum、1 MusicArtist。没有配置采集来源、TMDB Key、字幕任务、下载或用户播放。没有向进程注入 FFmpeg 变量，产品也无调用它。完成健康检查、GET 管理概览、默认关闭的 Subsonic 拒绝探测后空载，使用 Windows PowerShell <code>Get-Process -Id &lt;PID&gt;</code> 读取计数器，约每 0.9 秒一次。三次稳定样本一致：

| 指标 | 字节 | MiB |
| --- | ---: | ---: |
| WorkingSet64 | 9,728,000 | 9.27734375 |
| PrivateMemorySize64 | 2,977,792 | 2.83984375 |
| PeakWorkingSet64 | 9,728,000 | 9.27734375 |
| PagedMemorySize64 | 2,977,792 | 2.83984375 |

同一稳定状态读到的累计 CPU TotalProcessorTime 约 0.15625 秒、Handles 111、Threads 20；首次读取后的驻留值已在该次启动达到最终相同值。对外简述：**二进制约 4.57 MiB，空载工作集约 9.28 MiB，私有提交约 2.84 MiB。** 私有提交不是整机内存占用，工作集含共享系统页；CPU 是启动到采样时累计快照，不是平均百分比。没有测量并发代理、批量下载/自动清理、字幕匹配、音乐客户端长播、大库扫描或 TMDB 大页抓取；这些不能从空载数字推断。

## 3. release 实际启动核验

- <code>GET /health</code> 返回 Lumen ok。
- 管理概览 Version 0.4.0、Architecture x86_64、Access lan-open、LoginRequired false、TotalItems 10，ItemCounts 为 Audio 2、Episode 2、Movie 2、MusicAlbum 1、MusicArtist 1、Season 1、Series 1；MetadataProbe Native true、Ffprobe null；Transcoding Enabled false、Ffmpeg null。
- automation 默认 Policy Enabled true、GraceSeconds 1800、IdleSeconds 7200、ReclaimDownloads false、ReclaimSubtitles false；Totals 全 0。Subsonic 默认 enabled false、PasswordConfigured false。
- 默认关闭时 <code>/rest/ping.view</code> 返回协议失败壳与通用凭据错误（HTTP 200、error code 40），不因 LAN-open 放宽音乐登录。
- 内嵌 <code>/web/admin-v04.js</code> HTTP 200，17305 字节。

这只是 release 启动/默认值/占用核验，**未在 release 上重跑全部 97 项**；完整协议/自动化在最终源码 debug 构建验证，见 [TESTING.md](TESTING.md)。

## 4. 与旧版本不混用

| 版本 | 二进制字节 | 空载 WorkingSet 字节 | Private 字节 | 说明 |
| --- | ---: | ---: | ---: | --- |
| v0.1 | 功能与测试更少 | — | — | 早期含转码/用户雏形，不采用为当前指标 |
| v0.2.0 | 4,460,544 | 9,306,112 | 2,818,048 | 历史记录，当时未加入链接/目录/回收/音乐 |
| v0.3.0 | 4,609,024 | 9,453,568 | 2,834,432 | 历史记录，含链接优先/目录/内嵌字幕；无音乐网关与账本 |
| **v0.4.0 最终** | **4,790,272** | **9,728,000** | **2,977,792** | 新增内嵌音乐网关、账本/租约/权限保护；数字为上表 |

版本功能不同、环境与采样条件也未必一致，不能把差值当成严格线性因果或“更省内存”的结论。v0.4 二进制较前版增加 181,248 字节；其核心承接“不把影片副本留在本机、不做转码、链接/字幕增量索引”的路线。系统分配器及操作系统计数可能随快照波动。

## 5. 开发暂存与交付磁盘边界

编译时 Cargo target 会占大量临时空间，debug 可执行文件也远大于 release；开发所需的平台工具链、测试素材生成器与 fixture 同样不属于产品数据，均不提交 GitHub。.gitignore 排除 target/.devtools/dist/data 等。运行时的持久化主体是 <code>data_dir/lumen.db</code>（索引、设置、账本等），外加按需的小 SRT；Opt-in 显式下载模式才会有新的本地媒体文件，默认 link 不落盘海报或视频。自动字幕文本通常仅几十 KB 每份，具体取决于内容。浏览器和第三方播放器是独立进程，不在这组内存表内。最终收尾已删除工作区的 `target/`（清理前约 2,016 MiB）以及本轮自行下载/生成的 Temp `lumen-*` 工具链、FFmpeg、素材/测试数据/中间二进制（合计约 3,470 MiB），共释放开发暂存约 5,486 MiB（约 5.36 GiB）。工作区清理后约 **6 MiB**，包含源码、测试、脚本、文档和保留的 `dist/lumen-windows-x86_64.exe`（4.57 MiB）；不含用户数据或系统级 Cargo 全局缓存。以上是开发缓存清理量，不是 Lumen 运行内存或线上流量。
