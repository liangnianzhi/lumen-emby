<div align="center">
  <img src="assets/lumen-mark.svg" width="104" alt="Lumen logo">
  <h1>Lumen · 流明</h1>
  <p><strong>A quieter place for your library.</strong><br>用 Rust 从零实现、兼容 Emby 协议的轻量级自托管媒体服务器。</p>
</div>

> **一句话：** 一个几 MB 的可执行文件、一个内嵌的网页界面、一个本地 SQLite 数据库，就能把你的电影、剧集和音乐变成可直接播放的私人流媒体库。
>
> Lumen 不是 Emby / Jellyfin 的分支或换皮，而是按公开 Emby 客户端契约重新实现的独立项目。

## 目录

- [状态与实测底座](#状态与实测底座)
- [功能总览](#功能总览)
- [五分钟上手](#五分钟上手)
- [配置项](#配置项)
- [连接 Emby 客户端](#连接-emby-客户端)
- [项目结构](#项目结构)
- [文档导航](#文档导航)
- [已知边界](#已知边界)

## 状态与实测底座

当前版本 **v0.1.0**，是可日常试用、可继续演进的工程基线。以下数字来自本仓库实际构建和进程采样，不是估算值；环境、口径和原始字节数见 [docs/MEASUREMENTS.md](docs/MEASUREMENTS.md)。

| 指标 | 实测 | 说明 |
| --- | ---: | --- |
| Windows x64 release 可执行文件 | **2,845,184 字节（2.71 MiB）** | `opt-level = z`、fat LTO、单 codegen unit、`panic = abort`、strip |
| 空载 Working Set | **9.38 MiB**（9,830,400 字节，精确 9.375 MiB） | release、已扫描 3 个测试库共 10 个条目、FFmpeg 禁用、`RUST_LOG=warn` |
| 空载 Private Bytes | **3.04 MiB**（3,186,688 字节） | 同一采样点；Working Set 包含共享页，Private 不含 |
| 单元测试 | **20 / 20 通过** | `cargo test --locked --lib --target x86_64-pc-windows-gnu` |
| 真实媒体协议 E2E | **22 / 22 通过** | Node 无依赖测试，驱动真实服务、真实 ffprobe 与真实 ffmpeg HLS 转码 |

核心服务不需要 Node、Python、Java 或外部 Web 服务器：网页资源与 SQLite 都编进同一个二进制。FFmpeg 是**可选**的运行时组件，只负责元数据探测和按需转码；不安装 FFmpeg 时，扫描文件名和 NFO、直接播放、网页控制台仍然可用。

## 功能总览

### 媒体库

- **电影、剧集、音乐** 三类库，多路径，后台扫描，重新扫描会替换索引但绝不修改或删除你的媒体文件。
- 电影从文件名识别标题与年份；剧集从目录、季/集文件名建立 Series → Season → Episode 树；音乐建立 Artist → Album → Audio 层级。
- 支持同名 `.nfo`（movie / tvshow / episodedetails / album 等）、本地海报、背景图、封面、演员头像；有 ffprobe 时提取真实容器、时长、码率、分辨率、音视频流与标签。
- 列表、分页、排序、类型/年份/流派/演员筛选、搜索提示、相似推荐、继续观看、最新添加、下一集。

### 播放

- **直接播放优先**：MP4 视频和 MP3 音频以原文件流式发送，支持单段 `Range`（206 / 416）、`HEAD`、`ETag` / `If-None-Match`（304）、下载响应头。
- **外挂文本字幕**：SRT、WebVTT、ASS/SSA 字幕发现、语言/强制标记，按需转成 WebVTT 或 SRT，支持 `StartPositionTicks` 续播时间偏移。
- **可选 HLS 转码**：`PlaybackInfo` 返回 `TranscodingUrl`，ffmpeg 按需生成 MPEG-TS 分片与 event playlist；支持起播时间、指定音轨、最大码率约束、LRU 回收已结束任务、并发上限与空闲回收。
- **播放进度回传**：Playing / Progress / Stopped / Ping，自动维护继续观看、已播放状态和下一集。

### 用户与网页控制台

- 首次启动自动生成管理员和随机密码；PBKDF2-SHA256 密码哈希、随机会话令牌、过期与吊销、禁用用户立即失效。
- 每个用户独立的收藏、已播放、播放位置、最后播放时间；普通用户与管理员权限分离。
- 内嵌响应式 Web 界面（原生 HTML/CSS/JS，无 CDN、无前端构建链）：登录、首页精选、最近添加、分类浏览、搜索、收藏、详情、HTML5 播放器、字幕轨、管理员控制台。
- 控制台：库存统计、转码状态、媒体库增删改与扫描、用户增删改/启用停用/角色/改密、修改自己的密码、系统连接信息。

### Emby 协议面

已实现公开系统信息、用户登录与公开用户、视图与条目查询、详情/剧集别名、图片、直接流、字幕、PlaybackInfo、HLS、收藏/已播放/评分、UserData、播放回传、会话列表与注销等主要接口。完整逐项状态见 [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md)。

## 五分钟上手

### 1. 获取可执行文件

- **首选**：打开仓库的 [Releases](https://github.com/liangnianzhi/lumen-emby/releases) 页面下载对应平台文件。推送 `v*` 标签后，[release workflow](.github/workflows/release.yml) 会构建 Windows x64、Linux x64、macOS 二进制并附 SHA-256 校验和。
- 如果还没有可用 Release，或你想使用自己的平台，见 [docs/BUILD.md](docs/BUILD.md) 从源码构建。当前开发机已实际验证 Windows x64 的 release 构建与运行；其他平台由同一套 Rust 代码和 CI 配置覆盖，但尚未在本机会话中实跑。

### 2. 启动

Windows PowerShell（把路径换成你的媒体目录；FFmpeg 可选）：

```powershell
$env:LUMEN_MOVIES = 'D:\Media\Movies'
$env:LUMEN_TVSHOWS = 'D:\Media\TV'
$env:LUMEN_MUSIC = 'D:\Media\Music'
$env:LUMEN_FFMPEG = 'C:\Tools\ffmpeg.exe'
$env:LUMEN_FFPROBE = 'C:\Tools\ffprobe.exe'
.\lumen-windows-x86_64.exe
```

Linux / macOS：

```bash
LUMEN_MOVIES=/srv/media/Movies \
LUMEN_TVSHOWS=/srv/media/TV \
LUMEN_MUSIC=/srv/media/Music \
./lumen-linux-x86_64
```

第一次启动如果未设置 `LUMEN_ADMIN_PASSWORD`，终端会打印一次随机管理员密码，请立即保存。随后打开 **http://127.0.0.1:8096** 登录网页控制台。

### 3. 加入媒体

两种方式任选：

1. 启动时用 `LUMEN_MOVIES` / `LUMEN_TVSHOWS` / `LUMEN_MUSIC` 指定目录（多个目录用 `|` 分隔），Lumen 自动创建并扫描。
2. 启动后在网页 **Server console → Libraries → Add library** 填名称、类型和服务器本机绝对路径。保存后后台扫描，列表会显示条目数与最近扫描时间。

命名建议：电影目录 `片名 (年份)/片名 (年份).mp4`；剧集 `剧名/Season 01/剧名 S01E01.mp4`；音乐 `艺术家/专辑/01 - 曲名.mp3`。海报放 `poster.jpg`，背景 `fanart.jpg`，音乐封面 `cover.jpg`，元数据放同名 `.nfo`。

### 4. 用 Emby 客户端连接

在支持添加 Emby 服务器的客户端里填写 `http://<服务器地址>:8096`，使用 Lumen 的用户名和密码登录即可。Lumen 未内置 TLS：如果要跨公网或不可信网络访问，请放在 HTTPS 反向代理后面，并自行做好访问控制。

## 配置项

Lumen 只读环境变量，不要求配置文件。布尔值接受 `true/false` 语义值。

| 环境变量 | 默认值 | 作用 |
| --- | --- | --- |
| `LUMEN_BIND` | `0.0.0.0:8096` | HTTP 监听地址；仅本机使用建议 `127.0.0.1:8096` |
| `LUMEN_DATA_DIR` | `./data` | SQLite 数据库与临时转码分片目录；请指向持久、可写的位置 |
| `LUMEN_SERVER_NAME` | `Lumen` | 展示给客户端的服务器名 |
| `LUMEN_ADMIN_USER` | `admin` | 首次初始化管理员用户名 |
| `LUMEN_ADMIN_PASSWORD` | 自动生成 | 首次初始化管理员密码；之后修改密码请在控制台操作 |
| `LUMEN_FFMPEG` | `ffmpeg` | ffmpeg 路径；设为空字符串可显式禁用 HLS 转码 |
| `LUMEN_FFPROBE` | `ffprobe` | ffprobe 路径；找不到时退回文件名/NFO 元数据 |
| `LUMEN_TRANSCODE` | `true` | 是否允许协商转码 |
| `LUMEN_MAX_TRANSCODES` | `2` | 同时运行的转码任务上限（1–16） |
| `LUMEN_TRANSCODE_IDLE_SECS` | `120` | 转码任务空闲回收秒数（10–3600） |
| `LUMEN_TOKEN_TTL_DAYS` | `90` | 登录令牌有效天数 |
| `LUMEN_SCAN_ON_START` | `true` | 启动时是否扫描已有媒体库 |
| `LUMEN_MOVIES` | 未设置 | 自动种子电影库的目录，多个用 `|` 分隔 |
| `LUMEN_TVSHOWS` | 未设置 | 自动种子剧集库的目录 |
| `LUMEN_MUSIC` | 未设置 | 自动种子音乐库的目录 |
| `RUST_LOG` | `info` | 日志级别，例如 `warn`、`info`、`lumen=debug` |

数据目录里最重要的是 `lumen.db`；备份它即可保存用户、媒体索引和观看记录。转码子目录是临时文件，服务退出时会清理。

## 连接 Emby 客户端

Lumen 支持常见 Emby 认证与播放约定：

- 登录：`POST /emby/Users/AuthenticateByName`，请求体 `{"Username":"...","Pw":"..."}`，返回 `User`、`SessionInfo`、`AccessToken`、`ServerId`。
- 令牌：`X-Emby-Token`、`X-MediaBrowser-Token`、`Authorization`、查询参数 `api_key` 或 `X-Emby-Token`；直接播放 URL 自带 `api_key`，方便外部播放器。
- 路径和查询键按 ASCII 大小写不敏感处理，`/emby` 前缀可省略，空的可选参数视为未提供。
- 媒体列表使用 `QueryResult` 包装（`Items` / `TotalRecordCount` / `StartIndex`），`/Items/Latest` 与 `/Sessions` 返回裸数组，`/Items/Resume` 返回包装对象，与 Emby 客户端约定一致。

协议实现参考公开 Emby OpenAPI 与第三方客户端行为，调研笔记保存在 [docs/research](docs/research)。**本版本没有在真实 Emby 官方 App 或商业客户端上逐一认证**；如果你的客户端遇到兼容问题，请附上请求路径、请求头、响应和客户端版本。

## 项目结构

```text
src/
  main.rs        启动、环境配置、管理员初始化、优雅退出
  lib.rs         Axum 路由表与中间件顺序（规范化 → 鉴权 → 处理器）
  auth.rs        登录、令牌、会话、公开系统端点
  admin.rs       网页控制台专用管理 API
  items.rs       浏览、详情、筛选、收藏、已播放、UserData、回传
  dto.rs         Emby 风格 DTO、播放源协商、图片/流 URL 构建
  scanner.rs     目录遍历、命名解析、NFO/图片/ffprobe 入库
  probe.rs       ffprobe JSON 适配与流信息归一化
  nfo.rs         NFO XML 元数据解析
  media.rs       原文件流、Range/ETag、图片、字幕转换、HLS 响应
  transcode.rs   ffmpeg HLS 作业池、空闲回收、LRU 槽位复用
  db.rs          SQLite 模式、事务、查询、用户数据、迁移自愈
  web.rs         内嵌网页资源处理器
  ...            配置、错误、模型、参数、时间与工具模块
web/             无依赖原生 HTML/CSS/JS 管理界面与播放器
tests/e2e.mjs    真实 HTTP 协议端到端套件（22 项）
scripts/         媒体夹具生成与构建脚本
.github/         CI 与标签发布工作流
docs/            构建、兼容性、测试、测量与交接文档
```

请求处理链：`normalize_path` 先统一大小写并去掉可选 `/emby` 前缀，然后才交给 Axum 路由匹配；`auth_middleware` 校验公开路径白名单之外的令牌，并把 `AuthCtx` 注入请求。媒体数据只在扫描/查询时访问 SQLite；大文件直接流式发送，不整段读入内存。

## 文档导航

| 文档 | 内容 |
| --- | --- |
| [docs/BUILD.md](docs/BUILD.md) | 环境准备、各平台构建、发布配置与打包 |
| [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) | Emby 接口清单、认证/响应约定、与真实客户端兼容边界 |
| [docs/TESTING.md](docs/TESTING.md) | 单元测试、夹具生成、真实 ffmpeg E2E、排障 |
| [docs/MEASUREMENTS.md](docs/MEASUREMENTS.md) | 体积、空载内存原始数据、采样方法、尚未测量的项目 |
| [docs/HANDOFF.md](docs/HANDOFF.md) | 给未来无记忆会话的开发交接：现状、决策、坑、下一步优先级 |
| [docs/research/](docs/research/) | Emby 客户端契约调研原始笔记 |

## 已知边界

这是认真打磨的 v0.1.0，而不是宣称与 Emby 100% 等价：

- 网页界面文案目前为英文；文档以中文为主。
- 内嵌播放器使用浏览器原生 `<video>`：直接播放 H.264/AAC 等浏览器支持格式；转码回退输出 HLS，适用于原生支持 HLS 的客户端/浏览器，未打包 hls.js，因此 Chromium/Firefox 网页端不保证能播放转码流。
- 只识别外挂文本字幕，不提取内嵌字幕，不支持 PGS/VobSub 等图形字幕。
- 不联网抓取 TMDB/TVDB，仅用本地文件、NFO 与 ffprobe；没有 Live TV、插件市场、远程控制、DLNA、同步观看、离线下载转码。
- 转码固定为软件 H.264/AAC HLS 单档输出，不使用硬件加速；外部 ffmpeg 子进程的内存未计入上面的空载数字。
- 未做真实第三方客户端矩阵认证；管理控制台使用 Lumen 自有 `/lumen/admin/*` API，不是 Emby 标准管理接口。

完整且更具体的边界、设计决策与后续优先级在 [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md) 和 [docs/HANDOFF.md](docs/HANDOFF.md)。

## 许可证

[MIT](LICENSE) © 2026 liangnianzhi。Lumen 是独立项目，与 Emby LLC 无关联；Emby 是其各自权利人的商标。
