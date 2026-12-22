# Lumen v0.4.0 验证指南

验证日期：2026-12-22。最终交付源码的本地结果：**54 个库内单元测试 + 16 项核心协议 + 8 项自动化 + 8 项 v0.3 链接/目录回归 + 11 项 v0.4 生命周期/音乐 = 97 项通过**。这里的“项”是各脚本打印的顶层用例计数，不是总断言数或代码覆盖率。最终自动化套件串行运行时曾 7/8，隔离重跑 8/8；release 仅做独立启动/默认值/空载测量，未在 release 上重跑 97 项。GitHub Actions 没有实际运行证据。

## 1. 测试组成

| 套件 | 命令 | 最终本地结果 | 重点 |
| --- | --- | ---: | --- |
| Rust 库单元/协议测试 | <code>cargo test --locked --lib --target x86_64-pc-windows-gnu</code> | **54 passed, 0 failed** | 探测/媒体/Subsonic 模块认证、Range/XML/JSON、生命周期；最终约 7.08 秒 |
| Emby 核心协议 | <code>node tests/e2e.mjs</code> | **16 passed, 0 failed** | 浏览、图片、播放/进度、兼容路由、Dtos 等既有功能 |
| 自动化 | <code>node tests/automation.mjs</code> | **8 passed, 0 failed**（隔离重跑） | RSS/Atom、Telegram、115、下载原子性、OpenSubtitles/Assrt、自动字幕；不需真实账号 |
| 链接/目录回归 | <code>node tests/v03.mjs</code> | **8 passed, 0 failed** | 未设可选嵌入目录时链接优先、STRM/外链图、TMDB mock 元数据、字幕豁免与按需队列 |
| 生命周期 + 音乐网关 | <code>node tests/v04.mjs</code> | **11 passed, 0 failed** | Subsonic 认证/Range/统计、显式下载登记、播放保护/回收、权限撤回、空闲回收 |
| 合计 | 两层测试，库内单测一次 | **97 passed** | 本地隔离环境，非跨平台或真实互联网验收 |

GNU/MSVC 工具链按 [BUILD.md](BUILD.md) 准备。库测试也可在普通 MSVC 环境运行 <code>cargo test --locked --lib</code>；本表数字来自最终 Windows GNU debug。Node 20+ 仅用内置模块，Python 与 FFmpeg 仅开发 fixture 生成/可选探测素材。最终收尾时开发工具链与夹具缓存被清理以节省磁盘；测试脚本和生成器仍保留在仓库，重新运行需按构建指南恢复相应开发工具，它们不是运行 Lumen 的依赖。

## 2. 测试实例与数据目录

四个 Node 脚本是**外部测试客户端**，连接已经启动的 Lumen，不自行管理进程。已用环境：

~~~powershell
# 启动 Lumen 的终端；每次换一个不存在或已清空的数据目录
Remove-Item Env:LUMEN_MOVIES,Env:LUMEN_TVSHOWS,Env:LUMEN_MUSIC,Env:LUMEN_SEED_LIBRARIES -ErrorAction SilentlyContinue
$env:LUMEN_BIND = '127.0.0.1:18096'
$env:LUMEN_DATA_DIR = 'C:/Temp/lumen-e2e-fresh'
$env:LUMEN_LOCAL_USER = '客厅'
$env:LUMEN_AUTOMATION_POLL_SECS = '5'
$env:RATE_LIMIT_BACKOFF_SECS = '1'
$env:ASSRT_MIN_INTERVAL_MS = '50'
$env:DOWNLOAD_IDLE_SECS = '3'
$env:DOWNLOAD_TIMEOUT_SECS = '30'
$env:RUST_LOG = 'info'
& .\target\debug\lumen.exe
~~~

短超时仅用于测试，不是生产推荐；生产默认见 README。Node 客户端环境：

~~~powershell
$env:LUMEN_TEST_BASE = 'http://127.0.0.1:18096'
$env:LUMEN_TEST_MEDIA = 'C:/Temp/lumen-v04-media'
& '<node.exe 完整路径>' tests/v04.mjs
~~~

默认 BASE 是 http://127.0.0.1:18096，媒体默认 <code>fixtures/generated/media</code>。若使用自定义素材，先 <code>python scripts/make_fixtures.py --out C:/Temp/lumen-v04-media --ffmpeg &lt;ffmpeg.exe 路径&gt;</code>，再把同一媒体根传给 LUMEN_TEST_MEDIA。最终素材生成和自动测试实际用了开发机临时目录 C:/Users/123/AppData/Local/Temp/lumen-v04-media，未打包进可控交付物；脚本可重生成。不要将含测试暂停状态的实例当生产服务。

**每个套件使用干净数据目录，或停止实例后删除该数据目录再启动。** 核心库测试断言库/条目精确数量，继承种子库变量会额外写入索引造成 <code>4 !== 2</code> 或 NextUp 额外结果；最终首轮曾因此失败，清除继承变量并使用新建空数据目录后通过。这是测试环境隔离问题，不是剪辑/扫描产品 bug；v04 测试结束 finally 清理自己创建的库/源，但建议仍用专属临时数据，避免把它的策略、假账号或测试状态当默认。是否在另一个端口实例上执行不要并发共用同一数据目录。

## 3. 各层验证范围

### Rust 库：54 项

覆盖原生探测（包括 MP4/MOV/Matroska/WebM 等盒结构、内嵌字幕轨通告）、条目 DTO/协议、Subsonic XML/JSON 序列化与认证工具、生命周期 pure policy/path 语义等。src/subsonic.rs 的 13 项是模块单测；另外有集成脚本真正走 HTTP。单测不是 FFmpeg 真解码、数据库并发或全文件格式穷举。v0.4 版本代码最终 debug 构建 **0 warnings**；release 重新构建也是 0 warnings。

### tests/e2e.mjs：16 项

已存在的 Emby 兼容/管理集成流程：健康/公开库浏览、详情/聚合、媒体直出、图片与缺图、播放及进度状态、后台任务等。v0.4 修改了测试期望版本到 0.4.x，其余实际产品断言继续通过。v0.4 新增的 Subsonic 在独立脚本，不混计为旧套件项目。

### tests/automation.mjs：8 项

只监听本机回环的 HTTP mock 模拟外部来源和字幕网站。无需真实 Telegram Bot、115 账号、OpenSubtitles/Assrt 密钥；测试专用假凭据不是产品默认。

- 设置 write-only/blank 保留/clear；RSS/Atom/HTML 解析；
- Telegram 大文件跳过和 token 脱敏；115 partial+fresh URL 与日志脱敏；
- 显式下载临时 .part→原子完成、拒绝 HTML 伪装媒体、空闲/总超时及 503 重试、tombstone 不重复下载；
- Assrt 限流退避、嵌套 langcht→zh-Hant、zip SRT；OpenSubtitles 登录/API key/Bearer/下载 CDN 不携凭据、重复幂等；
- 显式新下载自动入字幕队列，新链接即登记；测试相关 discovery/idempotency 等，详见脚本的 eight 个顶层用例。

最终串行连跑曾出现两项字幕等待超时（7/8），随后隔离重跑 **8/8、退出 0**。过去版本也偶发相同等待；只能记录发生与复验，不宣称已证实底层根因。不要用重跑结果掩盖真实回归，若持续失败需检查 mock/worker 时序与下载文件状态。

### tests/v03.mjs：8 项（本次不启用可选嵌入素材）

链接与目录：无本地媒体副本默认登记虚拟链接；混合/纯链接库不扫描本地；STRM 指针目标提取与 URL 校验；真实 HTTP Range 代理/上游 token 不泄漏；TMDB 图表抓取/缓存/外部图 URL（其自动化 mock 请求）；已带中文内嵌字幕条目不误排外挂字幕；新链接才自动排已有提供方；内嵌字幕探测可选场景。

最终回归**没有设置** LUMEN_TEST_EMBEDDED_DIR，因此报告 8/8；早先 v0.3 对带真实内嵌字幕的合成 MKV/MP4 已跑出 9/9（探测到 subrip/chi、mov_text/chit 等），但那是 v0.3 历史构建证据，不混进本次 97。要复测可选嵌入场景需提供符合脚本约定的合成目录，并安装/指定 FFmpeg 生成能力；别声称本次最终构建重新验证了 9 项。生产原生解析器仍会通告内嵌字幕，不是从远程链接中提取。

### tests/v04.mjs：11 项（新增核心）

每个场景真实调用 HTTP 管理 API、Emby 会话/Items/播放 Range、Subsonic GET/POST，使用本地小段生成媒体和字幕 mock，验证落盘/内存行为：

1. **默认关闭**：/rest/ping 返回 XML 失败结构（即使 f=json 的二进制失败路径按约定 XML），error 40；未意外暴露未保护音频。
2. **设置校验/凭据保密**：lifecycle 负数/越界/小数拒绝，失败不部分修改；Subsonic 密码 write-only，auto/clear、留空保留、clear 删除旧密码并停用；响应/DOM 不返回已存密码或 API Key。
3. **认证形状**：明文、enc:hex；t=MD5(password+salt)；GET 和 POST、.view；XML 根/命名空间与 JSON envelope；多种错误码/HTTP 200 失败壳。
4. **扫描共享目录**：同一数据源在 Emby 库有电影/音乐，Subsonic 只列音乐目录，不把电影当歌；Artists/Artist/Album/Song IDs 稳定。
5. **音乐浏览/搜索**：getMusicFolders/getArtists/getArtist/getAlbum/getSong/getAlbumList2/legacy/getRandomSongs/search3/search2/getCoverArt 等实际输出，字段与可用空值语义。
6. **二进制传输**：带真实 MP3 字节、stream 原始 content-type audio/mpeg、整文件/单 Range/开放尾 Range/多 Range 206 或完整；HEAD 无体长度；download attachment；封面原图；不存在返回 XML 70。
7. **收藏/统计**：star/unstar 失败原子；与 Emby Favorites 共享；scrobble submission=false 不增计数，true 后歌曲/专辑计数与 lastPlayed，与 Emby PlayCount/LastPlayedDate 共享。
8. **显式下载与自动字幕**：mock URL + download 模式，下载完成自动 OS 字幕；无 .part；账本登记媒体/字幕 active；确认大小与已保存 SRT。题述“显式下载”非默认零落盘路径。
9. **播放保护与回收**：Sessions/Playing → 人工 sweep 在播放时不删；Progress 续保护；Stopped 后 grace 6 秒立即 sweep 仍保护，后台 2 秒 tick 到期回收 owned 视频+SRT；ledger Resources reclaimed / BytesSaved、历史任务保留不再重获；Emby Items 去除对应索引，原始 fixture MP4/SRT 不受影响。
10. **无 Stopped 空闲回退**：不发送 Stopped，Range 读取开始/续访问，idle 2 秒后自动回收；既有非下载库原始电影被访问只计临时 lease/统计，不删除原件、原索引或字节；不入 owned 账本。
11. **撤回保护**：下载+字幕 active，访问/Stopped 后 grace 到期前关闭 reclaim_downloads；租约变 paused、StoppedAt 清空、ReclaimCount 0；再等待人工 sweep 和恢复权限 sweep 仍不删 paused 文件/资源；需重新 Range 播放→Stopped 才重新进入回收并最终删除；仍保留原始/既有文件。这验证撤回不会把已受保护项错误标为回收。

测试主体是单机回环与合成小文件，不验证真实大库并发、磁盘掉电损坏恢复、云存储一致语义；只说覆盖上述断言. 文件所有权记录逻辑仅登记通过已完成下载/保存路径的 canonical 文件，测试确认范围外的原件保留。

## 4. 管理台真实浏览器验收（手工 smoke）

最终 debug 实例嵌入资源后，以真实 builtin headless 浏览器访问管理页并操作，不是只 curl HTML：

- 页面中文标题“采集、字幕与无感播放”，渲染新增生命周期与音乐网关段，无登录门槛变化；检查脚本加载和页面控制台错误。
- Lifecycle 默认 Enabled true、两类 Reclaim false。grace 输入超上限 700000 被 HTML 原生约束阻止未提交，API 仍未变；有效保存 enabled/downloads false/subtitles true/grace 60/idle 120 出现成功提示，及 API 持久一致四卡/回显。随后执行 sweep 按钮提示检查完成回收 0 个条目/释放 0 B，按钮恢复可点。
- 启用音乐网关，设置测试用户名/临时强密码保存后 toast 成功；DOM 密码框清空，placeholder 显示留空保持，身份已配置，原始 API/HTML 不返回密码。实际页面同源 /rest/ping.view 用正确临时假密码返回 status ok，错密码 error 40。直接观察界面清除凭据按钮→确认“清除音乐网关凭据”对话→toast停用，API enabled false/configured false，旧密码 ping 失败。
- 通过界面保存含 img onerror/script 文本的用户名，仅以字面值出现在 input value，表单没有创建注入的 img/script、无执行全局副作用；随后清除凭据。临时假密码/恶意测试文本只用于隔离实例，不是产品默认或交付库数据。

此 smoke 没把真实音视频播放器作为新增验收项，不替代第三方音乐客户端（Feishin/Symfonium/DSub 等）完整兼容性测试。此前版本浏览器播放了生成测试视频并测了自动播放策略相关提示；最终 v0.4 自动化 Range/HEAD 与统计已经验证，但不要把浏览器头less 操作写成“所有真实播放器观看成功”。

## 5. 明确未验证 / 交付诚实边界

- 无真实 115/Telegram/OpenSubtitles/Assrt/TMDB 生产账号验证。TMDB/字幕/下载是 mock 或独立单测；官方115能力研究不是本构建新增实现。
- 官方 115 的授权上传 init 秒传优化、离线、refresh_token、文件复制等仍仅文档调研；当前没有真实账号联调、没有新增上传/自动跨账号秒传/离线入库、没有删除云端所有权文件。不宣称“任意热片跨号秒传到115”已可使用。
- Subsonic本地实现和协议测试不等同于每个客户端都通过；未建立正式兼容认证，未实现转码/点唱机/播客/认证 API Key。播放器是否识别 OpenSubsonic 扩展、标签/封面缓存行为由客户端自定。
- 115 云端真实直链 TTL、有无 Range、CDN、频率限额、账号资质等未实测，不能保证所有上游都支持完美拖动/观看；本地代理支持 Range 不代表上游一定接受任意 Range。
- 未做转码、音视频解码播放链、HLS/DASH、DRM、字幕提取/OCR、远程视频内置字幕实时探测；嵌入轨通告针对本地可读文件，远程链接无法看封装内轨前先实测不猜。显示语言码能力不等于保证播放器渲染每个字幕样式。
- Douban/SubHD/TMDB 非官方/官方边界见 AUTOMATION；不抓盗版源，不绕验证码，不做非官方115转存。
- Linux/macOS 配置和脚本存在但最终 v0.4未构建/运行；Actions 矩阵配置未观察到实际执行；无正式 GitHub Release 资产通过运行核验。Windows GNU 最终release 仅独立健康/概览/默认值/内存采样，旧debug 全部97结果不可伪称release全跑。
- 原始库中缓存目录出现在 .gitignore；最终交付前清理开发 target/.devtools/.dsh-browser/data 等缓存以节省磁盘。是否实际清理及保留 dist 由交付记录说明。浏览器/编译器/生成器从 GitHub 拉取均需网络，本任务未提供离线全依赖包。
