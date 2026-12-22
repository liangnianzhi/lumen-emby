# Emby 协议兼容性

本文描述 Lumen v0.1.0 **实际实现并有代码/测试依据**的协议面。不是 Emby 官方兼容认证，也不是完整 Emby API 镜像。

## 调研依据

- 官方公开 Emby.SDK OpenAPI：<code>info.version 4.10.2.0</code>，约 433 条路径、338 个 schema。
- 第三方客户端 <code>e2-emby-client</code> 的调用行为。
- 以上资料整理在 [research/emby-contract-notes.md](research/emby-contract-notes.md) 与 [research/client-api-notes.md](research/client-api-notes.md)。
- **没有抓取或逆向真实 Emby Server 的运行时流量，也没有在官方 Emby App 上认证。** 第三方客户端假设需用真实客户端实测补齐。

## 通用约定

| 约定 | Lumen 行为 |
| --- | --- |
| 路径前缀 | <code>/emby</code> 可选；<code>/emby/System/Info/Public</code> 与 <code>/System/Info/Public</code> 等价 |
| 大小写 | 路径段与查询键按 ASCII 大小写不敏感；处理器仍输出 Emby 风格的 PascalCase 字段 |
| 空参数 | 空白可选参数视为未提供，不因空字符串报错 |
| JSON | UTF-8；错误为 JSON 而非 HTML；404 未知路径同样 JSON |
| 令牌 | <code>X-Emby-Token</code>、<code>X-MediaBrowser-Token</code>、<code>Authorization</code>（可带 <code>Token</code> / <code>Bearer</code> 约定）、查询 <code>api_key</code> / <code>X-Emby-Token</code> |
| 会话 | 登录签发随机会话令牌并入库；TTL 默认 90 天；注销、删会话、改密/禁用/删除用户会撤销相应令牌 |
| 鉴权失败 | 缺少/无效/过期/已撤销令牌返回 401；权限不足 403；校验失败 400；冲突 409 |
| 密码 | PBKDF2-SHA256 哈希存储；API 不明文回传密码 |
| 请求体上限 | 默认 2 MiB |

### 公开路径

<code>/</code>、<code>/health</code>、<code>/favicon.ico</code>、<code>/web*</code>、<code>/system/info/public</code>、<code>/system/ping</code>、<code>/users/public</code>、<code>/users/authenticatebyname</code>、<code>/users/authenticate</code>、<code>/users/{id}/authenticate</code>、<code>/users/{id}/images/*</code>。其余路径需要有效令牌。

## 已实现接口

### 系统与认证

| 方法与路径（省略 /emby） | 作用 / 返回 |
| --- | --- |
| <code>GET /System/Info/Public</code> | 服务器 Id、名称、版本、本机地址、操作系统等公开信息 |
| <code>GET /System/Info</code> | 已认证的系统信息 |
| <code>GET /System/Ping</code>、<code>GET /health</code> | 存活探测；<code>/health</code> 是 Lumen 运维扩展 |
| <code>GET /Users/Public</code> | 裸数组；仅公开展示所需字段，含是否设置密码 |
| <code>POST /Users/AuthenticateByName</code> | 体 <code>{"Username","Pw"}</code>；返回 <code>User</code>、<code>SessionInfo</code>、<code>AccessToken</code>、<code>ServerId</code> |
| <code>POST /Users/Authenticate</code>、<code>POST /Users/{Id}/Authenticate</code> | 按用户 ID 的认证别名，体 <code>{"Pw"}</code> |
| <code>POST /Sessions/Logout</code> | 撤销当前令牌，204 |
| <code>GET /Users/Me</code>、<code>GET /Users/{Id}</code> | 当前用户/指定用户 DTO |
| <code>GET /Sessions</code> | 裸 SessionInfo 数组 |
| <code>POST /Sessions/Capabilities[/Full]</code> | 记录会话能力 |
| <code>DELETE /Sessions/{Id}</code>、<code>POST /Sessions/{Id}</code> | 删除指定会话 |

登录请求可带 <code>X-Emby-Authorization: Emby Client="...", Device="...", DeviceId="...", Version="..."</code>，会话 DTO 保留客户端、设备、版本等展示信息。

### 用户内容与发现

| 方法与路径（省略 /emby） | 作用 / 返回 |
| --- | --- |
| <code>GET /Users/{uid}/Views</code> | 媒体库视图，<code>QueryResult</code> 包装 |
| <code>GET /Users/{uid}/Items</code> | 递归/父级条目查询、筛选、搜索、排序、分页，<code>QueryResult</code> 包装 |
| <code>GET /Users/{uid}/Items/Resume</code> | 继续观看，带用户播放进度 |
| <code>GET /Users/{uid}/Items/Latest</code> | 最新添加，**裸数组** |
| <code>GET /Users/{uid}/Items/{id}</code> | 当前用户上下文中的条目 DTO |
| <code>GET/POST /Users/{uid}/Items/{id}/UserData</code> | 读取或更新收藏/已播放/播放位置等用户数据 |
| <code>POST/DELETE /Users/{uid}/Items/{id}/Rating</code> | 喜欢/不喜欢评分 |
| <code>GET /Items/{id}</code> | 条目详情，含 MediaSources、MediaStreams、UserData 等 |
| <code>GET /Items/{id}/Similar</code> | 相似条目 |
| <code>GET /Shows/NextUp</code>、<code>GET /Shows/{seriesId}/NextUp</code> | 下一集；看完当前集后推进 |
| <code>GET /Shows/{seriesId}/Seasons</code>、<code>/Episodes</code> | 剧集季/集别名 |
| <code>GET /Search/Hints</code> | 搜索建议 |
| <code>GET /Genres</code>、<code>/Studios</code>、<code>/Years</code> | 发现维度 |

条目查询由数据库完成，不把整个库加载进内存。常用 <code>Recursive</code>、<code>ParentId</code>、<code>IncludeItemTypes</code>、<code>SearchTerm</code>、<code>SortBy</code>、<code>SortOrder</code>、<code>StartIndex</code>、<code>Limit</code>、<code>Filters</code> 等选择器已实现；未列出的 Emby 高级查询参数不保证生效。实现细节以 <code>src/items.rs</code> 与 <code>src/db.rs</code> 为准。

### 收藏、已播放与用户数据

- <code>POST/DELETE /Users/{uid}/FavoriteItems/{id}</code>，以及 <code>POST .../FavoriteItems/{id}/Delete</code> 别名。
- <code>POST/DELETE /Users/{uid}/PlayedItems/{id}</code>，以及 <code>POST .../PlayedItems/{id}/Delete</code> 别名。
- 返回 <code>UserItemDataDto</code>，含 <code>ItemId</code>、<code>Key</code>、<code>IsFavorite</code>、<code>Played</code>、<code>PlayCount</code>、<code>PlaybackPositionTicks</code>、<code>LastPlayedDate</code>、<code>UnplayedItemCount</code> 等。
- 显式 UserData 同时写 <code>Played</code> 与 <code>PlaybackPositionTicks</code> 时，位置是权威值，不被“标记已播放归零”覆盖；标记已播放/接近结尾自动更新已播放计数并清理续播点。

### 图片与媒体文件

| 方法与路径（省略 /emby） | 说明 |
| --- | --- |
| <code>GET/HEAD /Items/{id}/Images/{Type}[/{Index}][/...]</code> | Primary/Backdrop/Logo 等；分集可回退到系列图；返回真实文件字节、MIME、ETag、Cache-Control；支持 If-None-Match 304；扩展尺寸路由保留原图 |
| <code>GET /Items/{id}/Download</code>、<code>/File</code> | 原文件下载响应 |
| <code>GET/HEAD /Videos/{id}/stream[.ext]</code> | 直接视频流；查询令牌可用；Range/HEAD/ETag/304/416 |
| <code>GET/HEAD /Videos/{id}/{MediaSourceId}/stream.ext</code> | 带媒体源 ID 的直连别名 |
| <code>GET/HEAD /Videos/{id}/{source}/stream[.ext]</code> 等直连别名 | 按媒体源 ID 路由；支持 stream/universal 文件名 |
| <code>GET/HEAD /Audio/{id}/stream[.ext]</code> 及源别名 | 音频直连，支持 Range |
| <code>GET/HEAD /Videos/{id}/subtitles/{Index}/{file}</code>、带 MediaSourceId 的 Subtitles 路由 | 外挂文本字幕 |
| <code>GET/POST /Items/{id}/PlaybackInfo</code> | 协商直连/转码，返回 <code>MediaSources</code>、<code>PlaySessionId</code>、<code>ErrorCode</code> |

直接流细节：优先使用原文件；<code>Range: bytes=...</code> 返回 206 与 <code>Content-Range</code>，非法范围 416，HEAD 不带正文但保留长度，稳定 ETag 支持 304；响应包含 <code>Accept-Ranges</code>、<code>Content-Type</code>、<code>Content-Length</code>、<code>Last-Modified</code>、<code>X-Content-Type-Options</code>。下载响应带 attachment。文件以 64 KiB 块流式发送，不把大视频整体读入内存。

字幕细节：自动发现同目录同片名的 <code>.srt/.vtt/.ass/.ssa</code> 与语言/forced 后缀；外部字幕流带 <code>DeliveryUrl</code>。SRT/ASS 可转换为 WebVTT，SRT/VTT 可作为 SRT 返回；<code>StartPositionTicks</code> 表示相对续播起点的偏移，转换为从零起算的新时间轴；不支持把 SRT 转成 ASS（400）。内嵌字幕未提取。

### 转码播放

<code>PlaybackInfo</code> 同时读取查询与 JSON 体的选择器（体覆盖同名查询值），支持 <code>UserId</code>、<code>PlaySessionId</code>、<code>DeviceId</code>、<code>MaxStreamingBitrate</code>、<code>AudioStreamIndex</code>、<code>EnableTranscoding</code>、<code>StartTimeTicks</code> 等。

- 可播放视频优先给 <code>DirectStreamUrl</code>；启用转码且 FFmpeg 可用时另给 <code>TranscodingUrl</code>。只有真实视频媒体（Movie/Episode 的 Video 媒体类型）协商 HLS；音乐专辑/艺术家等虚拟条目没有媒体源。
- <code>GET /Videos/{id}/master.m3u8</code>：按请求启动或复用转码作业，返回单档主播放列表（BANDWIDTH/RESOLUTION/CODECS）。需要有效令牌。
- <code>GET /Videos/{id}/main.m3u8</code>：返回 event 媒体播放列表，分片 URL 改写为带作业 ID 与令牌的相对地址。
- <code>GET/HEAD /Videos/{id}/hls/{jobId}/seg_NNNNNN.ts</code>：只允许本条目已登记作业的合法分片名，跨条目 404；返回 video/mp2t，HEAD 空正文。
- ffmpeg 软件编码 libx264 veryfast/crf23/yuv420p，H.264 High，AAC 160k 双声道；MPEG-TS 分片，<code>-ss</code> 实现续播，按 <code>AudioStreamIndex</code> 选音轨，最大码率影响视频码率参数。
- 作业池并发默认 2；完成后占用的槽位在新请求到来时按最近最少使用回收并删除目录；全部运行中才返回 503；空闲任务由管理逻辑回收，退出时终止子进程。音频 <code>/Audio/{id}/master.m3u8</code> 未实现（404）。

### 播放回传

<code>POST /Sessions/Playing</code>、<code>/Sessions/Playing/Progress</code>、<code>/Sessions/Playing/Stopped</code>、<code>/Sessions/Ping</code> 接收客户端上报，成功 204。更新会话的 NowPlayingItem/PlayState 等展示状态、用户播放位置与 LastPlayed；播放达到片尾附近（测试覆盖 95%）自动标记已播放并增加计数、从 Resume 移除；停止回传保留续播位置。播放回传不是鉴权绕过点。

### 媒体库管理

- Emby 风格 <code>POST /Library/Refresh</code> 返回 204，后台刷新。
- 控制台自有接口（均需管理员令牌，返回 JSON；错误体含 <code>Error</code>、<code>error</code>、<code>StatusCode</code>）：

| 方法与路径 | 作用 |
| --- | --- |
| <code>GET /lumen/admin/overview</code> | 服务版本、运行时长、库存数量、库列表、转码/探测状态、令牌 TTL 等 |
| <code>GET /lumen/admin/libraries</code>、<code>POST /lumen/admin/libraries</code> | 列出/创建库；名称、类型 movies/tvshows/music、服务器本机绝对路径；校验目录存在，后台扫描 |
| <code>PUT /lumen/admin/libraries/{id}</code>、<code>DELETE .../{id}</code> | 改名/改路径并重扫；删除只删索引，不删源媒体 |
| <code>POST /lumen/admin/libraries/{id}/scan</code> | 同步扫描并返回摘要 |
| <code>GET /lumen/admin/users</code>、<code>POST /lumen/admin/users</code> | 列出/创建用户；密码至少 6 字符，可设管理员 |
| <code>PATCH /lumen/admin/users/{id}</code>、<code>DELETE .../{id}</code> | 改角色、启用/停用、重置密码、删除；保护最后一个管理员、不能删除或停用自己，改密撤销其他会话 |
| <code>POST /lumen/admin/password</code> | 修改自己的密码，校验当前密码，保留当前会话并撤销其他会话 |

<code>/lumen/admin/*</code> 是 Lumen 扩展，不属于 Emby 标准；官方 Emby 管理客户端不能依赖它。网页界面只是这些接口的一个客户端，可独立替换。

## 未实现 / 明确的兼容边界

- **没有真实第三方客户端矩阵结果。** 结构按公开契约实现，但官方 Emby 客户端可能依赖未覆盖的接口、字段、Capabilities、Sync 或管理 API；不能承诺所有客户端登录/播放均成功。
- 未实现完整用户管理、设备/同步、Remote Control、Live TV、插件、Collections/Playlists 等其余 Emby API；请求会得到 404。
- HLS 仅视频软件转码单档 TS；无硬件加速、无 fMP4、无音频单独转码、无自适应多码率、无离线预转码。网页播放器不含 hls.js，原生 HLS 支持因浏览器而异。
- 没有内嵌字幕提取或图形字幕；没有在线元数据抓取；NFO 未覆盖所有字段，ffprobe 不可用时降级。
- 没有 TLS、反向代理鉴权、速率限制或企业级审计；生产暴露需自行加 HTTPS 和网络防护。管理 API 面向可信本地管理场景。
- Emby 风格查询参数的完整语义未逐项复刻；图片扩展路由返回原图而非动态缩放。
- 兼容性修复优先顺序：用真实客户端请求日志找出缺口 → 加回归测试 → 改代码 → 更新本文证据状态。
