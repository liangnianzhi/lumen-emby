# Lumen 交接文档（v0.2.0）

写给后续接手的维护者或没有本次对话记忆的新会话。先读 README 了解用户目标，再读本文了解现状、关键决策、踩过的坑和下一步；不要仅凭 v0.1 的历史摘要恢复已删除的功能。

## 1. 当前状态与用户目标

- 仓库：<https://github.com/liangnianzhi/lumen-emby>，默认分支 main，MIT。v0.2.0 源码、测试、脚本、中文网页、文档与工作流已纳入 main；精确提交以远端历史为准。
- 用户原始目标：自建轻量、可被主流 Emby 协议客户端接入的媒体服务器，资源占用小、细节完整、代码与文档都在 GitHub，由助手主动做技术决策和补齐，而不是让用户手工写代码。
- v0.2 的明确转向：用户表示不需要转码并要移除相关工具；只在中文环境、局域网 IP 自用，不需要登录账号系统或 HTTPS；不满足于纯本地，希望自动接入 115 等网盘、Telegram 频道、分发链接与字幕站，形成流程自动化。也询问 Lumen 是否原创以及是否有更合适自研架构。
- 结论口径：Lumen 是为本项目从零编写的原创 Rust 软件，不是第三方软件改名、分支或包装；Emby 只是协议兼容目标，不声称商标唯一或官方认证。v0.2 继续单二进制/低资源路线，自行实现轻量协议与自动化，而不是改造现成重型媒体服务器。

当前交付状态：v0.2.0 实现、协议/自动化/单元/浏览器本地验证、Windows x64 release 测量与完整中文文档均完成。GitHub Actions 配置已写好但未实际运行，尚无由工作流产生的正式 Release 资产；外部真实 115/Telegram/字幕站账号和官方 Emby 客户端未实测。不要把“测试通过”扩大成上述未验证事项。

## 2. 运行与验证速查

- 构建：cargo build --release --locked；默认产物 target/release/lumen(.exe)。本次 Windows 测量用 GNU/UCRT target x86_64-pc-windows-gnu，见 docs/BUILD.md。
- 启动：默认 0.0.0.0:8096、数据 ./data、纯中文免登录；LUMEN_DATA_DIR、LUMEN_BIND、LUMEN_LOCAL_USER 等见 README。首次空库没有媒体，管理台添加本地目录或扫描自动入库。
- 单元：cargo test --locked --lib，本地 28 通过。
- 协议 E2E：对 fresh 空数据目录服务运行 node tests/e2e.mjs，本地 16/16；同一套也在 release fresh 通过。
- 自动化 E2E：快速测试参数启动服务后 node tests/automation.mjs，本地 8/8。脚本仅 Node 内置模块并自带本机 HTTP mock，不需 npm。
- 环境变量 LUMEN_TEST_BASE、LUMEN_TEST_MEDIA 指向服务与合成素材。FFmpeg 仅在开发时生成 fixtures，不在产品运行时中。
- 本次产物：4,460,544 字节；空载工作集 9,306,112 字节（8.875 MiB）；私有内存 2,818,048 字节（2.6875 MiB）。不要混入 v0.1 旧数字或 debug 数字。详见 docs/MEASUREMENTS.md。
- 产品代码在 src/ 与 web/；测试在 tests/；生成测试素材脚本 scripts/make_fixtures.py；构建脚本 scripts/build-windows.ps1、scripts/build-unix.sh；CI 在 .github/workflows/ci.yml、release.yml；用户文档 README.md、docs/AUTOMATION.md、COMPATIBILITY.md、BUILD.md、TESTING.md、MEASUREMENTS.md、CHANGELOG.md。docs/research 是 v0.1 历史调研，不应覆盖 v0.2 现实。

## 3. 架构地图

| 位置 | 职责 |
| --- | --- |
| src/main.rs、config.rs、state.rs | 读取环境变量，初始化数据目录/DB/本地用户，绑定监听，启动后台 worker；纯中文启动日志 |
| src/lib.rs | 路由表、状态注入、请求体上限；规范化中间件必须在最外层先执行 |
| src/auth.rs | 局域网开放身份合成、可选 Emby token、兼容登录、系统信息、会话列表/能力/登出、路径规范化 |
| src/db.rs、models.rs | SQLite bundled 连接、迁移、媒体库/条目/用户数据/播放会话/设置及自动化表访问 |
| src/scanner.rs、nfo.rs、probe.rs | 文件扫描、NFO/图片/外挂字幕发现、纯 Rust 原生容器探测 |
| src/items.rs、dto.rs、params.rs | 查询/过滤/排序/分页、详情/系列/NextUp/个人状态、DTO 序列化、参数解析 |
| src/media.rs | PlaybackInfo、直连视频/音频、Range/条件请求、图片/下载、字幕转 VTT/偏移、播放签到 |
| src/admin.rs | overview、媒体库 CRUD 与扫描、全库刷新 |
| src/web.rs、web/ | include_str 内嵌纯中文单页、CSS、JS、manifest、favicon；零 npm 依赖 |
| src/automation/mod.rs | 表初始化、持久去重、来源轮询协调、脱敏、worker 主循环、任务重试/清理 |
| src/automation/sources.rs | RSS/Atom/直链/Telegram/115 适配，115 下载时重新换取临时地址 |
| src/automation/download.rs | 流式下载、原子落盘、大小/类型/时长/空闲校验、入库触发 |
| src/automation/subtitles.rs | OpenSubtitles/Assrt 搜索下载、节流退避、语言/编码/时间轴/ZIP 校验、自动排队 |
| src/automation/api.rs | 管理 API 快照/增删改、设置只写凭据、脱敏、base 变化撤销旧凭据 |

数据流：来源发现只产生带去重键的任务；下载成功才写库目录并扫描；字幕按条目匹配、写视频同目录同名 SRT 后再扫描。没有外部消息队列、Redis、Node 服务或转码子进程。

## 4. 关键设计与理由

1. **免登录不是半成品鉴权**：v0.2 明确服务可信局域网，去掉用户管理 UI/路由、密码门槛与 HTTPS 配置。auth 中间件合成 is_admin=true 的本地身份；仍保留可选兼容 token/登录入口，是为第三方向导客户端可能先登录，不代表安全隔离。任何 LAN 可达者都可进管理台、改来源、读媒体，文档必须持续醒目提示不要公网暴露。若未来加公网能力，需要重新设计真实鉴权/CSRF/限流，而不是只藏按钮。
2. **无转码**：删除 src/transcode.rs、HLS 分支与 ffmpeg/ffprobe 子进程。PlaybackInfo 只给 DirectStreamUrl、SupportsTranscoding=false、无 TranscodingUrl；HLS master 404。内置 probe 解析 MP4/MOV/M4A、WAV、FLAC、MP3 常见头部，其余格式仅扩展启发，不承诺 FFprobe 全覆盖。不要为修客户端兼容悄悄恢复外部 FFmpeg。
3. **单二进制与纯中文**：HTML/CSS/JS 用 include_str 编译期嵌入，改 web/ 后必须重新构建；直接改运行中静态文件不会生效。JS 无框架、无构建链，界面文案中文。旧英文 v0.1 UI 已整体替换。
4. **自动化状态持久化**：SQLite 存 auto_sources、auto_jobs、auto_seen、subtitle_jobs、settings。auto_seen 与任务历史分离：删除 completed/failed 记录不会导致旧 RSS/直链重下；这是有意取舍，若用户真想重新下载应换新 URL/来源或明确设计重置入口。启动把中断的 downloading/working 复位 queued。
5. **凭据与错误脱敏**：密钥只写不回显；来源快照去掉 bot_token/access_token，ConfiguredSecrets 列隐藏键名不是泄漏；jobs 不返回 headers/真实签名地址；错误里隐藏 Telegram token 与 115 URL。修改字幕站 base 会先清除旧站关联凭据，同请求可输入新值。凭据静态明文在 SQLite，不是保险库；文档明确 LAN 信任与数据目录保护。
6. **官方接口与边界**：Telegram 仅 Bot API（新帖、管理员权限、云下载约 20MB 可改 Local Bot API）；115 仅官方开放平台 Bearer 文件列表/换地址，不碰分享解析、Cookie、逆向；Assrt/OpenSubtitles 只取文本 SRT 合法接口，不绕过配额。115 token 不自动刷新，官方开放政策可能变化，真实可用性未测，不得把 mock 说成上线保证。
7. **下载与字幕原子性**：先写 .lumen-任务.part，校验 flush/sync 后唯一目标 rename；失败清理。字幕先 .part 后 rename 不覆盖已有；完成文件丢失后允许重排。OpenSubtitles 下载 CDN 用不带 API Key/Bearer 的独立客户端；Assrt 仅同源 URL 带 token 并节流。
8. **发布 profile 体积优先**：opt-level z、fat LTO、单 codegen、abort、strip。少量未使用警告尚存，不阻止交付；没有把未验证的 fmt/clippy 或三平台构建说成已通过。

## 5. 已修复的真实坑（回归时优先保留测试）

- **规范化中间件顺序**：必须 Router::new().fallback_service(app).layer(normalize_path)，让大小写与 /emby 前缀在选路由前处理；直接 layer 在 app 上会先 404。
- **SQLite 自死锁（v0.2 严重回归，已修）**：download::process_next 曾持有非可重入 conn 的 std MutexGuard 时调用 get_job→list_jobs 再锁同一连接，整个服务请求与 worker 冻结。修复为持锁时只领取 id，释放 guard 后再查询任务。subtitles::process_next 同样用 claimed 局部变量后释放。新增 DB 操作前检查锁作用域，避免重入。
- **空字符串参数**：params::json_str 对空串返回 None，导致设置里显式清空 os_username 或 base 被忽略；update_settings 用 raw_string 读取原始 Value::String，仅密钥留空表示保留，用户名空删除、base 空恢复默认，修改 base 清旧凭据。
- **旧查询字段错位**：user_data_map SELECT 列顺序与 row mapper 必须对应；ORDER BY 表达式含额外用户占位符时要按出现次数绑定参数。不要凭感觉改 SQL 占位符数量。
- **进度精确覆盖**：同时写 Played 与 PositionTicks 时 set_played 的副作用可能改位置，随后用 set_playback_position_exact 精确落库；接近结尾的自动已播与显式 UserData 语义不同，有测试保护。
- **扫描/删除竞态**：删除媒体库与扫描须正确加 scan_lock；DB 替换检查库仍存在，迁移自愈孤儿 user_data/items；删库只清索引不删磁盘媒体。v0.1 已修复并有测试，v0.2 核心库 CRUD 继续覆盖。
- **本地用户 HasPassword**：本地随机密码哈希只是内部产物，不应让 /Users/Public 显示 HasPassword=true；DTO 已显式 false，避免兼容登录客户端误判。
- **前端确认弹窗失效**：confirmDialog 曾先保存 resolver 再 openModal，后者立即把它置 null，确认按钮关闭但 Promise 永不完成，删除/清空动作没发请求。修复为先 openModal 再保存 resolver，并在真实浏览器确认删除库生效。同类 modal 代码改动需端到端验证副作用，而不只看弹窗关闭。
- **Telegram 单条坏附件阻塞频道**：曾任一 getFile 失败就返回 Err 不保存 cursor，下轮重复坏消息永远卡住。现逐条 warning、继续、保存 next_offset；token 脱敏。代价是被跳过消息不会自动重新拉取，需新消息或后续显式补偿设计。
- **115 临时地址过期与泄漏**：poll 时得到的签名 URL 会过期，不能长期作为任务 URL；现内部保存 pick_code（绝不作为 HTTP 头发送），下载时用来源重新换 URL。快照/错误清除真实签名 URL 与 token；逐文件换地址失败仍推进分页。
- **下载无流超时**：reqwest 默认无总超时，流卡住曾占死单 worker；现 idle 与总 deadline 包裹 send/next，超时清理 part。另有 Content-Length 不完整检测、HTML/JSON 拒绝、大小上限、503 后重试和 tombstone 去重测试。
- **RSS 伪装成功**：无效 XML/HTML 页曾返回空列表并清空 LastError；parse_feed 现在校验合法 XML 与 rss/feed/RDF 根元素，错误进入来源 LastError。
- **Assrt 错配/繁简/限流**：剧集不能只按剧名拿第一候选，现查询含 SxxEyy 并严格匹配候选标记；语言读嵌套 lang.langlist 纳入提示，避免繁体写错；请求节流、30900/429 退避回 queued，其他业务错误区分；RAR/7z 不支持明确失败。仍是启发匹配，真实候选质量未测。
- **重排已完成字幕**：queue_item 若 completed 但输出文件已丢失，应允许回到 queued；文件仍在则跳过，避免重复扣额度。
- **前端其他审计项**：运行时 4 秒曾显示 0 分钟已改秒/分/小时；编辑 RSS 清空自定义标题需发送 null 才删除；窄屏 admin grid 最小列宽溢出已改单列；动态侧栏点击当前 hash 不触发 hashchange，改委托关闭抽屉。真实浏览器只覆盖部分路径，后续改 UI 仍需冒烟。
- **环境/工具经验**：无头浏览器同页首屏后 fetch 长期 pending 经 reset session 后恢复，curl/服务正常，不应当成产品死锁；Node 合成 click 触发自动播放 NotAllowedError 是用户手势策略，页面已有中文提示。不要把这些误修成关闭安全策略。

## 6. 验证现状与未验证清单

已实际观察：cargo 单元 28/28；核心 E2E debug 16/16；核心 E2E release fresh 16/16；自动化 mock E2E debug 8/8；真实内置浏览器中文页面、管理台、详情/播放器字幕轨、确认删除落库；Windows x64 GNU release 体积与空载内存；fixture 生成脚本可运行。本地有完整日志/测试脚本可重跑，但不要把开发目录中的 target、.devtools、临时数据库提交。

未观察/未保证：GitHub Actions 尚未运行；Linux/macOS 未本地实编；release 自动化未单独重跑；真实官方 Emby 客户端及其他第三方客户端未联调；115 官方当前申请可用性、token 刷新、真实目录/限流未联调；Telegram 真实频道与自建 Local Bot API 大文件未联调；OpenSubtitles/Assrt 真实账号、额度、返回格式与匹配质量未联调；活跃下载/并发/大库内存峰值未测；浏览器只做有限冒烟，没有完整表单矩阵与移动视觉回归。仓库目前无正式工作流 Release，README 已如实说明。

## 7. 后续优先级建议

1. 先让 GitHub Actions 真正跑起来：检查三平台编译与两个集成分片，修真实失败，再把已验证徽章/Release 写回文档。只有实际成功后才能称 CI 通过。
2. 真实客户端矩阵：用用户常用 Emby 客户端抓请求，优先补影响播放/浏览的高频缺口；保持无转码边界，必要时用客户端原生能力或用户预先准备兼容编码文件。
3. 真实上游验收：先测 Telegram 小频道，再测 115 官方 token（若服务仍开放），最后字幕账号。保留错误脱敏与限流，不因联调方便改用非官方抓取。115 若需刷新 token，应设计官方 OAuth 回调/安全存储，不把 refresh token 暴露给前端。
4. 自动化健壮性：可选定时重试策略、取消运行中任务、已跳过 Telegram 消息的人工补偿、下载内容嗅探/更多格式、队列并发与公平性；任何改动保持单 worker 数据库锁安全与原子文件语义。
5. 字幕质量：更细候选评分、简繁偏好、真实 API 返回适配、可选内嵌文本字幕提取（会引入新解析成本，需权衡体积/内存），仍不做自动翻译或帧率猜测当默认。
6. 安全与运维：若扩展出公网/多用户需求，必须先做真实登录、会话与 CSRF/SSRF 防护和 HTTPS 终止指引；当前不要用“已经免登录”掩盖 LAN 管理面风险。可补结构化健康检查、优雅关闭、Windows 服务/Linux systemd 示例、备份恢复文档。
7. 工程卫生：清理未使用 import/dead_code 警告与 Cargo 依赖特性残留，评估 CI fmt/clippy；保持单元/协议/自动化回归全绿，release 重测后同步更新 MEASUREMENTS 与 README 数字。

## 8. 接手注意事项

- 以源码与真实测试为事实来源；旧 docs/research 及 v0.1 摘要是历史，不应恢复转码、FFmpeg 子进程、登录管理或旧英文 UI。
- 文档中的实测值、已验证范围、未验证项要分开写；外部账号或 Actions 未跑就不要写“已通过/已认证/正式发布”。
- 不要把真实 token、密码、带签名 URL、SQLite 生产数据或临时构建目录推送到 GitHub。测试 mock 的假 token 仅用于测试，真实用户凭据不应出现在 issue/文档。
- 修改核心契约后同步更新 tests、README、AUTOMATION/COMPATIBILITY/TESTING/HANDOFF；HANDOFF 记录为什么这样选和踩过什么坑，比只列文件名更有价值。
