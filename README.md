<p align="center"><img src="assets/lumen-mark.svg" width="112" alt="Lumen 标记" /></p>

<h1 align="center">Lumen 媒体中心</h1>

<p align="center"><strong>链接优先 · 看完按策略回收 · 纯中文局域网媒体库<br/>Emby 兼容影视接口 + Subsonic/OpenSubsonic 兼容音乐接口</strong><br/>v0.4.0 · 原创 Rust 单文件服务 · 不需要转码，不需要 FFmpeg / FFprobe</p>

Lumen 是一套从零编写的自用媒体中心：把订阅或授权自有文件中的影片、音乐登记为**轻量索引或极小的 STRM 文本**，播放时按需提供原始字节。v0.4 在同一个二进制中加入播放租约与可选回收：链接来源本身不落盘；确实下载到本机的受管副本，可在看完后安全删除。它也新增独立的音乐网关，让支持 Subsonic 的音乐客户端读取同一份曲库。**Lumen 不是 Emby、Jellyfin、Navidrome 或任何现有项目的分支、换皮或安装脚本；这些名称在此表示兼容协议。**

> 当前状态：v0.4.0 的最终源码已在 Windows x64 本机成功构建 debug/release，97 项本地自动化通过（自动化套件一次组合运行曾出现偶发超时，隔离重跑 8/8；见下）。GitHub Actions 工作流仅配置、未观察到远程运行；仓库尚无自动发布的正式二进制 Release。真实 115、字幕、TMDB 账号及第三方 Emby/音乐客户端均未联调。

## 无感观影到底自动化了什么

| 你的需求 | v0.4 的实际做法 |
| --- | --- |
| 海报墙、元数据、不必先下载影片 | 第三方客户端连接 Emby 兼容接口或中文网页浏览索引。采集默认 **link**：不下载媒体；TMDB 官方榜单只缓存元数据与远端海报链接，不保存大图。 |
| 想看的影片才取得资源 | 链接来源注册时只登记目标，播放请求到来才在内存中流式代理原始 Range 字节。115 仅对授权账号的自有文件实时解析官方临时地址（资格/限制见下）；Lumen 不实现任意片源抓取或跨账号秒传。显式 <code>download</code> 是另一条受控路径。 |
| 看完回收，不多占空间 | 默认**不产生本地视频副本**；对 Lumen 新下载的媒体和它新保存的小字幕，管理员可分别允许回收。**默认两类删除都关闭**，只保护、登记、报告；显式开启后，停止信号或空闲阈值触发宽限期，到期才删自己登记的文件。既有本地文件和原片从不自动删。 |
| 音乐软件也能用 | 同一 Rust 进程新增 Subsonic/OpenSubsonic 兼容网关：独立密码、默认关闭、中文管理、原始音频流/Range、曲库/专辑/歌曲/搜索/封面/收藏/scrobble；与 Emby 共用索引和播放统计。 |
| 降低扫描与写入压力 | 纯链接库不扫描磁盘；登记链接与远程字幕只增量写索引，不重扫全库；到期回收只删相关条目与空容器，不扫全库。无转码子进程；后台一个轮询工作线程兼做生命周期检查。 |

**看完自动删除的诚实边界**：链接模式没有本地临时大文件要删；本地原有文件受保护。当前没有上传到 115、云端离线转存或删除云端文件的自动化，因为官方能力与自有副本归属不能支持这些承诺。115 官方“秒传”的核实结果为**仅对授权上传在特定条件下的服务端优化**，不是任意跨账号转存或让任意热门片立刻可看的通用功能。详见 [生命周期指南](docs/LIFECYCLE.md)、[自动化指南](docs/AUTOMATION.md) 与 [交接决策](docs/HANDOFF.md)。

## 为什么仍在 Rust 中原生扩展，不引入 Go 服务

Navidrome、Gonic 是有价值的 Go 项目，但它们是**带自己数据库、扫描器和前端的独立服务器**，不是可直接嵌入 Lumen 的协议库；Lumen 不复制其代码，也没有捆绑其二进制。多数 Go 的 Subsonic 库是客户端而非服务端。另起 sidecar 会多一套进程、端口、存储/扫描权限与凭据；GPL-3.0 组件还会带来单独的许可与再分发义务。已有 Rust/axum/tokio/rusqlite 已能复用 Emby 媒体流、同一曲库、收藏与生命周期，因此 v0.4 原生实现协议，保持单二进制与原创边界。没有进行跨语言 CPU/吞吐基准，也不声称 Go 项目“不好用”；这是针对当前代码和部署形态的取舍。

## v0.4 实测占用

Windows x64、GNU/UCRT（本次用 WinLibs GCC 16.2.0 工具链）、<code>--release --locked</code>、修复后的最终 v0.4.0 源码；全新数据目录启动并扫描 10 条本地合成测试媒体（2 电影、2 集、2 首音乐及剧集/专辑/艺人聚合），显式只填本地临时测试目录，没有配置来源、字幕任务、下载或播放。FFmpeg 仅用于开发素材生成，不在运行路径。采样前只请求健康检查、管理概览及默认关闭的网关拒绝测试，随后空载。

| 指标 | 字节 | MiB |
| --- | ---: | ---: |
| 发布二进制 <code>lumen.exe</code> | 4,790,272 | 4.568 |
| 空载工作集 WorkingSet64 | 9,728,000 | 9.277 |
| 空载私有提交 PrivateMemorySize64 | 2,977,792 | 2.840 |
| 采样期间峰值工作集 PeakWorkingSet64 | 9,728,000 | 9.277 |

稳定后三次采样一致；工作集含共享系统页，不等于独占 RAM。当时快照约 0.15625 秒累计 CPU、20 线程、111 句柄，**未作为吞吐、延迟或长期平均内存承诺**。尚未测并发流代理、实际下载/回收积压、大曲库扫描、字幕匹配、TMDB 大页抓取或跨平台运行。方法、环境、限制见 **[测量记录](docs/MEASUREMENTS.md)**。

## 快速开始

### 方式 A：构建并运行

需要 Rust 稳定工具链（Cargo.toml 声明 rust-version 1.80）与 C 编译器/系统链接器。运行 Lumen 本体不需要 Node.js、Python、FFmpeg、FFprobe、独立 SQLite、OpenSSL 开发包、Go 或额外音乐服务器。

~~~powershell
git clone https://github.com/liangnianzhi/lumen-emby.git
cd lumen-emby
./scripts/build-windows.ps1
.\dist\lumen.exe
~~~

Linux / macOS：

~~~bash
git clone https://github.com/liangnianzhi/lumen-emby.git
cd lumen-emby
bash scripts/build-unix.sh
./dist/lumen-*
~~~

也可直接 <code>cargo build --release --locked</code>，运行 <code>target/release/lumen.exe</code>（Unix 无扩展名）。Windows 一般用户推荐 MSVC；本次实测为 GNU/UCRT，工具链、脚本与工作流见 **[构建指南](docs/BUILD.md)**。仓库尚无正式 Release 资产。

首次启动默认监听 <code>0.0.0.0:8096</code>，网页入口 <code>http://localhost:8096</code>，并在当前目录建立 <code>./data</code>。同局域网使用机器 IP 访问。Windows 首次监听仅对**专用/私有网络**放行入站，不要映射公网。默认 Emby/管理面为可信局域网免登录、无 TLS；Subsonic 网关独立默认关闭且需自己设置强密码，不能把两种访问模型混为一谈。

### 方式 B：最小配置与上手

~~~powershell
$env:LUMEN_BIND = '0.0.0.0:8096'
$env:LUMEN_DATA_DIR = 'D:/LumenData'
$env:LUMEN_LOCAL_USER = '客厅'
$env:RUST_LOG = 'info'
.\target\release\lumen.exe
~~~

打开纯中文控制台：

1. **建立媒体库**。纯链接观影可选「纯链接库（只收录虚拟链接，不扫描目录）」并留空路径；已有本地影片/音乐则建电影/剧集/音乐库填真实目录。音乐网关只列音乐库的曲目。
2. **添加合法采集来源**。RSS/Atom、直链、Telegram 官方 Bot、115 官方授权自有文件，用默认「仅登记链接，按需流式」；只有确实需要实体文件才显式 <code>download</code> 并绑定电影或音乐库。纯链接库只收链接模式，不接收实体下载。TMDB 榜单在「目录设置」填自己的 Key 后添加，仅缓存榜单元数据；不会变成可播放片源。
3. **可选字幕**。填自己的 OpenSubtitles（API Key，可带账号）和/或 Assrt Token，手动扫描缺失或打开自动匹配。原生探测本地/STRM 及常见内嵌文本字幕；远程链接不能偷看容器轨，缺少中文外挂时按需匹配，只保存校验后的文本 SRT。
4. **可选看完回收**。在“观看后回收”核对总开关和宽限期；只有确实希望删除 Lumen 新下载的媒体或新保存字幕，才打开相应开关。先阅读 [LIFECYCLE.md](docs/LIFECYCLE.md)，从较短宽限期与不重要测试文件开始。播放中受保护；停止后到点清理，没发停止信号的以最近访问空闲阈值判断。
5. **可选音乐客户端**。在“音乐网关（Subsonic）”设置自己的用户名和独立强密码并启用。客户端地址填 <code>http://服务器IP:端口</code>（不要带 /rest）。完整参数、方法和边界见 **[音乐网关指南](docs/SUBSONIC.md)**。
6. Emby 客户端连接 <code>http://服务器IP:端口</code>。两种协议均有本地 HTTP 实测，但未逐款真实客户端认证。

### 环境变量

启动时读取；来源、TMDB、字幕凭据、Subsonic 与回收策略在中文控制台或管理 API 持久化在本地 SQLite。没有旧版管理员账号或转码变量。

| 环境变量 | 默认值 | 说明 |
| --- | --- | --- |
| <code>LUMEN_BIND</code> | <code>0.0.0.0:8096</code> | 监听地址；只本机可改 <code>127.0.0.1:18096</code> |
| <code>LUMEN_DATA_DIR</code> | <code>./data</code> | SQLite 与极少量文本字幕；不存媒体大文件或海报 |
| <code>LUMEN_SERVER_NAME</code> | <code>Lumen 媒体库</code> | 控制台与 Emby 系统信息名称 |
| <code>LUMEN_LOCAL_USER</code> | <code>客厅</code> | 免登录局域网用户显示名 |
| <code>LUMEN_SCAN_ON_START</code> | <code>true</code> | 是否启动扫描本地库；纯链接库不参与 |
| <code>LUMEN_MOVIES</code> / <code>LUMEN_TVSHOWS</code> / <code>LUMEN_MUSIC</code> | 未设置 | 首次启动种子库路径，多个用竖线字符分隔；也可控制台管理 |
| <code>LUMEN_AUTOMATION_POLL_SECS</code> | <code>60</code> | 来源轮询秒数，限制 5–3600；自动化 worker 每 2 秒醒来检查来源/下载/字幕/回收到期 |
| <code>LUMEN_SUBTITLE_LANGUAGES</code> | <code>zh-cn,zh-tw,zh</code> | 字幕语言偏好，逗号分隔 |
| <code>LUMEN_MAX_DOWNLOAD_MB</code> | <code>8192</code> | 仅显式 download 的单文件上限（MiB） |
| <code>LUMEN_DOWNLOAD_IDLE_SECS</code> | <code>30</code> | 下载无数据超时秒，限制 3–600；清理临时文件 |
| <code>LUMEN_DOWNLOAD_TIMEOUT_SECS</code> | <code>21600</code> | 单下载总时限，限制 10–86400 秒 |
| <code>LUMEN_ASSRT_MIN_INTERVAL_MS</code> | <code>3100</code> | Assrt 最小请求间隔毫秒，限制 0–60000 |
| <code>LUMEN_RATE_LIMIT_BACKOFF_SECS</code> | <code>65</code> | 上游限流且无 Retry-After 时默认退避秒数 |
| <code>RUST_LOG</code> | 程序设置 | 日志级别，如 <code>info</code>、<code>warn</code> |

回收阈值与音乐凭据不是环境变量：默认 <code>lifecycle_enabled=true</code>、<code>lifecycle_reclaim_downloads=false</code>、<code>lifecycle_reclaim_subtitles=false</code>、<code>lifecycle_grace_secs=1800</code>、<code>lifecycle_idle_secs=7200</code>。**LAN-open 下能访问管理端口的设备可修改设置；SQLite 明文保存来源令牌、字幕密码、TMDB Key 与 Subsonic 密码。** 更换 TMDB 基础地址会清除已存关联凭据；不要将管理面、Emby 或音乐 HTTP 端口直接暴露公网，使用可信网络和你自己的 TLS/反代/防火墙。

## 功能地图

| 领域 | 已实现 |
| --- | --- |
| 浏览与管理 | 纯中文首页/库导航/搜索/海报墙/详情/继续观看/最近加入/管理台；中文新增“观看后回收”与“音乐网关”卡片 |
| 本地媒体 | 电影/剧集/音乐扫描、NFO、本地图片/多语言字幕；纯 Rust 轻量容器参数与常见内嵌文本字幕轨道；未变文件复用探测 |
| 链接与目录 | RSS/Atom、URL、Telegram 官方 Bot、115 授权自有文件、本地 STRM；默认零媒体落盘；TMDB 官方榜单缓存与外链海报；Range 代理与上游隔离 |
| 字幕 | 本地内嵌/外挂检测、OpenSubtitles/Assrt、限流退避、文本 SRT 校验；新下载与新登记链接自动匹配；远程条目只保存小文本并关联索引，回收时解除已删字幕 |
| 生命周期 | 从播放事件与字节访问得到租约；停止宽限/空闲阈值；仅登记 opt-in 后的 Lumen 新下载及字幕；权限撤回暂停保护；安全路径校验、失败重试、空容器与元数据清理、资源/租约审计 |
| Emby 兼容 | 系统/用户/Items/Images/原图与304、直连 Range/HEAD/Download、外挂字幕 WebVTT/偏移、PlaybackInfo、收藏/评分/已播/续播、Sessions 与 NextUp；本地与远程共用索引 |
| Subsonic 兼容 | 默认关闭的独立密码认证、明文/enc:hex/盐MD5、XML/JSON/GET/POST；音乐目录/专辑/歌曲/搜索/随机/收藏/scrobble；原始音频流/下载 Range、封面、失败协议壳、共享用户数据 |
| 运维与安全 | 单文件嵌入中文前端与模块；SQLite WAL；显式下载临时文件/原子改名；下载和 CDN 凭据隔离；管理快照不回显秘密；无媒体缓存、无转码器 |

Emby 细节见 **[协议与兼容性](docs/COMPATIBILITY.md)**；音乐见 **[SUBSONIC.md](docs/SUBSONIC.md)**；播放后回收见 **[LIFECYCLE.md](docs/LIFECYCLE.md)**。<code>docs/research</code> 是早期第三方资料/契约参考，不等同 v0.4 对真实服务的验收。

## 自动化与合规边界

- **115**：只使用授权开放平台的官方账号自有文件能力；当前适配器读取已有文件元数据并实时解析临时下载地址，实际播放/下载时懒解析。官方公开资料对“秒传”（上传初始化时整文件校验命中可立即完成）的条件、以及复制自有文件、删除、上传/离线接口的资格有约束；未发现可普遍用于任意跨账号分享转存的官方能力。当前不自动上传、不离线抓取、不删除云端，不保存 refresh_token/自动续期。资格与接口可用性未用真实账号实测，不承诺任何内容立即可看或临时地址长期有效。
- **Telegram**：仅官方 Bot API。机器人必须是合法频道管理员，只能见加入后的新帖/编辑，不能拉历史；大文件受平台档位限制（典型 20MB，可自建 Local Bot API），超限逐条隔离保留游标。不用个人 MTProto/第三方 session 抓取。
- **RSS/Atom、直链、STRM**：只用于自有或获授权内容，读取公开订阅和链接；拒绝 HTML/JSON 冒充媒体下载。不内置盗版源搜索、不解析 DRM、不转存未授权分享。
- **TMDB / 豆瓣**：TMDB 用官方 v3 API 和你的 Key，固定显示官方归因 “This product uses the TMDB API but is not endorsed or certified by TMDB.” 与标志（外链 Wikimedia Commons）。豆瓣无确认可自助使用的官方接口，不做伪官方爬虫。
- **SubHD**：无确认开放的官方 API，站点对自动访问有限制；不实现搜索/下载自动化、不绕 Cloudflare，不抓取反爬内容，仅能人工使用该网站。字幕自动来源仍只有 OpenSubtitles/Assrt。Assrt 字幕服务由 assrt.net 提供；OpenSubtitles 为第三方服务。真实账号/额度未测，测试用协议 mock；只收文本字幕，不支持归档/OCR/图形字幕转换，不自动做 FPS 重同步。

## 已知限制（不掩盖）

1. **无转码、HLS、硬件加速或在线重封装**；Subsonic 的转码/码率/格式参数不被伪装为已实现，客户端直收原始音频。不支持的原生编码需播放器能直解或自己预先转码。
2. **没有真实第三方 Emby/Subsonic 客户端逐款验收，也没有真实 115/Telegram/OpenSubtitles/Assrt/TMDB 外网验收**。本地 mock/真实 worker/合成媒体通过不等于官方认证或生产服务可用性保证。
3. **零落盘优先，不代表全自动盗版取片**。TMDB 榜单只发现影视元数据；订阅来源须你自己配置合法链接。115 跨账号任意转存、官方秒传通用取片与云端自动回收均未实现/未证实。
4. **回收有限定**：仅本地普通文件，仅 Lumen 开启后新建并登记的两类资源；不回收链接上游、既有文件、云端文件；没有 OS 句柄/DRM/多播放器会话跟踪；宽限期到点后按周期检查，不是秒级强制锁；未访问的已登记下载不自动开始倒计时；回收后不会自动重下 RSS 已见条目。以 API/账本为实际状态依据。
5. **轻量原生探测不是 FFprobe**。覆盖常见 MP4/MOV/M4A/M4V/3GP、WAV/FLAC/MP3 基础参数与部分 MKV/WebM/MP4 内嵌文本字幕检测；远程条目内嵌字幕未知，不抽离/烧录内置字幕；罕见容器或编码可能不准。
6. **SubHD/豆瓣边界与安全模型**：可信局域网自用，管理/Emby 无多租户登录门禁或内置 TLS；音乐网关有独立凭据但仍 HTTP，且不是完整 Subsonic/OpenSubsonic 实现（无转码、点唱机、播客、网络播放列表、互联网电台；无创建持久播放列表，getPlaylists 空、getPlaylist 对缺失返回 70；不支持 apiKey；无缩略图重采样，不声明认证）。凭据明文数据库边界如上。
7. **界面纯中文**；标题/简介按文件或 TMDB 返回语言。浏览器直接播放受编解码能力限制。未进行多浏览器像素级回归，新管理台用内置 Chromium headless 实测关键流程。
8. **跨平台/CI**：仅 Windows x64 GNU/UCRT 最终 release 本地实建、测量/启动核验；Linux/macOS 构建脚本和 GitHub Actions 单元/集成/发布矩阵仅配置、未观察到实际运行。无正式 Release 资产；未做全规模性能压测。
9. **回归可信度**：最终 debug 构建 97 项本地通过；automation 一次串行组合运行 7/8，先前也出现过字幕/下载等待偶发超时，隔离重跑 8/8；未确证根因，不宣称每次必全绿。release 验证健康/概览/默认值和空载占用，没有声称完整套件在 release 重跑。

## 测试与交付证据

最终 v0.4.0 源码的本地验证（Windows x64 GNU debug 二进制；仅在独立测量/启动环节用 final release）：

| 套件 | 结果 | 主要范围 |
| --- | ---: | --- |
| <code>cargo test --locked --lib</code> | 54 / 0 | 原有 Rust 基础、SQLite、探针、自动化等；新增 Subsonic 认证/歌曲数据/协议辅助及生命周期等模块回归 |
| <code>node tests/e2e.mjs</code> | 16 / 0 | Emby 风格核心协议、扫描、图片/直连 Range/字幕、收藏/续播/NextUp、库管理，版本预期更新为 v0.4 |
| <code>node tests/automation.mjs</code> | 8 / 0（隔离重跑） | mock 上游 RSS/Atom、Telegram、115 解析、原子下载/重试、Assrt/OpenSubtitles、自动字幕；组合长跑曾 7/8 等待超时 |
| <code>node tests/v03.mjs</code>（不设内嵌样本环境） | 8 / 0 | TMDB 榜单与远端外链、RSS 链接零落盘、Range 代理、STRM、TG/115 懒解析、远程字幕、原生内嵌检测跳过外部 |
| <code>node tests/v04.mjs</code>（最终 fresh 库无种子） | 11 / 0 | 音乐网关默认关闭/认证/方法/原始音频/封面/共享统计；显式下载+字幕登记；停止宽限、未发 Stopped 空闲回收、旧文件保护；撤回权限后暂停且须新访问重新武装 |

合计 **97 项通过**（54+16+8+8+11）。真实浏览器验收覆盖中文管理台新模块：策略保存/API回显、默认关闭音乐网关、设置密码不回显/错误密码被拒/真实协议 ping、清除后停用、手工 sweep 文案、恶意用户名字面转义无脚本注入。未保存浏览器截图；没有将真实音乐客户端或外网服务测试作为通过依据。测试细节、fresh 目录要求与故障排查见 **[测试指南](docs/TESTING.md)** 和 **[测量记录](docs/MEASUREMENTS.md)**。

## 文档地图

- **[自动化与链接指南](docs/AUTOMATION.md)**：link/download/mixed、RSS/Atom/TG/115/STRM/TMDB、字幕、合规与排错。
- **[观看后回收](docs/LIFECYCLE.md)**：默认策略、所有权账本、租约、权限撤回、删除顺序、失败保护、观察 API。
- **[内置音乐网关](docs/SUBSONIC.md)**：启用/凭据、连接参数、支持方法、流/封面、回收联动、已知未支持项。
- **[协议与兼容性](docs/COMPATIBILITY.md)**：Emby 风格契约、认证/直连/状态及与原生差异。
- **[构建指南](docs/BUILD.md)** · **[测试指南](docs/TESTING.md)** · **[测量记录](docs/MEASUREMENTS.md)** · **[维护与交接](docs/HANDOFF.md)**。
- **[更新日志](CHANGELOG.md)** · **[MIT 许可证](LICENSE)**。

## 许可证

Lumen 原创源代码以 MIT License 发布，Copyright © 2026 liangnianzhi。第三方依赖遵循各自许可证；Emby、Navidrome、TMDB、Telegram、115、OpenSubtitles、Assrt 等名称属于各自权利人，兼容或归因不表示背书。