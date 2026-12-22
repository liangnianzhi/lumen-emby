/* Lumen web client — dependency-free, served from the Rust binary. */
(function () {
  'use strict';

  var version = '0.1.0';
  var $ = function (sel, root) { return (root || document).querySelector(sel); };
  var $$ = function (sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); };

  var state = {
    token: null, user: null, server: null, libraries: [], route: { name: 'home' },
    renderSeq: 0, detailSeq: 0, detailItem: null, detailEpisodes: [], player: null,
    adminOverview: null, searchQuery: ''
  };
  try { state.token = localStorage.getItem('lumen.token'); } catch (e) {}
  try { state.user = JSON.parse(localStorage.getItem('lumen.user') || 'null'); } catch (e) { state.user = null; }

  /* ---------- icons ---------- */
  var ICONS = {
    home: '<path d="m3 10 9-7 9 7v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 22V12h6v10"/>',
    heart: '<path d="M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8l1.1 1.1L12 21l7.8-7.5 1.1-1.1a5.5 5.5 0 0 0-.1-7.8z"/>',
    film: '<rect x="2.5" y="3" width="19" height="18" rx="3"/><path d="M7 3v18M17 3v18M2.5 8h4.5M2.5 16h4.5M17 8h4.5M17 16h4.5"/>',
    tv: '<rect x="2" y="6" width="20" height="14" rx="3"/><path d="m8 2 4 4 4-4"/>',
    music: '<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>',
    library: '<path d="M4 19.5V5a2 2 0 0 1 2-2h14v16H6.5A2.5 2.5 0 0 0 4 21.5"/><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/>',
    search: '<circle cx="11" cy="11" r="7.5"/><path d="m21 21-4.8-4.8"/>',
    sliders: '<path d="M4 6h10M18 6h2M4 12h2M10 12h10M4 18h6M14 18h6"/><circle cx="16" cy="6" r="2"/><circle cx="8" cy="12" r="2"/><circle cx="12" cy="18" r="2"/>',
    logout: '<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"/>',
    menu: '<path d="M3 6h18M3 12h18M3 18h18"/>',
    close: '<path d="M18 6 6 18M6 6l12 12"/>',
    play: '<path d="M6 4v16l14-8z"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    trash: '<path d="M3 6h18M8 6V4h8v2M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6M10 11v6M14 11v6"/>',
    edit: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4z"/>',
    refresh: '<path d="M21 12a9 9 0 0 1-15.5 6.2L3 16M3 12a9 9 0 0 1 15.5-6.2L21 8"/><path d="M21 3v5h-5M3 21v-5h5"/>',
    check: '<path d="M20 6 9 17l-5-5"/>',
    checkCircle: '<circle cx="12" cy="12" r="9"/><path d="m8 12 3 3 5-6"/>',
    alert: '<circle cx="12" cy="12" r="9"/><path d="M12 8v5M12 16h.01"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
    chevronRight: '<path d="m9 5 7 7-7 7"/>',
    eye: '<path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
    eyeOff: '<path d="M3 3l18 18M10.6 5.2A10 10 0 0 1 12 5c6.4 0 10 7 10 7a17 17 0 0 1-3 3.8M6.5 6.7A17 17 0 0 0 2 12s3.6 7 10 7a10 10 0 0 0 4.2-.9"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    shield: '<path d="M12 22s8-3.5 8-10V5l-8-3-8 3v7c0 6.5 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>',
    users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.9M16 3.1a4 4 0 0 1 0 7.8"/>',
    user: '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    server: '<rect x="2.5" y="3" width="19" height="7" rx="2"/><rect x="2.5" y="14" width="19" height="7" rx="2"/><path d="M6.5 6.5h.01M6.5 17.5h.01"/>',
    cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>',
    hardDrive: '<path d="M3 13h18M5 13l2-8h10l2 8v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2z"/><path d="M7 16h.01M11 16h.01"/>',
    star: '<path d="m12 2.8 2.9 5.9 6.5.9-4.7 4.6 1.1 6.5-5.8-3-5.8 3 1.1-6.5L2.6 9.6l6.5-.9z"/>',
    download: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3"/>',
    disc: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/>',
    lock: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
    zap: '<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>',
    arrowLeft: '<path d="M19 12H5M12 19l-7-7 7-7"/>',
    grid: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>'
  };
  function icon(name, cls) {
    return '<svg class="ico' + (cls ? ' ' + cls : '') + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + (ICONS[name] || '') + '</svg>';
  }
  function hydrateIcons(root) {
    $$('[data-icon]', root).forEach(function (n) { n.innerHTML = icon(n.getAttribute('data-icon')); });
    $$('[data-icon-btn]', root).forEach(function (n) { n.innerHTML = icon(n.getAttribute('data-icon-btn')); });
  }

  /* ---------- formatting ---------- */
  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }
  function initial(name) { return (String(name || '?').trim().charAt(0) || '?').toUpperCase(); }
  function fmtRuntime(ticks) {
    if (!ticks || ticks <= 0) return '';
    var mins = Math.round(ticks / 600000000);
    if (mins < 60) return mins + ' min';
    var h = Math.floor(mins / 60), m = mins % 60;
    return m ? h + 'h ' + m + 'm' : h + 'h';
  }
  function fmtClock(seconds) {
    if (!isFinite(seconds) || seconds < 0) return '0:00';
    var s = Math.floor(seconds), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    return (h ? h + ':' + String(m).padStart(2, '0') : String(m)) + ':' + String(sec).padStart(2, '0');
  }
  function fmtBytes(n) {
    if (!n) return '0 B';
    var units = ['B', 'KB', 'MB', 'GB', 'TB'], i = Math.min(Math.floor(Math.log(n) / Math.log(1024)), units.length - 1);
    return (n / Math.pow(1024, i)).toFixed(i >= 2 ? 1 : 0) + ' ' + units[i];
  }
  function fmtUptime(seconds) {
    if (seconds == null) return '—';
    var d = Math.floor(seconds / 86400), h = Math.floor((seconds % 86400) / 3600), m = Math.floor((seconds % 3600) / 60);
    if (d > 0) return d + 'd ' + h + 'h';
    if (h > 0) return h + 'h ' + m + 'm';
    return m + 'm ' + Math.floor(seconds % 60) + 's';
  }
  function fmtDate(value) {
    if (!value) return 'Never';
    var date = typeof value === 'number' ? new Date(value * 1000) : new Date(value);
    if (isNaN(date.getTime()) || date.getFullYear() < 2000) return 'Never';
    return date.toLocaleString([], { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  }
  function libTypeLabel(type) {
    if (type === 'movies') return 'Movies';
    if (type === 'tvshows') return 'TV Shows';
    if (type === 'music') return 'Music';
    return 'Mixed media';
  }
  function libIcon(type) { return type === 'movies' ? 'film' : type === 'tvshows' ? 'tv' : type === 'music' ? 'music' : 'library'; }
  function libClass(type) { return type === 'movies' || type === 'tvshows' || type === 'music' ? type : 'other'; }
  function typeLabel(type) {
    var map = { Movie: 'Film', Series: 'Series', Season: 'Season', Episode: 'Episode', MusicArtist: 'Artist', MusicAlbum: 'Album', Audio: 'Track', BoxSet: 'Collection' };
    return map[type] || type || 'Title';
  }
  function itemTypeIcon(type) { return type === 'MusicAlbum' || type === 'Audio' || type === 'MusicArtist' ? 'disc' : type === 'Series' || type === 'Episode' || type === 'Season' ? 'tv' : 'film'; }

  /* ---------- API ---------- */
  function api(path, options) {
    options = options || {};
    var headers = { 'Accept': 'application/json' };
    if (state.token && !options.noToken) headers['X-Emby-Token'] = state.token;
    if (options.headers) { Object.keys(options.headers).forEach(function (k) { headers[k] = options.headers[k]; }); }
    var init = { method: options.method || 'GET', headers: headers };
    if (options.body !== undefined) { headers['Content-Type'] = 'application/json'; init.body = JSON.stringify(options.body); }
    return fetch('/emby' + path, init).catch(function () {
      var netErr = new Error('Cannot reach the Lumen server. Check that it is still running.');
      netErr.status = 0;
      throw netErr;
    }).then(function (res) {
      if (res.status === 204) return null;
      return res.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (e) {}
        if (!res.ok) {
          var msg = (data && (data.error || data.Error || data.message || data.Message)) || (res.status === 401 ? 'Your username or password was not accepted.' : res.status === 403 ? 'You do not have permission to do that.' : 'The server could not complete that request (' + res.status + ').');
          var err = new Error(msg);
          err.status = res.status;
          if (res.status === 401 && state.token && !options.allow401) expireSession();
          throw err;
        }
        return data;
      });
    });
  }
  function authHeader() {
    return 'Emby Client="Lumen Web", Device="Browser", DeviceId="' + getDeviceId() + '", Version="' + version + '"';
  }
  function getDeviceId() {
    var id = null;
    try { id = localStorage.getItem('lumen.deviceId'); } catch (e) {}
    if (!id) {
      var bytes = new Uint8Array(8);
      if (window.crypto && window.crypto.getRandomValues) window.crypto.getRandomValues(bytes);
      else for (var i = 0; i < 8; i++) bytes[i] = Math.floor(Math.random() * 256);
      id = 'lumen-web-' + Array.prototype.map.call(bytes, function (b) { return b.toString(16).padStart(2, '0'); }).join('');
      try { localStorage.setItem('lumen.deviceId', id); } catch (e) {}
    }
    return id;
  }

  /* ---------- toast ---------- */
  var toastTimer = null;
  function toast(message, type) {
    var node = $('#toast');
    node.innerHTML = icon(type === 'error' ? 'alert' : 'checkCircle') + '<span>' + esc(message) + '</span>';
    node.className = 'toast show' + (type === 'error' ? ' error' : '');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { node.className = 'toast' + (type === 'error' ? ' error' : ''); }, 4200);
  }
  function setBusy(btn, busy) {
    if (!btn) return;
    btn.classList.toggle('loading', busy);
    btn.disabled = busy;
  }

  /* ---------- sign in ---------- */
  function fillLoginMeta() {
    var info = state.server || {};
    var name = info.ServerName || 'your media server';
    var sn = $('#login-server-name'); if (sn) sn.textContent = name;
    var ver = $('#login-version'); if (ver) ver.textContent = 'Lumen ' + version;
    document.title = 'Lumen · ' + name;
  }
  function showLogin(message) {
    state.renderSeq++;
    state.detailSeq++;
    closePlayer(false);
    closeDetail();
    closeModal();
    $('#shell').classList.add('hidden');
    $('#login-view').classList.remove('hidden');
    var err = $('#login-error');
    if (message) { err.textContent = message; err.classList.remove('hidden'); } else { err.classList.add('hidden'); }
    fillLoginMeta();
    refreshPublicUsers();
    setTimeout(function () { var u = $('#login-username'); if (u && !u.value) u.focus(); }, 60);
  }
  function refreshPublicUsers() {
    var status = $('#login-status');
    return fetch('/emby/System/Info/Public').then(function (r) { if (!r.ok) throw new Error('offline'); return r.json(); }).then(function (info) {
      state.server = info;
      fillLoginMeta();
      if (status) status.textContent = 'Server online · ' + (info.ProductName || 'Lumen') + ' ' + (info.Version || '');
      return fetch('/emby/Users/Public');
    }).then(function (r) { return r.ok ? r.json() : []; }).then(function (users) {
      var list = $('#user-suggestions');
      if (list) list.innerHTML = (Array.isArray(users) ? users : []).map(function (u) { return '<option value="' + esc(u.Name) + '"></option>'; }).join('');
      if (Array.isArray(users) && users.length === 1) {
        var input = $('#login-username');
        if (input && !input.value) input.value = users[0].Name;
        var pw = $('#login-password'); if (pw) pw.focus();
      }
      var dot = $('#login-status'); if (dot) dot.previousElementSibling && (dot.previousElementSibling.className = 'status-dot');
    }).catch(function () {
      if (status) status.textContent = 'Server is not reachable right now';
      var foot = $('.login-card-foot .status-dot'); if (foot) foot.classList.add('offline');
    });
  }
  function handleLogin(event) {
    event.preventDefault();
    var err = $('#login-error'), btn = $('#login-submit');
    var username = $('#login-username').value.trim(), password = $('#login-password').value;
    if (!username) { err.textContent = 'Enter your username to continue.'; err.classList.remove('hidden'); $('#login-username').focus(); return; }
    if (!password) { err.textContent = 'Enter your password to continue.'; err.classList.remove('hidden'); $('#login-password').focus(); return; }
    err.classList.add('hidden');
    setBusy(btn, true);
    api('/Users/AuthenticateByName', { method: 'POST', noToken: true, allow401: true, headers: { 'X-Emby-Authorization': authHeader() }, body: { Username: username, Pw: password } }).then(function (data) {
      if (!data || !data.AccessToken || !data.User) throw new Error('The server sent an unexpected sign-in response.');
      state.token = data.AccessToken;
      state.user = data.User;
      try { localStorage.setItem('lumen.token', state.token); localStorage.setItem('lumen.user', JSON.stringify(state.user)); } catch (e) {}
      $('#login-password').value = '';
      return enterApp(state.user);
    }).catch(function (e) {
      err.textContent = e.status === 401 ? 'That username and password did not match. Please try again.' : e.message;
      err.classList.remove('hidden');
      $('#login-password').select();
    }).then(function () { setBusy(btn, false); });
  }
  function clearSession() {
    state.token = null; state.user = null; state.libraries = [];
    try { localStorage.removeItem('lumen.token'); localStorage.removeItem('lumen.user'); } catch (e) {}
  }
  function expireSession() {
    if (!state.token) return;
    clearSession();
    showLogin('Your session has ended. Please sign in again.');
  }
  function logout() {
    var token = state.token;
    closePlayer(false).then(function () {
      if (token) api('/Sessions/Logout', { method: 'POST', allow401: true }).catch(function () {});
      clearSession();
      try { history.replaceState(null, '', location.pathname); } catch (e) {}
      showLogin();
      toast('Signed out. See you soon.');
    });
  }

  /* ---------- shell ---------- */
  function enterApp(user) {
    state.user = user;
    $('#login-view').classList.add('hidden');
    $('#shell').classList.remove('hidden');
    var admin = !!(user.Policy && user.Policy.IsAdministrator);
    $('#user-name').textContent = user.Name;
    $('#user-role').textContent = admin ? 'Administrator' : 'Member';
    $('#user-avatar').textContent = initial(user.Name);
    $('#top-avatar').textContent = initial(user.Name);
    $('#top-admin').classList.toggle('hidden', !admin);
    $('#sidebar-version-text').textContent = 'Lumen ' + version;
    if (state.server) document.title = 'Lumen · ' + (state.server.ServerName || 'Media');
    return refreshLibraries().catch(function (e) { if (e.status !== 401) toast(e.message, 'error'); }).then(function () {
      var route = parseHash();
      state.route = route;
      updateActiveNav();
      return renderRoute();
    });
  }
  function refreshLibraries() {
    return api('/Users/' + encodeURIComponent(state.user.Id) + '/Views').then(function (data) {
      state.libraries = (data && data.Items) || [];
      renderSidebar();
      return state.libraries;
    });
  }
  function renderSidebar() {
    var libs = state.libraries;
    $('#nav-libraries').innerHTML = libs.length ? '<span class="nav-label">Your library</span>' + libs.map(function (lib) {
      return '<a class="nav-link" href="#/library/' + encodeURIComponent(lib.Id) + '" data-nav="library-' + esc(lib.Id) + '"><span class="nav-ico">' + icon(libIcon(lib.CollectionType)) + '</span><span>' + esc(lib.Name) + '</span><span class="nav-count">' + esc(lib.ChildCount == null ? '' : lib.ChildCount) + '</span></a>';
    }).join('') : '';
    var admin = !!(state.user && state.user.Policy && state.user.Policy.IsAdministrator);
    $('#nav-admin').innerHTML = admin ? '<span class="nav-label">Manage</span><a class="nav-link" href="#/admin" data-nav="admin"><span class="nav-ico">' + icon('sliders') + '</span><span>Server console</span></a>' : '';
    updateActiveNav();
  }
  function updateActiveNav() {
    var r = state.route || { name: 'home' };
    var key = r.name === 'library' ? 'library-' + r.id : r.name;
    $$('.sidebar .nav-link').forEach(function (a) { a.classList.toggle('active', a.getAttribute('data-nav') === key); });
  }
  function openSidebar(open) {
    $('#sidebar').classList.toggle('open', open);
    $('#sidebar-scrim').classList.toggle('show', open);
    $('#menu-toggle').setAttribute('aria-expanded', open ? 'true' : 'false');
  }
  function closeSidebar() { openSidebar(false); }

  function parseHash() {
    var raw = location.hash.replace(/^#\/?/, '');
    var bits = raw.split('/');
    var name = bits[0] || 'home';
    if (name === 'library' && bits[1]) return { name: 'library', id: decodeURIComponent(bits[1]) };
    if (name === 'favorites') return { name: 'favorites' };
    if (name === 'admin') return { name: 'admin' };
    if (name === 'search') return { name: 'search', query: decodeURIComponent(bits.slice(1).join('/') || '') };
    return { name: 'home' };
  }
  function go(route) {
    var hash = '#/' + (route.name === 'library' ? 'library/' + encodeURIComponent(route.id) : route.name === 'search' ? 'search/' + encodeURIComponent(route.query || '') : route.name === 'home' ? 'home' : route.name);
    closeSidebar();
    if (location.hash === hash) { state.route = route; updateActiveNav(); renderRoute(); } else { location.hash = hash; }
  }
  function handleHashChange() {
    if (!state.token || !state.user) return;
    state.route = parseHash();
    closeDetail();
    closeSidebar();
    updateActiveNav();
    renderRoute();
  }

  /* ---------- images & cards ---------- */
  function imageTag(item, type, index) {
    index = index || 0;
    if (type === 'Backdrop') {
      if (item.BackdropImageTags && item.BackdropImageTags[index]) return item.BackdropImageTags[index];
      if (item.ParentBackdropImageTags && item.ParentBackdropImageTags[index]) return item.ParentBackdropImageTags[index];
      return null;
    }
    if (item.ImageTags && item.ImageTags[type]) return item.ImageTags[type];
    if (type === 'Primary' && item.SeriesPrimaryImageTag) return item.SeriesPrimaryImageTag;
    return null;
  }
  function imageUrl(item, type, index) {
    index = index || 0;
    var tag = imageTag(item, type, index);
    var targetId = item.Id;
    if (type === 'Backdrop') {
      if (!(item.BackdropImageTags && item.BackdropImageTags.length) && item.ParentBackdropItemId) targetId = item.ParentBackdropItemId;
    } else if (type === 'Primary') {
      if (!((item.ImageTags || {}).Primary) && item.SeriesId) targetId = item.SeriesId;
    }
    var url = '/emby/Items/' + encodeURIComponent(targetId) + '/Images/' + encodeURIComponent(type) + (type === 'Backdrop' ? '/' + index : '') + '?api_key=' + encodeURIComponent(state.token);
    if (tag) url += '&tag=' + encodeURIComponent(tag);
    return url;
  }
  function hasImage(item, type) {
    if (!item) return false;
    if (type === 'Backdrop') return !!(imageTag(item, 'Backdrop', 0));
    return !!(imageTag(item, 'Primary', 0));
  }
  function isPlayable(item) { return !!(item && (item.Type === 'Movie' || item.Type === 'Episode' || item.Type === 'Audio' || item.Type === 'MusicVideo' || item.Type === 'Video')); }
  function primaryImageHtml(item, type, alt, cls) {
    var tag = type || 'Primary';
    var fallback = '<span class="card-fallback"><span class="card-fallback-ico">' + icon(itemTypeIcon(item.Type)) + '</span><span>' + esc(item.Name || 'Untitled') + '</span></span>';
    if (!hasImage(item, tag)) return '<div class="' + (cls || 'art-fallback') + '">' + fallback + '</div>';
    return fallback + '<img src="' + esc(imageUrl(item, tag, 0)) + '" alt="' + esc(alt || item.Name || '') + '" loading="lazy" decoding="async" onerror="this.style.display=\'none\'">';
  }
  function progressPercent(item) {
    var ud = item.UserData || {};
    if (ud.Played) return 100;
    if (typeof ud.PlayedPercentage === 'number') return Math.max(0, Math.min(100, ud.PlayedPercentage));
    if (ud.PlaybackPositionTicks && item.RunTimeTicks) return Math.max(0, Math.min(100, ud.PlaybackPositionTicks / item.RunTimeTicks * 100));
    return 0;
  }
  function cardSubtitle(item, wide) {
    if (wide) {
      if (item.Type === 'Episode' && item.ParentIndexNumber != null) return 'S' + item.ParentIndexNumber + ' · E' + (item.IndexNumber == null ? '?' : item.IndexNumber);
      return fmtRuntime(item.RunTimeTicks) || (item.ProductionYear ? String(item.ProductionYear) : '');
    }
    if (item.Type === 'Episode') return item.SeriesName || ('S' + (item.ParentIndexNumber || '?') + ' E' + (item.IndexNumber || '?'));
    if (item.Type === 'Season') return item.SeriesName || '';
    if (item.Type === 'MusicAlbum' || item.Type === 'Audio') return (item.Artists && item.Artists[0]) || item.AlbumArtist || item.Album || '';
    if (item.ProductionYear) return String(item.ProductionYear);
    return typeLabel(item.Type);
  }
  function cardHtml(item, opts) {
    opts = opts || {};
    var wide = !!opts.wide;
    var pct = opts.progress ? progressPercent(item) : 0;
    var showPct = opts.progress && pct > 0.5 && pct < 98;
    var badge = opts.badge ? '<span class="card-badge">' + esc(opts.badge) + '</span>' : '';
    var sub = cardSubtitle(item, wide);
    var hoverPlay = isPlayable(item) ? '<span class="card-hover-play">' + icon('play') + '</span>' : '';
    return '<article class="card' + (wide ? ' wide' : '') + '" data-detail="' + esc(item.Id) + '" tabindex="0" role="button" aria-label="' + esc(item.Name + ' — ' + typeLabel(item.Type)) + '">' +
      '<div class="card-art">' + primaryImageHtml(item, 'Primary', item.Name, 'card-fallback') + badge +
      '<span class="card-shade"></span>' + hoverPlay +
      (showPct ? '<span class="card-progress"><span style="width:' + pct.toFixed(1) + '%"></span></span>' : '') +
      '</div>' +
      '<div class="card-copy"><div class="card-title">' + esc(item.Name || 'Untitled') + '</div>' + (sub ? '<div class="card-sub' + (showPct && wide ? ' card-resume-label' : '') + '">' + esc(sub) + '</div>' : '') + '</div>' +
      '</article>';
  }
  function sectionRow(title, iconName, items, opts) {
    opts = opts || {};
    if (!items || !items.length) return '';
    return '<section class="section"><div class="section-head"><h2 class="section-title">' + icon(iconName) + esc(title) + '</h2>' + (opts.note ? '<span class="section-note">' + esc(opts.note) + '</span>' : '') + '</div><div class="row-scroller">' + items.map(function (it) { return cardHtml(it, opts); }).join('') + '</div></section>';
  }
  function libraryCardsHtml(libs) {
    if (!libs || !libs.length) return '';
    return '<section class="section"><div class="section-head"><h2 class="section-title">' + icon('library') + 'Browse your libraries</h2></div><div class="library-grid">' + libs.map(function (lib) {
      return '<a class="lib-card ' + libClass(lib.CollectionType) + '" href="#/library/' + encodeURIComponent(lib.Id) + '"><div class="lib-card-top"><span class="lib-icon">' + icon(libIcon(lib.CollectionType)) + '</span><span class="lib-arrow">' + icon('chevronRight') + '</span></div><div><div class="lib-name">' + esc(lib.Name) + '</div><div class="lib-meta">' + esc(lib.ChildCount == null ? '' : lib.ChildCount) + ' ' + (lib.ChildCount === 1 ? 'title' : 'titles') + ' · ' + libTypeLabel(lib.CollectionType) + '</div></div></a>';
    }).join('') + '</div></section>';
  }
  function emptyHtml(iconName, title, text, actions) {
    return '<div class="empty"><div class="empty-icon">' + icon(iconName) + '</div><h3>' + esc(title) + '</h3><p>' + text + '</p>' + (actions ? '<div class="empty-actions">' + actions + '</div>' : '') + '</div>';
  }
  function errorHtml(message) {
    return '<div class="page-error">' + icon('alert') + '<h3>Something interrupted the signal</h3><p>' + esc(message || 'Please try again in a moment.') + '</p><button class="btn btn-outline" data-action="retry">' + icon('refresh') + 'Try again</button></div>';
  }
  function skeletonHtml() {
    var cards = '';
    for (var i = 0; i < 6; i++) cards += '<div class="sk-card"><div class="sk-poster skeleton"></div><div class="sk-line skeleton"></div><div class="sk-line short skeleton"></div></div>';
    return '<div class="sk-hero skeleton"></div><div class="sk-title skeleton"></div><div class="sk-row">' + cards + '</div>';
  }

  /* ---------- routing ---------- */
  function renderRoute() {
    var seq = ++state.renderSeq;
    var route = state.route || { name: 'home' };
    var view = $('#view');
    var input = $('#search-input');
    input.value = route.name === 'search' ? (route.query || '') : '';
    $('#search-clear').classList.toggle('hidden', !input.value);
    updateActiveNav();
    view.innerHTML = skeletonHtml();
    window.scrollTo(0, 0);
    var task;
    if (route.name === 'home') task = loadHome(seq);
    else if (route.name === 'library') task = loadLibrary(seq, route.id);
    else if (route.name === 'favorites') task = loadFavorites(seq);
    else if (route.name === 'search') task = loadSearch(seq, route.query || '');
    else if (route.name === 'admin') task = loadAdmin(seq);
    else task = Promise.resolve();
    Promise.resolve(task).catch(function (e) {
      if (seq !== state.renderSeq || e.status === 401) return;
      view.innerHTML = errorHtml(e.message);
    });
  }

  /* ---------- home ---------- */
  function loadHome(seq) {
    var uid = encodeURIComponent(state.user.Id);
    return Promise.all([
      api('/Users/' + uid + '/Items/Resume?Limit=20&Recursive=true&Fields=Overview,Genres'),
      api('/Users/' + uid + '/Items/Latest?Limit=24&Fields=Overview,Genres')
    ]).then(function (res) {
      if (seq !== state.renderSeq) return;
      var resume = ((res[0] && res[0].Items) || []).filter(function (it) { return !(it.UserData && it.UserData.Played); });
      var latest = Array.isArray(res[1]) ? res[1] : ((res[1] && res[1].Items) || []);
      var view = $('#view');
      if (!resume.length && !latest.length) {
        var admin = !!(state.user.Policy && state.user.Policy.IsAdministrator);
        var actions = admin ? '<button class="btn btn-primary" data-action="goto-admin">' + icon('sliders') + 'Open server console</button><button class="btn btn-outline" data-action="refresh-all">' + icon('refresh') + 'Refresh library</button>' : '';
        var text = admin ? 'Add a folder with your films, series or music in the server console. Lumen reads file names, NFO metadata and artwork automatically — then your library will appear here.' : 'Nothing has been added to this server yet. Ask an administrator to add a media folder, then check back.';
        view.innerHTML = '<div class="page-head"><div><span class="eyebrow">Home cinema</span><h1 class="page-title">A fresh screen, waiting.</h1></div></div>' + emptyHtml('film', 'Your cinema starts here', text, actions);
        return;
      }
      var heroPool = latest.filter(function (it) { return (it.Type === 'Movie' || it.Type === 'Series') && hasImage(it, 'Backdrop'); });
      var hero = heroPool[0] || latest.filter(function (it) { return it.Type === 'Movie' || it.Type === 'Series'; })[0] || latest[0] || resume[0];
      var heroPlayable = isPlayable(hero);
      var heroMeta = [];
      if (hero.ProductionYear) heroMeta.push('<span>' + esc(hero.ProductionYear) + '</span>');
      if (hero.OfficialRating) heroMeta.push('<span class="rating-pill">' + esc(hero.OfficialRating) + '</span>');
      if (hero.CommunityRating) heroMeta.push('<span class="star">' + icon('star') + Number(hero.CommunityRating).toFixed(1) + '</span>');
      if (hero.RunTimeTicks) heroMeta.push('<span>' + esc(fmtRuntime(hero.RunTimeTicks)) + '</span>');
      if (hero.Type === 'Series' && hero.UserData && hero.UserData.UnplayedItemCount != null) heroMeta.push('<span>' + hero.UserData.UnplayedItemCount + ' unwatched</span>');
      var heroGenres = (hero.Genres || []).slice(0, 3).join(' · ');
      var html = '<section class="hero" aria-label="Featured title">' +
        '<div class="hero-bg' + (hasImage(hero, 'Backdrop') ? '' : ' no-image') + '">' + (hasImage(hero, 'Backdrop') ? '<img src="' + esc(imageUrl(hero, 'Backdrop', 0)) + '" alt="" onerror="this.style.display=\'none\'">' : '') + '</div>' +
        '<div class="hero-content"><span class="eyebrow">' + icon('zap') + 'Featured · ' + typeLabel(hero.Type) + '</span>' +
        '<h1 class="hero-title">' + esc(hero.Name) + '</h1>' +
        '<div class="hero-meta">' + heroMeta.join('') + '</div>' +
        (hero.Overview ? '<p class="hero-overview">' + esc(hero.Overview) + '</p>' : '') +
        '<div class="hero-actions">' + (heroPlayable ? '<button class="btn btn-primary btn-lg" data-play="' + esc(hero.Id) + '">' + icon('play') + 'Play</button>' : '') +
        '<button class="btn ' + (heroPlayable ? 'btn-outline' : 'btn-primary') + ' btn-lg" data-detail="' + esc(hero.Id) + '">' + icon('info') + (hero.Type === 'Series' ? 'View series' : hero.Type === 'MusicAlbum' ? 'View album' : 'More details') + '</button></div></div></section>';
      html += sectionRow('Continue watching', 'clock', resume, { wide: true, progress: true, note: 'Pick up where you left off' });
      html += sectionRow('Recently added', 'film', latest, { note: heroGenres || '' });
      html += libraryCardsHtml(state.libraries);
      view.innerHTML = html;
    });
  }

  /* ---------- library ---------- */
  var librarySortMemory = {};
  function loadLibrary(seq, id) {
    var lib = state.libraries.filter(function (l) { return l.Id === id; })[0];
    var ensure = lib ? Promise.resolve() : refreshLibraries();
    return ensure.then(function () {
      lib = state.libraries.filter(function (l) { return l.Id === id; })[0];
      if (!lib) { var nf = new Error('That library could not be found. It may have been removed.'); nf.status = 404; throw nf; }
      var sort = librarySortMemory[id] || 'SortName';
      var order = sort === 'SortName' ? 'Ascending' : 'Descending';
      var type = lib.CollectionType === 'movies' ? 'Movie' : lib.CollectionType === 'tvshows' ? 'Series' : lib.CollectionType === 'music' ? 'MusicAlbum' : '';
      var q = '/Users/' + encodeURIComponent(state.user.Id) + '/Items?ParentId=' + encodeURIComponent(id) + '&Recursive=true&SortBy=' + sort + '&SortOrder=' + order + '&Limit=300&Fields=Overview,Genres';
      if (type) q += '&IncludeItemTypes=' + type;
      return api(q).then(function (data) {
        if (seq !== state.renderSeq) return;
        var items = (data && data.Items) || [];
        var total = data && data.TotalRecordCount != null ? data.TotalRecordCount : items.length;
        var admin = !!(state.user.Policy && state.user.Policy.IsAdministrator);
        var sorts = [['SortName', 'Title · A to Z'], ['DateCreated', 'Recently added'], ['ProductionYear', 'Release year'], ['CommunityRating', 'Rating'], ['Random', 'Surprise me']];
        var html = '<div class="page-head"><div><span class="eyebrow">Library · ' + libTypeLabel(lib.CollectionType) + '</span><h1 class="page-title">' + esc(lib.Name) + '</h1><p class="page-sub">' + total + ' ' + (total === 1 ? 'title' : 'titles') + '</p></div>' +
          (items.length ? '<label class="sort-wrap"><span class="sort-label">Sort</span><select id="sort-select" class="sort-select" aria-label="Sort library">' + sorts.map(function (s) { return '<option value="' + s[0] + '"' + (s[0] === sort ? ' selected' : '') + '>' + s[1] + '</option>'; }).join('') + '</select></label>' : '') + '</div>';
        if (!items.length) {
          html += emptyHtml(libIcon(lib.CollectionType), 'This shelf is still empty', 'Lumen did not find any ' + (lib.CollectionType === 'tvshows' ? 'series' : lib.CollectionType === 'music' ? 'albums' : 'films') + ' in this library yet. Add media files to its folder' + (admin ? ' and run a scan.' : ' and ask an administrator to run a scan.'), admin ? '<button class="btn btn-primary" data-scan-lib="' + esc(id) + '">' + icon('refresh') + 'Scan library now</button>' : '');
        } else {
          html += '<div class="poster-grid">' + items.map(function (it) { return cardHtml(it, {}); }).join('') + '</div>';
        }
        $('#view').innerHTML = html;
        var select = $('#sort-select');
        if (select) select.addEventListener('change', function () { librarySortMemory[id] = select.value; renderRoute(); });
      });
    });
  }

  /* ---------- favorites ---------- */
  function loadFavorites(seq) {
    var uid = encodeURIComponent(state.user.Id);
    return api('/Users/' + uid + '/Items?Filters=IsFavorite&Recursive=true&SortBy=DatePlayed&SortOrder=Descending&Limit=300&Fields=Overview,Genres').then(function (data) {
      if (seq !== state.renderSeq) return;
      var items = (data && data.Items) || [];
      var total = data && data.TotalRecordCount != null ? data.TotalRecordCount : items.length;
      var html = '<div class="page-head"><div><span class="eyebrow">Your collection</span><h1 class="page-title">Favorites</h1><p class="page-sub">' + total + ' ' + (total === 1 ? 'title' : 'titles') + ' you have saved</p></div></div>';
      if (!items.length) html += emptyHtml('heart', 'Nothing saved yet', 'Tap the heart on any film, series or track and it will be waiting for you here.', '<button class="btn btn-primary" data-action="go-home">' + icon('home') + 'Browse your library</button>');
      else html += '<div class="poster-grid">' + items.map(function (it) { return cardHtml(it, {}); }).join('') + '</div>';
      $('#view').innerHTML = html;
    });
  }

  /* ---------- search ---------- */
  function loadSearch(seq, query) {
    var q = String(query || '').trim();
    if (!q) {
      if (seq === state.renderSeq) $('#view').innerHTML = '<div class="page-head"><div><span class="eyebrow">Search</span><h1 class="page-title">Find something to watch</h1></div></div>' + emptyHtml('search', 'What are you in the mood for?', 'Search across every film, series, episode and album in your library by name.');
      return Promise.resolve();
    }
    return api('/Users/' + encodeURIComponent(state.user.Id) + '/Items?Recursive=true&SearchTerm=' + encodeURIComponent(q) + '&SortBy=SortName&SortOrder=Ascending&Limit=200&Fields=Overview,Genres').then(function (data) {
      if (seq !== state.renderSeq) return;
      var items = (data && data.Items) || [];
      var total = data && data.TotalRecordCount != null ? data.TotalRecordCount : items.length;
      var html = '<div class="page-head"><div><span class="eyebrow">Search</span><h1 class="page-title">Results for “' + esc(q) + '”</h1><p class="page-sub">' + total + ' ' + (total === 1 ? 'match' : 'matches') + '</p></div></div>';
      if (!items.length) html += emptyHtml('search', 'No matches this time', 'We could not find anything called “' + esc(q) + '”. Try a shorter title, or check the spelling.', '<button class="btn btn-outline" data-action="go-home">' + icon('home') + 'Back to home</button>');
      else html += '<div class="poster-grid">' + items.map(function (it) { return cardHtml(it, {}); }).join('') + '</div>';
      $('#view').innerHTML = html;
    });
  }

  /* ---------- title detail ---------- */
  function syncBodyLock() {
    var open = !$('#detail').classList.contains('hidden') || !$('#player').classList.contains('hidden') || !$('#modal').classList.contains('hidden');
    document.body.classList.toggle('locked', open);
  }
  function pad2(n) { return String(n == null ? 0 : n).padStart(2, '0'); }
  function openDetail(id) {
    var seq = ++state.detailSeq;
    var layer = $('#detail'), content = $('#detail-content');
    state.detailItem = null; state.detailEpisodes = [];
    layer.classList.remove('hidden');
    layer.scrollTop = 0;
    content.innerHTML = '<div class="detail-loading"><span class="spinner"></span><span>Opening title…</span></div>';
    syncBodyLock();
    var uid = encodeURIComponent(state.user.Id);
    return api('/Users/' + uid + '/Items/' + encodeURIComponent(id)).then(function (item) {
      if (seq !== state.detailSeq) return;
      state.detailItem = item;
      var children = Promise.resolve([]);
      if (item.Type === 'Series' || item.Type === 'Season') {
        children = api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&Recursive=true&IncludeItemTypes=Episode&SortBy=IndexNumber&SortOrder=Ascending&Limit=600&Fields=Overview,Genres').then(function (d) { return (d && d.Items) || []; }).catch(function () { return []; });
      } else if (item.Type === 'MusicAlbum') {
        children = api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&IncludeItemTypes=Audio&SortBy=IndexNumber&SortOrder=Ascending&Limit=300&Fields=Overview,Genres').then(function (d) { return (d && d.Items) || []; }).catch(function () { return []; });
      } else if (item.Type === 'MusicArtist') {
        children = api('/Users/' + uid + '/Items?ParentId=' + encodeURIComponent(id) + '&Recursive=true&IncludeItemTypes=MusicAlbum&SortBy=ProductionYear&SortOrder=Descending&Limit=200').then(function (d) { return (d && d.Items) || []; }).catch(function () { return []; });
      }
      return children.then(function (list) {
        if (seq !== state.detailSeq) return;
        state.detailEpisodes = list;
        renderDetail(item, list);
      });
    }).catch(function (e) {
      if (seq !== state.detailSeq) return;
      content.innerHTML = '<button class="detail-close" data-action="close-detail" aria-label="Close details">' + icon('close') + '</button><div class="detail-loading">' + icon('alert') + '<h3>We could not open this title</h3><p>' + esc(e.message) + '</p><button class="btn btn-outline" data-action="close-detail">Go back</button></div>';
    });
  }
  function refreshDetail() {
    if (!state.detailItem || $('#detail').classList.contains('hidden')) return Promise.resolve();
    return openDetail(state.detailItem.Id);
  }
  function closeDetail(refresh) {
    state.detailSeq++;
    state.detailItem = null; state.detailEpisodes = [];
    var layer = $('#detail');
    layer.classList.add('hidden');
    $('#detail-content').innerHTML = '';
    syncBodyLock();
    if (refresh && state.viewsDirty && state.token && state.user) { state.viewsDirty = false; renderRoute(); }
  }
  function episodeGroupHtml(eps) {
    var groups = {}, order = [];
    eps.forEach(function (ep) {
      var n = ep.ParentIndexNumber == null ? 0 : ep.ParentIndexNumber;
      if (!groups[n]) { groups[n] = []; order.push(n); }
      groups[n].push(ep);
    });
    order.sort(function (a, b) { return a - b; });
    return order.map(function (n) {
      var list = groups[n].slice().sort(function (a, b) { return (a.IndexNumber || 0) - (b.IndexNumber || 0); });
      var title = list[0].SeasonName || (n === 0 ? 'Specials' : 'Season ' + n);
      return '<section class="season-block"><h2 class="season-title">' + esc(title) + '</h2><div class="episode-list">' + list.map(episodeRowHtml).join('') + '</div></section>';
    }).join('');
  }
  function episodeRowHtml(ep) {
    var pct = progressPercent(ep), ud = ep.UserData || {};
    var showBar = pct > 0.5 && pct < 98;
    var badge = '<span class="episode-num">' + (ep.ParentIndexNumber != null ? 'S' + pad2(ep.ParentIndexNumber) : '') + (ep.IndexNumber != null ? ' · E' + pad2(ep.IndexNumber) : '') + (ud.Played ? '<span class="episode-played-mark">' + icon('check') + 'Watched</span>' : '') + '</span>';
    var thumb = '<div class="episode-thumb">' + primaryImageHtml(ep, 'Primary', '', 'card-fallback') + (showBar ? '<span class="card-progress"><span style="width:' + pct.toFixed(1) + '%"></span></span>' : '') + '</div>';
    var dur = fmtRuntime(ep.RunTimeTicks) || (ud.PlaybackPositionTicks && showBar ? 'Resume · ' + fmtClock(ud.PlaybackPositionTicks / 1e7) : '');
    return '<article class="episode-row" data-detail="' + esc(ep.Id) + '" tabindex="0" role="button" aria-label="' + esc('Episode ' + (ep.IndexNumber == null ? '' : ep.IndexNumber) + ': ' + ep.Name) + '">' + thumb +
      '<div class="episode-copy">' + badge + '<div class="episode-name">' + esc(ep.Name || 'Untitled episode') + '</div>' + (ep.Overview ? '<div class="episode-desc">' + esc(ep.Overview) + '</div>' : '') + '</div>' +
      '<div class="episode-side"><span>' + esc(dur) + '</span><span class="episode-play">' + icon('play') + '</span></div></article>';
  }
  function tracklistHtml(tracks) {
    return '<div class="tracklist">' + tracks.map(function (t, i) {
      var ud = t.UserData || {};
      return '<div class="track-row' + (ud.Played ? ' current' : '') + '" data-detail="' + esc(t.Id) + '" tabindex="0" role="button" aria-label="' + esc('Track ' + (t.IndexNumber == null ? i + 1 : t.IndexNumber) + ': ' + t.Name) + '"><span class="track-no">' + (t.IndexNumber == null ? i + 1 : t.IndexNumber) + '</span><span class="track-name">' + esc(t.Name) + (ud.IsFavorite ? ' <span style="color:var(--rose)">♥</span>' : '') + '</span><span class="track-dur">' + fmtClock((t.RunTimeTicks || 0) / 1e7) + '</span><span class="episode-play">' + icon('play') + '</span></div>';
    }).join('') + '</div>';
  }
  function renderDetail(item, children) {
    var ud = item.UserData || {};
    var playable = isPlayable(item);
    var meta = [];
    if (item.Type === 'Episode' && item.SeriesName) meta.push('<span>' + esc(item.SeriesName) + '</span>');
    if (item.Type === 'MusicAlbum' && item.Artists && item.Artists.length) meta.push('<span>' + esc(item.Artists.join(', ')) + '</span>');
    if (item.ProductionYear) meta.push('<span>' + esc(item.ProductionYear) + '</span>');
    if (item.OfficialRating) meta.push('<span class="rating-pill">' + esc(item.OfficialRating) + '</span>');
    if (item.CommunityRating) meta.push('<span class="star">' + icon('star') + Number(item.CommunityRating).toFixed(1) + '</span>');
    if (item.RunTimeTicks && item.Type !== 'Series') meta.push('<span>' + esc(fmtRuntime(item.RunTimeTicks)) + '</span>');
    if (item.Type === 'Episode' && item.ParentIndexNumber != null) meta.push('<span>S' + pad2(item.ParentIndexNumber) + ' · E' + pad2(item.IndexNumber) + '</span>');
    if (item.Type === 'Series' && children.length) meta.push('<span>' + children.length + ' ' + (children.length === 1 ? 'episode' : 'episodes') + '</span>');
    if (item.Type === 'MusicAlbum' && children.length) meta.push('<span>' + children.length + ' ' + (children.length === 1 ? 'track' : 'tracks') + '</span>');
    if (ud.UnplayedItemCount != null && item.Type === 'Series') meta.push('<span>' + ud.UnplayedItemCount + ' unwatched</span>');
    var actions = '';
    if (playable) {
      var pos = ud.PlaybackPositionTicks || 0;
      var resume = pos > 0 && !ud.Played && item.RunTimeTicks && pos < item.RunTimeTicks * 0.97;
      actions += '<button class="btn btn-primary btn-lg" data-action="play-detail">' + icon('play') + (resume ? 'Resume · ' + fmtClock(pos / 1e7) : item.Type === 'Audio' ? 'Play track' : 'Play') + '</button>';
    }
    actions += '<button class="btn btn-outline btn-lg btn-favorite' + (ud.IsFavorite ? ' active' : '') + '" data-action="toggle-favorite" aria-pressed="' + (ud.IsFavorite ? 'true' : 'false') + '">' + icon('heart') + (ud.IsFavorite ? 'Favorited' : 'Favorite') + '</button>';
    actions += '<button class="btn btn-outline btn-lg btn-played' + (ud.Played ? ' active' : '') + '" data-action="toggle-played" aria-pressed="' + (ud.Played ? 'true' : 'false') + '">' + icon(ud.Played ? 'checkCircle' : 'check') + (ud.Played ? 'Played' : 'Mark played') + '</button>';
    var facts = '';
    var source = (item.MediaSources && item.MediaSources[0]) || null;
    if (source) {
      var bits = [];
      if (source.Container) bits.push(String(source.Container).toUpperCase());
      if (source.Size) bits.push(fmtBytes(source.Size));
      var v = (item.MediaStreams || []).filter(function (s) { return s.Type === 'Video'; })[0];
      var a = (item.MediaStreams || []).filter(function (s) { return s.Type === 'Audio'; })[0];
      if (v && v.Codec) bits.push(String(v.Codec).toUpperCase() + (v.Width && v.Height ? ' ' + v.Width + '×' + v.Height : ''));
      if (a && a.Codec) bits.push(String(a.Codec).toUpperCase() + (a.Channels ? ' ' + a.Channels + 'ch' : ''));
      if (bits.length) facts += '<div><dt>Format</dt><dd>' + esc(bits.join(' · ')) + '</dd></div>';
    }
    if (item.Studios && item.Studios.length) facts += '<div><dt>Studio</dt><dd>' + esc(item.Studios.map(function (s) { return s.Name; }).join(', ')) + '</dd></div>';
    if (item.Genres && item.Genres.length) facts += '<div><dt>Genres</dt><dd>' + esc(item.Genres.join(', ')) + '</dd></div>';
    if (item.DateCreated) facts += '<div><dt>Added</dt><dd>' + esc(fmtDate(item.DateCreated)) + '</dd></div>';
    var backdrop = hasImage(item, 'Backdrop') ? '<div class="detail-backdrop"><img src="' + esc(ima
    var backdrop = hasImage(item, 'Backdrop') ? '<div class="detail-backdrop"><img src="' + esc(imageUrl(item, 'Backdrop', 0)) + '" alt="" onerror="this.style.display=\'none\'"></div>' : '';
    var eyebrow = typeLabel(item.Type) + (item.Type === 'Season' && item.SeriesName ? ' · ' + item.SeriesName : '') + (item.Type === 'Episode' && item.SeriesName ? ' · ' + item.SeriesName : '');
    var html = backdrop + '<button class="detail-close" data-action="close-detail" aria-label="Close details" title="Close">' + icon('close') + '</button>' +
      '<div class="detail-inner"><div class="detail-main">' +
      '<div class="detail-poster">' + primaryImageHtml(item, 'Primary', item.Name, 'card-fallback') + '</div>' +
      '<div class="detail-info"><span class="eyebrow">' + esc(eyebrow) + '</span><h1 class="detail-title">' + esc(item.Name || 'Untitled') + '</h1>' +
      (item.Tagline ? '<p class="detail-tagline">“' + esc(item.Tagline) + '”</p>' : '') +
      (meta.length ? '<div class="detail-meta">' + meta.join('') + '</div>' : '') +
      '<p class="detail-overview' + (item.Overview ? '' : ' muted') + '">' + esc(item.Overview || 'No synopsis is available for this title yet.') + '</p>' +
      '<div class="detail-actions">' + actions + '</div>' +
      (facts ? '<dl class="detail-facts">' + facts + '</dl>' : '') +
      '</div></div>';
    if ((item.Type === 'Series' || item.Type === 'Season') && children.length) {
      html += '<div class="episodes-wrap"><div class="section-head"><h2 class="section-title">' + icon('tv') + 'Episodes</h2><span class="section-note">' + children.length + ' total</span></div>' + episodeGroupHtml(children) + '</div>';
    } else if (item.Type === 'MusicAlbum' && children.length) {
      html += '<div class="episodes-wrap"><div class="section-head"><h2 class="section-title">' + icon('music') + 'Track list</h2><span class="section-note">' + children.length + ' tracks</span></div>' + tracklistHtml(children) + '</div>';
    } else if (item.Type === 'MusicArtist' && children.length) {
      html += '<div class="episodes-wrap"><div class="section-head"><h2 class="section-title">' + icon('disc') + 'Albums</h2></div><div class="poster-grid">' + children.map(function (a) { return cardHtml(a, {}); }).join('') + '</div></div>';
    } else if (item.Type === 'Series' && !children.length) {
      html += '<div class="episodes-wrap">' + emptyHtml('tv', 'No episodes found yet', 'Lumen has not catalogued any episodes for this series. Add episode files to the series folder and run a library scan.') + '</div>';
    } else if (item.Type === 'MusicAlbum' && !children.length) {
      html += '<div class="episodes-wrap">' + emptyHtml('music', 'No tracks found yet', 'This album has no audio files catalogued. Run a library scan to pick them up.') + '</div>';
    }
    html += '</div>';
    $('#detail-content').innerHTML = html;
  }
  function toggleUserFlag(kind) {
    var item = state.detailItem;
    if (!item) return;
    var ud = item.UserData || {};
    var active = kind === 'favorite' ? !!ud.IsFavorite : !!ud.Played;
    var base = kind === 'favorite' ? '/Users/' + encodeURIComponent(state.user.Id) + '/FavoriteItems/' + encodeURIComponent(item.Id) : '/Users/' + encodeURIComponent(state.user.Id) + '/PlayedItems/' + encodeURIComponent(item.Id);
    return api(base, { method: active ? 'DELETE' : 'POST' }).then(function (data) {
      if (!state.detailItem || state.detailItem.Id !== item.Id) return;
      state.detailItem.UserData = data || {};
      state.detailEpisodes = state.detailEpisodes.map(function (ep) { return ep.Id === item.Id ? state.detailItem : ep; });
      state.viewsDirty = true;
      renderDetail(state.detailItem, state.detailEpisodes);
      toast(kind === 'favorite' ? (active ? 'Removed from favorites.' : 'Added to favorites.') : (active ? 'Marked as unplayed.' : 'Marked as played.'));
    }).catch(function (e) { if (e.status !== 401) toast(e.message, 'error'); });
  }

  /* ---------- player ---------- */
  function withToken(url) {
    if (!url) return url;
    if (url.indexOf('api_key=') !== -1 || url.indexOf('X-Emby-Token=') !== -1) return url;
    return url + (url.indexOf('?') === -1 ? '?' : '&') + 'api_key=' + encodeURIComponent(state.token);
  }
  function playerPositionTicks(p) {
    if (!p) return 0;
    if (p.ended && p.item.RunTimeTicks) return p.item.RunTimeTicks;
    if (p.video && isFinite(p.video.currentTime)) return Math.max(0, Math.round(p.video.currentTime * 1e7));
    return p.startTicks || 0;
  }
  function playbackBody(p, extra) {
    var item = p.item, video = p.video, src = p.source || {};
    var body = {
      ItemId: item.Id, MediaSourceId: src.Id || item.Id, PlaySessionId: p.playSessionId || '',
      PositionTicks: playerPositionTicks(p), CanSeek: true, IsPaused: !!(video && video.paused), IsMuted: !!(video && video.muted),
      VolumeLevel: video ? Math.round(video.volume * 100) : 100, PlayMethod: p.transcoding ? 'Transcode' : 'DirectPlay', PlaybackRate: (video && video.playbackRate) || 1,
      PlaylistIndex: 0, PlaylistLength: 1, RunTimeTicks: item.RunTimeTicks
    };
    if (src.DefaultAudioStreamIndex != null) body.AudioStreamIndex = src.DefaultAudioStreamIndex;
    body.SubtitleStreamIndex = src.DefaultSubtitleStreamIndex == null ? -1 : src.DefaultSubtitleStreamIndex;
    if (extra) Object.keys(extra).forEach(function (k) { body[k] = extra[k]; });
    return body;
  }
  function reportStart(p) {
    if (!p || p.started) return;
    p.started = true;
    api('/Sessions/Playing', { method: 'POST', body: playbackBody(p, { EventName: 'Play' }) }).catch(function () {});
  }
  function reportProgress(p, eventName) {
    if (!p || !p.started || !state.player) return Promise.resolve();
    return api('/Sessions/Playing/Progress', { method: 'POST', body: playbackBody(p, { EventName: eventName || 'TimeUpdate' }) }).catch(function () {});
  }
  function reportStop(p, completed, beacon) {
    if (!p || !p.started) return Promise.resolve();
    p.started = false;
    clearInterval(p.timer);
    var body = playbackBody(p, { Failed: false, EventName: completed ? 'Stop' : 'Stop' });
    if (beacon && navigator.sendBeacon) {
      try {
        var ok = navigator.sendBeacon('/emby/Sessions/Playing/Stopped?api_key=' + encodeURIComponent(state.token), new Blob([JSON.stringify(body)], { type: 'application/json' }));
        if (ok) return Promise.resolve();
      } catch (e) {}
    }
    return api('/Sessions/Playing/Stopped', { method: 'POST', body: body, allow401: true }).catch(function () {});
  }
  function closePlayer(refreshUi) {
    var p = state.player;
    if (!p) return Promise.resolve();
    p.closing = true;
    clearInterval(p.timer);
    if (p.video) { try { p.video.pause(); } catch (e) {} }
    var completed = !!(p.ended || (p.video && p.video.ended));
    var stopping = reportStop(p, completed, false);
    state.player = null;
    if (p.video) { try { p.video.removeAttribute('src'); p.video.load(); } catch (e) {} }
    $('#player').classList.add('hidden');
    $('#player-shell').innerHTML = '';
    $('#player-shell').classList.remove('audio');
    syncBodyLock();
    state.viewsDirty = true;
    if (refreshUi === false) return stopping;
    return stopping.then(function () {
      if (!state.token || !state.user) return;
      var detailOpen = !$('#detail').classList.contains('hidden');
      if (detailOpen) refreshDetail();
      if (state.route && (state.route.name === 'home' || state.route.name === 'favorites')) renderRoute();
    });
  }
  function showPlayerMessage(p, title, text, canRetry) {
    if (state.player !== p) return;
    var loading = $('#player-loading'); if (loading) loading.remove();
    var box = $('#player-message'); if (!box) return;
    box.innerHTML = icon('alert') + '<h3>' + esc(title) + '</h3><p>' + esc(text) + '</p><div class="hero-actions">' + (canRetry ? '<button class="btn btn-primary" data-action="retry-player">' + icon('refresh') + 'Try again</button>' : '') + '<button class="btn btn-outline" data-action="close-player">Close player</button></div>';
    box.classList.remove('hidden');
  }
  function startPlayer(item) {
    var p = { item: item, source: null, playSessionId: '', video: null, started: false, startedAt: 0, ended: false, closing: false, timer: null, transcoding: false, triedTranscode: false, startTicks: 0 };
    state.player = p;
    var layer = $('#player'), shell = $('#player-shell');
    var isAudio = item.Type === 'Audio';
    shell.classList.toggle('audio', isAudio);
    var sub = item.Type === 'Episode' && item.SeriesName ? item.SeriesName + ' · S' + pad2(item.ParentIndexNumber) + ' E' + pad2(item.IndexNumber) : typeLabel(item.Type) + (item.ProductionYear ? ' · ' + item.ProductionYear : '');
    shell.innerHTML = '<div class="player-head"><button class="icon-btn" data-action="close-player" aria-label="Close player" title="Close player">' + icon('arrowLeft') + '</button><div class="player-head-copy"><div class="player-head-title">' + esc(item.Name) + '</div><div class="player-head-sub">' + esc(sub) + '</div></div></div>' +
      '<div class="player-stage"><video id="video" controls playsinline preload="metadata"></video><div id="player-loading" class="player-loading"><span class="spinner"></span><span>Preparing your stream…</span></div><div id="player-message" class="player-message hidden"></div></div>' +
      '<div class="player-foot"><span class="player-chip">' + icon('zap') + 'Direct play</span><span class="player-chip">' + icon('shield') + 'Private session</span><span class="player-foot-note">Playback progress is saved to your profile automatically.</span></div>';
    layer.classList.remove('hidden');
    syncBodyLock();
    var uid = encodeURIComponent(state.user.Id);
    return api('/Items/' + encodeURIComponent(item.Id) + '/PlaybackInfo?UserId=' + uid, { method: 'POST', body: { UserId: state.user.Id, AutoOpenLiveStream: true, IsPlayback: true, MaxStreamingBitrate: 120000000 } }).then(function (data) {
      if (state.player !== p) return;
      var sources = (data && data.MediaSources) || [];
      var source = sources.filter(function (s) { return s.DirectStreamUrl; })[0] || sources.filter(function (s) { return s.TranscodingUrl; })[0];
      if (!source) throw new Error('No playable media source was found for this title. The file may have moved, or the format is not supported.');
      p.source = source;
      p.playSessionId = data.PlaySessionId || '';
      p.transcoding = !source.DirectStreamUrl;
      var url = withToken(source.DirectStreamUrl || source.TranscodingUrl);
      var video = $('#video');
      p.video = video;
      var ud = item.UserData || {};
      var start = ud.PlaybackPositionTicks || 0;
      if (ud.Played || !item.RunTimeTicks || start >= item.RunTimeTicks * 0.97) start = 0;
      p.startTicks = start;
      (source.MediaStreams || []).forEach(function (s, i) {
        if (s.Type === 'Subtitle' && s.DeliveryUrl && s.IsTextSubtitleStream !== false) {
          var track = document.createElement('track');
          track.kind = 'subtitles'; track.label = s.DisplayTitle || s.Language || ('Subtitle ' + (i + 1)); track.srclang = String(s.Language || 'und').toLowerCase();
          if (s.IsDefault) track.default = true;
          track.src = withToken(s.DeliveryUrl);
          video.appendChild(track);
        }
      });
      video.addEventListener('loadedmetadata', function () {
        if (state.player !== p) return;
        if (p.startTicks > 0 && !isAudio) { try { video.currentTime = p.startTicks / 1e7; } catch (e) {} }
      });
      video.addEventListener('canplay', function () { var l = $('#player-loading'); if (l) l.classList.add('hidden'); });
      video.addEventListener('playing', function () {
        if (state.player !== p) return;
        var l = $('#player-loading'); if (l) l.classList.add('hidden');
        if (!p.started) reportStart(p);
        else reportProgress(p, 'Unpause');
      });
      video.addEventListener('pause', function () { if (state.player === p && !p.closing && p.started && !video.ended) reportProgress(p, 'Pause'); });
      video.addEventListener('seeked', function () { if (state.player === p && !p.closing && p.started) reportProgress(p, 'Seek'); });
      video.addEventListener('ended', function () {
        if (state.player !== p) return;
        p.ended = true;
        reportStop(p, true, false);
        state.viewsDirty = true;
      });
      video.addEventListener('error', function () {
        if (state.player !== p || p.closing) return;
        if (!p.triedTranscode && p.source && p.source.TranscodingUrl && !p.transcoding) {
          p.triedTranscode = true; p.transcoding = true;
          var loading = $('#player-loading'); if (loading) loading.classList.remove('hidden');
          video.src = withToken(p.source.TranscodingUrl);
          video.load();
          var attempt = video.play(); if (attempt && attempt.catch) attempt.catch(function () {});
          return;
        }
        var code = video.error ? video.error.code : 0;
        var detail = code === 2 ? 'A network error interrupted the stream.' : code === 3 ? 'The browser could not decode this file.' : 'The media source could not be loaded.';
        showPlayerMessage(p, 'This title could not be played here', detail + ' Try again, use an Emby-compatible player, or enable transcoding in the server environment and restart Lumen.', true);
      });
      video.src = url;
      video.load();
      p.timer = setInterval(function () { if (state.player === p && p.started && !video.paused && !video.seeking && !video.ended) reportProgress(p, 'TimeUpdate'); }, 10000);
      var playAttempt = video.play();
      if (playAttempt && playAttempt.catch) playAttempt.catch(function () {});
    }).catch(function (e) {
      if (state.player !== p) return;
      if (e.status === 401) return;
      showPlayerMessage(p, 'Playback could not start', e.message || 'Please try again.', true);
    });
  }
  function playItem(id) {
    if (state.player) return Promise.resolve();
    return api('/Users/' + encodeURIComponent(state.user.Id) + '/Items/' + encodeURIComponent(id)).then(function (item) {
      if (!isPlayable(item)) { openDetail(id); return; }
      return startPlayer(item);
    }).catch(function (e) { if (e.status !== 401) toast(e.message, 'error'); });
  }

  /* ---------- modal overlays ---------- */
  var modalDismiss = null;
  function openModal(html) {
    var card = $('#modal-card');
    modalDismiss = null;
    card.innerHTML = html;
    $('#modal').classList.remove('hidden');
    hydrateIcons(card);
    syncBodyLock();
    var focusEl = card.querySelector('[autofocus]');
    if (focusEl) setTimeout(function () { try { focusEl.focus(); } catch (e) {} }, 60);
  }
  function closeModal() {
    var layer = $('#modal');
    if (!layer || layer.classList.contains('hidden')) return;
    layer.classList.add('hidden');
    $('#modal-card').innerHTML = '';
    var cb = modalDismiss; modalDismiss = null;
    syncBodyLock();
    if (cb) cb();
  }
  function modalError(id, message) {
    var node = $('#' + id); if (!node) return;
    if (message) { node.textContent = message; node.classList.remove('hidden'); } else { node.classList.add('hidden'); }
  }
  function modalHead(iconName, eyebrow, title) {
    return '<div class="modal-head"><div><span class="eyebrow">' + icon(iconName) + esc(eyebrow) + '</span><h2 class="modal-title">' + esc(title) + '</h2></div><button type="button" class="icon-btn" data-action="close-modal" aria-label="Close dialog" title="Close">' + icon('close') + '</button></div>';
  }
  function confirmDialog(title, messageHtml, confirmLabel, danger) {
    return new Promise(function (resolve) {
      var done = false;
      function settle(v) { if (done) return; done = true; resolve(v); }
      openModal(modalHead(danger ? 'alert' : 'info', 'Please confirm', title) + '<p class="modal-text">' + messageHtml + '</p><div class="modal-actions"><button type="button" class="btn btn-outline" data-action="close-modal">Cancel</button><button type="button" class="btn ' + (danger ? 'btn-danger' : 'btn-primary') + '" data-modal-confirm>' + esc(confirmLabel || 'Confirm') + '</button></div>');
      modalDismiss = function () { settle(false); };
      var yes = $('[data-modal-confirm]');
      if (yes) yes.addEventListener('click', function () { settle(true); closeModal(); });
    });
  }

  /* ---------- server console ---------- */
  function loadAdmin(seq) {
    if (!state.user || !(state.user.Policy && state.user.Policy.IsAdministrator)) return Promise.reject(new Error('Administrator access is required to open the server console.'));
    return Promise.all([api('/lumen/admin/overview'), api('/lumen/admin/users')]).then(function (results) {
      if (seq !== state.renderSeq) return;
      state.adminOverview = { overview: results[0], users: results[1] || [] };
      renderAdmin();
    });
  }
  function adminStat(iconName, label, value, note) {
    return '<div class="stat-card"><div class="stat-label">' + icon(iconName) + '<span>' + esc(label) + '</span></div><div class="stat-value">' + esc(value) + '</div><div class="stat-note" title="' + esc(note) + '">' + esc(note) + '</div></div>';
  }
  function renderAdmin() {
    var data = state.adminOverview; if (!data) return;
    var o = data.overview || {}, users = data.users || [], libs = o.Libraries || [];
    var view = $('#view');
    var transcoding = o.Transcoding || {}, probe = o.MetadataProbe || {};
    var html = '<div class="section-head console-head"><div><span class="eyebrow">' + icon('sliders') + 'Administration</span><h1 class="page-title">Server console</h1><p class="page-sub">Curate your shelves, invite the people you share with, and keep an eye on ' + esc(o.ServerName || 'Lumen') + '.</p></div><div class="admin-actions-bar"><button type="button" class="btn btn-outline btn-sm" data-action="reload-admin">' + icon('refresh') + '<span class="btn-label">Refresh</span><span class="spinner"></span></button><button type="button" class="btn btn-primary btn-sm" data-action="refresh-all">' + icon('zap') + '<span class="btn-label">Scan all libraries</span><span class="spinner"></span></button></div></div>';
    html += '<div class="stats-grid">' +
      adminStat('film', 'Titles indexed', String(o.TotalItems == null ? 0 : o.TotalItems), 'across ' + libs.length + (libs.length === 1 ? ' library' : ' libraries')) +
      adminStat('users', 'People', String(users.length), users.filter(function (u) { return !(u.Policy && u.Policy.IsDisabled); }).length + ' active') +
      adminStat('clock', 'Uptime', fmtUptime(o.UptimeSeconds), 'since ' + fmtDate(o.StartedAt)) +
      adminStat('zap', 'Transcoding', transcoding.Enabled ? 'Ready' : 'Off', transcoding.Enabled ? 'HLS on demand · up to ' + transcoding.MaxJobs + ' jobs' : 'Direct play only · optional FFmpeg') +
      '</div>';
    /* Libraries */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + icon('library') + 'Libraries</h2><p class="section-note">A library is a folder Lumen watches for films, series or music.</p></div><button type="button" class="btn btn-primary btn-sm" data-action="add-library">' + icon('plus') + 'Add library</button></div><div class="panel">';
    if (!libs.length) html += '<div class="panel-empty">No libraries yet. Add a folder to start building your collection.</div>';
    else libs.forEach(function (lib) {
      var id = esc(lib.Id), type = lib.CollectionType || 'mixed';
      var paths = lib.Paths || lib.paths || [];
      var count = lib.ChildCount == null ? 0 : lib.ChildCount;
      html += '<div class="panel-row"><div class="row-icon ' + (type === 'tvshows' ? 'tv-ico' : type === 'music' ? 'music-ico' : '') + '">' + icon(libIcon(type)) + '</div>' +
        '<div class="row-main"><div class="row-title">' + esc(lib.Name) + '<span class="badge gold">' + esc(libTypeLabel(type)) + '</span></div>' +
        '<div class="row-sub">' + count + (count === 1 ? ' title' : ' titles') + ' · ' + (lib.LastScanAt ? 'Last scanned ' + esc(fmtDate(lib.LastScanAt)) : 'Not scanned yet') + '</div>' +
        '<div class="row-paths">' + paths.map(function (p) { return icon('folder') + ' ' + esc(p); }).join('<br>') + '</div></div>' +
        '<div class="row-actions"><button type="button" class="btn btn-outline btn-sm" data-action="scan-lib" data-id="' + id + '">' + icon('refresh') + '<span class="btn-label">Scan</span><span class="spinner"></span></button>' +
        '<button type="button" class="icon-btn" data-action="edit-library" data-id="' + id + '" aria-label="Edit ' + esc(lib.Name) + '" title="Edit library">' + icon('edit') + '</button>' +
        '<button type="button" class="icon-btn danger-ink" data-action="delete-library" data-id="' + id + '" aria-label="Delete ' + esc(lib.Name) + '" title="Delete library">' + icon('trash') + '</button></div></div>';
    });
    html += '</div><p class="admin-footnote">Scanning reads file names, optional NFO files, local artwork and (when available) ffprobe metadata. Removing a library only removes its index — your files are never touched.</p></section>';
    /* Users */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + icon('users') + 'People</h2><p class="section-note">Everyone who can sign in to this server. Each person keeps their own favorites and watch progress.</p></div><div class="admin-actions-bar"><button type="button" class="btn btn-outline btn-sm" data-action="change-password">' + icon('lock') + 'Change my password</button><button type="button" class="btn btn-primary btn-sm" data-action="add-user">' + icon('plus') + 'Add user</button></div></div><div class="panel">';
    if (!users.length) html += '<div class="panel-empty">No accounts found.</div>';
    else users.forEach(function (u) {
      var uid = esc(u.Id), isSelf = state.user && u.Id === state.user.Id;
      var admin = !!(u.Policy && u.Policy.IsAdministrator), disabled = !!(u.Policy && u.Policy.IsDisabled);
      html += '<div class="panel-row"><div class="row-icon ' + (admin ? '' : 'user-ico') + '">' + icon(admin ? 'shield' : 'user') + '</div>' +
        '<div class="row-main"><div class="row-title">' + esc(u.Name) + (isSelf ? '<span class="badge green">You</span>' : '') + '<span class="badge ' + (admin ? 'gold' : 'blue') + '">' + (admin ? 'Administrator' : 'Member') + '</span>' + (disabled ? '<span class="badge red">Disabled</span>' : '') + '</div>' +
        '<div class="row-sub">' + (u.LastLoginDate ? 'Last sign-in ' + esc(fmtDate(u.LastLoginDate)) : 'Has not signed in yet') + '</div></div>' +
        '<div class="row-actions"><button type="button" class="icon-btn" data-action="edit-user" data-id="' + uid + '" aria-label="Edit ' + esc(u.Name) + '" title="Edit user">' + icon('edit') + '</button>' +
        (isSelf ? '' : '<button type="button" class="icon-btn danger-ink" data-action="delete-user" data-id="' + uid + '" aria-label="Delete ' + esc(u.Name) + '" title="Delete user">' + icon('trash') + '</button>') + '</div></div>';
    });
    html += '</div><p class="admin-footnote">Disabling a person or changing their password signs them out everywhere. Lumen always keeps at least one active administrator.</p></section>';
    /* About */
    html += '<section class="admin-section"><div class="section-head"><div><h2 class="section-title">' + icon('info') + 'About this server</h2><p class="section-note">Connection details for apps and troubleshooting.</p></div></div><div class="panel"><dl class="about-grid">';
    var facts = [
      ['Server', (o.ServerName || 'Lumen') + ' · ' + (o.Version || '')],
      ['Server ID', o.ServerId || '', true],
      ['Platform', (o.OperatingSystem || '') + ' / ' + (o.Architecture || '')],
      ['Listening on', o.Bind || ''],
      ['Data directory', o.DataDir || '', true],
      ['Started', fmtDate(o.StartedAt)],
      ['Transcoding engine', transcoding.Enabled ? (transcoding.Ffmpeg || 'FFmpeg detected') : 'Not enabled — direct play and remuxing only'],
      ['Metadata probe', probe.Ffprobe ? probe.Ffprobe : 'Not configured — file names and NFO only'],
      ['Session lifetime', Math.round((o.TokenTtlSeconds || 0) / 86400) + ' days']
    ];
    facts.forEach(function (f) { html += '<div class="about-item"><dt>' + esc(f[0]) + '</dt><dd' + (f[2] ? ' class="mono"' : '') + '>' + esc(f[1]) + '</dd></div>'; });
    html += '</dl></div><p class="admin-footnote">Point Emby-compatible apps at this server address. Use your Lumen username and password to sign in; the app discovers the rest automatically.</p></section>';
    view.innerHTML = html;
    hydrateIcons(view);
  }

  /* ---------- console forms ---------- */
  function openLibraryForm(lib) {
    var editing = !!lib;
    var type = editing ? (lib.CollectionType || 'movies') : 'movies';
    var types = [['movies', 'Movies', 'Individual films'], ['tvshows', 'TV Shows', 'Series organized in folders'], ['music', 'Music', 'Artists, albums and tracks']];
    var options = types.map(function (t) { return '<option value="' + t[0] + '"' + (t[0] === type ? ' selected' : '') + '>' + t[1] + ' — ' + t[2] + '</option>'; }).join('');
    var paths = editing ? (lib.Paths || lib.paths || []).join('\n') : '';
    var html = '<form id="library-form" novalidate>' + modalHead('library', editing ? 'Edit library' : 'New library', editing ? lib.Name : 'Add a library') +
      '<div id="library-form-error" class="form-error" role="alert" hidden></div>' +
      '<div class="field"><label for="lib-name">Library name</label><input id="lib-name" name="name" type="text" maxlength="80" autocomplete="off" placeholder="e.g. Family Films" value="' + esc(editing ? lib.Name : '') + '" autofocus required></div>' +
      '<div class="field"><label for="lib-type">Content type</label><select id="lib-type" name="collection_type"' + (editing ? ' disabled' : '') + '>' + options + '</select><span class="field-hint">' + (editing ? 'The content type is fixed when a library is created.' : 'Choose what lives in this folder. Lumen organizes each type its own way.') + '</span></div>' +
      '<div class="field"><label for="lib-paths">Media folders</label><textarea id="lib-paths" name="paths" rows="4" spellcheck="false" autocomplete="off" placeholder="One absolute folder path per line">' + esc(paths) + '</textarea><span class="field-hint">One absolute folder path per line. The folders must already exist on the machine running Lumen and be readable by it. Saved paths are rescanned automatically.</span></div>' +
      '<div class="modal-actions"><button type="button" class="btn btn-outline" data-action="close-modal">Cancel</button><button type="submit" id="library-save" class="btn btn-primary"><span class="btn-label">' + (editing ? 'Save & rescan' : 'Add & scan') + '</span><span class="spinner"></span></button></div></form>';
    openModal(html);
    var form = $('#library-form');
    form.addEventListener('submit', function (event) {
      event.preventDefault();
      var name = $('#lib-name').value.trim();
      var collectionType = editing ? type : $('#lib-type').value;
      var folders = $('#lib-paths').value.split(/\r?\n/).map(function (p) { return p.trim(); }).filter(function (p) { return !!p; });
      if (!name) { modalError('library-form-error', 'Give this library a name.'); $('#lib-name').focus(); return; }
      if (!folders.length) { modalError('library-form-error', 'Add at least one media folder path.'); $('#lib-paths').focus(); return; }
      modalError('library-form-error', '');
      var btn = $('#library-save'); setBusy(btn, true);
      var request = editing ? api('/lumen/admin/libraries/' + encodeURIComponent(lib.Id), { method: 'PUT', body: { name: name, paths: folders } }) : api('/lumen/admin/libraries', { method: 'POST', body: { name: name, collection_type: collectionType, paths: folders } });
      request.then(function () {
        closeModal();
        toast(editing ? 'Library saved. Rescanning in the background…' : 'Library added. Lumen is scanning it now…');
        return refreshLibraries().catch(function () {});
      }).then(function () { if (state.route && state.route.name === 'admin') renderRoute(); }).catch(function (e) {
        modalError('library-form-error', e.message); setBusy(btn, false);
      });
    });
  }
  function openUserForm(user) {
    var editing = !!user;
    var isAdmin = editing && !!(user.Policy && user.Policy.IsAdministrator);
    var isEnabled = editing ? !(user.Policy && user.Policy.IsDisabled) : true;
    var isSelf = editing && state.user && user.Id === state.user.Id;
    var html = '<form id="user-form" novalidate>' + modalHead('user', editing ? 'Edit account' : 'New account', editing ? user.Name : 'Add someone') +
      '<div id="user-form-error" class="form-error" role="alert" hidden></div>' +
      '<div class="field"><label for="user-name-input">Username</label><input id="user-name-input" name="name" type="text" maxlength="64" autocomplete="off" spellcheck="false" value="' + esc(editing ? user.Name : '') + '"' + (editing ? ' disabled' : ' autofocus') + ' required><span class="field-hint">' + (editing ? 'Usernames cannot be changed after the account is created.' : 'This is the name they will type into Lumen or an Emby-compatible app.') + '</span></div>' +
      '<div class="field"><label for="user-password-input">' + (editing ? 'New password' : 'Password') + '</label><input id="user-password-input" name="password" type="password" autocomplete="new-password" minlength="6" placeholder="' + (editing ? 'Leave blank to keep the current password' : 'At least 6 characters') + '"' + (editing ? '' : ' autofocus') + '><span class="field-hint">' + (editing ? 'Only fill this in to replace their password. This signs them out on other devices.' : 'Use at least 6 characters. Share it with them privately.') + '</span></div>' +
      '<div class="form-divider"></div>' +
      '<label class="check-row"><input id="user-admin" type="checkbox"' + (isAdmin ? ' checked' : '') + '><span><strong>Administrator</strong><small>Can manage libraries, people and server settings.</small></span></label>';
    if (editing) html += '<label class="check-row"><input id="user-enabled" type="checkbox"' + (isEnabled ? ' checked' : '') + (isSelf ? ' disabled' : '') + '><span><strong>Account enabled</strong><small>' + (isSelf ? 'You cannot disable your own account.' : 'Turn off to block sign-in without deleting their history.') + '</small></span></label>';
    html += '<div class="modal-actions"><button type="button" class="btn btn-outline" data-action="close-modal">Cancel</button><button type="submit" id="user-save" class="btn btn-primary"><span class="btn-label">' + (editing ? 'Save changes' : 'Create account') + '</span><span class="spinner"></span></button></div></form>';
    openModal(html);
    var form = $('#user-form');
    form.addEventListener('submit', function (event) {
      event.preventDefault();
      var name = editing ? user.Name : $('#user-name-input').value.trim();
      var password = $('#user-password-input').value;
      var admin = $('#user-admin').checked;
      var enabled = editing ? (isSelf ? true : $('#user-enabled').checked) : true;
      if (!name) { modalError('user-form-error', 'Enter a username.'); $('#user-name-input').focus(); return; }
      if (!editing && password.length < 6) { modalError('user-form-error', 'Choose a password with at least 6 characters.'); $('#user-password-input').focus(); return; }
      if (editing && password.length > 0 && password.length < 6) { modalError('user-form-error', 'The new password must have at least 6 characters.'); $('#user-password-input').focus(); return; }
      modalError('user-form-error', '');
      var btn = $('#user-save'); setBusy(btn, true);
      var body, request;
      if (editing) { body = { is_admin: admin, enabled: enabled }; if (password.length > 0) body.password = password; request = api('/lumen/admin/users/' + encodeURIComponent(user.Id), { method: 'PATCH', body: body }); }
      else { request = api('/lumen/admin/users', { method: 'POST', body: { name: name, password: password, is_admin: admin } }); }
      request.then(function (result) {
        closeModal();
        if (editing && result && state.user && result.Id === state.user.Id) {
          state.user = result;
          try { localStorage.setItem('lumen.user', JSON.stringify(result)); } catch (e) {}
          toast(password.length > 0 ? 'Password updated. Other sessions were signed out.' : 'Your account was updated.');
          return enterApp(result);
        }
        toast(editing ? 'Account updated.' : 'Account created. They can now sign in.');
        if (state.route && state.route.name === 'admin') renderRoute();
      }).catch(function (e) { modalError('user-form-error', e.message); setBusy(btn, false); });
    });
  }
  function openPasswordForm() {
    var html = '<form id="password-form" novalidate>' + modalHead('lock', 'Account security', 'Change my password') +
      '<div id="password-form-error" class="form-error" role="alert" hidden></div>' +
      '<div class="field"><label for="pw-current">Current password</label><input id="pw-current" type="password" autocomplete="current-password" autofocus required></div>' +
      '<div class="field"><label for="pw-new">New password</label><input id="pw-new" type="password" autocomplete="new-password" minlength="6" placeholder="At least 6 characters" required></div>' +
      '<div class="field"><label for="pw-confirm">Confirm new password</label><input id="pw-confirm" type="password" autocomplete="new-password" minlength="6" required></div>' +
      '<p class="field-hint">Changing your password signs out your other devices. This browser stays signed in.</p>' +
      '<div class="modal-actions"><button type="button" class="btn btn-outline" data-action="close-modal">Cancel</button><button type="submit" id="password-save" class="btn btn-primary"><span class="btn-label">Update password</span><span class="spinner"></span></button></div></form>';
    openModal(html);
    var form = $('#password-form');
    form.addEventListener('submit', function (event) {
      event.preventDefault();
      var current = $('#pw-current').value, next = $('#pw-new').value, again = $('#pw-confirm').value;
      if (!current) { modalError('password-form-error', 'Enter your current password.'); $('#pw-current').focus(); return; }
      if (next.length < 6) { modalError('password-form-error', 'The new password must have at least 6 characters.'); $('#pw-new').focus(); return; }
      if (next !== again) { modalError('password-form-error', 'The two new passwords do not match.'); $('#pw-confirm').focus(); return; }
      modalError('password-form-error', '');
      var btn = $('#password-save'); setBusy(btn, true);
      api('/lumen/admin/password', { method: 'POST', body: { current_password: current, new_password: next } }).then(function () {
        closeModal(); toast('Password updated. Other sessions were signed out.');
      }).catch(function (e) { modalError('password-form-error', e.message); setBusy(btn, false); });
    });
  }

  /* ---------- actions & lifecycle ---------- */
  function findLibrary(id) {
    var libs = (state.adminOverview && state.adminOverview.overview && state.adminOverview.overview.Libraries) || [];
    for (var i = 0; i < libs.length; i++) if (libs[i].Id === id) return libs[i];
    return null;
  }
  function findUser(id) {
    var users = (state.adminOverview && state.adminOverview.users) || [];
    for (var i = 0; i < users.length; i++) if (users[i].Id === id) return users[i];
    return null;
  }
  function scanLibrary(btn, id) {
    if (!id || (btn && btn.classList.contains('loading'))) return;
    setBusy(btn, true);
    api('/lumen/admin/libraries/' + encodeURIComponent(id) + '/scan', { method: 'POST' }).then(function (summary) {
      var s = summary || {};
      var count = s.item_count == null ? 0 : s.item_count;
      var message = 'Scan complete: ' + count + (count === 1 ? ' title' : ' titles') + ' indexed';
      if (s.removed_count) message += ', ' + s.removed_count + ' removed';
      if (s.warnings && s.warnings.length) message += ' · ' + s.warnings.length + (s.warnings.length === 1 ? ' warning' : ' warnings');
      toast(message);
      return refreshLibraries().catch(function () {}).then(function () { if (state.route && state.route.name === 'admin') renderRoute(); });
    }).catch(function (e) {
      if (e.status !== 401) { toast(e.message || 'The scan could not be completed.', 'error'); setBusy(btn, false); }
    });
  }
  function refreshAllLibraries(btn) {
    if (btn && btn.classList.contains('loading')) return;
    setBusy(btn, true);
    api('/library/refresh', { method: 'POST' }).then(function () {
      toast('A background refresh of every library has started.');
      setTimeout(function () { if (state.token && state.route && state.route.name === 'admin') renderRoute(); }, 3000);
    }).catch(function (e) { if (e.status !== 401) { toast(e.message, 'error'); setBusy(btn, false); } });
  }
  function deleteLibrary(id) {
    var lib = findLibrary(id); if (!lib) return;
    confirmDialog('Delete this library?', 'Remove <strong>' + esc(lib.Name) + '</strong> and its index from Lumen? Your media files on disk are <strong>never deleted</strong>. You can add the folder again later.', 'Delete library', true).then(function (ok) {
      if (!ok) return;
      api('/lumen/admin/libraries/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () {
        toast('Library removed. Your files are untouched.');
        return refreshLibraries().catch(function () {});
      }).then(function () { if (state.route && state.route.name === 'admin') renderRoute(); }).catch(function (e) { if (e.status !== 401) toast(e.message, 'error'); });
    });
  }
  function deleteUser(id) {
    var user = findUser(id); if (!user) return;
    confirmDialog('Delete this account?', 'Delete <strong>' + esc(user.Name) + '</strong>? They will be signed out everywhere, and their favorites and watch history will be removed. This cannot be undone.', 'Delete account', true).then(function (ok) {
      if (!ok) return;
      api('/lumen/admin/users/' + encodeURIComponent(id), { method: 'DELETE' }).then(function () {
        toast('Account deleted.');
        if (state.route && state.route.name === 'admin') renderRoute();
      }).catch(function (e) { if (e.status !== 401) toast(e.message, 'error'); });
    });
  }
  function handleAction(action, btn, event) {
    var id = btn.getAttribute('data-id') || btn.getAttribute('data-value') || '';
    switch (action) {
      case 'retry': renderRoute(); break;
      case 'reload-admin': renderRoute(); break;
      case 'goto-admin': go({ name: 'admin' }); break;
      case 'go-home': go({ name: 'home' }); break;
      case 'refresh-all': refreshAllLibraries(btn); break;
      case 'scan-lib': scanLibrary(btn, id); break;
      case 'add-library': openLibraryForm(null); break;
      case 'edit-library': var lib = findLibrary(id); if (lib) openLibraryForm(lib); break;
      case 'delete-library': deleteLibrary(id); break;
      case 'add-user': openUserForm(null); break;
      case 'edit-user': var user = findUser(id); if (user) openUserForm(user); break;
      case 'delete-user': deleteUser(id); break;
      case 'change-password': openPasswordForm(); break;
      case 'close-modal': closeModal(); break;
      case 'close-detail': closeDetail(true); break;
      case 'close-player': closePlayer(true); break;
      case 'play-detail': if (state.detailItem) playItem(state.detailItem.Id); break;
      case 'toggle-favorite': toggleUserFlag('favorite'); break;
      case 'toggle-played': toggleUserFlag('played'); break;
      case 'retry-player':
        var p = state.player; if (!p) break;
        var itemId = p.item && p.item.Id;
        closePlayer(false).then(function () { if (itemId && !state.player) playItem(itemId); });
        break;
    }
  }
  function bindEvents() {
    $('#login-form').addEventListener('submit', handleLogin);
    $('#toggle-password').addEventListener('click', function () {
      var input = $('#login-password'), show = input.type === 'password';
      input.type = show ? 'text' : 'password';
      this.innerHTML = icon(show ? 'eyeOff' : 'eye');
      this.setAttribute('aria-label', show ? 'Hide password' : 'Show password');
      this.title = show ? 'Hide password' : 'Show password';
      input.focus();
    });
    $('#logout-btn').addEventListener('click', logout);
    $('#menu-toggle').addEventListener('click', function () { openSidebar(!$('#sidebar').classList.contains('open')); });
    $('#sidebar-scrim').addEventListener('click', closeSidebar);
    $('#search-form').addEventListener('submit', function (event) {
      event.preventDefault();
      var q = $('#search-input').value.trim();
      if (q) go({ name: 'search', query: q });
    });
    $('#search-input').addEventListener('input', function () { $('#search-clear').classList.toggle('hidden', !this.value); });
    $('#search-clear').addEventListener('click', function () {
      var input = $('#search-input'); input.value = ''; $('#search-clear').classList.add('hidden'); input.focus();
      if (state.route && state.route.name === 'search') go({ name: 'home' });
    });
    window.addEventListener('hashchange', handleHashChange);
    window.addEventListener('pagehide', function () { if (state.player) reportStop(state.player, false, true); });
    $('#modal').addEventListener('click', function (event) { if (event.target === this) closeModal(); });
    $('#detail').addEventListener('click', function (event) { if (event.target === this) closeDetail(true); });
    document.addEventListener('click', function (event) {
      var target = event.target; if (!target || !target.closest) return;
      var el = target.closest('[data-action],[data-scan-lib],[data-play],[data-detail]');
      if (!el || el.disabled) return;
      if (el.hasAttribute('data-action')) { handleAction(el.getAttribute('data-action'), el, event); return; }
      if (el.hasAttribute('data-scan-lib')) { scanLibrary(el, el.getAttribute('data-scan-lib')); return; }
      if (el.hasAttribute('data-play')) { if (!state.player) playItem(el.getAttribute('data-play')); return; }
      if (el.hasAttribute('data-detail')) { if (!state.player) openDetail(el.getAttribute('data-detail')); }
    });
    document.addEventListener('keydown', function (event) {
      if (event.key === 'Escape') {
        if (!$('#modal').classList.contains('hidden')) { event.preventDefault(); closeModal(); return; }
        if (state.player) { event.preventDefault(); closePlayer(true); return; }
        if (!$('#detail').classList.contains('hidden')) { event.preventDefault(); closeDetail(true); }
        return;
      }
      if (event.key === 'Enter' || event.key === ' ') {
        var target = event.target; if (!target || !target.closest) return;
        var card = target.closest('article[data-detail][role="button"]');
        if (card) { event.preventDefault(); openDetail(card.getAttribute('data-detail')); }
      }
    });
  }
  function boot() {
    hydrateIcons(document);
    var eye = $('#toggle-password'); if (eye) eye.innerHTML = icon('eye');
    bindEvents();
    if (state.token && state.user) enterApp(state.user);
    else showLogin();
  }
  boot();



})();