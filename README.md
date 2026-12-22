<p align="center"><img src="assets/lumen-mark.svg" width="88" alt="Lumen"></p>

<h1 align="center">Lumen 流明 · 自己的轻量媒体中心</h1>

<p align="center">一个从零编写的 Rust 媒体服务器：界面纯中文、局域网免登录、原画直连，并能自动从订阅、网盘、频道和字幕站整理你的媒体库。</p>

**当前版本：v0.2.0** · 协议兼容 Emby · 原创实现 · MIT 许可证

> Lumen 是本项目从零编写的原创软件，不是 Emby 的改名版、分支或第三方工具。Emby 在这里只是客户端通信协议的兼容目标，项目与其没有隶属或官方认证关系。v0.2 按实际自用需求重构：**不转码、不依赖 FFmpeg/FFprobe、不要求登录、只提供中文界面**。

## v0.2 为什么不同

v0.1 是一个能直连播放的本地媒体库。v0.2 把它变成一个会自动收集内容的小型媒体中心：

- **纯中文、免登录**：打开就是媒体首页；没有账号表单、密码、邮箱或 HTTPS 配置。局域网内直接使用。
- **自动化采集**：RSS/Atom 订阅、直链、Telegram 频道新帖、115 开放平台授权目录，统一进入采集队列。
- **自动整理入库**：后台下载到指定媒体库目录，校验完成后原子落盘，自动扫描元数据、海报、字幕并出现在首页。
- **自动字幕**：支持 OpenSubtitles REST 与 Assrt（射手）字幕检索；也可在新片下载完成后自动为缺失的中文字幕排队。
- **零转码负担**：浏览器直接播放原始文件，媒体信息由内置纯 Rust 探测器读取，不再启动任何外部媒体进程。
- **仍然很小**：Windows x64 实测 release 可执行文件约 **4.25 MiB**，空载工作集约 **8.88 MiB**。

## 功能一览

| 模块 | 现在能做什么 |
| --- | --- |
| 媒体库 | 电影、剧集、音乐；自动识别 NFO、季/集、系列、专辑、艺人、海报、背景图、外挂文本字幕 |
| 中文网页 | 首页、分类库、搜索、详情、原生播放器、继续观看、收藏/已播、自动化管理台；无登录壳、无英文界面 |
| 直接播放 | MP4/MOV/WebM 等浏览器原生支持的原始直连流；音频直连；HTTP Range、HEAD、ETag 缓存、下载与续播 |
| Emby 协议 | 公共系统信息、本地用户、Items/Views/Search、图片、PlaybackInfo、播放会话上报、收藏与播放进度等；详见[兼容性说明](docs/COMPATIBILITY.md) |
| 采集来源 | RSS、Atom、HTTP 直链、Telegram Bot API 频道、115 开放平台官方接口 |
| 下载管理 | 队列、重试、删除记录、持久去重、空闲/总时限、大小上限、HTML 错误页拒绝、临时文件与原子重命名 |
| 字幕自动化 | OpenSubtitles、Assrt；中文语言归一为简体/繁体；ZIP 内 SRT 提取、编码识别、时间轴校验、同目录命名、不覆盖已有文件 |
| 运维 | 单个可执行文件，内嵌全部网页资源；SQLite 单文件数据；中文管理台管理库、来源、任务、字幕和设置 |

## 不做什么（请先看边界）

Lumen 不是完整 Emby 替代品，也没有试图复刻全部功能。当前明确**没有**：

- 视频/音频实时转码、硬件加速、HLS/DASH 打包；FFmpeg 与 FFprobe 已从产品代码、配置和启动流程中移除。
- 登录鉴权、用户权限隔离、HTTPS 终止。管理台和 Emby 接口在局域网内默认开放，**不要直接暴露到公网**。
- 在线刮削服务（TMDB/TVDB 等）或 AI 识别；元数据来自本地文件名、NFO 和内置探测。
- 内嵌字幕提取、图形字幕（PGS/VobSub）、ASS 渲染或自动帧率校正；只处理外挂 SRT/VTT 文本字幕。
- 115 分享链接解析、Cookie 抓取、逆向接口或任何绕过授权的方式；只对接官方开放平台 token。
- 用个人 Telegram 账号或第三方 session 抓取频道；只用官方 Bot API，且机器人须在频道内并有权限。
- DLNA、直播电视、插件系统、远程控制、离线同步、移动端原生 App。
- 对所有第三方客户端的兼容性认证。已用真实 HTTP 请求验证协议契约，但没有实机跑官方 Emby 客户端矩阵。

## 快速开始

### 1. 准备

安装 Rust 稳定版（项目声明最低 Rust 1.80）和 C 编译器即可。SQLite 已随依赖编译，**运行 Lumen 不需要安装 SQLite、Node.js、Python 或 FFmpeg**。各平台依赖与交叉构建细节见[构建指南](docs/BUILD.md)。

~~~powershell
git clone https://github.com/liangnianzhi/lumen-emby.git
cd lumen-emby
cargo build --release --locked
.\target\release\lumen.exe
~~~

Linux/macOS 把最后一行换成 <code>./target/release/lumen</code>。Windows 也可使用 <code>scripts/build-windows.ps1</code>，Unix 可使用 <code>scripts/build-unix.sh</code>，产物复制到 <code>dist/</code>。GitHub Releases 的跨平台构建工作流已配置，但本次交付**尚未实际触发 Actions**，因此不把尚未观察到的云构建产物当作已验证下载。

### 2. 打开中文网页

默认监听 <code>0.0.0.0:8096</code>，数据放在当前目录的 <code>data/</code>。在同一局域网的浏览器访问：

~~~text
http://服务器局域网IP:8096
~~~

首次启动没有媒体库，页面会显示空状态。点击左下角**管理**，在“媒体库”中添加服务器上的影片目录并扫描即可。Windows 首次运行若弹出防火墙提示，只需允许专用网络访问。

### 3. 最小启动示例

~~~powershell
$env:LUMEN_BIND = '0.0.0.0:8096'
$env:LUMEN_DATA_DIR = 'D:/LumenData'
$env:LUMEN_LOCAL_USER = '客厅'
$env:LUMEN_MOVIES = 'D:/Media/Movies'
$env:LUMEN_TVSHOWS = 'D:/Media/TV'
$env:LUMEN_MUSIC = 'D:/Media/Music'
.\target\release\lumen.exe
~~~

也可以不设任何媒体目录环境变量，完全在中文管理台里添加。数据库、自动化任务和设置都保存在数据目录，备份或迁移时复制整个目录即可。

## 接入订阅、网盘、频道和字幕

在中文管理台进入**自动化**：先选择目标媒体库，再添加来源；后台 worker 每隔设定周期拉取新条目、逐个下载并入库。密钥只写不回显，界面和任务快照会隐藏 token 与临时签名链接。

| 来源 | 配置 | 工作方式与前提 |
| --- | --- | --- |
| RSS / Atom | <code>url</code>，可选标题 | 解析 enclosure 或媒体链接；识别 HTML 错误页；重复 guid 不再入队 |
| HTTP 直链 | <code>url</code>，可选标题 | 适合稳定可访问的媒体 URL；要求受支持音视频扩展名，不处理磁力链接 |
| Telegram 频道 | <code>bot_token</code>、<code>chat_id</code>、可选 <code>api_base</code> | 机器人须是频道管理员；只接收加入之后的新频道帖及编辑；官方云 Bot API 下载约 20 MB 上限，大文件可配置自建 Local Bot API |
| 115 开放平台 | <code>access_token</code>、可选 <code>folder_id</code>、<code>api_base</code> | 仅用已有官方 OAuth access token 读取授权账号自有文件；下载时重新换取临时地址；不解析分享页、不保存 refresh token |
| OpenSubtitles | API Key、可选用户名/密码 | REST v1 搜索与下载；有账号下载额度限制；只取文本 SRT；支持中文语言偏好 |
| Assrt 射手 | API token | 字幕服务由 assrt.net 提供；搜索、详情与下载自动节流，遇限流退避重试；只取 SRT 或可解压的 ZIP 内 SRT |

**关于 115 的实话**：适配器按官方开放平台文档的 OAuth Bearer、文件列表、下载地址接口实现，并用本地模拟服务验证了请求形状、两阶段地址刷新、去重、脱敏与失败隔离；没有用真实 115 账号实机联调，也没有实现授权码换 token/自动续期。115 官方曾公告自 2026-08-09 起调整开放平台服务，因此当前能否申请或正常调用取决于官方状态。不能用了会明确显示在来源错误里，而不是悄悄改用非官方接口。

**关于字幕站**：两家提供方都实现了真实 HTTP 交互并只针对本地 mock 验证，没有声称已在真实付费/免费账号上跑通。来源格式限制、匹配规则、限流和配置步骤详见[自动化指南](docs/AUTOMATION.md)。

## 配置

全部通过环境变量配置，不要求编辑配置文件。常用项：

| 环境变量 | 默认值 | 说明 |
| --- | --- | --- |
| <code>LUMEN_BIND</code> | <code>0.0.0.0:8096</code> | 监听地址与端口 |
| <code>LUMEN_DATA_DIR</code> | <code>./data</code> | SQLite、设置、日志等持久数据目录 |
| <code>LUMEN_SERVER_NAME</code> | <code>Lumen 媒体库</code> | 系统信息与界面展示名 |
| <code>LUMEN_LOCAL_USER</code> | <code>客厅</code> | 局域网免登录使用的本地显示名 |
| <code>LUMEN_SCAN_ON_START</code> | <code>true</code> | 启动时扫描已配置媒体库 |
| <code>LUMEN_MOVIES</code> / <code>LUMEN_TVSHOWS</code> / <code>LUMEN_MUSIC</code> | 未设置 | 首次启动自动创建的种子媒体库目录；也可只在管理台添加 |
| <code>LUMEN_AUTOMATION_POLL_SECS</code> | <code>60</code> | 自动来源轮询周期，范围 5–3600 秒 |
| <code>LUMEN_SUBTITLE_LANGUAGES</code> | <code>zh-cn,zh-tw,zh</code> | 字幕自动匹配语言偏好 |
| <code>LUMEN_MAX_DOWNLOAD_MB</code> | <code>8192</code> | 单任务下载上限（MiB） |
| <code>LUMEN_DOWNLOAD_IDLE_SECS</code> | <code>30</code> | 下载流空闲超时，范围 3–600 秒 |
| <code>LUMEN_DOWNLOAD_TIMEOUT_SECS</code> | <code>21600</code> | 单任务总时限，范围 10–86400 秒 |
| <code>LUMEN_ASSRT_MIN_INTERVAL_MS</code> | <code>3100</code> | Assrt 请求最小间隔，默认约 19 次/分钟 |
| <code>LUMEN_RATE_LIMIT_BACKOFF_SECS</code> | <code>65</code> | 字幕站未给出 Retry-After 时的退避秒数 |
| <code>RUST_LOG</code> | 未设置 | 例如 <code>info</code> 查看扫描与自动化日志；不要把密钥写进日志配置 |

来源凭据、字幕 API 设置和自动字幕开关在管理台保存。它们存放在本机数据目录的 SQLite 中，**不是加密保险库**；请限制数据目录访问权限。修改字幕站 base URL 会撤销该站旧凭据，防止旧密钥被发往新地址。完整配置与安全说明见[自动化指南](docs/AUTOMATION.md)。

## 实测占用与验证

以下为本机 **Windows x64、Rust GNU/UCRT release** 的真实测量，不是估算或旧版本数据：

| 指标 | 实测 |
| --- | --- |
| Release 可执行文件 | 4,460,544 字节 = 4.25390625 MiB（约 4.25 MiB） |
| 空载工作集 Working Set | 9,306,112 字节 = 8.875 MiB |
| 空载私有内存 Private Bytes | 2,818,048 字节 = 2.6875 MiB |
| 空载峰值工作集 | 9,306,112 字节 |
| 测量条件 | 启动扫描 10 个测试媒体条目完成后，无已配置自动来源、无活跃下载/字幕任务、无外部媒体工具 |

这些数字只描述空载，不代表大库扫描、并发下载、大文件传输或字幕解压时的峰值；自动化后端已经启用但未安排任务。测量方法、环境与复现步骤见[实测记录](docs/MEASUREMENTS.md)。

本次交付在本地实际观察到：

- <code>cargo test --locked --lib</code>：**28 通过，0 失败**。
- 真实 Emby 协议/中文网页/直连播放端到端：**16 通过，0 失败**；同一套核心测试也在 release 二进制上通过。
- 自动化端到端：**8 通过，0 失败**；由真实 worker 对本机 HTTP mock 完成 RSS/Atom、Telegram、115、下载超时/重试、字幕限流/ZIP、自动字幕等流程。
- 真实无头浏览器冒烟：中文首页、管理台、详情/播放器、字幕轨，以及确认删除媒体库的后台生效均已观察。

未在本地实际观察：GitHub Actions 工作流运行、Linux/macOS 实机构建、真实第三方 Emby 客户端、真实 115/Telegram/字幕站账号。工作流只是已配置，不能当作已经通过的 CI 徽章。详细范围见[测试指南](docs/TESTING.md)。

## 架构

~~~text
浏览器（内嵌纯中文单页）
        │  Emby 风格 HTTP/JSON + Range 直连
        ▼
Lumen 单进程（Rust / axum / tokio）
  ├─ 协议层：规范化路径、免登录本地身份、Items/Playback/Sessions
  ├─ 媒体层：扫描 → 原生探测 → NFO/图片/字幕 → SQLite 索引
  ├─ 网页层：include_str 内嵌 HTML/CSS/JS，无 Node 构建链
  └─ 自动化 worker（tokio 后台任务）
        ├─ 来源适配：RSS / Atom / 直链 / Telegram Bot / 115 官方 API
        ├─ 下载器：流式写临时文件 → 校验 → 原子入库 → 扫描
        └─ 字幕：OpenSubtitles / Assrt → 解码校验 → 同名 SRT
~~~

关键取舍：

- **直接播放优先**：不引入转码进程与临时分片池，播放器拿到的就是原文件；代价是客户端须原生支持该编码。
- **原生探测**：解析常见容器头部，得到时长、编码、分辨率、声道等；不追求 FFprobe 的全格式覆盖。
- **单二进制与 SQLite**：部署就是复制一个文件；持久去重、来源游标、任务和字幕状态都在同一个本地数据库。
- **写入安全**：下载先写 <code>.lumen-任务.part</code>，校验长度和内容类型后原子改名；字幕临时文件同样不覆盖已有文件。
- **自动化可恢复**：任务有明确状态与错误信息，重启会把中断中的任务重新排队；失败不会无限自动重试，由用户查看原因后重试。

## 文档

| 文档 | 内容 |
| --- | --- |
| [自动化指南](docs/AUTOMATION.md) | 四类来源、两家字幕站、界面操作、任务状态、限流、脱敏、安全边界和排错 |
| [兼容性说明](docs/COMPATIBILITY.md) | Emby 风格接口矩阵、鉴权兼容、请求/响应契约、已测与未测客户端边界 |
| [构建指南](docs/BUILD.md) | Windows/Linux/macOS、GNU 与 MSVC 说明、脚本、Release 工作流、体积剖析 |
| [测试指南](docs/TESTING.md) | 单元/协议/自动化/浏览器验证范围、如何复现、fixture 说明、故障排查 |
| [实测记录](docs/MEASUREMENTS.md) | v0.2 二进制与空载内存数字、环境、方法、为什么不能外推 |
| [交接文档](docs/HANDOFF.md) | 给后续维护者/新会话的架构、决策、修复过的坑、已知缺口与优先级 |
| [更新日志](CHANGELOG.md) | v0.1 到 v0.2 的变化 |
| [研究笔记](docs/research/) | v0.1 协议调研历史资料，仅作背景，不代表 v0.2 仍含转码或登录 |

## 已知限制与下一步

当前最需要真实世界验证的是**外部服务与客户端兼容性**，而不是继续堆功能：

1. 用真实 115 开放平台账号确认授权 token、目录分页、临时下载地址时效与风控错误码；如官方继续收紧，应明确降级而不是使用非公开接口。
2. 用真实 Telegram 频道与自建 Local Bot API 验证大文件、编辑消息、权限缺失与限流。
3. 用真实 OpenSubtitles / Assrt 账号检查额度、限流、压缩包格式、候选排序和剧集匹配准确率。
4. 在真实官方及第三方 Emby 客户端上验证登录兼容、图片尺寸、播放会话和继续观看；目前只有协议级自动化与浏览器直连验证。
5. 补齐跨平台实机构建与 Actions 运行证据；加入可选 hls.js 仅用于客户端原生不能解码的 HLS 源，但这不等于服务端转码。
6. 在不突破“本地轻量”的前提下考虑内嵌文本字幕、更多探测格式、更细的匹配评分和库级权限。

**安全提醒**：免登录是面向可信家庭局域网的设计选择，不是漏洞遗漏。管理接口可增删媒体库、配置来源和触发下载；不要端口映射到公网，不要在不受信共享网络中开放。

## 许可证

MIT。详见 [LICENSE](LICENSE)。Emby 是其权利人的商标；Lumen 与 Emby 官方无关联。
