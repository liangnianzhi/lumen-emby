<p align="center"><img src="assets/lumen-mark.svg" width="112" alt="Lumen 标记" /></p>

<h1 align="center">Lumen 媒体中心</h1>

<p align="center"><strong>链接优先 · 低持久化 · 纯中文局域网媒体库 · Emby 兼容接口</strong><br/>v0.3.0 · 原创 Rust 单文件服务 · 不需要转码，不需要 FFmpeg / FFprobe</p>

Lumen 是一套从零编写的自用媒体中心：把订阅、频道、网盘里的视频登记成**轻量索引或极小的 STRM 文本**，播放时按需代理原始字节流，不再先把大片媒体下载到本机。它提供纯中文的浏览、播放和自动化控制台，也对第三方 Emby 客户端提供 HTTP 协议接口。**Lumen 不是 Emby、Jellyfin 或任何现有媒体的分支、换皮或安装脚本；Emby 在此仅是兼容协议。**

> 当前状态：v0.3.0 已在 Windows x64 本机构建 release，72 项自动化测试全部通过；GitHub Actions 工作流与标签发布脚本仅配置，未观察到远程运行，仓库尚无正式发布的二进制 Release。下方体积与内存是这台机器上的实测值，不是跨平台承诺。

## 为什么是 v0.3

| 你的需求 | v0.3 的实际做法 |
| --- | --- |
| 不想把所有媒体存到本地 | 采集来源默认 **link（仅登记链接）**：数据库中只留标题、来源类型、不透明引用、凭据与索引；播放走 HTTP Range 代理，原媒体字节不落盘。只有显式选择 download 才下载文件。 |
| 图片、元数据别占空间 | TMDB 官方目录只缓存名称、简介、评分、年份与**远端图片 URL**；海报由浏览器直连 TMDB 图片域名，或 Emby 图片路由 302 到远端，不在本机保存图片。 |
| 能接自动分发来源 | 内置 RSS / Atom 订阅、单条音视频直链、Telegram 官方 Bot API 频道、115 官方开放接口账号自有文件；并支持本地电影/音乐库中的 <code>.strm</code> 指针文件。 |
| 榜单发现与自动补全 | 用你提供的 TMDB v3 API Key 订阅官方榜单（电影/剧集），可选绑定媒体库；链接入库时若命中已缓存目录，用其补齐标题、简介、评分与远端图片。榜单本身不会凭空生成可播放资源。 |
| 字幕全流程 | 本地文件由纯 Rust 探测容器/字幕轨，识别已有中文外挂与常见内嵌文本字幕；远程链接无法在不下载的情况下窥探容器，因此对缺少中文外挂的虚拟条目按需匹配。可在新下载或新登记条目入库后自动向 OpenSubtitles / Assrt 排队，只把校验后的文本 SRT 留在数据目录。 |
| 减少扫描、CPU、内存压力 | 纯链接库（mixed）根本不扫描磁盘；链接模式不下载也不探测媒体字节；显式下载仅扫描刚写入的库；本地复用未变文件的探测结果；所有媒体探测在进程内完成，无子进程、无转码队列。 |

详细的数据边界、每种来源的配置与合规说明见 **[自动化与链接指南](docs/AUTOMATION.md)**。

## v0.3 实测占用

Windows x64、LLVM-MinGW UCRT、<code>--release --locked</code>、最终 v0.3.0 源码；全新数据目录启动并扫描 10 条本地合成测试媒体（2 电影、2 集、2 首音乐及剧集/专辑/艺人聚合），没有配置采集来源或字幕任务，FFmpeg 不存在于运行路径。采样前只请求过健康检查与管理概览，随后等待进程空载。

| 指标 | 字节 | MiB |
| --- | ---: | ---: |
| 发布二进制 <code>lumen.exe</code> | 4,609,024 | 4.396 |
| 空载工作集 WorkingSet64 | 9,453,568 | 9.016 |
| 空载私有提交 PrivateMemorySize64 | 2,834,432 | 2.703 |
| 采样期间峰值工作集 PeakWorkingSet64 | 9,506,816 | 9.066 |

工作集包含共享系统页，不是“独占内存”；稳定后三次采样一致。更早的一次读取为 9,506,816 字节，说明系统调度下会有小幅波动。空闲 CPU 累计约 0.15625 秒、约 17 线程、109 句柄仅是当时快照。**未把这组数字外推到大量链接同时播放、批量下载、字幕匹配、TMDB 大页抓取或跨平台构建。** 方法、环境与复现命令见 **[测量记录](docs/MEASUREMENTS.md)**。

## 快速开始

### 方式 A：直接构建并运行

需要 Rust 稳定工具链（Cargo.toml 声明 rust-version 1.80）和一个 C 编译器/系统链接器。运行和构建 Lumen 本体不需要 Node.js、Python、FFmpeg、FFprobe、独立 SQLite 或 OpenSSL 开发包。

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

或者直接 <code>cargo build --release --locked</code>，运行 <code>target/release/lumen.exe</code>（Linux/macOS 为 <code>target/release/lumen</code>）。Windows 一般用户推荐 MSVC；本次实测的 GNU/UCRT 构建与 linker 设置、GitHub Actions 打包规则见 **[构建指南](docs/BUILD.md)**。仓库目前没有正式 Release，因此不提供“下载已验证安装包”的假按钮。

首次启动默认监听 <code>0.0.0.0:8096</code>，网页入口 <code>http://localhost:8096</code>，并在当前目录建立 <code>./data</code>。同一局域网用这台机器的 IP 访问，例如 <code>http://192.168.1.10:8096</code>。Windows 首次监听可能触发防火墙询问：只允许**专用/私有网络**入站，不要映射到公网。默认无账号、无密码、无内置 HTTPS；所有网页与接口都是给可信局域网内的自用设备准备的。

### 方式 B：最小配置样例

PowerShell 示例，可把数据目录、端口和库位置换成自己的：

~~~powershell
$env:LUMEN_BIND = '0.0.0.0:8096'
$env:LUMEN_DATA_DIR = 'D:/LumenData'
$env:LUMEN_LOCAL_USER = '客厅'
$env:RUST_LOG = 'info'
.\target\release\lumen.exe
~~~

打开中文控制台 →「自动化控制台」：

1. **添加媒体库**。想完全零本地媒体文件，类型选「纯链接库（只收录虚拟链接，不扫描目录）」并留空路径；想保留本地影片，则新建电影/剧集/音乐库并填真实存在的文件夹，Lumen 会扫描一次，之后按需刷新。
2. **添加采集来源**。RSS/Atom/直链/Telegram/115 默认收录方式为「仅登记链接，按需流式播放（推荐，不落盘媒体文件）」。纯链接库只接收链接模式；需要实际下载时显式选 download，并绑定一个电影或音乐库目录。
3. **可选 TMDB 目录**。先在同页「TMDB 目录设置」填自己的 API Key，再到来源添加「TMDB 官方目录（仅元数据）」并选电影/剧集榜单。它可独立存在，也可关联一个库用于补齐已登记的链接元数据。
4. **可选字幕**。在控制台填写 OpenSubtitles API Key（可带用户名/密码）和/或 Assrt Token，再手动「扫描缺失」或打开“新下载的影视入库后自动寻找中文字幕”。本机已有中文外挂或可识别中文内嵌轨的条目不排队。
5. 本地或 STRM 条目可在网页详情播放；也可让第三方 Emby 客户端连接 <code>http://服务器IP:端口</code>。协议级测试使用独立的 Node 脚本，**未用官方 Emby 商业客户端逐款认证**；遇到客户端特定兼容问题请保留请求日志。

### 环境变量

所有配置在启动时读取；网页里的来源、字幕和 TMDB 设置持久化在本地 SQLite。没有旧版管理员账号或转码变量。

| 环境变量 | 默认值 | 说明 |
| --- | --- | --- |
| <code>LUMEN_BIND</code> | <code>0.0.0.0:8096</code> | 监听地址；只允许本机访问可改成 <code>127.0.0.1:18096</code> |
| <code>LUMEN_DATA_DIR</code> | <code>./data</code> | SQLite 数据库与极少量已匹配文本字幕的位置；不存媒体文件或海报 |
| <code>LUMEN_SERVER_NAME</code> | <code>Lumen 媒体库</code> | 控制台与 Emby 系统信息展示名称 |
| <code>LUMEN_LOCAL_USER</code> | <code>客厅</code> | 免登录局域网用户的显示名 |
| <code>LUMEN_SCAN_ON_START</code> | <code>true</code> | 是否启动时扫描已注册的本地库；mixed 纯链接库不参与扫描 |
| <code>LUMEN_MOVIES</code> / <code>LUMEN_TVSHOWS</code> / <code>LUMEN_MUSIC</code> | 未设置 | 首次启动时种子库路径，多个用竖线 <code>\|</code> 分隔；通常在控制台管理更直观 |
| <code>LUMEN_AUTOMATION_POLL_SECS</code> | <code>60</code> | 启用来源的轮询间隔秒数，限制 5–3600；worker 每 2 秒醒来检查一次 |
| <code>LUMEN_SUBTITLE_LANGUAGES</code> | <code>zh-cn,zh-tw,zh</code> | 字幕搜索语言偏好（逗号分隔） |
| <code>LUMEN_MAX_DOWNLOAD_MB</code> | <code>8192</code> | 仅 download 模式的单文件上限（MiB），也用于限制下载响应大小 |
| <code>LUMEN_DOWNLOAD_IDLE_SECS</code> | <code>30</code> | 下载连续无数据超时秒数，限制 3–600；超时中止并清理临时文件 |
| <code>LUMEN_DOWNLOAD_TIMEOUT_SECS</code> | <code>21600</code> | 单个下载总时限秒数，限制 10–86400 |
| <code>LUMEN_ASSRT_MIN_INTERVAL_MS</code> | <code>3100</code> | Assrt 请求最小间隔毫秒，用于尊重服务限额；可调 0–60000 |
| <code>LUMEN_RATE_LIMIT_BACKOFF_SECS</code> | <code>65</code> | 上游限流且无 Retry-After 时的默认退避秒数 |
| <code>RUST_LOG</code> | 由程序设置 | 日志级别，如 <code>info</code>、<code>warn</code> |

TMDB API Key、图床基础地址、语言/地区，OpenSubtitles/Assrt 凭据、来源配置与重试策略通过控制台或管理 API 设置；密钥不以明文回显给浏览器。**LAN 无鉴权意味着任何能访问该端口的局域网设备都能修改这些设置，甚至更换 API 基础地址；Lumen 会在更换地址时清除已存旧凭据，但也不能替代网络隔离。** 不要将控制台或 Emby 端口暴露公网；远端 HTTPS、反向代理认证/TLS 由你自己的可信网络设施负责，不内置于 Lumen。

## 功能地图

| 领域 | 已实现 |
| --- | --- |
| 浏览与目录 | 中文首页、库导航、搜索、海报卡、详情、继续观看、最近加入、管理员控制台；本机聚合 Series/Season/Episode/MusicArtist/MusicAlbum/Audio |
| 本地媒体 | 扫描电影、剧集、音乐目录；同名 NFO 标签/简介、图片、外挂 SRT/VTT/ASS 等多语言轨道；纯 Rust 探测 MP4/MOV 类与音频容器基础时长/流信息；不变文件复用探测结果 |
| 链接媒体 | RSS/Atom、URL、Telegram、115 云盘、STRM 指针；虚拟视频/音频条目；后台幂等去重与持久墓碑；HTTP 代理按 Range 流式返回；上游失效隔离与脱敏 |
| TMDB 官方目录 | 榜单电影/剧集趋势、热门、高分等；最多 3 页/来源；缓存简介与远端图片地址；链接入库时自动补齐命中元数据；控制台显示官方归因 |
| 字幕自动化 | 本地/STRM 原生检测内嵌文本字幕轨并通告；中文外挂识别；OpenSubtitles（API Key，可选账号登录）与 Assrt（Token）；限流自动退避；仅保存通过时间轴校验的 UTF-8 SRT；新下载/新链接自动匹配，已有中文不重复请求 |
| Emby 风格协议 | 公开/兼容登录、系统信息、用户视图与 Items、NFO 元数据、筛选搜索排序分页、Images 原图/缩略与 ETag/304、Direct 播放 Range/HEAD/304/Download、外挂字幕 WebVTT 转换与偏移、PlaybackInfo 原画直连、收藏/评分/已播/续播、Sessions 签到、NextUp、库管理扩展 |
| 运维与安全 | 单可执行文件与内嵌中文静态资源；SQLite WAL；下载临时文件/原子改名/不覆盖已有文件；不跟随字幕 CDN 上携带字幕站凭据；API 快照不回显密钥、不暴露内部签名 URL；无媒体字节级缓存 |

更细的接口路径、请求头、响应字段与兼容范围见 **[协议与兼容性](docs/COMPATIBILITY.md)**。协议调研笔记位于 [docs/research](docs/research/)，它们是 v0.1 时期的第三方资料/契约参考，不应视为 v0.3 新功能的实测证明。

## 自动化与合规边界

- **115**：只实现官方开放平台 OAuth 访问令牌下的自有文件模型（列目录 → 获取临时下载地址 → 真正下载/播放前再解析），没有官方分享链接转存、没有 Cookie/逆向接口、不绕过官方风控。当前使用配置的 access_token，不含 refresh_token 自动续期；官方开放平台曾公告政策调整，当前资格、令牌有效期与接口可用性未用真实账号实测，以官方为准。失败后按任务重试，不承诺“保证可转存任何资源”。
- **Telegram**：只用官方 Bot HTTP API。机器人必须是合法权益频道的管理员，只能看到加入后的新帖/编辑，不能拉历史；云 API 下载大文件受平台档位限制（典型为 20MB，可自建 Local Bot API 提高），超限附件逐条隔离并保留游标。不使用个人 MTProto 账号或第三方 session 抓取。
- **RSS/Atom、直链、STRM**：用于你拥有或获授权的内容，只读取公开订阅和链接；拒绝 HTML/JSON 伪装成媒体下载。Lumen 不内置搜索盗版资源的爬虫、不解析 DRM、不转存未授权网盘分享。
- **TMDB**：只用官方 v3 API 与用户自己的 Key，遵守合理缓存与归因；界面固定显示 “This product uses the TMDB API but is not endorsed or certified by TMDB.” 和 TMDB 标志（外链自 Wikimedia Commons）。**豆瓣**没有确认可自助使用的官方接口，因此没有伪装成官方接入的爬虫。
- **SubHD**：没有已确认的开放官方 API；站点对自动抓取有限制。因此 v0.3 不实现 SubHD 搜索/下载自动化、不绕过 Cloudflare，只在文档说明可人工使用它的网站。若未来有官方授权接口再评估；当前字幕自动来源仅 OpenSubtitles 与 Assrt。
- **字幕服务**：Assrt 字幕服务由 assrt.net 提供；OpenSubtitles 是第三方服务。真实账号、最新额度与可用性未实测，本地测试使用协议 mock。只下载文本字幕，RAR/7z 等不支持的归档会明确失败；不自动做 FPS 重同步、OCR 或图形字幕转换。

## 已知限制（不掩盖）

1. **没有转码、HLS、硬件加速、在线转封装**。不支持的原生编码靠能直解的播放器/客户端，或你自己预先转码。旧 v0.1 的转码相关环境变量与模块已删除。
2. **未用真实第三方 Emby 客户端逐款验收，也未用真实 115/Telegram/OpenSubtitles/Assrt/TMDB 账号做外网验收**。通过的是本地 HTTP 实测（真实 worker 对本地协议 mock），不能充当官方认证。
3. **远程资源无法免费探测内嵌字幕**。纯链接模式不下载媒体，因此不能读取远端 MP4/MKV 的内部字幕轨；只对本地/STRM 文件做原生轨道通告。远程条目依靠已有中文外挂或字幕站匹配，下载 SRT 是小文本，不等于把媒体缓存到本地。
4. **原生探测是轻量实现**，不是 FFprobe：覆盖常见 MP4/MOV/M4A/M4V/3GP、WAV、FLAC、MP3 的基础参数与部分 MKV/WebM 内嵌文本字幕检测；不保证任意罕见容器、加密/分片、复杂字幕封装或所有编码标识都准确，也绝不抽离/烧录内置字幕。
5. **自动化边界**：默认 link 模式只登记发现项，不搜索目录外的资源；目录命中仅补元数据；115 刷新只解析已授权账号已有文件；TMDB 榜单缓存不会变成虚拟影片；豆瓣/SubHD 不自动抓。重复下载用持久去重记录避免；删除索引不删上游文件。
6. **安全模型是可信局域网自用**：没有账号隔离、权限组、登录门禁或内置 HTTPS。适合家庭私有网络，不适合直接公网暴露。数据目录包含明文来源令牌/字幕凭据的 SQLite，请自行保护磁盘和备份。
7. **控制台界面只有中文**；媒体标题/简介来自你的文件或 TMDB 所返回语言。浏览器原生播放受其解码能力限制；Chromium 的 HLS 回退也不存在，因为本就不生成 HLS。
8. **跨平台与 CI**：本次只有 Windows x64 GNU/UCRT release 的本地实建与测量；Linux/macOS 构建脚本、三平台单元测试和三平台发布矩阵已配置但未在 Actions 实际运行。GitHub Release 流程也未观察触发，不宣称现有 Release 资产。
9. **维护成本与可脚本化**：无本地 git 的开发流程已把源码/测试/文档推送到 GitHub；Cargo.lock 固定依赖。Cargo fmt/clippy 未纳入；最终本地构建 0 Rust warning，不等同于无瑕疵。

## 测试与交付证据

最终 v0.3.0 源码的本地验证（Windows x64 GNU debug 二进制，除特别说明）：

| 套件 | 结果 | 主要范围 |
| --- | ---: | --- |
| <code>cargo test --locked --lib</code> | 39 通过 / 0 失败 | 工具函数、密码与令牌、SQLite 查询/播放状态、探针解析、内嵌字幕、TMDB 缓存、自动化脱敏/文件名/校验/限流等 |
| <code>node tests/e2e.mjs</code> | 16 / 0 | 免登录 LAN、兼容登录、Emby 协议核心、纯 Rust 探测、直连 Range、ETag、外挂字幕、Check-ins/Resume/NextUp、库 CRUD |
| <code>node tests/automation.mjs</code> | 8 / 0 | 本地 mock 上游：设置密钥规则、RSS/Atom、Telegram、115 两阶段直链、原子下载/超时/重试、Assrt 限额与繁简、OpenSubtitles、自动字幕 |
| <code>node tests/v03.mjs</code>（含可选内嵌样本） | 9 / 0 | TMDB 榜单 mock、RSS 零落盘链接、代理 Range/远端图片重定向、STRM、Telegram/115 懒解析、远程字幕失败隔离、虚拟条目的字幕只写文本、原生内嵌字幕跳过外部查询 |

合计 **72 项通过**。v0.3 release 独立验证健康检查、管理概览（10 项、v0.3.0、lan-open、原生探针且无转码）、内嵌资源服务与上表空闲占用；没有声称全部协议套件在 release 重跑。浏览器真实 headless 冒烟覆盖：中文首页、管理台链接索引/TMDB 归因、纯链接库创建与不扫描、直链登记产生虚拟条目而任务为 0、TMDB 表单只写不读与清除确认、来源/链接/媒体库删除确认真实落库、无控制台错误；未进行多浏览器像素级回归。测试方法、fresh 数据目录要求、fixture 与故障排查见 **[测试指南](docs/TESTING.md)**。

## 文档地图

- **[自动化与链接指南](docs/AUTOMATION.md)**：link/download/mixed 区别、RSS/Atom/Telegram/115/STRM/TMDB 配置示例、TMDB 归因、字幕自动化、安全与去重、排错。
- **[协议与兼容性](docs/COMPATIBILITY.md)**：Emby 风格端点、认证兼容、直连/图片/字幕/播放状态契约、与原生 Emby 的差异。
- **[构建指南](docs/BUILD.md)**：Rust 工具链、Windows MSVC/GNU、脚本、release profile、依赖用途、CI/release 工作流与状态。
- **[测试指南](docs/TESTING.md)**：三种测试套件、本地 mock 与真实 worker、fixture、浏览器验证、fresh 数据目录、常见问题。
- **[测量记录](docs/MEASUREMENTS.md)**：v0.3.0 二进制/空载内存、采样方法、环境与限制。
- **[维护与交接](docs/HANDOFF.md)**：面向后续无记忆会话的架构、代码地图、已做决策、已知问题与优先级。
- **[更新日志](CHANGELOG.md)** · **[MIT 许可证](LICENSE)**

## 许可证

Lumen 原创源代码以 MIT License 发布，Copyright © 2026 liangnianzhi。第三方依赖遵循各自许可证；TMDB 名称与标志用于归因，不表示背书。接入的 Telegram、115、OpenSubtitles、Assrt 等第三方服务受各自条款与额度约束。
