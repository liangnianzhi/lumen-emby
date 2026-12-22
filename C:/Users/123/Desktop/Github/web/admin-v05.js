/* Lumen v0.5 — 资源流转：存储连接、显式转存任务与云端临时副本回收（零外部依赖，所有动态值均转义）。 */
(function () {
  'use strict';
  var H = null, bound = false;
  var S = { editing:null, addOpen:false, formKind:'openlist', trOpen:false, timer:null };
  var JOB = { queued:['排队中','gray'], fetching:['拉取源文件','blue'], uploading:['上传并核验','blue'], completed:['已完成','teal'], failed:['失败','red'] };
  var REMOTE = { retained:'保留 · 不自动回收', active:'临时副本占用中', reclaimed:'临时副本已回收', missing:'远端副本已不存在', 'not-guaranteed':'未登记 · 不会自动回收', none:'未完成' };
  var SECRET_LABEL = { token:'API Token', password:'登录密码', access_token:'Access Token', refresh_token:'Refresh Token', session_token:'登录会话', otp_code:'一次性验证码' };
  function esc(v) { return H.esc(v == null ? '' : String(v)); }
  function ico(n) { return H.ico(n); }
  function v(id) { var el = document.getElementById(id); return el ? String(el.value || '') : ''; }
  function fmtBytes(n) { n = Number(n) || 0; if (!n) return '0 B'; var u = ['B','KB','MB','GB','TB'], i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024))); return (n / Math.pow(1024, i)).toFixed(i ? 1 : 0) + ' ' + u[i]; }
  function fmtWhen(epoch) { if (!epoch) return '—'; var d = new Date(Number(epoch) * 1000); return isNaN(d.getTime()) ? '—' : d.toLocaleString('zh-CN', { hour12:false }); }
  function stores() { return ((H.state().auto || {}).Storages || []); }
  function findStore(id) { return stores().filter(function (s) { return s.Id === id; })[0]; }
  function configured(s, key) { return !!(s && (s.ConfiguredSecrets || []).indexOf(key) >= 0); }
  function secretNames(s) { var names = (s && s.ConfiguredSecrets) || []; return names.map(function (k) { return SECRET_LABEL[k] || k; }).join('、'); }
  function kindLabel(k) { return k === 'openlist' ? 'OpenList 多盘聚合' : k === 'cloud115' ? '115 官方开放接口' : k; }
  function storageSummary(s) {
    var c = s.Config || {};
    if (s.Kind === 'openlist') return '服务 ' + (c.base_url || '—') + ' · ' + (c.auth_mode === 'password' ? '账号密码登录（本地哈希，自动复用会话）' : '管理员静态 Token') + ' · 已配置凭据：' + (secretNames(s) || '无');
    if (s.Kind === 'cloud115') return '官方 API ' + (c.api_base || 'https://proapi.115.com（默认）') + ' · 默认目标目录 ' + (c.folder_id || '0') + ' · 上传分片 ' + (c.chunk_mib || 8) + ' MiB · 已配置凭据：' + (secretNames(s) || '无');
    return '已配置凭据：' + (secretNames(s) || '无');
  }
  function storageListHtml(a) {
    var arr = a.Storages || [];
    var h = '<section class="admin-section" id="storages-section"><div class="section-head"><div><h2 class="section-title">' + ico('cloud') + '存储连接<span class="section-note" style="font-weight:400;margin-left:7px">OpenList 网盘聚合 · 115 官方开放接口</span></h2><p class="section-note" style="margin:3px 0 0">来源发现后可登记为按需直连，也可把文件真正转存到你的存储。连接在这里集中管理；管理员令牌、密码与访问令牌只保存在本机数据库，保存后不再回显。</p></div><div class="actions"><button class="btn btn-primary btn-sm" type="button" data-action="v05-add-storage">' + ico('plus') + '添加存储连接</button></div></div>';
    h += '<div class="info-box"><b>两种连接，真实搬运：</b>OpenList 是网盘聚合服务，Lumen 通过它自己的 API 列举目录、读取直链并把字节上传到你选定的 OpenList 目录，具体支持哪些网盘由你的 OpenList 驱动决定。115 连接使用官方开放平台上传（含官方上传去重策略），不使用 Cookie、私有秒传接口或跨账号转存。仅接入你有权访问、转存和删除的内容。</div>';
    if (!arr.length) h += '<div class="panel-empty">还没有存储连接。添加 OpenList（静态 API Token 或账号密码）或 115 官方开放接口连接后，即可创建转存任务或把采集来源设为“转存到存储”。</div>';
    else { h += '<div class="panel"><div class="jobs-wrap">' + arr.map(storageRowHtml).join('') + '</div></div>'; }
    h += storageFormHtml(a);
    return h + '</section>';
  }
  function formStorage() { var id = S.editing; return id ? findStore(id) : null; }
  function opt(value, label, selected) { return '<option value="' + esc(value) + '"' + (selected ? ' selected' : '') + '>' + esc(label) + '</option>'; }
  function storageFormHtml(a) {
    var edit = formStorage(); if (S.editing && !edit) S.editing = null;
    var isEdit = !!edit, kind = isEdit ? edit.Kind : S.formKind, c = isEdit ? (edit.Config || {}) : {};
    var names = secretNames(edit);
    var h = '<details id="v05-storage-add"' + ((isEdit || S.addOpen) ? ' open' : '') + ' style="margin-top:16px"><summary style="cursor:pointer;font-weight:600;padding:6px 0">' + ico('key') + (isEdit ? ' 编辑存储连接：' + esc(edit.Name) : ' 连接配置 · 添加或更新凭据') + '</summary>';
    h += '<form id="v05-storage-form" class="admin-grid" autocomplete="off" style="margin-top:10px"><div class="panel settings-box" style="grid-column:1/-1"><h3>' + (isEdit ? '更新连接' : '新连接') + ' <span class="badge ' + (kind === 'cloud115' ? 'blue' : 'purple') + '">' + esc(kindLabel(kind)) + '</span></h3>';
    h += '<p class="desc">凭据为只写字段：已保存的内容不会发送回浏览器。编辑时留空表示保持原值；保存后只显示“已配置”。OpenList 的 API Token 是管理员级别权限，请只连接受信任的自建或授权服务。</p>';
    h += '<div class="form-cols"><div class="field"><label for="v05-storage-name">连接名称</label><input id="v05-storage-name" type="text" maxlength="80" value="' + esc(isEdit ? edit.Name : '') + '" placeholder="例如：家庭 OpenList / 115 临时空间"></div><div class="field"><label for="v05-storage-kind">连接类型</label><select id="v05-storage-kind"' + (isEdit ? ' disabled' : '') + '>' + opt('openlist', 'OpenList（Alist 兼容的多盘聚合）', kind === 'openlist') + opt('cloud115', '115 官方开放接口（上传 / 临时副本）', kind === 'cloud115') + '</select><span class="hint">连接类型创建后不可更改；需要更换时请新增连接。</span></div></div>';
    h += '<div data-v05-sgroup="openlist"><div class="form-cols"><div class="field"><label for="v05-ol-base">OpenList 服务地址</label><input id="v05-ol-base" type="url" value="' + esc(c.base_url || '') + '" placeholder="https://你的OpenList域名（可含反向代理子路径）"><span class="hint">填写根地址，不要附加 /api；支持反代子路径。请不要在 URL 中嵌入账号或密码。</span></div><div class="field"><label for="v05-ol-mode">认证方式</label><select id="v05-ol-mode">' + opt('token', '管理员静态 API Token（直接放 Authorization 头）', (c.auth_mode || 'token') === 'token') + opt('password', '用户名与密码（本地 SHA-256 哈希后登录，复用短期 JWT）', c.auth_mode === 'password') + '</select><span class="hint">切换认证方式会清除旧模式下不再使用的令牌/密码与缓存的登录会话；切回时需重新填写该模式凭据，不会影响媒体或云端文件。</span></div></div>';
    h += '<div class="field" id="v05-ol-token-field"><label for="v05-ol-token">管理员 API Token <small>' + (configured(edit, 'token') ? '已保存' : '未保存') + '</small></label><input id="v05-ol-token" type="password" autocomplete="new-password" placeholder="' + (isEdit ? '留空保持不变' : '仅静态 Token 模式需要填写') + '"><span class="hint">有些 OpenList 部署未设置静态令牌时只能用账号密码模式；令牌只发送给此 OpenList 服务。</span></div>';
    h += '<div class="form-cols"><div class="field" id="v05-ol-user-field"><label for="v05-ol-user">OpenList 用户名</label><input id="v05-ol-user" type="text" autocomplete="off" value="' + esc(c.username || '') + '" placeholder="账号密码模式必填"></div><div class="field" id="v05-ol-pass-field"><label for="v05-ol-pass">OpenList 密码 <small>' + (configured(edit, 'password') ? '已保存' : '未保存') + '</small></label><input id="v05-ol-pass" type="password" autocomplete="new-password" placeholder="' + (configured(edit, 'password') ? '留空保持不变' : '仅账号密码模式需要') + '"><span class="hint">Lumen 按 OpenList 登录协议在本地计算哈希，明文只在提交时进入本机 SQLite，不回显。</span></div></div>';
    h += '<div class="field" id="v05-ol-otp-field"><label for="v05-ol-otp">两步验证码 <small>可选 · 仅密码登录</small></label><input id="v05-ol-otp" type="password" autocomplete="one-time-code" placeholder="账号要求 2FA 时填写当前验证码；留空保持已有配置"><span class="hint">验证码不会显示或回传；若已保存的验证码过期，请重新填写。</span></div></div>';
    h += '<div data-v05-sgroup="cloud115"><div class="info-box"><b>115 官方上传边界：</b>Lumen 只调用官方开放平台接口上传到你的授权账号空间。上传初始化会携带整文件 SHA-1 与可选前 128 KiB 指纹，由官方判断是否命中经典秒传优化；不提供任意哈希查询，也不会把他人资源伪装成自己上传。通常还需经临时 STS 凭证把源字节分片传到官方指定对象存储，再列举核验。实际限额、分片、秒传命中与权限取决于官方当前政策及账号资格。</div>';
    h += '<div class="field"><label for="v05-cs-token">访问令牌 Access Token <small>' + (configured(edit, 'access_token') ? '已保存' : '未保存') + '</small></label><input id="v05-cs-token" type="password" autocomplete="new-password" placeholder="' + (isEdit ? '留空保持不变' : '填写 115 开放平台 OAuth 返回的 access_token') + '"><span class="hint">Bearer 令牌仅用于 api_base（默认官方 proapi.115.com）。Lumen 不读取账号 Cookie。当前不会自动刷新 OAuth 令牌，过期后请重新授权并更新。</span></div>';
    h += '<div class="form-cols"><div class="field"><label for="v05-cs-folder">默认目标目录 ID</label><input id="v05-cs-folder" type="text" inputmode="numeric" value="' + esc(c.folder_id || '0') + '" placeholder="0 表示根目录"><span class="hint">只填数字目录 ID（例如 42），不要填文件 ID 或完整路径。任务可单独覆盖目标目录。</span></div><div class="field"><label for="v05-cs-chunk">标准分片大小 <small>MiB · 1–64</small></label><input id="v05-cs-chunk" type="number" min="1" max="64" step="1" value="' + esc(c.chunk_mib || 8) + '"><span class="hint">用于官方 STS 临时凭证下的 OSS 标准分片上传，默认 8 MiB。服务端限制或实际端点行为以官方为准；秒传命中时无需上传分片。</span></div></div>';
    h += '<details style="margin-top:6px"><summary style="cursor:pointer">高级 · 测试或自建兼容端点（通常留空）</summary><div class="form-cols" style="margin-top:10px"><div class="field"><label for="v05-cs-api">115 开放接口地址</label><input id="v05-cs-api" type="url" value="' + esc(c.api_base || '') + '" placeholder="留空 = https://proapi.115.com"></div></div><span class="hint">仅当你明确使用自建兼容网关或本地测试时覆盖。非官方服务可能获得你的访问令牌，请自行确认信任边界。</span></details></div>';
    h += '<div class="form-grid" style="margin-top:14px"><label class="check"><input id="v05-storage-enabled" type="checkbox"' + ((!isEdit || edit.Enabled) ? ' checked' : '') + '><span>启用此连接（停用后不再接受新的转存任务；已登记临时副本仍应从存储中清理）</span></label></div>';
    h += '<div class="actions" style="margin-top:14px"><button class="btn btn-primary" type="submit">' + ico('check') + (isEdit ? '保存连接修改' : '保存存储连接') + '</button>' + (isEdit ? '<button class="btn btn-outline" type="button" data-action="v05-cancel-storage">取消编辑</button>' : '') + '</div></div></form></details>';
    return h;
  }
  function transferHtml(a) {
    var tr = a.Transfers || {}, jobs = (tr.Jobs || []).slice().sort(function (x, y) { return (y.CreatedAt || 0) - (x.CreatedAt || 0); });
    var p = (a.Lifecycle && a.Lifecycle.Policy) || {}, enabledStores = (a.Storages || []).filter(function (s) { return !!s.Enabled; });
    var h = '<section class="admin-section" id="transfers-section"><div class="section-head"><div><h2 class="section-title">' + ico('zap') + '资源转存<span class="section-note" style="font-weight:400;margin-left:7px">抓取到临时暂存 → 上传到你的存储 → 校验 → 登记播放</span></h2><p class="section-note" style="margin:3px 0 0">一个转存任务真正搬运字节，而不只是登记链接。成功后生成指向你存储的按需播放条目；保留策略决定看完后是否通过同一存储的官方接口删除 Lumen 自己上传的临时副本。</p></div></div>';
    h += '<div class="info-box"><b>链路怎么走：</b>Lumen 后台先读取有权限的源（HTTP 直链、RSS / Atom、Telegram Bot、115 自有目录或 OpenList 目录等），把字节落到数据目录的 staging 临时区，再通过 OpenList 的 <span class="mono">fs/put</span>（Overwrite:false）或 115 官方上传接口写入目标目录，核验远端文件后登记为虚拟媒体并清理暂存。<b>不是跨账号瞬间转存</b>：是否免去实际分片由 115 官方根据授权上传与指纹决定，OpenList 是否秒传取决于其驱动；上游源文件始终保留。PLUS：可在「采集来源」的收录方式中选择“转存到存储”，让订阅或目录发现自动排队。</div>';
    if (!(a.Storages || []).length) h += '<div class="panel-empty">还没有存储连接。请先在本页上方添加 OpenList 或 115 官方连接；之后才能选择目标存储并转存。</div>';
    else h += '<details id="v05-transfer-add"' + (S.trOpen ? ' open' : '') + ' style="margin-bottom:12px"><summary style="cursor:pointer;font-weight:600;padding:6px 0">' + ico('plus') + ' 新建显式转存任务（一个已授权可下载的资源地址）</summary><form id="v05-transfer-form" class="admin-grid" autocomplete="off" style="margin-top:10px"><div class="panel settings-box" style="grid-column:1/-1"><p class="desc">仅对你有权保存的资源使用。地址可含临时签名参数；Lumen 不把它写入任务列表、日志或页面，只在后台执行时读取。单次任务只接受 http/https 下载源，不解析任意网盘分享页。</p><div class="form-cols"><div class="field"><label for="v05-tr-url">已授权资源地址</label><input id="v05-tr-url" type="url" placeholder="https://example.com/authorized-file.mp4" required><span class="hint">必须是直接返回媒体字节的有效下载地址，不接受 HTML 网页或 JSON 清单。凭据不要在地址中内嵌用户名密码。</span></div><div class="field"><label for="v05-tr-title">媒体显示标题 <small>可选</small></label><input id="v05-tr-title" type="text" maxlength="200" placeholder="留空时使用文件名"></div></div>';
    h += '<div class="form-cols"><div class="field"><label for="v05-tr-storage">目标存储连接</label><select id="v05-tr-storage">' + (enabledStores.length ? enabledStores.map(function (s) { return opt(s.Id, kindLabel(s.Kind) + ' · ' + s.Name, false); }).join('') : '<option value="">没有已启用的存储连接，请先添加并启用</option>') + '</select><span class="hint">文件将上传到此连接对应的 OpenList 或 115 账号。</span></div><div class="field"><label for="v05-tr-library">目标媒体库</label><select id="v05-tr-library">' + ((a.Libraries || []).length ? (a.Libraries || []).map(function (l) { return opt(l.Id, l.Name, false); }).join('') : '<option value="">请先添加媒体库</option>') + '</select><span class="hint">上传并核验后在这里登记虚拟条目，供 Emby 与音乐协议按需读取。</span></div></div>';
    h += '<div class="form-cols"><div class="field"><label for="v05-tr-path">云端目标目录 <small>可选，覆盖连接默认值</small></label><input id="v05-tr-path" type="text" maxlength="1024" placeholder="OpenList：绝对虚拟路径，如 /incoming；115：目录数字 ID"><span class="hint">OpenList 请填绝对路径（留空为 /），目录须已存在；115 可留空使用连接默认目录，或填数字目录 ID / U_1_<数字>。不会自动创建目录。</span></div><div class="field"><label for="v05-tr-retention">观看后的保留策略</label><select id="v05-tr-retention">' + '<option value="keep">保留（keep）· 长期放在存储中，不登记自动回收</option><option value="ephemeral">看完回收（ephemeral）· Lumen 自传的临时云端副本</option>' + '</select><span class="hint">当前回收策略：' + (p.Enabled && p.ReclaimRemote ? '<b>已开启云端副本回收</b>；ephemeral 上传成功后会登记归属，播放停止并过期后由 Lumen 调用官方删除接口。' : '<b>尚未同时开启“播放租约总开关”和“回收远端临时副本”</b>；此刻选择 ephemeral 只会照常保留，不会登记可自动清理的归属。可在下方回收账本中开启。') + ' keep 始终不会自动删除。</span></div></div>';
    h += '<div class="admin-note" style="text-align:left">输入文件先暂存在本机 staging，上传成功后立即删除该暂存副本；最终媒体字节在你的云端。只有策略开启时新完成的 ephemeral 任务才会被回收账本接管，且只删除本任务上传并核验的远端对象。Lumen 不会删除上游源文件、同目录其他文件或既有云端资料。需要管理员权限的存储凭据只保存在本机。</div><div class="actions" style="margin-top:14px"><button class="btn btn-primary" type="submit"' + ((!enabledStores.length || !(a.Libraries || []).length) ? ' disabled' : '') + '>' + ico('zap') + '开始转存</button></div></div></form></details>';
    if (!jobs.length) h += '<div class="panel-empty">还没有转存任务。新建任务后，这里会显示拉取进度、实际上传的字节、目标路径，以及看完后临时副本的回收状态。</div>';
    else h += '<div class="panel"><div class="jobs-wrap">' + jobs.slice(0, 80).map(function (j) {
      var st = JOB[j.Status] || [j.Status || '未知', 'gray'], pct = j.BytesTotal > 0 ? Math.min(100, (Number(j.BytesDone) || 0) / j.BytesTotal * 100) : (j.Status === 'completed' ? 100 : 0);
      var actions = ''; if (j.Status === 'failed') actions += '<button class="btn btn-outline btn-sm" type="button" data-action="v05-retry-transfer" data-id="' + esc(j.Id) + '">' + ico('refresh') + '重试</button>';
      if (j.Status === 'completed' && j.RemoteOwned) actions += '<button class="btn btn-outline btn-sm" type="button" data-action="v05-reclaim-transfer" data-id="' + esc(j.Id) + '">' + ico('trash') + '立即回收临时副本</button>';
      if (j.Status === 'completed' || j.Status === 'failed') actions += '<button class="btn btn-outline btn-sm" type="button" data-action="v05-delete-transfer" data-id="' + esc(j.Id) + '">' + ico('close') + '仅移除任务记录</button>';
      return '<div class="panel-row"><div class="row-icon">' + ico(j.Status === 'failed' ? 'alert' : j.Status === 'completed' ? 'check' : 'zap') + '</div><div class="row-main"><div class="row-title">' + esc(j.Title || j.FileName || '未命名转存') + '<span class="badge ' + st[1] + '">' + esc(st[0]) + '</span><span class="badge ' + (j.Retention === 'ephemeral' ? 'purple' : 'gray') + '">' + (j.Retention === 'ephemeral' ? '看完回收' : '保留') + '</span><span class="badge ' + (j.RemoteOwned ? 'teal' : 'gray') + '">' + esc(REMOTE[j.RemoteState] || j.RemoteState || '未完成') + '</span></div><div class="row-sub">' + esc(kindLabel(j.StorageKind)) + ' · ' + esc(j.StorageName) + ' · 已处理 ' + esc(fmtBytes(j.BytesDone)) + (j.BytesTotal > 0 ? ' / ' + esc(fmtBytes(j.BytesTotal)) : '') + ' · 尝试 ' + esc(j.Attempts || 0) + ' 次 · 更新 ' + esc(fmtWhen(j.UpdatedAt)) + '</div><div class="paths">' + ico('folder') + ' 目标目录 ' + esc(j.TargetPath || '（连接默认值）') + ' · ' + esc(j.Status === 'failed' ? '未完成上传，未登记远端对象' : (j.RemotePath || '等待上传并核验')) + '</div>' + (j.Error ? '<div class="row-sub">' + ico('alert') + ' ' + esc(j.Error) + '</div>' : '') + (pct > 0 ? '<div style="height:4px;background:#e2e8f0;border-radius:2px;margin-top:6px"><div style="height:100%;width:' + pct.toFixed(1) + '%;background:#0f9d92;border-radius:2px"></div></div>' : '') + '</div><div class="actions" style="flex-wrap:wrap;gap:6px">' + actions + '</div></div>';
    }).join('') + '</div></div>';
    h += '<p class="admin-note">任务历史只保留执行摘要，不保存源地址或凭据。失败任务可重试：若已有完整 staging 暂存会继续上传，否则从源重新拉取。移除记录不等同于删除远端对象；“立即回收”只对已登记且仍由 Lumen 拥有的临时云端副本开放。keep 或策略未开启的任务没有归属权，管理员仍需在自己的存储中自行处置。</p></section>';
    return h;
  }
  function extraAdmin(o, a) { a = a || {}; return storageListHtml(a) + transferHtml(a); }
  function polish() {
    if (!H || H.state().route.name !== 'admin') return;
    if (document.getElementById('v05-storage-form')) syncStorageUi();
    clearTimeout(S.timer);
    var tr = (H.state().auto && H.state().auto.Transfers) || {}, active = (tr.Jobs || []).some(function (j) { return j.Status === 'queued' || j.Status === 'fetching' || j.Status === 'uploading'; });
    if (!active) return;
    S.timer = setTimeout(function tick() {
      if (!H || H.state().route.name !== 'admin') return;
      var modal = document.getElementById('modal'), ae = document.activeElement;
      if ((modal && !modal.classList.contains('hidden')) || (ae && /INPUT|SELECT|TEXTAREA/.test(ae.tagName) && document.getElementById('view') && document.getElementById('view').contains(ae))) { S.timer = setTimeout(tick, 1400); return; }
      H.loadAdmin(H.state().seq).catch(function () { if (H) S.timer = setTimeout(tick, 1800); });
    }, 1300);
  }
  // BINDINGS

  function storageRowHtml(s) {
    var on = !!s.Enabled;
    return '<div class="panel-row"><div class="row-icon">' + ico(s.Kind === 'cloud115' ? 'zap' : 'cloud') + '</div><div class="row-main"><div class="row-title">' + esc(s.Name) + '<span class="badge ' + (s.Kind === 'cloud115' ? 'blue' : 'purple') + '">' + esc(kindLabel(s.Kind)) + '</span><span class="badge ' + (on ? 'teal' : 'gray') + '">' + (on ? '已启用' : '已停用') + '</span></div><div class="row-sub">' + esc(storageSummary(s)) + '</div><div class="paths">最近校验 ' + esc(fmtWhen(s.LastCheckAt)) + (s.LastError ? ' · 最近校验或调用错误：' + esc(s.LastError) : '') + '</div></div><div class="actions" style="flex-wrap:wrap;gap:6px"><button class="btn btn-outline btn-sm" type="button" data-action="v05-check-storage" data-id="' + esc(s.Id) + '">' + ico('refresh') + '校验连接</button><button class="btn btn-outline btn-sm" type="button" data-action="v05-edit-storage" data-id="' + esc(s.Id) + '">' + ico('edit') + '编辑</button><button class="btn btn-outline btn-sm" type="button" data-action="v05-delete-storage" data-id="' + esc(s.Id) + '">' + ico('trash') + '删除</button></div></div>';
  }
  function syncStorageUi() {
    var edit = formStorage(), kind = edit ? edit.Kind : S.formKind;
    Array.prototype.forEach.call(document.querySelectorAll('#v05-storage-form [data-v05-sgroup]'), function (g) { g.style.display = g.getAttribute('data-v05-sgroup') === kind ? '' : 'none'; });
    var mode = document.getElementById('v05-ol-mode'), password = !!mode && mode.value === 'password';
    Array.prototype.forEach.call(['v05-ol-token-field','v05-ol-user-field','v05-ol-pass-field','v05-ol-otp-field'], function (id) { var el = document.getElementById(id); if (el) el.style.display = password === (id !== 'v05-ol-token-field') ? '' : 'none'; });
  }
  function submitStorage(form) {
    var edit = formStorage(), isEdit = !!edit, kind = isEdit ? edit.Kind : S.formKind, cfg = {}, msg = '';
    var name = v('v05-storage-name').trim();
    if (!name || name.length > 80) msg = '请填写 1–80 个字符的连接名称。';
    if (!msg && kind === 'openlist') {
      var base = v('v05-ol-base').trim(), mode = v('v05-ol-mode') === 'password' ? 'password' : 'token';
      if (!/^https?:\/\/[^/\s]+/i.test(base)) msg = '请填写 OpenList 的 http/https 根地址（可带子路径，但必须是有效 URL）。';
      else { cfg.base_url = base; cfg.auth_mode = mode;
        if (mode === 'token') { var tok = v('v05-ol-token').trim(); if (tok) cfg.token = tok; else if (!configured(edit, 'token')) msg = '静态 Token 模式需要填写管理员 API Token；也可改为账号密码模式。'; }
        else { var user = v('v05-ol-user').trim(), pass = v('v05-ol-pass'); if (!user) msg = '账号密码模式需要填写 OpenList 用户名。'; else { cfg.username = user; if (pass) cfg.password = pass; else if (!configured(edit, 'password')) { msg = '账号密码模式需要填写登录密码（已保存的密码可留空保持不变）。'; } var otp = v('v05-ol-otp').trim(); if (otp) cfg.otp_code = otp; } }
      }
    } else if (!msg && kind === 'cloud115') {
      var token = v('v05-cs-token').trim(); if (token) cfg.access_token = token; else if (!configured(edit, 'access_token')) msg = '请填写 115 开放平台的 Access Token。';
      var folder = v('v05-cs-folder').trim() || '0', chunk = v('v05-cs-chunk').trim();
      if (!msg && !/^[0-9]{1,20}$/.test(folder)) msg = '默认目标目录只填写最多 20 位数字目录 ID；0 表示根目录。';
      if (!msg && (!/^[0-9]+$/.test(chunk) || Number(chunk) < 1 || Number(chunk) > 64)) msg = '分片大小必须是 1–64 的整数（MiB）。';
      if (!msg) { var api = v('v05-cs-api').trim(); cfg.folder_id = folder; cfg.chunk_mib = Number(chunk); if (isEdit || api) cfg.api_base = api || null; }
    }
    if (msg) { H.toast(msg, 'err'); return; }
    var box = document.getElementById('v05-storage-enabled'), enabled = box ? !!box.checked : true;
    var btn = form.querySelector('button[type="submit"]'); H.setBusy(btn, true);
    var req = isEdit ? H.api('/lumen/admin/storages/' + encodeURIComponent(edit.Id), { method: 'PUT', body: { name: name, enabled: enabled, config: cfg } }) : H.api('/lumen/admin/storages', { method: 'POST', body: { kind: kind, name: name, config: cfg, enabled: enabled } });
    req.then(function () { S.editing = null; S.addOpen = false; H.toast(isEdit ? '存储连接已更新；可点击“校验连接”验证权限' : '存储连接已保存；可点击“校验连接”验证访问', 'ok'); return H.loadAdmin(H.state().seq); }).catch(function (err) { H.setBusy(btn, false); H.toast(err && err.message ? err.message : String(err), 'err'); });
  }
  function renderTransferBox(box, cfg) {
    cfg = cfg || {};
    var kindEl = document.getElementById('src-kind'), kind = kindEl ? kindEl.value : '';
    var enabledStores = stores().filter(function (s) { return !!s.Enabled; });
    var selected = kind === 'openlist' ? (cfg.target_storage_id || '') : (cfg.storage_id || '');
    if (selected && !enabledStores.some(function (s) { return s.Id === selected; })) selected = '';
    var html = '<div class="info-box"><b>转存到存储（真正搬运）：</b>Lumen 先读取已授权来源的字节到本机 staging，再通过所选目标的官方 API 上传核验，最后在目标媒体库登记虚拟媒体并清理暂存。不是跨账号秒传。上游源文件保留；目标存储的限速、目录权限与上传能力需已配置并可用。</div><div class="form-cols"><div class="field"><label for="v05-src-storage">转存目标存储</label><select id="v05-src-storage"><option value="">请选择已启用的目标存储</option>' + enabledStores.map(function (s) { return opt(s.Id, kindLabel(s.Kind) + ' · ' + s.Name, s.Id === selected); }).join('') + '</select><span class="hint">OpenList 来源可转存到另一个 OpenList 连接或 115；来源连接与目标连接分别保存。</span></div><div class="field"><label for="v05-src-retention">云端副本保留策略</label><select id="v05-src-retention">' + opt('keep', '保留（keep）· 不登记自动回收', (cfg.retention || 'keep') !== 'ephemeral') + opt('ephemeral', '看完回收（ephemeral）· 仅限 Lumen 自传临时副本', cfg.retention === 'ephemeral') + '</select><span class="hint">选择 ephemeral 后，只有回收策略已同时开启且上传任务成功完成，才会登记归属；之后看完播放才可自动经官方接口删除。keep 始终保留。</span></div></div><div class="field"><label for="v05-src-path">云端目标目录 <small>可选 · 覆盖连接默认目录</small></label><input id="v05-src-path" type="text" maxlength="1024" value="' + esc(cfg.target_path || '') + '" placeholder="OpenList：绝对虚拟路径，留空为 /；115：目录数字 ID"><span class="hint">OpenList 如 /incoming（目录须存在）；115 留空使用连接默认目录，或填数字目录 ID / U_1_数字。不会自动创建目录。</span></div><div class="admin-note" style="text-align:left">此选项只改变新采集条目的流转方式。已入库链接不会回溯上传。输入缓存 staging 在上传成功并登记后被删除；回收账本只接管 Lumen 自传且显式选择 ephemeral 的远端对象，不删除上游源、同目录其他文件或 keep 对象。</div>';
    box.innerHTML = html;
  }
  function decorateSourceConfig(kind, cfg, editing) {
    if (kind !== 'openlist') return;
    var host = document.getElementById('src-config'); if (!host) return; cfg = cfg || {};
    var arr = stores().filter(function (s) { return !!s.Enabled && s.Kind === 'openlist'; });
    var html = '<div class="info-box"><b>OpenList 目录发现：</b>选择一个已启用的 OpenList 连接，Lumen 只列举你指定的虚拟目录下一层的文件；子目录不会递归，每个受支持的文件登记为按需链接。播放时动态读取新鲜的驱动直链，不把管理员令牌交给播放器。</div><div class="form-cols"><div class="field"><label for="v05-src-ol-storage">发现所用的 OpenList 连接</label><select id="v05-src-ol-storage"><option value="">请选择已启用的 OpenList 连接</option>' + arr.map(function (s) { return opt(s.Id, s.Name, s.Id === (cfg.storage_id || '')); }).join('') + '</select><span class="hint">' + (arr.length ? '只列出 OpenList 类型的已启用连接；115 自有目录请选择 cloud115 来源类型。' : '尚无已启用的 OpenList 连接，请先在上方“存储连接”中添加。') + '</span></div><div class="field"><label for="v05-src-ol-path">要发现的目录 <small>绝对虚拟路径</small></label><input id="v05-src-ol-path" type="text" maxlength="1024" value="' + esc(cfg.path || '/') + '" placeholder="/movies 或 /音乐"><span class="hint">只读取该目录的直接文件，不递归子目录；请用 / 开头，例如 /incoming/anime。</span></div></div>';
    host.innerHTML = html;
  }
  function decorateSourceForm(src) {
    var d = document.getElementById('src-delivery'); if (!d) return;
    if (!d.querySelector('option[value="transfer"]')) { var o = document.createElement('option'); o.value = 'transfer'; o.textContent = '转存到我的存储（真正上传核验后登记）'; d.appendChild(o); }
    var cfg = (src && src.Config) || {}; d.value = cfg.delivery || 'link';
    var field = d.closest('.field'), host = field && field.parentNode; if (!host) return;
    var box = document.getElementById('v05-transfer-box'); if (!box) { box = document.createElement('div'); box.id = 'v05-transfer-box'; box.style.gridColumn = '1/-1'; host.appendChild(box); }
    renderTransferBox(box, cfg);
    var kindEl = document.getElementById('src-kind'); decorateSourceConfig(kindEl ? kindEl.value : ((src && src.Kind) || ''), cfg, !src);
    syncSourceDelivery();
  }
  function syncSourceDelivery() {
    var d = document.getElementById('src-delivery'), k = document.getElementById('src-kind'); if (!d) return;
    var kind = k ? k.value : '', down = d.querySelector('option[value="download"]');
    if (down) down.disabled = kind === 'openlist';
    if (kind === 'openlist' && d.value === 'download') d.value = 'link';
    var box = document.getElementById('v05-transfer-box'); if (box) { var show = d.value === 'transfer'; box.style.display = show ? '' : 'none'; box.hidden = !show; }
    var p = document.getElementById('v05-src-path'), store = findStore(v('v05-src-storage'));
    if (p) p.placeholder = store && store.Kind === 'cloud115' ? '留空使用连接的默认目录，或填数字目录 ID / U_1_数字' : '绝对虚拟路径，例如 /incoming；留空表示根目录 /';
  }
  function readSourceForm(kind) {
    var out = { values: {}, error: '' }, d = document.getElementById('src-delivery');
    if (d) { if (!/^(link|download|transfer)$/.test(d.value)) { out.error = '不支持的收录方式。'; return out; } out.values.delivery = d.value; }
    if (kind === 'openlist') { var sid = v('v05-src-ol-storage'), path = v('v05-src-ol-path').trim() || '/'; if (!sid) { out.error = '请先添加并启用 OpenList 存储连接，再选择发现目录。'; return out; } if (path.charAt(0) !== '/') { out.error = 'OpenList 发现目录必须是绝对虚拟路径，例如 /movies。'; return out; } out.values.storage_id = sid; out.values.path = path; }
    if (d && d.value === 'transfer') {
      var target = v('v05-src-storage'), store = findStore(target), tp = v('v05-src-path').trim();
      if (!target || !store || !store.Enabled) { out.error = '转存模式必须选择一个已启用的目标存储连接。'; return out; }
      if (store.Kind === 'openlist') { if (tp && tp.charAt(0) !== '/') { out.error = 'OpenList 目标目录必须是以 / 开头的绝对虚拟路径，例如 /incoming；留空表示根目录。'; return out; } }
      else if (store.Kind === 'cloud115' && tp && !/^(?:U_1_)?[0-9]{1,20}$/.test(tp)) { out.error = '115 目标目录请留空（使用连接默认目录），或填写最多 20 位数字目录 ID / U_1_数字。'; return out; }
      if (kind === 'openlist') out.values.target_storage_id = target; else out.values.storage_id = target;
      out.values.retention = v('v05-src-retention') === 'ephemeral' ? 'ephemeral' : 'keep'; out.values.target_path = tp;
    }
    return out;
  }
  function submitTransfer(form) {
    var url = v('v05-tr-url').trim(), title = v('v05-tr-title').trim(), storage = v('v05-tr-storage'), lib = v('v05-tr-library'), path = v('v05-tr-path').trim(), retention = v('v05-tr-retention') === 'ephemeral' ? 'ephemeral' : 'keep', msg = '', store = findStore(storage), u;
    if (!url) msg = '请填写已授权的 http/https 资源地址。'; else { try { u = new URL(url); } catch (_e) {} if (!u || !/^https?:$/.test(u.protocol) || !u.hostname) msg = '请输入有效的 http/https 直链地址。'; else if (u.username || u.password) msg = '不要在资源地址内嵌用户名或密码；请先取得合法授权下载地址。'; }
    if (!msg && (!store || !store.Enabled)) msg = '请选择已启用的目标存储连接。'; if (!msg && !lib) msg = '请选择目标媒体库。';
    if (!msg && store.Kind === 'openlist' && path && path.charAt(0) !== '/') msg = 'OpenList 目标目录必须是绝对路径（/ 开头）；留空表示 /。';
    if (!msg && store.Kind === 'cloud115' && path && !/^(?:U_1_)?[0-9]{1,20}$/.test(path)) msg = '115 目标目录请填数字目录 ID（可 U_1_ 前缀），留空使用连接默认目录。';
    if (msg) { H.toast(msg, 'err'); return; }
    var btn = form.querySelector('button[type="submit"]'), body = { url: url, storage_id: storage, library_id: lib, retention: retention, target_path: path, title: title }; H.setBusy(btn, true);
    H.api('/lumen/admin/transfers', { method: 'POST', body: body }).then(function () { S.trOpen = false; try { form.reset(); } catch (_e) {} H.toast('转存任务已排队：后台将先暂存源字节，再上传核验到目标存储', 'ok'); return H.loadAdmin(H.state().seq); }).catch(function (err) { H.setBusy(btn, false); H.toast(err && err.message ? err.message : String(err), 'err'); });
  }
  function bind() {
    if (bound) return; bound = true;
    document.addEventListener('toggle', function (e) { var id = e.target && e.target.id; if (id === 'v05-storage-add') S.addOpen = !!e.target.open; if (id === 'v05-transfer-add') S.trOpen = !!e.target.open; }, true);
    document.addEventListener('change', function (e) {
      var t = e.target; if (!t || !t.id) return;
      if (t.id === 'v05-storage-kind') { S.formKind = t.value; syncStorageUi(); }
      else if (t.id === 'v05-ol-mode') syncStorageUi();
      else if (t.id === 'src-delivery' || t.id === 'src-kind') syncSourceDelivery();
      else if (t.id === 'v05-src-storage') syncSourceDelivery();
    });
    document.addEventListener('submit', function (e) {
      var f = e.target; if (!f || !f.id) return;
      if (!H || H.state().route.name !== 'admin') return;
      if (f.id === 'v05-storage-form') { e.preventDefault(); submitStorage(f); }
      else if (f.id === 'v05-transfer-form') { e.preventDefault(); submitTransfer(f); }
    });
    document.addEventListener('click', function (e) {
      var btn = e.target && e.target.closest ? e.target.closest('[data-action]') : null; if (!btn || !H || H.state().route.name !== 'admin') return;
      var action = btn.getAttribute('data-action'), id = btn.getAttribute('data-id'), seq = H.state().seq;
      if (action === 'v05-add-storage') { S.editing = null; S.formKind = 'openlist'; S.addOpen = true; H.loadAdmin(seq).then(function () { var el = document.getElementById('v05-storage-add'); if (el) el.scrollIntoView({ block: 'nearest' }); var n = document.getElementById('v05-storage-name'); if (n) n.focus(); }).catch(function () {}); return; }
      if (action === 'v05-cancel-storage') { S.editing = null; S.addOpen = false; H.loadAdmin(seq).catch(function () {}); return; }
      if (action === 'v05-edit-storage') { var edit = findStore(id); if (!edit) return; S.editing = id; S.addOpen = true; S.formKind = edit.Kind; H.loadAdmin(seq).then(function () { var el = document.getElementById('v05-storage-add'); if (el) { el.open = true; el.scrollIntoView({ block: 'nearest' }); } var n = document.getElementById('v05-storage-name'); if (n) { n.focus(); n.select(); } }).catch(function () {}); return; }
      if (action === 'v05-delete-storage') {
        var del = findStore(id); if (!del) return; H.confirmDialog('删除存储连接“' + del.Name + '”？', '仅删除 Lumen 保存的这份连接配置与凭据，不会删除 OpenList、115 或任何云端文件。仍有进行中的转存或未回收的已登记云端临时副本时，Lumen 会拒绝删除；正在用于采集的来源需自行调整。', '删除连接', true).then(function (ok) {
          if (!ok) return; H.setBusy(btn, true); H.api('/lumen/admin/storages/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () { if (S.editing === id) { S.editing = null; S.addOpen = false; } H.toast('存储连接已删除；云端文件未被改动', 'ok'); return H.loadAdmin(seq); }).catch(function (err) { H.setBusy(btn, false); H.toast(err && err.message ? err.message : String(err), 'err'); });
        }); return;
      }
      if (action === 'v05-check-storage') {
        H.setBusy(btn, true); H.api('/lumen/admin/storages/' + encodeURIComponent(id) + '/check', { method: 'POST', body: {} }).then(function (r) { var c = r && r.Check || {}; H.toast('连接校验通过' + (c.Account ? '：' + c.Account : '') + '；此校验不测试上传权限', 'ok'); return H.loadAdmin(seq); }).catch(function (err) { H.toast(err && err.message ? err.message : String(err), 'err'); H.setBusy(btn, false); H.loadAdmin(seq).catch(function () {}); }); return;
      }
      if (action === 'v05-retry-transfer') {
        H.setBusy(btn, true); H.api('/lumen/admin/transfers/' + encodeURIComponent(id) + '/retry', { method: 'POST', body: {} }).then(function () { H.toast('失败任务已重新排队', 'ok'); return H.loadAdmin(seq); }).catch(function (err) { H.setBusy(btn, false); H.toast(err && err.message ? err.message : String(err), 'err'); }); return;
      }
      if (action === 'v05-reclaim-transfer') {
        H.confirmDialog('立即回收这个临时云端副本？', '将通过对应的 OpenList 或 115 官方接口删除 Lumen 为此任务上传并登记的临时云端副本，同时移除虚拟媒体条目、租约与回收账本中的占用。只删除 Lumen 自己创建并核验的远端对象；不会删除上游源文件、同目录其他文件或 keep 对象。删除后原媒体条目将无法继续播放。', '删除临时副本', true).then(function (ok) {
          if (!ok) return; H.setBusy(btn, true); H.api('/lumen/admin/transfers/' + encodeURIComponent(id) + '/reclaim', { method: 'POST', body: {} }).then(function (r) { H.toast('临时云端副本已回收' + (r && r.BytesSaved ? '，释放 ' + fmtBytes(r.BytesSaved) : ''), 'ok'); return H.loadAdmin(seq); }).catch(function (err) { H.setBusy(btn, false); H.toast(err && err.message ? err.message : String(err), 'err'); H.loadAdmin(seq).catch(function () {}); });
        }); return;
      }
      if (action === 'v05-delete-transfer') {
        H.confirmDialog('仅移除这条任务记录？', '此操作只删除 Lumen 的任务历史和遗留的本机 staging 暂存，不会删除任何云端文件，也不会改变已登记的媒体条目或回收归属。若临时副本仍显示占用，请使用“立即回收临时副本”，或继续在播放后由策略自动回收。', '仅移除记录', true).then(function (ok) {
          if (!ok) return; H.setBusy(btn, true); H.api('/lumen/admin/transfers/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () { H.toast('任务记录已移除；云端对象未因此删除', 'ok'); return H.loadAdmin(seq); }).catch(function (err) { H.setBusy(btn, false); H.toast(err && err.message ? err.message : String(err), 'err'); });
        }); return;
      }
    });
  }
  window.LumenAdminV05 = { attach: function (h) { H = h; bind(); }, extraAdmin: extraAdmin, polish: polish, decorateSourceConfig: decorateSourceConfig, decorateSourceForm: decorateSourceForm, readSourceForm: readSourceForm };

})();