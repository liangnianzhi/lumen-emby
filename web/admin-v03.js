(function () {
  'use strict';
  var H = null, bound = false;
  var CHARTS = [['trending_day','今日趋势','both'],['trending_week','本周趋势','both'],['popular','热门','both'],['top_rated','高分','both'],['now_playing','正在上映','movie'],['upcoming','即将上映','movie'],['on_the_air','正在播出','tv'],['airing_today','今日播出','tv']];
  var CHART_LABEL = {}; CHARTS.forEach(function (c) { CHART_LABEL[c[0]] = c[1]; });
  var PROVIDER = { rss:'RSS', atom:'Atom', url:'直链', strm:'STRM 文件', telegram:'Telegram', cloud115:'115 官方', tmdb:'TMDB', direct:'直链' };
  function esc(v) { return H.esc(v == null ? '' : String(v)); }
  function ico(n) { return H.ico(n); }
  function fmtBytes(n) { if (!n) return '0 B'; var u = ['B','KB','MB','GB','TB'], i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024))); return (n / Math.pow(1024, i)).toFixed(i ? 1 : 0) + ' ' + u[i]; }
  function fmtWhen(epoch) { if (!epoch) return '—'; var d = new Date(epoch < 1e12 ? epoch * 1000 : epoch); return d.toLocaleString('zh-CN', { hour12:false }); }
  function chartOptions(media, selected) { return CHARTS.filter(function (c) { return c[2] === 'both' || c[2] === media; }).map(function (c) { return '<option value="' + c[0] + '"' + (c[0] === selected ? ' selected' : '') + '>' + c[1] + '</option>'; }).join(''); }
  function tmdbFields(cfg) {
    cfg = cfg || {}; var media = cfg.media_type === 'tv' ? 'tv' : 'movie', chart = cfg.chart || 'popular', pages = cfg.pages || 1;
    return '<div class="info-box"><b>仅元数据目录，不产生影视资源。</b> 通过 TMDB 官方 API 缓存官方榜单的片名、简介、评分与图片链接；Lumen 不把榜单条目伪装成已入库影片，也不自动下载或抓取资源。请先在上方「TMDB 目录设置」填写 API Key。</div>' +
      '<div class="form-cols"><div class="field"><label for="src-tmdb-type">目录类型</label><select id="src-tmdb-type"><option value="movie"' + (media === 'movie' ? ' selected' : '') + '>电影</option><option value="tv"' + (media === 'tv' ? ' selected' : '') + '>剧集</option></select></div>' +
      '<div class="field"><label for="src-tmdb-chart">官方榜单</label><select id="src-tmdb-chart">' + chartOptions(media, chart) + '</select></div></div>' +
      '<div class="field"><label for="src-tmdb-pages">抓取页数 <small>1–3 页</small></label><input id="src-tmdb-pages" type="number" min="1" max="3" step="1" required value="' + esc(pages) + '"><span class="hint">每页约 20 条，按官方接口逐页获取并更新本地缓存；建议先用 1 页。</span></div>';
  }
  function syncTmdbCharts() {
    var t = document.getElementById('src-tmdb-type'), c = document.getElementById('src-tmdb-chart'); if (!t || !c) return;
    var old = c.value; c.innerHTML = chartOptions(t.value, old); if (c.options.length && c.value !== old) c.value = 'popular';
  }
  function summary(s) {
    var c = s.Config || {}; if (s.Kind === 'tmdb') return ((c.media_type === 'tv' ? '剧集' : '电影') + ' · ' + (CHART_LABEL[c.chart] || c.chart || '') + ' · ' + (c.pages || 1) + ' 页 · 仅缓存元数据');
    var how = c.delivery === 'download' ? '下载文件入库' : '登记链接 · 按需播放 · 不落盘媒体';
    if (s.Kind === 'rss' || s.Kind === 'atom') return String(c.url || '尚未填写订阅地址') + ' · ' + how;
    if (s.Kind === 'url') return String(c.url || '尚未填写直链') + ' · ' + how;
    if (s.Kind === 'telegram') return '频道 ' + String(c.chat_id || '—') + ' · ' + how;
    if (s.Kind === 'cloud115') return '官方开放接口 · 目录 ' + String(c.folder_id || '0') + ' · ' + how;
    return how;
  }
  function catalogHtml(a) {
    var entries = a.Catalog || [], s = a.Settings || {};
    var h = '<section class="admin-section" id="catalog-section"><div class="section-head"><div><h2 class="section-title">' + ico('film') + 'TMDB 官方目录与归因<span class="section-note" style="font-weight:400;margin-left:7px">已缓存 ' + entries.length + ' 条元数据</span></h2><p class="section-note" style="margin:3px 0 0">目录订阅只帮助发现和整理想看的内容，不会让片单里的条目凭空获得资源。链接来源命中目录时仅用于补齐元数据。</p></div><div class="actions"><button class="btn btn-primary btn-sm" data-action="add-source" data-kind="tmdb">' + ico('plus') + '添加目录订阅</button>' + (entries.length ? '<button class="btn btn-outline btn-sm" data-action="clear-catalog">' + ico('trash') + '清空榜单缓存</button>' : '') + '</div></div>';
    h += '<div class="tmdb-attribution panel"><a href="https://www.themoviedb.org/" target="_blank" rel="noopener noreferrer"><img src="https://upload.wikimedia.org/wikipedia/commons/8/89/Tmdb.new.logo.svg" alt="TMDB 官方标识" width="116" height="52" referrerpolicy="no-referrer"></a><div><p lang="en">This product uses the TMDB API but is not endorsed or certified by TMDB.</p><p>本产品使用 TMDB API，但未获 TMDB 认可或认证。图片与榜单数据来自 <a href="https://www.themoviedb.org/" target="_blank" rel="noopener noreferrer">themoviedb.org</a>。' + (s.TmdbApiKeyConfigured ? '已配置 API Key' : '尚未配置 API Key：请先到页面下方填写') + '。</p></div></div>';
    if (!entries.length) h += '<div class="panel"><div class="panel-empty">还没有缓存榜单。配置 TMDB API Key 后，添加一个目录订阅并点击「立即检查」；结果会以只读卡片显示在这里，原图链接可直接加载。</div></div>';
    else {
      h += '<div class="catalog-grid">'; entries.slice(0, 30).forEach(function (e) {
        h += '<article class="catalog-card"><a class="catalog-poster" href="https://www.themoviedb.org/' + (e.MediaType === 'tv' ? 'tv' : 'movie') + '/' + esc(e.TmdbId) + '" target="_blank" rel="noopener noreferrer">' + (e.PosterUrl ? '<img loading="lazy" src="' + esc(e.PosterUrl) + '" alt="">' : '<span>' + ico('film') + '</span>') + '</a><div class="catalog-copy"><strong title="' + esc(e.Title) + '">' + esc(e.Title) + '</strong><small>' + (e.Year || '年份未知') + ' · ' + (e.MediaType === 'tv' ? '剧集' : '电影') + (e.Rating ? ' · ★ ' + Number(e.Rating).toFixed(1) : '') + '</small><p>' + esc(e.Overview || '暂无简介') + '</p></div></article>';
      }); h += '</div>';
      if (entries.length > 30) h += '<p class="admin-note">页面展示最近缓存的前 30 条，共 ' + entries.length + ' 条；可继续添加不同榜单的订阅。</p>';
    }
    return h + '</section>';
  }
  function linksHtml(a) {
    var links = a.Links || [], counts = a.LinkCounts || {}, libs = (a.Libraries || []);
    var h = '<section class="admin-section" id="links-section"><div class="section-head"><div><h2 class="section-title">' + ico('link') + '链接索引<span class="section-note" style="font-weight:400;margin-left:7px">虚拟条目 ' + esc(counts.Items == null ? links.length : counts.Items) + ' 条 · 内部目标 ' + esc(counts.Targets == null ? '—' : counts.Targets) + ' 个</span></h2><p class="section-note" style="margin:3px 0 0">链接模式下播放地址由 Lumen 按需代理转发，数据库只存索引、元数据与少量文本字幕；不落盘媒体文件。</p></div></div><div class="panel">';
    if (!links.length) h += '<div class="panel-empty">还没有链接条目。添加 RSS、直链、Telegram 或 115 来源时保持「仅登记链接」模式即可；也可以在本地电影/音乐库里放入指向 http(s) 媒体的 .strm 小文件后扫描。</div>';
    else links.forEach(function (l) {
      var lp = (a.LibraryNames || {})[l.LibraryId] || '';
      h += '<div class="panel-row"><div class="row-icon">' + ico('link') + '</div><div class="row-main"><div class="row-title">' + esc(l.Title) + '<span class="badge blue">' + esc(PROVIDER[l.Provider] || l.Provider || '链接') + '</span><span class="badge ' + (l.Ready ? 'teal' : 'red') + '">' + (l.Ready ? '索引正常' : '目标缺失') + '</span>' + (l.HasRemoteImage ? '<span class="badge">远端海报</span>' : '') + '</div><div class="row-sub">' + (l.Year ? l.Year + ' 年 · ' : '') + (l.ItemType === 'Audio' ? '音频' : l.ItemType === 'Episode' ? '剧集单集' : '视频') + (l.SizeBytes ? ' · ' + fmtBytes(l.SizeBytes) : '') + ' · 登记于 ' + fmtWhen(l.CreatedAt) + '</div></div><div class="row-actions"><button class="btn btn-outline btn-sm" data-action="open-link" data-id="' + esc(l.ItemId) + '">' + ico('play') + '详情与播放</button><button class="icon-btn" data-action="delete-link" data-id="' + esc(l.ItemId) + '" aria-label="移除链接条目" title="移除索引入口">' + ico('trash') + '</button></div></div>';
    });
    return h + '</div><p class="admin-note">移除链接条目只清理 Lumen 的索引与观看记录，不会删除上游文件、采集来源、已拉取的字幕文本或去重记录。字幕任务的「已保存」路径对虚拟条目位于数据目录的 subtitles 文件夹。</p></section>';
  }
  function tmdbSettings(a) {
    var s = a.Settings || {};
    return '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + ico('key') + 'TMDB 目录设置</h2><p class="section-note" style="margin:3px 0 0">使用你自己的 TMDB API Key 访问官方 v3 接口。Key 只写不读；更换 API 基础地址会自动清除旧 Key，需在本页重新填写。</p></div></div><form id="tmdb-form" class="admin-grid" autocomplete="off"><div class="panel settings-box" style="grid-column:1/-1"><div class="form-cols"><div class="field"><label for="set-tmdb-key">TMDB API Key <small>' + (s.TmdbApiKeyConfigured ? '已配置' : '未配置') + '</small></label><input id="set-tmdb-key" type="password" autocomplete="new-password" placeholder="' + (s.TmdbApiKeyConfigured ? '已保存，留空保持不变' : '粘贴你的 TMDB v3 API Key') + '"><span class="hint">在 themoviedb.org 账号设置的 API 页面申请；密钥不会回显到浏览器或写入日志。</span></div><div class="field"><label for="set-tmdb-base">API 基础地址 <small>可选</small></label><input id="set-tmdb-base" type="text" value="' + esc(s.TmdbApiBase || '') + '" placeholder="https://api.themoviedb.org/3"><span class="hint">留空恢复官方地址。仅在你信任对应服务时填写自建兼容代理；更改会清除旧 Key。</span></div></div><div class="form-cols"><div class="field"><label for="set-tmdb-lang">元数据语言</label><input id="set-tmdb-lang" type="text" value="' + esc(s.TmdbLanguage || 'zh-CN') + '" placeholder="zh-CN"><span class="hint">如 zh-CN、zh-TW、en-US；留空恢复 zh-CN。</span></div><div class="field"><label for="set-tmdb-region">地区 <small>可选</small></label><input id="set-tmdb-region" type="text" value="' + esc(s.TmdbRegion || '') + '" placeholder="CN"><span class="hint">用于上映时间等地区参数，可留空。</span></div></div><div class="field"><label for="set-tmdb-image">图片基础地址 <small>可选</small></label><input id="set-tmdb-image" type="text" value="' + esc(s.TmdbImageBase || '') + '" placeholder="https://image.tmdb.org/t/p"><span class="hint">仅缓存官方图片 URL；浏览器的榜单海报与 Emby 图片路由重定向直接使用远端图片，不在本机落盘。</span></div><div class="actions" style="margin-top:16px"><button class="btn btn-primary" type="submit">' + ico('check') + '保存 TMDB 设置</button>' + (s.TmdbApiKeyConfigured ? '<button class="btn btn-outline" type="button" data-action="clear-tmdb">' + ico('trash') + '清除 TMDB 设置与 Key</button>' : '') + '</div></div></form></section>';
  }
  function extraAdmin(o, a) { a = a || {}; return linksHtml(a) + catalogHtml(a) + tmdbSettings(a); }
  function polish() {
    var libs = ((H.state().overview || {}).Libraries) || [];
    libs.forEach(function (l) {
      if (l.CollectionType !== 'mixed') return;
      var id = String(l.Id || '').replace(/[^a-zA-Z0-9_-]/g, ''); if (!id) return;
      var btn = document.querySelector('#view button[data-action="scan-lib"][data-id="' + id + '"]'); if (!btn) return;
      var row = btn.closest('.panel-row'); btn.remove();
      var sub = row && row.querySelector('.row-sub'); if (sub) sub.textContent = '纯链接库无需扫描本地目录 · 链接由来源登记';
    });
  }
  function request(action, btn, method, path, body, loading, okText) {
    if (btn) H.setBusy(btn, true); return H.api(path, { method: method, body: body }).then(function (r) { H.toast(typeof okText === 'function' ? okText(r || {}) : okText, 'ok'); return H.loadAdmin(H.state().seq).catch(function () {}); }).catch(function (e) { if (btn) H.setBusy(btn, false); H.toast(e.message || '操作失败', 'err'); });
  }
  function bind() {
    if (bound) return; bound = true;
    document.addEventListener('click', function (e) {
      var btn = e.target.closest ? e.target.closest('[data-action]') : null; if (!btn) return; var action = btn.getAttribute('data-action'), id = btn.getAttribute('data-id');
      if (action === 'open-link') { e.preventDefault(); H.openDetail(id); return; }
      if (action === 'delete-link') { e.preventDefault(); var link = ((H.state().auto || {}).Links || []).filter(function (x) { return x.ItemId === id; })[0]; if (!link) return; H.confirmDialog('移除链接条目', '确定从 Lumen 移除「' + esc(link.Title) + '」的链接索引吗？不会删除上游文件或采集来源，去重记录保留以防重复登记。', '移除链接', true).then(function (ok) { if (!ok) return; request(action, btn, 'DELETE', '/lumen/admin/links/' + encodeURIComponent(id), undefined, true, '链接条目已移除，上游文件未受影响'); }); return; }
      if (action === 'clear-catalog') { e.preventDefault(); H.confirmDialog('清空榜单缓存', '仅清除 Lumen 数据库中的 TMDB 榜单元数据缓存，不会删除目录订阅、API Key 或任何媒体。下次检查订阅时会重新拉取。', '清空缓存', true).then(function (ok) { if (!ok) return; request(action, btn, 'POST', '/lumen/admin/catalog', undefined, true, function (r) { return '已清除 ' + (r.Removed || 0) + ' 条榜单缓存'; }); }); return; }
      if (action === 'clear-tmdb') { e.preventDefault(); H.confirmDialog('清除 TMDB 设置', '将移除保存在本机的 TMDB API Key、API/图片基础地址、语言和地区设置。已缓存的榜单可单独清除。', '清除设置', true).then(function (ok) { if (!ok) return; request(action, btn, 'PUT', '/lumen/admin/settings', { clear_tmdb: true }, true, 'TMDB 设置与 API Key 已清除'); }); return; }
    });
    document.addEventListener('submit', function (e) {
      if (!e.target || e.target.id !== 'tmdb-form') return; e.preventDefault(); var btn = e.target.querySelector('button[type=submit]'), body = { tmdb_language: document.getElementById('set-tmdb-lang').value.trim(), tmdb_region: document.getElementById('set-tmdb-region').value.trim(), tmdb_api_base: document.getElementById('set-tmdb-base').value.trim(), tmdb_image_base: document.getElementById('set-tmdb-image').value.trim() }, key = document.getElementById('set-tmdb-key').value.trim(); if (key) body.tmdb_api_key = key; request('save-tmdb', btn, 'PUT', '/lumen/admin/settings', body, true, 'TMDB 目录设置已保存');
    });
    document.addEventListener('change', function (e) { if (!e.target) return; if (e.target.id === 'src-tmdb-type') syncTmdbCharts(); if (e.target.id === 'lib-type') { var box = document.getElementById('lib-paths-field'), ta = document.getElementById('lib-paths'); if (box && ta) { var mixed = e.target.value === 'mixed'; box.hidden = mixed; ta.required = !mixed; } } });
  }
  function attach(h) { H = h; bind(); }
  window.LumenAdminV03 = { attach: attach, extraAdmin: extraAdmin, tmdbFields: tmdbFields, summary: summary, syncTmdbCharts: syncTmdbCharts, polish: polish };
})();
