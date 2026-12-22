#!/usr/bin/env node
// Lumen v0.4 integration suite. Node 20+ built-ins only; no real accounts or external network.
// Run against a freshly started instance with an empty data directory and generated media fixtures.
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const BASE = (process.env.LUMEN_TEST_BASE || 'http://127.0.0.1:18096').replace(/\/+$/, '');
const MEDIA = process.env.LUMEN_TEST_MEDIA || path.resolve('fixtures/generated/media');
const ADMIN = BASE + '/lumen/admin';
const RUN = Date.now().toString(36) + '-' + process.pid;
const TOKEN = 'lumen-local';
const VERSION = { v: '1.16.1', c: 'lumen-v04-e2e' };
const SU_USER = 'lumen_suite_user';
const SU_PASS = 'L-Suite!Pass-2026';
const OS_KEY = 'suite-api-key-not-real';
const OS_USER = 'suite-os-user';
const OS_PASS = 'SuiteOsPass-not-real';
const OS_JWT = 'suite-os-jwt-not-real';
const SRT = '1\r\n00:00:00,000 --> 00:00:02,000\r\n开源字幕站提供的简体字幕\r\n';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let mockServer;
let MOCK = '';
const bufA = fs.readFileSync(walk(path.join(MEDIA, 'Movies'), '.mp4')[0]);
const bufB = Buffer.from(bufA);
const MOCK_STATE = { osLogin: 0, osSearch: 0, osDownload: 0, osCdn: 0, osCdnHeaders: [], files: [] };

function mockVideo(req, res, label, buf) {
  MOCK_STATE.files.push({ label, method: req.method, range: req.headers.range || null });
  const headers = { 'Content-Type': 'video/mp4', 'Accept-Ranges': 'bytes' };
  if (req.method === 'HEAD') { res.writeHead(200, { ...headers, 'Content-Length': String(buf.length) }); return res.end(); }
  const match = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range || '');
  if (match) {
    const start = Number(match[1]);
    const end = match[2] ? Math.min(Number(match[2]), buf.length - 1) : buf.length - 1;
    if (start > end || start >= buf.length) { res.writeHead(416, { 'Content-Range': 'bytes */' + buf.length }); return res.end(); }
    res.writeHead(206, { ...headers, 'Content-Length': String(end - start + 1), 'Content-Range': 'bytes ' + start + '-' + end + '/' + buf.length });
    return res.end(buf.subarray(start, end + 1));
  }
  res.writeHead(200, { ...headers, 'Content-Length': String(buf.length) });
  res.end(buf);
}
async function readJsonBody(req) {
  const chunks = [];
  for await (const chunk of req) chunks.push(chunk);
  return JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}');
}
function mockJson(res, status, body) {
  const text = JSON.stringify(body);
  res.writeHead(status, { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(text) });
  res.end(text);
}
async function handleMock(req, res) {
  const u = new URL(req.url, 'http://127.0.0.1');
  const pathname = u.pathname;
  if (pathname === '/files/lever.mp4' && (req.method === 'GET' || req.method === 'HEAD')) return mockVideo(req, res, 'lever.mp4', bufA);
  if (pathname === '/files/vendor-sample.mp4' && (req.method === 'GET' || req.method === 'HEAD')) return mockVideo(req, res, 'vendor-sample.mp4', bufB);
  if (pathname === '/files/protected-sample.mp4' && (req.method === 'GET' || req.method === 'HEAD')) return mockVideo(req, res, 'protected-sample.mp4', bufB);
  if (pathname === '/opensubtitles/login' && req.method === 'POST') {
    MOCK_STATE.osLogin++;
    const b = await readJsonBody(req);
    if (req.headers['api-key'] !== OS_KEY || b.username !== OS_USER || b.password !== OS_PASS) return mockJson(res, 401, { message: 'bad credentials' });
    return mockJson(res, 200, { token: OS_JWT, base_url: MOCK + '/opensubtitles', user: { allowed_downloads: 100 } });
  }
  if (pathname === '/opensubtitles/subtitles' && req.method === 'GET') {
    MOCK_STATE.osSearch++;
    const auth = req.headers.authorization;
    if (req.headers['api-key'] !== OS_KEY || auth !== 'Bearer ' + OS_JWT) return mockJson(res, 401, { message: 'unauthorized' });
    return mockJson(res, 200, { data: [{ attributes: { language: 'zh-cn', files: [{ file_id: 4242, file_name: 'mock-zh.srt' }] } }] });
  }
  if (pathname === '/opensubtitles/download' && req.method === 'POST') {
    MOCK_STATE.osDownload++;
    const b = await readJsonBody(req);
    if (req.headers['api-key'] !== OS_KEY || req.headers.authorization !== 'Bearer ' + OS_JWT || b.file_id !== 4242) return mockJson(res, 401, { message: 'unauthorized download' });
    return mockJson(res, 200, { link: MOCK + '/os-cdn/zh.srt', file_name: 'mock-zh.srt', remaining: 99 });
  }
  if (pathname === '/os-cdn/zh.srt' && req.method === 'GET') {
    MOCK_STATE.osCdn++;
    MOCK_STATE.osCdnHeaders.push({ apiKey: req.headers['api-key'], authorization: req.headers.authorization });
    res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8', 'Content-Length': Buffer.byteLength(SRT) });
    return res.end(SRT);
  }
  return mockJson(res, 404, { error: 'unhandled mock route ' + req.method + ' ' + pathname });
}

async function adminCall(method, route, body) {
  const opts = { method, headers: {} };
  if (body !== undefined) { opts.headers['Content-Type'] = 'application/json'; opts.body = JSON.stringify(body); }
  const res = await fetch(ADMIN + route, opts);
  const text = await res.text();
  let json = null;
  try { json = text ? JSON.parse(text) : null; } catch (_) {}
  return { status: res.status, text, json, headers: res.headers };
}
async function put(route, body) { return adminCall('PUT', route, body); }
async function post(route, body) { return adminCall('POST', route, body); }
async function patch(route, body) { return adminCall('PATCH', route, body); }
async function del(route) { return adminCall('DELETE', route); }
function expect(r, status, label) {
  if (r.status !== status) throw new Error(label + ': expected HTTP ' + status + ', got ' + r.status + ': ' + (r.text || '').slice(0, 900));
  return r;
}
async function embyJson(method, route, body) {
  const opts = { method, headers: { 'X-Emby-Token': TOKEN } };
  if (body !== undefined) { opts.headers['Content-Type'] = 'application/json'; opts.body = JSON.stringify(body); }
  const res = await fetch(BASE + '/emby' + route, opts);
  const text = await res.text();
  let json = null;
  try { json = text ? JSON.parse(text) : null; } catch (_) {}
  return { status: res.status, text, json, headers: res.headers };
}
async function inventory() {
  const r = expect(await embyJson('GET', '/Users/' + S.uid + '/Items?Recursive=true&Limit=1000&Fields=MediaSources'), 200, 'Emby inventory');
  return r.json.Items || [];
}
function normPath(p) { let s = String(p); if (s.startsWith('\\\\?\\')) s = s.slice(4); return path.resolve(s).replace(/\\/g, '/').toLowerCase(); }
function sourcePath(item) {
  const source = Array.isArray(item.MediaSources) && item.MediaSources.length ? item.MediaSources[0] : null;
  const raw = String((source && source.Path) || item.Path || ''); return raw ? normPath(raw) : '';
}
function byPath(items, file) { const wanted = normPath(file); return items.find((x) => sourcePath(x) === wanted); }

function subQuery(endpoint, params, opts = {}) {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v === undefined || v === null) continue;
    if (Array.isArray(v)) { for (const one of v) q.append(k, String(one)); } else q.append(k, String(v));
  }
  return BASE + '/rest/' + endpoint + (opts.view ? '.view' : '') + '?' + q.toString();
}
async function subCall(endpoint, params, opts = {}) {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v === undefined || v === null) continue;
    if (Array.isArray(v)) { for (const one of v) q.append(k, String(one)); } else q.append(k, String(v));
  }
  let res;
  if (opts.post) {
    res = await fetch(BASE + '/rest/' + endpoint + (opts.view ? '.view' : '') + '?' + q.toString(), { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: q.toString() });
  } else {
    res = await fetch(BASE + '/rest/' + endpoint + (opts.view ? '.view' : '') + '?' + q.toString());
  }
  const text = await res.text();
  let json = null;
  try { json = JSON.parse(text); } catch (_) {}
  return { status: res.status, headers: res.headers, text, json, body: json ? json['subsonic-response'] : null };
}
async function subRaw(endpoint, params, headers = {}) {
  const res = await fetch(subQuery(endpoint, params), { headers });
  const buf = Buffer.from(await res.arrayBuffer());
  return { status: res.status, headers: res.headers, buf, text: buf.toString('utf8') };
}
function subOk(r, label) {
  if (r.status !== 200 || !r.body) throw new Error(label + ': expected Subsonic response, got HTTP ' + r.status + ': ' + r.text.slice(0, 800));
  if (r.body.status !== 'ok') throw new Error(label + ': Subsonic failed: ' + JSON.stringify(r.body.error) + ' ' + r.text.slice(0, 500));
  assert.equal(r.body.version, '1.16.1'); assert.equal(r.body.type, 'lumen'); assert.equal(r.body.serverVersion, '0.5.0'); assert.equal(r.body.openSubsonic, true);
  return r.body;
}
function subFail(r, code, label) {
  assert.equal(r.status, 200, label + ' HTTP status');
  if (!r.body) throw new Error(label + ': expected envelope, got ' + r.text.slice(0, 500));
  assert.equal(r.body.status, 'failed', label);
  assert.equal(r.body.error && r.body.error.code, code, label + ': ' + JSON.stringify(r.body.error));
}
async function waitFor(fn, label, timeout = 30000, interval = 150) {
  const end = Date.now() + timeout; let last;
  while (Date.now() < end) { try { const v = await fn(); if (v) return v; } catch (e) { last = e; } await sleep(interval); }
  throw new Error('Timed out waiting for ' + label + (last ? ': ' + last.message : ''));
}
function walk(dir, ext) {
  const out = [];
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, ent.name);
    if (ent.isDirectory()) out.push(...walk(p, ext));
    else if (ent.name.toLowerCase().endsWith(ext)) out.push(p);
  }
  return out;
}

const S = { root: null, moviesDir: null, musicDir: null, uid: null, libIds: [], sources: [], originalMovies: [], originalAudio: [], originalSubtitles: [] };
const results = [];
async function test(name, fn) { try { await fn(); results.push({ name, ok: true }); console.log('  PASS  ' + name); } catch (e) { results.push({ name, ok: false, error: e }); console.log('  FAIL  ' + name + '\n        ' + String(e && e.stack || e).split('\n').slice(0, 6).join('\n        ')); } }
async function automation() { return expect(await adminCall('GET', '/automation'), 200, 'automation snapshot').json; }
async function setSettings(body, expected = 200) { return expect(await put('/settings', body), expected, 'settings update'); }
async function createUrlSource(title, fileName, libraryId) {
  const r = expect(await post('/sources', { name: title, kind: 'url', config: { url: MOCK + '/files/' + fileName, title, delivery: 'download' }, target_library_id: libraryId, enabled: false }), 200, 'create URL source');
  S.sources.push(r.json.Source.Id); return r.json.Source.Id;
}
async function queueDownload(sourceId) { return expect(await post('/sources/' + sourceId + '/poll'), 200, 'poll URL source').json; }

async function run() {
  console.log('Lumen v0.4 integration suite against ' + BASE + ' (run ' + RUN + ')');
  if (!fs.existsSync(path.join(MEDIA, 'Movies')) || !fs.existsSync(path.join(MEDIA, 'Music'))) throw new Error('Generated fixtures not found at LUMEN_TEST_MEDIA=' + MEDIA + '; run scripts/make_fixtures.py with FFmpeg first');
  S.root = fs.mkdtempSync(path.join(os.tmpdir(), 'lumen-v04-e2e-'));
  S.moviesDir = path.join(S.root, 'Movies'); S.musicDir = path.join(S.root, 'Music');
  fs.cpSync(path.join(MEDIA, 'Movies'), S.moviesDir, { recursive: true }); fs.cpSync(path.join(MEDIA, 'Music'), S.musicDir, { recursive: true });
  S.originalMovies = walk(S.moviesDir, '.mp4'); S.originalAudio = walk(S.musicDir, '.mp3'); S.originalSubtitles = walk(S.moviesDir, '.srt');
  assert.ok(S.originalMovies.length >= 1 && S.originalAudio.length >= 2, 'fixtures must include local movies and music');
  mockServer = http.createServer((req, res) => { handleMock(req, res).catch((e) => { try { mockJson(res, 500, { error: String(e) }); } catch (_) {} }); });
  await new Promise((resolve, reject) => { mockServer.once('error', reject); mockServer.listen(0, '127.0.0.1', resolve); });
  MOCK = 'http://127.0.0.1:' + mockServer.address().port;
  const overview = expect(await adminCall('GET', '/overview'), 200, 'overview').json;
  S.uid = overview.LocalUser.Id;
  const AUTH = { ...VERSION, u: SU_USER, p: SU_PASS };
  const API_AUTH = { ...VERSION, u: SU_USER, p: SU_PASS, f: 'json' };

  try {
    await test('Subsonic is disabled by default, with generic credential failures and XML binary errors', async () => {
      assert.equal(overview.Version, '0.5.0');
      const disabled = await subCall('ping', { ...API_AUTH });
      assert.equal(disabled.headers.get('content-type').includes('application/json'), true); subFail(disabled, 40, 'disabled ping');
      const raw = await subRaw('ping', { ...AUTH });
      assert.equal(raw.status, 200); assert.match(raw.headers.get('content-type'), /text\/xml/); assert.match(raw.text, /<error code="40"/); assert.equal(raw.text.includes(SU_PASS), false);
      const bin = await subRaw('stream', { ...AUTH, id: 'not-a-real-song' });
      assert.equal(bin.status, 200); assert.match(bin.headers.get('content-type'), /text\/xml/); assert.match(bin.text, /<error code="40"/);
    });

    await test('lifecycle and Subsonic settings are write-only, validated atomically, and enforce ranges', async () => {
      let snap = await automation(); let st = snap.Settings;
      assert.equal(st.SubsonicEnabled, false); assert.equal(st.SubsonicPasswordConfigured, false);
      assert.equal(st.LifecycleEnabled, true); assert.equal(st.LifecycleReclaimDownloads, false); assert.equal(st.LifecycleReclaimSubtitles, false);
      assert.equal(st.LifecycleGraceSeconds, 1800); assert.equal(st.LifecycleIdleSeconds, 7200);
      let bad = await setSettings({ subsonic_enabled: true, subsonic_username: 'should_not_persist', subsonic_password: 'ShouldNotPersistSecret', lifecycle_grace_secs: -1 }, 400);
      let after = await automation();
      assert.equal(after.Settings.SubsonicEnabled, false); assert.equal(after.Settings.SubsonicPasswordConfigured, false);
      assert.equal(JSON.stringify(after).includes('ShouldNotPersistSecret'), false); assert.equal(after.text, undefined);
      bad = await setSettings({ lifecycle_idle_secs: 604801, subsonic_password: 'AnotherRejectedSecret' }, 400);
      assert.equal((await automation()).Settings.LifecycleIdleSeconds, 7200); assert.equal(JSON.stringify(await automation()).includes('AnotherRejectedSecret'), false);
      const r = await setSettings({ subsonic_enabled: true, subsonic_username: SU_USER, subsonic_password: SU_PASS, os_api_base: MOCK + '/opensubtitles', os_api_key: OS_KEY, os_username: OS_USER, os_password: OS_PASS, auto_subtitles: true, lifecycle_enabled: true, lifecycle_reclaim_downloads: true, lifecycle_reclaim_subtitles: true, lifecycle_grace_secs: 6, lifecycle_idle_secs: 60 });
      st = r.json.Settings;
      assert.equal(st.SubsonicEnabled, true); assert.equal(st.SubsonicUsername, SU_USER); assert.equal(st.SubsonicPasswordConfigured, true);
      assert.equal(st.OpenSubtitlesApiKeyConfigured, true); assert.equal(st.OpenSubtitlesPasswordConfigured, true); assert.equal(st.AutoSubtitles, true);
      assert.equal(st.LifecycleEnabled, true); assert.equal(st.LifecycleReclaimDownloads, true); assert.equal(st.LifecycleReclaimSubtitles, true); assert.equal(st.LifecycleGraceSeconds, 6); assert.equal(st.LifecycleIdleSeconds, 60);
      const raw = await adminCall('GET', '/automation');
      for (const secret of [SU_PASS, OS_KEY, OS_PASS, OS_JWT]) { assert.equal(r.text.includes(secret), false, 'PUT leaked a secret'); assert.equal(raw.text.includes(secret), false, 'GET leaked a secret'); }
      const blank = await setSettings({ subsonic_password: '', os_password: '' });
      assert.equal(blank.json.Settings.SubsonicPasswordConfigured, true, 'blank Subsonic password keeps the stored one'); assert.equal(blank.json.Settings.OpenSubtitlesPasswordConfigured, true);
    });

    await test('Subsonic authenticates plain, hex-encoded, salted MD5, POST forms and .view routes', async () => {
      subOk(await subCall('ping', API_AUTH), 'plain GET JSON');
      subOk(await subCall('ping', { ...VERSION, u: SU_USER, p: 'enc:' + Buffer.from(SU_PASS, 'utf8').toString('hex'), f: 'json' }), 'enc:hex password');
      const salt = 'LumenSalt!42'; const token = crypto.createHash('md5').update(SU_PASS + salt).digest('hex').toUpperCase();
      subOk(await subCall('ping', { ...VERSION, u: SU_USER, t: token, s: salt, f: 'json' }), 'salted MD5 token');
      subOk(await subCall('ping', { ...API_AUTH }, { post: true, view: true }), 'POST .view JSON');
      const xmlPost = await subCall('ping', { ...AUTH }, { post: true }); assert.equal(xmlPost.status, 200); assert.match(xmlPost.headers.get('content-type'), /xml/); assert.match(xmlPost.text, /^<subsonic-response[^>]+status="ok"/);

      subFail(await subCall('ping', { ...API_AUTH, apiKey: 'caller-supplied-unsupported-key' }), 42, 'unsupported apiKey');
      subFail(await subCall('ping', { ...API_AUTH, p: 'wrong-password' }), 40, 'wrong password');
      subFail(await subCall('ping', { ...API_AUTH, u: 'not-lumen-user' }), 40, 'wrong username');
      subFail(await subCall('ping', { ...VERSION, u: SU_USER, t: '0'.repeat(32), s: 'salt', f: 'json' }), 40, 'wrong token');
      const missing = { ...VERSION, u: SU_USER, p: SU_PASS, f: 'json' }; delete missing.c;
      subFail(await subCall('ping', missing), 10, 'missing client name');
      subFail(await subCall('getUser', { ...API_AUTH, username: 'definitely-not-a-configured-user' }), 50, 'unknown getUser');
      subFail(await subCall('getPlaylist', { ...API_AUTH, id: 'not-a-real-playlist' }), 70, 'unknown playlist');
      const badBin = await subRaw('download', { ...AUTH, p: 'wrong', id: 'x' });
      assert.equal(badBin.status, 200); assert.match(badBin.headers.get('content-type'), /text\/xml/); assert.match(badBin.text, /<error code="40"/);
      assert.equal(badBin.text.includes('wrong-password'), false);
    });

    await test('local films and music scan into Emby and the integrated music index', async () => {
      for (const [key, type, name, dir] of [['movieLib', 'movies', 'Lumen v04 本地电影', S.moviesDir], ['musicLib', 'music', 'Lumen v04 本地音乐', S.musicDir]]) {
        const r = expect(await post('/libraries', { name: name + ' ' + RUN, collection_type: type, paths: [dir] }), 200, 'create ' + type + ' library');
        S[key] = r.json.Id; S.libIds.push(S[key]);
        const scan = expect(await post('/libraries/' + S[key] + '/scan'), 200, 'scan ' + type);
        assert.ok(scan.json.item_count > 0, 'scan result ' + JSON.stringify(scan.json));
      }
      const items = await waitFor(async () => { const all = await inventory(); return all.some((x) => x.Type === 'Audio') && S.originalMovies.every((p) => byPath(all, p)) ? all : null; }, 'scanned Emby inventory', 15000);
      const localMovie = byPath(items, S.originalMovies[0]); assert.ok(localMovie && localMovie.Type === 'Movie'); S.localMovie = localMovie.Id;
      assert.equal(items.filter((x) => x.Type === 'Audio').length, S.originalAudio.length);
      assert.equal(items.some((x) => x.Type === 'MusicAlbum'), true);
    });

    await test('Subsonic browses artists, albums and songs carrying the same playable Emby IDs', async () => {
      const xml = await subCall('getMusicFolders', { ...AUTH });
      assert.equal(xml.headers.get('content-type').includes('xml'), true); assert.match(xml.text, /^<subsonic-response[^>]+status="ok"/); assert.match(xml.text, /<musicFolders>/); assert.match(xml.text, /<musicFolder id="/);
      const folders = subOk(await subCall('getMusicFolders', API_AUTH), 'getMusicFolders JSON').musicFolders.musicFolder;
      assert.ok(Array.isArray(folders) && folders.length >= 1, 'folders ' + JSON.stringify(folders)); assert.equal(folders.some((x) => x.name.includes('本地电影')), false, 'only music libraries are music folders');
      assert.ok(folders.some((x) => x.name === 'Lumen v04 本地音乐 ' + RUN));
      const artistsBody = subOk(await subCall('getArtists', API_AUTH), 'getArtists');
      const artists = (artistsBody.artists.index || []).flatMap((g) => g.artist || []);
      assert.ok(artists.length >= 1, 'expected at least one artist'); const artist = artists[0]; S.artistId = artist.id;
      assert.ok(artist.albumCount >= 1); assert.ok(artist.name.length > 0);
      const artistBody = subOk(await subCall('getArtist', { ...API_AUTH, id: S.artistId }), 'getArtist').artist;
      assert.equal(artistBody.id, S.artistId); assert.ok(Array.isArray(artistBody.album) && artistBody.album.length >= 1); const albumRef = artistBody.album[0]; S.albumId = albumRef.id;
      assert.equal(albumRef.songCount, S.originalAudio.length); assert.ok(albumRef.coverArt, 'album coverArt id');
      const album = subOk(await subCall('getAlbum', { ...API_AUTH, id: S.albumId }), 'getAlbum').album;
      assert.equal(album.id, S.albumId); assert.equal(album.song.length, S.originalAudio.length);
      assert.deepEqual(album.song.map((x) => x.size).sort((a, b) => a - b), S.originalAudio.map((p) => fs.statSync(p).size).sort((a, b) => a - b));
      for (const song of album.song) { assert.equal(song.isDir, false); assert.ok(song.id && song.title && song.suffix === 'mp3' && song.contentType === 'audio/mpeg'); assert.ok(song.duration > 0); }
      S.songId = album.song[0].id; S.songTitle = album.song[0].title; S.songSize = album.song[0].size; S.coverId = album.song[0].coverArt || album.coverArt;
      assert.ok(S.coverId, 'song coverArt id');
      const one = subOk(await subCall('getSong', { ...API_AUTH, id: S.songId }), 'getSong').song;
      assert.equal(one.id, S.songId); assert.equal(one.album, album.name); assert.equal(one.artist, artist.name); assert.equal(one.albumId, S.albumId);
      const foldersEmby = await inventory(); assert.ok(foldersEmby.some((x) => x.Id === S.songId && x.Type === 'Audio'));
      const lists = subOk(await subCall('getAlbumList2', { ...API_AUTH, type: 'alphabeticalByName', size: 50 }), 'getAlbumList2');
      assert.ok(lists.albumList2.album.some((x) => x.id === S.albumId));
      const legacy = subOk(await subCall('getAlbumList', { ...API_AUTH, type: 'alphabeticalByName', size: 50 }), 'getAlbumList');
      const legacyAlbum = legacy.albumList.album.find((x) => x.id === S.albumId); assert.ok(legacyAlbum && legacyAlbum.isDir === true);
      const searched = subOk(await subCall('search3', { ...API_AUTH, query: S.songTitle, artistCount: 10, albumCount: 10, songCount: 10 }), 'search3').searchResult3;
      assert.ok((searched.song || []).some((x) => x.id === S.songId), 'search3 finds song');
      const legacySearch = subOk(await subCall('search2', { ...API_AUTH, query: S.songTitle, artistCount: 10, albumCount: 10, songCount: 10 }), 'search2').searchResult2;
      assert.ok((legacySearch.song || []).some((x) => x.id === S.songId), 'search2 finds song');
      const random = subOk(await subCall('getRandomSongs', { ...API_AUTH, size: 10 }), 'getRandomSongs').randomSongs.song;
      assert.ok(Array.isArray(random) && random.length === S.originalAudio.length);
      const scanStatus = subOk(await subCall('getScanStatus', API_AUTH), 'getScanStatus'); assert.ok(scanStatus.scanStatus && typeof scanStatus.scanStatus.scanning === 'boolean', 'getScanStatus exposes its required scanning flag');
      const user = subOk(await subCall('getUser', { ...API_AUTH, username: SU_USER }), 'getUser').user; assert.equal(user.username, SU_USER);
    });

    await test('original audio is byte-exact through stream, Range, HEAD and download; embedded metadata endpoints stay raw', async () => {
      const originals = S.originalAudio.map((p) => fs.readFileSync(p));
      const plain = await subRaw('stream', { ...VERSION, u: SU_USER, p: SU_PASS, id: S.songId });
      assert.equal(plain.status, 200); assert.equal(plain.buf.length, S.songSize); assert.ok(originals.some((b) => b.equals(plain.buf)), 'stream must equal an original mp3 byte-for-byte');
      assert.match(plain.headers.get('content-type'), /^audio\/mpeg/); assert.equal(plain.headers.get('accept-ranges'), 'bytes'); assert.equal((plain.headers.get('content-disposition') || '').includes('attachment'), false);
      const part = await subRaw('stream', { ...VERSION, u: SU_USER, p: SU_PASS, id: S.songId }, { Range: 'bytes=0-255' });
      assert.equal(part.status, 206); assert.equal(part.buf.length, 256); assert.ok(part.buf.equals(plain.buf.subarray(0, 256))); assert.equal(part.headers.get('content-range'), 'bytes 0-255/' + plain.buf.length); assert.equal(part.headers.get('content-length'), '256');
      const tail = await subRaw('stream', { ...VERSION, u: SU_USER, p: SU_PASS, id: S.songId }, { Range: 'bytes=-128' });
      assert.equal(tail.status, 206); assert.equal(tail.buf.length, 128); assert.ok(tail.buf.equals(plain.buf.subarray(plain.buf.length - 128)));
      const head = await subRaw('stream', { ...VERSION, u: SU_USER, p: SU_PASS, id: S.songId }, { Range: 'bytes=0-999999999' });
      assert.equal(head.status, 206); assert.equal(head.buf.length, plain.buf.length);
      const dl = await subRaw('download', { ...VERSION, u: SU_USER, p: SU_PASS, id: S.songId });
      assert.equal(dl.status, 200); assert.ok(dl.buf.equals(plain.buf)); assert.match(dl.headers.get('content-disposition') || '', /attachment/i);
      const art = await subRaw('getCoverArt', { ...VERSION, u: SU_USER, p: SU_PASS, id: S.coverId });
      assert.equal(art.status, 200); assert.match(art.headers.get('content-type'), /^image\//); assert.ok(art.buf.length > 100);
      const missing = await subRaw('getCoverArt', { ...VERSION, u: SU_USER, p: SU_PASS, id: 'not-real-art' });
      assert.equal(missing.status, 200); assert.match(missing.headers.get('content-type'), /text\/xml/); assert.match(missing.text, /<error code="70"/);
    });

    await test('favorites are atomic, scrobbling distinguishes now-playing from submission, and state is shared with Emby', async () => {
      const starred = subOk(await subCall('star', { ...API_AUTH, id: S.songId }), 'star song');
      assert.equal(starred.status, 'ok');
      let song = subOk(await subCall('getSong', { ...API_AUTH, id: S.songId }), 'starred song').song; assert.ok(song.starred, 'song should carry starred timestamp');
      let starredList = subOk(await subCall('getStarred2', API_AUTH), 'getStarred2').starred2; assert.ok((starredList.song || []).some((x) => x.id === S.songId));
      let ui = expect(await embyJson('GET', '/Users/' + S.uid + '/Items/' + S.songId), 200, 'Emby song user data').json;
      assert.equal(ui.UserData.IsFavorite, true, 'Subsonic star reflected in Emby UserData');
      subOk(await subCall('unstar', { ...API_AUTH, id: S.songId }), 'unstar song');
      song = subOk(await subCall('getSong', { ...API_AUTH, id: S.songId }), 'unstarred song').song; assert.equal(song.starred, undefined);
      ui = expect(await embyJson('GET', '/Users/' + S.uid + '/Items/' + S.songId), 200, 'Emby after unstar').json; assert.equal(ui.UserData.IsFavorite, false);
      const badStar = await subCall('star', { ...API_AUTH, id: [S.songId, 'missing-song-id'] }); subFail(badStar, 70, 'atomic star rejects missing id');
      song = subOk(await subCall('getSong', { ...API_AUTH, id: S.songId }), 'atomic star left unchanged').song; assert.equal(song.starred, undefined, 'valid id must not be starred when another id fails');

      subOk(await subCall('scrobble', { ...API_AUTH, id: S.songId, submission: 'false', time: Date.now() }), 'scrobble now playing only');
      song = subOk(await subCall('getSong', { ...API_AUTH, id: S.songId }), 'not yet submitted').song; assert.ok(!song.playCount, 'submission=false must not increment playCount');
      const now = Date.now();
      subOk(await subCall('scrobble', { ...API_AUTH, id: S.songId, submission: 'true', time: now }), 'scrobble submitted');
      song = subOk(await subCall('getSong', { ...API_AUTH, id: S.songId }), 'submitted play').song; assert.equal(song.playCount, 1); assert.ok(song.lastPlayed, 'lastPlayed after submission');
      const albumAfter = subOk(await subCall('getAlbum', { ...API_AUTH, id: S.albumId }), 'album playCount').album; assert.equal(albumAfter.playCount, 1);
      ui = expect(await embyJson('GET', '/Users/' + S.uid + '/Items/' + S.songId), 200, 'Emby play count').json; assert.equal(ui.UserData.PlayCount, 1); assert.ok(ui.UserData.LastPlayedDate, 'Emby LastPlayedDate records submitted scrobble');
    });

    let videoA, subtitleA, videoSizeA, subtitleSizeA;
    await test('an explicit URL download and its automatic subtitle become owned ephemeral resources', async () => {
      const title = 'Lumen v04 Reclaimable ' + RUN;
      S.sourceA = await createUrlSource(title, 'lever.mp4', S.movieLib);
      const report = await queueDownload(S.sourceA); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Queued, 1); assert.equal(report.Partial, false, JSON.stringify(report));
      const completed = await waitFor(async () => { const a = await automation(); const j = a.Jobs.find((x) => x.SourceId === S.sourceA); if (j && j.Status === 'failed') throw new Error('download job failed: ' + j.Error); return j && j.Status === 'completed' && j.TargetPath && fs.existsSync(j.TargetPath) && j; }, 'URL download completion', 35000);
      assert.equal(path.resolve(path.dirname(completed.TargetPath)).toLowerCase(), path.resolve(S.moviesDir).toLowerCase(), 'download belongs to configured movie folder');
      videoA = completed.TargetPath; videoSizeA = fs.statSync(videoA).size; assert.equal(videoSizeA, bufA.length); assert.ok(fs.readFileSync(videoA).equals(bufA), 'downloaded bytes are exact');
      assert.equal(fs.readdirSync(S.moviesDir).some((n) => n.toLowerCase().endsWith('.part')), false, 'no partial temporary file left behind');
      const itemA = await waitFor(async () => byPath(await inventory(), videoA), 'downloaded Emby Movie', 15000); S.itemA = itemA.Id;
      const subtitleJob = await waitFor(async () => { const a = await automation(); const j = a.Subtitles.find((x) => x.ItemId === S.itemA && x.Provider === 'opensubtitles'); if (j && j.Status === 'failed') throw new Error('subtitle job failed: ' + j.Error); return j && j.Status === 'completed' && j.FilePath && fs.existsSync(j.FilePath) && j; }, 'automatic OpenSubtitles subtitle', 35000);
      subtitleA = subtitleJob.FilePath; subtitleSizeA = fs.statSync(subtitleA).size;
      assert.equal(subtitleJob.Language, 'zh-Hans'); assert.equal(normPath(path.dirname(subtitleA)), normPath(S.moviesDir)); assert.match(path.basename(subtitleA), /\.zh-Hans\.srt$/i);
      assert.equal(fs.readFileSync(subtitleA, 'utf8'), SRT);
      assert.ok(MOCK_STATE.osLogin >= 1 && MOCK_STATE.osSearch >= 1 && MOCK_STATE.osDownload >= 1 && MOCK_STATE.osCdn >= 1, 'OS mock should be exercised: ' + JSON.stringify(MOCK_STATE));
      assert.ok(MOCK_STATE.osCdnHeaders.length >= 1 && MOCK_STATE.osCdnHeaders.every((h) => !h.apiKey && !h.authorization), 'CDN must not receive API credentials');
      let a = await automation();
      assert.equal(a.Settings.LifecycleReclaimDownloads, true); assert.equal(a.Settings.LifecycleReclaimSubtitles, true);
      const owned = a.Lifecycle.Resources.filter((x) => x.ItemId === S.itemA); assert.equal(owned.length, 2, 'two owned resources: ' + JSON.stringify(owned));
      const media = owned.find((x) => x.Kind === 'media'); const subtitles = owned.find((x) => x.Kind === 'subtitle');
      assert.ok(media && subtitles); assert.equal(media.Origin, 'download'); assert.equal(subtitles.Origin, 'subtitle_provider'); assert.equal(media.State, 'active'); assert.equal(subtitles.State, 'active');
      assert.equal(media.SizeBytes, videoSizeA); assert.equal(subtitles.SizeBytes, subtitleSizeA);
      assert.equal(normPath(media.Path), normPath(videoA)); assert.equal(normPath(subtitles.Path), normPath(subtitleA));
      assert.equal(a.Lifecycle.Leases.some((x) => x.ItemId === S.itemA), false, 'ownership alone does not start a playback lease');
    });

    await test('Emby playback, progress and Stopped use a grace lease; early sweep protects files, background sweep removes only owned artifacts', async () => {
      assert.equal((await automation()).Lifecycle.Policy.GraceSeconds, 6);
      let stop = expect(await embyJson('POST', '/Sessions/Playing', { ItemId: S.itemA }), 204, 'Sessions Playing');
      let lease = await waitFor(async () => (await automation()).Lifecycle.Leases.find((x) => x.ItemId === S.itemA && x.State === 'playing'), 'playing lease', 3000, 30);
      assert.ok(lease.LastAccess > 0 && lease.AccessCount >= 1); assert.equal(fs.existsSync(videoA) && fs.existsSync(subtitleA), true);
      expect(await embyJson('POST', '/Sessions/Playing/Progress', { ItemId: S.itemA, PositionTicks: 10000000 }), 204, 'Sessions Progress');
      let early = expect(await post('/lifecycle/sweep'), 200, 'sweep while playing').json;
      assert.equal(early.Reclaimed, 0, 'playing lease must not be reclaimed by manual sweep'); assert.equal(early.BytesSaved, 0); assert.deepEqual(early.Errors, []); assert.equal(fs.existsSync(videoA), true);
      expect(await embyJson('POST', '/Sessions/Playing/Stopped', { ItemId: S.itemA, PositionTicks: 25000000 }), 204, 'Sessions Stopped');
      const a = await automation(); lease = a.Lifecycle.Leases.find((x) => x.ItemId === S.itemA); assert.equal(lease.State, 'grace'); assert.ok(lease.StoppedAt > 0);
      early = expect(await post('/lifecycle/sweep'), 200, 'sweep during grace').json; assert.equal(early.Reclaimed, 0); assert.equal(early.BytesSaved, 0); assert.equal(fs.existsSync(videoA), true); assert.equal(fs.existsSync(subtitleA), true);
      const reclaimed = await waitFor(async () => { const now = await automation(); const l = now.Lifecycle.Leases.find((x) => x.ItemId === S.itemA); return l && l.State === 'reclaimed' && !fs.existsSync(videoA) && !fs.existsSync(subtitleA) && now; }, 'automatic post-playback reclamation', 35000, 200);
      const l = reclaimed.Lifecycle.Leases.find((x) => x.ItemId === S.itemA); assert.equal(l.BytesSaved, videoSizeA + subtitleSizeA); assert.ok(l.ReclaimCount >= 1);
      const owned = reclaimed.Lifecycle.Resources.filter((x) => x.ItemId === S.itemA); assert.equal(owned.length, 2); assert.ok(owned.every((x) => x.State === 'reclaimed' && x.ReclaimedAt > 0));
      assert.equal((await inventory()).some((x) => x.Id === S.itemA), false, 'reclaimed item is removed from Emby inventory');
      assert.equal(reclaimed.Jobs.some((x) => x.SourceId === S.sourceA && x.Status === 'completed'), true, 'job history remains');
      const sub = reclaimed.Subtitles.find((x) => x.ItemId === S.itemA && x.Provider === 'opensubtitles'); assert.ok(sub); assert.equal(sub.Status, 'reclaimed'); assert.ok(String(sub.Error || '').includes('看完'));
      for (const original of S.originalMovies) assert.equal(fs.existsSync(original), true, 'preexisting local movie must survive: ' + original);
      assert.equal(walk(S.moviesDir, '.mp4').length, S.originalMovies.length, 'owned temporary video removed, originals remain'); assert.equal(walk(S.moviesDir, '.srt').length, S.originalSubtitles.length, 'owned temporary SRT removed, preexisting SRT kept'); for (const originalSub of S.originalSubtitles) assert.equal(fs.existsSync(originalSub), true, 'preexisting local subtitle must survive');
    });

    let videoB, subtitleB, videoSizeB, subtitleSizeB;
    await test('an unplayed download is reclaimed by idle timeout without Stopped, and a preexisting local movie is never owned or deleted', async () => {
      const shortIdle = await setSettings({ lifecycle_idle_secs: 2 }); assert.equal(shortIdle.json.Settings.LifecycleIdleSeconds, 2); assert.equal(shortIdle.json.Settings.LifecycleGraceSeconds, 6, 'unrelated policy preserved');
      const title = 'Lumen v04 Idle ' + RUN; S.sourceB = await createUrlSource(title, 'vendor-sample.mp4', S.movieLib);
      const report = await queueDownload(S.sourceB); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Queued, 1);
      const completed = await waitFor(async () => { const a = await automation(); const j = a.Jobs.find((x) => x.SourceId === S.sourceB); if (j && j.Status === 'failed') throw new Error('idle download job failed: ' + j.Error); return j && j.Status === 'completed' && j.TargetPath && fs.existsSync(j.TargetPath) && j; }, 'second URL download completion', 35000);
      videoB = completed.TargetPath; videoSizeB = fs.statSync(videoB).size; assert.equal(videoSizeB, bufB.length); assert.ok(fs.readFileSync(videoB).equals(bufB));
      const itemB = await waitFor(async () => byPath(await inventory(), videoB), 'second downloaded Emby Movie', 15000); S.itemB = itemB.Id;
      const subtitleJob = await waitFor(async () => { const a = await automation(); const j = a.Subtitles.find((x) => x.ItemId === S.itemB && x.Provider === 'opensubtitles'); if (j && j.Status === 'failed') throw new Error('second subtitle job failed: ' + j.Error); return j && j.Status === 'completed' && j.FilePath && fs.existsSync(j.FilePath) && j; }, 'second automatic subtitle', 35000);
      subtitleB = subtitleJob.FilePath; subtitleSizeB = fs.statSync(subtitleB).size; assert.equal(fs.readFileSync(subtitleB, 'utf8'), SRT);
      await waitFor(async () => { const a = await automation(); return a.Lifecycle.Resources.filter((x) => x.ItemId === S.itemB && x.State === 'active').length === 2 && a; }, 'second resource ledger', 5000, 50);
      const file = await fetch(BASE + '/emby/Items/' + S.itemB + '/file', { headers: { 'X-Emby-Token': TOKEN, Range: 'bytes=0-127' } });
      const chunk = Buffer.from(await file.arrayBuffer()); assert.equal(file.status, 206, 'Emby byte-range access to downloaded movie'); assert.equal(chunk.length, 128); assert.ok(chunk.equals(bufB.subarray(0, 128)));
      const intake = await automation(); const started = intake.Lifecycle.Leases.find((x) => x.ItemId === S.itemB); assert.equal(started && started.State, 'playing', 'serving a byte range opens an activity lease');
      const cleaned = await waitFor(async () => { const now = await automation(); const l = now.Lifecycle.Leases.find((x) => x.ItemId === S.itemB); return l && l.State === 'reclaimed' && !fs.existsSync(videoB) && !fs.existsSync(subtitleB) && now; }, 'idle timeout reclamation without Stopped', 20000, 200);
      const l = cleaned.Lifecycle.Leases.find((x) => x.ItemId === S.itemB); assert.equal(l.BytesSaved, videoSizeB + subtitleSizeB);
      const owned = cleaned.Lifecycle.Resources.filter((x) => x.ItemId === S.itemB); assert.equal(owned.length, 2); assert.ok(owned.every((x) => x.State === 'reclaimed'));
      assert.equal((await inventory()).some((x) => x.Id === S.itemB), false); assert.equal(cleaned.Subtitles.find((x) => x.ItemId === S.itemB).Status, 'reclaimed');

      const localPath = S.originalMovies[0]; const before = fs.readFileSync(localPath); const localSize = before.length;
      const existing = await fetch(BASE + '/emby/Items/' + S.localMovie + '/file', { headers: { 'X-Emby-Token': TOKEN, Range: 'bytes=0-127' } });
      const head = Buffer.from(await existing.arrayBuffer()); assert.equal(existing.status, 206); assert.ok(head.equals(before.subarray(0, 128)));
      const localLease = (await automation()).Lifecycle.Leases.find((x) => x.ItemId === S.localMovie); assert.equal(localLease && localLease.State, 'playing');
      expect(await embyJson('POST', '/Sessions/Playing/Stopped', { ItemId: S.localMovie, PositionTicks: 10000000 }), 204, 'Stopped on preexisting movie');
      const afterStop = await automation(); assert.equal(afterStop.Lifecycle.Leases.find((x) => x.ItemId === S.localMovie).State, 'grace');
      assert.equal(afterStop.Lifecycle.Resources.some((x) => x.ItemId === S.localMovie), false, 'preexisting file must never enter ownership ledger');
      const done = await waitFor(async () => { const now = await automation(); const leaseNow = now.Lifecycle.Leases.find((x) => x.ItemId === S.localMovie); return leaseNow && leaseNow.State === 'reclaimed' && now; }, 'grace expiration of local-only lease', 20000, 200);
      const localDone = done.Lifecycle.Leases.find((x) => x.ItemId === S.localMovie); assert.equal(localDone.BytesSaved, 0); assert.equal(fs.existsSync(localPath), true, 'original local media must remain');
      assert.equal(fs.statSync(localPath).size, localSize); assert.ok(fs.readFileSync(localPath).equals(before), 'original local bytes unchanged');
      assert.equal((await inventory()).some((x) => x.Id === S.localMovie), true, 'original item remains indexed after grace sweep'); assert.ok(MOCK_STATE.files.some((f) => f.label === 'vendor-sample.mp4'));
    });

    await test('withdrawing download reclamation permission pauses protected leases; restoring it requires fresh playback', async () => {
      const longerIdle = await setSettings({ lifecycle_idle_secs: 60 }); assert.equal(longerIdle.json.Settings.LifecycleIdleSeconds, 60);
      const title = 'Lumen v04 Protected ' + RUN; const source = await createUrlSource(title, 'protected-sample.mp4', S.movieLib);
      const report = await queueDownload(source); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Queued, 1);
      const completed = await waitFor(async () => { const a = await automation(); const j = a.Jobs.find((x) => x.SourceId === source); if (j && j.Status === 'failed') throw new Error('protected download failed: ' + j.Error); return j && j.Status === 'completed' && j.TargetPath && fs.existsSync(j.TargetPath) && j; }, 'protected downloadable completion', 35000);
      const videoC = completed.TargetPath; const videoSizeC = fs.statSync(videoC).size; assert.ok(fs.readFileSync(videoC).equals(bufB), 'third download is byte-exact');
      const itemC = await waitFor(async () => byPath(await inventory(), videoC), 'protected downloaded Emby Movie', 15000); S.itemC = itemC.Id;
      const subtitleJob = await waitFor(async () => { const a = await automation(); const j = a.Subtitles.find((x) => x.ItemId === S.itemC && x.Provider === 'opensubtitles'); if (j && j.Status === 'failed') throw new Error('protected subtitle failed: ' + j.Error); return j && j.Status === 'completed' && j.FilePath && fs.existsSync(j.FilePath) && j; }, 'protected automatic subtitle', 35000);
      const subtitleC = subtitleJob.FilePath; const subtitleSizeC = fs.statSync(subtitleC).size;
      await waitFor(async () => { const a = await automation(); return a.Lifecycle.Resources.filter((x) => x.ItemId === S.itemC && x.State === 'active').length === 2 && a; }, 'protected resource ledger', 5000, 50);
      const existing = await fetch(BASE + '/emby/Items/' + S.itemC + '/file', { headers: { 'X-Emby-Token': TOKEN, Range: 'bytes=0-127' } }); assert.equal(existing.status, 206); await existing.arrayBuffer();
      await waitFor(async () => (await automation()).Lifecycle.Leases.find((x) => x.ItemId === S.itemC && x.State === 'playing'), 'protected playback lease', 3000, 30);
      expect(await embyJson('POST', '/Sessions/Playing/Stopped', { ItemId: S.itemC, PositionTicks: 10000000 }), 204, 'Stopped protected movie');
      assert.equal((await automation()).Lifecycle.Leases.find((x) => x.ItemId === S.itemC).State, 'grace');
      const withdrawn = await setSettings({ lifecycle_reclaim_downloads: false }); assert.equal(withdrawn.json.Settings.LifecycleReclaimSubtitles, true, 'other permission remains');
      const paused = (await automation()).Lifecycle.Leases.find((x) => x.ItemId === S.itemC); assert.equal(paused.State, 'paused'); assert.equal(paused.StoppedAt, null); assert.equal(paused.ReclaimCount, 0);
      await new Promise((resolve) => setTimeout(resolve, 6500)); // longer than the six-second grace period
      const protectedSweep = expect(await post('/lifecycle/sweep'), 200, 'sweep without download permission').json; assert.equal(protectedSweep.Reclaimed, 0); assert.equal(protectedSweep.BytesSaved, 0); assert.deepEqual(protectedSweep.Errors, []);
      assert.equal(fs.existsSync(videoC) && fs.existsSync(subtitleC), true, 'paused lease must protect every owned artifact');
      let state = await automation(); assert.equal(state.Lifecycle.Leases.find((x) => x.ItemId === S.itemC).State, 'paused'); assert.ok(state.Lifecycle.Resources.filter((x) => x.ItemId === S.itemC).every((x) => x.State === 'active'));
      const restored = await setSettings({ lifecycle_reclaim_downloads: true }); assert.equal(restored.json.Settings.LifecycleReclaimDownloads, true);
      const stillProtected = expect(await post('/lifecycle/sweep'), 200, 'sweep after restoring policy but before fresh playback').json; assert.equal(stillProtected.Reclaimed, 0); assert.equal(fs.existsSync(videoC) && fs.existsSync(subtitleC), true, 'old lease must not rearm automatically');
      state = await automation(); assert.equal(state.Lifecycle.Leases.find((x) => x.ItemId === S.itemC).State, 'paused');
      const again = await fetch(BASE + '/emby/Items/' + S.itemC + '/file', { headers: { 'X-Emby-Token': TOKEN, Range: 'bytes=0-127' } }); assert.equal(again.status, 206); await again.arrayBuffer();
      await waitFor(async () => (await automation()).Lifecycle.Leases.find((x) => x.ItemId === S.itemC && x.State === 'playing'), 'rearmed playing lease', 3000, 30);
      expect(await embyJson('POST', '/Sessions/Playing/Stopped', { ItemId: S.itemC, PositionTicks: 10000000 }), 204, 'Stopped rearmed movie');
      const reclaimed = await waitFor(async () => { const now = await automation(); const l = now.Lifecycle.Leases.find((x) => x.ItemId === S.itemC); return l && l.State === 'reclaimed' && !fs.existsSync(videoC) && !fs.existsSync(subtitleC) && now; }, 'rearmed lease reclamation', 35000, 200);
      assert.equal(reclaimed.Lifecycle.Leases.find((x) => x.ItemId === S.itemC).BytesSaved, videoSizeC + subtitleSizeC);
      assert.ok(reclaimed.Lifecycle.Resources.filter((x) => x.ItemId === S.itemC).every((x) => x.State === 'reclaimed'));
      for (const original of S.originalMovies) assert.equal(fs.existsSync(original), true, 'permission withdrawal scenario never deletes originals');
    });
  } finally {
    try { await put('/settings', { subsonic_enabled: false, clear_subsonic: true, clear_opensubtitles: true, auto_subtitles: false, lifecycle_enabled: false, lifecycle_reclaim_downloads: false, lifecycle_reclaim_subtitles: false }); } catch (_) {}
    for (const id of S.sources) { try { await del('/sources/' + id); } catch (_) {} }
    for (const id of S.libIds) { try { await del('/libraries/' + id); } catch (_) {} }
    if (mockServer) await new Promise((resolve) => mockServer.close(resolve));
    try { fs.rmSync(S.root, { recursive: true, force: true }); } catch (_) {}
    const fail = results.filter((x) => !x.ok).length;
    console.log('\n' + results.length + ' tests: ' + (results.length - fail) + ' passed, ' + fail + ' failed');
    process.exit(fail ? 1 : 0);
  }
}
run().catch((e) => { console.error('Suite could not run:', e); process.exit(1); });
