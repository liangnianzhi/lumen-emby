# Lumen v0.3 测试指南

本页只记录本次交付实际执行过的测试与复现方法。没有实跑的内容会明确标注为未验证，尤其是 GitHub Actions、真实第三方服务账号和真实 Emby 商业客户端。

## 1. 最终验证结果

环境：Windows x64，Rust stable GNU 目标，最终 v0.3.0 源码编译的 debug 二进制（已内嵌最新中文前端与管理模块）。运行在 <code>http://127.0.0.1:18096</code>、数据目录为专用测试目录；没有 FFmpeg/FFprobe 运行时进程。

| 套件 | 结果 |
| --- | --- |
| <code>cargo test --locked --lib --target x86_64-pc-windows-gnu</code> | **39 passed, 0 failed**，约 7.85 秒 |
| <code>tests/e2e.mjs</code> 核心 Emby 协议 | **16 passed, 0 failed** |
| <code>tests/automation.mjs</code> 本地 mock 自动化 | **8 passed, 0 failed** |
| <code>tests/v03.mjs</code> 链接/TMDB/字幕，含可选内嵌样本 | **9 passed, 0 failed**（没有可选嵌入素材时为 8 项，对应 CI links 分片） |
| 合计 | **72 项通过 / 0 失败** |

最终 release 构建 29.42 秒、0 warning，产物 4,609,024 字节；独立启动验证健康检查、v0.3.0 管理概览、10 项启动扫描和空载占用。**72 项协议/自动化测试是在最终 debug 二进制执行；没有声称 release 重跑了全部套件。** GitHub Actions 仍只是配置，未观察到远程成功；跨平台编译仅在本地 Windows 验证，Linux/macOS 是待 CI 证明的构建目标。

真实 headless 浏览器冒烟也执行过（详见第 5 节），使用内嵌前端和真实后端，不是 JavaScript 单元模拟。

## 2. 运行要求

- 构建：Rust/Cargo 与链接器，见 [BUILD.md](BUILD.md)。
- 测试运行器：Node.js 20+（本次 Node v24.22.3），仅用内置 fetch/http/assert/fs 等，无需 npm install。浏览器测试不是 Node 套件的一部分；CI 安装 Node 22。
- 测试素材：默认读 <code>fixtures/generated/media</code>（可用环境变量改）。仓库不提交生成媒体；本地开发时生成到被忽略的目录。
- **每个套件建议用全新空数据目录与独立服务进程**。核心协议套件断言精确库/条目数、Resume/NextUp 关系；自动化套件会创建并清理临时库、来源、任务与字幕；v03 会建若干临时库。使用生产库或混合并发测试可能造成误清理/断言失败。即使是自动化也能通过时，隔离运行更可重复。
- 自动化与 v03 使用本地 Node mock 上游，不需要真实凭据、不外网访问第三方服务。未用真实 115/Telegram/OpenSubtitles/Assrt/TMDB 账号验收，因此 mock 通过不保证服务条款、额度或当前真实响应永远不变。

### 测试素材生成（仅开发）

<code>python3 scripts/make_fixtures.py --out fixtures/generated/media --ffmpeg ffmpeg</code> 用 Python 标准库和开发机 FFmpeg 生成合成 H.264/AAC MP4、HLS 已不再需要、MP3、JPEG、NFO、SRT 等固定素材。脚本拒绝覆盖已存在目录，确实要重建时加 <code>--force</code>。本次最终版本已实际运行脚本生成成功；本地运行 <code>--out .devtools/generated-check</code>。FFmpeg 只属于素材生成，不在 Lumen 本体、release 运行路径或任何测试断言的服务进程里。

可选内嵌字幕样本：准备带有中文文本字幕轨的 MKV 与 MP4/WebM，并设置 <code>LUMEN_TEST_EMBEDDED_DIR</code> 指向包含它们的目录。本次用 <code>.devtools/embedded-check</code> 下 <code>with-embedded.mkv</code>、<code>with-embedded.mp4</code>、<code>with-embedded.webm</code>；日志实际识别 MKV <code>codec=subrip lang=chi title=简体中文</code>、MP4 <code>codec=mov_text lang=chi title=null</code>。这些是本地临时素材，不推仓库；CI links 分片未设置该变量，所以预期 8 项。

## 3. 启动一个测试实例

PowerShell（本次 Windows 直接跑 debug；不同数据目录可另起实例/端口）：

~~~powershell
$env:LUMEN_BIND = '127.0.0.1:18096'
$env:LUMEN_DATA_DIR = 'C:/Users/you/lumen-test/fresh-v030'
$env:LUMEN_LOCAL_USER = '客厅'
$env:LUMEN_AUTOMATION_POLL_SECS = '5'
$env:LUMEN_RATE_LIMIT_BACKOFF_SECS = '1'
$env:LUMEN_ASSRT_MIN_INTERVAL_MS = '50'
$env:LUMEN_DOWNLOAD_IDLE_SECS = '3'
$env:LUMEN_DOWNLOAD_TIMEOUT_SECS = '30'
$env:RUST_LOG = 'info'
.\target\x86_64-pc-windows-gnu\debug\lumen.exe
~~~

默认值更保守（60 秒轮询、3.1 秒 Assrt 间隔、空闲 30 秒、总 6 小时）；上表缩短等待只为自动化测试提速，均是受支持的环境变量。不需要也不能再设置 FFmpeg/FFprobe 路径。Windows 正在运行的 exe 会被锁定，修改代码后先 Ctrl+C 停止再构建重启，不能误以为旧进程已有新功能；用 <code>/health</code>、管理概览版本和启动 banner 核对。

Linux 示例把环境改成 export，运行 <code>./target/debug/lumen</code> 即可；跨平台实跑未在本次确认。

## 4. 执行各套件

以下 Node 路径按本机安装修改，工作目录为仓库根：

~~~bash
LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_MEDIA=/absolute/path/to/media node tests/e2e.mjs
LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_MEDIA=/absolute/path/to/media node tests/automation.mjs
LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_MEDIA=/absolute/path/to/media node tests/v03.mjs
~~~

本地 Windows 使用 bundled Node 可执行完整路径；媒体参数本次为 <code>C:/Users/123/Desktop/Github/.devtools/e2e/media</code>。可选内嵌样本再加 <code>LUMEN_TEST_EMBEDDED_DIR=C:/.../.devtools/embedded-check</code>。各脚本在自己的 finally 清理创建的库/来源/任务/临时文件；测试异常中断仍可能留记录，应换新数据目录而不是手工在生产库清理。

### 4.1 <code>tests/e2e.mjs</code> — 16 项核心协议

1. LAN-open 公共系统端点与本地身份免登录。
2. 兼容登录接口接受凭据并签发真实 Emby 令牌，但不强制 LAN 访问鉴权。
3. 管理概览暴露 v0.3.0、原生探测、direct-only、LAN-open。
4. 内嵌网页只含中文且无登录表单。
5. Views、递归库存与 NFO 元数据使用 Emby 风格信封。
6. 纯 Rust 探针返回容器真实参数（不调用 FFmpeg/FFprobe）。
7. 过滤、搜索、排序、分页。
8. 剧集别名返回季、排序后的集与 NextUp。
9. 图像返回真实 JPEG、ETag/304 与剧集/音频封面回退。
10. 直连查询参数播放、Range 206、HEAD、304、Download、音频 Range。
11. 外挂字幕转换 WebVTT、StartPositionTicks 偏移与转换长度。
12. PlaybackInfo direct-only，无 TranscodingUrl/HLS（旧转码与 master.m3u8 已移除）。
13. 收藏、已播标记、评分对本地用户持久化。
14. 播放中签到 Progress/Pause/Stopped 持久化，Resume 与临近结尾自动已播。
15. 已播一集后 NextUp 推进；显式 UserData 标志/位置往返。
16. 库 CRUD 校验路径，扫描复制文件，删除只清索引不删源文件。

套件不启动外部媒体工具；合成 MP4 的时长/NFO 元数据以测试期待为准。该套件只依赖公开 LAN 开发接口，不覆盖转码、登录后台或旧版本用户管理界面（这些已移除）。

### 4.2 <code>tests/automation.mjs</code> — 8 项自动化

测试内起随机端口的 Node HTTP mock，真实后端 worker 与 API 参与，覆盖：

1. 设置 write-only：空密钥保持、显式空用户名/base 清除、更换 base 撤销旧凭据。
2. RSS/Atom：合法根元素、enclosure、磁力忽略、MIME 推扩展、重复轮询幂等、HTML 伪装 feed 拒绝。
3. Telegram：getUpdates/getFile/file 下载，坏附件逐条隔离并推进 cursor；错误描述回显 token 时脱敏。
4. 115：官方自有文件列表/downurl 两阶段；单个文件失败跳过并推进页游标；签名 URL 只在内部，下载前重新解析，快照/错误脱敏。
5. 下载：原子临时文件/改名、HTML/JSON 拒绝、空闲超时清理、503 可重试、完成记录删除后的持久去重（避免重新下载）。
6. Assrt：搜索/详情、限流退避并自动重新排队、嵌套 langlist 繁体→zh-Hant、ZIP 内 SRT 提取与中文保存。
7. OpenSubtitles：API Key/登录 JWT/搜索/下载，字幕 CDN 不带 API Key 或 Bearer；幂等与 SRT 保存。
8. auto_subtitles：新下载条目自动排队两种 provider，无需手动全库扫描。

真实上游未参与；这验证的是适配器协议实现与本地容错，不证明第三方现在允许或响应你所在地区。

### 4.3 <code>tests/v03.mjs</code> — 8/9 项链接优先、TMDB 与字幕边界

1. TMDB 官方目录作为不绑定库的缓存轮询、分页、不暴露 API Key（本地 mock 上游）。
2. RSS 登记零媒体落盘的 Movie/Audio 虚拟链接；缓存 TMDB enrich；跨轮询去重墓碑；内部签名 URL 不外露。
3. 链接 HTTP 播放按 Range 在内存代理、不新增本地媒体；图片路由 302 到远端图床且不落盘。
4. STRM 只是极小文本；复用缓存的 TMDB 元数据/海报 URL，字节和 Range 来自上游；重扫时保留链接身份。
5. Telegram 与 115 只留不透明引用，播放/下载时懒解析；凭据脱敏。
6. 直链即时入库；单个远程字幕失败隔离为 not_found，不拖垮其他任务。
7. OpenSubtitles 只为新虚拟条目写 SRT 文本到数据目录 subtitles，不存视频；链接条目原址更新；STRM 重扫重新挂载已完成字幕。
8. 新链接入库自动匹配字幕/登记，既不手动 scan 也不下载媒体。
9. 可选原生内嵌字幕：有中文内嵌轨的 MKV/MP4 通告对应轨道，且跳过外部字幕查询。

有人会问“那电影还是不是下载了？”链接模式测试直接检查数据目录/目标目录无新增媒体文件，代理请求只消费 Range 并转回字节；HTTP 上游/115/Telegram mock 的请求日志也被断言。此处不涉及绕过第三方付费或风控。

## 5. 真实浏览器冒烟（手动，不等于自动化 UI 测试）

使用 DSH 内置 headless 浏览器打开最终运行实例，执行实际 DOM 点击、表单提交和真实后端查询；浏览器控制台读取为空错误列表。

- 首页：title Lumen 媒体中心、lang zh-CN、中文 h1/文案、无登录表单；两个脚本（admin-v03.js、app.js defer）加载，<code>window.LumenAdminV03</code> attach/extraAdmin/tmdbFields/summary/syncTmdbCharts/polish 就绪。
- 管理台：渲染中文统计、媒体库、来源、任务、字幕设置、链接索引、TMDB 归因（英文官方声明 + 中文解释）、TMDB 目录卡/设置。
- 通过 UI 新增纯链接库：选 mixed 后路径框隐藏且非 required，无需路径创建成功；后端返回 CollectionType=mixed；混合库行不出现扫描按钮，改为“纯链接库无需扫描本地目录”。未触发本地磁盘扫描。
- 通过 UI 新增一条 enabled 的 TMDB 电视来源：选剧集后榜单 options 实时改为 trending_day/trending_week/popular/top_rated/on_the_air/airing_today；不绑定库允许创建；未配置 Key 时后台轮询把中文缺 Key 错误显示在 LastError，不传假 Key 出网。
- 通过 UI 填写只写 TMDB Key 并保存：快照 TmdbApiKeyConfigured=true，Key 不出现在管理快照/DOM，输入框清空并提示已保存留空保持；清除 TMDB 弹确认后真实删除并恢复默认语言 zh-CN。
- 通过 UI 添加直链来源默认 link：登记虚拟条目 demo-reel；管理概览 Jobs=[]、Links Items/Targets=1；链接索引显示“http/索引正常”，点击详情能打开虚拟影片详情。仅此 UI 冒烟链接指向无真实媒体的示例路径，不用于证明播放；播放代理由 v03 Node 套件验证。数据目录新增的只是 SQLite 元数据/日志，无演示视频文件。
- 确认对话框真实动作：删除 TMDB 来源、移除虚拟链接条目、删除直链来源、删除纯链接库均成功；toast 与后端状态一致，链接移除后 Links=0 而来源仍在，删除来源/库后正确清理各自索引；临时 UI 测试数据最终为空。
- 早前 v0.2/v0.3 播放器冒烟中 H.264/AAC MP4 在浏览器能原生解码、外挂字幕轨道渲染、JS 合成的 play() 被浏览器自动播放策略拒绝时显示中文提示；实际播放仍需用户手势，未做跨浏览器或高码率压力测试。未保存发布级截图，不虚称做了视觉回归。

## 6. 常见问题与排错

| 现象 | 排查 |
| --- | --- |
| 测试退出码非 0 且断言版本/条目数不符 | 看测试 against 的地址与数据目录是否是你以为的实例；是否旧进程未重启；是否指向了有历史数据/生产数据的库。换全新 LUMEN_DATA_DIR。 |
| <code>fetch failed</code> / ECONNREFUSED | 服务未启动、端口被其他进程占用或 LUMEN_BIND 仅绑不同地址。查看终端 banner 与日志。 |
| 自动化下载相关等待很久或某些“失败”超时 | 是否设置测试用短超时（poll5、backoff1、Assrt50ms、idle3、total30）；机器高负载时给套件留足时间，不要并发运行多个写同一数据目录的套件。 |
| Windows 构建/替换失败 | 旧 lumen.exe 仍运行造成占用；只停自己的测试实例再构建。debug 与 release 是两个不同大文件。 |
| 重启后 UI 仍是旧版或没有新模块 | 可执行文件是编译时嵌入资源，改 web/*.js 后必须重建并重启进程；确认 /web/admin-v03.js 返回 200 且后端 Overview.Version=0.3.0。 |
| 字幕任务未找到/失败 | 先确认填了对应 API Key/Token（OpenSubtitles API Key 或可选登录；Assrt Token）；看任务 LastError；限流会自动退避重排；需中文条目才自动 scan；远程链接只匹配 SRT，不抽内嵌字幕；真实账号额度未在本次测试中验证。 |
| 链接条目 Ready=false 或播放失败 | 外部签名过期、官方 API 变化、token 失效或上游拒绝；测试中 115 仅在下载/播放前重新解析，保存的是不透明引用。查看脱敏错误，不要把真实 token 贴进公开 issue。 |
| 图片不显示 | 链接/TMDB 远端图由浏览器访问外部图片域名，受你的网络/代理与上游可用性影响；Lumen 不缓存图片。回退文字卡是允许状态，不是本地缺图片。 |
| 端口能打开但其他设备打不开 | 监听地址、Windows 防火墙专用网络规则、同网段隔离；生产不要做公网映射。 |
| 误设旧 LUMEN_FFMPEG/LUMEN_FFPROBE 等 | v0.3 无转码与外部工具，忽略；看当前 README/AUTOMATION，不要拿 v0.1 文档排查。 |

## 7. 未验证清单

- GitHub Actions 的 ubuntu/windows/macos 运行器与 release 打包、校验和、softprops 发布从未实际触发。
- Linux/macOS 本地编译/运行未实测；只确认源码按平台分支与工作流配置存在。
- 真实 115、Telegram、TMDB、OpenSubtitles、Assrt 服务凭据与外网条件未实测；仅协议级 mock。
- 官方 Emby 商业客户端（电视、手机、Kodi 插件等）逐款未验收；已有契约级 HTTP 冒烟，不代表所有客户端高级功能（离线同步、远程控制等）实现。
- 高并发代理/大库/长时间运行资源曲线未测；只有空载 Windows release 数字。
- SubHD/豆瓣没有自动接入；不把“没抓取”当成故障。合规边界详见 README 与 AUTOMATION。
