# Lumen v0.5.1 验证指南

验证日期：2026-12-23（Asia/Shanghai）。最终源码的本地结果为 **57 个 Rust 库单测 + 16 项核心 Emby E2E + 8 项自动化 + 8 项链接/目录 v0.3 + 11 项生命周期/音乐 v0.4 + 15 项转存 v0.5 = 115 项通过，0 failed**。这里的“项”是库测试汇总及各脚本打印的顶层用例数，不是断言总数或覆盖率。库单测运行在 GNU debug 测试二进制；五套 Node 集成均运行在最终 v0.5.1 GNU release。**真实账号验收单列在 [REAL-VALIDATION.md](REAL-VALIDATION.md)，不计入 115 项模拟/本地回归。**

## 1. 最终本地结果

| 套件 | 命令入口 | 结果 | 实际重点 |
| --- | --- | ---: | --- |
| Rust 库内单测 | `cargo test --locked --lib --target x86_64-pc-windows-gnu` | 57 passed | 数据模型、参数/路径安全、探测/搜索/媒体与 Subsonic；含 3 项 115 上传定位回归：不同 `fid`/`pick_code`、真实紧凑字段归一化、旧定位精确核验后回查。 |
| 核心 E2E | `node tests/e2e.mjs` | 16 passed | 全新本地扫描、海报/元数据、条目/用户数据、流式 Range/HEAD、会话、外挂字幕；期待版本 `0.5.x`。run `e2e-mxzul19x`。 |
| 自动化 | `node tests/automation.mjs` | 8 passed | RSS/Telegram/115 来源模拟、原子下载、失败隔离与重试、字幕限流退避与自动字幕；run `auto-mxzui8fq`。 |
| v0.3 链接/目录 | `node tests/v03.mjs` | 8 passed | 链接虚拟条目、Range 代理、STRM、惰性解析、字幕伴随文件、凭据脱敏；未设可选内嵌字幕目录。run `v03-mxzujaei`。 |
| v0.4 生命周期/音乐 | `node tests/v04.mjs` | 11 passed | Subsonic 认证/浏览/原始音频 Range/收藏/scrobble；本地回收、保护既有文件、空闲兜底、撤权暂停租约；期待 serverVersion `0.5.1`。run `mxzujyvw-23800`。 |
| v0.5 转存 | `node tests/v05.mjs` | 15 passed | OpenList/115 模拟上传、回放、保留与自动/手动回收；115 模拟目录以真实紧凑字段返回且 `fid` 与 `pick_code` 不同。run `mxzufc5a`。 |
| 合计 | 最终源码；库 debug 测试 + 五套 Node 对最终 release | **115 passed，0 failed** | 只代表本机、合成素材与模拟协议；真实账号另见专页。 |

核心 E2E 在四个实例并行启动后第一次立即请求时遇到 `TypeError: fetch failed`，当时进程尚在启动；确认 `/health` 为 ok 后在同一最终 release 重跑 16/16。此启动就绪时序不计入产品修复，也不隐瞒首次失败记录。最终 release 构建无编译 warning。

## 2. 最终构建与工具

本轮为 Windows x64 GNU/UCRT 目标。MinGW 与 FFmpeg 仅恢复在系统 Temp 的 `lumen-toolchain` 开发缓存，完成后删除，不是产品运行时依赖，也不进仓库。Rust 工具链/依赖缓存由开发机管理；构建时把 MinGW `bin` 与 cargo `bin` 放入 PATH：

```bash
export PATH="/c/Users/123/AppData/Local/Temp/lumen-toolchain/mingw64/bin:$HOME/.cargo/bin:$PATH"
cargo +stable-x86_64-pc-windows-gnu build --release --locked --target x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu test --lib --locked --target x86_64-pc-windows-gnu
```

最终 release 增量构建约 35 秒，产物 `target/x86_64-pc-windows-gnu/release/lumen.exe` 与交付 `dist/lumen-windows-x86_64.exe` 相同：**5,045,248 字节，SHA-256 `dea53e8d56e45499f8eba0741cd7c25061c83acc150a366608b089a0ed4b0d73`**。`tests/v05.mjs` 还启动了隔离 release 实例验证整套 15 项。测试脚本只用 Node 内置模块，无 `npm install`；FFmpeg/FFprobe 仅由开发脚本生成合成夹具，产品运行不启动它们。

## 3. 每套测试用全新隔离实例

所有运行变量都以 `LUMEN_` 开头。清掉不需要的外部 `LUMEN_MOVIES/TVSHOWS/MUSIC/SEED_LIBRARIES/TEST_EMBEDDED_DIR`，每套脚本使用新数据目录。**不要将真实生产数据目录或真实凭据用于这些 mock 脚本。**

```powershell
foreach ($n in 'LUMEN_MOVIES','LUMEN_TVSHOWS','LUMEN_MUSIC','LUMEN_SEED_LIBRARIES','LUMEN_TEST_EMBEDDED_DIR') { Remove-Item "Env:$n" -ErrorAction SilentlyContinue }
$env:LUMEN_BIND = '127.0.0.1:18104'
$env:LUMEN_DATA_DIR = "C:/Users/123/AppData/Local/Temp/lumen-check-$([DateTimeOffset]::Now.ToUnixTimeMilliseconds())"
$env:RUST_LOG = 'warn'
# 自动化短超时/退避：
$env:LUMEN_AUTOMATION_POLL_SECS = '5'
$env:LUMEN_RATE_LIMIT_BACKOFF_SECS = '1'
$env:LUMEN_ASSRT_MIN_INTERVAL_MS = '50'
$env:LUMEN_DOWNLOAD_IDLE_SECS = '3'
$env:LUMEN_DOWNLOAD_TIMEOUT_SECS = '30'
& ./target/x86_64-pc-windows-gnu/release/lumen.exe
```

另开 shell 等 `/health` 就绪再运行。核心 E2E、v0.3、v0.4 设 `LUMEN_TEST_BASE=http://127.0.0.1:<端口>` 与 `LUMEN_TEST_MEDIA=<合成夹具目录>`；自动化用短超时实例；v0.5 自己启动本地 mock，只需 `LUMEN_TEST_BASE`，无需媒体夹具或真实云令牌。各套件分别启动 fresh 实例，不共享已修改生命周期/凭据状态。

合成夹具可用仓库脚本重新生成到 Temp，例如 `scripts/make_fixtures.py --out <Temp>/lumen-fixtures --ffmpeg <Temp>/ffmpeg.exe`；本轮生成到 `lumen-fixtures-v051`，测试后已删除。不要将带假凭据的临时数据库或开发工具链提交。

## 4. v0.5 模拟验收覆盖

`tests/v05.mjs` 用 Node 内置 HTTP/加密启动本地 OpenList 风格与 115 官方风格端点，素材是短小合成字节流。**真实线形回归**：115 目录模拟返回 `{fid,fn,fs,pc,...}` 紧凑键，内部 `fid-seed-*`、`fid-official-*`、`fid-instant-*` 与 `pick-*-*` 刻意不同；官方 downurl 仅接受正确 `pick_code`，因此旧版把 `fid` 当取址码会在三个场景红测失败，v0.5.1 修复后绿。最终 15 项：

1. 生命周期默认（三类回收关闭）及有效/无效策略校验、保存后的 API 状态。
2. OpenList 静态管理员 Token：连接校验、保存后不回显、仅列配置凭据名，管理员 Token 不泄漏。
3. OpenList 密码计算/登录取得 JWT，业务调用与校验使用缓存会话，响应不泄漏密码/JWT。
4. 115 存储 access_token 只写、Bearer 校验路径，列表脱敏。
5. OpenList 目录来源按需虚拟条目，解析得到新鲜原始地址与独立头；原始请求不带管理员 Token，Range 返回准确 206 片段。
6. OpenList 实际上传：抓取、只读流式 PUT、`Overwrite:false`、显式长度与字节一致、核验后显示虚拟条目并完整播放；上游源保留。
7. 115 官方上传：init multipart 字段、临时凭据、OSS 兼容分片 PUT 与合并 XML 后列自有目录核验（紧凑字段归一化），精确字节可播放，任务/条目不泄密钥。
8. 115 直接完成优化分支（模拟 `status=2`）：核验自有清单标识/名称/大小，保留独立 `pick_code`，登记可播并精确回放。
9. `keep`：上传副本可播，但不登记为可回收归属；手动立即回收拒绝，观看停止并过等待后上游仍保留。
10. OpenList `ephemeral`：播放停止→宽限/清扫→核验删除 Lumen 上传副本；原来源保留，条目/资源/租约/任务状态与释放字节一致。
11. 115 `ephemeral`：同样走官方删除并核对目录名单；重复手动回收拒绝，审计历史不丢。
12. 手工上传 `ephemeral` 的立即回收、官方删除、幂等重复拒绝，以及播放中手动回收后租约 `reclaimed`、回收次数/字节累计正确。
13. OpenList 来源→115 目标：自动来源保存校验不存在目标/非法目录/策略；合法时只上传到官方目标，来源取字节用来源连接，任务不泄漏两端凭据；播放后自动从目标官方删除，来源完整保留。
14. OpenList 来源→另一 OpenList 密码连接、指定目录、`keep`：跨连接目标、真实上游副本、Range 206、保留不删。
15. OpenList 从 token 切 password 再切回 token：旧模式专用秘密/缓存清除，不残留新旧假秘密；切回需重新填相应模式凭据。

这些说明控制流、脱敏、协议调用顺序和账本联动在模拟协议下成立；**不证明**真实 OpenList 每个版本/驱动支持、所有 115 账号的字段与配额、签名/回调细节、供应商删除即时释放或并发可靠性。真实账号限额证据、实际暴露的字段差异和未覆盖分支见 [REAL-VALIDATION.md](REAL-VALIDATION.md)。

## 5. 真实账号验证与发布状态

- 真实 OpenList 管理员 Token 配置下：上传、Range/完整播放、单探针手动回收闭环通过；真实 115：v0.5.0 上传成功，v0.5.1 修复后对原探针 Range/完整播放和手动回收通过，未重复上传第二份。详见专页，不将真实与模拟混计。
- v0.5.0 曾在真实内置浏览器验证管理台保存、编辑、模式切换、失败重试、移除本地记录等模拟交互；v0.5.1 本轮真实账号配置由用户自行在浏览器完成，助手用脱敏 API 检查结果，没有声称对最终 release 重做所有前端交互或第三方客户端兼容矩阵。
- GitHub Actions workflow 在本轮未实际执行；交付的本地 exe 已核对哈希，不表示创建了正式 GitHub Release 或 CI 发布资产。

## 6. 未做与复现注意

- Linux/macOS 未在本轮构建；未做压力/长时间稳定性、进程被杀后的重传幂等、供应商限流吞吐、真实大文件、并发多副本或自动到期回收实测。
- 真实 v0.5.1 全新上传写入分支没有用真实账号重复；真实端到端是“旧版真实上传产物 + 修复版回读/回放/回收”，新写入由真实响应归一化单测和最终 mock 覆盖。不要将后者改写为全新真实上传已验证。
- 复现只能用自己有权访问的来源与自有存储测试凭据；不要把真实令牌写进命令行历史、日志、脚本或提交。真实账号先验证一个自建小探针，只清理 Lumen 自建且已归属的资源；删除成功不等于供应商立即释放配额。
- 更多入口见 [TRANSFER](TRANSFER.md)、[AUTOMATION](AUTOMATION.md)、[BUILD](BUILD.md)；历史 v0.5.0 空载测量见 [MEASUREMENTS](MEASUREMENTS.md)。