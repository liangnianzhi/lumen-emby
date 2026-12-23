# 内置 Subsonic / OpenSubsonic 音乐网关（v0.5.1）

Navidrome 类音乐客户端通常使用 Subsonic/OpenSubsonic HTTP 协议，而不是一个名为“Navidrome”的私有协议。Lumen v0.4 在同一 Rust 进程、同一 SQLite 索引与同一端口上集成了该协议的实用只读子集；它不是 Navidrome 的衍生版，也没有另装 Go 服务或 sidecar。实现见 [subsonic.rs](../src/subsonic.rs)。

## 1. 启用与凭据

音乐网关**默认关闭**。在管理台“音乐网关（Subsonic）”卡片设置独立用户名与强密码，勾选启用并保存；或调用设置 API：

~~~http
PUT /lumen/admin/settings
Content-Type: application/json

{"subsonic_enabled":true,"subsonic_username":"music-user","subsonic_password":"use-your-own-strong-password"}
~~~

- `subsonic_username` 最长 128 字符且不能含控制字符；空白会删除配置并回到本地用户名。`subsonic_password` 最长 256 字符且不能含控制字符；空字符串表示**保留旧密码**，不是清除。界面密码框永远不回显密码，读取设置只返回 `SubsonicEnabled`、`SubsonicUsername`、`SubsonicPasswordConfigured`。
- 启用需要独立密码。未启用、未配置密码或用户名不匹配，都用相同通用凭据错误，不暴露缺哪一项。Subsonic 用户名可不同于 Emby 局域网显示名，但状态写入唯一本地用户。
- 清除密码与自定义用户名：`{"clear_subsonic":true,"subsonic_enabled":false}`；界面“清除音乐网关凭据”会同时停用。仅传 `clear_subsonic` 只清用户名/密码，不会自行修改布尔开关。
- 密码以明文存入本机 SQLite 设置，因为兼容登录需要校验原件并计算盐值 MD5；与 TMDB/字幕等设置一样是本机自用边界。请不要复用重要密码，不把数据库或日志发到公开渠道。管理台页面、自动化快照和 HTTP 响应不返回已保存密码。
- Subsonic 路由使用自己独立的凭据校验；Emby 的 LAN-open 免登录不会自动绕开它。网关仍只有纯 HTTP、可信局域网设计，没有 TLS、公网加固或每客户端独立账户。

## 2. 连接地址与参数

连接地址是 `http://<主机>:<端口>`，例如 <code>http://127.0.0.1:8096</code>，**不要填写 `/rest`**；音乐客户端自行拼接方法路径。支持：

- `GET /rest/<方法>`、`GET /rest/<方法>.view`；`POST` 的 `application/x-www-form-urlencoded` 表单也支持。请求体或查询参数大小写按子模块实现解析；客户端通常用 `.view`。
- 必需参数：`u` 用户名、`v` 客户端版本参数、`c` 客户端名称。`v`、`c` 缺失或凭据不全返回错误。
- 认证：`p=明文密码`；`p=enc:<十六进制编码的 UTF-8 密码>`；或经典盐值校验 `t=md5(password+salt)`（小写十六进制）加 `s=salt`。`apiKey` 目前明确拒绝，返回错误码 42；不接受匿名网关请求。
- 默认 XML；传 `f=json` 返回 JSON。响应版本字段为 `version: 1.16.1`、`type: lumen`、`serverVersion: 0.5.1`、`openSubsonic: true`。成功 JSON 包在 `subsonic-response`，状态 `ok`；失败 HTTP 仍为 200，状态 `failed` 且带 `error.code`/`error.message`。
- 已实测：循环测试覆盖明文、`enc:`、盐值 MD5、POST 表单、带与不带 `.view`、XML/JSON 以及失败外壳。未用真实第三方音乐客户端逐一实联；客户端认证实现差异可能仍需适配。

## 3. 已实现的方法

下表为实际分派的方法；未实现路径不会伪造成功。

| 能力 | 方法（可带 `.view`） | 行为要点 |
| --- | --- | --- |
| 握手 | `ping`、`getLicense` | 启用且验证通过后返回正常外壳；许可证仅协议兼容形状，不代表购买或认证。`getOpenSubsonicExtensions` 只声明 `formPost` 扩展，不表示完整 OpenSubsonic 认证。 |
| 音乐目录 | `getMusicFolders`、`getArtists`、`getArtist`、`getAlbum`、`getSong` | 仅列音乐库及其 Artist/Album/Audio；支持常见 ID3 浏览与分页。返回的 Artist、Album、Song ID 就是同一索引的 Emby ID，可直接用于 Emby 路由。没有音乐文件时不伪造目录。 |
| 专辑列表 | `getAlbumList2`（AlbumID3）、`getAlbumList`（旧 Child） | 两种信封；支持常见榜单类型、分页与参数校验，实际类型以源码为准。不提供转码决策或播放统计式私有榜单。 |
| 搜索与随机 | `search3`、`search2`、`getRandomSongs` | 返回匹配艺人、专辑、歌曲的兼容列表；`search3` 的空查询可列全部，支持数量上限/分页参数。只查本地索引，不访问在线目录。 |
| 收藏 | `getStarred2`、`star`、`unstar` | 与 Emby 收藏共用 `user_item_data`。批量修改先校验全部目标，任一无效则返回错误而不留下部分更改。 |
| 播放记录 | `scrobble` | `submission=false` 仅 now-playing，不增加播放次数或最后播放时间；缺省/true 提交播放，增加 `playCount`、设置 `lastPlayed`，Emby UserData 同源可见。ID 必须是 Audio，非法返回错误 70。 |
| 歌词 | `getLyrics` | 从歌曲旁路歌词文本/字幕侧车读取可用歌词；没有时返回协议的正常空值，不抓取在线歌词站。 |
| 扫描/身份 | `getScanStatus`、`getUser` | 前者报告当前是否有库扫描占用；后者返回兼容用户信息。不会从音乐客户端触发全库扫描。 |
| 播放列表 | `getPlaylists`、`getPlaylist` | 当前没有持久播放列表存储：前者返回空列表，后者对不存在资源返回 70。不声称支持创建/修改播放列表。 |
| 二进制端点 | `stream`、`download`、`getCoverArt` | 成功直接返回字节，不套 JSON/XML；失败仍返回 HTTP 200 的 XML 错误。 |

错误码遵循兼容惯例，例如缺少必需参数 `10`、凭据错误/网关未配置 `40`、不支持的认证机制 `42`、未知用户/条目或不存在播放列表 `70`、服务端错误 `0`。错误响应不包含密码或秘密。

## 4. 音质、流式播放与封面

- `stream` 和 `download` 委托 Emby 共用的直连/流式实现。本地文件按原始字节发送，支持 `HEAD`、单一字节范围 `Range`（`206`）、非法范围 `416`、`Accept-Ranges`/`Content-Length`/`Content-Type`。`download` 使用附件语义。没有二次编码，因此音频保持原文件大小与字节。
- 远端链接的音频仍是按需内存代理，不复制整首到本地；访问会触发回收账本的访问记录，见 [LIFECYCLE.md](LIFECYCLE.md)。
- `maxBitRate`、`format`、`timeOffset`、`estimateContentLength` 不会被实现成转码或服务端偏移；Lumen 不启动 FFmpeg，不广告转码、点唱机、播客、互联网电台或视频音乐。客户端可以在本地用已缓冲字节做 seek。
- `getCoverArt` 优先真实主图；有的客户端传歌曲/专辑/艺人 ID 时解析到所属主图。本地 JPEG/PNG 等原样返回并使用校验缓存；链接条目的远端封面可走已有重定向规则。`size`、`square` 兼容接收但不生成缩略图；没有图返回 70，不伪造空白图片。

## 5. 与回收生命周期的联动

音乐网关不是独立资源库：收藏、播放计数、已播放时间与 Emby 共享；实际流访问打开或刷新条目的活跃租约，`scrobble` 的 now-playing 通知激活租约，提交播放则同时把租约转入停止后的宽限期。因此只回收 Lumen 新下载的音频副本或新保存字幕时，也应能由音乐客户端使用同一策略；长播期间若客户端不发进度，可通过实际读取字节或下一次 now-playing 刷新活跃时间。策略边界与默认关闭回收见 [LIFECYCLE.md](LIFECYCLE.md)。

## 6. 验证与未验证范围

v0.4 本地自动化使用真实合成 MP3 素材、真实内置协议和 HTTP mock 的 OpenSubtitles；覆盖默认关闭、密码写入不回显/清除、4 类认证表示、POST/XML/JSON、目录/搜索/收藏/播放计数、完整音频字节与多种 Range、下载附件、封面失败语义和共享 Emby 状态。纯 Rust 库测试另有 13 项音乐模块测试（其中若干信封/MD5/歌词算法检查），v0.5.0 全库共 54 项；v0.5.1 增加 3 项 115 定位/列表回归后全库共 57 项。v0.5.1 的真实验证对象是资源转存/回放链路中的 WAV 音频，不是 Subsonic 协议或音乐客户端矩阵。

**没有**使用真实 Navidrome 服务端作对照认证，也没有实际登录 Symfonium、DSub、Feishin、Sonixd 等客户端完成矩阵测试；不宣称取得 OpenSubsonic 认证标志。它们是后续适配的方向。生产使用前请用无足轻重的测试曲库验证客户端，并保留原始文件。