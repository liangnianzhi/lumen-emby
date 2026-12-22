# Lumen 测试指南（v0.2.0）

本文区分“本地实际观察到的结果”和“仅配置、尚未运行的工作流”。测试目标是证明 v0.2 的纯中文免登录浏览、直连协议、原生探测、自动化状态机与错误隔离；不是宣称完整 Emby 兼容认证或真实上游账号联调。

## 1. 本次实际结果

环境：Windows x64；Rust stable GNU 工具链，目标 x86_64-pc-windows-gnu；调试构建用于协议/自动化/浏览器，release 用于核心协议复测与占用测量。Node 仅作为测试运行器，Lumen 本身不依赖 Node。

| 测试层 | 命令/对象 | 结果 |
| --- | --- | --- |
| Rust 单元测试 | cargo test --locked --lib --target x86_64-pc-windows-gnu | **28 passed, 0 failed** |
| Emby 协议/中文网页/直连端到端 | node tests/e2e.mjs，debug 服务 | **16 passed, 0 failed** |
| Release 核心协议复测 | 同一 tests/e2e.mjs，release 服务与全新空数据目录 | **16 passed, 0 failed** |
| 自动化端到端 | node tests/automation.mjs，debug 服务，本地 mock 上游 | **8 passed, 0 failed** |
| 真实浏览器冒烟 | 内置 Chromium 风格无头浏览器访问 debug 服务 | 中文首页/管理台/详情/播放器/字幕轨/确认删除均观察到；见第 5 节 |

未实际观察到：GitHub Actions 运行、Linux/macOS 本地实机执行、release 二进制上的自动化 8 项单独复测、真实官方/第三方 Emby 客户端、真实 Telegram/115/OpenSubtitles/Assrt 账号。不要把 mock 成功写成上游实机认证。

## 2. Rust 单元测试

~~~bash
cargo test --locked --lib
~~~

本地 GNU 目标可显式加 <code>--target x86_64-pc-windows-gnu</code>。覆盖纯 Rust 探测（MP3 帧头估计、FLAC STREAMINFO 等）、NFO/数据库与媒体辅助逻辑、路径与文件名清洗、RSS/Atom 解析和错误根元素、错误脱敏、字幕语言/时间轴/编码/ZIP 提取、Assrt 限流与剧集防错配等。28 项全部通过；release 产物与 debug 共享同一源代码，但单元测试本次只在 debug test profile 执行。

## 3. 生成真实合成素材

~~~bash
python3 scripts/make_fixtures.py --out fixtures/generated/media --ffmpeg ffmpeg
~~~

- Python 只用标准库；FFmpeg 只在开发测试时生成真实可解码的 H.264/AAC MP4、MP3、JPEG 图、NFO、SRT。Lumen 运行时不调用它。
- 脚本默认输出 fixtures/generated/media，也可指定其他目录；已有输出目录必须加 --force 才会替换。生成后包含 Movies、TV、Music 三棵目录树。
- 内容：Lumen Test Movie（带完整 NFO、英文/中文强制外挂字幕、海报/背景）、2001 A Space Odyssey 的短片（无 NFO，用于探测）、Orbital Shift 两集与剧集 NFO、Test Artist/Signals 两张 MP3 与封面。它们是合成测试素材，不随仓库提交。
- 若仅运行自动化测试，素材路径至少须能读到上述 MP4 与 MP3 测试文件；通常直接生成完整 fixtures。

## 4. 启动测试服务并运行端到端

测试断言精确的库数、条目数与状态，**必须使用空的新数据目录**，不要指向你的真实媒体数据。core 测试会创建/清理自己的库、用户状态与临时文件；automation 测试会创建/清理来源、任务、字幕、临时媒体库与设置。建议两个套件各自用全新数据目录与重启后的服务，和 CI 分片一致。

Linux/macOS 示例：

~~~bash
cargo build --locked
export LUMEN_BIND=127.0.0.1:18096
export LUMEN_DATA_DIR=/tmp/lumen-v02-test-protocol
export LUMEN_LOCAL_USER=客厅
export LUMEN_AUTOMATION_POLL_SECS=5
export LUMEN_RATE_LIMIT_BACKOFF_SECS=1
export LUMEN_ASSRT_MIN_INTERVAL_MS=50
export LUMEN_DOWNLOAD_IDLE_SECS=3
export LUMEN_DOWNLOAD_TIMEOUT_SECS=30
export RUST_LOG=info
./target/debug/lumen > /tmp/lumen-test.log 2>&1 &
~~~

Windows PowerShell 用 <code>$env:LUMEN_BIND = '127.0.0.1:18096'</code> 等逐项设置，然后运行 <code>.\target\debug\lumen.exe</code>。确认 <code>curl http://127.0.0.1:18096/health</code> 正常后：

~~~bash
export LUMEN_TEST_BASE=http://127.0.0.1:18096
export LUMEN_TEST_MEDIA=/absolute/path/to/fixtures/generated/media
node tests/e2e.mjs
node tests/automation.mjs
~~~

本地实测使用仓库的 .devtools/e2e/media 作为素材路径、.devtools/e2e/ 下独立数据目录和 bundled Node；上面的通用路径只是复现模板。默认 LUMEN_TEST_BASE 是 http://127.0.0.1:18096，默认 LUMEN_TEST_MEDIA 是相对当前目录的 fixtures/generated/media。Node 18+ 自带 fetch/FormData/Blob 即可；本地 Node 为 v24.22.3，CI 配置 Node 22，测试脚本只导入 Node 内置模块（http、fs、path、os、crypto/assert 等），无需 npm install。

自动化测试需要较快的测试参数（轮询 5 秒、限流退避 1 秒、Assrt 间隔 50 ms、下载空闲 3 秒/总 30 秒）。若用默认退避 65 秒或轮询 60 秒，测试等待时间会很长甚至超时，这不是产品失败。服务日志写入文件；测试失败先看日志与任务 Error。测试结束应正常停止服务并清理临时数据目录。

### 4.1 核心套件 16 项

1. LAN-open 公共系统接口与本地身份，无需登录。
2. 兼容登录签发真实可选 token，同时不把局域网访问变成登录门槛。
3. Overview 显示 v0.2 原生探测、仅直接播放、LAN 开放管理。
4. 内嵌网页仅中文且没有账号登录壳。
5. Views、递归库存与 NFO 元数据使用 Emby 风格封装。
6. 纯 Rust 探测报告真实容器信息，不依赖 FFmpeg/FFprobe。
7. 过滤、搜索、排序、分页由查询引擎执行。
8. 系列别名返回季、有序剧集与下一集。
9. 图片返回真实 JPEG 字节、ETag/304、剧集与音频封面回退。
10. 直连播放支持仅查询参数访问、Range/HEAD/ETag、下载与音频 Range。
11. 外挂字幕转 VTT、遵守偏移并报告转换后长度。
12. PlaybackInfo 仅直接播放；转码字段与 HLS 接口已移除。
13. 收藏、已播标记、评分对本地家庭用户持久化。
14. 播放签到持久化进度、实时会话、Resume 与自动已播。
15. 看完一集后 NextUp 前进；显式 UserData 写入可往返。
16. 媒体库 CRUD 校验路径、扫描复制文件、删除只清索引不删源文件。

### 4.2 自动化套件 8 项

测试进程启动本机随机端口 HTTP mock；真实 Lumen worker 按配置轮询并下载，断言状态、文件内容、安全脱敏与清理，而不是调用假后端。

1. 设置密钥只写不回显；空值规则与基础地址变化撤销旧凭据。
2. RSS/Atom 验证 XML、忽略 magnet、重复轮询去重、拒绝伪装 HTML。
3. Telegram 轮询隔离过大附件、推进游标并隐藏 bot token。
4. 115 适配器越过失败文件、内部保存签名/两阶段重新解析、错误与快照脱敏。
5. 下载原子且互相隔离：坏内容、空闲卡住、可重试 HTTP 失败与后续重试行为。
6. Assrt 排队、限流退避、尊重繁体提示、输出干净 SRT；含 ZIP 内繁简 SRT 与剧集匹配保护。
7. OpenSubtitles 登录、按条目搜索、下载 SRT；CDN 请求不带凭据；重复扫描幂等。
8. 新下载条目自动排队字幕并保存，无需手动扫描。

## 5. 真实浏览器冒烟记录

使用会话内置浏览器工具打开 debug 服务，实际观察到：

- 文档标题为中文、lang=zh-CN、无 login-form；首页中文 hero、媒体库导航与问候正常。
- 点击管理导航后完整渲染中文控制台：统计、媒体库、来源空态、任务与字幕设置等区块可见。
- 通过 API 创建临时媒体库“界面测试库”，在页面点击删除，弹出中文确认框；确认后提示“媒体库已删除，原文件未受影响”，再查 overview 的 Libraries 为空。这验证了此前审计发现的确认弹窗回调问题确已修复，也验证了浏览器操作真正写回后端。
- 更早的 v0.2 浏览器冒烟中，打开电影详情并进入播放器，视频 readyState=4、可解码、外挂字幕轨（英文普通、中文强制）存在；用脚本合成 click 调 play() 可能得到 NotAllowedError，这是浏览器自动播放用户手势策略，页面已提示用户点击画面播放，不是服务端拒绝。视频直连 Range 请求返回 206 与正确长度。
- 未对每一个管理表单在浏览器里逐项提交，也未做多浏览器/移动设备视觉回归；自动化 API 套件覆盖后端状态机，界面代码经过语法检查与真实冒烟。没有保存可提交的截图资产。
- 调试中浏览器会话曾出现首屏后异步 fetch 长时间 pending，重置浏览器会话后消失；归类为无头工具会话问题，不是 Lumen 返回挂起。复现若遇此现象可先刷新或重启浏览器会话，再用 curl 对照服务端。

## 6. GitHub Actions 状态

.github/workflows/ci.yml 已为 unit 三平台和 Ubuntu 的 protocol/automation 两分片配置自动运行；.github/workflows/release.yml 已配置三平台 release 构建、命名产物、校验和与标签发布。它们**尚未在 GitHub 上实际执行**，本地也没有 runner 模拟。首次推送后以 Actions 真实日志为准；若 Linux/macOS 出现平台特定编译问题，需要后续修复并更新状态。CI 的 FFmpeg 仅用于生成 fixtures，与运行时去 FFmpeg 不矛盾。

## 7. 排错速查

| 现象 | 原因与处理 |
| --- | --- |
| 服务启动即退出/地址被占用 | 18096 已有实例；换端口并同步 LUMEN_TEST_BASE，或先停止旧实例 |
| 核心测试条目数/NextUp 失败 | 数据目录不干净或设置了种子媒体库环境；换全新空目录并去掉种子变量重启。曾在含 10 条种子媒体的 release 实例上看到两项数量断言失败，换 fresh 后 16/16，不是产品 bug |
| Windows 构建报无法覆盖 lumen.exe | 旧服务占用可执行文件；停止进程后再构建。测试服务最好从副本或固定构建产物启动 |
| 自动化超时/退避测试过慢 | 没设置测试用快速 poll/backoff/interval/timeout 环境；见第 4 节 |
| 自动化提示素材不存在 | LUMEN_TEST_MEDIA 必须指向含生成 MP4/MP3 的绝对或正确相对目录；先生成 fixtures |
| 生成 fixtures 报 ffmpeg not found 或输出已存在 | 开发机安装带 libx264/aac/libmp3lame 的 ffmpeg 并传 --ffmpeg；已有目录加 --force 或换 --out。运行 Lumen 本身不需要 ffmpeg |
| HLS/master 请求返回 404 | v0.2 预期行为，不转码；PlaybackInfo 只用 DirectStreamUrl |
| 浏览器提示点击画面播放 | 自动播放策略要求用户手势，点击播放器控件即可；不是流地址失效 |
| 字幕任务找不到/格式失败 | 见自动化指南；真实字幕站可能有配额、语言、RAR/ASS 等限制，测试 mock 通过不等于真实账号必成功 |
| 测试失败但进程退出码异常 | 检查服务日志、是否仍有旧进程占用端口、临时库是否清理；测试 finally 会尽力清理其创建项 |

测量如何复现、数字为何只代表空载，见 [MEASUREMENTS.md](MEASUREMENTS.md)。
