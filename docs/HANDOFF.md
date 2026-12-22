# Lumen v0.4.0 维护交接

本文记录这一轮开发结束时的真实状态、设计理由、易回归边界和下一步。功能用法看 [README.md](../README.md)，协议细节看 [COMPATIBILITY.md](COMPATIBILITY.md)，生命周期与音乐接口分别看 [LIFECYCLE.md](LIFECYCLE.md)、[SUBSONIC.md](SUBSONIC.md)。仓库是原创的 Lumen，不是 Navidrome/Gonic/Jellyfin 的改名或 Go 服务打包。

## 1. 产品方向与版本演进

用户最终希望的是“无感化的观影”：Emby 客户端仍有中文海报墙/浏览/播放，但片源优先以链接按需经本机代理流式提供，不默认把整个库持久下载到本机；合法授权能力就绪时快速观看，观看后按明确策略回收 Lumen 自己新增的临时副本。音乐客户端也应能通过同一项目听歌。工作必须遵守版权、服务条款和官方开放能力边界，不实现盗版采集、验证码/DRM 绕过或非官方 115 跨账号转存。

- **v0.1**：轻量 Emby 兼容 Rust 服务器、原生探测、局域网模式；早期转码雏形后来移除。
- **v0.2**：中文免登录 Web 管理台；RSS/Atom/Telegram/OpenSubtitles/Assrt 等自动化；显式下载、字幕、115 自有授权文件适配；首轮公开仓库与 Release 工作流配置。
- **v0.3**：链接优先默认交付、虚拟链接条目/实时代理 Range、本地 STRM 指针、TMDB 官方目录元数据与归因、内嵌字幕只读通告、独立历史 v03 模块；公开仓库文本核验。SubHD/Douban 经调研无公开官方 API 的边界设在文档。
- **v0.4（当前）**：在一个 Rust 二进制内集成 Subsonic/OpenSubsonic 类音乐入口；权限受控的资源所有权账本、播放租约、停止宽限与空闲回退回收；收紧撤回权限保护。所有重复的进展以 v0.4 文档为准。

## 2. 当前基线状态

- 源码、内嵌前端、测试、脚本、工作流和文档为 **v0.4.0**，Cargo.toml 与 Cargo.lock 一致。
- 最终本地结论：库单测 **54**、核心 E2E **16**、自动化隔离复跑 **8**、v0.3 无嵌入场景 **8**、v0.4 **11**，合计本地 **97 项通过**。详细范围、边界与复跑注意事项见 [TESTING.md](TESTING.md)。
- 最终 Windows x64 GNU/UCRT release 由 WinLibs MinGW-w64 GCC 16.2.0 工具链实建，最终重新构建测得 **32.00 秒**，0 warnings，产物 **4,790,272 字节（4.568 MiB）**，SHA-256 <code>dc8c2061f673fb881820938bc5956e0f85574b8e6b39414d20be65a3172b5d97</code>，交付保留于忽略的 <code>dist/lumen-windows-x86_64.exe</code>。本地 release 只单独启动核验 health/overview/defaults 与空载采样，未在 release 重跑全部 97，不代表 GitHub Actions 成功。
- 空载（10 项本地合成种子，无来源/下载/播放/字幕任务）稳定 WorkingSet **9,728,000 B = 9.277 MiB**，Private **2,977,792 B = 2.840 MiB**；测量范围/旧版数字严格见 [MEASUREMENTS.md](MEASUREMENTS.md)。不宣传并发/跨平台基准。
- GitHub 仓库 https://github.com/liangnianzhi/lumen-emby ，基线 main；本地工作目录无 .git，之前通过经授权的 GitHub MCP 按文件推送文本并远端比对。交付收尾只保留源代码文本/产物，开发缓存清理情况见第 9 节。没有正式 v0.4 Release 资产或真实账号验收。

## 3. 架构地图

Rust 单进程：axum/tokio 提供 HTTP，reqwest rustls 出站，rusqlite bundled SQLite，Tokio 周期 worker 轮询采集/任务并 sweep 生命周期。前端是编译时 include_str! 嵌入的普通 HTML/CSS/JS，不需要 Node 运行时或单独静态服务器。

| 路径 | 职责/维护要点 |
| --- | --- |
| src/lib.rs | 构造路由、挂载 Emby/admin/web 与独立 /rest/:endpoint 网关、路由权限中间件和路径规范化。增加模块/端点时注意 normalize_path 必须保持原 /rest 路径与 query。 |
| src/config.rs, state.rs | 环境配置/clamp、AppState（DB/config/扫描锁/启动信息/生命周期）。环境只用于运行配置，数据库管理设置覆盖业务值。 |
| src/db.rs, models.rs | SQLite schema/迁移式 init、条目/UserItemData/PlaySession/设置持久化。删除 item 事务处理关联数据。 |
| src/scanner.rs, probe.rs, embedded.rs, media.rs | 原生媒体探测、内嵌轨通告、扫描入库；media::serve_direct/serve_image 为 Emby 与 Subsonic 共用字节入口。 |
| src/links.rs, catalog.rs, nfo.rs | 虚拟链接目标、实时解析/代理、链接条目与 TMDB 公共元数据缓存（海报外链而非下载）。 |
| src/automation/mod.rs, sources.rs, download.rs, subtitles.rs, api.rs | 三 worker 流程与设置/视图 API；link 默认登记，download 显式走原子下载；自动字幕；115 自有授权 URL 现取。 |
| src/lifecycle.rs | 新增所有权账本/租约和清理策略；任何写删路径都应保持“opt-in、仅新增、仅本地 owned、权限可撤回”四原则。 |
| src/subsonic.rs | 独立认证全音乐网关；共享 DB 中的 MusicArtist/MusicAlbum/Audio 与媒体字节、收藏/计数；不要把它误当 Emby 用户自动放行。 |
| src/admin.rs, items.rs, dto.rs, auth.rs | 管理概览、浏览/播放 DTO、身份与规范化。管理凭据 write-only。 |
| web/app.js, admin-v03.js, admin-v04.js, index.html, app.css, src/web.rs | 内嵌控制台；v04 段负责 lifecycle 与 Subsonic 独立表单/主逻辑。脚本改动后须重建二进制再用真实浏览器检查，无前端 bundler。 |
| tests/*.mjs | 无账号外部集成客户端；mock 启本地回环。fixtures 生成由 Python+FFmpeg 仅开发时完成。 |
| docs/*, README, CHANGELOG, .github/workflows | 运维、协议、测量、验证、发布与交接文本；工作流已经写入但没有实际 Actions 运行证据。 |

## 4. 核心设计与安全不变量

### 链接优先与低持久化

默认来源交付是 **link**，虚拟条目把片源作为可刷新/可撤销的引用，本机不永久存影片字节；播放经本机代理实时向合法上游取流并透传 Range/Content headers。STRM 是实体库内本地小指针文件，不是 API 的 source kind。本地图片尽量存外链 URL 或按原始字节代理，TMDB 公共目录只缓存元数据到库，遵守官方 API 与署名。默认链接播放不等于不需要网络，也不等同上游直链永久/CDN 都支持 Range。115 自己的文件适配在播放/下载解析时取临时 URL；续期、上游失效与真实账号授权待实测。

### 生命周期：不是“凡本机视频看完就删”

- 总开关 lifecycle_enabled 默认 true，只决定账本/租约机制是否生效；reclaim_downloads 与 reclaim_subtitles 默认 false，不因升级自动删文件。
- 只有显式 download 模式中 **Lumen 自己完成的新下载媒体**，以及 OpenSubtitles/Assrt **Lumen 自己新保存的受管 SRT**，在启用相应权限后才通过 register_download/register_subtitle 写入所有权账本。既有扫描原件、外部路径与链接目标绝不纳入删除；下载未访问就不启动“看完计时”。
- 播放 Started/Progress 维持保护；Stopped 进入可配置 grace；无 Stopped 的访问以 idle fallback 到期。范围续读只更新内存 access，避免每 Range 写盘；状态转折才落账本。后台 2s tick 及手动 sweep 复用策略。
- 删除仅针对账本 canonical 路径且确认普通 owned 本地文件；失败可重试并保留审计；metadata 清理、历史任务保留 reclaimed 而非偷偷重下。删除数据库条目/空容器不等于删除用户原始媒体。
- 撤回首选项或总开关会暂停 active/grace 租约并清除内存中的访问计时；到期器不处理受保护项。恢复权限不能凭旧计时器删文件，需要新的访问/播放重新建立租约。该保护是本轮真实修复的 bug，不能为效率而绕过。
- 目前没有云上传归属账本，不能自动删 115 或伪造回收云空间；上传/离线/降权/权限撤回等官方能力仍仅调研。产品默认不新增本地副本，临时远程缓存未实现为功能，勿把私有提交数解释为有外部缓存。

### Subsonic 音乐入口

- 默认关闭，独立启用开关 + 用户/密码；LAN-open 的 Emby 免登录策略不自动放行音乐。密码以明文业务设置存本机 SQLite，不在管理 API/DOM 回传；这是本地自托管服务，生产必须保护磁盘/备份并放可信 LAN/反向代理 HTTPS 后，别直接暴露公网。
- GET/POST form，/rest/{method} 或 .view，XML 默认/f=json envelope；p可明文或 enc:hex，t=lowercase MD5(password+salt)；apiKey 明确不支持报 42，不把未广告 extension 当已实现。协议错误 HTTP 200 失败壳；二进制失败也用 XML。版本 type/serverVersion 等为目标互操作声明，不等于官方认证。
- 复用同一音乐库和稳定 ID，仅 Audio 作为歌曲；Artist/Album 聚合与 Emby 统计共享。stream/download 原字节/HEAD/Range 不转码不改码率；scrobble submission=false 只 now-playing/started，不记 playCount；true 才更新共享计数/最后播放并 stopped 启动回收宽限。getPlaylists 空、getPlaylist error70，不支持转码/点唱机/播客。
- 真实第三方客户端（DSub/Symfonium/Feishin 等）还没逐一连线验收；只能宣称本地 HTTP 协议 fixture 覆盖，不宣称完整兼容认证。

## 5. 115 官方能力研究结论与代码边界

2026-12-22 核验的公开官方文档等资料表明：网页链接只是调研材料，不是 Lumen 已实现集成。

- **秒传**：官方上传初始化（init）支持在给自己授权上传时提供整文件 SHA1/预哈希等，status=2 表示服务端已有内容可完成，status=1 需真实上传 get_token/resume。它是授权上传的优化，不是可凭任意哈希/他人分享跨账号导入；没有真实资质/账号/分段限额实测，不能对用户承诺“任何热片即时入库”。
- **离线**：官方有离线下载任务/配额/删除等接口，但只能用于合法有权限来源，配额和版权规则严格；Lumen 当前并未接入自动离线缓存，订阅抓任意盗版源不是本项目实现。
- **官方云内复制**：自有空间文件 copy 等可做优化，不等于跨账号转存。未发现官方通用任意订阅片源进个人库的捷径，不把非官方 API 当官方支持。
- **现有自有授权读取**：当前 src/automation/sources.rs 只按用户授权的云文件列取/解析播放链接，不新增上传、离线、refresh_token 自动续期、删除云文件。默认域名 proapi.115.com 是既往社区实践配置，非官方明示为第三方资源域；账号资格、审核、频控和 HTTPS/连接可靠性须账号方与官方确认后再实测。管理台及文档不向用户索要明文主密码。
- **若下一步官方接入**：先获得官方开发者范围/授权，再实现授权码授权与 refresh_token 原子轮换（加密存储需单列威胁模型），上传前哈希/成本检查、临时自有上传账本、配额/速率/失败补偿、显式确认后的自有临时文件清理。删除接口不是即时释放配额或撤回已发 URL 的保证；不得自动删非 Lumen 创建/授权范围外文件。

## 6. 为何继续第一方 Rust，而不是重写 Go/sidecar

评估过 Go 的第一方服务器 Navidrome/Gonic 等成熟方案。若用户目标只是独立音乐服务器它们很好；这里目标是保留同一 Lumen 数据库、媒体字节入口、周期任务/账本、中文无登录 Emby、轻量单二进制。它们不是可任意嵌入的小型 SDK，通常自带 HTTP/DB/扫描/转码边界，和现有模型、路由/回收关联整合成本高于新增协议模块；作为外部 sidecar 又引入另一进程、端口、数据副本、凭据、版本适配、GPL-3.0 合规/许可义务与升级面。Go 语言本身没有问题。我们选择用现有 axum/rusqlite 实现 Subsonic/OpenSubsonic 兼容面，避免架构重写丢失已验证 Emby 功能与资源控制。没有做跨语言吞吐/资源基准，不据小二进制断言 Go 服务差或 Lumen 一定更快。若未来真需成熟转码/大规模多用户管理，可选集成官方/开源组件但要重新评估许可、资源、数据与产品边界，不能无声偷换品牌。

## 7. 本轮踩坑与修复经验（防回归）

1. **Windows canonical path 前缀**：std::fs::canonicalize 得到 verbatim 前缀 \\?\，scanner 存的 media.path 通常没有。register 曾只字符串全等，导致字幕登记而媒体未登记。现在 register 接受 raw/comparable 相等，账本内部保留 canonical 做删除限定；metadata 清理比较忽略前缀、Windows 忽略大小写；SQL 同时比原始/可比路径，避免漏清字幕轨或任务。路径比较改动后用真实 windows 集成回收测试，不可只测 Unix。
2. **撤回权限不能留下仍 active/grace 的旧计时器**：refresh_policy 检测 enabled 或对应 kind 权限从 true 到 false，UPDATE 租约 paused、stopped_at=NULL 并清内存访问；reclaim_due 对受保护项 continue，若有失败优先报错误、不 finalize 为回收。恢复权限不自动武装旧租约；用户重新访问。测试第 11 场景和 97 总数相关，不能只做 happy path。
3. **测试环境继承 PowerShell 环境变量**：LUMEN_MOVIES/TVSHOWS/MUSIC/LUMEN_SEED_LIBRARIES 会在启动时建额外库，精确数量断言（如 Audio 4 !== 2）误以为回归。最终 v04 用未 seed 的隔离启动与短超时，finally 清理。开发机曾经历失败测试，不都把失败藏起来或把测试 bug 说成产品 bug。
4. **自动化偶发等待超时**：最终串行曾 7/8，单独重跑 8/8；不能声称 root cause 已证实/长期零 flaky。如有持续失败保留完整日志核对 worker 时序/网络 mock，而不是无限重跑或放宽断言。
5. **仅开发链工具，不是运行时**：编译 GNU 需编译器/PATH；素材生成用 bundled Python scripts/make_fixtures.py + FFmpeg；最终产品运行不调用 FFmpeg。清理 target/工具链后想重编需要重新准备，不要删源文件、Cargo.lock、dist 成品。
6. **实际浏览器测试**：只 curl HTML 不够；嵌入 JS 重建后用真实 builtin headless 操作，检查默认字段、非法 input 原生约束、write-only/clear、toast/回显、XSS 字面转义。浏览器集成脚本曾把宿主变量误写进 evaluate_page 导致宿主 ReferenceError；那是测试脚本错误，不应误报产品 console error。必要时重置浏览器会话，不能伪造截图或宣称真实账号。
7. **版本/文档漂移**：Cargo.toml、Cargo.lock、health/overview、Subsonic serverVersion、前端标题、测试期望、CHANGELOG、README/docs、release 测量需同步。本轮最终工具链修正为 WinLibs GCC，不复用旧 LLVM-MinGW 或缺修复数字。Actions 配置存在≠成功运行，正式 release 未做。

## 8. 常用维护与发布清单

1. 修改 Rust：cargo fmt/check；按 BUILD 用 MSVC 或 GNU 工具链 build --locked --lib test。产物运行前先停旧实例，Windows 持有 exe 会拒绝覆盖。
2. 改前端：Node --check 三个 JS；cargo rebuild 嵌入；真实浏览器 smoke；不用 Node 作为部署依赖。
3. 对新鲜隔离数据逐套回归（或按 workflow 设 4 shards），记录失败但不改断言掩盖；对设置/磁盘所有权/路径/权限撤回优先补充集成测试。
4. release --locked，核对 SHA/大小；更新 MEASUREMENTS 测真实最终产物，说明采样环境。GitHub Actions 真运行需另开权限/实际观察日志；本文不伪称已跑。
5. 公开文本推送以最终 GitHub main 为准，不推 target/缓存/假测试密码/临时媒体/用户数据库；本地无 .git 的工作方式要手动确保新文件全部列出，远端逐文件核对内容。
6. 交付后按需清理仅本地开发缓存（target/.devtools/.dsh-browser/Temp工具链与素材），保留仓库源、dist 成品、用户数据。用户的媒体与真正的 Telegram/Subsonic 凭据绝不清理。

## 9. 当前交付与未完成边界

最终收尾已保留源码/文档/测试/脚本/本机已验证 dist exe，删除 workspace target（清理前约 2,016 MiB）及本轮 Temp lumen-* 工具链/FFmpeg/素材/中间测试产物（约 3,470 MiB），共释放开发暂存约 5,486 MiB。清理后工作区约 6 MiB（具体见 MEASUREMENTS）。Cargo 全局缓存可能位于工作区之外，本次未删，也不影响产品运行；重新编译前须重新准备工具链与夹具。仓库只含原创代码/文档和前期素材来源/许可证声明，未带任何实际账号机密。

仍未实现/未实测：真实 115/Telegram/TMDB/字幕账号联调、官方上传秒传/离线/复制/云回收的新增自动化、Douban/SubHD 公开官方接入（当前合规边界为无官方 API 不抓反爬，只人工外链研究）、第三方案客户端逐一实联、音视频解码/转码/DRM/歌单编辑等。后续优先做真实授权实测与端到端验收，再把官方能力纳入有所有权/配额/显式确认的安全账本；没有用户明确授权不扩展盗版采集或绕过服务条款。
