# Lumen v0.5.0 验证指南

验证日期：2026-12-22（Asia/Shanghai）。最终源码的本地结果为 **54 个库内单测 + 16 项核心 Emby E2E + 8 项自动化 + 8 项链接/目录 v0.3 + 11 项生命周期/音乐 v0.4 + 15 项转存 v0.5 = 112 项通过，0 failed**。这里的“项”是库测试汇总及各脚本打印的顶层用例数，不是断言总数或覆盖率。测试集成均针对 GNU debug 构建；最后的 release 只做独立启动、版本、默认值、前端模块、Subsonic 错误响应与空载测量，**没有在 release 上重跑全部 112 项**。

## 1. 最终本地结果

| 套件 | 命令或入口 | 结果 | 实际重点 |
| --- | --- | ---: | --- |
| Rust 库内单测 | `cargo test --locked --lib --target x86_64-pc-windows-gnu` | 54 passed | 数据模型、参数/路径安全、探测/搜索/媒体与 Subsonic 处理器等；含 13 项 Subsonic 模块测试。 |
| 核心 E2E | `node tests/e2e.mjs` | 16 passed | 全新本地扫描、海报/元数据、条目/用户数据、流式 Range/HEAD、会话等；期待版本 `0.5.x`。 |
| 自动化 | `node tests/automation.mjs` | 8 passed | 来源、投递、字幕提供方模拟服务、重试与静态页等；隔离运行的最终结果。 |
| v0.3 链接/目录 | `node tests/v03.mjs` | 8 passed | 链接虚拟条目、默认/显式下载、移除、目录与凭据安全；未设可选内嵌字幕目录。 |
| v0.4 生命周期/音乐 | `node tests/v04.mjs` | 11 passed | Subsonic 认证/目录/原始音频流/收藏/scrobble；本地回收、空闲兜底、保护既有文件、撤回权限暂停租约等。期待 serverVersion `0.5.0`。 |
| v0.5 转存 | `node tests/v05.mjs` | 15 passed | OpenList 与 115 官方上传模拟、keep/ephemeral、两种自动回收、跨存储目标、认证模式清旧秘密。 |
| 合计 | 全部针对同一版 GNU debug 源码 | **112 passed，0 failed** | 只代表本机、这些合成素材和模拟协议。 |

v0.3 可选内嵌字幕场景历史上用合成 MKV/MP4 达到 9 项；本次没有重跑，不混入 112。产品仍通告其中可识别的内嵌字幕轨，不声称从任意远程容器提取字幕。最终 debug 的 Rust 构建及 release 构建本地均无编译 warning；测试通过不等于没有逻辑缺陷，尤其真实供应商边界见后文。

## 2. 本地构建及工具

本轮为 Windows x64 GNU 目标。临时编译器位于系统 Temp 的 `lumen-toolchain/mingw64`（WinLibs MinGW-w64 GCC 16.2.0 UCRT），**不是产品运行时依赖，也不随仓库交付**。Rust 工具链/依赖缓存由开发机管理。恢复编译时使用：

```bash
export PATH="/c/Users/123/AppData/Local/Temp/lumen-toolchain/mingw64/bin:$HOME/.cargo/bin:$PATH"
cargo +stable-x86_64-pc-windows-gnu build --locked --target x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu test --locked --lib --target x86_64-pc-windows-gnu
```

得到 `target/x86_64-pc-windows-gnu/debug/lumen.exe`。日常本机编译也可用系统默认的 MSVC 工具链；本轮输出请不要直接和 MSVC 或旧 debug 字节数混比。测试脚本只需 Node 内置模块，无 `npm install`；CI 配置 Node 22。FFmpeg/FFprobe 仅用于生成合成媒体夹具，由开发脚本调用，产品运行不启动它们。

## 3. 每轮集成测试用全新 LAN-open 服务

旧指南有一个实际踩坑：文档中的部分短名变量并不是程序读取的名字，**所有运行变量都以 `LUMEN_` 开头**。此外，继承外部 `LUMEN_MOVIES/TVSHOWS/MUSIC` 会给测试实例预置指向旧夹具的种子库，干扰脚本自建库的计数。最稳是每个全量脚本用新的数据目录、清掉不需要的变量，并按需设置短超时：

```powershell
foreach ($n in 'LUMEN_MOVIES','LUMEN_TVSHOWS','LUMEN_MUSIC','LUMEN_SEED_LIBRARIES','LUMEN_TEST_EMBEDDED_DIR') { Remove-Item "Env:$n" -ErrorAction SilentlyContinue }
$env:LUMEN_BIND = '127.0.0.1:18096'
$env:LUMEN_DATA_DIR = "C:/Users/123/AppData/Local/Temp/lumen-check-$([DateTimeOffset]::Now.ToUnixTimeMilliseconds())"
$env:RUST_LOG = 'warn'
$env:LUMEN_AUTOMATION_POLL_SECS = '5'
$env:LUMEN_RATE_LIMIT_BACKOFF_SECS = '1'
$env:LUMEN_ASSRT_MIN_INTERVAL_MS = '50'
$env:LUMEN_DOWNLOAD_IDLE_SECS = '3'
$env:LUMEN_DOWNLOAD_TIMEOUT_SECS = '30'
& ./target/x86_64-pc-windows-gnu/debug/lumen.exe
```

在另一个 shell 中等待 `/health` 就绪后运行脚本。`tests/e2e.mjs`、v0.3、v0.4 需要 `LUMEN_TEST_BASE=http://127.0.0.1:18096` 与 `LUMEN_TEST_MEDIA=<合成夹具目录>`。v0.4/v0.5 依赖短轮询/宽限/字幕间隔；v0.5 还会启动自己的本地模拟服务，无需媒体夹具。v0.5 默认地址优先 `BASE`，其次 `LUMEN_TEST_BASE`，否则 `http://127.0.0.1:18098`；CI 各分片共享启动步骤的 18096 地址。该一行环境回退与 CI 分片是文档/测试配置改动，不改产品功能。编辑后已用 `node --check` 检查，并在另一个全新数据目录的 debug 实例上只设置 `LUMEN_TEST_BASE=http://127.0.0.1:18096` 实际重跑：**15 passed，0 failed**（run `mxyskwxj`）。

### 合成媒体夹具（仅测试）

合成夹具属于开发缓存，不在交付中。本轮为旧套件在 Temp 重新下载开发版 FFmpeg essentials，并运行仓库自带脚本：

```powershell
& <bundled-python> scripts/make_fixtures.py --out C:/Users/123/AppData/Local/Temp/lumen-v05-media --ffmpeg <Temp>/lumen-ffmpeg-v05/ffmpeg-9.1-essentials_build/bin/ffmpeg.exe
```

脚本生成合法合成的 Movies/TV/Music 文件、NFO、图片与小字幕；不是盗版内容、不进仓库、不嵌入产品。e2e/自动化的本机服务只与这些临时夹具配合。脚本内 API mock 的临时假凭据也不进交付数据目录。

### 为什么强调新实例和隔离

- v0.5 第一项检查默认生命周期权限；同库重跑时前一场景已改设置，结果不再是默认值。最终 15/15 是在**新目录确认不存在旧数据库后**实例上取得。
- 日常串行测试可能因上一套件留下后台任务/数据或超时波动。最终结果为各套件独立配置后的记录；没有把开发中所有偶发失败都宣称为某单一根因已证。
- Windows 验证脚本最初误用无前缀环境变量，修正为 `LUMEN_*` 后才得自动化 8/8；这不是 v0.5 产品回归。

## 4. v0.5 模拟验收究竟证明了什么

`tests/v05.mjs` 用 Node 内置 HTTP/加密启动本地 OpenList 风格与 115 官方风格模拟端点，生成短小合成字节流而非完整影视文件。每个测试有独立或明确共享的假连接；真实网络只到本机。15 项最终结果覆盖：

1. 生命周期默认（三类回收关闭）及有效/无效策略校验、保存后的 API 状态。
2. OpenList 静态管理员 Token：连接校验、保存后不回显、仅列配置凭据名，管理员 Token 不泄漏。
3. OpenList 密码计算/登录取得 JWT，业务调用和校验使用缓存会话，响应不泄漏密码/JWT。
4. 115 存储 access_token 只写、Bearer 校验路径，列表脱敏。
5. OpenList 目录来源按需虚拟条目，解析得到新鲜原始地址与独立头；原始请求不带管理员 Token，Range 请求返回准确 206 片段。
6. OpenList 实际上传：抓取、只读流式 PUT、`Overwrite:false`、显式长度与字节一致、核验后显示虚拟条目并完整播放；上游源保留。
7. 115 官方上传：init multipart 字段、临时凭据、OSS 兼容分片 PUT 与合并 XML 后列出目录核验，精确字节可播放，任务/条目不泄密钥。
8. 115 官方返回已可用的优化分支（模拟 `status=2`）：核验自有文件清单标识/名称/大小，登记为可播条目并精确回放。
9. `keep`：上传副本可播，但不登记自动回收，任务归属不保证为 Lumen；手动立即回收拒绝，观看停止并过等待后上游仍保留。
10. OpenList `ephemeral`：播放停止→宽限/清扫→核验删除 Lumen 上传副本；原来源保留，虚拟条目移除，资源/租约/任务状态与释放字节一致。
11. 115 `ephemeral`：同样走官方删除并核对目录名单；重复手动回收拒绝，审计历史不丢。
12. 手工上传 `ephemeral` 的立即回收、核验官方删除及幂等重复拒绝（与自动场景共同覆盖）。
13. OpenList 来源→115 目标：自动来源保存时校验不存在目标/非法目录/策略即 400；合法时只上传到官方目标，来源取字节用来源连接，任务不泄漏两端凭据；播放后自动从目标官方删除，来源完整保留。
14. OpenList 来源→另一 OpenList 密码连接、指定目录、`keep`：跨连接目标、真实上游副本、Range 206、保留不删。
15. OpenList 从 token 切 password 成功登录再切回 token：旧模式专用 token/密码/缓存会话清除，API 配置的明文序列化不残留新旧假秘密；切回需重新填相应模式凭据。

这些说明控制流、脱敏、存储协议调用顺序和账本联动在模拟协议下成立；**不证明**真实 OpenList v4 每版/每驱动支持、令牌策略、真实 115 签名/回调/URL/限流/账号资格、供应商删除配额即时性、完整影片探测兼容或并发可靠性。没有用真实账号验收，也没有实联 DSub/Symfonium 等音乐客户端。

## 5. 真实浏览器与发布验证

- 内置真实浏览器加载最终 v0.5 管理台，确认初始无存储空态、OpenList/115 表单按种类与认证模式显隐；实际新增并编辑 OpenList 假连接、秘密不进入 DOM/响应、校验失败显示卡片/TOAST、假 115 连接保存脱敏后删除且只删本地元数据。
- 手工转存真实表单：非法 URL 内嵌凭据/相对路径前端拒绝，合法任务排队后对不存在的本机源得到真实 HTTP 404 失败；重试计数增加、自动刷新显示；仅移除任务记录经确认后历史消失且没有虚构远端删除。
- 来源表单：选择 OpenList、读取存储、delivery `transfer`、目标/保留选项动态显隐；相对目标路径返回表单错误，合法保存后后台实际轮询假端点报 OpenList 404。终端错误是预期的假端点结果，不是实联成功。
- release 冒烟：`/health`、概览 `0.5.0` 与默认策略、`admin-v05.js` 200、Subsonic 假凭据错误 envelope；没有做 release 上的交互全流程或真实传输。
- 本地运行日志与测试输出含临时假凭据仅限 Temp 测试库；交付清理删除测试数据。GitHub Actions workflow 未实际执行，Windows release 不是正式 GitHub Release 发布后的资产核验。

## 6. 未做 / 复现注意

- Linux/macOS 未在本轮构建和运行；CI 配置三 OS 单测与 Ubuntu 集成 shard 仅是配置。
- 没有真实 115/OpenList 认证、真实账号上传/删除、第三方 Emby/Subsonic 客户端兼容矩阵、移动端自动化、压力/长时间稳定性、进程被杀后的重传幂等或供应商限流实测。
- 复现实验只能使用自己有权访问的来源和自有存储的测试凭据；不要把真实令牌写入命令行历史、日志、测试脚本或提交。失败后先确认 mock/真实端点、目标存储/库、后台轮询间隔和全新数据目录，不要直接反复清空真实云盘。
- 更多入口、环境与构建见 [AUTOMATION](AUTOMATION.md)、[BUILD](BUILD.md)、[TRANSFER](TRANSFER.md)；结果数字解释见 [MEASUREMENTS](MEASUREMENTS.md)。
