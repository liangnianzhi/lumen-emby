# Lumen 媒体中心 · v0.5.1

**同一个 Rust 单可执行文件：把授权来源中的资源转存到你自己的存储，用 Emby / Subsonic 兼容客户端看片听歌，播放后按策略回收。**

> v0.5 更正了 v0.4 的断点：v0.4 只做到「取得可播放链接」，没有上传或删除云端文件。v0.5 新增**真正把字节上传到目标存储、核验结果、建立可播放索引、按归属回收**的转存链路。用户仍可在每个环节选择不复制，或仅对 Lumen 自己创建的副本启用回收。

## 资源怎么流动

| 阶段 | 可选项 | 实际结果 |
|---|---|---|
| 1. 发现 | 本地目录扫描；RSS / Atom / URL / Telegram / 自有 115 授权目录等来源；OpenList 目录；TMDB 榜单 | TMDB 只提供目录元数据，不是片源。OpenList 目录可按需出现虚拟链接，无需先复制。 |
| 2. 投递 | `link` 按需引用、`download` 下载到本地媒体库、`transfer` 暂存后上传到目标存储 | 同一来源可改投递方式；不是所有来源都支持每种方式，保存时校验。OpenList 来源可选 `link` 或 `transfer`，不直接下载到本地库。 |
| 3. 存储 | 本地媒体库；OpenList 所聚合的网盘/驱动；用户自有许可的 115 开放平台空间 | `keep` 保留远端副本；`ephemeral` 在开启远程回收时登记为 Lumen 自传的临时副本。 |
| 4. 播放 | Emby 兼容 `/emby` 与 `/emby` 海报墙、用户数据、播放事件；Subsonic/OpenSubsonic 兼容的 `/rest` 音乐接口 | 视频条目无转码；音频保留原始字节并支持 Range。OpenList 每次播放重新取驱动临时地址；115 播放再解析官方下载地址。 |
| 5. 字幕 | 外部字幕伴随文件；现有 OpenSubtitles / Assrt 等配置；内置探测与本地存储 | 字幕保存位置、语言和自动获取按现有设置工作。只有 Lumen 新下载并登记的媒体或新保存的字幕才可能回收。 |
| 6. 回收 | 默认不开下载/字幕/远端回收；各自独立开关、宽限期与空闲兜底 | 本地只删自己登记的新副本，既有本地文件保持受保护；远端经核验后调用存储的官方删除能力，清理 Lumen 的虚拟条目和归属账本。 |

## v0.5 的转存链

### OpenList：把 OpenList 能访问的盘作为来源或目标

- 存储连接选择 `openlist`，填写可访问的 OpenList 根地址。支持管理员 API Token，或用户名加密码：密码登录按 OpenList 的 SHA-256 规则在客户端计算，成功后缓存短期会话令牌；遇到 401 会清除缓存后重试。
- 作**目标**时，Lumen 先取到源字节，写入 `data_dir/staging`，再通过 OpenList `PUT /api/fs/put` 以原始字节上传。请求显式使用 `Overwrite: false`，随后 `fs/get` 核验大小，才写入媒体索引。是否支持 Range 播放、上传、删除由 OpenList 及其具体存储驱动决定。
- 作**来源**时，`link` 只列目录并建立虚拟条目；点开时再 `fs/get` 获取新鲜 `raw_url`。管理员 Token 不发给驱动临时地址。`transfer` 则从该来源读取字节，上传到所选的另一存储连接或同一 OpenList 中的目录。OpenList → OpenList / 115 是实际下载再上传，**不是**服务端秒复制，也不承诺驱动层秒传。
- 连接配置与凭据管理见 [转存与存储](docs/TRANSFER.md)。不要把 OpenList 的管理员 Token 暴露给不可信客户端；本版本不调用离线下载任务接口。

### 115：官方开放平台上传、核验、播放与删除

- 存储连接选择 `cloud115`，只使用用户自备的开放平台 `access_token`（Bearer）。**不读取账号 Cookie，不调用非官方上传接口，也不把任意片源假称为跨账号秒传。**
- 后台按官方上传流程：`upload/init` 提交文件名、大小、整文件 SHA-1 与目标目录；服务端返回已完成去重时，核验返回的文件标识并列举自有目录匹配名称/大小；要求上传时，取临时上传凭据，按配置的分片大小（默认 8 MiB，可设 1–64）上传分片、合并，再核验自有目录结果。
- 只有上传成功且核验通过，才建立可播放的 `cloud115_upload` 条目；播放使用官方下载地址解析，不公开上游令牌。`ephemeral` 登记归属；到期或手动回收调用官方删除接口，删除前再次核对目录、文件标识、名称、大小。
- 官方「快传/秒传」优化是否命中由服务端决定，前置条件、账号资格与服务端行为须以官方当前规则为准。它不是把其他账号的网盘文件或任意哈希转进你空间的功能。Lumen 也没有实现离线链接/BT/磁力任务或跨账号转存。
- **v0.5.1 真实账号限额验证**：使用用户真实授权的 115 与自建 OpenList，各以一个约 3 KiB 的自建合成探针完成上传、播放与仅针对该探针的回收。115 首轮暴露的 `pick_code` 丢失及真实目录紧凑字段问题已修复；v0.5.1 对原探针回放 Range/完整读取字节一致、回收成功，没有为复验重复上传。详见 [真实账号验证记录](docs/REAL-VALIDATION.md)，其中列明未覆盖分支与配额边界。
- 访问令牌到期时当前版本不会自动轮换刷新，需要重新提供有效令牌。不要把未验证的测试凭据放入交付数据目录。官方接口细节和限制见 [转存与存储](docs/TRANSFER.md)。

### 看完删除，删的一定是 Lumen 自己创建的副本

| 选项 | 默认 | 作用范围 |
|---|---|---|
| `lifecycle_enabled` | 开 | 生命周期总闸门；关闭或撤权会暂停尚未完成的回收租约，不追溯删除既有文件。 |
| `lifecycle_reclaim_downloads` | 关 | 只回收 Lumen 通过投递/字幕流程**完成并登记**的本地新媒体与自己的字幕；原始素材、扫描入库的既有文件不删。 |
| `lifecycle_reclaim_subtitles` | 关 | 只回收 Lumen 自己新保存并登记的 SRT；删字幕引用和账本，不误删同目录的源字幕。 |
| `lifecycle_reclaim_remote` | 关 | 只回收 Lumen 以 `ephemeral` 上传、成功核验并列入归属账本的远端副本；不删原 OpenList 来源文件，也不删 `keep` 副本。到期仅对已登记资源有效。 |

`keep` 副本可播放但不会成为可自动/手动回收的远端资源；`ephemeral` 若在完成时未开启总闸门或远端回收，也不会事后自动追认为可删对象。远端删除由存储官方接口执行；删除成功不等于存储供应商立即释放配额，也不撤回已经签发给上游的临时地址。失败会保留可诊断错误，不能把「显示已回收」当作「云端供应商已释放空间」。详见 [生命周期](docs/LIFECYCLE.md)。

## 快速开始

工作区已交付 Windows x86-64 GNU 发布文件 `dist/lumen-windows-x86_64.exe`，5,045,248 字节（约 4,812 KiB），SHA-256：
`dea53e8d56e45499f8eba0741cd7c25061c83acc150a366608b089a0ed4b0d73`。

```powershell
$env:LUMEN_DATA_DIR = 'D:/LumenData'   # SQLite、账本、字幕、暂存与可选媒体库
$env:LUMEN_BIND = '127.0.0.1:8096'    # 默认 0.0.0.0:8096；先在本机体验可限制回环
& ./dist/lumen-windows-x86_64.exe
```

打开 `http://127.0.0.1:8096/`，在 Web 管理台添加媒体库；推荐首次使用先加一个存储连接、一个目录/授权来源，再决定各任务的投递与保留策略。数据库、设置和暂存均在 `LUMEN_DATA_DIR`。运行产品不需要 Node、FFmpeg、Go sidecar 或外部转码器；OpenList 是由你另行运行的服务。播放兼容性和真实客户端认证边界见文档。

## 管理入口与关键 API

- 管理台「采集、字幕与无感播放」新增**存储连接**、**资源转存**，来源表单的投递可选 `link / download / transfer`，并可在来源为 OpenList 或 115 时分别设置对应目标。凭据输入不回显，编辑时留空保持原值，切换认证方式清除旧模式令牌/密码与缓存会话。
- 生命周期区新增远端回收开关和资源类型；Subsonic 区维持独立用户名/密码与清除按钮。新增前端实际浏览器验证过保存、编辑、模式切换、删除连接、失败重试、仅移除任务记录及来源表单；v0.5.1 另以真实账号限额验证 OpenList 与 115 各一个合成探针的转存、回放和回收，详见 [真实账号验证记录](docs/REAL-VALIDATION.md)。
- 关键管理接口（均为 `/lumen/admin` 下的 JSON）：`GET/POST storages`、`PUT/DELETE storages/:id`、`POST storages/:id/check`、`GET storages/:id/list`；`GET/POST transfers`、`POST transfers/:id/retry`、`DELETE transfers/:id`、`POST transfers/:id/reclaim`。`GET automation` 同时返回 `Storages`、`Transfers`、`Libraries`、`Lifecycle`、`Sources`、`Jobs` 等。
- 外部协议：Emby 兼容 `/emby`；音乐 `/rest/{endpoint}`；内部管理接口并非设计为公网开放。默认 LAN-open 没有账号登录隔离，请只绑定可信网络，管理台和存储凭据不要暴露公网。数据库保存配置（包括自备云端令牌）以备运行使用，接口脱敏不是静态加密；妥善保护 `data_dir`。

## 验证到哪一步

- 最终 v0.5.1 本地总计 **115 项通过**：57 个库单测、16 项 Emby/本地媒体 E2E、8 项自动化、8 项链接优先 v0.3、11 项生命周期/Subsonic v0.4、15 项 OpenList/115 转存 v0.5。库单测在 GNU debug 测试二进制运行，五套 Node 集成脚本均在最终 GNU release 运行；GNU release 构建 0 warnings。测试用 Node 内置模块与本地模拟服务，不依赖真实云账号。GitHub Actions 未在本轮实际执行。
- **真实账号验证独立记录，不与本地模拟混计**：OpenList 上传/播放/回收闭环通过；115 在 v0.5.0 上传成功但回放暴露缺陷，v0.5.1 修正后对原探针回放 Range 206/84 字节、完整 200/3244 字节均与源一致，手动回收成功且账本归零。真实测试只使用一个小探针，未重复上传 115，也未验证大批量、限流或配额释放；见 [真实账号验证记录](docs/REAL-VALIDATION.md)。
- 模拟验证包含：OpenList Token 与密码登录、目录虚拟链接、流式 Range、原始字节上传与大小核验；115 官方 init → 临时凭据 → 分片上传 → 合并 → 目录核验，服务端直接完成的优化分支，上传副本播放、保留、手动回收、看后自动核验删除、跨存储源→目标、认证模式切换清除旧凭据。详见 [测试](docs/TESTING.md) 与 [真实账号验证记录](docs/REAL-VALIDATION.md)；v0.5.0 空载资源数字作为历史基线保留在 [测量](docs/MEASUREMENTS.md)。

## 明确没做什么

- 不抓盗版、不绕验证码、不调用非官方 115 上传/秒传接口、不伪造跨账号转存。只处理你有权访问的授权来源与自有存储。
- 不做转码、HLS 打包、比特率自适应、WebDAV/S3 原生挂载、音乐转码或点唱机。OpenList 已接入的是官方管理员 API 子集，不等于 Lumen 内置所有网盘驱动。
- 转存需临时本地空间和顺序后台任务；暂停恢复、供应商中断、多副本并发、限流、失败后的远端孤儿清理没有作生产级保证。不要在没有备份与权限审查的线上环境直接使用 `ephemeral` 删除。

## 文档

| 文档 | 内容 |
|---|---|
[README](README.md) 当前总览 · [新功能详解](docs/TRANSFER.md) 真实转存、两种存储配置、API、115 官方流程与边界 · [生命周期](docs/LIFECYCLE.md) · [Subsonic 音乐](docs/SUBSONIC.md) · [自动化](docs/AUTOMATION.md) · [兼容性](docs/COMPATIBILITY.md) · [测试](docs/TESTING.md) · [真实账号验证](docs/REAL-VALIDATION.md) · [测量](docs/MEASUREMENTS.md) · [构建](docs/BUILD.md) · [交接/架构](docs/HANDOFF.md) · [更新记录](CHANGELOG.md)。