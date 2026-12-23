/* Lumen v0.3 前端：零依赖、免登录、纯中文。 */
(function () {
  'use strict';
  var ICONS = {
    home: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V21h14V9.5M9 21v-6h6v6"/>',
    film: '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M7 4v16M17 4v16M3 9h4M17 9h4M3 15h4M17 15h4"/>',
    tv: '<rect x="3" y="6" width="18" height="13" rx="2.5"/><path d="m8 2.5 4 3.5 4-3.5M8 22h8"/>',
    music: '<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>',
    sliders: '<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>',
    menu: '<path d="M4 6h16M4 12h16M4 18h16"/>',
    close: '<path d="m6 6 12 12M18 6 6 18"/>',
    play: '<path d="m8 5 11 7-11 7Z" fill="currentColor" stroke="none"/>',
    back: '<path d="M19 12H5m7-7-7 7 7 7"/>',
    refresh: '<path d="M20 7v5h-5M4 17v-5h5"/><path d="M6.1 8a7 7 0 0 1 11.5-1L20 12M4 12l2.4 5a7 7 0 0 0 11.5-1"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    edit: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4Z"/>',
    trash: '<path d="M3 6h18M8 6V4h8v2M19 6l-1 15H6L5 6M10 11v5M14 11v5"/>',
    heart: '<path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21l8.8-8.6a5.5 5.5 0 0 0 0-7.8Z"/>',
    check: '<path d="m5 12 4.5 4.5L19 6.5"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>',
    cloud: '<path d="M17.5 19H7a5 5 0 0 1-.9-9.9A7 7 0 0 1 19.7 11 4 4 0 0 1 17.5 19Z"/><path d="M12 12v6m-3-3 3 3 3-3"/>',
    rss: '<path d="M4 11a9 9 0 0 1 9 9M4 4a16 16 0 0 1 16 16"/><circle cx="5" cy="19" r="1.3" fill="currentColor"/>',
    send: '<path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/>',
    link: '<path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7"/><path d="M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"/>',
    alert: '<path d="M10.3 3.8 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.8a2 2 0 0 0-3.4 0Z"/><path d="M12 9v4M12 17h.01"/>',
    download: '<path d="M12 3v12m-5-5 5 5 5-5M4 21h16"/>',
    subtitles: '<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M7 14h4M14 14h3M7 10h3M13 10h4"/>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/>',
    library: '<path d="M4 3h5v18H4zM11 3h4v18h-4zM17 4l3-.8L22.5 20 19 21z"/>',
    shield: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z"/><path d="m9 12 2 2 4-4"/>',
    zap: '<path d="M13 2 3 14h9l-1 8 10-12h-9l1-8Z"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7h.01"/>',
    key: '<circle cx="7.5" cy="15.5" r="4.5"/><path d="m10.5 12.5 9-9M16 7l3 3M13 10l2 2"/>'
  };
  function ico(name) { return '<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + (ICONS[name] || ICONS.info) + '</svg>'; }
  function $(s) { return document.querySelector(s); }
  function esc(v) { return String(v == null ? '' : v).replace(/[&<>"']/g, function (c) { return {'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]; }); }
  var state = { overview: null, auto: null, user: null, route: { name: 'home' }, seq: 0, detailSeq: 0, detailItem: null, detailChildren: [], player: null, modalResolve: null, adminTimer: null, toastTimer: null, refreshing: false };

  function api(path, opts) {
    opts = opts || {};
    var init = { method: opts.method || 'GET', headers: {} };
    if (opts.body !== undefined) { init.headers['Content-Type'] = 'application/json'; init.body = JSON.stringify(opts.body); }
    return fetch('/emby' + path, init).then(function (res) {
      if (res.status === 204) return null;
      return res.text().then(function (text) {
        var data = null;
        if (text) { try { data = JSON.parse(text); } catch (e) { data = null; } }
        if (!res.ok) {
          var msg = data && (data.Error || data.error || data.message || data.Message);
          var err = new Error(msg ? String(msg) : '请求未成功（HTTP ' + res.status + '）'); err.status = res.status; throw err;
        }
        if (!text) return null;
        if (data === null) throw new Error('服务返回了无法解析的数据');
        return data;
      });
    }, function () { throw new Error('无法连接 Lumen 服务，请确认服务仍在运行。'); });
  }
  function toast(msg, type) {
    var el = $('#toast'); el.textContent = msg; el.className = 'toast ' + (type || ''); el.hidden = false;
    clearTimeout(state.toastTimer); state.toastTimer = setTimeout(function () { el.hidden = true; }, type === 'err' ? 5200 : 3200);
  }
  function fmtBytes(n) {
    n = Number(n || 0); if (n <= 0) return '0 B';
    var u = ['B','KB','MB','GB','TB'], i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
    return (n / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1) + ' ' + u[i];
  }
  function fmtRuntime(ticks) { var s = Math.round(Number(ticks || 0) / 1e7); if (s <= 0) return ''; var h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60); if (h > 0) return h + ' 小时 ' + m + ' 分钟'; if (m > 0) return m + ' 分钟'; return s + ' 秒'; }
  function fmtWhen(v) { if (!v) return ''; var d = new Date(typeof v === 'number' && v < 1e12 ? v * 1000 : v); if (isNaN(d.getTime())) return ''; return d.toLocaleString('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false }); }
  function fmtUptime(sec) { sec = Number(sec || 0); var d = Math.floor(sec / 86400), h = Math.floor(sec % 86400 / 3600), m = Math.floor(sec % 3600 / 60); return d > 0 ? d + ' 天 ' + h + ' 小时' : h > 0 ? h + ' 小时 ' + m + ' 分' : m + ' 分钟'; }
  function pad2(n) { return String(n == null ? 0 : n).padStart(2, '0'); }
  function typeLabel(t) { return { Movie:'电影', Series:'剧集', Season:'季', Episode:'单集', MusicArtist:'音乐人', MusicAlbum:'专辑', Audio:'歌曲', Video:'视频', MusicVideo:'音乐视频' }[t] || '媒体'; }
  function typeIcon(t) { return t === 'Audio' || t === 'MusicAlbum' || t === 'MusicArtist' ? 'music' : t === 'Episode' || t === 'Series' || t === 'Season' ? 'tv' : 'film'; }
  function libTypeLabel(t) { return { movies:'电影', tvshows:'剧集', music:'音乐', mixed:'混合媒体' }[t] || '媒体'; }
  function libIcon(t) { return t === 'tvshows' ? 'tv' : t === 'music' ? 'music' : 'film'; }
  function isPlayable(item) { return !!item && ['Movie','Episode','Audio','MusicVideo','Video'].indexOf(item.Type) !== -1; }
  function itemsOf(r) { return Array.isArray(r) ? r : ((r && r.Items) || []); }
  function imageTag(item, type) {
    if (!item) return null;
    if (type === 'Backdrop') return (item.BackdropImageTags && item.BackdropImageTags[0]) || (item.ParentBackdropImageTags && item.ParentBackdropImageTags[0]) || null;
    if (item.ImageTags && item.ImageTags[type]) return item.ImageTags[type];
    if (type === 'Primary' && item.SeriesPrimaryImageTag) return item.SeriesPrimaryImageTag;
    return null;
  }
  function imageUrl(item, type) {
    var tag = imageTag(item, type || 'Primary'), target = item.Id;
    if (type === 'Backdrop' && !(item.BackdropImageTags && item.BackdropImageTags.length) && item.ParentBackdropItemId) target = item.ParentBackdropItemId;
    if ((!type || type === 'Primary') && !((item.ImageTags || {}).Primary) && item.SeriesId) target = item.SeriesId;
    return '/emby/Items/' + encodeURIComponent(target) + '/Images/' + (type || 'Primary') + (tag ? '?tag=' + encodeURIComponent(tag) + '&maxWidth=480&quality=90' : '?maxWidth=480&quality=90');
  }
  function artHtml(item, type, alt) {
    var tag = type || 'Primary';
    var fb = '<span class="card-fallback">' + ico(typeIcon(item.Type)) + '<span>' + esc(item.Name || '未命名') + '</span></span>';
    if (!imageTag(item, tag)) return fb;
    return fb + '<img src="' + esc(imageUrl(item, tag)) + '" alt="' + esc(alt || item.Name || '') + '" loading="lazy" decoding="async" onerror="this.style.display=\'none\'">';
  }
  function progressPct(item) {
    var ud = item.UserData || {}; if (ud.Played) return 100;
    if (typeof ud.PlayedPercentage === 'number') return Math.max(0, Math.min(100, ud.PlayedPercentage));
    if (ud.PlaybackPositionTicks && item.RunTimeTicks) return Math.max(0, Math.min(100, ud.PlaybackPositionTicks / item.RunTimeTicks * 100));
    return 0;
  }
  function cardSub(item) {
    if (item.Type === 'Episode') return (item.SeriesName || '') + ' · 第 ' + (item.ParentIndexNumber == null ? '?' : item.ParentIndexNumber) + ' 季 第 ' + (item.IndexNumber == null ? '?' : item.IndexNumber) + ' 集';
    if (item.Type === 'MusicAlbum') return (item.Artists && item.Artists[0]) || item.AlbumArtist || '专辑';
    if (item.Type === 'Audio') return (item.Artists && item.Artists[0]) || item.Album || '歌曲';
    if (item.Type === 'MusicArtist') return '音乐人';
    if (item.Type === 'Series') return (item.ProductionYear ? item.ProductionYear + ' 年' : '') + (item.ChildCount ? (item.ProductionYear ? ' · ' : '') + item.ChildCount + ' 季' : '');
    return [item.ProductionYear, fmtRuntime(item.RunTimeTicks)].filter(Boolean).join(' · ') || typeLabel(item.Type);
  }
  function cardHtml(item, opts) {
    opts = opts || {}; var pct = progressPct(item), showPct = opts.progress && pct > 0.5 && pct < 98;
    return '<article class="card" data-item="' + esc(item.Id) + '" tabindex="0" role="button" aria-label="' + esc(item.Name || '未命名') + '，' + typeLabel(item.Type) + '">' +
      '<div class="card-art">' + artHtml(item, 'Primary', item.Name) + (opts.badge ? '<span class="card-badge">' + esc(opts.badge) + '</span>' : '') + (isPlayable(item) ? '<span class="card-play">' + ico('play') + '</span>' : '') + (showPct ? '<span class="card-progress"><span style="width:' + pct.toFixed(1) + '%"></span></span>' : '') + '</div>' +
      '<div class="card-title">' + esc(item.Name || '未命名') + '</div><div class="card-sub">' + esc(cardSub(item)) + '</div></article>';
  }
  function gridHtml(items, opts) { return '<div class="poster-grid">' + items.map(function (it) { return cardHtml(it, opts); }).join('') + '</div>'; }
  function emptyHtml(iconName, title, text, action) { return '<div class="empty">' + ico(iconName) + '<h3>' + esc(title) + '</h3><p>' + esc(text) + '</p>' + (action || '') + '</div>'; }
  function errorHtml(msg) { return '<div class="page-error">' + ico('alert') + '<h3>这一页暂时没有打开</h3><p>' + esc(msg || '请稍后再试。') + '</p><button class="btn btn-outline" data-action="retry">' + ico('refresh') + '重新加载</button></div>'; }
  function loadingHtml(text) { return '<div class="loading-page"><span class="spinner"></span><span>' + esc(text || '正在加载…') + '</span></div>'; }
  function skeletonHtml() { var c = ''; for (var i = 0; i < 8; i++) c += '<div><div class="card-art" style="opacity:.55"></div><div class="card-title" style="height:14px;width:75%;background:rgba(255,255,255,.06);border-radius:5px"></div></div>'; return '<div class="loading-page" style="min-height:120px;justify-content:flex-start"><span class="spinner"></span><span>正在读取媒体库…</span></div><div class="poster-grid">' + c + '</div>'; }
  function lockBody() { var any = !$('#detail').classList.contains('hidden') || !$('#player').classList.contains('hidden') || !$('#modal').classList.contains('hidden'); document.body.classList.toggle('locked', any); }

  /* 导航与路由 */
  function renderNav() {
    var libs = (state.overview && state.overview.Libraries) || [];
    $('#nav-libs').innerHTML = libs.length ? libs.map(function (l) { return '<a class="nav-link" href="#/library/' + encodeURIComponent(l.Id) + '" data-lib="' + esc(l.Id) + '"><span class="nav-ico">' + ico(libIcon(l.CollectionType)) + '</span><span>' + esc(l.Name) + '</span></a>'; }).join('') : '<div class="nav-loading">还没有媒体库</div>';
    updateNav();
  }
  function updateNav() {
    document.querySelectorAll('[data-nav],[data-lib]').forEach(function (a) {
      var on = (state.route.name === 'home' && a.getAttribute('data-nav') === 'home') || (state.route.name === 'admin' && a.getAttribute('data-nav') === 'admin') || (state.route.name === 'library' && a.getAttribute('data-lib') === state.route.id);
      a.classList.toggle('active', !!on);
    });
  }
  function parseHash() {
    var raw = location.hash.replace(/^#\/?/, '');
    try {
      if (raw.indexOf('search/') === 0) return { name: 'search', query: decodeURIComponent(raw.slice(7)) };
      if (raw.indexOf('library/') === 0) return { name: 'library', id: decodeURIComponent(raw.slice(8)) };
    } catch (e) {}
    if (raw === 'admin') return { name: 'admin' };
    return { name: 'home' };
  }
  function handleRoute() {
    closeSidebar(); state.route = parseHash();
    var input = $('#search-input'); input.value = state.route.name === 'search' ? state.route.query : ''; $('#search-clear').hidden = !input.value;
    updateNav(); stopAdminTimer(); renderRoute();
  }
  function renderRoute() {
    var seq = ++state.seq, r = state.route, view = $('#view');
    view.innerHTML = r.name === 'admin' ? loadingHtml('正在读取采集与字幕状态…') : skeletonHtml(); window.scrollTo(0, 0);
    var task = r.name === 'home' ? loadHome(seq) : r.name === 'library' ? loadLibrary(seq, r.id) : r.name === 'search' ? loadSearch(seq, r.query) : loadAdmin(seq);
    Promise.resolve(task).catch(function (e) { if (seq !== state.seq) return; view.innerHTML = errorHtml(e.message); });
  }
  function loadHome(seq) {
    var uid = encodeURIComponent(state.user.Id);
    return Promise.all([api('/Users/' + uid + '/Items/Resume?Limit=18&Recursive=true'), api('/Users/' + uid + '/Items?Recursive=true&Limit=24&SortBy=DateCreated&SortOrder=Descending&IncludeItemTypes=Movie,Series,MusicAlbum')]).then(function (rs) {
      if (seq !== state.seq) return;
      var resume = itemsOf(rs[0]), recent = itemsOf(rs[1]), libs = (state.overview && state.overview.Libraries) || [];
      var html = '<section class="hero"><span class="eyebrow">' + ico('zap') + '你的私人放映室</span><h1>把喜欢的影像，<br>留在自己的<em>局域网</em>。</h1><p>原画直连，不在云端转码，不向第三方上传文件。把订阅、频道和网盘里的资源交给 Lumen，自动整理入库，并为你寻找中文字幕。</p><div class="hero-actions"><a class="btn btn-primary btn-lg" href="#/admin">' + ico('sliders') + '管理自动采集</a><button class="btn btn-outline btn-lg" data-action="scroll-libs">' + ico('library') + '浏览媒体库</button></div></section>';
      html += '<section class="section" id="libs-section"><div class="section-head"><h2 class="section-title">' + ico('library') + '我的媒体库</h2><span class="section-note">' + libs.length + ' 个媒体库 · 仅本机与局域网可见</span></div>';
      if (libs.length) {
        html += '<div class="lib-grid">' + libs.map(function (l) { var cls = l.CollectionType === 'tvshows' ? 'tv' : l.CollectionType === 'music' ? 'music' : ''; return '<a class="lib-card ' + cls + '" href="#/library/' + encodeURIComponent(l.Id) + '"><div class="lib-top"><span class="lib-ico">' + ico(libIcon(l.CollectionType)) + '</span><span class="lib-arrow">' + ico('back') + '</span></div><div><div class="lib-name">' + esc(l.Name) + '</div><div class="lib-meta">' + (l.ChildCount == null ? 0 : l.ChildCount) + ' 项内容 · ' + libTypeLabel(l.CollectionType) + '</div></div></a>'; }).join('') + '</div>';
      } else html += emptyHtml('library', '还没有媒体库', '先添加一个本地文件夹，Lumen 会扫描其中的电影、剧集或音乐。', '<a class="btn btn-primary" href="#/admin">' + ico('plus') + '前往添加媒体库</a>');
      html += '</section>';
      if (resume.length) html += '<section class="section"><div class="section-head"><h2 class="section-title">' + ico('play') + '继续观看</h2><span class="section-note">从上次停下的地方接着播放</span></div>' + gridHtml(resume, { progress: true }) + '</section>';
      if (recent.length) html += '<section class="section"><div class="section-head"><h2 class="section-title">' + ico('clock') + '最近加入</h2><span class="section-note">新入库的电影、剧集与专辑</span></div>' + gridHtml(recent) + '</section>';
      else if (libs.length) html += '<section class="section">' + emptyHtml('film', '媒体库里还是空的', '把电影、剧集或音乐放入媒体库文件夹后扫描，或在「自动化与设置」里添加采集来源。', '<button class="btn btn-primary" data-action="goto-admin">' + ico('cloud') + '配置自动采集</button>') + '</section>';
      $('#view').innerHTML = html;
    });
  }
  function loadLibrary(seq, id) {
    var lib = ((state.overview && state.overview.Libraries) || []).filter(function (l) { return l.Id === id; })[0];
    if (!lib) throw new Error('没有找到这个媒体库，它可能已被移除。');
    var types = { movies: 'Movie', tvshows: 'Series', music: 'MusicAlbum' }[lib.CollectionType] || 'Movie,Series,MusicAlbum';
    var uid = encodeURIComponent(state.user.Id);
    return api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&Recursive=true&Limit=240&SortBy=SortName&SortOrder=Ascending&IncludeItemTypes=' + types).then(function (d) {
      if (seq !== state.seq) return;
      var items = itemsOf(d);
      var html = '<div class="section-head"><div><span class="eyebrow">' + ico(libIcon(lib.CollectionType)) + esc(libTypeLabel(lib.CollectionType)) + '媒体库</span><h1 class="page-title">' + esc(lib.Name) + '</h1><p class="page-sub">' + (items.length ? '共 ' + items.length + ' 项 · 点击封面查看简介并播放' : '这个媒体库暂时没有可展示的内容') + '</p></div><a class="btn btn-outline btn-sm" href="#/">' + ico('back') + '返回首页</a></div>';
      if (items.length) html += gridHtml(items, { progress: true }); else html += emptyHtml('film', '这里还没有内容', lib.CollectionType === 'tvshows' ? '把剧集文件夹放入媒体库，Lumen 会按目录与文件名整理剧名、季和单集。' : lib.CollectionType === 'music' ? '把按「歌手 / 专辑 / 歌曲」组织的音乐文件夹放入媒体库。' : '把电影文件或同名文件夹放入媒体库路径后重新扫描。', '<button class="btn btn-outline" data-action="scan-lib" data-id="' + esc(id) + '">' + ico('refresh') + '立即扫描媒体库</button>');
      $('#view').innerHTML = html;
    });
  }
  function loadSearch(seq, q) {
    if (!q) { location.hash = '#/'; return Promise.resolve(); }
    var uid = encodeURIComponent(state.user.Id);
    return api('/Users/' + uid + '/Items?Recursive=true&Limit=80&SearchTerm=' + encodeURIComponent(q) + '&SortBy=SortName&SortOrder=Ascending&IncludeItemTypes=Movie,Series,Episode,MusicAlbum,Audio,MusicArtist').then(function (d) {
      if (seq !== state.seq) return;
      var items = itemsOf(d);
      var html = '<div class="section-head"><div><span class="eyebrow">' + ico('search') + '全库搜索</span><h1 class="page-title">“' + esc(q) + '”的结果</h1><p class="page-sub">' + (items.length ? '找到 ' + items.length + ' 项内容' : '没有找到匹配的内容') + '</p></div><a class="btn btn-outline btn-sm" href="#/">' + ico('back') + '返回首页</a></div>';
      html += items.length ? gridHtml(items, { progress: true }) : emptyHtml('search', '换个关键词试试', '可以搜索片名、剧名、歌曲名或专辑名，支持中英文。', '');
      $('#view').innerHTML = html;
    });
  }

  /* 媒体详情 */
  function openDetail(id) {
    var seq = ++state.detailSeq; state.detailItem = null; state.detailChildren = [];
    var layer = $('#detail'), content = $('#detail-content'); layer.classList.remove('hidden'); layer.scrollTop = 0; content.innerHTML = loadingHtml('正在打开详情…'); lockBody();
    var uid = encodeURIComponent(state.user.Id);
    return api('/Users/' + uid + '/Items/' + encodeURIComponent(id)).then(function (item) {
      if (seq !== state.detailSeq) return; state.detailItem = item;
      var children = Promise.resolve([]);
      if (item.Type === 'Series' || item.Type === 'Season') children = api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&Recursive=true&IncludeItemTypes=Episode&SortBy=IndexNumber&SortOrder=Ascending&Limit=600&Fields=Overview').then(itemsOf).catch(function () { return []; });
      else if (item.Type === 'MusicAlbum') children = api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&IncludeItemTypes=Audio&SortBy=IndexNumber&SortOrder=Ascending&Limit=300').then(itemsOf).catch(function () { return []; });
      else if (item.Type === 'MusicArtist') children = api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&Recursive=true&IncludeItemTypes=MusicAlbum&SortBy=ProductionYear&SortOrder=Descending&Limit=200').then(itemsOf).catch(function () { return []; });
      return children.then(function (list) { if (seq !== state.detailSeq) return; state.detailChildren = list; renderDetail(item, list); });
    }).catch(function (e) { if (seq !== state.detailSeq) return; content.innerHTML = '<div class="page-error">' + ico('alert') + '<h3>没能打开这个媒体条目</h3><p>' + esc(e.message) + '</p><button class="btn btn-outline" data-close="detail">返回</button></div>'; });
  }
  function renderDetail(item, children) {
    var ud = item.UserData || {}, playable = isPlayable(item), meta = [];
    if (item.Type === 'Episode' && item.SeriesName) meta.push('<span>' + esc(item.SeriesName) + '</span>');
    if (item.ProductionYear) meta.push('<span>' + esc(item.ProductionYear) + ' 年</span>');
    if (item.OfficialRating) meta.push('<span class="tag">' + esc(item.OfficialRating) + '</span>');
    if (item.CommunityRating) meta.push('<span class="rating">★ ' + Number(item.CommunityRating).toFixed(1) + '</span>');
    if (item.RunTimeTicks && item.Type !== 'Series') meta.push('<span>' + esc(fmtRuntime(item.RunTimeTicks)) + '</span>');
    if (item.Type === 'Episode') meta.push('<span>第 ' + (item.ParentIndexNumber == null ? '?' : item.ParentIndexNumber) + ' 季 · 第 ' + (item.IndexNumber == null ? '?' : item.IndexNumber) + ' 集</span>');
    if (item.Type === 'Series' && children.length) meta.push('<span>' + children.length + ' 集</span>');
    if (item.Type === 'MusicAlbum' && children.length) meta.push('<span>' + children.length + ' 首</span>');
    var actions = '';
    if (playable) {
      var pos = ud.PlaybackPositionTicks || 0, resumable = pos > 0 && !ud.Played && item.RunTimeTicks && pos < item.RunTimeTicks * 0.97;
      actions += '<button class="btn btn-primary btn-lg" data-action="play-detail">' + ico('play') + (resumable ? '继续播放 · ' + fmtRuntime(pos) : item.Type === 'Audio' ? '播放歌曲' : '立即播放') + '</button>';
    }
    actions += '<button class="btn btn-outline btn-lg btn-fav' + (ud.IsFavorite ? ' on' : '') + '" data-action="toggle-fav" aria-pressed="' + (ud.IsFavorite ? 'true' : 'false') + '">' + ico('heart') + (ud.IsFavorite ? '已收藏' : '收藏') + '</button>';
    actions += '<button class="btn btn-outline btn-lg btn-played' + (ud.Played ? ' on' : '') + '" data-action="toggle-played" aria-pressed="' + (ud.Played ? 'true' : 'false') + '">' + ico('check') + (ud.Played ? '已看 / 已听' : '标记为已播放') + '</button>';
    var facts = '', src = (item.MediaSources && item.MediaSources[0]) || null;
    if (src) {
      var bits = []; if (src.Container) bits.push(String(src.Container).toUpperCase()); if (src.Size) bits.push(fmtBytes(src.Size));
      (item.MediaStreams || []).forEach(function (s) { if (s.Type === 'Video' && s.Codec) bits.push(String(s.Codec).toUpperCase() + (s.Width && s.Height ? ' ' + s.Width + '×' + s.Height : '')); if (s.Type === 'Audio' && s.Codec) bits.push(String(s.Codec).toUpperCase() + (s.Channels ? ' ' + s.Channels + ' 声道' : '')); });
      if (bits.length) facts += '<div class="fact"><b>文件信息</b><span>' + esc(bits.join(' · ')) + '</span></div>';
    }
    if (item.Genres && item.Genres.length) facts += '<div class="fact"><b>类型</b><span>' + esc(item.Genres.join('、')) + '</span></div>';
    if (item.Studios && item.Studios.length) facts += '<div class="fact"><b>出品</b><span>' + esc(item.Studios.map(function (s) { return s.Name; }).join('、')) + '</span></div>';
    if (item.DateCreated) facts += '<div class="fact"><b>入库时间</b><span>' + esc(fmtWhen(item.DateCreated)) + '</span></div>';
    var backdrop = imageTag(item, 'Backdrop') ? '<div class="detail-backdrop"><img src="' + esc(imageUrl(item, 'Backdrop')) + '" alt="" onerror="this.style.display=\'none\'"></div>' : '';
    var eyebrow = typeLabel(item.Type) + (item.SeriesName ? ' · ' + item.SeriesName : '');
    var html = backdrop + '<div class="detail-inner"><div class="detail-main"><div class="detail-poster">' + artHtml(item, 'Primary', item.Name) + '</div><div class="detail-info"><span class="eyebrow">' + ico(typeIcon(item.Type)) + esc(eyebrow) + '</span><h1 class="detail-title">' + esc(item.Name || '未命名') + '</h1>' + (meta.length ? '<div class="meta-row">' + meta.join('') + '</div>' : '') + '<p class="overview' + (item.Overview ? '' : ' muted') + '">' + esc(item.Overview || '这个条目暂时没有简介。你可以在媒体文件夹中放置同名 NFO 文件补充资料，然后重新扫描。') + '</p><div class="actions">' + actions + '</div>' + (facts ? '<div class="facts">' + facts + '</div>' : '') + '</div></div>';
    if (children.length && (item.Type === 'Series' || item.Type === 'Season')) {
      var eps = children.slice().sort(function (a, b) { return (a.ParentIndexNumber || 0) - (b.ParentIndexNumber || 0) || (a.IndexNumber || 0) - (b.IndexNumber || 0); });
      html += '<div class="children"><div class="section-head"><h2 class="section-title">' + ico('tv') + '选集</h2><span class="section-note">共 ' + eps.length + ' 集 · 点击开始播放</span></div><div class="ep-list">' + eps.map(function (ep) {
        var eu = ep.UserData || {}, pct = progressPct(ep), watching = pct > 0.5 && pct < 98;
        return '<button class="ep-row" data-ep="' + esc(ep.Id) + '"><span class="ep-no">' + pad2(ep.IndexNumber) + '</span><span class="ep-main"><span class="ep-name">' + esc(ep.Name || ('第 ' + (ep.IndexNumber || '?') + ' 集')) + (eu.Played ? '<span class="badge teal" style="margin-left:7px">已看</span>' : watching ? '<span class="resume-pill">看到 ' + fmtRuntime(eu.PlaybackPositionTicks) + '</span>' : '') + '</span><span class="ep-sub">' + (ep.ParentIndexNumber != null ? '第 ' + ep.ParentIndexNumber + ' 季 · ' : '') + (fmtRuntime(ep.RunTimeTicks) || typeLabel(ep.Type)) + (ep.Overview ? ' · ' + esc(ep.Overview.length > 70 ? ep.Overview.slice(0, 70) + '…' : ep.Overview) : '') + '</span></span><span class="ep-play">' + ico('play') + '</span></button>';
      }).join('') + '</div></div>';
    } else if (children.length && (item.Type === 'MusicAlbum' || item.Type === 'MusicArtist')) {
      var isArtist = item.Type === 'MusicArtist';
      html += '<div class="children"><div class="section-head"><h2 class="section-title">' + ico(isArtist ? 'music' : 'play') + (isArtist ? '专辑' : '曲目') + '</h2><span class="section-note">共 ' + children.length + (isArtist ? ' 张' : ' 首') + '</span></div>';
      if (isArtist) html += gridHtml(children); else html += '<div class="ep-list">' + children.map(function (t, i) { return '<button class="ep-row" data-ep="' + esc(t.Id) + '"><span class="ep-no">' + (t.IndexNumber == null ? i + 1 : t.IndexNumber) + '</span><span class="ep-main"><span class="ep-name">' + esc(t.Name) + '</span><span class="ep-sub">' + esc((t.Artists && t.Artists[0]) || t.AlbumArtist || '') + (t.RunTimeTicks ? ' · ' + fmtRuntime(t.RunTimeTicks) : '') + '</span></span><span class="ep-play">' + ico('play') + '</span></button>'; }).join('') + '</div>';
      html += '</div>';
    }
    html += '</div>'; $('#detail-content').innerHTML = html;
  }
  function closeDetail(refresh) {
    state.detailSeq++; state.detailItem = null; state.detailChildren = []; var layer = $('#detail'); if (layer.classList.contains('hidden')) return;
    layer.classList.add('hidden'); $('#detail-content').innerHTML = ''; lockBody();
    if (refresh !== false && state.route.name !== 'admin') renderRoute();
  }
  function toggleFlag(kind) {
    var item = state.detailItem; if (!item) return Promise.resolve();
    var ud = item.UserData || {}, active = kind === 'fav' ? !!ud.IsFavorite : !!ud.Played;
    var path = '/Users/' + encodeURIComponent(state.user.Id) + '/' + (kind === 'fav' ? 'FavoriteItems' : 'PlayedItems') + '/' + encodeURIComponent(item.Id);
    return api(path, { method: active ? 'DELETE' : 'POST' }).then(function (data) {
      if (!state.detailItem || state.detailItem.Id !== item.Id) return;
      state.detailItem.UserData = data || {}; renderDetail(state.detailItem, state.detailChildren);
      toast(kind === 'fav' ? (active ? '已取消收藏' : '已加入收藏') : (active ? '已标记为未播放' : '已标记为已播放'), 'ok');
    }).catch(function (e) { toast(e.message, 'err'); });
  }

  /* 原画直连播放器 */
  function playbackBody(p, extra) {
    var v = p.video, src = p.source || {}, body = { ItemId: p.item.Id, MediaSourceId: src.Id || p.item.Id, PlaySessionId: p.playSessionId || '', PositionTicks: v && isFinite(v.currentTime) ? Math.max(0, Math.round(v.currentTime * 1e7)) : 0, CanSeek: true, IsPaused: !!(v && v.paused), IsMuted: !!(v && v.muted), VolumeLevel: v ? Math.round(v.volume * 100) : 100, PlayMethod: 'DirectPlay', PlaybackRate: 1, PlaylistIndex: 0, PlaylistLength: 1, RunTimeTicks: p.item.RunTimeTicks };
    if (extra) Object.keys(extra).forEach(function (k) { body[k] = extra[k]; }); return body;
  }
  function reportStart(p) { if (!p || p.started) return; p.started = true; api('/Sessions/Playing', { method: 'POST', body: playbackBody(p, { EventName: 'Play' }) }).catch(function () {}); }
  function reportProgress(p, name) { if (!p || !p.started || state.player !== p) return; api('/Sessions/Playing/Progress', { method: 'POST', body: playbackBody(p, { EventName: name || 'TimeUpdate' }) }).catch(function () {}); }
  function reportStop(p, beacon) {
    if (!p || !p.started) return; p.started = false; clearInterval(p.timer);
    var body = playbackBody(p, { EventName: 'Stop' });
    if (beacon && navigator.sendBeacon) { try { if (navigator.sendBeacon('/emby/Sessions/Playing/Stopped?api_key=lumen-local', new Blob([JSON.stringify(body)], { type: 'application/json' }))) return; } catch (e) {} }
    api('/Sessions/Playing/Stopped', { method: 'POST', body: body }).catch(function () {});
  }
  function playerMessage(title, text) {
    var box = $('#player-msg'); box.innerHTML = ico('alert') + '<strong>' + esc(title) + '</strong><p>' + esc(text) + '</p><div class="actions"><button class="btn btn-primary btn-sm" data-action="retry-play" data-id="' + esc(state.player ? state.player.item.Id : '') + '">' + ico('refresh') + '重试</button><button class="btn btn-outline btn-sm" data-close="player">关闭播放器</button></div>'; box.hidden = false;
  }
  function closePlayer(refresh) {
    var p = state.player; if (!p) return;
    p.closing = true; clearInterval(p.timer); if (p.started) reportStop(p, false);
    try { p.video.pause(); p.video.removeAttribute('src'); p.video.load(); } catch (e) {}
    document.querySelectorAll('#video track').forEach(function (t) { t.remove(); });
    state.player = null; $('#player-msg').hidden = true; $('#player').classList.add('hidden'); lockBody();
    if (refresh !== false && state.route.name !== 'admin') renderRoute();
  }
  function playItem(id) {
    if (state.player) return Promise.resolve();
    return api('/Users/' + encodeURIComponent(state.user.Id) + '/Items/' + encodeURIComponent(id)).then(function (item) {
      if (!isPlayable(item)) { openDetail(id); return; }
      return startPlayer(item);
    }).catch(function (e) { toast(e.message, 'err'); });
  }
  function startPlayer(item) {
    var p = { item: item, source: null, playSessionId: '', video: $('#video'), started: false, ended: false, closing: false, timer: null }; state.player = p;
    var sub = item.Type === 'Episode' ? (item.SeriesName || '') + ' · 第 ' + (item.ParentIndexNumber || '?') + ' 季 第 ' + (item.IndexNumber || '?') + ' 集' : typeLabel(item.Type) + (item.ProductionYear ? ' · ' + item.ProductionYear : '');
    $('#player-title').textContent = item.Name || '正在播放'; $('#player-sub').textContent = sub; $('#player-msg').hidden = true; $('#player-msg').innerHTML = '';
    document.querySelectorAll('#video track').forEach(function (t) { t.remove(); }); p.video.removeAttribute('src'); p.video.load();
    $('#player-hint').textContent = '支持外挂文本字幕 · 播放进度自动保存';
    $('#player').classList.remove('hidden'); lockBody();
    return api('/Items/' + encodeURIComponent(item.Id) + '/PlaybackInfo?UserId=' + encodeURIComponent(state.user.Id), { method: 'POST', body: { UserId: state.user.Id, AutoOpenLiveStream: true, IsPlayback: true, MaxStreamingBitrate: 120000000 } }).then(function (data) {
      if (state.player !== p) return;
      var sources = (data && data.MediaSources) || [], source = sources.filter(function (s) { return s.DirectStreamUrl; })[0];
      if (!source) throw new Error('没有找到可直接播放的媒体文件。文件可能已经移动，或格式不受当前浏览器支持；请尝试用兼容的 Emby 客户端打开。');
      p.source = source; p.playSessionId = data.PlaySessionId || '';
      (source.MediaStreams || item.MediaStreams || []).forEach(function (s) {
        if (s.Type === 'Subtitle' && s.DeliveryUrl && s.IsTextSubtitleStream !== false) { var tr = document.createElement('track'); tr.kind = 'subtitles'; tr.label = s.DisplayTitle || s.Language || '外挂字幕'; tr.srclang = String(s.Language || 'zh').toLowerCase().indexOf('zh') === 0 ? 'zh' : String(s.Language || 'und').toLowerCase(); if (s.IsDefault) tr.default = true; tr.src = s.DeliveryUrl; p.video.appendChild(tr); }
      });
      var ud = item.UserData || {}, start = ud.PlaybackPositionTicks || 0; if (ud.Played || !item.RunTimeTicks || start >= item.RunTimeTicks * 0.97) start = 0; p.startTicks = start;
      p.video.src = source.DirectStreamUrl; p.video.load();
      p.timer = setInterval(function () { if (state.player === p && p.started && !p.video.paused && !p.video.seeking && !p.video.ended) reportProgress(p, 'TimeUpdate'); }, 10000);
      var attempt = p.video.play(); if (attempt && attempt.catch) attempt.catch(function (err) { if (state.player === p && err && err.name === 'NotAllowedError') $('#player-hint').textContent = '视频已准备好，请点击画面中的播放按钮开始播放'; });
    }).catch(function (e) { if (state.player !== p) return; playerMessage('无法开始播放', e.message || '请稍后重试。'); });
  }
  /* 自动化控制台 */
  var KIND_LABEL = { rss:'RSS 订阅', atom:'Atom 订阅', url:'音视频直链', telegram:'Telegram 频道', cloud115:'115 网盘', openlist:'OpenList 目录', tmdb:'TMDB 目录订阅' };
  var KIND_ICON = { rss:'rss', atom:'rss', url:'link', telegram:'send', cloud115:'cloud', openlist:'cloud' };
  var JOB_STATUS = { queued:['排队中','gray'], downloading:['下载中','blue'], completed:['已完成','teal'], failed:['失败','red'] };
  var SUB_STATUS = { queued:['排队中','gray'], working:['匹配中','blue'], completed:['已保存','teal'], not_found:['未找到','gray'], failed:['失败','red'] };
  function providerLabel(p) { return p === 'opensubtitles' ? 'OpenSubtitles' : p === 'assrt' ? 'Assrt 射手' : p; }
  function badge(map, key) { var it = map[key] || [key || '未知','gray']; return '<span class="badge ' + it[1] + '">' + esc(it[0]) + '</span>'; }
  function stopAdminTimer() { clearTimeout(state.adminTimer); state.adminTimer = null; }
  function scheduleAdminRefresh(ms) {
    stopAdminTimer(); if (state.route.name !== 'admin' || !state.auto) return;
    var c = state.auto.Counts || {}, j = c.Jobs || {}, s = c.Subtitles || {}, active = (j.queued || 0) + (j.downloading || 0) + (s.queued || 0) + (s.working || 0) > 0;
    if (active) state.adminTimer = setTimeout(silentRefresh, ms || 1800);
  }
  function silentRefresh() {
    if (state.refreshing || state.route.name !== 'admin' || state.refreshing) return scheduleAdminRefresh(1800);
    if (!$('#modal').classList.contains('hidden') || !$('#detail').classList.contains('hidden') || !$('#player').classList.contains('hidden')) return scheduleAdminRefresh(1600);
    var ae = document.activeElement; if (ae && /INPUT|SELECT|TEXTAREA/.test(ae.tagName) && $('#view').contains(ae)) return scheduleAdminRefresh(1600);
    state.refreshing = true;
    api('/lumen/admin/automation').then(function (a) { state.refreshing = false; if (state.route.name !== 'admin') return; state.auto = a; renderAdmin(); }).catch(function () { state.refreshing = false; scheduleAdminRefresh(3000); });
  }
  function loadAdmin(seq) {
    return Promise.all([api('/lumen/admin/automation'), api('/lumen/admin/overview')]).then(function (rs) {
      if (seq !== state.seq || state.route.name !== 'admin') return;
      state.auto = rs[0]; state.overview = rs[1]; renderNav(); renderAdmin();
    });
  }
  function sourceSummary(s) {
    if (s.Kind === 'tmdb') return window.LumenAdminV03.summary(s);
    var c = s.Config || {}, how = c.delivery === 'download' ? '下载文件入库' : '登记链接 · 按需播放 · 不落盘媒体';
    if (s.Kind === 'rss' || s.Kind === 'atom') return String(c.url || '尚未填写订阅地址') + ' · ' + how;
    if (s.Kind === 'url') return String(c.url || '尚未填写直链') + ' · ' + how;
    if (s.Kind === 'telegram') return '频道 ' + String(c.chat_id || '—') + ' · ' + how;
    if (s.Kind === 'cloud115') return '官方开放接口 · 目录 ' + String(c.folder_id || '0') + ' · ' + how;
    return how;
  }
  function renderAdmin() {
    var o = state.overview || {}, a = state.auto || {}, libs = o.Libraries || [], sources = a.Sources || [], jobs = (a.Jobs || []).slice(), subs = (a.Subtitles || []).slice(), set = a.Settings || {}, c = a.Counts || {}, cj = c.Jobs || {}, cs = c.Subtitles || {};
    jobs.sort(function (x, y) { return (y.CreatedAt || 0) - (x.CreatedAt || 0); }); subs.sort(function (x, y) { return (y.CreatedAt || 0) - (x.CreatedAt || 0); });
    var activeJobs = (cj.queued || 0) + (cj.downloading || 0), activeSubs = (cs.queued || 0) + (cs.working || 0);
    var html = '<div class="console-head"><div><span class="eyebrow">' + ico('sliders') + '自动化控制台</span><h1 class="page-title">采集、字幕与无感播放</h1><p class="page-sub">v0.4：链接优先、播放时不落盘；需要本地临时副本时，可按明示策略在看完后回收。支持 RSS、直链、STRM、Telegram、115 官方接口与 TMDB 官方目录，并为缺少中文字幕的影视匹配文本字幕。内置 Subsonic 兼容音乐接口，让受支持的音乐软件也能连接同一媒体库。所有凭据只保存在这台设备上。</p></div><div class="actions"><button class="btn btn-outline btn-sm" data-action="reload-admin">' + ico('refresh') + '刷新状态</button><button class="btn btn-primary btn-sm" data-action="goto-home">' + ico('play') + '回到媒体库</button></div></div>';
    html += '<div class="stats-grid"><div class="stat-card"><div class="stat-label">' + ico('film') + '已入库条目</div><div class="stat-value">' + (o.TotalItems == null ? 0 : o.TotalItems) + '</div><div class="stat-note">' + libs.length + ' 个媒体库 · ' + esc(o.LocalUser ? o.LocalUser.Name : '本机') + ' 的设备</div></div><div class="stat-card"><div class="stat-label">' + ico('rss') + '采集来源</div><div class="stat-value">' + sources.filter(function (s) { return s.Enabled; }).length + ' / ' + sources.length + '</div><div class="stat-note">已启用 / 全部 · 每 ' + (set.PollSeconds || 60) + ' 秒检查订阅</div></div><div class="stat-card"><div class="stat-label">' + ico('download') + '下载进行中</div><div class="stat-value">' + activeJobs + '</div><div class="stat-note">已完成 ' + (cj.completed || 0) + ' · 失败 ' + (cj.failed || 0) + ' · 单文件上限 ' + (set.MaxDownloadMiB || 8192) + ' MB</div></div><div class="stat-card"><div class="stat-label">' + ico('subtitles') + '中文字幕</div><div class="stat-value">' + (cs.completed || 0) + '</div><div class="stat-note">匹配中 ' + activeSubs + ' · 未找到 ' + (cs.not_found || 0) + ' · 失败 ' + (cs.failed || 0) + '</div></div></div>';

    /* 媒体库 */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + ico('library') + '媒体库</h2><p class="section-note" style="margin:3px 0 0">电影、剧集和音乐库可绑定本地文件夹（含 .strm），并保存下载文件；纯链接库只收录来源登记的虚拟条目，不扫描磁盘。</p></div><button class="btn btn-primary btn-sm" data-action="add-library">' + ico('plus') + '添加媒体库</button></div><div class="panel">';
    if (!libs.length) html += '<div class="panel-empty">还没有媒体库。先添加电影、剧集或音乐文件夹，再到下方添加采集来源。</div>';
    else libs.forEach(function (l) {
      var tp = l.CollectionType || 'movies', paths = l.Paths || [];
      html += '<div class="panel-row"><div class="row-icon ' + (tp === 'tvshows' ? 'tv' : tp === 'music' ? 'music' : '') + '">' + ico(libIcon(tp)) + '</div><div class="row-main"><div class="row-title">' + esc(l.Name) + '<span class="badge">' + libTypeLabel(tp) + '</span><span class="badge gray">' + (l.ChildCount || 0) + ' 项</span></div><div class="row-sub">' + (l.LastScanAt ? '上次扫描：' + esc(fmtWhen(l.LastScanAt)) : '尚未扫描') + '</div><div class="paths">' + paths.map(function (p) { return ico('folder') + ' ' + esc(p); }).join('<br>') + '</div></div><div class="row-actions"><button class="btn btn-outline btn-sm" data-action="scan-lib" data-id="' + esc(l.Id) + '">' + ico('refresh') + '扫描</button><button class="icon-btn" data-action="edit-library" data-id="' + esc(l.Id) + '" aria-label="编辑媒体库" title="编辑">' + ico('edit') + '</button><button class="icon-btn" data-action="delete-library" data-id="' + esc(l.Id) + '" aria-label="删除媒体库" title="删除">' + ico('trash') + '</button></div></div>';
    });
    html += '</div><p class="admin-note">删除媒体库只移除索引，不会删除磁盘上的文件。添加或修改路径后会立即扫描，媒体信息由 Lumen 纯 Rust 内置探测器读取，不依赖 FFmpeg。回收策略默认不接管既有本地文件，只处理 Lumen 新建且显式登记的副本。</p></section>';

    /* 采集来源 */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + ico('cloud') + '采集来源</h2><p class="section-note" style="margin:3px 0 0">支持 RSS / Atom、音视频直链、Telegram 频道、115 官方接口与 TMDB 官方目录。默认只登记链接、按需播放；也可改为显式下载到本地。</p></div><div class="actions"><button class="btn btn-outline btn-sm" data-action="add-source" data-kind="url">' + ico('link') + '添加直链</button><button class="btn btn-primary btn-sm" data-action="add-source" data-kind="rss">' + ico('plus') + '添加采集来源</button></div></div><div class="panel">';
    if (!sources.length) html += '<div class="panel-empty">还没有采集来源。添加订阅、直链、频道、网盘目录或 TMDB 目录后，Lumen 会按周期发现内容。链接模式只登记并按需播放，不把媒体文件下载到本地。</div>';
    else sources.forEach(function (s) {
      html += '<div class="panel-row"><div class="row-icon kind-ico ' + esc(s.Kind) + '">' + ico(KIND_ICON[s.Kind] || 'cloud') + '</div><div class="row-main"><div class="row-title">' + esc(s.Name) + '<span class="badge ' + (s.Kind === 'telegram' ? 'blue' : s.Kind === 'cloud115' ? 'teal' : '') + '">' + esc(KIND_LABEL[s.Kind] || s.Kind) + '</span><span class="badge ' + (s.Enabled ? 'teal' : 'gray') + '">' + (s.Enabled ? '已启用' : '已暂停') + '</span></div><div class="row-sub">' + esc(sourceSummary(s)) + ' · 目标：' + esc((s.Kind === 'tmdb' ? '仅缓存榜单元数据' : (libs.filter(function (l) { return l.Id === s.TargetLibraryId; })[0] || { Name:'未知媒体库' }).Name)) + (s.LastPollAt ? ' · 上次检查 ' + esc(fmtWhen(s.LastPollAt)) : ' · 尚未检查') + '</div>' + (s.LastError ? '<div class="error-text">' + ico('alert') + ' ' + esc(s.LastError) + '</div>' : '') + '</div><div class="row-actions"><button class="btn btn-outline btn-sm" data-action="poll-source" data-id="' + esc(s.Id) + '">' + ico('refresh') + '立即检查</button><button class="icon-btn" data-action="edit-source" data-id="' + esc(s.Id) + '" aria-label="编辑来源" title="编辑">' + ico('edit') + '</button><button class="icon-btn" data-action="delete-source" data-id="' + esc(s.Id) + '" aria-label="删除来源" title="删除">' + ico('trash') + '</button></div></div>';
    });
    html += '</div><p class="admin-note">仅接入你拥有或获授权的内容。链接模式（默认）只把发现的音视频登记为虚拟条目，由 Lumen 按需代理字节流，媒体不落盘；下载模式会写入目标库目录并触发扫描。RSS / 直链只读取公开订阅；Telegram 使用官方 Bot API，机器人须为频道管理员，仅处理加入后的新帖；115 使用官方开放接口解析自有授权文件的临时下载地址，实际权益与政策以官方为准；不解析他人分享链接、不使用 Cookie，也不执行非官方转存或跨账号秒传。TMDB 只提供官方榜单元数据，不会生成播放资源；豆瓣与 SubHD 无已确认的官方接入接口，因此不自动抓取，只保留人工访问入口。官方服务政策与额度以平台为准。</p></section>';

    /* 下载任务 */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + ico('download') + '下载任务<span class="section-note" style="font-weight:400;margin-left:7px">排队 ' + (cj.queued || 0) + ' · 下载中 ' + (cj.downloading || 0) + ' · 已完成 ' + (cj.completed || 0) + ' · 失败 ' + (cj.failed || 0) + '</span></h2></div>' + ((cj.completed || 0) + (cj.failed || 0) > 0 ? '<button class="btn btn-outline btn-sm" data-action="clear-finished">' + ico('trash') + '清理已结束任务</button>' : '') + '</div><div class="panel"><div class="jobs-wrap">';
    if (!jobs.length) html += '<div class="panel-empty">还没有下载任务。新增一个采集来源，或粘贴一个音视频直链，Lumen 会在后台下载并自动入库。</div>';
    else jobs.slice(0, 80).forEach(function (j) {
      var pct = j.BytesTotal > 0 ? Math.min(100, j.BytesDone / j.BytesTotal * 100) : 0, active = j.Status === 'downloading';
      html += '<div class="panel-row"><div class="row-icon">' + ico('download') + '</div><div class="row-main"><div class="row-title">' + esc(j.Title || j.FileName || '未命名任务') + badge(JOB_STATUS, j.Status) + (j.Attempts > 1 ? '<span class="badge gray">第 ' + j.Attempts + ' 次尝试</span>' : '') + '</div><div class="row-sub">' + esc(KIND_LABEL[j.Kind] || j.Kind || '下载') + ' · ' + (j.BytesTotal > 0 ? esc(fmtBytes(j.BytesDone)) + ' / ' + esc(fmtBytes(j.BytesTotal)) : j.Status === 'queued' ? '等待领取' : esc(fmtBytes(j.BytesDone))) + (j.FinishedAt ? ' · ' + esc(fmtWhen(j.FinishedAt)) : '') + '</div>' + (active || j.BytesDone > 0 ? '<div class="progress-bar"><span style="width:' + pct.toFixed(1) + '%"></span></div>' : '') + (j.Error ? '<div class="error-text">' + ico('alert') + ' ' + esc(j.Error) + '</div>' : '') + (j.TargetPath ? '<div class="paths">' + ico('folder') + ' ' + esc(j.TargetPath) + '</div>' : '') + '</div><div class="row-actions">' + (j.Status === 'failed' ? '<button class="btn btn-outline btn-sm" data-action="retry-job" data-id="' + esc(j.Id) + '">' + ico('refresh') + '重试</button>' : '') + (j.Status === 'failed' || j.Status === 'completed' ? '<button class="icon-btn" data-action="delete-job" data-id="' + esc(j.Id) + '" aria-label="移除任务记录" title="移除记录">' + ico('trash') + '</button>' : '') + '</div></div>';
    });
    html += '</div></div><p class="admin-note">下载先写入同目录临时文件，完成后原子改名并触发媒体库扫描；同名文件不会被覆盖，而是自动追加序号。失败任务可手动重试，移除任务记录本身不会删除已下载的文件。只有主动开启「回收下载媒体」后新完成并登记的下载才会进入回收账本，既有本地文件不会自动清理。</p></section>';

    /* 字幕任务 */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + ico('subtitles') + '字幕任务<span class="section-note" style="font-weight:400;margin-left:7px">排队 ' + (cs.queued || 0) + ' · 匹配中 ' + (cs.working || 0) + ' · 已保存 ' + (cs.completed || 0) + ' · 未找到 ' + (cs.not_found || 0) + ' · 失败 ' + (cs.failed || 0) + '</span></h2></div><div class="actions"><button class="btn btn-outline btn-sm" data-action="scan-subs" data-provider="opensubtitles">' + ico('subtitles') + '扫描缺失 · OpenSubtitles</button><button class="btn btn-outline btn-sm" data-action="scan-subs" data-provider="assrt">' + ico('subtitles') + '扫描缺失 · Assrt</button></div></div><div class="panel"><div class="jobs-wrap">';
    if (!subs.length) html += '<div class="panel-empty">还没有字幕任务。先在下方填写至少一个字幕服务的凭据，然后点击「扫描缺失」，为已入库且缺少中文字幕的电影与剧集自动匹配。</div>';
    else subs.slice(0, 80).forEach(function (s) {
      var active = s.Status === 'queued' || s.Status === 'working';
      html += '<div class="panel-row"><div class="row-icon music">' + ico('subtitles') + '</div><div class="row-main"><div class="row-title">' + esc(providerLabel(s.Provider)) + badge(SUB_STATUS, s.Status) + (s.Language ? '<span class="badge blue">' + esc(s.Language) + '</span>' : '') + '</div><div class="row-sub">条目 <span class="mono">' + esc(String(s.ItemId || '').slice(0, 12)) + '</span> · 请求语言 ' + esc(s.Languages || set.DefaultLanguages || 'zh-cn,zh-tw') + ' · ' + esc(fmtWhen(s.UpdatedAt || s.CreatedAt)) + '</div>' + (s.Error ? '<div class="' + (s.Status === 'not_found' ? 'row-sub' : 'error-text') + '">' + (s.Status === 'not_found' ? '' : ico('alert') + ' ') + esc(s.Error) + '</div>' : '') + (s.FilePath ? '<div class="paths">' + ico('folder') + ' ' + esc(s.FilePath) + '</div>' : '') + '</div><div class="row-actions">' + ((s.Status === 'failed' || s.Status === 'not_found') ? '<button class="btn btn-outline btn-sm" data-action="retry-sub" data-id="' + esc(s.Id) + '">' + ico('refresh') + '重试</button>' : '') + (!active ? '<button class="icon-btn" data-action="delete-sub" data-id="' + esc(s.Id) + '" aria-label="移除字幕任务记录" title="移除记录">' + ico('trash') + '</button>' : '') + '</div></div>';
    });
    html += '</div></div><p class="admin-note">只处理已入库的电影和剧集；已有中文字幕（zh、chs、cht、chi、zho 等）的条目会跳过。找到的字幕会校验时间轴并转为 UTF-8 并保存为 SRT：本地媒体保存在视频同目录，虚拟链接条目保存在数据目录的 subtitles 文件夹；不覆盖已有字幕文件，也不会修改视频。字幕回收仅针对 Lumen 自己新保存的副本，且需显式开启。Assrt 字幕服务由 assrt.net 提供。在线字幕源均为第三方服务，实际可用性与下载额度取决于你的网络和账号。</p></section>';

    /* 字幕服务设置 */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + ico('key') + '字幕服务与自动匹配</h2><p class="section-note" style="margin:3px 0 0">凭据仅保存在本机数据库，不会回传到浏览器；已保存的密钥只显示为「已配置」，留空表示保持不变。</p></div></div><form id="settings-form" class="admin-grid" autocomplete="off"><div class="panel settings-box"><h3>OpenSubtitles</h3><p class="desc">REST API v1 · 支持电影与剧集，中文优先。使用 API Key；可再填写账号以提升每日下载额度。</p><div class="form-grid"><div class="field"><label for="set-os-key">API Key <small>' + (set.OpenSubtitlesApiKeyConfigured ? '已配置' : '未配置') + '</small></label><input id="set-os-key" type="password" autocomplete="new-password" placeholder="' + (set.OpenSubtitlesApiKeyConfigured ? '已保存，留空保持不变' : '粘贴 OpenSubtitles API Key') + '"></div><div class="form-cols"><div class="field"><label for="set-os-user">用户名 <small>可选</small></label><input id="set-os-user" type="text" autocomplete="off" value="' + esc(set.OpenSubtitlesUsername || '') + '" placeholder="OpenSubtitles 账号用户名"></div><div class="field"><label for="set-os-pass">密码 <small>' + (set.OpenSubtitlesPasswordConfigured ? '已配置' : '可选') + '</small></label><input id="set-os-pass" type="password" autocomplete="new-password" placeholder="' + (set.OpenSubtitlesPasswordConfigured ? '已保存，留空保持不变' : '账号密码') + '"></div></div><div class="field"><label for="set-os-base">API 地址 <small>可选</small></label><input id="set-os-base" type="text" value="' + esc(set.OpenSubtitlesApiBase || '') + '" placeholder="https://api.opensubtitles.com/api/v1"><span class="hint">留空使用官方默认地址。也可填入兼容的自建代理地址。</span></div></div><div class="actions" style="margin-top:16px"><button class="btn btn-outline btn-sm" type="button" data-action="clear-os">清除 OpenSubtitles 凭据</button></div></div>';
    html += '<div class="panel settings-box"><h3>Assrt 射手字幕</h3><p class="desc">中文资源较丰富。需要 Assrt API Token，搜索与下载额度以服务方说明为准。</p><div class="form-grid"><div class="field"><label for="set-assrt-token">API Token <small>' + (set.AssrtTokenConfigured ? '已配置' : '未配置') + '</small></label><input id="set-assrt-token" type="password" autocomplete="new-password" placeholder="' + (set.AssrtTokenConfigured ? '已保存，留空保持不变' : '粘贴 Assrt API Token') + '"></div><div class="field"><label for="set-assrt-base">API 地址 <small>可选</small></label><input id="set-assrt-base" type="text" value="' + esc(set.AssrtApiBase || '') + '" placeholder="https://api.assrt.net"><span class="hint">留空使用官方默认地址。字幕服务由 assrt.net 提供。</span></div></div><div class="actions" style="margin-top:16px"><button class="btn btn-outline btn-sm" type="button" data-action="clear-assrt">清除 Assrt 凭据</button></div></div>';
    html += '<div class="panel settings-box" style="grid-column:1/-1"><h3>自动匹配策略</h3><p class="desc">开启后，Lumen 在每次新下载的媒体入库后，自动为缺少中文字幕的影视排队匹配。</p><div class="form-grid"><label class="check"><input id="set-auto-subs" type="checkbox"' + (set.AutoSubtitles ? ' checked' : '') + '><span>新下载的影视入库后，自动寻找中文字幕</span></label><div class="form-cols"><div class="field"><label>轮询间隔</label><input type="text" disabled value="每 ' + (set.PollSeconds || 60) + ' 秒检查一次采集来源"><span class="hint">通过环境变量 LUMEN_AUTOMATION_POLL_SECS 调整，重启后生效。</span></div><div class="field"><label>单文件下载上限</label><input type="text" disabled value="' + (set.MaxDownloadMiB || 8192) + ' MB"><span class="hint">通过 LUMEN_MAX_DOWNLOAD_MB 调整；超出上限的任务会失败并说明原因。</span></div></div><div class="field"><label>默认字幕语言</label><input type="text" disabled value="' + esc(set.DefaultLanguages || 'zh-cn,zh-tw,zh') + '"><span class="hint">优先简体与繁体中文，通过 LUMEN_SUBTITLE_LANGUAGES 调整。</span></div></div><div class="actions" style="margin-top:18px"><button class="btn btn-primary" type="submit">' + ico('check') + '保存字幕设置</button></div></div></form>';
    html += '<div class="admin-note">边界与安全：所有来源均只使用官方公开接口；不抓取登录 Cookie、不逆向私有分享接口、不绕过验证码，不保存个人 Telegram 账号会话。管理员页面与设置接口在局域网内免登录开放，请只在可信局域网使用。115 官方开放平台曾公告服务调整，令牌是否可用取决于官方当前政策；Telegram 云 Bot API 的文件大小也受官方限制。外部 TMDB、SubHD 或来源链接的可用性取决于你的网络与平台政策。</div>';
    html += window.LumenAdminV03.extraAdmin(o, a);
    html += window.LumenAdminV04.extraAdmin(o, a);
    html += window.LumenAdminV05.extraAdmin(o, a);
    html += '<div class="about-strip"><span>' + esc(o.ServerName || 'Lumen') + ' · v' + esc(o.Version || '') + '</span><span>访问方式：局域网免登录</span><span>已运行 ' + esc(fmtUptime(o.UptimeSeconds)) + '</span><span>链接按需流式 · 观看后按策略回收 · Emby + Subsonic 双协议 · 纯 Rust · 无转码</span></div>';
    $('#view').innerHTML = html; if (window.LumenAdminV03.polish) window.LumenAdminV03.polish(); if (window.LumenAdminV04.polish) window.LumenAdminV04.polish(); if (window.LumenAdminV05.polish) window.LumenAdminV05.polish(); scheduleAdminRefresh();
  }

  /* 弹窗与表单 */
  function modalHead(iconName, eyebrow, title) { return '<div class="modal-head"><div><span class="eyebrow">' + ico(iconName) + esc(eyebrow) + '</span><h2>' + esc(title) + '</h2></div><button type="button" class="icon-btn" data-close="modal" aria-label="关闭弹窗">' + ico('close') + '</button></div>'; }
  function openModal(html, wide) { var card = $('#modal-card'); card.className = 'modal-card' + (wide ? ' wide' : ''); card.innerHTML = html; state.modalResolve = null; $('#modal').classList.remove('hidden'); lockBody(); }
  function closeModal(result) { var m = $('#modal'); if (m.classList.contains('hidden')) return; m.classList.add('hidden'); $('#modal-card').innerHTML = ''; var resolve = state.modalResolve; state.modalResolve = null; lockBody(); if (resolve) resolve(!!result); }
  function modalError(msg) { var e = $('#modal-error'); if (!e) return; if (msg) { e.textContent = msg; e.classList.remove('hidden'); } else e.classList.add('hidden'); }
  function confirmDialog(title, message, confirmLabel, danger) {
    return new Promise(function (resolve) {
      openModal(modalHead(danger ? 'alert' : 'info', '请确认', title) + '<p class="modal-text">' + message + '</p><div class="modal-actions"><button type="button" class="btn btn-outline" data-close="modal">取消</button><button type="button" class="btn ' + (danger ? 'btn-danger' : 'btn-primary') + '" data-modal-confirm>' + esc(confirmLabel || '确认') + '</button></div>');
      state.modalResolve = resolve;
    });
  }
  function setBusy(btn, busy) { if (!btn) return; if (busy) { if (!btn.dataset.original) btn.dataset.original = btn.innerHTML; btn.disabled = true; btn.innerHTML = '<span class="spinner"></span>请稍候…'; } else { btn.disabled = false; if (btn.dataset.original) btn.innerHTML = btn.dataset.original; } }

  function sourceConfigFields(kind, cfg, editing) {
    if (kind === 'tmdb') return window.LumenAdminV03.tmdbFields(cfg);
    cfg = cfg || {}; var ph = editing ? '已保存时留空，保持不变' : '';
    if (kind === 'rss' || kind === 'atom') return '<div class="field"><label for="src-url">订阅地址</label><input id="src-url" type="url" required value="' + esc(cfg.url || '') + '" placeholder="https://example.com/feed.xml 或 podcast RSS 地址"><span class="hint">支持 RSS 2.0 与 Atom，读取条目中的音视频附件或媒体链接。只抓取订阅中公开的内容。</span></div><div class="field"><label for="src-url-title">自定义名称 <small>可选</small></label><input id="src-url-title" type="text" value="' + esc(cfg.title || '') + '" placeholder="留空则使用订阅标题"></div>';
    if (kind === 'url') return '<div class="field"><label for="src-url">音视频直链</label><input id="src-url" type="url" required value="' + esc(cfg.url || '') + '" placeholder="https://example.com/video.mp4"><span class="hint">支持常见的 MP4 / MKV / WebM / MP3 / FLAC 等音视频文件直链。默认只登记为链接条目，媒体不下载到本机；同一链接经去重后不会重复登记。</span></div>';
    if (kind === 'telegram') return '<div class="info-box"><b>官方 Bot API 模式：</b>在 @BotFather 创建机器人并设为频道管理员，然后把机器人收到的频道消息转发给 Lumen。只读取加入后的新帖，不读取历史消息；Telegram 云 Bot API 单文件下载上限约 20 MB，大文件可填写自建 Local Bot API 地址。</div><div class="field"><label for="src-tg-token">机器人 Token</label><input id="src-tg-token" type="password" autocomplete="new-password"' + (editing ? '' : ' required') + ' placeholder="' + (ph || '例如 123456:ABC…（仅保存在本机）') + '"><span class="hint">只接受频道帖子中的视频、音频与文件附件；图片、文字与不支持的附件会被忽略。</span></div><div class="field"><label for="src-tg-chat">频道 ID 或用户名</label><input id="src-tg-chat" type="text" required value="' + esc(cfg.chat_id || '') + '" placeholder="-1001234567890 或 @your_channel"><span class="hint">必须是机器人担任管理员的频道；编辑过的帖子会更新原条目而不会重复入库。</span></div><div class="field"><label for="src-tg-base">Bot API 地址 <small>可选</small></label><input id="src-tg-base" type="url" value="' + esc(cfg.api_base || '') + '" placeholder="https://api.telegram.org"><span class="hint">使用自建 Local Bot API 时填写其根地址（如 http://127.0.0.1:8081），留空使用官方云 API。</span></div>';
    if (kind === 'cloud115') return '<div class="info-box"><b>115 官方开放接口模式：</b>Lumen 通过 proapi.115.com 的开放接口列举你授权账号下的自有文件并解析下载地址，不解析他人分享链接，不使用 Cookie 或私有接口。官方开放平台曾公告服务调整，实际可用性取决于官方当前政策。令牌过期后需要重新获取并更新。</div><div class="field"><label for="src-115-token">访问令牌 Access Token</label><input id="src-115-token" type="password" autocomplete="new-password"' + (editing ? '' : ' required') + ' placeholder="' + (ph || '填写 115 开放平台 OAuth 访问令牌') + '"><span class="hint">令牌仅保存在本机数据库，不会显示在界面或任务记录中。</span></div><div class="field"><label for="src-115-folder">目录 ID <small>可选</small></label><input id="src-115-folder" type="text" inputmode="numeric" value="' + esc(cfg.folder_id == null ? '' : cfg.folder_id) + '" placeholder="留空或 0 表示根目录"><span class="hint">只读取指定目录下你有权访问的视频与音频文件，具体收录方式由下方「收录方式」决定。令牌过期后需重新填写。</span></div>';
    return '';
  }
  function renderSourceConfig(kind, cfg, editing) { $('#src-config').innerHTML = sourceConfigFields(kind, cfg, editing); if (kind === 'tmdb') window.LumenAdminV03.syncTmdbCharts(); if (window.LumenAdminV05) window.LumenAdminV05.decorateSourceConfig(kind, cfg || {}, editing); }
  function openSourceForm(src, defaultKind) {
    state.editingSourceId = src ? src.Id : null;
    var libs = (state.overview && state.overview.Libraries) || [], kind = src ? src.Kind : (defaultKind || 'rss'), cfg = src ? (src.Config || {}) : {}, isTmdb = kind === 'tmdb';
    if (!libs.length && !isTmdb) { toast('请先添加一个媒体库，作为链接条目的归属库或下载目标。', 'err'); return; }
    var opts = isTmdb ? '<option value="">不绑定媒体库（仅缓存目录元数据）</option>' : '';
    opts += libs.map(function (l) { return '<option value="' + esc(l.Id) + '"' + ((src && src.TargetLibraryId === l.Id) ? ' selected' : '') + '>' + esc(l.Name) + '（' + libTypeLabel(l.CollectionType) + '）</option>'; }).join('');
    var kinds = [['rss','RSS 订阅'],['atom','Atom 订阅'],['url','音视频直链'],['telegram','Telegram 频道（官方 Bot API）'],['cloud115','115 网盘（官方开放接口）'],['openlist','OpenList 目录（已启用的网盘聚合连接）'],['tmdb','TMDB 官方目录（仅元数据）']];
    var delivery = cfg.delivery === 'download' ? 'download' : 'link';
    var deliveryField = isTmdb ? '' : '<div class="field"><label for="src-delivery">收录方式</label><select id="src-delivery"><option value="link"' + (delivery === 'link' ? ' selected' : '') + '>仅登记链接，按需流式播放（推荐，不落盘媒体文件）</option><option value="download"' + (delivery === 'download' ? ' selected' : '') + '>显式下载文件到目标媒体库</option></select><span class="hint">链接模式只存数据库索引与元数据，播放时由 Lumen 代理转发原始字节流；选择下载则沿用原子落盘与断点清理策略。</span></div>';
    var html = modalHead(isTmdb ? 'film' : 'cloud', src ? '编辑采集来源' : '新增采集来源', src ? src.Name : (isTmdb ? '订阅 TMDB 官方榜单元数据' : '发现内容，登记链接或下载入库')) + '<form id="source-form" class="form-grid" autocomplete="off"><div class="form-cols"><div class="field"><label for="src-name">来源名称</label><input id="src-name" type="text" required maxlength="100" value="' + esc(src ? src.Name : '') + '" placeholder="' + (isTmdb ? '例如：本周热门电影' : '例如：周末电影订阅') + '"></div><div class="field"><label for="src-kind">来源类型</label><select id="src-kind"' + (src ? ' disabled' : '') + '>' + kinds.map(function (k) { return '<option value="' + k[0] + '"' + (kind === k[0] ? ' selected' : '') + '>' + k[1] + '</option>'; }).join('') + '</select></div></div><div class="form-cols"><div class="field"><label for="src-target">' + (isTmdb ? '关联媒体库（可选）' : '目标媒体库') + '</label><select id="src-target"' + (isTmdb ? '' : ' required') + '>' + opts + '</select></div><div class="field"><label>启用状态</label><label class="check" style="height:39px"><input id="src-enabled" type="checkbox"' + ((!src || src.Enabled) ? ' checked' : '') + '><span>启用并定时自动检查</span></label></div></div>' + deliveryField + '<div class="form-divider"></div><div id="src-config" class="form-grid">' + sourceConfigFields(kind, cfg, !!src) + '</div><div id="modal-error" class="error-box hidden"></div><div class="modal-actions"><button type="button" class="btn btn-outline" data-close="modal">取消</button><button type="submit" class="btn btn-primary">' + ico('check') + (src ? '保存修改' : '添加并立即检查') + '</button></div></form>';
    openModal(html, true);
    if (isTmdb) window.LumenAdminV03.syncTmdbCharts();
    if (window.LumenAdminV05) window.LumenAdminV05.decorateSourceForm(src);
  }
  function openLibraryForm(lib) {
    state.editingLibraryId = lib ? lib.Id : null;
    var type = lib ? lib.CollectionType : 'movies', mixed = type === 'mixed';
    var html = modalHead('library', lib ? '编辑媒体库' : '新增媒体库', lib ? lib.Name : '整理本地媒体或纯链接索引') + '<form id="library-form" class="form-grid" autocomplete="off"><div class="form-cols"><div class="field"><label for="lib-name">媒体库名称</label><input id="lib-name" type="text" required maxlength="80" value="' + esc(lib ? lib.Name : '') + '" placeholder="例如：电影"></div><div class="field"><label for="lib-type">内容类型</label><select id="lib-type"' + (lib ? ' disabled' : '') + '><option value="movies"' + (type === 'movies' ? ' selected' : '') + '>电影（本地文件夹 / .strm）</option><option value="tvshows"' + (type === 'tvshows' ? ' selected' : '') + '>剧集（本地文件夹 / .strm）</option><option value="music"' + (type === 'music' ? ' selected' : '') + '>音乐（本地文件夹 / .strm）</option><option value="mixed"' + (mixed ? ' selected' : '') + '>纯链接库（只收录虚拟链接，不扫描目录）</option></select></div></div><div class="field" id="lib-paths-field"' + (mixed ? ' hidden' : '') + '><label for="lib-paths">文件夹路径 <small>每行一个</small></label><textarea id="lib-paths" rows="4" spellcheck="false"' + (mixed ? '' : ' required') + ' placeholder="D:\\Media\\Movies">' + esc(lib ? (lib.Paths || []).join('\n') : '') + '</textarea><span class="hint">电影、剧集和音乐库填写运行 Lumen 的设备上的真实绝对路径，目录必须已存在。可在目录内放极小的 .strm 文本，每行一个 http(s) 音视频链接，无需保存大文件；纯链接库不需要文件夹。类型创建后不可更改。</span></div><div class="info-box">添加或修改本地路径会立即扫描，由纯 Rust 内置探测读取容器、字幕轨与基础标签；纯链接库不触发磁盘扫描。删除媒体库只移除索引，不会删除磁盘上的文件、上游链接或已保存字幕。</div><div id="modal-error" class="error-box hidden"></div><div class="modal-actions"><button type="button" class="btn btn-outline" data-close="modal">取消</button><button type="submit" class="btn btn-primary">' + ico('check') + (lib ? (mixed ? '保存链接库' : '保存并重新扫描') : (mixed ? '创建纯链接库' : '创建并扫描')) + '</button></div></form>';
    openModal(html, true);
  }
  function findSource(id) { return ((state.auto && state.auto.Sources) || []).filter(function (s) { return s.Id === id; })[0]; }
  function findLib(id) { return ((state.overview && state.overview.Libraries) || []).filter(function (l) { return l.Id === id; })[0]; }
  function closeSidebar() { document.body.classList.remove('nav-open'); }
  function hydrate() { document.querySelectorAll('[data-ico]').forEach(function (el) { el.innerHTML = ico(el.getAttribute('data-ico')); }); }

  function submitSource(form, editingId) {
    var src = editingId ? findSource(editingId) : null, kind = src ? src.Kind : $('#src-kind').value, cfg = {}, isTmdb = kind === 'tmdb';
    var name = $('#src-name').value.trim(), target = $('#src-target').value, enabled = $('#src-enabled').checked;
    if (!name) return modalError('请填写来源名称。');
    if (!isTmdb && !target) return modalError('请选择一个目标媒体库。');
    if (kind === 'tmdb') {
      var media = $('#src-tmdb-type').value, chart = $('#src-tmdb-chart').value, pages = Number($('#src-tmdb-pages').value);
      if (media !== 'movie' && media !== 'tv') return modalError('请选择电影或剧集目录。');
      if (!chart) return modalError('请选择 TMDB 官方榜单。');
      if (!Number.isInteger(pages) || pages < 1 || pages > 3) return modalError('抓取页数请填写 1 到 3 之间的整数。');
      cfg.media_type = media; cfg.chart = chart; cfg.pages = pages;
    } else if (kind === 'rss' || kind === 'atom') {
      var url = $('#src-url').value.trim(); if (!url) return modalError('请填写订阅地址。'); try { var u = new URL(url); if (u.protocol !== 'http:' && u.protocol !== 'https:') throw 0; } catch (e) { return modalError('订阅地址必须是有效的 http 或 https 链接。'); }
      cfg.url = url; var tt = $('#src-url-title').value.trim(); if (tt) cfg.title = tt; else if (src) cfg.title = null;
    } else if (kind === 'url') {
      var u2 = $('#src-url').value.trim(); if (!u2) return modalError('请填写音视频直链。'); try { var u3 = new URL(u2); if (u3.protocol !== 'http:' && u3.protocol !== 'https:') throw 0; } catch (e) { return modalError('直链必须是有效的 http 或 https 地址。'); }
      cfg.url = u2;
    } else if (kind === 'telegram') {
      var tok = $('#src-tg-token').value.trim(), chat = $('#src-tg-chat').value.trim(); if (!src && !tok) return modalError('请填写 Telegram 机器人 Token。'); if (!chat) return modalError('请填写频道 ID 或 @用户名。'); if (tok) cfg.bot_token = tok; cfg.chat_id = chat; cfg.api_base = $('#src-tg-base').value.trim();
    } else if (kind === 'cloud115') {
      var t115 = $('#src-115-token').value.trim(); if (!src && !t115) return modalError('请填写 115 开放平台访问令牌。'); if (t115) cfg.access_token = t115; cfg.folder_id = $('#src-115-folder').value.trim() || '0'; if ($('#src-115-base')) cfg.api_base = $('#src-115-base').value.trim();
    } else if (kind === 'openlist') { /* 目录连接与路径由 v0.5 扩展读取。 */
    } else return modalError('未知的来源类型。');
    if (!isTmdb) { cfg.delivery = $('#src-delivery').value; if (window.LumenAdminV05) { var ext = window.LumenAdminV05.readSourceForm(kind); if (ext.error) return modalError(ext.error); Object.assign(cfg, ext.values); } }
    var btn = form.querySelector('button[type=submit]'); setBusy(btn, true); modalError('');
    var body = { name: name, config: cfg, target_library_id: target || '', enabled: enabled };
    var task = src ? api('/lumen/admin/sources/' + encodeURIComponent(src.Id), { method: 'PATCH', body: body }) : api('/lumen/admin/sources', { method: 'POST', body: Object.assign({ kind: kind }, body) });
    return task.then(function () { closeModal(); toast(src ? '来源已保存，将在下次检查时生效' : isTmdb ? '目录订阅已添加，正在后台拉取官方榜单' : cfg.delivery === 'download' ? '来源已添加，正在后台检查并下载' : cfg.delivery === 'transfer' ? '来源已添加，正在后台检查并转存到所选存储' : '来源已添加，正在后台检查并登记链接', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); modalError(e.message); });
  }
  function submitLibrary(form, editingId) {
    var lib = editingId ? findLib(editingId) : null, name = $('#lib-name').value.trim(), type = lib ? lib.CollectionType : $('#lib-type').value, mixed = type === 'mixed';
    var paths = mixed ? [] : $('#lib-paths').value.split(/\r?\n/).map(function (p) { return p.trim(); }).filter(Boolean);
    if (!name) return modalError('请填写媒体库名称。'); if (!mixed && !paths.length) return modalError('请至少填写一个文件夹路径；只想收录链接请选择纯链接库。');
    var btn = form.querySelector('button[type=submit]'); setBusy(btn, true); modalError('');
    var task = lib ? api('/lumen/admin/libraries/' + encodeURIComponent(lib.Id), { method: 'PUT', body: { name: name, paths: paths } }) : api('/lumen/admin/libraries', { method: 'POST', body: { name: name, collection_type: type, paths: paths } });
    return task.then(function () { closeModal(); toast(lib ? (mixed ? '链接库名称已保存' : '媒体库已保存，正在重新扫描') : (mixed ? '纯链接库已创建，等待来源登记链接' : '媒体库已创建，正在扫描'), 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); modalError(e.message); });
  }
  function saveSettings(btn) {
    var body = { auto_subtitles: $('#set-auto-subs').checked, os_username: $('#set-os-user').value.trim(), os_api_base: $('#set-os-base').value.trim(), assrt_api_base: $('#set-assrt-base').value.trim() };
    var osKey = $('#set-os-key').value.trim(), osPass = $('#set-os-pass').value, assrt = $('#set-assrt-token').value.trim();
    if (osKey) body.os_api_key = osKey; if (osPass) body.os_password = osPass; if (assrt) body.assrt_token = assrt;
    setBusy(btn, true);
    return api('/lumen/admin/settings', { method: 'PUT', body: body }).then(function () { toast('字幕设置已保存', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); toast(e.message, 'err'); });
  }

  function handleAction(action, btn, event) {
    var id = btn ? btn.getAttribute('data-id') : '', p;
    if (action === 'retry') return renderRoute();
    if (action === 'retry-init') return boot();
    if (action === 'scroll-libs') { var sec = document.getElementById('libs-section'); if (sec) sec.scrollIntoView({ behavior: 'smooth', block: 'start' }); return; }
    if (action === 'goto-admin') { if (state.route.name === 'admin') return loadAdmin(state.seq); location.hash = '#/admin'; return; }
    if (action === 'goto-home') { location.hash = '#/'; return; }
    if (action === 'reload-admin') { setBusy(btn, true); return loadAdmin(state.seq).then(function () { toast('状态已刷新', 'ok'); }, function (e) { setBusy(btn, false); toast(e.message, 'err'); }); }
    if (action === 'add-source') return openSourceForm(null, btn.getAttribute('data-kind') || 'rss');
    if (action === 'edit-source') { var s = findSource(id); if (s) openSourceForm(s); return; }
    if (action === 'delete-source') { var ds = findSource(id); if (!ds) return; return confirmDialog('删除采集来源', '确定删除「' + esc(ds.Name) + '」吗？已下载的文件与已登记的链接条目不会被删除；未完成的下载任务记录仍保留，但之后不会再从该来源新增条目。', '删除来源', true).then(function (ok) { if (!ok) return; return api('/lumen/admin/sources/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () { toast('来源已删除', 'ok'); return loadAdmin(state.seq); }); }).catch(function (e) { toast(e.message, 'err'); }); }
    if (action === 'poll-source') { setBusy(btn, true); return api('/lumen/admin/sources/' + encodeURIComponent(id) + '/poll', { method: 'POST' }).then(function (r) { r = r || {}; if (r.Ok === false) toast(r.Error || '检查失败，请查看来源状态。', 'err'); else toast('检查完成：发现 ' + (r.Discovered || 0) + ' 条，登记链接 ' + (r.Linked || 0) + ' 条，排队下载 ' + (r.Queued || 0) + ' 条，跳过 ' + (r.Skipped || 0) + ' 条' + (r.Warnings && r.Warnings.length ? '，' + r.Warnings.length + ' 条提醒' : ''), r.Partial ? 'err' : 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); toast(e.message, 'err'); }); }
    if (action === 'add-library') return openLibraryForm(null);
    if (action === 'edit-library') { var l = findLib(id); if (l) openLibraryForm(l); return; }
    if (action === 'delete-library') { var dl = findLib(id); if (!dl) return; return confirmDialog('删除媒体库', '确定删除媒体库「' + esc(dl.Name) + '」吗？只会移除 Lumen 的索引与观看记录，<b>不会删除磁盘上的任何文件</b>。', '删除媒体库', true).then(function (ok) { if (!ok) return; return api('/lumen/admin/libraries/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () { toast('媒体库已删除，原文件未受影响', 'ok'); return loadAdmin(state.seq); }); }).catch(function (e) { toast(e.message, 'err'); }); }
    if (action === 'scan-lib') { var sl = findLib(id); if (sl && sl.CollectionType === 'mixed') { toast('纯链接库不扫描本地文件夹；链接由采集来源按需登记。', 'err'); return; } setBusy(btn, true); return api('/lumen/admin/libraries/' + encodeURIComponent(id) + '/scan', { method: 'POST' }).then(function (r) { r = r || {}; toast('扫描完成：共 ' + (r.item_count || 0) + ' 项，媒体文件 ' + (r.media_files || 0) + ' 个' + (r.removed_count ? '，移除 ' + r.removed_count + ' 项失效条目' : '') + (r.warnings && r.warnings.length ? '，' + r.warnings.length + ' 条提醒' : ''), 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); toast(e.message, 'err'); }); }
    if (action === 'retry-job') { setBusy(btn, true); return api('/lumen/admin/jobs/' + encodeURIComponent(id) + '/retry', { method: 'POST' }).then(function () { toast('已重新排队', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); toast(e.message, 'err'); }); }
    if (action === 'delete-job') return api('/lumen/admin/jobs/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () { toast('任务记录已移除', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { toast(e.message, 'err'); });
    if (action === 'clear-finished') return confirmDialog('清理已结束任务', '将移除所有已完成和已失败的任务记录，不会删除已下载的文件。确定继续吗？', '清理记录', false).then(function (ok) { if (!ok) return; return api('/lumen/admin/jobs/clear-finished', { method: 'POST' }).then(function (r) { toast('已清理 ' + ((r && r.Removed) || 0) + ' 条任务记录', 'ok'); return loadAdmin(state.seq); }); }).catch(function (e) { toast(e.message, 'err'); });
    if (action === 'scan-subs') { var prov = btn.getAttribute('data-provider'); setBusy(btn, true); return api('/lumen/admin/subtitles/scan', { method: 'POST', body: { provider: prov } }).then(function (r) { r = r || {}; toast('已为缺少中文字幕的影视排队 ' + (r.Queued || 0) + ' 个字幕任务', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); toast(e.message, 'err'); }); }
    if (action === 'retry-sub') { setBusy(btn, true); return api('/lumen/admin/subtitles/' + encodeURIComponent(id) + '/retry', { method: 'POST' }).then(function () { toast('字幕任务已重新排队', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { setBusy(btn, false); toast(e.message, 'err'); }); }
    if (action === 'delete-sub') return api('/lumen/admin/subtitles/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () { toast('字幕任务记录已移除', 'ok'); return loadAdmin(state.seq); }).catch(function (e) { toast(e.message, 'err'); });
    if (action === 'clear-os') return confirmDialog('清除 OpenSubtitles 凭据', '将移除保存在本机的 OpenSubtitles API Key、账号与密码，之后无法继续用它匹配字幕。', '清除凭据', true).then(function (ok) { if (!ok) return; return api('/lumen/admin/settings', { method: 'PUT', body: { clear_opensubtitles: true } }).then(function () { toast('OpenSubtitles 凭据已清除', 'ok'); return loadAdmin(state.seq); }); }).catch(function (e) { toast(e.message, 'err'); });
    if (action === 'clear-assrt') return confirmDialog('清除 Assrt 凭据', '将移除保存在本机的 Assrt API Token，之后无法继续用它匹配字幕。', '清除凭据', true).then(function (ok) { if (!ok) return; return api('/lumen/admin/settings', { method: 'PUT', body: { clear_assrt: true } }).then(function () { toast('Assrt 凭据已清除', 'ok'); return loadAdmin(state.seq); }); }).catch(function (e) { toast(e.message, 'err'); });
    if (action === 'toggle-fav') return toggleFlag('fav');
    if (action === 'toggle-played') return toggleFlag('played');
    if (action === 'play-detail') { var it = state.detailItem; if (it) { var itemId = it.Id; closeDetail(false); playItem(itemId); } return; }
    if (action === 'retry-play') { var pid = btn.getAttribute('data-id'); closePlayer(false); if (pid) playItem(pid); return; }
  }

  function bindEvents() {
    document.addEventListener('click', function (e) {
      var closer = e.target.closest('[data-close]'); if (closer) { var kind = closer.getAttribute('data-close'); if (kind === 'modal') closeModal(false); else if (kind === 'detail') closeDetail(true); else if (kind === 'player') closePlayer(); return; }
      if (e.target.closest('[data-modal-confirm]')) { closeModal(true); return; }
      var btn = e.target.closest('[data-action]'); if (btn) { e.preventDefault(); handleAction(btn.getAttribute('data-action'), btn, e); return; }
      var ep = e.target.closest('[data-ep]'); if (ep) { var eid = ep.getAttribute('data-ep'); closeDetail(false); playItem(eid); return; }
      var card = e.target.closest('[data-item]'); if (card) { openDetail(card.getAttribute('data-item')); return; }
      if (e.target.id === 'detail') closeDetail(true);
      if (e.target.id === 'modal') closeModal(false);
    });
    document.addEventListener('submit', function (e) {
      var f = e.target;
      if (f.id === 'search-form') { e.preventDefault(); var q = $('#search-input').value.trim(); if (q) { var h = '#/search/' + encodeURIComponent(q); if (location.hash === h) handleRoute(); else location.hash = h; } else if (state.route.name === 'search') { location.hash = '#/'; } return; }
      if (f.id === 'source-form') { e.preventDefault(); submitSource(f, state.editingSourceId); return; }
      if (f.id === 'library-form') { e.preventDefault(); submitLibrary(f, state.editingLibraryId); return; }
      if (f.id === 'settings-form') { e.preventDefault(); saveSettings(f.querySelector('button[type=submit]')); return; }
    });
    document.addEventListener('change', function (e) { if (e.target.id === 'src-kind') renderSourceConfig(e.target.value, {}, !state.editingSourceId); });
    $('#menu-btn').addEventListener('click', function () { document.body.classList.toggle('nav-open'); });
    $('#scrim').addEventListener('click', closeSidebar);
    $('#sidebar').addEventListener('click', function (e) { if (e.target.closest && e.target.closest('a[href]')) closeSidebar(); });
    $('#search-input').addEventListener('input', function () { $('#search-clear').hidden = !this.value; });
    $('#search-clear').addEventListener('click', function () { $('#search-input').value = ''; this.hidden = true; if (state.route.name === 'search') location.hash = '#/'; $('#search-input').focus(); });
    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape') { if (!$('#modal').classList.contains('hidden')) closeModal(false); else if (!$('#player').classList.contains('hidden')) closePlayer(); else if (!$('#detail').classList.contains('hidden')) closeDetail(true); return; }
      if ((e.key === 'Enter' || e.key === ' ') && e.target.matches && e.target.matches('article[data-item]')) { e.preventDefault(); openDetail(e.target.getAttribute('data-item')); }
    });
    var v = $('#video');
    v.addEventListener('loadedmetadata', function () { p = state.player; if (p && p.startTicks > 0) { try { v.currentTime = p.startTicks / 1e7; } catch (e) {} } });
    var p = null;
    v.addEventListener('playing', function () { var pl = state.player; if (!pl) return; $('#player-msg').hidden = true; $('#player-hint').textContent = '支持外挂文本字幕 · 播放进度自动保存'; if (!pl.started) reportStart(pl); else reportProgress(pl, 'Unpause'); });
    v.addEventListener('pause', function () { var pl = state.player; if (pl && pl.started && !pl.closing && !v.ended) reportProgress(pl, 'Pause'); });
    v.addEventListener('seeked', function () { var pl = state.player; if (pl && pl.started && !pl.closing) reportProgress(pl, 'Seek'); });
    v.addEventListener('ended', function () { var pl = state.player; if (pl && !pl.closing) { pl.ended = true; reportStop(pl, false); } });
    v.addEventListener('error', function () { var pl = state.player; if (!pl || pl.closing || pl.ended || !v.getAttribute('src')) return; var code = v.error ? v.error.code : 0; playerMessage('这个浏览器无法播放该文件', code === 3 ? '当前浏览器不支持此封装或视频编码。Lumen 只做原画直连，不转码；可以换用支持该格式的浏览器或兼容 Emby 的播放器。' : code === 2 ? '读取媒体时网络中断，请确认文件仍在媒体库中后重试。' : '媒体文件未能载入，可能已移动或格式不受支持。'); });
    window.addEventListener('hashchange', handleRoute);
    window.addEventListener('pagehide', function () { if (state.player && state.player.started) reportStop(state.player, true); });
  }
  function boot() {
    return api('/lumen/admin/overview').then(function (o) {
      state.overview = o; state.user = o.LocalUser || { Id: '', Name: '客厅' };
      $('#side-version').textContent = 'Lumen v' + (o.Version || ''); $('#hello').textContent = '你好，' + state.user.Name; $('#avatar').textContent = String(state.user.Name || '客').slice(0, 1);
      renderNav(); handleRoute();
    }).catch(function (e) { $('#view').innerHTML = errorHtml(e.message); });
  }
  window.LumenAdminV03.attach({ esc:esc, ico:ico, api:api, toast:toast, loadAdmin:loadAdmin, confirmDialog:confirmDialog, setBusy:setBusy, modalError:modalError, openDetail:openDetail, state:function () { return state; } });
  window.LumenAdminV04.attach({ esc:esc, ico:ico, api:api, toast:toast, loadAdmin:loadAdmin, confirmDialog:confirmDialog, setBusy:setBusy, state:function () { return state; } });
  window.LumenAdminV05.attach({ esc:esc, ico:ico, api:api, toast:toast, loadAdmin:loadAdmin, confirmDialog:confirmDialog, setBusy:setBusy, state:function () { return state; } });
  hydrate(); bindEvents(); boot();


})();
