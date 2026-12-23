# 看完回收与临时资源账本（v0.5.1）

> **v0.5 扩展**：保留本地下载与字幕回收的所有保护规则，新增 `kind=remote` 的 Lumen 自传云端副本、独立 `lifecycle_reclaim_remote`（默认关闭）与官方删除。原来源永不自动删除；仅成功上传并以 `ephemeral` 登记的自有副本可回收。云端流程、配置与验证边界以 [TRANSFER](TRANSFER.md) 为准；本页说明租约与本地保护。

Lumen 的核心策略是**优先不产生本地媒体副本**。只有管理员明确允许、并且由 Lumen 自己新建的临时文件，才可能在看片或停播一段时间后被删除。本页说明边界、默认值、第三方客户端配合方式与失败保护。实现见 [lifecycle.rs](../src/lifecycle.rs)，代码级回归见 [TESTING.md](TESTING.md)。

## 1. 先选择“不落盘”还是“临时落盘”

| 场景 | 媒体字节在哪里 | Lumen 会不会自动删除 |
| --- | --- | --- |
| 链接来源 `delivery: link`（默认）、本地 STRM、115 官方自有文件链接 | 上游；播放时内存流式转发，不保存完整视频/音频 | 不删上游；没有本地大文件可回收 |
| 已有本地媒体、手动放入或历史下载的文件 | 用户自己的磁盘 | **永不删除**。访问只产生播放租约，`BytesSaved` 为 0 |
| Lumen 新下载完成且下载回收已启用并登记 | `LUMEN_*` 指定的实体库路径 | 看完且宽限期结束，或活跃访问超过空闲阈值后尝试清理 |
| OpenSubtitles / Assrt 新保存且字幕回收已启用并登记的小 SRT | 本地媒体同目录，或虚拟条目的 `data_dir/subtitles` | 跟随条目租约到期后回收；原视频与用户自带字幕不受影响 |
| Lumen 上传并核验到 OpenList/115 的 `ephemeral` 副本且总闸门、远端回收均启用并登记 | 云端；播放时解析临时地址流式转发，staging 仅上传暂存且成功后清理 | 租约到期或手动回收时核验后调用存储官方删除接口；`keep` 与未登记者不删，原来源和他人文件不删 |

因此，“无感观影”并不等于一定要把视频下载下来。链接模式从设计上就没有本地媒体大文件；对于确实需要本地副本的受控下载，或需要真正上传到自有云的副本，才使用对应的回收账本。v0.5 的云端上传会使用本地上传暂存与出站带宽，不能与「零落盘直链播放」混同；115 官方条件与适配边界见 [TRANSFER.md](TRANSFER.md)。

## 2. 默认策略：总开关开着，下载/字幕/远端三类回收都关闭

管理台“自动化 → 看完回收”或 `GET /lumen/admin/automation` 的 `Lifecycle.Policy` 可查看实际策略。新库默认：

| 字段（设置 API / JSON） | 默认 | 范围与含义 |
| --- | --- | --- |
| `lifecycle_enabled` / `Enabled` | `true` | 总开关。关闭后不扫过期租约，活动与宽限期租约转为暂停 |
| `lifecycle_reclaim_downloads` / `ReclaimDownloads` | `false` | 允许回收由 Lumen 下载并登记的 `media` |
| `lifecycle_reclaim_subtitles` / `ReclaimSubtitles` | `false` | 允许回收由字幕提供方保存并登记的 `subtitle` |
| `lifecycle_reclaim_remote` / `ReclaimRemote` | `false` | 允许回收 Lumen 成功上传、核验并以 `ephemeral` 登记的自有 `remote` 副本；不适用于旧副本、他人文件或 `keep`。详见 [TRANSFER](TRANSFER.md) |
| `lifecycle_grace_secs` / `GraceSeconds` | `1800` | 收到停止/结束信号后的宽限期，可取 `0..604800` 秒 |
| `lifecycle_idle_secs` / `IdleSeconds` | `7200` | 没有收到停止信号时，从最近一次访问起算的活跃空闲阈值，可取 `0..604800` 秒 |

`PUT /lumen/admin/settings` 一次可提交上述任意字段；校验先于写入，非法值、负数、超过 604800 等返回 400 且不留下部分修改。管理台用复选框和整数输入展示，保存只影响相应策略。

**权限撤回保护（v0.4 回归修复）**：关闭总开关，或从开启改为关闭下载/字幕/远端任一种回收权限时，现有活动/宽限期租约立即转为 `paused`，不会继续倒计时删除受保护文件。之后即便重新开启权限，旧租约也不会自动恢复倒计时；必须对条目有一次新的实际访问（播放字节请求或播放事件），租约才重新进入 `playing/active`。这与“只回收保存策略后新登记的资源”一致，避免切换开关造成意外或孤儿文件。

## 3. 什么条件下才算“受管资源”

1. 总开关与对应资源类开关都处于启用状态。
2. 本地资源必须是 **Lumen 此进程新完成** 的下载，或 OpenSubtitles/Assrt 此进程新保存的字幕；远端资源必须是 Lumen 此进程通过转存队列实际完成官方/适配上传、核验，且任务为 `ephemeral` 的对象。并非根据文件名、路径、云端目录或“在媒体目录里”猜测所有权。
3. 下载完成并入库扫描后 `register_download` 找到本地条目；字幕保存后 `register_subtitle` 取实际条目 ID；上传核验并入虚拟媒体库后，`register_remote` 必须以任务/条目、存储连接、提供方 locator 和字节登记。
4. 账本 `lifecycle_owned` 的本地资源记录规范化后的真实普通文件路径、大小、来源 `download`/`subtitle_provider`；`remote` 记录存储 ID/provider/locator/大小及来源 `openlist_upload`/`cloud115_upload`。同 `(kind, path)` 的再次登记更新同条资源；远端绝不把 locator 当成本地文件路径执行文件删除。

既有文件、手工复制文件、旧版本留下的文件不追溯登记；即使它们后来被播放，也只出现在租约中，不会进入所有权账本。关闭开关期间完成的新文件或上传同样不登记；之后重新打开也不会追溯登记它们。`keep` 是保留副本，不入归属；`ephemeral` 若完成时总闸门/远端权限未开，只作为不保证回收的保留副本。

仅“下载完成”不会自动开始倒计时；没有播放访问就没有租约。第三方客户端即使不发播放事件，只要实际请求了媒体字节（含 Range），就为租约提供活跃时间或重新激活暂停租约。若下载后从未被访问，当前不会自动清理，需要管理员手动处理。

## 4. 租约状态与回收流程

| 状态 | 触发 | 保护与下一步 |
| --- | --- | --- |
| `playing` / 活跃 | Emby `Sessions/Playing`、播放进度、字节 GET/Range；Subsonic `stream/download` 访问或 now-playing scrobble | 活跃播放期间不会被清理；每次访问刷新最近访问时间 |
| `grace`（等待回收） | Emby `Sessions/Playing/Stopped`；或 Subsonic 提交 `scrobble`（`submission` 缺省/true） | 从停止时刻起算，宽限期未满不会清理；再次访问会重新激活 |
| `idle_timeout` 到期 | 活跃但连续 `IdleSeconds` 没收到访问 | 适用于客户端不报告 Stopped 时；有范围请求也算访问 |
| `paused` | 关闭总开关或撤回任一类回收权限 | 文件保留；恢复权限后要有新的实际访问才重新武装 |
| `reclaimed` | 至少一轮到期的受管资源处理完毕 | 历史保留；已释放大小累计到租约的 `BytesSaved` |

后台自动化工作线程约每 2 秒协作扫一次；管理台“立即检查回收”或 `POST /lumen/admin/lifecycle/sweep` 触发同一检查函数，返回 `Reclaimed`、`BytesSaved`、`Errors`。提前手动触发不会缩短宽限期或空闲阈值。到期后仍需经过检查周期与文件操作，不是精确到秒的强制删除。

### 清理顺序与失败保护

- 只处理账本中仍为 `active` 且当前策略允许的资源；本地部分先字幕，后媒体。远端对象通过 `cloud::delete_remote` 分发，不属于本地文件删除路径。
- 删除前重新 `symlink_metadata` 与规范化路径核对：拒绝符号链接、重解析点、目录，以及登记后变成其他路径的目标。只允许删除与账本规范路径一致的普通文件。
- 已不存在的受管文件标为 `missing`，不虚报释放字节。文件被播放器占用等失败会保留错误、稍后重试，而不是把未删的文件算作已回收。
- 字幕删除后，从条目的外挂字幕轨道中移出对应路径，原完成的字幕任务标为 `reclaimed`，说明看完已回收、下次缺失时可再排队。
- 受管媒体真正删除后，仅移除该条目及必要的空容器索引（下载影片本身；音频的空专辑/艺人；剧集的空季/剧集），**不启动全库扫描**。任务历史保留；已有来源去重记忆保留，不会因为回收又自动重下相同条目。
- 清理完成才把租约记为 `reclaimed`，并把实际删除的普通文件字节数累加到 `BytesSaved`。同一路径曾回收后再次下载并重演生命周期，利用同一账本记录时可看到累计值与 `ReclaimCount`。
- **远端 `remote`**：核对归属仍为 active 且权限允许后，OpenList 通过 `fs/get` 核验大小再按父目录和叶名 remove；115 列自有目录核对文件 ID、名称、大小后调用官方删除。成功后移除虚拟链接/相关媒体索引、标资源 `reclaimed`，把核验后的远端大小计入释放量，任务历史保留；已不存在可标 `missing`，不虚报字节。失败保留资源和错误等待重试。只处理 Lumen 自己上传的唯一登记副本，不执行全盘遍历删除，不把删除供应商副本当成本地文件删除。v0.5.1 修复了手动「立即回收」成功后未清除内存活跃访问、未累计租约回收次数与字节数的问题：手动和自动路径均以实际官方删除成功为依据结算租约与账本。
- 如果撤回某类权限但另一类仍启用，下一次到期只能处理仍被允许的类；未获允许的受管文件保持 `active`，租约暂停等待新访问。收回任一类权限时 Lumen 当前整体暂停现有租约，宁可不删，不抢删。

## 5. 管理台与 API 观察点

管理台“观看后回收”卡片显示 `Active`、`WaitingGrace`、`Reclaimed`、`BytesSaved`，可保存策略、手动检查、查看最近 150 条租约与最近 150 条资源记录。资源状态为 `active` / `reclaimed` / `missing`；租约显示最近访问、停止时间、访问/回收次数与累计释放量。

~~~http
GET  /lumen/admin/automation
PUT  /lumen/admin/settings
     {"lifecycle_enabled":true,"lifecycle_reclaim_downloads":true,
      "lifecycle_reclaim_subtitles":true,"lifecycle_reclaim_remote":true,
      "lifecycle_grace_secs":1800,
      "lifecycle_idle_secs":7200}
POST /lumen/admin/lifecycle/sweep
~~~

`Lifecycle.Totals` 中 `OwnedResources`/`ReclaimableBytes` 统计尚未回收的 `active` 受管资源（本地文件或已登记自有远端副本）；`Reclaimed` 是至少发生一次回收的租约数（不是对象个数），`BytesSaved` 是账本实际成功删除的字节累计（包括官方删除成功的远端字节）。它们不是磁盘剩余空间或云端配额；供应商是否即时释放空间不受 Lumen 控制。默认三类实际回收都不启用，因此账本有 `active` 资源也可能只是受保护的内容。

## 6. 已知边界

- **本地保护规则与远端归属规则分开**。本地只删自己登记的新普通文件，既有本地媒体不删。v0.5 的 remote 是另一条受控路径，只处理 Lumen 自己成功上传、完成时启用权限并以 `ephemeral` 登记的 OpenList/115 副本；不删上游链接对应文件、OpenList 原来源、`keep`、非 Lumen 归属或未启用策略的对象。实际供应商删除可能失败或延迟，删除不等于配额立即释放或撤销已签发地址。零落盘链接的直链生命周期仍不由 Lumen 管理。
- **以条目/会话活动为准**。租约不绑定特定播放器或并发流数量，最近一次访问会延长；没有 DRM、转码会话或真实 OS 句柄监视。客户端若在宽限期后继续发新的访问，会重新进入活跃状态。
- **仍为局域网自用模型**。回收管理沿用 LAN-open，没有公网多租户鉴权；不要将任意可管理端口暴露给不受信网络。
- 本地回收后同一 RSS 去重键不会自动重下；如需再次观看应通过可重新触发的方式显式获取，或由管理员手动处理。云端归属副本的手动回收入口是 `POST /lumen/admin/transfers/:id/reclaim` 或管理台「立即回收」，仅 completed 且 RemoteOwned 的 active 对象可用；续播/重复删除/收回配额等仍以供应商与 [TRANSFER](TRANSFER.md) 为准。

本地 v0.4 的 11 项测试验证：显式下载影片与自动字幕登记；播放中保护、宽限期内保护、到期后台删除；未发 Stopped 时按空闲阈值回收；既有本地影片仅租约、文件字节不变；撤回权限保护及新访问后回收。v0.5 的 15 项转存模拟另验证了 OpenList/115 副本自动与手动核验删除、`keep` 不删、来源保留、索引/账本/任务状态一致等，见 [TESTING.md](TESTING.md) 与 [TRANSFER.md](TRANSFER.md)。v0.5.1 已对用户自有的真实 OpenList 和 115 各做一次极小文件上传、回放与手动立即回收；观察到账本从 active 转为 reclaimed、活跃租约清除、BytesSaved 增加且条目不可再访问。没有实际等待自动到期清扫、验证供应商控制台配额释放或做批量/高并发测试；自动到期路径由本地模拟与共用回收逻辑覆盖，不能把模拟或一次手动实测当成云配额保证。脱敏证据见[真实验证报告](REAL-VALIDATION.md)。