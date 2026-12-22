# Lumen 交接文档（v0.3.0）

写给后续维护者或没有本次对话记忆的新会话。先读 [README](../README.md) 了解产品与用户目标，再读 [AUTOMATION.md](AUTOMATION.md) 操作配置、[COMPATIBILITY.md](COMPATIBILITY.md) 协议契约；本页记录现状、设计理由、踩过的坑和下一步。不要依据 v0.1 历史摘要恢复已删除的转码、外部 FFmpeg 或登录后台。

## 1. 当前状态与用户目标

- 仓库：<https://github.com/liangnianzhi/lumen-emby>，默认分支 main，MIT，Copyright © 2026 liangnianzhi。版本 Cargo.toml 0.3.0。v0.3.0 源码、测试、脚本、中文网页、文档与工作流纳入 main，精确提交以远端历史为准。
- 最初目标：自建轻量、主流 Emby 协议第三方客户端可接入的媒体服务器，低资源占用，代码/脚本/文档在 GitHub，由助手主动补细节，不让非程序员用户做技术决策。
- v0.2 转向：不要转码，相关工具移除；只中文局域网 IP 自用，不要账号密码系统/HTTPS；从本地为主改为自动化接入 115、Telegram 频道、分发链接、字幕站。已确定 Lumen 是**为项目从零编写的原创 Rust 软件**，非第三方改名、分支或包装；Emby 仅是协议兼容目标，不主张商标唯一或官方认证。
- v0.3 用户最新方向：研究 SubHD 能否用；解释并减少本地磁盘占用；全流程自动化但尽量少持久化，优先链接/极小 STRM/数据库引用，图片用 TMDB 远端链接，不把媒体搬回本地；订阅热门 TMDB/豆瓣等目录，把合法资源登记/转存 115 并取直链供 Emby 客户端按需播放；探测外挂与内嵌字幕，缺中文再自动取字幕；避免全库并发扫描/写链接之类压力大的工作量，降低内存 CPU 与写盘。
- 合规产品边界：不实现盗版抓取、绕过付费/DRM/验证码/Cloudflare、未授权 Cookie/逆向接口、非官方 115 分享转存、个人账号 MTProto 抓取。只接官方/公开且用户自有或获授权的来源；规则允许的地区和账号条件由使用者负责。SubHD 无已确认公开官方 API 且受 robots/反爬限制，只说明人工外站，不集成自动抓取；豆瓣无可自助官方 API，不抓；TMDB 用自己 Key 的官方 v3，显示归因。115 只官方 Open API 自有文件，实际开放平台政策可能变化且未真实账号实测。

当前交付状态：v0.3.0 代码、中文前端、链接/TMDB/内嵌字幕、回归测试、Windows x64 release 本地构建与占用测量、文档、CI/release 配置完成。**Actions 从未实际运行，尚无工作流产生的正式 GitHub Release；真实外部服务凭据/真实 Emby 商业客户端/Linux/macOS/MSVC 实跑未验证；72 项自动化在最终 debug 跑，release 只独立验证健康、概览、扫描与空载测量。** 不要把本地测试通过扩大成上述未验证事项。

## 2. 架构与源码地图

单 Rust 二进制，SQLite 元数据/索引；网页资源编译时嵌入，无需 Node/npm 运行时或前端打包器；无 FFmpeg 子进程或媒体编码。

| 文件/模块 | 责任 |
| --- | --- |
| Cargo.toml / Cargo.lock | v0.3.0；axum/tokio/reqwest(rustls,json,stream,gzip,multipart)、rusqlite bundled、roxmltree、zip、encoding_rs 等；release 体积 profile。 |
| src/main.rs / config.rs / state.rs | 环境配置、初始化 DB、本地用户、扫描、工作线程、绑定监听；应用状态与扫描锁。 |
| src/db.rs / models.rs / dto.rs / timeutil.rs | SQLite 与查询、条目/用户/媒体/字幕模型、Emby JSON 映射与时间格式。 |
| src/auth.rs / lib.rs / error.rs / params.rs / util.rs | LAN 合成身份、可选兼容令牌、规范化中间件、全部路由、错误信封、参数/Range/文件名工具。 |
| src/admin.rs | 概览、媒体库管理、按需扫描；允许 mixed 但不绑定目录、不调用文件扫描；library refresh。 |
| src/scanner.rs / probe.rs / nfo.rs | 本地实体/媒体库扫描、NFO 元数据、纯 Rust MP4/MOV/MP3/WAV/FLAC 等有限容器探测；有界读取不拉完整媒体；扫描预处理 STRM，链接条目在实体库重扫中保留。 |
| src/embedded.rs | 纯 Rust 只读轨表探测 MP4/MOV 系列与 MKV/WebM 大概率文本字幕轨；不抽字幕、不缓存媒体字节。 |
| src/links.rs | 不透明链接目标、HTTP/STRM/Telegram/115 懒解析、链接入库、增量元数据/外链图片、链接投影/移除。 |
| src/catalog.rs | TMDB 官方榜单缓存、离线标题/年份匹配、归因所需数据；TTL 约 180 天，Key 只写。 |
| src/automation/mod.rs | 自动化 schema/worker、每来源锁与调度、持久 auto_seen、入队/重试/删除、错误脱敏与 115/tmdb 分发。 |
| src/automation/sources.rs | RSS/Atom/MIME 推断、Telegram Bot API、115 官方列表/downurl；校验、逐条容错与部分成功 warnings。 |
| src/automation/download.rs | 显式下载队列 worker、原子 .part、超时、幂等改名、原生扫描及增量字幕；链接模式默认不经过此路径。 |
| src/automation/subtitles.rs | 缺中文判定、OpenSubtitles/Assrt、限流退避、校验解码/ZIP、本地或远程增量保存与重排。 |
| src/automation/api.rs | 自定义管理 API、设置与密钥写保护、脱敏快照、校验、删除/重试。 |
| src/media.rs / web.rs | 直连 Range/条件请求、链接流式代理、图片真实字节或307远端、字幕 VTT、签到、嵌入静态资源。 |
| web/index.html, app.js, app.css, admin-v03.js, manifest.json | 纯中文免登录前端。admin-v03.js 独立扩展链接索引/TMDB 目录与归因/TMDB 设置；app.js 主壳和主管理页调用其 hooks。 |
| tests/e2e.mjs, automation.mjs, v03.mjs | Node 内置模块协议、真实 worker 对本地 mock、链接优先验收；无 npm 依赖。 |
| scripts/make_fixtures.py；build-*.ps1/.sh | FFmpeg 仅开发时合成 fixture；release 构建/打包脚本。 |
| .github/workflows/ci.yml, release.yml | 三平台单测、Ubuntu 三测试分片、标签发布资产；只配置未观察运行。 |
| docs/research/*.md | v0.1 公开资料/调研历史，不是当前规范；如与新代码/文档冲突以代码和本页为准。 |

## 3. 关键决策及理由

1. **单二进制、链接优先。** 不再借 FFmpeg 做探测/编码；有限原生探测换低依赖与小体积。链接模式只登记 Movie/Audio 虚拟条目，播放时流式转发，因此大部分资源成本在按需网络/CPU I/O 而非磁盘。不能为了“探测更多”就恢复自动整片下载或并发探测远程内嵌字幕。
2. **不透明引用，不存易泄漏的完整签名。** 直链/STRM 由 link_targets 保存 URL；Telegram 只存 file_path 和来源 id、运行时取 token；115 只存 pick_code 和来源 id、播放/下载前重新 POST downurl，避免保存的临时链接过期；HTTP headers 从不直接投影给前端。来源删除可使依赖引用不可用，错误应提示重新配置/轮询。脱敏只是防意外泄漏，SQLite 中来源凭据/直链仍是明文，LAN 信任边界内不宣称静态加密。
3. **真实工作与本地 mock 分开。** 115/TG/字幕站/TMDB 的协议实现用本地 HTTP mock 做真实后端 worker、超时/重试/脱敏/流字节验证；没有伪装成已用真实账号验收。官方 API 可能变，未来加线上 smoke 需用户自己 Key，不提交密钥/录制私有 token。
4. **避免重复与重试风暴。** auto_seen 是持久已完成/已见 tombstone；RSS/TG/115 键按来源命名空间。链接入库将 target、item、seen 在一个 SQLite 事务提交，失败不会误烧 tombstone；下载先排队再写 part。全局不再用一个锁卡所有来源，每来源独立锁且调度先记时间再异步轮询；一个附件失败形成 warning/部分成功而不是丢 cursor 卡整频道。成功有剩余 warnings 时 LastError/Partial 可见，但管道继续。
5. **默认不写媒体，只有显式 download。** v0.2 已存在下载 worker 保留为 opt-in，下载有 connect/idle/total 超时、HTML/JSON 伪装拒绝、大小与 Content-Length 完整性检查、原子临时文件、LRU 无关。默认 link 为不落盘路线。mixed 库只存链接，普通库可混合扫描与链接；STRM 留在实体库扫描模型。
6. **元数据轻量缓存，不冒充可播放资源。** TMDB 目录只给简介/年份/评分/外链图 URL；普通入库只查缓存匹配，不逐片线上去重请求；没有 TMDB Key 给中文错误而不是出网失败循环。豆瓣/SubHD 未接是合规/技术边界，不应当作待修 bug。TMDB 归因是 API 使用条件，不在生产构建去掉；现在只保证英文官方声明和标志外链存在，正式公开发布前可按 TMDB 最新品牌规范复核标志来源/呈现。
7. **极其克制的字幕落盘与增量索引。** 本地探测只通告内嵌轨；两站可取的是外挂 SRT 小文本，ZIP 内存解压限定，失败不写半成品。远程条目保存到数据目录 subtitles 下，完成只 upsert 该条目、不整库扫描。STRM 重扫会恢复已完成的本地 sidecar；普通本地条目仍扫描同库更新。自动队列只针对刚下载/新链接命中的新条目，避免反复全库扫描；真实探测到中文内嵌或外挂就不请求站。简繁提示只按候选中文字段归类不转码文本；Assrt 剧集有 SxxEyy 与候选严格标记过滤，防取错集。
8. **限流和可重试状态。** HTTP 429 Retry-After 与 Assrt 30900 等用限流内部信号转 queued 延后 updated_at；Assrt 请求由全局门串行间隔。OpenSubtitles 下载跳到 CDN 使用独立 plain client，不带 API Key/Bearer；Assrt 仅同源 scheme/host/port 带 token，跨主机省略。未在真实额度下长跑。
9. **LAN 免登录是明确产品偏好。** 兼容登录仍发可选令牌供会登录的客户端；不是真正账号隔离。为避免 LAN 内误改 base 顺便外泄已有凭据，base 改动先撤销关联旧密钥/密码，同请求可重填，UI 对空密钥写明“留空保持”。这不能防能访问端口的人直接重新填。无 TLS/公网加固是范围外。
10. **源码嵌入与严格版本感知。** web/* 编译时 include_str，改完必须重建重启；前端管理员模块是多文件 IIFE 注入 window.LumenAdminV03，无构建工具。源码版本与 UI/测试断言同步，不能继续旧进程来验收新编译。

## 4. 已踩过并已修复的坑（保留教训）

- 规范化中间件必须装在路由之前外层 <code>Router::new().fallback_service(app).layer(...)</code>，直接挂内部 app 时大小写或 /emby 路径会先404。
- SQLite 非重入 std Mutex：worker 的 process_next 曾在持 conn guard 时调用 get_job/list_jobs 再锁同一 DB，完全冻结服务。领取 id 必须先用作用域释放 guard，再调用 DB。explicit offline tests 能暴露；看出“单个任务卡住后整个站超时”要优先怀疑锁。
- user_data 查询列顺序、ORDER BY 动态重复占位符绑定、显式同时写位置+已播的精确覆盖、删库/扫描并发锁、HLS LRU曾修过但 v0.2 已整体删转码，不要复活旧代码。
- 通用参数读取 json_str 对空字符串返回 None，而设置需要区分“未提交”和“显式空清除用户名/base”；使用原始 JSON Value。空密钥仍保持旧值，这是有意不对称。
- 原生 MP4 STREAM/轨道探针是有限 best-effort：MP4/MOV、MP3、WAV、FLAC 等主路径已测；不保证所有编码/异构容器/损坏文件。合成 FLAC 单测字节头曾写错而生产正确，修测试不迁就错数据。未知文件保守、不伪造，媒体兼容靠客户端真实解码。
- 内嵌轨探测是只读通告，不抽取；不能对外宣称“所有远程资源已解析字幕”。自动字幕仅本地/STRM 真实轨道可抑制站请求。
- 前端 confirmDialog 必须 openModal（会清 resolver）后再赋 state.modalResolve；之前顺序错导致确认后只关框不执行后端。测试确认必须看后端状态而非 toast 本身。同类：空 title 编辑需要显式 null 才删 config；mobile 窄屏 grid、同 hash 点击关闭抽屉也有修。
- 脱敏不只快照：Telegram 自定义 base 的 URL 中也有 /bot<token>/，应 rfind/file 或 /bot 提取真实 token；115 signed URL/token 可能在错误描述回显，先替换/隐藏全部 URL。测试断言 ConfiguredSecrets 列键名不是泄漏值，也不要求整个 JSON 不含字面 bot_token。
- Worker 与来源配置更新共享 SQLite 写入，测试需要足够等待 poll5s/backoff1s/Assrt50ms/下载 idle3s/total30s；旧 automation 偶发两项字幕超时曾重跑通过，没证实具体根因，不放宽断言也不宣称根除所有竞态。要增加稳定性先重复运行/计时日志。
- v0.2 E2E首次失败因内嵌发行版仍有旧 descriptor HasPassword true，修 dto 两处；测试版本/精确条目数用 fresh DATA_DIR，种子库会额外多 Resume/NextUp 项，测试期望不是产品回归。
- 临时 DSH 内置浏览器会话曾 boot fetch 后所有 fetch pending，reset 会话重新 open 恢复；真实部署不应把这个工具会话故障误判为应用 bug，但也不能以旧冒烟代替最终重启后的重新验收。

## 5. 当前验证证据

最终验证环境/数字详见 [MEASUREMENTS.md](MEASUREMENTS.md)、[TESTING.md](TESTING.md)：

- 最终 debug GNU 构建0 warnings；cargo test --locked --lib 39通过；e2e 16通过；automation 8通过；v03 含可选真实内嵌样本9通过（无可选样本预期8），合计72。
- 真实 headless 浏览器最终验收：中文首页/管理台、新增 mixed 无路径/不扫描、TMDB 表单榜单联动与只写 Key 清除、直链登记默认 link 无下载任务无媒体落盘、链接索引移除/来源/库删除确认真实后端状态、控制台无错误。无截图发布/无跨浏览器像素回归；实际视频触屏手势播放不应当由 JS 合成自动播放拒绝推断坏掉。
- 最终 release Windows x64 GNU 构建0 warnings、29.42秒（缓存条件）、4,609,024字节=4.3955MiB。启动扫描10项后空载稳定 WorkingSet 9,453,568字节=9.015625MiB，Private 2,834,432=2.703125MiB，peak 9,506,816约9.066MiB。早期读取WS略高是波动；只空载无来源/并发代理/下载/字幕/大规模，别当硬性内存上限。旧 v0.1/v0.2数字是历史。
- 本地最终 release 二进制可保留在被忽略的 dist/；GitHub Actions 未触发，仓库尚无正式发布资产。不要声称 Linux/macOS 已实测。

## 6. 本地开发、维护与发布注意

- 标准工具链命令见 [BUILD.md](BUILD.md)。Windows 本次特殊用 LLVM-MinGW GNU + 系统 UCRT 运行时，无 MinGW 运行 DLL 依赖；官方推荐普通开发机 MSVC 或 Linux/mac 对应工具链。不要将本机开发路径/下载的离线工具链写进产品配置。
- 改动顺序：先改源码/测试；cargo test；cargo build debug；停旧进程重启；用新 DATA_DIR 跑三套件与必要真实浏览器；cargo build --release --locked；测版本/体积/占用；更新 CHANGELOG/docs/version/UI断言；推 GitHub 核验；最后清理临时构建目录。服务停机用 Ctrl+C/受控信号，Windows exe 锁需先停再重建。LUMEN_DATA_DIR 默认自动创建，不要在仓库数据目录运行正式实例；不要推 target/.devtools/data/.dsh-browser/dist 等。
- 无本地 .git 的一次性交付通过 MCP 推文件；以后维护者可直接 git clone。GitHub MCP授权是交互会话内用户授权，过期需重新授权，不绕凭据。先查询远端已存在路径/提交避免覆盖并发远端更改。README/docs 中内部链接均相对仓库，不依赖本机绝对路径。
- CI release 文件已有质量/标签策略，但推送到 GitHub 不证明 Actions 执行。真实启用 Release 前需用有权限账号 push 标签 vX.Y.Z 或手动 dispatch，观察工作流并核验产物/SHA256；本次没有发布正式二进制资产，只声称脚本配置和本地 release 结果。外部依赖更新后先重新跑离线套件与 release，再评估锁文件/许可。

## 7. 下一步优先级（未做，不等于已实现）

1. **在真实 CI 运行首次验证**，修平台条件编译/链接问题并产出正式签名/校验和资产；三平台包管理/运行文档；真实客户端矩阵（至少常见 Emby 网页替代客户端、Android/TV、Apple 生态、Kodi 插件等），记录协议缺失请求而不是泛称兼容。
2. **真实服务只读验收**：用使用者自己的 TMDB Key 与授权资源验证榜单语言/地区、限流、真实 115 开放平台可用性与 token 刷新（目前未实现 refresh_token 自动轮换，过期需重配；还有政策变化风险），真实 Bot 频道大附件/自建 Local Bot API，真实字幕站额度/候选。不要在仓库/日志泄露 key、signed URL、私人消息。
3. **链接生态深度**：多个资源自动归并剧集/专辑、按来源选择不同库策略、播放上游失效时按需刷新与 circuit breaker、代理并发限流/背压/头尾元数据与带宽内存基准；为纯链接库设计可直接检索 TMDB 目录并关联合法来源的 UI 流程，而非自动生成虚构资源。TMDB 电视榜目前作为目录缓存，不要夸大成自动匹配所有 TV 链接的剧集层级。
4. **本地扫描进一步增量化和压力基准**：显式下载成功或本地库改动仍可能触发整库 scan；v0.3 降低的是远程登记/新链接/字幕的常见路径开销，未完成超大媒体库单文件变更的完全增量探测或全规模压测。可加按目录变更检测、分页限速、文件复用；不要为了性能伪造准确度。内嵌字幕可考虑安全只读提取或客户端兼容，但必须保持不做远程整片下载原则。
5. **增强可维护性与安全**：自动化测试重复运行/偶发超时定位、更多属性/并发测试、对 SQLite 明文凭据提供可选 OS 密钥存储、备份迁移与诊断导出（严格脱敏）；考虑给 LAN-open 加默认关闭的可选管理口令以服务不完全可信局域网，但这与用户当前免账号偏好冲突，不应擅自强制。SubHD/豆瓣只有确认官方许可自助接口才重评；不靠爬虫硬接。
6. **保留范围纪律**：不重新引入转码/FFmpeg运行时/HLS、不绕过 DRM/付费/反爬、不把网页文案改回多语言默认。先保持轻依赖、低写盘、可诚实测量的指标，再谈扩张。

## 8. 新会话建议开场

先读 README、本页、COMPATIBILITY、AUTOMATION、当前源码和测试；检查真实远端分支/工作流状态/现有运行进程，不要相信旧对话里的 PID、临时授权或「最新版」记忆。目标是理解现有架构后做增量改动并给出可复现验证。对用户汇报用中文、直接给结论与限制；技术决策自己评估，不要要求非程序员用户替你选框架/模块。保留原创归属、第三方许可与 TMDB 归因。
