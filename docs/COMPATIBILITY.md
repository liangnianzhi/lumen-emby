# Emby 协议兼容性说明（v0.2.0）

Lumen 用 Rust 从零实现了一组面向自用媒体浏览与直接播放的 Emby 风格 HTTP API。本文说明**实际实现了什么、哪些只是兼容入口、哪些没有做**。它不是 Emby 官方认证声明，也不表示所有第三方客户端均已实测通过。v0.1 的转码、HLS 与登录管理页面已在 v0.2 删除；docs/research 下的旧调研只作历史背景。

## 1. 访问模型

- 默认监听 0.0.0.0:8096，纯 HTTP，无内置 TLS。设计场景是可信局域网。
- 未登录即可访问全部已注册路由。中间件合成一个本地身份：session_id 为 lan、token 为 lumen-local、is_admin=true；媒体库中有一个持久本地用户（默认名“客厅”，可用 LUMEN_LOCAL_USER 修改）。
- /Users/Public、/Users/Me、/Users/{id} 返回该本地用户，HasPassword/HasConfiguredPassword 为 false。没有真正的多用户、密码、角色或管理隔离。
- 为兼容仍会调用登录流程的客户端，/Users/AuthenticateByName、/Users/Authenticate、/Users/{id}/Authenticate 接受请求并返回本地用户与一个真实可选会话 token（30 天）。它不校验用户名密码，因为这里根本没有登录门槛。
- 可选令牌可放在 X-Emby-Token、X-MediaBrowser-Token、Authorization 或查询参数 api_key / X-Emby-Token。带有效本地 token 时播放会话可关联该 token；无 token 仍以局域网身份工作。/Sessions/Logout 只撤销对应可选 token，不会把局域网访问锁住。
- 路径规范化发生在路由之前：/emby 前缀可省略，路径段、查询键等按 ASCII 大小写不敏感处理，尾部空白可选忽略。客户端生成的 /emby/Items/... 或 /emby/Users/... 可直接使用。
- JSON 响应字段主要为 PascalCase，贴合 Emby 风格；布尔与数字保持 JSON 原生类型。自定义管理接口同样是 PascalCase 外层，但 snake_case 请求体/部分扫描结果按具体接口定义。

## 2. 已实现接口

### 2.1 系统、用户与会话兼容

| 方法与路径（省略可选 /emby 前缀） | 用途 |
| --- | --- |
| GET /health | Lumen 健康检查，纯文本/简单状态 |
| GET /system/ping | Emby 风格 ping，返回产品标识字符串 |
| GET /system/info/public、GET /system/info | 公开/完整系统信息：服务器名、版本、ID、本地用户等 |
| GET /users/public、GET /users/me、GET /users/:id | 本地公开用户/当前用户/按 ID 用户 |
| POST /users/authenticatebyname、POST /users/authenticate、POST /users/:id/authenticate | 兼容登录入口，忽略凭据返回本地用户与可选 token |
| POST /sessions/logout | 撤销当前可选 token |
| GET /sessions | 裸数组列出活动播放会话 |
| POST /sessions/capabilities、POST /sessions/capabilities/full | 接收客户端能力声明并返回可接受结果 |
| DELETE /sessions/:id、POST /sessions/:id | 结束指定会话 |

### 2.2 浏览、详情、搜索与个人状态

| 方法与路径 | 用途 |
| --- | --- |
| GET /users/:uid/views | 媒体库视图列表，QueryResult 包装 |
| GET /users/:uid/items | 主查询：ParentId、Recursive、IncludeItemTypes、ExcludeItemTypes、SearchTerm、Filters、SortBy、SortOrder、StartIndex、Limit、Fields、NameStartsWith 等常用参数 |
| GET /users/:uid/items/resume | 继续观看列表，依据播放进度与已播状态 |
| GET /users/:uid/items/latest | 最近添加，裸数组，可用 Limit/ParentId 等约束 |
| GET /users/:uid/items/:id | 按用户上下文取单个条目 |
| GET /users/:uid/items/:id/userdata | 读取 UserData |
| POST /users/:uid/items/:id/userdata | 更新收藏、已播、播放位置等；显式同时给位置和已播标志时保持精确值 |
| GET /items/:id、GET /items/:id/similar | 条目详情、相似推荐 |
| GET /shows/nextup、GET /shows/:id/nextup | 下一集推荐，依据系列已播进度 |
| GET /shows/:id/seasons、GET /shows/:id/episodes | 系列的季/集别名入口，也支持 /Shows/{series}/Seasons 等大小写形式 |
| GET /search/hints、GET /genres、GET /studios、GET /years | 搜索提示与筛选元数据 |
| POST/DELETE /users/:uid/favoriteitems/:id | 收藏/取消收藏；POST .../Delete 旧式别名也支持取消 |
| POST/DELETE /users/:uid/playeditems/:id | 标记已播/未播；POST .../Delete 旧式别名也支持取消 |
| POST/DELETE /users/:uid/items/:id/rating | 设置或清除个人评分，支持 Likes 等常见参数 |

查询结果通常包含 Items、TotalRecordCount、StartIndex；IncludeItemTypes 支持 Movie、Series、Season、Episode、MusicAlbum、MusicArtist、Audio 等。字段与过滤以 src/items.rs 和 src/params.rs 实际解析为准，不是 Emby 全部查询语法。NFO 提供标题、原名、简介、年份、评分、类型、演职员、IMDb/TMDB/TVDB 标识等本地元数据，不联网补全。

### 2.3 图片与下载

| 方法与路径 | 用途 |
| --- | --- |
| GET /items/:id/images/:image_type | 主图等图片，支持 Primary、Backdrop、Logo 等类型与条目回退 |
| GET /items/:id/images/:image_type/:index | 指定背景/图片序号 |
| GET /items/:id/images/:image_type/:index/:tag/:format/:mw/:mh/:pct/:unplayed | 客户端扩展图片 URL 形式，接受尺寸等兼容段 |
| GET /items/:id/download、GET /items/:id/file | 原始媒体文件下载，支持 Range/HEAD 等直连语义 |

图片包含 JPEG 等内容类型与 ETag；条件请求可返回 304。电影/剧集缺失图片时可按内置回退链找系列或集图；音频可取内嵌/同目录封面。图片尺寸缩放参数是兼容入口，不应期待任意裁剪质量与官方服务完全一致。

### 2.4 播放协商、直连、字幕与签到

| 方法与路径 | 用途 |
| --- | --- |
| GET/POST /items/:id/playbackinfo | 返回 MediaSources、DirectStreamUrl、外挂 MediaStreams、UserData；POST 接收 UserId、MaxStreamingBitrate 等 |
| GET/HEAD /videos/:id/:file、/videos/:id/:source/:file | 视频原文件直连及来源别名，支持 Range/条件请求 |
| GET/HEAD /audio/:id/:file | 音频原文件直连，支持 Range |
| GET/HEAD /videos/:id/subtitles/:index/:file、/videos/:id/:source/subtitles/:index/:file | 外挂文本字幕下载/转换；支持 SRT、VTT 等兼容格式与 StartPositionTicks 偏移 |
| POST /sessions/playing | 开始播放/上报播放状态 |
| POST /sessions/playing/progress | 进度上报、暂停/恢复状态 |
| POST /sessions/playing/stopped | 停止上报，保存进度并更新已播 |
| POST /sessions/playing/ping | 播放会话保活 |

v0.2 的 PlaybackInfo 只给直接播放地址，SupportsTranscoding=false，不再生成 TranscodingUrl，也不提供转码决策。请求里要求转码或指定码率不会变成服务端转码。HLS 主播放列表 /videos/:id/master.m3u8 等已移除，请求会落入未找到处理。播放器必须能解码原始视频/音频容器；MP4(H.264/AAC) 在已测浏览器中可直接播放，其他编码取决于客户端能力。

播放进度通过 Emby 播放会话签到写入本地用户数据；接近结尾（约 95%）会标记已播并移出继续观看。外部客户端若只读 Items 而不上报 Sessions，不会自动获得进度同步。

### 2.5 媒体库刷新

| 方法与路径 | 用途 |
| --- | --- |
| POST /library/refresh | 标准 Emby 风格全库刷新入口，立即触发重新扫描并返回成功状态 |

## 3. Lumen 自定义管理 API

以下接口不是 Emby 标准，供内嵌中文网页使用，也可在本机脚本中调用。它们位于 /lumen/admin 或 /emby/lumen/admin，沿用局域网开放身份，没有额外管理员登录。

| 方法与路径 | 用途 |
| --- | --- |
| GET /lumen/admin/overview | 版本、本地用户、访问模式、媒体库、条目计数、扫描状态、自动化统计、探测/转码状态 |
| GET/POST /lumen/admin/libraries | 列出/创建媒体库，body 含 name、collection_type、paths |
| PUT/PATCH /lumen/admin/libraries/:id | 修改库名或路径 |
| DELETE /lumen/admin/libraries/:id | 删除库索引与关联用户数据，不删除磁盘媒体文件 |
| POST /lumen/admin/libraries/:id/scan | 立即扫描指定库，返回扫描摘要 |
| GET /lumen/admin/automation | 来源、下载任务、字幕任务、设置快照与计数 |
| POST /lumen/admin/sources | 新建来源；GET 不在该路径，列表从 automation 快照取 |
| PUT/PATCH/DELETE /lumen/admin/sources/:id | 更新/删除来源；GET 单独路径未注册 |
| POST /lumen/admin/sources/:id/poll | 立即轮询并返回发现/入队/跳过/警告或错误 |
| POST /lumen/admin/jobs/:id/retry、DELETE /lumen/admin/jobs/:id | 重试失败下载；删除终态记录 |
| POST /lumen/admin/jobs/clear-finished | 清理终态下载记录，不解除持久去重 |
| POST /lumen/admin/subtitles/scan | 为缺失中文字幕的条目排队，body 指定 provider 与可选 languages |
| POST /lumen/admin/subtitles/:id/retry、DELETE /lumen/admin/subtitles/:id | 重试失败/未找到任务；删除非活动记录 |
| PUT /lumen/admin/settings | 写入字幕服务设置、自动字幕开关、撤销凭据；响应为脱敏快照 |

管理台响应中 overview 的 Transcoding.Enabled 为 false，MetadataProbe 显示 Native=true、Ffprobe=null；这些是诚实状态，不是 v0.1 残留功能。自动化配置字段、状态机、脱敏和错误语义详见 [AUTOMATION.md](AUTOMATION.md)。仅上表及 src/lib.rs 注册的路由存在，未列出的路径（如 /admin、/users 管理写接口、/items/:id/playbackinfo 的旧转码分支、/videos/:id/master.m3u8）不应假定可用。

## 4. 媒体识别与字幕边界

- 支持本地媒体库分类：电影、剧集、音乐。文件名/目录/NFO 识别影片、系列、季、集、专辑、艺人；合成剧集季名可能为“Season 1”，别名查询按实际入库名称匹配。
- 内置纯 Rust 探测读取常见 MP4/MOV/M4A 容器与音轨/视频轨信息、WAV、FLAC、MP3 等基础字段。MKV/WebM/AVI 等未完整解析头部时仍可按扩展名索引并尝试直连，但时长、分辨率、编码列表可能缺失或不准确。客户端原生可播时直连仍可用。
- NFO 字段优先于文件名；示例 fixture 的 runtime=1 分钟会被当作元数据显示。这是测试素材元数据，不是探测把长片误判为 1 分钟。
- 外挂字幕随库扫描，支持常见语言/强制标记。播放器得到字幕轨；直连接口可返回 SRT/VTT 并按请求偏移。不提取内嵌字幕、不识别图形字幕、不转码字幕为图形格式。
- 自动字幕只写 SRT，见自动化指南。

## 5. 实际验证矩阵与未验证项

| 项目 | 本次观察 |
| --- | --- |
| 协议自动化 | tests/e2e.mjs 16 项通过：系统/本地身份/可选 token、库与条目、NFO、原生探测、筛选分页、系列别名、图片 ETag、直连 Range/HEAD/304/416、字幕偏移、PlaybackInfo 无转码、收藏/评分/签到/继续观看/NextUp、库管理清理、中文静态资源 |
| Release 核心协议 | 同一套 16 项在 Windows x64 release 二进制、全新数据目录通过 |
| 真实浏览器 | 内置无头浏览器：中文首页、管理台、详情、播放器 readyState=4、视频可解码、外挂字幕轨；确认删除库生效 |
| 第三方 Emby 客户端 | 未安装/登录/播放实机验证，不声明认证兼容 |
| 跨平台实机 | 本次只在 Windows x64 编译运行；Linux/macOS 由 CI 配置覆盖意图，尚未观察 Actions 结果 |
| v0.1 功能 | 转码/HLS/登录管理已移除，旧 22 项测试不适用于 v0.2；不要混用旧指标或旧接口预期 |

如果某个客户端依赖未实现的 Emby 接口、强求 HLS/转码、特定图片裁剪、内嵌字幕或官方登录流程，它可能显示不完整或无法播放。欢迎以真实客户端的具体请求作为兼容性补强依据；当前文档只承诺已列出的契约。
