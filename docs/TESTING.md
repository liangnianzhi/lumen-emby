# 测试与验证

## 已验证结果（2026-12-22，Windows x64 开发机）

~~~text
cargo test --locked --lib --target x86_64-pc-windows-gnu
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.05s

node tests/e2e.mjs
22 passed, 0 failed   (exit code 0)
~~~

两层测试互相补充：Rust 单元测试用内存 SQLite/纯函数覆盖数据层；E2E 启动真实 HTTP 服务，对真实 H.264/AAC/MP3 文件、真实 ffprobe、真实 ffmpeg HLS 转码发请求并检查字节与状态。

## 1. 单元测试

~~~bash
cargo test --locked --lib
~~~

共 20 项，分布在 <code>db.rs</code>、<code>nfo.rs</code>、<code>probe.rs</code>、<code>scanner.rs</code>、<code>timeutil.rs</code>、<code>util.rs</code>、<code>dto.rs</code> 等模块。覆盖密码哈希与校验、管理员幂等初始化、令牌/会话/禁用、媒体库重扫替换与级联、UserData/自动已播放/进度、查询筛选排序分页、Range 解析、NFO 解析、文件名年份识别、图片/流类型推断、时间工具等。

## 2. 生成真实媒体夹具

夹具不是空文件或假扩展名：视频由 ffmpeg <code>testsrc2</code> + <code>sine</code> 编码成 H.264/yuv420p + AAC/48 kHz MP4（faststart）；音乐为 libmp3lame MP3；图片为真实 JPEG；另含中英 SRT 与 NFO。全部是合成媒体，适合自动化。

需要 Python 3（仅标准库）和带 libx264/aac/libmp3lame 的 ffmpeg：

~~~bash
python3 scripts/make_fixtures.py --out fixtures/generated/media --ffmpeg /path/to/ffmpeg
# 已存在时需显式重新生成：
python3 scripts/make_fixtures.py --out fixtures/generated/media --ffmpeg /path/to/ffmpeg --force
~~~

默认输出 <code>fixtures/generated/media</code>（已被 .gitignore 忽略）。本次用捆绑 Python 和本地 ffmpeg 实际运行脚本，输出与预期一致，例如主影片 MP4 为 2,755,393 字节、<code>2001 A Space Odyssey</code> 为 1,144,164 字节、三张封面/背景/海报为真实 JPEG。脚本拒绝覆盖未知已有目录，除非传 <code>--force</code>。

夹具结构：

- Movies：<code>Lumen Test Movie (2024)</code> 带完整 NFO、海报、背景、英文字幕、中文 forced 字幕；<code>2001 A Space Odyssey (1968)</code> 无 NFO，验证标题/年份从文件名解析。
- TV：<code>Orbital Shift</code> 两集（S01E01/S01E02），各有 NFO，E01 带英文 SRT。
- Music：<code>Test Artist/Signals</code> 两张 MP3、album.nfo、cover.jpg。

## 3. 启动测试服务器

使用**全新的数据目录**与只包含上述夹具的媒体路径；总库存断言为 10 条（Movie 2、Episode 2、Audio 2、Series 1、Season 1、MusicArtist 1、MusicAlbum 1）。

Linux/macOS 示例：

~~~bash
cargo build --locked
export LUMEN_BIND=127.0.0.1:18096
export LUMEN_DATA_DIR="$PWD/.test-data"
export LUMEN_ADMIN_USER=admin
export LUMEN_ADMIN_PASSWORD=lumen-e2e-pass
export LUMEN_SERVER_NAME="Lumen E2E"
export LUMEN_FFMPEG=/path/to/ffmpeg
export LUMEN_FFPROBE=/path/to/ffprobe
export LUMEN_MAX_TRANSCODES=2
export LUMEN_TRANSCODE_IDLE_SECS=30
export LUMEN_MOVIES="$PWD/fixtures/generated/media/Movies"
export LUMEN_TVSHOWS="$PWD/fixtures/generated/media/TV"
export LUMEN_MUSIC="$PWD/fixtures/generated/media/Music"
./target/debug/lumen
~~~

Windows PowerShell 把变量写成 <code>$env:LUMEN_BIND = '127.0.0.1:18096'</code> 等，再运行 <code>target\debug\lumen.exe</code>。服务启动后 <code>curl http://127.0.0.1:18096/health</code> 应返回 <code>{"service":"lumen","status":"ok"}</code>；等后台扫描完成（约数秒）再测试。

## 4. 运行协议 E2E

<code>tests/e2e.mjs</code> 无 npm 依赖，需要 Node 20+（使用全局 fetch）：

~~~bash
LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_ADMIN=admin LUMEN_TEST_PASSWORD=lumen-e2e-pass node tests/e2e.mjs
~~~

默认值就是上述地址与凭据。套件会创建随机临时普通用户、临时媒体库并复制一个 MP4 到系统临时目录；<code>finally</code> 会删除自己创建的用户/库并重新登录管理员，即使中途断言失败也尽量清理。不要在含真实数据或正在服务的生产实例上跑；测试断言固定夹具库存。

### 22 项覆盖清单

1. <code>/health</code> 无需认证。
2. 公开系统信息、公开用户目录。
3. 管理员登录错误凭据拒绝，成功返回 Emby 认证信封。
4. 缺令牌、畸形令牌、注销后的令牌被拒绝。
5. 管理员创建普通用户；管理接口对普通用户 403。
6. 概览库存、各类型数量、转码状态与 FFmpeg 路径。
7. <code>/Users/{uid}/Views</code> 与递归条目列表为 Emby PascalCase 包装。
8. NFO 元数据、ffprobe 事实、外挂字幕描述、音乐 AlbumArtists。
9. 类型/年份/流派/演员筛选、搜索、排序、分页。
10. Series 的 Seasons / Episodes / NextUp 别名与集顺序。
11. 海报/分集回退/音乐封面/背景图真实 JPEG 字节、ETag/304、扩展尺寸路由。
12. 直接播放：仅查询参数令牌、Range 206、HEAD、ETag/304、416、下载头、音频 Range。
13. 外挂字幕 SRT→WebVTT、时间偏移（StartPositionTicks 为相对续播点的扣减）、转换后 Content-Length 正确；非法 SRT→ASS 被拒绝。
14. PlaybackInfo GET/POST、直连 URL 与转码 URL 参数、禁用转码开关。
15. HLS master/media playlist 与真实 ffmpeg 转码 TS 分片：188 字节对齐、同步字节 0x47、时长、查询令牌。
16. HLS 续播 seek（转码时长变短）、第三任务回收 LRU 已完成槽位、运行中任务保留、跨条目访问分片 404。
17. 收藏与已播放的标准方法、Delete 别名、列表筛选与计数。
18. Playing / Progress / Ping / Stopped 回传，更新 UserData、Resume、Sessions PlayState；接近结尾自动标记已播放。
19. NextUp 在看完第一集后推进到第二集；显式 UserData 写入往返。
20. 媒体库创建、路径校验、复制媒体扫描、改名、删除只删索引不删源文件、无幽灵条目。
21. 用户生命周期：重复名、短密码、改密撤销旧会话、禁用/启用、角色提升、修改自己密码保留当前会话并撤销其他、删除与自我保护。
22. Library Refresh 异步接受、内嵌 Web 资源与 manifest 可取。

## 5. 浏览器界面冒烟（人工）

本次还通过内置浏览器对运行中的 debug 服务做了真实 UI 冒烟：登录页渲染、管理员登录写入本地会话、首页加载 10 张媒体卡、点击卡片打开影片详情、点击 Play 创建 <code>&lt;video&gt;</code> 并挂载两条字幕 <code>&lt;track&gt;</code>（en、zh forced）、关闭播放器与详情、侧栏进入 Server console 并显示统计/库/用户/关于四类真实数据。浏览器 Range <code>bytes=0-1023</code> 与 <code>bytes=0-</code> 取流得到 206 和正确字节数。

限制：内置无头浏览器环境中的 <code>&lt;video&gt;</code> 一直停在 readyState 0，即使独立的同源视频元素也如此；因此没有据此宣称浏览器解码播放已验证。直接流、Range、HLS、字幕与回传由 Node E2E 和真实 ffmpeg 验证。建议在真实桌面 Chrome/Edge/Safari 中再做一次人工播放检查。

## 排障

- **HLS 503**：所有槽位都在运行中；等待或增大 <code>LUMEN_MAX_TRANSCODES</code>。已完成任务会按 LRU 自动回收。
- **没有 TranscodingUrl**：检查 <code>LUMEN_FFMPEG</code> 是否可执行、<code>LUMEN_TRANSCODE</code> 是否开启；<code>/lumen/admin/overview</code> 的 <code>Transcoding.Enabled</code> 和 <code>Ffmpeg</code> 会显示状态。
- **扫描没有元数据**：确认 ffprobe 在 PATH 或显式设置；无 ffprobe 时仍解析文件名、NFO、图片。
- **E2E 库存断言失败**：数据目录不干净或额外媒体库存在；换全新 <code>LUMEN_DATA_DIR</code>。
- **端口占用/Windows 无法覆盖 exe**：先 Ctrl+C 停止旧服务再构建；持久终端可用 <code>tools.terminal_signal</code> 发 SIGINT。
- **日志**：<code>RUST_LOG=info</code> 查看扫描/转码作业日志；<code>RUST_LOG=lumen=debug</code> 更详细。
