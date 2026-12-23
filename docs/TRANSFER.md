# v0.5 · 资源流转、存储连接与转存所有权

本文对应 Lumen 0.5.1。它描述当前实际实现的行为和已验证边界，不是对任何云服务商或驱动行为的保证。v0.4 的「只链接，不上传/不删云端」限制已被本模块取代；原有 Emby、Subsonic、本地生命周期仍保留。

## 1. 模块和持久状态

- `src/cloud.rs`：存储连接配置校验、凭据脱敏、OpenList 管理员 API 适配、115 开放平台上传适配、临时地址解析及官方删除。
- `src/transfer.rs`：持久任务与暂存工作流。任务表 `transfer_jobs`，状态含 `queued / fetching / uploading / completed / failed`；重启时未完成态重置为可调度。失败任务可由管理端重试，终态任务记录可移除（不动云端）。
- `src/automation/mod.rs`：来源轮询。非 TMDB 来源按 `config.delivery` 选择 `link`（默认）、`download` 或 `transfer`；后台每 2 秒 tick 按顺序处理自动任务、一个转存任务、字幕与生命周期清扫。
- `src/links.rs`：上传完成后生成 `openlist` 或 `cloud115_upload` 的虚拟可播放条目，注册到目标媒体库；解析播放时取新鲜临时地址。
- `src/lifecycle.rs`：`kind = remote` 的归属资源、自动回收、手动回收与撤权暂停。删除只针对 Lumen 自己上传的已登记副本。
- SQLite 表至少包括 `cloud_storages`、`transfer_jobs`，复用 `auto_seen` 源去重与生命周期账本。暂存位于 `data_dir/staging`。任务历史不删除云端；只有明确回收才发删除请求。

## 2. 管理台操作顺序

1. 在管理台「存储连接」点添加，选择 **OpenList** 或 **115 开放平台**。先保存经校验的配置，再点「校验连接」。校验会发起实际网络请求；115 需有效令牌，OpenList Token 不可用或权限不足会报错。它不代替真实驱动读写测试。
2. 添加媒体库（转存完成后的播放目标）。媒体库先存在且路径/类型有效。转存文件的远端位置由存储连接与目标目录决定，不需要提前把该目录扫描为本地媒体库。
3. 自动来源：添加来源后修改或选择投递方式。`transfer` 展开目标存储、OpenList 目标目录或 115 目录、保留策略。OpenList 目标目录留空时，适配器默认上传到 `/Lumen`（不是根目录）；显式填写 `/` 才会直接放到根目录。115 留空使用连接配置的 `folder_id`。OpenList 作为来源时另选来源连接与目录，因此可以「读取 A 盘 → 上传到 B 存储」。
4. 或使用「资源转存」手工发起：源地址必须是带 `http://` 或 `https://` 的合法 URL，不含内嵌用户名/密码；填写标题、目标存储、目标目录、媒体库、`keep/ephemeral`。后台先抓取，再上传，不把资源 URL 返回在任务列表。
5. 「资源转存」表格显示状态、进度、远端路径、`RemoteOwned`、`RemoteState` 与错误。失败可重试；已完成且归属为 Lumen 时出现「立即回收」，确认后调用官方删除；终态可「仅移除记录」。

### 自动来源字段

| 字段 | 适用 | 语义 |
|---|---|---|
| `delivery` | 非 TMDB | `link`、`download`、`transfer`。OpenList 来源禁止 `download`，允许 `link` 或 `transfer`。 |
| `storage_id` | OpenList 来源必填；其它 `transfer` 目标必填 | OpenList 来源的读取连接；非 OpenList 来源用作转存目标连接。 |
| `path` | OpenList 来源必填 | 来源虚拟目录，绝对路径，从 `/` 开始。 |
| `target_storage_id` | OpenList 来源转存时可显式给 | 上传目标。为空才回退用 `storage_id`；因此同连接内也可另选目标目录。其它来源目标沿用 `storage_id`。 |
| `target_path` | 转存 | OpenList 是目标虚拟目录，须 `/` 开头，最长 1024；留空时适配器使用 `/Lumen`，显式 `/` 才是根目录。115 为空用连接默认目录，否则纯数字目录 ID 或 `U_1_` 前缀数字形式，最长 20。使用 `/Lumen` 前需确保 OpenList 已挂载能处理该路径的驱动，否则上传会报驱动错误。 |
| `retention` | 转存 | 空默认 `keep`。只接受 `keep` 或 `ephemeral`。 |

保存前 `validate_config` 要求目标存储 `enabled`、目标库存在且能放置该类型内容；必需文件扩展与标题规则沿用原投递。OpenList 目录枚举仅接受非目录、可安全命名条目，跳过不支持者。`link` 模式不复制、不占本地内容空间；`transfer` 才进入任务队列。若同一来源条目已经在 `auto_seen` 处理过，去重按其键工作；手工每次创建独立任务。

来源凭据例如 Telegram Bot Token、现有 115 来源的 Access Token 以及新增存储配置秘密不回显或进入日志；返回任务列表时 URL 不公开，错误文本经秘密替换。这不能防止有主机/数据库读权限的人读取本地 SQLite。

## 3. 手工转存 API

`POST /lumen/admin/transfers`（JSON）：

```json
{
  "url": "https://authorized.example/movie.mp4",
  "title": "影片显示名",
  "file_name": "optional-original-name.mp4",
  "storage_id": "已保存且启用的存储 Id",
  "library_id": "目标库 Id",
  "target_path": "/incoming",
  "retention": "ephemeral"
}
```

`url` 为必要授权源；`title` 可省略，`file_name` 可省略；`retention` 空即 `keep`。115 的 `target_path` 用目录 ID；OpenList 用绝对虚拟路径。接口返回排队任务；字节数/大小未知时先为 0，抓取期间更新。源 URL 不进入脱敏后的任务 DTO。

其它管理接口：

| 方法/路径（前缀 `/lumen/admin`） | 作用 |
|---|---|
| `GET /transfers` | `{Jobs, Counts, StagingDir}`；任务仅含显示元数据、状态和归属状态。 |
| `POST /transfers/:id/retry` | 仅 `failed` 可重新入队，保留重试计数，不创建新副本条目。 |
| `DELETE /transfers/:id` | 仅终态可移除任务历史与遗留暂存；**不删除远端、不撤索引、不撤销所有权**。 |
| `POST /transfers/:id/reclaim` | 仅 `completed` 且 `RemoteOwned` 可由 Lumen 删除的副本；官方删除核验成功后移索引/账本并返回释放字节；重复调用被拒绝。 |

`RemoteOwned` 表示上传完成后已入远端归属账本，不等于供应商已释放配额。`RemoteState`：未成功完成 `none`；`keep` 成功为 `retained`；临时副本有归属时为账本的 `active/reclaimed/missing`；临时副本未纳入账本时为 `not-guaranteed`。不要只凭绿色状态推断外部释放。

## 4. 存储配置与凭据

管理接口：`GET /lumen/admin/storages` 返回数组；`POST /storages` 体 `{kind,name,config,enabled}`；`PUT /storages/:id` 可改名称、启用态与配置；`DELETE /storages/:id` 只删连接元数据，绝不把删连接当成删云盘；`POST /storages/:id/check` 做真实认证检查；`GET /storages/:id/list` 列举检查（目录参数见下方适配行为）。

通用：ID 服务端随机生成；`enabled` 是启用开关；添加时校验失败不会保存。更新合并 `config`，忽略 `*_configured` 控制字段；秘密字段空字符串保持原值，`null` 清除；保存前整体重新校验。API 响应移除秘密，只列 `ConfiguredSecrets` 名称。`STORAGE_SECRETS` 含 `token,password,access_token,refresh_token,session_token,otp_code,callback`；其中缓存会话或回调不是用户凭据，不列在已配置清单。

秘密输入无控制字符；OpenList token/password/otp 最多 4096 字符，115 access_token 最多 8192。当前数据库配置并非应用层加密；HTTPS 反代用于保护管理台网络传输。不要在公开演示中填真实凭据，也不要把含令牌的数据目录或日志提交仓库。

### 4.1 OpenList

```json
{ "kind": "openlist", "name": "我的 OpenList", "enabled": true,
  "config": { "base_url": "http://127.0.0.1:5244", "auth_mode": "token", "token": "管理员 API Token" } }
```

- `base_url` 必须为有效 HTTP(S) 地址，含协议/端口/可选反代路径；适配器在其后调用 OpenList `/api/...`。`auth_mode` 缺省 `token`：需 `token`；或 `password`：需 `username` 与非空 `password`。密码模式可带 `otp_code`。
- Token 原样进入管理员 API `Authorization` 头，不附加 Bearer。密码模式本地计算 `SHA256(password + "-" + SALT)` 小写十六进制，`SALT` 为 OpenList 文档常量 `https://github.com/alist-org/alist`，`POST /api/auth/login/hash`；成功 JWT 缓存 `session_token` 仅运行用，收到 401 清缓存重登录。402（两步验证）/429（限流）/其他业务错误保留明确诊断。
- 响应可能 HTTP 200 但业务 `code != 200`，故适配器检查业务码。管理员接口能力高；Token 或登录会话不转发给原始下载地址，也不写入任务 DTO。`check` 使用 `/api/me`。
- 上传：先取得来源字节暂存本地，流式 `PUT /api/fs/put`，`File-Path` 为编码后完整目标路径，`Overwrite: false` 显式发送，`X-File-Size` 与字节数一致，认证为管理员头，内容非 multipart。上传后 `fs/get` 检查大小并采集远端标识。驱动不支持 PUT 返回错误，任务失败，不逆推成功。
- 解析：`fs/get` 得到 `raw_url` 和可选 `header`，返回给媒体流层。每次重新取得，不持久承诺 URL TTL，不把管理员认证发给驱动。本地测试模拟原始地址带独立 opaque 头和 Range 206；真实驱动 Range/重定向行为未逐一验证。
- 删除：只对账本/任务有归属的路径调用 `fs/get` 比对大小，再用 `POST /api/fs/remove {dir,names:[叶名]}`。不会遍历删除目录或清理其它客户端文件。
- 本版本未实现 `/api/fs/copy`、`move`、离线下载任务、任务调度 UI、全驱动矩阵或管理员存储详情导出。列目录可枚举；模型按 OpenList v4 文档协议，没有宣称经过全部版本/驱动实联。

### 4.2 115 开放平台

```json
{ "kind": "cloud115", "name": "我的 115 开放平台", "enabled": true,
  "config": { "access_token": "用户自备授权令牌", "folder_id": "0", "chunk_mib": 8 } }
```

- `access_token` 必需；不存在 Cookie 字段，不接受用户密码。`folder_id` 缺省为 `0`（根），或纯数字目录 ID（长度 ≤20）；也可显式 `U_1_<数字>`。`chunk_mib` 默认 8，整数 1–64，仅影响官方临时上传凭据对应的分片流程。`api_base`（默认云端 Open API 基址）及 `passport_base` 是可选的 HTTP 覆盖配置；不是宣称任何第三方镜像均受官方支持，也不自动进行 OAuth/令牌刷新。
- 检查调用官方业务账号信息接口。上传令牌不写日志、不进条目、不交给 OpenList。请求 Bearer 头只到配置的官方 API 基址。若令牌过期会报错，需要用户重新授权并填入；当前没有自动 `refresh_token` 轮换。
- 前置：账号/开发者资格与使用范围须符合 115 官方许可；凭证失效或权限不足时任务失败而非伪造成功。官方文档的历史接口名、权限、地域域名扩展示意，不是对所有账号可用性的承诺。

#### 上传流程（实现见 `cloud115_upload`）

1. `POST /open/upload/init`，Bearer，multipart 字段：`file_name`、`file_size`、`target=U_1_<数字目录>`、`fileid=<整文件 SHA1 小写>`。文件 SHA-1 在暂存文件计算。
2. 若返回需要范围校验信息（`sign_key/sign_check` 等），按对应字节范围计算大写 SHA-1，作为签名值回传重试 init，最多有限重试。具体字段名兼容只由模拟服务验证。
3. 服务端返回已完成分支（文档 `status=2`）：要求有 `file_id`；不假设可跳过共享文件权限/目录核验，轮询自有目标目录按名称、文件标识与大小确认，并从实际列表条目保存独立的 `pick_code`（选择码）到内部远端 locator，再生成 `cloud115_upload` 条目。不能把 `file_id` 当成下载选择码；缺少选择码时任务失败，不发布不可解析的播放链接。
4. 服务端要求上传分支（文档 `status=1`）：保存 endpoint/pick_code 等；`GET /open/upload/get_token?upload_v2=1` 取临时 AccessKeyId / AccessKeySecret / SecurityToken。适配器实现通用 OSS 兼容对象上传：`POST <object>?uploads` 取 UploadId，逐片 `PUT ...partNumber=N&uploadId=...`，再 `POST ...?uploadId=...` 提交 XML 分片清单，使用 V1 HMAC-SHA1 风格签名、`x-oss-security-token` 及可选回调头。**真实账号的一次小文件上传已观察到成功并完成后续回放与回收；未捕获供应商内部请求明细，不能据此确认该次实际走全分片还是优化路径，也不能视为签名、各分片界限、回调或限流均经真实账号逐项验证。**本地模拟验证了适配器的分片请求形状。
5. 分片失败会尝试 Abort multipart；完成后轮询官方列举自有目录，按名称、文件标识与大小核对。真实列表条目使用紧凑字段别名（`fid/fn/fs/pc` 等），适配器统一归一化，并保留独立的 `pick_code`。列表只用于自有授权空间。成功后删除暂存文件、登记远端 locator，再入索引；解析播放与删除也走官方接口。

此实现**不支持**：拿任意 URL/磁力/BT 让 115 离线下载；把他人分享或别人 Cloud 文件转存；伪造上传完成；绕过登录、验证码、风险控制；将真实云盘挂载为本机文件系统。它只可能服务端快速完成自己的合法上传，否则需要出站上传流量与暂存空间，速度受供应商限制。

#### 播放与官方删除

播放解析使用官方下载地址接口（`/open/ufile/downurl` 的自有 `pick_code` 流程，返回临时地址并选取下载 URL）；不把 access_token、选择码或临时 URL 写进任务列表。v0.5.1 保存新上传条目的独立选择码；对 v0.5.0 留下的旧 locator，仅在缺少选择码时只读回查同目录，精确核对文件标识、名称与大小后才刷新选择码，不重复上传。真实小文件已验证 HTTP Range 206 与完整 200 字节同源；未验证每种媒体格式、大文件或第三方 Emby 客户端矩阵。回收时用官方删除接口（`/open/ufile/delete`，file_ids 与 parent_id）处理 Lumen 所上传文件；删前列举、核对文件 ID、名称、大小，只对已登记路径操作。真实账号的小文件删除及账本结算已通过，但不保证供应商立即释放配额或撤销之前已发放的下载地址。115 上传源凭据中的刷新令牌字段若未来配置，目前不会自动更新。

## 5. 暂存、上传、索引和失败

- 一个后台周期最多处理一个转存任务（实现为顺序队列，不承诺高并发吞吐）。抓取可能从授权直链、已配置适配器或 OpenList raw URL 取字节；写 `data_dir/staging/{job.id}.part`，完成抓取后转为正式暂存，阶段记录字节进度、大小上限、超时与重试计数。上传也以本地暂存文件为源。
- 源大小未知可从流中统计；若响应声明大小或上限冲突按现有流式下载保护失败。文件类型/命名由投递解析过滤；显示标题与远端唯一名不混同：远端名为 `lumen-<任务 Id 前 8 位>-<清理后的文件名>`。上传成功核验大小后才创建虚拟条目；失败不会发布一个半截可播放条目。
- 成功自动清除暂存；终态移除只清任务记录与暂存，不操作云端；失败可 retry。重启会把进行中的任务重置为待办，可能重复抓取/上传。**中断恢复与幂等尚未作生产保证**：若供应商侧半成品/已存在同名对象导致 `Overwrite:false` 冲突，需要专门核查与清理，当前没有通用孤儿扫描器。保留失败任务与诊断信息，不要无限重试后声称已释放空间。
- 不自动把本地已下载的旧文件上传到新存储，也不自动把普通扫描的本地文件镜像进云端；只有 `transfer` 任务或相应来源投递产生远端副本。上传后的文件是否显示为影片取决于标题/扩展/媒体库类型和现有链接摄取规则，完整探测元数据可能仅基于标题与扩展。
- `keep` 是保存在存储中的真实副本，Lumen 不把它纳入自动回收。只有 `ephemeral` + `lifecycle_enabled` + `lifecycle_reclaim_remote` 都在**上传完成时**成立才登记归属；此后撤权会暂停租约并保护文件，重新开启不自动复活旧暂停计时器，需新访问/明确操作。

## 6. 远端回收规则

1. 登记条目拥有 Lumen 媒体 ID、storage ID、provider、locator 与字节数，资源 kind=`remote`，origin=`openlist_upload` 或 `cloud115_upload`。不计入本地 `bytes_saved` 直到官方删除成功。
2. 租约跟随播放开始/停止/进度与空闲兜底，规则同 [LIFECYCLE](LIFECYCLE.md)。仅访问 `keep` 文件没有归属资源；不删除外部副本。
3. 到期由后台清扫调用存储官方删除。OpenList 先 `fs/get` 验证大小；115 先列目录核对 ID/名称/大小，再官方删除。仅处理已登记远端唯一路径。成功/确认已不存在时标记资源及租约回收状态，统计释放字节，移除虚拟链接和条目索引，保留下载/转存任务历史供审计。
4. 手动「立即回收」/`POST /transfers/:id/reclaim` 只对完成任务且已登记、当前仍 active 的自有资源；不把 `keep` 或非归属变成可删。若外部已先删除，清扫按已不存在收敛账本，不误删其他文件。
5. 失败写入错误，保留资源并重试后续清扫；没有声称原子事务覆盖任意供应商故障。源文件（OpenList 上原目录条目、115 上不是本次上传的对象）永不是目标。删除连接元数据前若存在活动传输或活动自有副本会拒绝；不会顺带删除云端对象。

## 7. 已验证证据与未验证项

`tests/v05.mjs` 全部 15 项通过（本地模拟 OpenList/OSS 兼容上传服务与官方 115 形态接口）。覆盖：默认与原子策略；Token/密码登录、JWT 缓存不泄；115 Bearer 和写后不回显；OpenList 目录虚拟链接及原始流 Range206，管理员 Token 不转发；真实字节 PUT、`Overwrite:false`、大小核验、可播；115 init->STS->分片->合并->核验及播放；优化完成分支；keep 保留不登记回收/手动拒绝；OpenList 自动官方清理；115 官方清理；手动回收与重复拒绝；OpenList 源→115 官方上传、跨目录/跨连接目标、错误目标 400；认证模式切换清旧凭据。模拟上传/列表故意区分 `file_id` 与 `pick_code`，列表只返回官方实测的紧凑字段别名，防止用同一 ID 或长字段名掩盖解析缺陷。手动回收用例还验证租约转 `reclaimed`、内存活跃访问清除及 `ReclaimCount/BytesSaved` 统计。测试 mock 的真实字节是合成流，不是完整媒体播放验证；所有云凭据为临时假值，不随仓库交付。

v0.5.0 曾在真实内置浏览器里验证新增表单、脱敏/留空保持、模式切换、校验错误、非法路径提示、手工失败重试与删记录等；对自机冒充服务只得到真实 404/校验失败，未用真实 OpenList/115 界面试图骗取成功。v0.5.0 的 release 只做空载/默认/前端模块冒烟；v0.5.1 的最终 release 已运行完整 Node 回归并对真实账号探针验证，范围见下。**真实小规模验证已完成的范围**：OpenList 管理员 Token 连接的真实上传、临时地址 Range/完整字节回放、官方删除与本地账本结算；115 官方开放接口的真实小文件上传、v0.5.1 对同一真实探针的 Range/完整字节回放及官方删除。为控制配额未用 v0.5.1 重复做第二次真实上传，其新 locator 写入由真实响应结构单测与模拟端到端覆盖；该次实际传输分支也未独立捕获。OpenList 密码模式、其他驱动、真实视频编解码与第三方客户端、大文件/并发/限流/断点续传/自动到期清扫及供应商控制台配额释放均未验证。证据、脱敏步骤与限制见[真实验证报告](REAL-VALIDATION.md)，不要基于模拟或一次小文件实测宣称生产 SLA。
