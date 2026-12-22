# 开发交接（HANDOFF）

> 面向未来没有这段对话记忆的维护者/智能体会话。先读本文，再读 README 与 [COMPATIBILITY.md](COMPATIBILITY.md)。最后更新：2026-12-22，Windows x64 开发机。

## 1. 一句话现状

Lumen v0.1.0 已从空仓库实现为可编译、可运行、有真实媒体协议测试的独立 Rust Emby 兼容媒体服务器；源码、网页客户端、测试、夹具脚本、构建脚本、MIT 许可证、CI/发布工作流和中文文档均在公开仓库 <https://github.com/liangnianzhi/lumen-emby>。**未发布正式 GitHub Release，CI 工作流未在本次会话实际运行，未做真实第三方客户端认证。**

## 2. 已验证事实（可引用）

- Windows x64 GNU release 构建成功；<code>lumen.exe</code> 2,845,184 字节；依赖仅 Windows 系统/UCRT DLL，无额外运行时。
- 空载 release：Working Set 9,830,400 字节（9.375 MiB），Private 3,186,688 字节（3.039 MiB），扫描 10 条真实夹具，FFmpeg 禁用。详见 [MEASUREMENTS.md](MEASUREMENTS.md)。
- <code>cargo test --locked --lib</code>：20/20 通过。
- <code>node tests/e2e.mjs</code> 对真实 debug 服务：22/22 通过，退出码 0。覆盖真实 ffprobe 元数据、真实 ffmpeg HLS 转码/续播/槽位回收、Range/HEAD/304/416、字幕转换、收藏/已播/回传/下一集、用户与库生命周期。
- 内嵌网页通过内置浏览器真实登录、首页 10 卡、打开详情、点击播放挂载字幕、进入管理员控制台并显示真实库存。无头环境不能解码视频（独立 video 元素也停在 readyState 0），所以“浏览器实际画面播放”仍未验证；协议层播放已由 E2E 证明。
- 夹具生成脚本实际跑通，生成真实 H.264/AAC MP4、MP3、JPEG、SRT、NFO。

## 3. 架构与关键决策（为什么）

| 决策 | 理由 |
| --- | --- |
| Rust + axum 0.7 + tokio，单二进制 | 小体积、低空载、内存安全；原生异步流式 I/O |
| SQLite 通过 rusqlite bundled | 零外部数据库；用户/索引/观看状态持久化；单文件备份 |
| 网页无框架、无 npm、<code>include_str!</code> 内嵌 | 运行期不依赖 Node/外部静态服务器；前端源码易审计；代价是手写 DOM 更新 |
| PBKDF2-SHA256 + 随机会话令牌哈希存储 | 不存明文密码/令牌；不引入重型认证框架 |
| blake3 稳定 ID | 重扫时保留用户收藏/观看进度；ID 由媒体库/路径/类型等确定性派生 |
| 直接播放优先，HLS 可选 | 常见 MP4/MP3 零转码、零 ffmpeg 内存；只有需要时才起外部进程 |
| ffmpeg 作为外部可选子进程 | 保持二进制 2.7 MiB；不把 GPL/大型编码器静态链入；用户可自选构建 |
| 纯环境变量配置 | 启动简单、适合容器；没有配置文件解析与迁移负担 |
| 自定义 <code>/lumen/admin/*</code> | 明确区分稳定 Emby 客户端面与自有控制台管理面，便于前端演进 |
| 数据库只读查询构造 + 事务替换库索引 | 浏览不加载整库；重扫原子；删除库清理级联，绝不删源媒体 |

## 4. 源码地图与修改入口

- 启动/配置：<code>src/main.rs</code>、<code>src/config.rs</code>、<code>src/state.rs</code>。
- 路由：<code>src/lib.rs</code> 的 <code>build_router</code>。**规范化中间件必须包在路由之外**：<code>Router::new().fallback_service(app).layer(from_fn(normalize_path))</code>。Axum 的 <code>.layer</code> 在路由匹配之后运行，把中间件挂在 <code>app</code> 上再改 URI 不会重新匹配，曾导致全部带前缀路径 404。
- 鉴权：<code>src/auth.rs</code>；令牌提取与公开路径白名单。登录 <code>issue_session</code> 同时建认证令牌与播放会话。
- Emby DTO：<code>src/dto.rs</code>。播放源/字幕/图片 URL 与转码协商都在这；<code>item_type</code> 是业务条目类型（Movie/Episode 等），是否可转码视频要看 <code>media_type == Some("Video")</code>，不要写回旧 bug。
- 查询/写状态：<code>src/items.rs</code> + <code>src/db.rs</code>；浏览、详情、UserData、收藏、已播、回传、NextUp。
- 扫描：<code>src/scanner.rs</code>、<code>src/probe.rs</code>、<code>src/nfo.rs</code>。NFO 优先于文件名推断；ffprobe 缺失降级。
- 字节服务：<code>src/media.rs</code>；直连流、Range、图片、字幕转换、HLS 主/媒体列表/分片分发。
- 转码池：<code>src/transcode.rs</code>；并发上限、空闲回收、已完成 LRU 槽位复用、子进程终止、分片目录清理。
- 管理 API：<code>src/admin.rs</code>；网页：<code>web/index.html</code>、<code>app.css</code>、<code>app.js</code>（IIFE/ES5 风格、无依赖；图标由内联 SVG 注入）。
- 测试：<code>tests/e2e.mjs</code>；脚本：<code>scripts/</code>；工作流：<code>.github/workflows/</code>。

## 5. 开发中真实踩过并修复的坑（不要回归）

1. **前缀/大小写路由 404**：见上，中间件顺序是根因；新增路由后要测混合大小写与带/不带 <code>/emby</code>。
2. **列表 UserData 全假**：<code>db.rs user_data_map</code> 的 SELECT 曾多选 <code>item_id</code> 在首列，但 row mapper 从第 0 列按 <code>is_favorite</code> 解码。现在 SELECT 顺序与 mapper 一致，item_id 在第 5 列另取。
3. **ORDER BY 占位符数量错误**：DatePlayed/PlayCount 排序表达式含 <code>d.user_id = ?</code>，而排序表达式出现两次；现在对每个含该片段的表达式 push 两次 uid，否则 Resume/排序会报参数数量错。
4. **显式位置被标记已播放覆盖**：<code>set_played</code> 会把位置清零/置为片尾；<code>set_user_data</code> 同时给 Played 与位置时调用 <code>set_playback_position_exact</code> 保持显式位置权威。
5. **删除库后幽灵条目**：后台扫描与删除竞态。删除库持有 <code>state.scan_lock</code>；<code>replace_library_items</code> 事务内确认库仍存在；迁移时清理无库孤儿 item 与无 item 的 user_item_data。
6. **音乐 AlbumArtists/ArtistItems ID 不一致**：扫描器 artist ID 为 <code>stable_id(["artist", library_id, lowercase_name])</code>，DTO 必须使用相同输入。
7. **字幕 Content-Length**：转换/偏移后必须发送最终 <code>output.len()</code>，不是源文件长度；<code>StartPositionTicks</code> 是扣减偏移而非追加。
8. **HLS 槽位泄漏**：完成后作业仍占 max_jobs；新请求在持锁下清扫并按 last_access 回收已退出作业。若全在运行仍应 503，不能错误驱逐活跃 ffmpeg。
9. **Rust JSON 递归限制**：<code>lib.rs</code> 需要 <code>#![recursion_limit = "1024"]</code> 供大型 <code>json!</code> DTO 展开。
10. **Axum 0.7 路由语法**是 <code>:param</code>，不是 0.8 的 <code>{param}</code>。
11. **Windows 文件锁**：运行中的 exe 不能覆盖，重建前停服务。开发机没有 MSVC linker，release 用 GNU target 与 llvm-mingw；CI 用正常 runner 工具链。不要提交 <code>.devtools</code>、<code>target</code>、<code>data</code>、生成夹具或真实数据库。

## 6. 如何继续验证

1. 在 GitHub Actions 页面查看首次 push 后的 CI 结果；若失败，优先看 Linux 编译（本机只编了 Windows）、bundled SQLite C 编译、E2E 启动轮询与 ffmpeg 安装。
2. 本机测试步骤、夹具生成、环境变量与 22 项清单见 [TESTING.md](TESTING.md)。E2E 需要全新数据目录、固定 10 条夹具库存、管理员凭据与 ffmpeg/ffprobe；不要指向生产数据。
3. 要发版：确认 CI 绿后推 <code>v0.1.0</code> 标签，观察 release workflow 是否产出三平台命名文件与 SHA256SUMS；目前只配置、未发布。README 下载文件名与工作流“Stage named asset”步骤对应，若改工作流保持同步。
4. 要改内存/体积：用 release 构建，同口径记录 WorkingSet/Private 与二进制字节；不要用 debug 数据宣传。

## 7. 已知限制与下一步优先级

**P0 — 证据补齐**
- 运行并观察 CI/release；三平台实际构建与空载内存测量。
- 用官方 Emby 客户端与至少一款第三方客户端真实登录、浏览、直接播放、转码播放、进度续播；记录请求日志与失败端点，逐项修并转成 E2E。
- 在真实桌面浏览器确认直连播放与 HLS 回退；为网页加入可选或内嵌 hls.js（保持无外部 CDN，更新体积测量）。

**P1 — 用户可感知能力**
- 内嵌文本字幕提取（需扩展媒体流模型/ffmpeg 探测）；图形字幕支持成本高，可暂明确不支持。
- 在线元数据供应商（TMDB/TVDB）可选插件式抓取与图片缓存；当前只本地 NFO/ffprobe。
- 更完整 Emby 查询/字段/客户端 Capabilities；转码多档、音频转码、硬件编码可配置。

**P2 — 工程与安全加固**
- 登录限速/锁定、审计日志、安全响应头、反向代理文档、容器镜像与非 root 运行。
- 大库扫描/并发流/长时间运行内存基准，SQLite 索引/查询计划审视；增加单元覆盖与可重复性能测试。
- 数据库 schema 迁移版本化；目前 migrate 包含幂等自愈但长期升级需更系统迁移策略。
- 网页国际化（目前英文）、无障碍细节、可访问的图标按钮标签与真实浏览器自动化。

## 8. 给未来会话的工作方式建议

- 先读本文件 + README + 相关源码，再改；不要重建已经完成的项目。
- 任何后端修复先加/改 <code>tests/e2e.mjs</code> 或单元测试复现，再修；协议结论以真实请求为准。
- 文档区分“实测”“代码存在”“仅配置未运行”。更新测量时改 MEASUREMENTS 与 README 两处，保持字节和 MiB 一致。
- 保留 MIT 许可证与调研笔记归属；不要提交本地测试凭据、生成数据或大体积工具链。
