/* Lumen v0.4 — 观影后回收账本与内置 Subsonic 音乐网关（纯展示与设置，无外部依赖）。 */
(function () {
  'use strict';
  var H = null, bound = false;
  var LEASE_STATE = { playing:'播放中', active:'活跃', grace:'等待回收', paused:'已暂停', reclaimed:'已回收', missing:'源文件已不存在' };
  var RES_STATE = { active:'占用中', reclaimed:'已回收', missing:'已不存在' };
  var RES_KIND = { media:"下载媒体", subtitle:"字幕文件" };
  var RES_ORIGIN = { download:'Lumen 新下载', subtitle_provider:'Lumen 字幕提供方' };
  function esc(v) { return H.esc(v == null ? '' : String(v)); }
  function ico(n) { return H.ico(n); }
  function fmtBytes(n) { n = Number(n) || 0; if (!n) return '0 B'; var u = ['B','KB','MB','GB','TB'], i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024))); return (n / Math.pow(1024, i)).toFixed(i ? 1 : 0) + ' ' + u[i]; }
  function fmtWhen(epoch) { if (!epoch) return '—'; var d = new Date(Number(epoch) * 1000); return isNaN(d.getTime()) ? '—' : d.toLocaleString('zh-CN', { hour12:false }); }
  function fmtSecs(n) { n = Number(n) || 0; if (n >= 3600 && n % 3600 === 0) return (n / 3600) + ' 小时'; if (n >= 60 && n % 60 === 0) return (n / 60) + ' 分钟'; return n + ' 秒'; }
  function badgeFor(map, state, cls) { return '<span class="badge ' + cls + '">' + esc(map[state] || state || '未知') + '</span>'; }
  function lifecycleHtml(a) {
    var lc = a.Lifecycle || {}, p = lc.Policy || {}, t = lc.Totals || {}, leases = lc.Leases || [], res = lc.Resources || [];
    var h = '<section class="admin-section" id="lifecycle-section"><div class="section-head"><div><h2 class="section-title">' + ico('clock') + '无感观影 · 回收账本<span class="section-note" style="font-weight:400;margin-left:7px">合作式租约 · 仅回收 Lumen 自己新建且已登记的本地文件</span></h2><p class="section-note" style="margin:3px 0 0">看时按需流式，停止播放并超过宽限期后，由 Lumen 清理它自己创建的临时媒体和字幕副本。链接播放不落盘；既有本地媒体和上游云文件不在回收范围内。</p></div><div class="actions"><button class="btn btn-outline btn-sm" data-action="lifecycle-sweep">' + ico('refresh') + '立即检查可回收资源</button></div></div>';
    h += '<div class="stats-grid"><div class="stat-card"><div class="stat-label">' + ico('play') + '正在播放</div><div class="stat-value">' + esc(t.Active == null ? 0 : t.Active) + '</div><div class="stat-note">有效播放租约正在续期</div></div><div class="stat-card"><div class="stat-label">' + ico('clock') + '等待回收</div><div class="stat-value">' + esc(t.WaitingGrace == null ? 0 : t.WaitingGrace) + '</div><div class="stat-note">已停止，等待宽限期结束</div></div><div class="stat-card"><div class="stat-label">' + ico('check') + '已回收条目</div><div class="stat-value">' + esc(t.Reclaimed == null ? 0 : t.Reclaimed) + '</div><div class="stat-note">账本累计 ' + esc(t.Leases == null ? 0 : t.Leases) + ' 条租约</div></div><div class="stat-card"><div class="stat-label">' + ico('trash') + '累计释放本地空间</div><div class="stat-value">' + esc(fmtBytes(t.BytesSaved)) + '</div><div class="stat-note">当前占用 ' + esc(fmtBytes(t.ReclaimableBytes)) + ' · ' + esc(t.OwnedResources == null ? 0 : t.OwnedResources) + ' 个在账资源</div></div></div>';
    h += '<form id="lifecycle-form" class="admin-grid" autocomplete="off"><div class="panel settings-box" style="grid-column:1/-1"><h3>回收策略 <span class="badge ' + (p.Enabled ? 'teal' : 'gray') + '">' + (p.Enabled ? '租约总开关已开启' : '租约总开关已关闭') + '</span>' + (p.ReclaimDownloads ? '<span class="badge blue">回收下载媒体</span>' : '') + (p.ReclaimSubtitles ? '<span class="badge purple">回收字幕副本</span>' : '') + '</h3><p class="desc">每两秒协作检查一次。只有保存策略时对应回收开关已打开，之后新完成的 Lumen 下载媒体或新保存的第三方字幕才会登记；修改开关不会追溯取得既有文件的所有权。</p>';
    h += '<div class="info-box"><b>默认保护你的文件：</b>总开关默认开启，但「回收下载媒体」和「回收字幕副本」默认都不勾选。未勾选时只是记录观看租约，不删除任何文件。字幕回收仅针对 Lumen 字幕提供方保存的 SRT 文本，不会清理原视频自带的字幕。</div>';
    h += '<div class="form-grid"><label class="check"><input id="set-life-enabled" type="checkbox"' + (p.Enabled ? ' checked' : '') + '><span>启用播放租约与回收引擎（关闭后暂停新的播放租约与自动回收）</span></label><label class="check"><input id="set-life-downloads" type="checkbox"' + (p.ReclaimDownloads ? ' checked' : '') + '><span>停止观看并过期后，回收由 Lumen 新下载并登记入库的媒体文件</span></label><label class="check"><input id="set-life-subtitles" type="checkbox"' + (p.ReclaimSubtitles ? ' checked' : '') + '><span>过期后，回收由 Lumen 字幕提供方新保存并登记的本地 SRT 字幕副本</span></label></div>';
    h += '<div class="form-cols" style="margin-top:15px"><div class="field"><label for="set-life-grace">停止播放后的宽限期 <small>秒 · 0–604800</small></label><input id="set-life-grace" type="number" min="0" max="604800" step="1" required value="' + esc(p.GraceSeconds == null ? 1800 : p.GraceSeconds) + '"><span class="hint">收到 Emby「停止播放」后至少保留这么久（当前 ' + esc(fmtSecs(p.GraceSeconds == null ? 1800 : p.GraceSeconds)) + '），给进度同步与临时离开留出余地。</span></div><div class="field"><label for="set-life-idle">无停止通知时的空闲兜底 <small>秒 · 0–604800</small></label><input id="set-life-idle" type="number" min="0" max="604800" step="1" required value="' + esc(p.IdleSeconds == null ? 7200 : p.IdleSeconds) + '"><span class="hint">若客户端未发送停止事件，流式访问停止并空闲超过此时长（当前 ' + esc(fmtSecs(p.IdleSeconds == null ? 7200 : p.IdleSeconds)) + '）可回收；仍在播放时不回收。</span></div></div>';
    h += '<div class="actions" style="margin-top:16px"><button class="btn btn-primary" type="submit">' + ico('check') + '保存回收策略</button></div></div></form>';
    h += '<div class="subhead" style="margin-top:20px"><h3>' + ico('clock') + '观看租约 <small>最近 ' + leases.length + ' 条 · 只展示租约，不把播放行为写入媒体库</small></h3></div><div class="panel"><div class="jobs-wrap">';
    if (!leases.length) h += '<div class="panel-empty">还没有观看租约。通过 Emby 播放或获取媒体字节时，这里会显示活跃、等待宽限或已回收的条目。</div>';
    else leases.forEach(function (x) {
      var st = String(x.State || ''); var cls = st === 'playing' || st === 'active' ? 'teal' : st === 'grace' ? 'blue' : st === 'reclaimed' ? 'gray' : 'red';
      h += '<div class="panel-row"><div class="row-icon">' + ico('play') + '</div><div class="row-main"><div class="row-title">' + esc(x.Title || '未命名条目') + badgeFor(LEASE_STATE, st, cls) + '<span class="badge gray">' + (x.Origin === 'link' ? '虚拟链接' : '本地扫描') + '</span></div><div class="row-sub">访问 ' + esc(x.AccessCount == null ? 0 : x.AccessCount) + ' 次 · 回收 ' + esc(x.ReclaimCount == null ? 0 : x.ReclaimCount) + ' 次 · 已释放 ' + esc(fmtBytes(x.BytesSaved)) + ' · 最近活动 ' + esc(fmtWhen(x.LastAccess)) + (x.StoppedAt ? ' · 停止于 ' + esc(fmtWhen(x.StoppedAt)) : '') + '</div><div class="paths">条目 <span class="mono">' + esc(String(x.ItemId || '').slice(0, 16)) + '</span></div></div></div>';
    });
    h += '</div></div>';
    h += '<div class="subhead" style="margin-top:20px"><h3>' + ico('trash') + '资源账本 <small>最近 ' + res.length + ' 条 · 仅列出经过明确授权登记的本地自有副本</small></h3></div><div class="panel"><div class="jobs-wrap">';
    if (!res.length) h += '<div class="panel-empty">账本为空：没有由 Lumen 新下载并登记为可回收的媒体或字幕。回收功能默认不会接管你原有文件夹中的文件。</div>';
    else res.forEach(function (x) {
      var st = String(x.State || ''); h += '<div class="panel-row"><div class="row-icon ' + (x.Kind === 'subtitle' ? 'music' : '') + '">' + ico(x.Kind === 'subtitle' ? 'subtitles' : 'download') + '</div><div class="row-main"><div class="row-title">' + esc(RES_KIND[x.Kind] || x.Kind || '资源') + badgeFor(RES_STATE, st, st === 'active' ? 'teal' : st === 'reclaimed' ? 'gray' : 'red') + '<span class="badge gray">' + esc(RES_ORIGIN[x.Origin] || x.Origin || '未知来源') + '</span><span class="badge">' + esc(fmtBytes(x.SizeBytes)) + '</span></div><div class="row-sub">归属条目 <span class="mono">' + esc(String(x.ItemId || '').slice(0, 16)) + '</span> · 登记于 ' + esc(fmtWhen(x.CreatedAt)) + (x.ReclaimedAt ? ' · 回收于 ' + esc(fmtWhen(x.ReclaimedAt)) : '') + '</div><div class="paths">' + ico('folder') + ' ' + esc(x.Path || '') + '</div></div></div>';
    });
    h += '</div></div><div class="admin-note">回收边界：链接虚拟条目没有本地媒体副本，不需要回收；上游网盘或 HTTP 文件永远不会被删除，云端配额由上游管理。账本只移除 Lumen 自己写入且仍符合登记路径的普通文件；删除本地字幕副本后会清理 Lumen 的对应字幕引用，本地已扫描视频若仍存在则保留其媒体库索引。停止通知丢失时会用空闲兜底判断，结果取决于客户端的播放事件是否及时。账本与任务历史留在本机 SQLite；不是安全审计或数字版权管理。</div></section>';
    return h;
  }
  function subsonicHtml(a) {
    var s = a.Settings || {}, on = !!s.SubsonicEnabled;
    var h = '<section class="admin-section" id="subsonic-section"><div class="section-head"><div><h2 class="section-title">' + ico('music') + 'Subsonic / OpenSubsonic 音乐网关<span style="font-weight:400;margin-left:7px" class="badge ' + (on ? 'teal' : 'gray') + '">' + (on ? '已启用' : '默认关闭') + '</span></h2><p class="section-note" style="margin:3px 0 0">在同一个 Lumen 进程里，把已入库音乐、专辑、歌手与收藏/播放记录通过 Subsonic 兼容 REST 接口提供给支持的第三方音乐客户端；不需要另装 Navidrome 服务。</p></div></div>';
    h += '<div class="info-box"><b>连接方式：</b>客户端服务器地址填 Lumen 的主地址（例如 <span class="mono">http://局域网IP:8096</span> 或本机 <span class="mono">http://127.0.0.1:8096</span>），认证方式选用户名密码或经典密码。接口位于 <span class="mono">/rest/{方法}.view</span>，默认返回 Subsonic XML，支持 <span class="mono">f=json</span>。提供 ping、音乐目录、专辑/歌手/歌曲、搜索、随机、封面、音频流与下载、star/unstar、scrobble 及 OpenSubsonic 扩展信息；不提供转码、点唱机或播客。</div>';
    h += '<form id="subsonic-form" class="admin-grid" autocomplete="off"><div class="panel settings-box" style="grid-column:1/-1"><h3>音乐协议与登录凭据</h3><p class="desc">与 Emby 侧的媒体库和观看历史共享同一份本地音乐索引。密码只写不读，保存后不回显；未配置密码时不会启用成功登录。</p><div class="form-grid"><label class="check"><input id="set-subsonic-enabled" type="checkbox"' + (on ? ' checked' : '') + '><span>启用内置 Subsonic 兼容音乐接口</span></label><div class="form-cols"><div class="field"><label for="set-subsonic-user">音乐协议用户名</label><input id="set-subsonic-user" type="text" maxlength="128" autocomplete="off" value="' + esc(s.SubsonicUsername || '') + '" placeholder="留空使用 Lumen 本机显示名"><span class="hint">部分客户端会记住此前成功的用户名；修改后请在客户端同步更新。</span></div><div class="field"><label for="set-subsonic-pass">音乐协议密码 <small>' + (s.SubsonicPasswordConfigured ? '已配置' : '未设置') + '</small></label><input id="set-subsonic-pass" type="password" maxlength="256" autocomplete="new-password" placeholder="' + (s.SubsonicPasswordConfigured ? '已保存，留空保持不变' : '设置仅用于该音乐客户端的登录密码') + '"><span class="hint">留空保存不会清掉已保存的密码；请为音乐客户端设置独立强密码，不要复用其他账号密码。</span></div></div></div><div class="actions" style="margin-top:16px"><button class="btn btn-primary" type="submit">' + ico('check') + '保存音乐网关设置</button>' + (s.SubsonicPasswordConfigured || on ? '<button class="btn btn-outline" type="button" data-action="clear-subsonic">' + ico('trash') + '清除凭据并停用</button>' : '') + '</div><p class="desc" style="margin:14px 0 0">Lumen 默认采用局域网开放模式。启用音乐接口后，任何能访问本服务端口的客户端都可以尝试登录，因此请仅在可信局域网使用并设置强密码。兼容性：协议级自动化测试已验证经典/现代认证、目录、统计与流式播放；没有逐一实联所有第三方客户端，个别客户端可能有自己的扩展要求。</p></div></form></section>';
    return h;
  }
  function extraAdmin(o, a) { a = a || {}; return lifecycleHtml(a) + subsonicHtml(a); }
  function polish() { /* 占用预留：app.js 渲染后调用，无需修补其他段落。 */ }
  function saveSettings(btn, body, okText) {
    if (btn) H.setBusy(btn, true);
    return H.api('/lumen/admin/settings', { method: 'PUT', body: body }).then(function () { H.toast(okText, 'ok'); return H.loadAdmin(H.state().seq).catch(function () {}); }).catch(function (e) { if (btn) H.setBusy(btn, false); H.toast((e && e.message) || '操作失败', 'err'); });
  }
  function bind() {
    if (bound) return; bound = true;
    document.addEventListener('click', function (e) {
      var btn = e.target.closest ? e.target.closest('[data-action]') : null; if (!btn) return; var action = btn.getAttribute('data-action');
      if (action === 'lifecycle-sweep') { e.preventDefault(); H.setBusy(btn, true); H.api('/lumen/admin/lifecycle/sweep', { method: 'POST' }).then(function (r) { r = r || {}; var errors = r.Errors || []; H.toast('检查完成：回收 ' + (r.Reclaimed || 0) + ' 个条目，释放 ' + fmtBytes(r.BytesSaved) + (errors.length ? '；' + errors.length + ' 项提醒：' + errors.join('；') : ''), errors.length ? 'err' : 'ok'); return H.loadAdmin(H.state().seq).catch(function () {}); }).catch(function (err) { H.setBusy(btn, false); H.toast((err && err.message) || '检查失败', 'err'); }); return; }
      if (action === 'clear-subsonic') { e.preventDefault(); H.confirmDialog('清除音乐网关凭据', '将清除本机保存的 Subsonic 用户名和密码，并停用内置音乐接口。不会影响媒体库、歌曲、收藏记录或其他 Emby 设置。确定继续吗？', '清除并停用', true).then(function (ok) { if (!ok) return; return H.api('/lumen/admin/settings', { method: 'PUT', body: { clear_subsonic: true, subsonic_enabled: false } }).then(function () { H.toast('Subsonic 凭据已清除，音乐接口已停用', 'ok'); return H.loadAdmin(H.state().seq).catch(function () {}); }).catch(function (err) { H.toast((err && err.message) || '清除失败', 'err'); }); }); return; }
    });
    document.addEventListener('submit', function (e) {
      var form = e.target; if (!form || !form.id) return;
      if (form.id === 'lifecycle-form') {
        e.preventDefault(); var btn = form.querySelector('button[type=submit]'); var rawGrace = String(document.getElementById('set-life-grace').value || '').trim(), rawIdle = String(document.getElementById('set-life-idle').value || '').trim();
        if (!/^\d+$/.test(rawGrace) || !/^\d+$/.test(rawIdle) || Number(rawGrace) > 604800 || Number(rawIdle) > 604800) { H.toast('宽限期与空闲兜底必须为 0 到 604800 之间的整数秒。', 'err'); return; }
        var body = { lifecycle_enabled: !!document.getElementById('set-life-enabled').checked, lifecycle_reclaim_downloads: !!document.getElementById('set-life-downloads').checked, lifecycle_reclaim_subtitles: !!document.getElementById('set-life-subtitles').checked, lifecycle_grace_secs: Number(rawGrace), lifecycle_idle_secs: Number(rawIdle) };
        saveSettings(btn, body, '回收策略已保存；只对保存后完成并登记的相应资源生效'); return;
      }
      if (form.id === 'subsonic-form') {
        e.preventDefault(); var b2 = form.querySelector('button[type=submit]'); var body2 = { subsonic_enabled: !!document.getElementById('set-subsonic-enabled').checked, subsonic_username: String(document.getElementById('set-subsonic-user').value || '').trim() }; var pw = document.getElementById('set-subsonic-pass').value; if (pw) body2.subsonic_password = pw; saveSettings(b2, body2, body2.subsonic_enabled ? '音乐网关设置已保存' : '音乐网关设置已保存（当前未启用）'); return;
      }
    });
  }
  function attach(h) { H = h; bind(); }
  window.LumenAdminV04 = { attach: attach, extraAdmin: extraAdmin, polish: polish };
})();
