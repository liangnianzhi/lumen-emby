# Lumen v0.3.0 测量记录

测量日期：2026-12-22（Asia/Shanghai）。对象是最终 v0.3.0 源码的 **Windows x64 release**；不含调试构建、旧版数字或运行时之外的开发工具。

## 1. 构建产物

工具链：<code>stable-x86_64-pc-windows-gnu</code>，链接器为 LLVM-MinGW 20261215 UCRT 的 <code>x86_64-w64-mingw32-gcc.exe</code>，Cargo 在已有依赖缓存下执行：

~~~bash
cargo +stable-x86_64-pc-windows-gnu build --release --locked --target x86_64-pc-windows-gnu
~~~

结果：Finished release profile [optimized] target(s) in **29.42s**，0 warning。Cargo.toml release 配置为 opt-level z、lto fat、codegen-units 1、panic abort、strip symbols、debug false、incremental false。产物 <code>target/x86_64-pc-windows-gnu/release/lumen.exe</code> 的文件大小由本地 stat 读取：

| 产物 | 字节 | MiB（字节 ÷ 1,048,576） |
| --- | ---: | ---: |
| lumen.exe（v0.3.0） | **4,609,024** | **4.3955078125**，表中约 4.396 |

这是单个可执行文件，内嵌中文网页、SQLite（bundled）与 rustls HTTP 客户端。它不随带 .NET、JRE、Python、Node、FFmpeg 或媒体解码库。源码、测试、锁文件与文档不占运行时内存；编译缓存 <code>target/</code> 与开发下载 <code>.devtools/</code> 不属于产品发行物。

## 2. 内存、CPU 与线程采样

独立终端启动该 release，绑定 <code>127.0.0.1:18097</code>，全新的数据目录 <code>.devtools/e2e/v03-release-1622</code>；只设置服务名、日志 warn，并用已有本地合成素材目录作为 <code>LUMEN_MOVIES</code>、<code>LUMEN_TVSHOWS</code>、<code>LUMEN_MUSIC</code> 首次种子。启动后纯 Rust 扫描得到 10 个条目：Movie 2、Episode 2、Audio 2、Series 1、Season 1、MusicAlbum 1、MusicArtist 1。管理概览同时确认 <code>Version=0.3.0</code>、<code>Links.Items=0</code>、<code>Links.Targets=0</code>、<code>Access.Mode=lan-open</code>、<code>MetadataProbe.Native=true</code>、<code>Ffprobe=null</code>、<code>Transcoding.Enabled=false</code>。

未配置采集来源、TMDB 榜单、下载、字幕任务或转码；启动后只访问过 <code>/health</code> 与 <code>/emby/lumen/admin/overview</code> 确认服务，不进行播放、扫描循环或媒体代理。用 Windows PowerShell 对 release 的 PID 28536 读取 <code>Get-Process</code> 原始计数器（不经过任务管理器舍入）：

| 计数器 | 首次读取（字节） | 稳定三次采样（字节） | 换算 MiB |
| --- | ---: | ---: | ---: |
| WorkingSet64 | 9,506,816 | **9,453,568** | 9.015625，约 9.016 |
| PrivateMemorySize64 | 2,932,736 → 2,834,432 | **2,834,432** | 2.703125，约 2.703 |
| PeakWorkingSet64 | 9,506,816 | **9,506,816** | 9.06640625，约 9.066 |
| PagedMemorySize64 | 2,834,432 | 2,834,432 | 2.703125 |

稳定三次采样每约 0.9 秒一次，三个样本均为 WorkingSet 9,453,568 / Private 2,834,432 / Peak 9,506,816。可读出的快照还包括 CPU 累计 0.15625 秒、17 个线程、109 个句柄；这些是时点值，不是吞吐基准。首次读取稍高（约 9.066 MiB 工作集、2.797 MiB 私有），随后稳定到上表，说明运行后会有小幅分配器/系统波动。**对外简述取稳定值：二进制约 4.40 MiB、空载工作集约 9.02 MiB、私有约 2.70 MiB。**

### 如何理解

- Working Set 是进程工作集，包含可共享/可回收的系统页，不等同于物理内存被 Lumen 独占；PrivateMemorySize64 是进程私有提交字节，更能反映独占的地址空间占用。二者不同不矛盾。
- PeakWorkingSet64 是该进程生命周期峰值；本次启动扫描后峰值接近稳定值。它不包含若启动转码子进程的占用，因为 v0.3 根本没有转码子进程。
- FFmpeg/FFprobe/Node/Python 不参与运行时；本地合成素材仅作为文件路径传入。测试夹具脚本可能另起 FFmpeg 是开发辅助，不在 release 服务进程或 PID 28536 内。
- 测量范围是“已启动、已扫描 10 项、空载”。**没有测量**高并发视频 Range 代理时的瞬时缓冲、显式下载、字幕批量处理、TMDB 多页抓取、数据库规模很大或长时间运行后的内存；也没测 Linux、macOS、MSVC 构建。无转码时不会出现视频编码帧缓存，但代理仍有小流式缓冲，不能以此表承诺负载上限。
- 本机 CPU 型号、总内存与 OS build 未在此次记录中采集，因此不报告硬件基准分、不将不同机器/不同工具链的数字混作同一实验。

## 3. 复现步骤（Windows）

先按构建指南完成 release，或运行项目构建脚本。以下 PowerShell 示例用一个新的空数据目录，路径按实际修改：

~~~powershell
$env:LUMEN_BIND = '127.0.0.1:18097'
$env:LUMEN_DATA_DIR = 'D:/LumenMeasure/v030'
$env:LUMEN_SERVER_NAME = 'Lumen 媒体库'
$env:RUST_LOG = 'warn'
$env:LUMEN_MOVIES = 'D:/fixtures/media/Movies'
$env:LUMEN_TVSHOWS = 'D:/fixtures/media/TV'
$env:LUMEN_MUSIC = 'D:/fixtures/media/Music'
.\target\x86_64-pc-windows-gnu\release\lumen.exe
~~~

新开 PowerShell，用服务返回的 PID 或按可执行文件完整路径区分 release 与 debug：

~~~powershell
curl.exe -s http://127.0.0.1:18097/health
curl.exe -s http://127.0.0.1:18097/emby/lumen/admin/overview
Get-Process lumen | Format-Table Id,Path,WorkingSet64,PrivateMemorySize64,PeakWorkingSet64,CPU -AutoSize
$p = Get-Process -Id <release的PID>
$p.Refresh()
$p.WorkingSet64; $p.PrivateMemorySize64; $p.PeakWorkingSet64; $p.CPU
~~~

字节换算：MiB = 字节 / 1048576。停止服务用其终端 Ctrl+C 或仅向该 PID 发停止信号，不要误杀其他实例。普通自用不需要复现内存实验，直接运行发布二进制即可。

## 4. 与此前 v0.2 的关系

v0.2.0 的旧测量为 4,460,544 字节与空载工作集 9,306,112 字节；v0.1 的旧数字更小且功能不同。这些是各自版本、各自当天的采样，不应拿来宣称 v0.3 比旧版“更省内存”或混入 v0.3 表格。v0.3 新增 rustls HTTP 客户端、TMDB/链接索引/字幕自动化和内嵌字幕探测，实测二进制增加约 148,480 字节，空载数字见上表。功能扩展优先保证媒体不落盘、不做全库媒体重扫描与转码，绝不以伪造或未测数字替代真实计数器。

## 5. 本地目录为什么曾很大

开发工作区曾有约 4.45GB 临时内容，主要来自 <code>target/</code> 的 debug/release 构建缓存、<code>.devtools/</code> 里下载的 LLVM-MinGW 工具链、测试用 FFmpeg 压缩包/可执行文件以及生成素材，不是 Lumen 运行时存储了影片。它们被 <code>.gitignore</code> 忽略、不推送到 GitHub。交付清理后唯一需要保留的 Windows 可执行文件可放在被忽略的 <code>dist/</code>，大小为上表 4,609,024 字节；运行时数据目录按需创建 <code>lumen.db</code>，链接模式下没有媒体文件与海报，只会按实际匹配结果增加少量 SRT 文本（每份通常仅十几至几十 KB，取决于字幕文本）。本报告的空载内存不包含浏览器、TMDB 图片加载或第三方播放器进程。
