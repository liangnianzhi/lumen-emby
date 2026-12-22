# Lumen 自动化指南

本文对应 Lumen v0.2.0。自动化只做三件事：**发现新内容 → 下载到你的媒体库 → 扫描并用字幕服务补字幕**。它不抓取受版权保护但未授权的内容，也不绕过任何登录、付费墙或访问控制。请只接入你有权访问的订阅、频道、网盘文件和字幕资源。

## 1. 工作流程

~~~text
每 LUMEN_AUTOMATION_POLL_SECS 秒（或点击“立即轮询”）
    │
    ▼
来源适配器：只发现条目，去重后写入 queued 任务
    │  持久去重键 auto_seen：即使以后删除任务记录，同一来源同一资源不会重新入队
    ▼
下载 worker：queued → downloading → completed / failed
    │  流式写临时文件，校验大小、类型和长度，成功后原子改名到目标媒体库目录
    ▼
扫描目标媒体库 → 条目、元数据、海报、外挂字幕入库
    │
    ▼
若开启“自动字幕”且已配置提供方 → 只为该库缺少中文字幕的 Movie/Episode 排队
    │
    ▼
字幕 worker：queued → working → completed / not_found / failed
       下载文本 → 识别编码 → 校验 SRT → 写同名 .zh-Hans.srt 或 .zh-Hant.srt → 再扫描
~~~

后台每约 2 秒检查一次工作；下载与字幕每次各领取一个任务。启动时会把上次进程中断遗留的 downloading / working 重置为 queued，重启后继续，不需要手工修数据库。失败任务不会自动无限重试，方便保留错误原因并避免重复消耗字幕下载额度。

所有操作都可在中文网页左下角的**管理**页面完成。数据目录默认是当前目录下的 data/，其中 SQLite 保存媒体索引、来源、游标、任务、字幕任务和设置。备份时先停止 Lumen，再复制整个数据目录。

## 2. 管理台操作

1. 打开首页，点击侧栏**管理**。顶部统计显示媒体库、来源、活动/失败任务和字幕状态。
2. 在**媒体库**中确认目标目录存在，并已在服务器本机路径上添加为电影、剧集或音乐库。下载不会自动创建媒体库。
3. 在**自动来源**选择类型并填写凭据，指定目标媒体库。保存后默认启用，会立即尝试轮询一次，之后按周期轮询。
4. 观察**下载任务**：字节进度、状态、错误信息。失败可点重试；已完成/失败记录可删除或清理。删除记录不会删除已下载的媒体文件，也不会解除持久去重。
5. 在**字幕设置**填写服务凭据，保存后选择“扫描缺失中文字幕”按提供方排队。若开启自动字幕，以后新下载完成的库会自动排队。
6. 在**字幕任务**查看完成、找不到或失败原因。成功后无需手动刷新媒体库，worker 会重新扫描；浏览器刷新即可看到字幕轨。

密钥输入框留空表示保持原值；界面与 API 快照只显示“已配置”，不会回显 token。要撤销某站凭据可使用对应的清除操作，或修改它的 API 基础地址——旧地址关联的凭据会先被清除，防止被带到新主机。

## 3. 自动来源

### 3.1 RSS / Atom 订阅

配置字段：

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| <code>url</code> | 是 | 返回 RSS 2.0、Atom 或 RDF 的 HTTP(S) 订阅地址 |
| <code>title</code> | 否 | 自定义展示标题；编辑时清空会删除这个自定义值 |

- RSS 读取 item 的 title、guid、enclosure url/type；Atom 读取 entry 的 enclosure 链接。
- 仅接受指向音视频资源的 HTTP(S) 链接，忽略 magnet 等非直链。
- URL 没有扩展名时可根据 MIME（如 video/mp4）推断扩展名；标题作为文件名回退。
- 订阅必须返回合法 XML，根元素须为 rss、feed 或 RDF。HTML 登录页、Cloudflare 挑战页或损坏 XML 会记为来源错误，而不会当作“零条新内容”清空错误。
- 同一订阅中 guid 或链接用于去重；不同来源的相同 URL 各有自己的去重命名空间。
- 保存、PATCH 或网络错误可能让页面出现短暂延迟；单次订阅读取上限 4 MiB，超时约 25 秒。订阅只负责发现，真正的媒体下载由下载器完成。

### 3.2 HTTP 直链

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| <code>url</code> | 是 | 指向一个具体音视频文件的 HTTP(S) 地址 |
| <code>title</code> | 否 | 展示标题，也可影响无文件名时的保存名 |

直链来源不是通用网页爬虫：它不会解析网页中的播放器或磁力链接。每次立即轮询会把这个 URL 作为发现项；持久去重使同一来源同一 URL 只入队一次。需要多个文件时使用 RSS/Atom 或为每个文件建立来源。下载器会拒绝 HTML/JSON 错误页、超出大小限制、空响应和长度不完整响应。

### 3.3 Telegram 频道

使用官方 Bot API，不使用个人账号、MTProto 或第三方 session。建议单独创建一个机器人，不要与其他轮询程序共用同一个 token。

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| <code>bot_token</code> | 是 | BotFather 发给你的机器人 token，格式通常为数字:字母数字串 |
| <code>chat_id</code> | 是 | 频道数字 ID（常以 -100 开头）或 @频道用户名 |
| <code>api_base</code> | 否 | 默认 <code>https://api.telegram.org</code>；自建 Local Bot API 时改为自己的根地址 |

准备步骤：

1. 在 Telegram 创建机器人并将它加入目标频道，授予足以读取帖子和文件的权限（通常需要管理员身份）。
2. 机器人只能看到它加入后的新频道帖与后续编辑；官方 Bot API 不提供加入前的完整历史。不要期待“接入即抓完整频道”。
3. 把 bot token 和频道 ID 填入来源，目标库选择电影或剧集库。保存后点击立即轮询测试。
4. 下载大小受你的 Bot API 服务限制。官方云 API 的 getFile 下载上限约 20 MB；大文件请自建 Local Bot API，并把 api_base 指向它。即使配置了较大的 LUMEN_MAX_DOWNLOAD_MB，也无法突破 Bot 服务本身的限制。

行为细节：

- 通过 getUpdates 拉取 channel_post 与 edited_channel_post，保存 offset 游标。
- 只处理 video、document、audio 附件；说明文字取 caption 首行，否则用文件名。不会把频道文字消息或图片当作媒体。
- 用频道 ID 与 message_id 生成持久去重键。同一消息后续编辑不会变成第二个下载任务。
- 单个附件 getFile 失败（过大、被删除、权限不足等）会记录警告并跳过该消息，游标仍前进，避免一条坏消息永久卡住整个频道。警告中的 token 会被替换成 ***。
- 如果整次 getUpdates 网络/令牌错误，来源进入 LastError，游标不会前移；修正后重试。

### 3.4 115 开放平台

> 重要：这是面向官方开放平台授权账号的适配器，不是 115 分享链接解析器。没有 Cookie 抓取、逆向签名或网页分享接口。真实账号未在本项目测试；官方文档与开放政策可能变化。

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| <code>access_token</code> | 是 | 已通过 115 官方 OAuth 流程获得的访问令牌 |
| <code>folder_id</code> | 否 | 要列出的文件夹 ID；默认 0（根目录） |
| <code>api_base</code> | 否 | 默认 <code>https://proapi.115.com</code>；高级用法或本地 mock 才修改 |

实现契约：

- 列表：GET <code>/open/ufile/files</code>，查询 cid、limit=100、offset、type=4，带 Authorization Bearer。从返回 data 读取 file_id、file_name、pick_code、file_size。
- 临时下载地址：POST <code>/open/ufile/downurl</code>，Bearer 鉴权，表单 pick_code。适配器从返回 data 中解析 url 或 url.url。
- 分页游标：一页少于 100 条回到 offset 0，否则前进本页条数。逐文件换取下载地址失败只产生警告并跳过该文件，其他文件照常入队。
- 去重键使用 115 file_id。真实临时下载地址不保存为长期任务 URL；下载器执行任务时用原来源凭据和 pick_code 重新换取最新地址，避免轮询时拿到的短时链接过期。内部 pick_code 字段不会作为 HTTP 头发送。
- 快照不返回 access_token、内部 pick_code 或真实签名地址；下载错误会清除可能回显的签名 URL 与 token。
- OAuth 刷新不在范围内：access_token 过期或官方接口返回未授权时，需要你在外部重新授权并更新来源配置。不能保证该接口目前对所有开发者开放；若申请入口调整，请以 <https://open.115.com/doc/> 为准。

### 3.5 下载器行为与限制

| 项目 | 行为 |
| --- | --- |
| 目标目录 | 使用目标媒体库已配置的第一个路径；目录或媒体库不存在则任务失败，不擅自建库 |
| 文件名 | 优先来源给出的文件名，其次 URL 末段（百分号解码），再次标题；去掉路径穿越和非法字符，处理 Windows 保留名，限制主文件名长度 |
| 同名冲突 | 不覆盖已有文件，自动追加 (2) 等序号；写前使用唯一临时名 |
| 内容类型 | 拒绝 text/html、application/xhtml+xml、application/json，避免把登录页/错误 JSON 当视频入库 |
| 大小 | 有 Content-Length 时提前检查；流式计数超过 LUMEN_MAX_DOWNLOAD_MB 立即中止；空文件失败 |
| 完整性 | 有 Content-Length 时实际写入字节必须相等；否则失败并删除 .part |
| 空闲超时 | 连续 LUMEN_DOWNLOAD_IDLE_SECS 秒收不到数据则中止；连接超时约 20 秒 |
| 总时限 | 从请求开始到下载完成超过 LUMEN_DOWNLOAD_TIMEOUT_SECS 中止 |
| 原子入库 | 数据 flush 并 sync_all 后才重命名；失败、超时、中断均清理临时文件 |
| 入库后 | 立即扫描目标库；若启用自动字幕则为该库缺失中文字幕的条目排队 |

任务状态：queued（等待）、downloading（下载中）、completed（已入库）、failed（失败可重试）。重试会把失败任务重置为 queued，保留来源与文件信息，清空旧错误与字节进度。运行中的任务不可删除；删除历史不会删除媒体文件。清理已完成/失败记录不会让旧来源内容重新下载，这是 auto_seen 持久去重的用途。

## 4. 字幕自动化

字幕服务是可选外部服务，Lumen 不内置字幕内容。两家适配器均使用真实 HTTP 请求和真实的限流/错误处理，但只在本地模拟服务上验证，**没有真实账号实测记录**；额度、可用语言、接口政策和返回格式可能由提供方调整。

### 4.1 通用规则

- 自动/批量扫描对象是索引中的电影与剧集单集（Movie、Episode），最多一次处理 1000 条。音乐不搜索字幕。
- 已有中文外挂字幕的条目跳过。识别 language 为 zh 开头或 chi/zho/chs/cht 等中文标记。
- 默认语言偏好来自 LUMEN_SUBTITLE_LANGUAGES，默认 zh-cn,zh-tw,zh。
- 仅接受能识别编码的文本 SRT：UTF-8、UTF-16 或 GB18030；必须包含 --> 时间轴；ASS/SSA 脚本和 WEBVTT 内容不保存。外挂 VTT 仍可在播放器中直接使用，但自动字幕输出只写 SRT。
- ZIP 只支持标准 deflate 内存解包，优先中文命名的 SRT；RAR、7z、加密包或嵌套压缩不支持，会显示失败/未找到原因。
- 输出与视频同目录同主文件名：简体 <code>片名.zh-Hans.srt</code>，繁体 <code>片名.zh-Hant.srt</code>。不覆盖已有文件；相同路径已存在时该候选不会覆盖你的字幕。
- 不会自动校正帧率、时间轴偏移、机器翻译或人工校对。搜索到的不一定是你想要的那一版，发布前请人工检查。
- 手动“扫描缺失中文字幕”可针对已有库补全；开启自动字幕后，新下载入库会自动排队。已配置的提供方才会被自动调用。

### 4.2 OpenSubtitles REST v1

| 设置 | 说明 |
| --- | --- |
| OpenSubtitles API Key | 必填。通过请求头 Api-Key 发送；注册与申请方式以 OpenSubtitles 官方开发者页面为准 |
| 用户名、密码 | 可选。填写用户名时先调用 /login 获取短时 JWT，之后搜索/下载带 Bearer；密码只写不回显 |
| API 基础地址 | 可选，默认 <code>https://api.opensubtitles.com/api/v1</code>；必须为 http/https 有效地址 |

- 电影优先用 NFO 中 imdbid/tmdbid 或标题查询；本地视频不小于 131072 字节时附带 OpenSubtitles moviehash（首尾 64 KiB 计算）与 moviebytesize。剧集用父级 imdb/tmdb ID 或剧名、季号、集号查询。
- 语言请求默认映射为 zh-cn、zh-tw、ze，响应中的 zh-cn 等归一为 zh-Hans，zh-tw/cht/繁体提示归一为 zh-Hant。
- 选择首个候选文件 file_id，调用 /download 获取临时 link，再用**不带你的 API Key、Bearer 或登录信息**的独立客户端下载该 CDN 链接，限制 6 MiB。不要把凭据发送给 CDN 主机。
- 搜索不消耗下载次数时也不要滥用；遇到 HTTP 429 会读取 Retry-After 数字秒，稍后自动回到队列。
- 没有结果记 not_found；鉴权失败、额度不足、返回非 SRT 等记 failed 并保留脱敏原因。

### 4.3 Assrt（射手）

**字幕服务由 assrt.net 提供。** 使用其公开 API 与你的 token；本项目与 assrt.net 无隶属关系，请遵守其服务条款和额度。

| 设置 | 说明 |
| --- | --- |
| Assrt API Token | 必填。默认以 Authorization Bearer 发送 |
| API 基础地址 | 可选，默认 <code>https://api.assrt.net</code>；修改会撤销旧地址保存的 token |

- 搜索接口 /v1/sub/search，q 至少 3 个字符，最多取 15 个候选。只挑语言信息包含中文关键词的候选，并优先简体提示。
- 电影按影片标题查询。剧集查询会带 SxxEyy，且候选的 videoname、filename、native_name 必须出现匹配的季/集标记；无集号标记或错集的候选被排除，宁可 not_found 也不乱配另一集。特别冷门的命名仍可能无法匹配，此时可手工放置 SRT。
- 语言提示读取 lang.desc、native_name 与 langlist（优先嵌套 lang.langlist），langcht/繁體等归为 zh-Hant，其余中文归 zh-Hans。
- 取详情后只接受 http/https 的 .srt 或 .zip 候选。只有与 API 完全同源（scheme、host、有效 port）的地址才携带 Bearer 并经过节流；外部 CDN 不发送 token。单个字幕载荷上限 16 MiB。
- 所有 Assrt 请求串行通过节流闸门，默认最小间隔 3100 ms（约 19 次/分钟）。识别 HTTP 429 或业务状态 30900/超限描述时，任务不判死，而是回到 queued 并延迟；服务给出 Retry-After 时使用它，否则用 LUMEN_RATE_LIMIT_BACKOFF_SECS（默认 65 秒）。其他业务错误记 failed/not_found 并保留原因。
- RAR/7z 包不支持；只有 SRT 或可解压的 ZIP 内 SRT 能自动保存。找不到适合的中文字幕是正常结果，不是服务故障。

### 4.4 字幕任务状态

| 状态 | 含义 | 可操作 |
| --- | --- | --- |
| queued | 等待领取；限流退避时也处于此状态，到达下次可运行时间后由 worker 领取 | 只有非 queued/working 的记录可删除；queued 时可等待运行 |
| working | 正在搜索/下载/校验 | 运行中不可删除或重试 |
| completed | 已保存并通过校验，文件路径和语言已记录 | 可删除记录；不会删除已写出的 SRT。输出文件以后丢失，再次扫描可为该条目重排 |
| not_found | 没找到合适中文字幕或载荷为空 | 可手动重试、删除 |
| failed | 网络、凭据、格式、解压或其他错误 | 可重试、删除；先看错误原因 |

同一 item 与 provider 只有一条字幕任务。失败/未找到可重排；已完成且文件存在时跳过，避免重复下载扣额度。手动扫描即使尚未填写该提供方凭据，也会先把缺失字幕的条目写入队列；worker 领取后会以“尚未配置 …”失败并保留在字幕任务中。请先保存有效凭据再扫描，看到失败后补齐设置并点重试即可。

## 5. 设置项与环境变量

界面设置写入 SQLite 的键包括 os_api_key、os_username、os_password、os_api_base、assrt_token、assrt_api_base、auto_subtitles。API 返回只包含是否已配置的布尔值、用户名和基础地址，不包含密钥明文。

| 环境变量 | 默认 | 范围/备注 |
| --- | --- | --- |
| <code>LUMEN_AUTOMATION_POLL_SECS</code> | 60 | 5–3600，自动来源轮询周期 |
| <code>LUMEN_MAX_DOWNLOAD_MB</code> | 8192 | 单任务最大字节数换算自 MiB |
| <code>LUMEN_DOWNLOAD_IDLE_SECS</code> | 30 | 3–600，数据流空闲超时 |
| <code>LUMEN_DOWNLOAD_TIMEOUT_SECS</code> | 21600 | 10–86400，任务总时限 |
| <code>LUMEN_ASSRT_MIN_INTERVAL_MS</code> | 3100 | 0–60000，0 表示关闭强制间隔（不建议滥用） |
| <code>LUMEN_RATE_LIMIT_BACKOFF_SECS</code> | 65 | 1–3600，无 Retry-After 时限流退避 |
| <code>LUMEN_SUBTITLE_LANGUAGES</code> | zh-cn,zh-tw,zh | 默认中文字幕语言偏好 |
| <code>LUMEN_DATA_DIR</code> | ./data | SQLite 与持久设置所在目录 |

测试时会把轮询、退避、下载超时等调小；生产默认值更保守。修改环境变量需重启 Lumen；界面中的字幕设置即时保存，无需重启。

## 6. 安全模型与已知边界

- **可信局域网是前提**：没有登录、会话隔离或角色系统。任何能访问端口的人都能进入管理台、增删媒体库、修改来源和读取媒体。只绑定可信网卡/防火墙放行私有网段，例如需要时可把 LUMEN_BIND 设为局域网地址或 127.0.0.1 配合反向代理；Lumen 本身不终止 HTTPS。
- **管理台可让服务器发起网络请求**：来源 URL、API base 由管理员配置，服务端会访问这些地址。这是自动化功能的必要能力，不是面向公网的多租户设计。不要把管理端口交给不受信用户。
- **凭据静态存储**：token、密码、API Key 存在本机 SQLite 设置/来源配置中，未做磁盘加密。保护数据目录和系统账户；共享截图或提交 issue 时不要附数据库或完整日志。
- **日志与快照脱敏是尽力而为**：响应快照不返回密钥、内部 pick_code、真实签名 URL；错误中的 Telegram bot token 与 115 URL 会被隐藏。第三方服务返回的任意文本仍可能包含意外信息，排查时先自行检查再公开。
- **只处理合法授权资源**：不提供 DRM 绕过、破解、抓取私人频道或网盘分享解析。官方接口不可用时应停止使用该来源，而不是换用非官方 Cookie/逆向方案。
- **不保证外部服务永久可用**：115 开放平台政策、Telegram Bot API 大小限制、字幕站额度/格式均可能变化。适配器失败会显式报告，不会静默伪造成功。

## 7. 排错

| 现象 | 优先检查 |
| --- | --- |
| 保存来源后 LastError 提示订阅解析失败/不是 RSS/Atom | URL 是否返回真实 XML；浏览器能否直接访问；是否被登录页、验证码或代理拦截 |
| 来源轮询成功但没有任务 | 是否早已发现并下载过（持久去重）；条目是否含受支持音视频链接；是否被过滤（例如 Telegram 图片/纯文字） |
| Telegram 警告“消息已跳过 / file is too big” | 官方云 Bot API 约 20 MB 限制；改用自建 Local Bot API；机器人是否仍有读取权限 |
| Telegram 无新消息 | 机器人是否在频道内、加入后是否发过新帖；是否有别的程序占用同一 token 的 getUpdates/webhook |
| 115 提示未授权或令牌过期 | access_token 是否有效、是否需在官方平台重新授权；当前开放平台服务是否可用；folder_id 是否正确。本项目不会自动刷新 token |
| 下载 failed：HTTP 4xx/5xx | 直链是否过期、来源是否要求额外鉴权；115 会在任务执行时重新换取地址，若仍失败看官方返回；重试前确认来源 token 未失效 |
| 下载 failed：下载服务器返回 HTTP 403 等 | 远端拒绝访问或链接签名过期；Lumen 不会绕过 |
| 下载 failed：返回的是网页/JSON | 链接指向登录页或错误响应，不是媒体；换成真实直链或修复订阅 |
| 下载 failed：空闲超时/超过总时限 | 服务器太慢、连接卡住或文件过大；检查网络并合理调整两个超时及大小上限；部分文件已自动清理 |
| 下载 completed 但首页没出现 | 目标媒体库扫描是否成功、扩展名是否受支持、是否被识别为不支持的容器；查看管理台库条目数与警告 |
| 字幕一直 queued | worker 正在处理前一项或处于限流退避；看错误/退避时间；重启会恢复中断任务 |
| 字幕 not_found | 片名/剧集编号不匹配、候选无中文提示、没有文本 SRT；可手工下载字幕放到视频旁同名 .zh-Hans.srt |
| 字幕 failed：格式/解压 | 只支持 SRT 或标准 deflate ZIP 内 SRT；RAR/7z/ASS/加密包不支持；检查编码是否可识别 |
| 字幕 failed：429/限流 | 额度用尽或频率过高；等待退避或充值额度，不要关闭节流高频轰炸服务 |
| 修改 base 后要重新填密钥 | 这是安全设计：旧地址的凭据已撤销，需在新地址重新输入 |

## 8. 自动化验证范围

tests/automation.mjs 使用 Node 内置 http 启动本机模拟服务，真实 Lumen worker 对它执行轮询、下载、重试与字幕流程。覆盖：设置密钥写入/不回显/撤销、RSS/Atom/坏订阅、Telegram 坏附件跳过与 token 脱敏、115 分页部分失败与下载时刷新签名、临时签名脱敏、直链拒绝 HTML、空闲超时清理、503 后手动重试、删除记录后持久去重、Assrt 限流退避与繁简语言、ZIP SRT、OpenSubtitles 登录与无凭据 CDN 下载、自动字幕。它证明的是 Lumen 自身协议与状态机行为；模拟服务不是上游官方环境，不能替代真实账号验收。
