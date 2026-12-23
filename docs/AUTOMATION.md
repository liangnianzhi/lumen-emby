# Lumen 自动化、目录与字幕（v0.5.1）

> **v0.5 更新**：保留以下链接优先/显式下载机制及可选的[观看后回收](LIFECYCLE.md)、[Subsonic 音乐网关](SUBSONIC.md)，另新增 OpenList 来源与真正的云端转存。[转存与存储](TRANSFER.md) 已实现自有 115 官方上传/核验/播放/官方删除及 OpenList 驱动适配；v0.4 的「无上传、无云删除」不再是现状。非 TMDB 来源新增 `delivery: transfer`，目标库、目标存储、目录与 `keep/ephemeral` 可配置；本地 download 回收、字幕回收、remote 回收为独立开关，前者默认仍全关。仍不支持非官方 115 上传、跨账号盗版/秒传、Cookie 或绕过授权。

本文说明“资源从哪里来、媒体落在哪里、字幕如何补齐、哪些自动化没有做”。Lumen 只调用公开文档化的官方 API，不内置任何账号、API Key 或绕过授权的能力。

## 1. 四种工作方式

| 方式 | 适用来源 | 本地媒体落盘 | 说明 |
| --- | --- | --- | --- |
| 链接登记（默认） | RSS、Atom、直链、Telegram 频道、115 官方 API、本地 STRM | 不落盘 | 数据库保存来源引用；播放时由 Lumen 流式转发字节，仅字幕可能保存为小 SRT |
| 下载入库（显式选择） | RSS、Atom、直链、Telegram、115 官方 API | 落到所选实体库目录 | 兼容 v0.2，使用临时文件后原子改名；仍不转码 |
| 云端转存（显式选择 `transfer`） | 合法授权来源；OpenList 来源仅 link/transfer，不直接下载入库 | 暂存到 `data_dir/staging`，成功后清暂存；媒体副本在目标 OpenList/115 | 暂存→官方/适配上传→核验→链接条目；`keep` 或临时副本 `ephemeral`，后者仅在总闸门及远端回收启用时登记。详见 [TRANSFER](TRANSFER.md)。 |
| 目录订阅 | 官方 TMDB 榜单 | 只缓存元数据和远端图片地址 | 不产生媒体条目、不自动下载；可离线匹配已有链接的标题/年份 |

链接登记的来源必须指定已存在的目标媒体库。视频链接建议选 `mixed` 或 `movies`，音频链接建议选 `mixed` 或 `music`；当前不会把多个链接自动归并为剧集/季。`mixed`（链接媒体库）是纯索引库，不接受本地目录，也不做全库文件扫描。普通实体库仍由本地文件扫描或显式下载填充，也可以保留用户自己写的 `.strm`。

## 2. 减少持久化与写放大的具体做法

- 链接条目使用稳定的数据库 ID，不创建大的占位文件，也不把远端媒体复制进数据目录。
- HTTP/HTTPS 直链在播放请求到达时由服务器流式代理，支持 `Range`、`HEAD` 和 `416`；不缓存完整媒体，不写临时媒体文件。返回给 Emby 客户端的是 Lumen 自己的 stream URL，而不是上游签名地址。
- 115 播放在每次请求时重新换取临时下载地址；Telegram 使用已保存的 file_path 懒生成下载路径。轮询只登记引用，不请求媒体字节。
- TMDB 海报、背景图默认不落盘：图片接口返回 `307` 让客户端从 TMDB 图片 CDN 加载；数据库仅保留远端图片 URL 和引用标签。客户端必须能访问该 CDN。
- RSS 已发现的去重键写入独立 `auto_seen` 记录。删除已完成的下载任务或移除链接索引，不会忘记历史键；删除来源本身会连同该来源任务清理，重新添加来源属于新订阅。
- 链接转发产生的网络请求在内存中处理，不启动外部程序。短小外挂 SRT 是唯一可能新增的媒体相关文件（OpenSubtitles/Assrt 获取时）；用户也可删除相应任务/字幕文件，再扫描缺失项。
- 后台按轮询间隔检查到期来源，不在每次请求或每次下载后重扫全部媒体库。下载完成只扫描目标库，自动字幕只考虑刚完成的那一个条目。手动“扫库/补字幕”仍可显式触发，供本地大文件入库后使用。

## 3. 来源配置

管理台“媒体中心 → 自动化”中可选择来源。API 创建示例：

~~~json
{
  "name": "我的 RSS",
  "kind": "rss",
  "config": { "url": "https://example.test/feed.xml", "delivery": "link" },
  "target_library_id": "目标媒体库的 Id",
  "enabled": true
}
~~~

`delivery` 缺省为 `link`；要显式落盘写 `"delivery":"download"`。`enabled:false` 只保存，不自动轮询；仍可调用单次 poll 验证。`PATCH /emby/lumen/admin/sources/{id}` 合并 config；`bot_token` 与 `access_token` 为空时保留旧值，非密钥字段传 `null` 可删除，改来源配置会清除旧 cursor/last_error。不能改 kind。

### RSS / Atom

`config.url` 为订阅 URL；可选 `config.title` 是展示/登记标题提示。只解析有效 XML 且根为 rss、feed 或 RDF；HTML、无效 XML、忽略 magnet。识别 item 的 enclosure / media:content / 链接及 Atom `link rel="enclosure"`。通常是原生条目链接，不自动解析第三方网盘分享页。无扩展名时可按 enclosure MIME 补常见音视频扩展。链接模式条目标题取 feed 标题或文件名，音频入音频条目，视频入电影条目。

### HTTP/HTTPS 直链

`kind:"url"`，`config.url` 为媒体直链，可选 `config.title`。默认不请求媒体字节，只登记；实验/自用时须是你能合法访问的链接。服务端代理不做任意重定向绕过；上游非 2xx 或损坏由客户端看到错误。可直接登记直链，也可把直链写进本地 `.strm` 文件。

### 本地 STRM

实体库扫描时识别不大于 16 KiB 的 `.strm`：忽略 UTF-8 BOM、空行和 `#` 注释，取第一个非注释行，必须是带主机名的 http/https URL，末段扩展须为支持的音视频容器。只提取引用，不拉取媒体。文件本身是用户已有的小文本；扫描可为条目离线匹配已缓存的 TMDB 标题/年份，并关联数据目录里以前为该条目获取的外挂字幕。若删除了 STRM，对应扫描条目随重扫清理；重新加入后由去重历史决定是否再次登记。

### Telegram 官方 Bot API

`config`：`bot_token`（BotFather 令牌）、`chat_id`（数字 ID 或 @username）、可选 `api_base`（默认 `https://api.telegram.org`，可指向自建 Local Bot API Server）。

自建机器人并由其加入你有权管理的频道；Lumen 通过 `getUpdates` 读取 `channel_post` 与 `edited_channel_post`。它不登录个人账号、不抓取任意公开频道历史；通常只能收到机器人加入之后的新帖/编辑。只识别 video、document、audio 附件。轮询不下载附件，链接模式登记带内部 file_path 的引用，播放时懒生成官方下载路径。某条附件 getFile 失败（例如云端 Bot API 的下载文件大小限制或机器人无权限）只跳过该条并记 warning，同批偏移继续前移，避免一个坏消息卡住频道。v0.2 下载模式仍存在，用云 API 取文件时受官方的文件大小限制；需要更大文件时使用自建 Bot API 并遵守其要求。

### 115 官方 Open API

`config.access_token` 为官方授权的访问令牌；`folder_id` 可省略，默认根目录 `0`。渠道只适配官方开放平台：列出授权账号的目录文件，取得文件的 `pick_code`，播放时用 `POST /open/ufile/downurl` 换取新地址。它不解析 115 分享页面、不接收分享链接、不接管个人 Cookie、不逆向私有接口。115 公告自 2026-08-09 左右调整开放平台服务，申请资格、接口实际输出与配额可能变化；此来源轮询路径由本地 mock 覆盖；v0.5.1 的真实账号小规模实测针对官方上传、回放与回收，不等同于验证本来源全流程、全库枚举或批量拉取。真实证据与限制见[真实验证报告](REAL-VALIDATION.md)。当前不自动刷新 OAuth `refresh_token`；令牌过期需重新授权并更新。原始签名下载地址可能由上游保存在内部目标表用于登记/失败诊断，但 API 概览只显示“已隐藏”，实际播放始终重取并隐藏。不要将含登录/授权秘密的通用直链放进普通 URL 来源后用截图公开分享管理台。

### 官方 TMDB 榜单目录

`kind:"tmdb"` 是独立的元数据订阅，不需要目标媒体库；config 为 `media_type`、`chart`、`pages`（1–3，可省略默认1）：

- `movie`：`trending_day`、`trending_week`、`popular`、`top_rated`、`now_playing`、`upcoming`。
- `tv`：`trending_day`、`trending_week`、`popular`、`top_rated`、`on_the_air`、`airing_today`。

设置中填自己的 **TMDB API v3 Key**；可选 `zh-CN`、地区 `CN`（只对适用榜单传 region）。`tmdb_api_base`、`tmdb_image_base` 为高级选项，默认官方 `https://api.themoviedb.org/3` 与 `https://image.tmdb.org/t/p`。轮询拉取所选榜单并合并到本地目录缓存；同一订阅的榜单数据刷新并保留历史已入条目，手动“清空缓存”只清条目，不删除订阅。标题、原文名、年份、简介、评分、海报/背景远端路径可用于目录展示，已有 STRM/链接登记时按标题+年份离线匹配缓存并补齐这些元数据，不产生额外联网查询在普通扫描中。

归因是使用 TMDB API 的条件：界面显示 “This product uses the TMDB API but is not endorsed or certified by TMDB.” 并提供官方标识及 https://www.themoviedb.org/ 链接。本产品未获 TMDB 认可或认证。Key 只写不读，不进入概览/日志；TMDB 请求错误会移除可能含 Key 的 URL。缓存遵循不超过约 180 天的边界（实现设置 TTL，过期刷新）；实际服务可用性与条款仍以 TMDB 官方为准。

### 豆瓣、SubHD 与其他目录

- **豆瓣**：没有找到面向个人开发者、可自助申请 Key 的官方开放 API。公开网页抓取既不稳定也可能违反服务条款；因此没有实现豆瓣抓取、自动登录或验证码绕过。可手动从合法公开页面发现感兴趣的作品，再通过官方 TMDB 查找元数据（若该作品被收录）。
- **SubHD**：当前主域名 `https://subhd.me/`，未发现公开官方开放 API；其 robots.txt 对 `/api/`、`/down/` 等路径有禁止抓取规则。未实现自动搜索/下载/登录，不绕过 Cloudflare 或验证。你可以在浏览器自行访问官网、人工判断字幕授权与适配后使用；不要把账号 Cookie 或验证令牌交给 Lumen。OpenSubtitles 与 Assrt 是已有官方接入的字幕服务；SubHD 只是一种人工入口建议，不是内置适配器。

## 4. 链接解析、Emby 协议与图片

链接模式在目标库创建 Emby Movie（视频）或 Audio（音频）条目，`Protocol:"Http"`、原生 `Container` 来自扩展名；`PlaybackInfo` 只提供 `DirectStreamUrl`，`SupportsTranscoding:false`，没有转码/HLS。没有真实探测上游字节前不伪造 codec、宽高、声道。播放 URL 形如 `/emby/Videos/{Id}/stream.{ext}?static=true`（音频对应 Audio 路由），需要 Range 的客户端可以在同一代理上拖动；不存储媒体在内存之外，响应头仅转发必要元数据并加 `Cache-Control: private, no-store`。Range、HEAD 等能力经本地 mock 真实 HTTP 字节验证；未在每一种第三方 Emby app 上逐一实机认证。

删除链接只删除 Lumen 索引及该条目的本地用户数据/引用目标，不删除上游文件，也不清除已见去重键。移除后同来源轮询不会自动重新登记；需要重新订阅应重新添加来源或自行处理去重记录。删除实体媒体库仅删索引，绝不删除用户源文件；孤儿目标引用自动回收。

## 5. 字幕探测与补齐

### 已有字幕的低成本探测

- 本地扫描仍用纯 Rust 解析容器基础信息；对支持的 MP4/MOV/M4V/3GP 和 MKV/MKA/WEBM，探测器同时只读定位字幕轨头：MP4 `tx3g/text/wvtt/stpp/ttml/c608/c708/clcp/subp/dvd` handlers，MKV `S_TEXT/*`、ASS/SSA、PGS、VobSub、DVB 等 codec id。内置轨作为 `MediaStreams` 中 `Type:"Subtitle"`、`IsExternal:false` 通告，携带 codec、语言、标题、default/forced。WebM 等仅保证探测已实现的容器；未知格式不猜测。
- **内嵌字幕只识别与通告，不提取为外挂 SRT，不转码，不保证客户端能渲染图形字幕轨。** 通告的文本 codec 如 mov_text、subrip、ass、vtt 是 demux 时给客户端的提示；实际是否显示由第三方客户端/浏览器对容器和轨道支持决定。
- 外挂字幕从已配置实体目录旁的文件和 Lumen 获取的 SRT 记录生成 `DeliveryUrl`，`IsExternal:true`。中文字幕识别语言以 `zh*`、`chi`、`zho`、`chs`、`cht`、`chinese` 为主，也看内嵌轨语言。已有任一中文外挂或中文内嵌轨时，手动补字幕和自动补字幕都会跳过该条目；其他语言内嵌不会阻止补中文外挂。反过来目前只看语言，不进行人工听译校对或翻译匹配质量判定。

### 自动补齐

设置键：`auto_subtitles` 开关；OpenSubtitles：`os_api_key`、可选 `os_username`/`os_password`、高级 `os_api_base`；Assrt：`assrt_token`、高级 `assrt_api_base`。密钥只写不读；显式空密码保留旧值，用户名空可清除；改 API 基地址会清除该提供方旧凭据，必须在同一次保存重新输入（防止把已存密钥发到任意地址）。清除提供方设置可单独撤销。

- 手动“补齐字幕”按提供方遍历现有电影/剧集条目（上限 1000，仅缺中文且有媒体的条目）；已经完成且字幕文件仍存在的任务不重复排队；若文件被删则允许重新获取。自动开关开启时，**新登记的链接条目**只排队一次所配置提供方；下载入库仅针对刚完成的条目排队，不整库重排历史 not_found。不会因为重启或每次轮询盲目重试所有失败项。
- OpenSubtitles REST：使用 API Key、可选登录 JWT；电影按 IMDb/TMDB id 或名称，剧集按父 id 或剧名+季+集，并可用本地文件 hash/size；按中文语言搜索，取首个候选的 file_id 调下载接口得到临时链接，随后用**不带 API Key/Bearer 的独立客户端**跟随该下载链接。支持 ZIP（仅常用 deflate）内存解包择 SRT；限流自动退避。凭据、下载链接和配额以官方账户为准。
- Assrt（assrt.net）：Bearer token，搜索中文候选、剧集要求候选文本明确匹配季集标记（如 S01E02、1x02）以防拿错集；嵌套语言提示识别简繁；串行节流默认每请求 3100ms，HTTP/业务限流码（含 30900/429）会退避并自动重排到以后；详情/下载同源才发送令牌，跨主机不带凭据；只接受文本 SRT 或可解包 ZIP，RAR/7z 等返回明确失败。字幕服务由 assrt.net 提供。
- 保存：仅 UTF-8/UTF-16/GB18030 等文本解码后且包含合法 SRT 时间轴才会写入，不覆盖已有同名文件。本机视频保存同目录 `{主文件名}.zh-Hans.srt` 或 `{主文件名}.zh-Hant.srt` 后重扫该库；链接条目没有本地视频目录，保存在 `LUMEN_DATA_DIR/subtitles/{条目Id}.{语言}.srt`，只增量更新该条目外挂轨，不扫库。STRM 条目重扫会重挂数据目录中已完成且仍存在的字幕。简繁提示只是按候选语言/文本归类，不做文字转换；不自动改帧率或时间轴，不发送凭据到 CDN/外链主机。失败的下载只清临时 .srt.part，不产生半成品轨道；任务终结状态与细粒度错误在管理台显示并脱敏。v0.4 若按[生命周期策略](LIFECYCLE.md)启用了字幕回收，由字幕提供方新保存且随条目到期的受管 SRT 会被安全回收并解除索引；删除来源或库本身不追溯删字幕，其他字幕也不误删。
- 本仓库没有任何真实 OpenSubtitles 或 Assrt 账号，也未在交付时消耗真实 API 配额；两者仅由本地模拟服务器验证请求格式、流程、限流、繁简归档、原子保存和脱敏。真实服务域名、认证响应、候选质量和字幕授权需你自行用合法账号核验。

## 6. 可靠性与资源边界

- 每个来源独立锁防止重复并发轮询；调度器仅对到期启用来源发起非阻塞轮询，慢来源不会在锁上堵住别的来源。损坏订阅产生错误而不是清空 last_error。
- 下载模式限制连接和读空闲时间、总时限、大小上限；不完整长度或 HTML/JSON 伪装内容会失败并清理 `.part`。失败任务只可手动/API 重试；链接模式没有下载任务。流式代理字节按请求转发，不缓冲整个视频。
- 字幕工作器每次取一个到期任务，失败/限流有界记录与退避。数据库为本地 SQLite；不要求 Redis、消息队列、外部守护进程或 FFmpeg。运行时只有一个 Lumen 进程。
- “低占用”是指应用本身小型且没有转码/媒体持久化；不是无限并发下载保证。大量同时播放或下载仍受带宽、上游限流与操作系统网络缓冲影响；CPU/内存数值仅在空载条件实测，详见 [MEASUREMENTS.md](MEASUREMENTS.md)。
- **安全边界**：为满足局域网免登录，管理 API 与媒体 API 默认对能访问端口的设备开放；没有多用户权限隔离、HTTPS、CSRF/恶意站点防护或密钥加密保险箱。数据库包含已配置的令牌/密钥/上游引用，请限制文件权限、备份与分享。只在可信局域网或防火墙白名单使用，不要把该端口映射到公网。不要把真实密码或密钥贴到 issue/聊天中。
