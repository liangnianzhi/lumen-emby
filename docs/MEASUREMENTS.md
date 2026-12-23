# Lumen v0.5.0 测量记录（历史基线）

> **版本说明**：本页记录的是 2026-12-22 的 v0.5.0 发布产物、112 项测试与空载资源样本，保留作历史对比，不是当前 v0.5.1 二进制的测量。v0.5.1 最终产物为 5,045,248 字节、SHA-256 `dea53e8d56e45499f8eba0741cd7c25061c83acc150a366608b089a0ed4b0d73`，通过 115 项本地回归及一次真实小文件验证；未重新测量 v0.5.1 空载内存、吞吐或并发。当前版本事实见 [README](../README.md)、[CHANGELOG](../CHANGELOG.md) 与[真实验证报告](REAL-VALIDATION.md)。

测量日期：2026-12-22（Asia/Shanghai）。对象为最终 v0.5.0 源码与 Windows x64 GNU/UCRT release。旧版本的数据仅作历史对比，不与本次结果混称。没有做跨语言基准、真实云吞吐或并发压力测试。

## 1. 最终发布产物

```text
cargo +stable-x86_64-pc-windows-gnu build --release --locked --target x86_64-pc-windows-gnu
Finished `release` profile [optimized] target(s) in 1m 10s
```

- 编译器：WinLibs MinGW-w64 GCC 16.2.0（UCRT，开发期临时工具链，不随产品分发）。这是增量依赖缓存已就绪的本地构建耗时，仅作参考。
- 构建警告：**0**。profile 为体积优先（opt-level z、LTO、单代码单元、panic abort、剥离符号）。
- 产物大小：**5,046,272 字节 = 4.8125 MiB**。当时的交付副本 `dist/lumen-windows-x86_64.exe` 与目标 release 哈希相同；该旧副本已被 v0.5.1 替换。
- SHA-256：`d8bf75714ff42ac62a2136d89fde8d38ccb80ee197233c278009cb7d899cf3c8`。当时清理后重新计算交付副本，哈希一致。

此二进制是单个原生进程，内嵌 Web 前端及 Rust 模块；不携带 Node、Go、FFmpeg、OpenList sidecar、测试 mock 或临时工具链。

## 2. Release 启动、扫描与默认行为

对最终 release 建立全新数据目录，使用开发时生成的 10 项本地合成素材（Movies/TV/Music）扫描，监听 `127.0.0.1:18097`、`RUST_LOG=warn`。以下只是冒烟证据：

- `/health` 返回服务 `lumen`、状态 `ok`。
- 概览 Version `0.5.0`、Architecture `x86_64`、Access `lan-open`、LoginRequired `false`、TotalItems `10`；ItemCounts：Audio 2、Episode 2、Movie 2、MusicAlbum 1、MusicArtist 1、Season 1、Series 1。MetadataProbe Native true、Ffprobe null；Transcoding Enabled false、Ffmpeg null、Idle 0、Max 0。
- 自动化缺省返回 Storages `[]`、空任务；Lifecycle Policy：**Enabled=true、GraceSeconds=1800、IdleSeconds=7200、ReclaimDownloads=false、ReclaimRemote=false、ReclaimSubtitles=false**。Totals 为 0。SubsonicEnabled false；未保存任何测试凭据。
- `GET /web/admin-v05.js` 返回 HTTP 200，`text/javascript; charset=utf-8`，本轮交付模块 **42,834 字节**。
- `/rest/ping.view` 使用随意假凭据、`f=json` 返回 HTTP 200 的 Subsonic failed envelope，error code 40、openSubsonic true、serverVersion `0.5.0`；这是预期认证失败而非连接成功。
- release 没有运行完整 112 项集成、真实上传或浏览器全流程交互；交互和协议联调在最终源码的 GNU debug 二进制作验证，见 [TESTING](TESTING.md)。

## 3. 空载内存与资源（仅此场景）

最终 release 在上述扫描完成后静置，三次间隔约 1.1 秒采样结果一致：

| 指标 | 字节 | MiB |
| --- | ---: | ---: |
| WorkingSet64（含共享页） | **9,867,264** | **9.41015625**（约 9.41） |
| PrivateMemorySize64 | **3,010,560** | **2.87109375**（约 2.87） |
| PeakWorkingSet64 | 9,867,264 | 9.41015625 |
| PagedMemorySize64 | 3,010,560 | 2.87109375 |
| CPU TotalProcessorTime | 累计 0.171875 秒 | — |
| Handles / Threads | 111 / 20 | — |

解释边界：这是空载、无来源轮询中的真实网络任务、无转存/上传/回收、无并发客户端、10 项合成素材的结果。它不代表上传分片期间、视频转发高并发、长稳或供应商限流下的峰值。工作集不是承诺所有环境的固定上限；操作系统、网络、并发和缓存都会改变占用。

### 与上一代发布对比

| 版本 | exe 字节 | 空载 WorkingSet | 空载 Private | 备注 |
| --- | ---: | ---: | ---: | --- |
| v0.4.0 最终 | 4,790,272 | 9,728,000 | 2,977,792 | 97 项本地通过；旧数据仅历史参考 |
| **v0.5.0 最终** | **5,046,272** | **9,867,264** | **3,010,560** | 新增转存/存储模块、SHA-1/OSS 上传路径、管理台 v05；112 项本地通过 |

v0.5 在同样 10 项合成扫描空载下，交付二进制增加 256,000 字节（约 250 KiB），WorkingSet 增加 139,264 字节（约 136 KiB），Private 增加 32,768 字节（32 KiB）。样本量小，不能外推为长期内存曲线或供应商性能。

## 4. 本地功能测试资源与范围

- 库测试 54 passed，`.lib` 目标 GNU debug，测试执行约 7 秒量级（不含首次依赖编译）。集成脚本：核心 16、自动化 8、链接 8、生命周期/音乐 11、转存 15；合计 112。v0.5 修改环境回退后通过共享 `LUMEN_TEST_BASE` 在全新实例重跑 15/15（run `mxyskwxj`）。
- 最终转存模拟服务是 Node 内置模块本地进程，假凭据仅用于临时目录；上传精确字节是小型合成字节流，不是完整视频编码/实时播放性能测试。
- 未执行真实 115/OpenList 账号上传、真实供应商删除、真实媒体客户端矩阵、Linux/macOS 本地构建、GitHub Actions 远端执行、压测或跨日浸泡。仅以模拟协议证据说明实现路径，不提供云服务 SLA。

## 5. 构建缓存清理与最终交付体积

测试和 release 验证结束后，已停止调试服务与 PowerShell 终端、确认没有 `lumen` 进程，删除工作区构建产物及本次创建的临时工具/夹具/运行目录。近似清理量（目录测量按 MiB，系统按 1024 换算）：

- 工作区 `target/` 2,348.8 MiB，浏览器临时目录约 0.1 MiB。
- 系统 Temp 中本次工具链与下载材料：解压的 WinLibs 1,628.9 MiB、FFmpeg 解压 329.2 MiB、FFmpeg zip 113.9 MiB，以及下载分片/归档约 808.2 MiB。
- Temp 合成素材 7.1 MiB 及约 20.7 MiB 的多轮临时测试数据库/输出；合计 Temp 清理约 2,908 MiB。本次创建的 `lumen-v05-*`、工具链和夹具均已清除，复查没有匹配的临时 `lumen*` 残留。
- 工作区与 Temp 合计约 **5,257 MiB ≈ 5.13 GiB**。这些是开发期缓存/工具，不属于产品运行需求；Cargo/Rust 全局依赖缓存在工作区之外，是用户级开发缓存，未列入交付清理。

清理后复查工作区：**67 个文件，总 6,374,236 字节 ≈ 6.08 MiB**，其中交付二进制 5,046,272 字节，其余是源码、内嵌前端原文件、测试、脚本、文档、构建清单与许可证。没有 `target`、`.devtools`、`.dsh-browser`、`data` 或测试凭据数据库；交付物位于仓库源码与 `dist/lumen-windows-x86_64.exe`。
