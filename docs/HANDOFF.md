# Lumen v0.5.1 维护交接

日期：2026-12-23。交付目录 `C:/Users/123/Desktop/Github`（无本地 `.git`）；仓库 `liangnianzhi/lumen-emby`，分支 `main`。本文记录本版如何组成、为何这样实现、已验证到哪一步以及接手时容易踩的坑。用户面向说明从 [README](../README.md) 开始，操作细节见 [TRANSFER](TRANSFER.md)、[LIFECYCLE](LIFECYCLE.md)、[SUBSONIC](SUBSONIC.md)。

## 1. 交付状态

- Cargo.toml / Cargo.lock 版本 **0.5.1**。`sha1 = 0.10` 用于官方上传整文件/范围摘要；其余为原有 Rust 单二进制依赖。v0.5.1 是真实账号验证暴露缺陷后的补丁，不新增存储类型或外部服务依赖。
- 最终 Windows x64 GNU/UCRT release：**5,045,248 字节 ≈ 4.8115 MiB**，SHA-256 `dea53e8d56e45499f8eba0741cd7c25061c83acc150a366608b089a0ed4b0d73`，在交付 `dist/lumen-windows-x86_64.exe`；最终 GNU 构建 0 warning，复用依赖缓存的增量构建 35.07s。v0.5.0 的旧二进制/哈希仅作历史。
- v0.5.1 最终本地通过 **115 项**：GNU debug 库单测57（含新增3项115定位/真实紧凑列表结构回归）；最终 GNU release 上的 Node 集成核心E2E16、自动化8、链接8、生命周期/音乐11、转存15，共58项。v05 最终 run `mxzufc5a`；真实账号小规模验证与本地模拟分开记录，不冒称全部功能在真实供应商上通过。
- v0.5.0 的历史空载10项合成扫描为 WorkingSet64 9,867,264 B、Private 3,010,560 B，仅见 [MEASUREMENTS](MEASUREMENTS.md)。v0.5.1 未重新测量空载内存、吞吐或并发，不把旧数字标成新产物实测。
- v0.5.1 验证后已停止隔离实测服务和本地探针、关闭测试终端、清理系统 Temp 中本次工具链/FFmpeg/夹具/隔离数据及工作区构建缓存；最终交付文件计数以发布核对为准。产品工作区不保留真实或模拟凭据数据目录；真实凭据只存在于用户自行配置、验证后删除的隔离目录。Cargo/Rust 全局缓存位于用户目录，不属于交付。
- CI workflow 增加 `transfer` 分片，仍只有配置；本轮未运行远端 Actions、未创建正式 GitHub Release。

## 2. 为什么仍是 Rust 单一原创项目

v0.4 调研已决定不重写 Go/Navidrome 或捆绑 GPL sidecar：现有 Emby、媒体扫描、链接解析、生命周期与 SQLite 状态都要共享；独立服务器会增加进程、端口、DB、权限及分发成本。v0.5 延续第一方 Rust，新增存储/转存均在本进程模块内，使用既有 reqwest rustls、rusqlite、axum/tokio 与 sha1/hmac/sha2。OpenList 是用户自选的独立服务，但 Lumen 仅做客户端适配，不打包它；没有 Go 编译器或运行时链接。

## 3. 模块地图与数据流

| 路径 | 职责 / v0.5 要点 |
|---|---|
| `src/cloud.rs` | 连接 DB、验证/合并/脱敏、OpenList Admin API、115 Open API 上传与 downurl、远端删除/定位。`pub upload/resolve_remote/delete_remote` 供转存/链接/生命周期调用。 |
| `src/transfer.rs` | `transfer_jobs` 持久化顺序队列、抓取暂存、上传、核验、索引/归属、任务视图与手工 API。 |
| `src/lifecycle.rs` | 本地下载/字幕/远端副本的 `lifecycle_owned` 资源与租约。v0.5 `Policy.reclaim_remote`、`register_remote`、`reclaim_remote_now`、remote 到期删法。 |
| `src/links.rs` | `resolve_link` 按 provider 取临时地址；`ingest` 创建虚拟条目；新 provider `openlist`、`cloud115_upload`。 |
| `src/automation/mod.rs` | 来源轮询与投递分派；worker 启动重置未完成转存/下载状态，每2s tick。 |
| `src/automation/api.rs` | 配置验证、设置和自动化视图（含 Storages/Transfers/Libraries）；秘密脱敏。 |
| `src/automation/sources.rs` | 既有 RSS/Atom/url/telegram/115/TMDB 等适配；新增 `poll_openlist` 只列目录建可播发现项，不盲目递归/不分片文件。 |
| `src/automation/subtitles.rs`、`download.rs` | v0.4 既有字幕/显式下载流水线；v0.5 未改成经过云端中转，直接下载仍是本地库投递。 |
| `src/lib.rs`、`state.rs`、`web.rs`、`config.rs` | 路由挂载、schema 初始化与生命周期对象、内嵌 admin-v05、启动配置。 |
| `web/admin-v05.js` | 存储连接/资源转存、来源投递扩展、动态刷新/确认；通过 `window.LumenAdminV05` 挂接 app.js。 |
| `web/app.js`、`web/index.html` | v0.5 钩子与文案/脚本加载；保留 v03/v04 模块。 |
| `tests/v05.mjs` | 15 项零 npm 本地模拟验收；详见测试文档。 |
| `docs/TRANSFER.md` | 本版运维、接口、115 官方流程、风险边界的权威入口。 |

### 3.1 投递路径

- `delivery=link`（默认）：RSS 等引用上游 URL；OpenList 按需链接；没有全量媒体落盘。播放入口经 `links::resolve_link` 取临时地址、headers 再由 `media` 转发/直连。
- `delivery=download`：v0.2 本地媒体库投递，完成后扫描库；只在启用生命周期登记策略时登记新媒体，再自动字幕。OpenList 不许走这个未实现的直接下载模式。
- `delivery=transfer`：`poll_source` 取 `Discovered` 后 `transfer::enqueue`。自动去重键基于 `auto_seen`；手工 URL 入口生成独立键。非 TMDB 来源基本共用，但目标规则有差别。OpenList 来源必须区分读取 `storage_id` 与可选显式目标 `target_storage_id`；其它来源目标用 `storage_id`。

### 3.2 转存执行

- `process_next` 每 tick 最多取一个 `queued` → `fetching`，attempts+1。`execute` 顺序抓取源到 `data_dir/staging`，经 `cloud::upload` 上传。这里不是服务器端 driver copy；暂存文件消耗本地盘和出站带宽。
- 远端命名 `lumen-<job.id 前8位>-<sanitized file_name>`，OpenList 写前 `Overwrite:false` 显式禁止覆盖，期望长度与实际发送字节、上传后大小核验；适配器返回 `Uploaded{remote_path,remote_id,remote_size,provider}`。
- 上传核验成功后先 `links::ingest` 一个合成来源，provider=`openlist` 或 `cloud115_upload`，指向内部 headers，标题保留任务显示名；随后才可 `lifecycle::register_remote`，因为账本要求条目存在。成功后清除暂存并完成 job。失败为 `failed` 并脱敏错误。
- `transfer_jobs` 保存源 URL/headers（含授权签名或驱动信息）供后台实际工作，但 `jobs_view` 不输出 URL、临时 raw URL、token/JWT、STS。返回字段包括有/无远端标识、归属状态、字节进度等。不要为了方便调试把整行原始 job 塞入 API/log。

### 3.3 归属、保留与删除（核心不变量）

1. `register_remote` 只在 `policy.enabled && policy.reclaim_remote` 且条目存在时登记。仅 `retention=ephemeral` 的上传调用它。默认总开关开、远端回收关，因此默认上传是 `keep` 语义的远端副本，**不自动删也不允许手动回收**。完成当时未启用不会追溯。
2. 远端账本 kind=`remote`，origin `openlist_upload`/`cloud115_upload`，保存 storage ID + provider locator + bytes。`allows(kind)` 必须支持 remote；撤回相应权限要暂停已有 active/grace 租约、清访问计时，恢复不自动武装旧租约。
3. `reclaim_due` 到期分发：remote 调 `cloud::delete_remote`，不是本地删文件。provider 匹配必须含 `cloud115_upload`；曾经因只匹配 `cloud115` 导致 115 自动回收失败，已修复并由测试覆盖。不要改回只按来源旧 tag 匹配。
4. 删除前验证：OpenList `fs/get` 比大小后按父目录+叶名 remove；115 列目录核对自有 file_id/name/size 后官方 delete。只允许自己账本中的唯一上传路径，不执行任意删除 API 的调用者传入路径。
5. 成功后移除虚拟链接/条目索引并结算回收字节、保留 job 历史。远端已不存在可收敛账本为缺失，但不能把别家的文件当自己的删。手动回收仅 completed + RemoteOwned + active；keep/未登记项拒绝。
6. `DELETE /transfers/:id` 仅终态任务历史/暂存，不是云端删除；`DELETE /storages/:id` 仅连接元数据，活动 job 或活动自有副本引用时阻止，绝不连带删云。

## 4. 存储适配和秘密

`cloud_storages.config` 在 SQLite 保存 JSON。用户凭据存得可运行但不做静态加密；API 用 `sanitize_storage` 移除 `STORAGE_SECRETS`（token/password/access_token/refresh_token/session_token/otp_code/callback），`ConfiguredSecrets` 不列回调和缓存。更新跳过 `*_configured`，空白秘密保留，null 删，全配置重新校验。不要输出原始 config 到日志/错误。

### OpenList

- `base_url` + `auth_mode`。token：管理员 API Token 直接 `Authorization` 非 Bearer；password：`SHA256(password-"-"+SALT)` 小写hex，SALT `https://github.com/alist-org/alist`，登录 `/api/auth/login/hash`，缓存 JWT `session_token` 供调用，401 清后重登。模式改变 `update_storage` 清缓存及旧模式专属凭据（切换 password→token 清 password/otp，token→password 清 token），避免旧秘密残留。
- `/api/me` 检测；调用检查 HTTP 与业务 code。fs/list、fs/get 取 raw_url/header 不转发 admin 认证；上传 PUT `/api/fs/put` 原始字节，`File-Path` 编码，`Overwrite:false`，X-File-Size；删除用 fs/get + fs/remove。未实现 fs/copy 等。v0.5.1 已用用户真实 OpenList 管理员 Token 与 `/115` 驱动验证单个自建探针的上传、Range/完整回放、fs/get 核验与删除；密码模式、其它驱动未实联。

### 115 官方开放平台

- 只接受 access_token Bearer 和可选 HTTP 基址/目录/分片；不读 Cookie，不做扫码主密码。Access token 到期不会自动刷新，refresh_token 只是脱敏集合的一部分，没有 refresh 流程。不要宣传自动续期。
- `cloud115_upload`: `upload/init` multipart：file_name/file_size/target U_1_<数字>/fileid 小写hex整文件SHA1；可能需 sign_key/sign_check 对应范围大写SHA1重试。status2 还需用自有目录列举核验 file_id/name/size。status1 `get_token?upload_v2=1` 取 AK/SK/SecurityToken，用兼容 OSS V1 HMAC-SHA1 分片上传来处理（分片大小由 cloud meta `_chunk_mib` 来自 config 1..64）；完成 XML 带分片清单、可能回调头，列举自有目录核验。失败分片会尝试 abort。**v0.5.1 关键不变量：`fid/file_id` 与 `pick_code/pc` 不同，最终核验须持久化实际列表条目的独立 `pick_code`；官方真实列表使用紧凑别名 fid/fn/fs/pc，统一归一化但保留选择码。旧 locator 缺 pick 时只能按 folder/file 精确核验后只读回查，不重传。**已用真实账号观察一次小文件上传成功、回放及官方删除；未捕获内部请求确认该次实际走全分片或优化分支，不能声称签名、endpoint、callback、分片界限或限流均逐项真实验证。真实报告见 [REAL-VALIDATION](REAL-VALIDATION.md)。
- 写 `access_token` 只到官方 API 基址；不对 OpenList 或 raw 下载 URL 转发。播放 `resolve_remote` 用保存/回查的独立 `pick_code` 走官方 downurl 取临时地址；不得用 `file_id` 冒充选择码。删除官方 `/open/ufile/delete` 前列自有目录核对 fid/name/size。真实小文件验证了 Range206、完整200字节同源与官方删除后账本/租约结算；任何实际账号资格/授权范围由用户确认。

## 5. 配置、管理 API 与 UI 钩子

- 非 TMDB 来源：`delivery` 默认 link，只接受 link/download/transfer；OpenList 禁 download。transfer 日志/校验读 `storage_id`（OpenList 来源另可 target_storage_id）、`retention` 默认keep、`target_path`。目标库、已启用存储、目录形状验证在 automation/api.rs validate_config。OpenList 来源目录 `path` 必需绝对。
- Settings 新增 `lifecycle_reclaim_remote`；生命周期 `lifecycle_bools` 相应更新；`automation_view` 添加 Libraries（媒体库集合含Id/Name/CollectionType）、Storages、Transfers。别移除 Libraries，前端手工表单依赖它。
- Admin：`GET/POST /lumen/admin/storages`，`PUT/DELETE /storages/:id`，`POST /storages/:id/check`，`GET /storages/:id/list`；`GET/POST /transfers`，`POST /transfers/:id/retry`，`DELETE /transfers/:id`，`POST /transfers/:id/reclaim`。`GET automation` 已含存储/转移。总路由挂在现有 admin group，保持 /emby 与 /rest 中间件兼容。
- `web/app.js` v0.5 钩子：KIND_LABEL/KIND_ICON 增加 openlist；renderAdmin 调 V05.extraAdmin，再 polish，底部 attach；renderSourceConfig 渲后 decorateSourceConfig，openSourceForm 后 decorateSourceForm，submitSource 调 readSourceForm；delivery 直接读表单不再只映射 link/download；保存 toast 区分转存。新增 admin-v05.js 嵌入 `src/web.rs` include_str 与 `/web/admin-v05.js` 路由，index.html 在 app.js 前 defer。
- `H = {esc,ico,api,toast,setBusy,confirmDialog,loadAdmin,state}`；V05 API 用 H.api。转存活动时 polish 定时 H.loadAdmin，遇到 modal 或输入聚焦延后。表单隐藏字段仍可通过 disabled 等合理方式避免误读；每次渲染重新 sync mode，否则首屏显两组字段。旧 v03/v04 hook 要保留。
- 删除前确认、立即回收前确认、失败重试后自动刷新、仅移除记录不删远端。动态错误/凭据必须 esc/不渲染明文；测试里假 token 从未进 DOM。新增 CSS 尽量复用现有，不应改坏移动/主页面。

## 6. 测试、回归和已修陷阱

- 命令、环境与每套范围见 [TESTING](TESTING.md)。关键：所有运行环境变量是 `LUMEN_` 前缀；Rust库单测用 GNU debug；v0.5.1 五套 Node 集成在最终 GNU release 上运行（v0.5.0 的 release 仅冒烟是历史）。每个改变默认策略的全量脚本用全新数据目录；继承旧种子变量会污染计数。Node脚本仅内置模块，v05 会自起本地模拟服务。
- v0.5 修复过：`register_remote` 在 ingest 前导致所有权永远不成立 → 调换顺序；115 删除 provider tag 不匹配 → 两种 tag 都处理；OpenList 上传 jobs DTO无 RemoteSize → 测试用实际 BytesDone/Total；前端未初始化 storage mode 两组同现 → polish sync；手工转存表单无库可选 → automation_view 补 Libraries；认证切换旧秘密残留 → 清旧专属；测试期待旧版本号已升到0.5；v0.5.1 修复真实缺陷：115 fid≠pick_code → 保存列表独立选择码并兼容旧 locator 核验回查；真实官方紧凑字段 fid/fn/fs/pc → 列表归一化并同步来源读取；手动立即回收 → 清除内存活跃访问、租约转 reclaimed 并累计 ReclaimCount/BytesSaved。
- v0.5.1 产品源码在最终修复后冻结并完成构建、115项回归及真实探针回放/回收；之后只同步文档、测试夹具与版本声明，不更改生产行为。验证服务、探针、终端及隔离凭据数据均已清理，最终状态以交付报告为准。
- 接手改后端/前端后请重新 cargo build/test 与真浏览器；改 v05 测试后 `node --check`。真实账号实验与模拟测试分开记录，不把假 token 或开发者机器路径写进发布资产。

## 7. 当前风险与后续优先级

1. **真实供应商已有极小规模基线，继续前先读限制**：用户自备真实 OpenList 与 115 账号各一次小文件上传、回放、回收已观察成功，详见 [REAL-VALIDATION](REAL-VALIDATION.md)。未验证的包括 v0.5.1 重复新上传（真实响应结构单测与模拟覆盖新 locator 写入）、OpenList 密码模式/其它驱动、真实大文件/视频/第三方客户端、并发/限流/断点续传/供应商配额释放。任何后续真实测试先取得明确限额授权，只用 Lumen 自建唯一探针，不扫描用户大目录或改既有文件。若接口变化，适配点集中在 cloud.rs，并有协议假服务回归保护。
2. **中断/幂等**：重启重置 fetching/uploading→queued；暂存可能重用，但真实供应商半成品、已存在同名、重试产生孤儿需要人工/后续对账，不应宣传断点续传完备。可加可恢复上传会话、清理未登记副本、速率/并发限制。
3. **115续期与多账号**：当前需有效用户 access_token；若做 refresh，必须原子轮换、防日志泄露，并核实资格。不要用非官方接口或伪装授权绕过。
4. **更大范围**：原生 WebDAV/S3/更多网盘驱动、字幕多来源策略选择、云端播放缓存等可做后续，但本版已交付用户要求的整链真实上传/索引/回收和重要选项，勿将其描述为已内置全部驱动。
5. **安全**：管理台默认 LAN-open，云管理员 Token/access_token 是高权限秘密；部署只信网络、必要时 TLS反代/主机防火墙，保护 data_dir 权限与备份。当前静态 DB 未做密钥保险箱。

## 8. 发布核对

- 工作区交付二进制与源码文档，仓库为公开 GitHub `liangnianzhi/lumen-emby` main（最终提交哈希见交付报告）。文本推送须逐字与本地一致；dist 二进制在本地交付，GitHub Actions 未实跑、未创建正式 Release。
- 所有验证为本地 Windows 环境；不把本页、旧版说明、模拟测试或一次真实小文件探针解释为供应商 SLA。用户明确要求真正转存与多选项：v0.5 通过官方上传自有 115 与 OpenList 适配实现实际副本流转；v0.5.1 按用户真实账号授权修复并复测 115 回放/回收与手动结算。已实联范围、原始缺陷及仍未验证事项如实写入 [REAL-VALIDATION](REAL-VALIDATION.md)。
