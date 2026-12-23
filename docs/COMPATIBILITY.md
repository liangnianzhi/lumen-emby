# 协议与兼容性说明（v0.5.1，Emby + Subsonic）

> v0.5 保留本页 v0.4 的协议实现范围，并沿用至 0.5.1（该补丁修复真实 115 回放定位与手动回收统计，不新增协议）。新增的是云端资源流转/管理 API，不改变 `/emby`、`/rest` 认证轮廓：OpenList `openlist` 与自传 `cloud115_upload` 产物作为虚拟可播条目，音频/视频仍无转码。远端适配和未验证边界见 [TRANSFER](TRANSFER.md)，不要把 v0.5 的存储适配当作新增 Emby 官方认证或更多客户端实联。v0.5.1 对真实 115 自传音频探针验证了同一媒体代理的 Range/完整字节响应；仍未实联第三方 Emby 客户端，证据见[真实验证报告](REAL-VALIDATION.md)。

Lumen 用 Rust 从零实现面向自用浏览、直接播放与媒体自动化的 Emby 风格 HTTP API。本页说明当前**实际实现范围**，不是 Emby 官方认证，也不代表每款商业客户端已逐一实测。v0.1 的转码、HLS、登录后台已删除；v0.2 的密码/用户管理界面也不再由网页或路由暴露。实现见 [lib.rs](../src/lib.rs)、[media.rs](../src/media.rs)；历史调研在 docs/research，仅作背景。v0.4 另在同一进程新增 [Subsonic/OpenSubsonic 音乐网关](SUBSONIC.md)，使用独立的 /rest 路由与凭据；它不是 Emby 的一部分，也不消耗 Emby 的 LAN-open 免登录。

## 1. 访问模型与路径

- 默认监听 <code>0.0.0.0:8096</code>，纯 HTTP，无内置 TLS。设计为可信局域网自用。管理 API 同样局域网开放，**不是公网多租户安全边界**。
- LAN 无需登录。中间件把请求关联到唯一本地用户（默认“客厅”，LUMEN_LOCAL_USER 可改）；没有实际密码或角色系统。/Users/Public、/Users/Me、/Users/{id} 返回该用户，HasPassword/HasConfiguredPassword=false。
- 兼容会先登录的客户端：/Users/AuthenticateByName、/Users/Authenticate、/Users/{id}/Authenticate 接受调用并签发 30 天可选令牌，但**忽略输入的用户名和密码**。LAN 无令牌仍可用；有效令牌可关联播放会话。令牌可通过 X-Emby-Token、X-MediaBrowser-Token、Authorization 或查询参数 api_key、X-Emby-Token 提供。/Sessions/Logout 只撤销该可选令牌，不锁住无令牌访问。
- /emby 前缀可省略；中间件先规范化路径再路由，路径段与查询键按 ASCII 大小写不敏感，可忽略部分尾部空白。故 /emby/Items/... 与 /Items/... 均可。JSON 响应字段主要 PascalCase；管理写接口请求体字段通常 snake_case，接受情况按各接口实际定义。
- 缺失条目 404，非法参数/配置 400，活动任务不允许删除 409，远端不可用 503；旧转码 HLS master 等不再提供，返回 404。

## 2. 标准协议与兼容路由

下表省略可选 /emby 前缀；路径参数写作 {id}。没有实现的接口落到统一 404，不伪造成功。

### 2.1 系统与身份

| 方法 | 路径 | 行为 |
| --- | --- | --- |
| GET | /health | Lumen 存活 JSON，含版本等轻量信息。 |
| GET | /system/ping | Emby 风格握手字符串，为客户端兼容保留。 |
| GET | /system/info/public、/system/info | 服务名、版本、ServerId、启动时间等。 |
| GET | /users/public、/users/me、/users/{id} | 本地用户与 LAN 身份。 |
| POST | /users/authenticatebyname、/users/authenticate、/users/{id}/authenticate | 兼容登录；签可选令牌，不验证密码。 |
| GET/POST/DELETE | /sessions 列表、/sessions/capabilities(/full)、/sessions/logout、/sessions/{id} | 浏览/更新/撤销真实可选会话，支持客户端上报能力。 |

没有真正可用的用户新建、密码修改、用户删除路由；旧用户管理页已移除。

### 2.2 浏览、搜索与个人状态

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| GET | /users/{uid}/views | 用户媒体库视图，包装为 QueryResult。 |
| GET | /users/{uid}/items | 核心查询：ParentId、Recursive、IncludeItemTypes、ExcludeItemTypes、SearchTerm、NameStartsWith、Genres、Years、Studio(s)、SortBy、SortOrder、StartIndex、Limit、Fields、Filters、IsFavorite、IsPlayed、MinCommunityRating 等已实现过滤/排序/分页。 |
| GET | /users/{uid}/items/resume | 有未看完播放位置的继续观看条目；包装 QueryResult。 |
| GET | /users/{uid}/items/latest | 最近加入的裸数组，Limit 等参数。 |
| GET | /users/{uid}/items/{id}、/items/{id} | 条目详情、UserData、媒体流、可播放源。 |
| GET/POST | /users/{uid}/items/{id}/userdata | 读取/显式更新收藏、已播、播放位置。 |
| GET | /items/{id}/similar | 相似条目，使用本地元数据，不是在线推荐。 |
| GET | /shows/nextup、/shows/{id}/nextup、/shows/{id}/episodes、/shows/{id}/seasons | 下一集、剧集/季别名，常用参数按实现接收。 |
| GET | /search/hints、/genres、/studios、/years | 搜索提示与分类汇总。 |
| POST/DELETE | /users/{uid}/favoriteitems/{id}、/playeditems/{id}；POST .../delete 别名 | 收藏、已播切换，兼容老客户端 POST 删除写法。 |
| POST/DELETE | /users/{uid}/items/{id}/rating | 用户评分写入/清除，无在线评分系统。 |

QueryResult 包含 Items、TotalRecordCount、StartIndex 等；Latest 为数组。UserData 使用 IsFavorite、Played、PlayCount、PlaybackPositionTicks、LastPlayedDate。续播、临近结尾自动已播、NextUp 推进对本地及链接条目共用索引模型。后端是单用户数据，不会因其他 UID 请求而变成多用户隔离。

### 2.3 图片

| 方法 | 路径 | 行为 |
| --- | --- | --- |
| GET/HEAD | /items/{id}/images/{image_type} 与 /.../{image_type}/{index} | Primary/Backdrop 等本地图片、剧集级回退等；返回真实字节/相应 Content-Type，支持 ETag/If-None-Match→304。 |
| GET/HEAD | /items/{id}/images/{image_type}/{index}/{tag}/{format}/{mw}/{mh}/{pct}/{unplayed} | 兼容扩展尺寸路径，接受客户端生成形式。 |
| GET | /items/{id}/download、/items/{id}/file | 原始媒体附件下载；远端代理加附件名且不落盘。 |

v0.3 TMDB 链接元数据只存图片远端 URL 与稳定标签。对应图片路由命中 remote_url 时返回 **307 Temporary Redirect + Location** 到外部 CDN（仍带 ETag/304 语义）；不在 Lumen 下载、缩放或缓存海报。中文网页目录卡直接加载外链图片。离线上游不可用时是否还有图取决于客户端缓存，不保证与本地海报视觉相同。此路径不执行图片转码编码，只交付已有资源或重定向。

### 2.4 播放协商、字节直出与外挂字幕

| 方法 | 路径 | 行为 |
| --- | --- | --- |
| GET/POST | /items/{id}/playbackinfo | 接受常见查询及 DeviceProfile JSON，返回 MediaSources；选 direct 源。 |
| GET/HEAD | /videos/{id}/{file}、/videos/{id}/{source}/{file}、/audio/{id}/{file} | 原文件或远端链接字节；接受 static、MediaSourceId 等查询参数。 |
| GET | /items/{id}/download、/items/{id}/file | 同上附件式。 |
| GET/HEAD | /videos/{id}/subtitles/{index}/{file}、/videos/{id}/{source}/subtitles/{index}/{file} | 外挂/已完成 SRT 转 VTT 交付；支持时间偏移查询参数；返回适配的长度/内容类型。 |

- MediaSources 提供 Path、Protocol、Container、RunTimeTicks（已知时）、MediaStreams、DirectStreamUrl、SupportsDirectPlay/SupportsDirectStream 等；SupportsTranscoding=false，不提供 TranscodingUrl。没有视频/音频转码，不存在 HLS 会话与 master.m3u8。
- 本地文件直出支持 Range 206、HEAD、Content-Range、Content-Length、Accept-Ranges；普通非 Range GET 可条件请求 ETag→304，坏 Range→416；视频/音频流式文件读取，不整段加载进堆。下载/附件使用对应内容处理。
- 链接条目播放时由 Lumen 用当前有效引用 GET 或 HEAD 上游。转发客户端 Range 与上游 200/206/416、Content-Type、Content-Length、Content-Range、Accept-Ranges、ETag、Last-Modified 等必要响应；加 private,no-store 与 nosniff。字节块从上游流式转发，不先下载完整电影、不持久化媒体缓存；失败映射 503 并提供中文原因，不把含密钥的真实上游 URL 回给客户端。实际能否拖动由上游是否支持 Range 决定。
- 远端链接与本地文件使用同一 direct/PlaybackInfo 入口。浏览器原生仅支持它能解码的媒体；后端不生成 HLS。

### 2.5 播放签到

POST /sessions/playing、/sessions/playing/progress、/sessions/playing/stopped、/sessions/playing/ping 接受 ItemId、MediaSourceId、SessionId/PlaySessionId、PositionTicks、IsPaused、IsMuted、PlayMethod 等常用字段。持久化播放位置、已播状态、用户数据与会话；刷新网页或第三方客户端重新查询能读到。不实现远程控制其他客户端、离线同步下载或公网会话管理。

**v0.4 生命周期观测**：播放/进度等活动的 emby 会话仍按原语义保存；播放事件及实际媒体字节 GET/Range 会更新内部生命周期租约，在具体会话之外记录受管资源的所有权。`Sessions/Playing` 与媒体访问提供活跃信息，`Sessions/Playing/Stopped` 进入停止宽限；缺少 Stopped 的客户端由空闲阈值覆盖。停止通知与查看记录不等于立即删除，也不递归删除任意本地影片；默认下载/字幕回收关闭。该行为见 [LIFECYCLE.md](LIFECYCLE.md)，Subsonic scrobble 与原始音频访问的对应关系见 [SUBSONIC.md](SUBSONIC.md)。

## 3. 条目来源与链接优先模型

链接优先语义自 v0.3 引入，v0.4 沿用；新增的是可选生命周期账本与音乐协议。它是 Lumen 内部来源语义，不是 Emby 标准中的官方 link 协议。客户端仍通过同一 Items/Images/PlaybackInfo/Sessions 读取。内部区分：

| 机制 | 媒体与图片持久化 | 能提供的信息 |
| --- | --- | --- |
| 本地实体文件扫描 | SQLite 元数据；不复制媒体/图片。 | 纯 Rust 探测支持容器的时长、部分 codec/宽高/声道等；读取 NFO。 |
| 实体库 STRM 指针文件 | 只读极小文本 URL，登记不透明 target；不拉媒体、不存海报。 | 由引用/扩展/已缓存 TMDB 推断；不读取远端字节，不知道真实流/内嵌字幕。 |
| 链接登记 link（默认） | 只留数据库引用；TMDB 命中仅补元数据与外链图；不下载或转存媒体。 | 保守的 Video 或 Audio 占位流与容器类型；不伪造 codec、宽高、声道、时长。 |
| 显式下载 download | 唯一通常写媒体的模式，流到 .part 后原子改名再扫描；供用户明确要求落盘的场景。 | 对真实文件做原生探测，随后增量自动匹配字幕。 |

- **纯链接库 mixed**：不带本地目录、不做文件扫描；接收视频→Movie、音频→Audio 链接。普通 movies/music 库可同时有扫描条目和链接虚拟条目。当前不把多个零散链接自动合并成 Series/Season/Episode 或专辑层级。不匹配的库类型/扩展计入 Skipped，不硬造一个播放条目。
- 链接条目有稳定 ID、标题、年份提示、扩展容器、大小（上游提供时）、可播放引用；origin=link 不会被普通扫描当成本地缺失条目清理。STRM 由实体库扫描得到，origin仍为扫描来源，但 media.link_id 指向不透明 HTTP target；重扫能保留链接身份及已保存字幕关联。
- 写入链接登记时 TMDB 仅按**标题+年份**匹配已有缓存，普通轮询/扫描不逐部请求在线详情。命中补简介、评分、年份、TMDB id、远端海报/背景；未命中仍可登记，只是元数据更少。TMDB 榜单本身仅是目录缓存，不是可播放媒体，必须另有合法来源提供资源。
- auto_seen 持久去重独立于任务/条目列表，删除完成任务或虚拟条目不会让同一来源下一轮立刻重复新增。移除链接条目清其引用/用户数据并保留去重记录；可重新轮询新增来源或换命名空间。删除来源不再新增，不撤销已下载文件，也不删除上游真实资源；已登记虚拟条目的索引由链接删除操作单独管理。
- TMDB 清空缓存只清目录，订阅与设置保留，下次轮询再填。链接可用性由外部服务决定；签名过期、原来源删除、上游拒绝都可能导致播放 503，需更新来源后重试。

## 4. 字幕模型

- **本地外挂字幕**：扫描同目录命名/语言，出现在 MediaStreams（Type=Subtitle，外挂交付 URL），经字幕路由转 WebVTT；SRT→VTT 与 StartPositionTicks 参数已有协议测试。
- **本地内嵌文本字幕探测**：纯 Rust 只读容器轨表，识别 MP4 系列与 Matroska/WebM 的常见文本及部分位图字幕标识，通告 Codec、Language、Title、Default/Forced（可读时）、IsExternal=false 等。检测到中文内嵌后自动匹配认为已有中文，跳过字幕站请求。**通告内嵌轨不等于 Lumen 会抽取/烧录/提供额外外挂下载**；第三方客户端能否显示或选择取决于它对该原始文件/容器的能力。远程链接未下载内容，不会通告未观察到的内嵌轨。
- **外挂文本自动化**：OpenSubtitles REST 或 Assrt；只接受通过时间轴校验的文本 SRT（支持常见编码解码、ZIP 常用 deflate 内存解包）。RAR/7z、ASS/SSA/WebVTT 等不从压缩包冒充 SRT；不抽 PGS/VobSub/位图，不自动改帧率或简繁转换；任务失败/未找到/限流退避在管理 API 可见。两提供方仅本地协议 mock 验证，未用真实账号验收。
- **保存位置与通告**：显式下载入库尽量保存到视频同目录的主文件名.zh-Hans.srt 或 .zh-Hant.srt，再重扫库；失败清理 .part，不覆盖已有同名。远程链接没有本地视频目录，文本保存到 LUMEN_DATA_DIR/subtitles/{ItemId}.{语言}.srt，只增量更新该条目 media.subtitles，设置轨道索引/title/default 后 upsert 该条目，不扫描全库；随后 Emby 字幕路由与 MediaStreams 可通告它。新保存的受管字幕在 v0.4 开启回收并到期时可解除轨与标记任务，见生命周期指南。删链接/库不承诺自动清理已保存小 SRT；文件被删后可手动重新排队。只持久化字幕文本是有意的最小落盘，不是缓存影片。

## 5. 自定义管理 API（非 Emby 标准）

用于中文内置控制台，与第三方客户端无关。路由见 [src/lib.rs](../src/lib.rs)，均有可选 /emby 前缀、LAN 开放。操作流程与配置示例见 [AUTOMATION.md](AUTOMATION.md)。

| 方法 | 路径（前缀 /lumen/admin） | 用途与返回 |
| --- | --- | --- |
| GET | /overview | Version、ServerName、Bind、TotalItems/ItemCounts、Libraries、LocalUser、Access、MetadataProbe、Transcoding{Enabled:false}、Links 计数。 |
| GET/POST | /libraries | 列表 / 创建 {name,collection_type,paths}；movies/tvshows/music 或 mixed。mixed 不接受 paths，普通库必须非空有效目录；创建普通库后异步首次扫描。 |
| PUT/PATCH/DELETE | /libraries/{id} | 改名或普通库改 paths（类型不可改）；mixed paths 清空不扫描；删除只清索引不删真实文件；普通库变更触发扫描。 |
| POST | /libraries/{id}/scan | 普通库按需扫描（扫描互斥），返回扫描统计；mixed 无需本地扫描，网页隐藏按钮。 |
| GET | /automation | Sources/Jobs/Subtitles 脱敏投影、Settings（凭据配置状态/布尔，不含秘密；含回收与音乐网关布尔）、Counts、Links、Catalog、Lifecycle（Policy/Totals/Leases/Resources）。 |
| POST | /sources | {name,kind,config,target_library_id,enabled?}；kind=rss、atom、url、telegram、cloud115、tmdb。非 tmdb 必须绑定存在库。返回 {Source}。默认 link，仅 config.delivery=download 才显式下载；tmdb 只写目录缓存。enabled=true 时立即触发异步轮询。 |
| PUT/PATCH/DELETE | /sources/{id} | 合并更新名称/enabled/target_library_id/config；kind 不可改；密钥空字符串保持旧值，其他键按合并规则，url/feed 的 title 可显式 null 清除。配置变化清 cursor/last_error；返回 {Source} 或删除 204。 |
| POST | /sources/{id}/poll | 等待该来源本轮结果（每来源独立互斥），{Ok,Discovered,Queued,Linked,Skipped,Partial,Warnings} 或 {Ok:false,Error}（脱敏）；tmdb 返回入目录计数。 |
| POST | /jobs/{id}/retry；DELETE /jobs/{id}；POST /jobs/clear-finished | 显式下载队列：仅 failed 可重试为 queued；仅非活动可删，活动 409；清历史不移除 auto_seen。 |
| DELETE | /links/{ItemId} | 仅删 origin=link 的虚拟条目、内部引用与其用户数据；不存在或非链接 404。不删除外部真实文件、STRM 原文件或下载入库条目。 |
| DELETE | /catalog | 清空 TMDB 缓存条目，返回 {Removed}；订阅与设置保留。 |
| POST | /subtitles/scan；/:id/retry；DELETE /:id | 手动按 provider 排队缺中文的条目；重排 failed/not_found，已保存文件缺失的 completed 也可重排；非 queued/working 可删，活动 409。 |
| PUT | /settings | 局部更新字幕/DB/TMDB 配置、Subsonic enabled/username/password 或 clear_subsonic 以及 lifecycle_enabled/reclaim_downloads/reclaim_subtitles/grace_secs/idle_secs（范围 0–604800）；返回 automation 快照，不回显密钥。字段名以 [LIFECYCLE.md](LIFECYCLE.md) 和 [SUBSONIC.md](SUBSONIC.md) 为准；非法字段值原子拒绝，不留下部分设置。 |
| POST | /lifecycle/sweep | 管理员立即运行同一回收检查，返回 Reclaimed/BytesSaved/Errors；不会提前回收未到期的资源。 |

补充契约：Telegram bot_token、115 access_token 不出现在 Sources.Config；ConfiguredSecrets 只列哪些键已配置。任务 URL 对 Telegram 掩码、115 快照固定隐藏临时签名；管理快照不返回字幕密码/Key/TMDB Key。设置中的空值：显式空 os_username/base 可清除，空密钥/密码保留旧值。更换 os/assrt/tmdb API 基础地址会先撤销该服务旧凭据，需同请求或以后重新提供，防止自动把旧凭据发往新主机。这是 LAN 无登录下的防误用机制，但不能替代可信网络隔离。
