#!/usr/bin/env node
// Lumen v0.3 E2E: link-first delivery, official TMDB catalog (mock), STRM, remote artwork and subtitles.
// Dependency-free Node 20+. All upstreams are local mocks; no real credentials or external network.
// Usage: LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_MEDIA=/path/to/generated/media node tests/v03.mjs
// Use a fresh data directory. Optional LUMEN_TEST_EMBEDDED_DIR=/path/to/embedded-media adds native subtitle probing.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const BASE = (process.env.LUMEN_TEST_BASE || 'http://127.0.0.1:18096').replace(/\/+$/, '');
const MEDIA = path.resolve(process.env.LUMEN_TEST_MEDIA || 'fixtures/generated/media');
const EMBEDDED_DIR = process.env.LUMEN_TEST_EMBEDDED_DIR ? path.resolve(process.env.LUMEN_TEST_EMBEDDED_DIR) : '';
const ADMIN = '/lumen/admin';
const RUN = 'v03-' + Date.now().toString(36);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const TMDB_KEY = 'TMDB-KEY-SECRET-987';
const TG_TOKEN = '123456:V03-TELEGRAM-SECRET';
const TOKEN115 = 'V03-CLOUD115-SECRET';
const OS_KEY = 'V03-OS-API-SECRET';
const OS_USER = 'lumen-v03';
const OS_PASS = 'V03-OS-PASS-SECRET';
const OS_JWT = 'V03-OS-JWT-SECRET';
const ASSRT_TOKEN = 'V03-ASSRT-SECRET';
const ZIP_TRAD = 'UEsDBBQAAAAIAOtbll2A58B1UAAAAG0AAAAIAAAAdHJhZC5zcnQz5DIwsAIjHVMDAwVdXTsFqICxjoGBAdeTfW0v2lc93dDyrLP7+ayW5zsbX66e8nTt9Kc7p3JxGcE0m4DUIms2B2t+vmbNk109Lxb2QDUAAFBLAQIUABQAAAAIAOtbll2A58B1UAAAAG0AAAAIAAAAAAAAAAAAAACAAQAAAAB0cmFkLnNydFBLBQYAAAAAAQABADYAAAB2AAAAAAA=';
const SRT_SIMP = '1\n00:00:00,500 --> 00:00:03,000\n开源字幕站提供的简体字幕\n\n2\n00:00:04,000 --> 00:00:07,000\n第二行字幕\n';
const video = fs.readFileSync(path.join(MEDIA, 'Movies', '2001 A Space Odyssey (1968)', '2001 A Space Odyssey (1968).mp4'));
const audio = fs.readFileSync(path.join(MEDIA, 'Music', 'Test Artist', 'Signals', '01 - First Light.mp3'));
const tinyJpeg = Buffer.from([255,216,255,224,0,16,74,70,73,70,0,1,1,0,0,1,0,1,0,0,255,217]);
let passed = 0; const failures = [];
async function test(name, fn) { try { await fn(); passed++; console.log('  ok  ' + name); } catch (e) { failures.push({ name, e }); console.log('FAIL  ' + name + '\n      ' + String(e && e.stack || e).split('\n').join('\n      ')); } }
async function req(method, target, body, headers, manual) {
  const h = Object.assign({}, headers || {}); let payload;
  if (body !== undefined) { h['Content-Type'] = 'application/json'; payload = JSON.stringify(body); }
  const res = await fetch(target.startsWith('http') ? target : BASE + target, { method, headers: h, body: payload, redirect: manual ? 'manual' : 'follow' });
  const buf = Buffer.from(await res.arrayBuffer()); const text = buf.toString('utf8'); let json = null;
  if (text && !/^image|^video|^audio|application\/octet/.test(res.headers.get('content-type') || '')) { try { json = JSON.parse(text); } catch (_) {} }
  return { status: res.status, headers: res.headers, buf, text, json };
}
const get = (p, h, m) => req('GET', p, undefined, h, m);
const post = (p, b) => req('POST', p, b === undefined ? {} : b);
const patch = (p, b) => req('PATCH', p, b);
const put = (p, b) => req('PUT', p, b);
const del = (p) => req('DELETE', p);
function expect(r, status, label) { assert.equal(r.status, status, (label || 'request') + ': expected ' + status + ', got ' + r.status + ' ' + r.text.slice(0, 300)); }
async function waitFor(fn, label, timeoutMs) { const start = Date.now(); let last; while (Date.now() - start < (timeoutMs || 30000)) { try { const v = await fn(); if (v) return v; last = v; } catch (e) { last = String(e); } await sleep(180); } throw new Error('Timed out: ' + label + '; last=' + JSON.stringify(last)); }

const mock = { tmdbQueries: [], osQueries: [], osSearchHeaders: [], osCdnHeaders: [], assrtQueries: [], assrtAuths: [], downurlCalls: 0, tgFiles: 0, fileQueries: [], fileRanges: [] };
let MOCK = ''; let mockServer;
function sendBuf(res, status, type, buf, extra) { res.writeHead(status, Object.assign({ 'Content-Type': type, 'Content-Length': String(buf.length), 'Cache-Control': 'no-store' }, extra || {})); res.end(buf); }
function sendText(res, status, type, text) { sendBuf(res, status, type, Buffer.from(text, 'utf8')); }
function sendJson(res, status, obj) { sendBuf(res, status, 'application/json; charset=utf-8', Buffer.from(JSON.stringify(obj), 'utf8')); }
function readBody(req) { return new Promise((resolve, reject) => { const chunks = []; req.on('data', (c) => chunks.push(c)); req.on('end', () => resolve(Buffer.concat(chunks))); req.on('error', reject); }); }
function mediaResponse(req, res, buf, type) {
  const range = req.headers.range; const len = buf.length; const baseHeaders = { 'Content-Type': type, 'Accept-Ranges': 'bytes', 'ETag': '"v03-mock-etag"' };
  if (range) {
    const m = /^bytes=(\d+)-(\d*)$/.exec(range); const start = m ? Number(m[1]) : len; if (!m || start >= len) { res.writeHead(416, Object.assign({}, baseHeaders, { 'Content-Range': 'bytes */' + len })); return res.end(); }
    const end = Math.min(m[2] === '' ? len - 1 : Number(m[2]), len - 1); const part = buf.subarray(start, end + 1); mock.fileRanges.push(range);
    res.writeHead(206, Object.assign({}, baseHeaders, { 'Content-Range': 'bytes ' + start + '-' + end + '/' + len, 'Content-Length': String(part.length) })); return res.end(req.method === 'HEAD' ? undefined : part);
  }
  res.writeHead(200, Object.assign({}, baseHeaders, { 'Content-Length': String(len) })); res.end(req.method === 'HEAD' ? undefined : buf);
}
async function handleMock(req, res) {
  const method = req.method; const u = new URL(req.url, 'http://127.0.0.1'); const pathname = decodeURIComponent(u.pathname); const auth = req.headers.authorization;
  const tm = pathname.match(/^\/tmdb\/(movie|tv)\/([a-z_]+)$/);
  if (method === 'GET' && tm) {
    mock.tmdbQueries.push({ path: pathname, key: u.searchParams.get('api_key'), language: u.searchParams.get('language'), region: u.searchParams.get('region'), page: u.searchParams.get('page') });
    if (u.searchParams.get('api_key') !== TMDB_KEY) return sendJson(res, 401, { status_message: 'Invalid API key: ' + u.searchParams.get('api_key'), success: false });
    let results;
    if (tm[1] === 'movie' && tm[2] === 'popular') {
      results = u.searchParams.get('page') === '2'
        ? [{ id: 998, title: '榜单第三部', original_title: 'Chart Three', overview: '第二页的简介', release_date: '2024-03-01', vote_average: 7.1, popularity: 50.2, poster_path: '/third.jpg', backdrop_path: null }]
        : [{ id: 157336, title: '星际穿越', original_title: 'Interstellar', overview: '来自 TMDB 的官方目录简介', release_date: '2014-11-07', vote_average: 8.4, popularity: 99.2, poster_path: '/interstellar-poster.jpg', backdrop_path: '/interstellar-bg.jpg' }, { id: 999, title: '榜单第二部', original_title: 'Chart Two', overview: '同页第二项', release_date: '2023-01-01', vote_average: 6.8, popularity: 70.1, poster_path: null, backdrop_path: null }];
    } else if (tm[1] === 'tv' && tm[2] === 'on_the_air') {
      results = [{ id: 1399, name: '凛冬将至', original_name: 'Winter Is Here', overview: '来自 TMDB 的剧集榜单记录', first_air_date: '2011-04-17', vote_average: 8.5, popularity: 80.5, poster_path: '/winter.jpg', backdrop_path: null }];
    } else { return sendJson(res, 404, { status_message: 'Unsupported mock chart' }); }
    return sendJson(res, 200, { page: Number(u.searchParams.get('page') || 1), results, total_pages: 3, total_results: 7 });
  }
  if (method === 'GET' && pathname.startsWith('/tmdb-img/')) return sendBuf(res, 200, 'image/jpeg', tinyJpeg);
  if (method === 'GET' && pathname === '/rss-links.xml') {
    const xml = '<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>Lumen Link Feed</title><link>' + MOCK + '/</link><description>fixture</description>' +
      '<item><title>星际穿越</title><guid isPermaLink="false">v03-interstellar</guid><enclosure url="' + MOCK + '/files/Interstellar.2014.mp4?token=FEED-QUERY-SECRET" type="video/mp4" length="' + video.length + '"/></item>' +
      '<item><title>远方的歌</title><guid isPermaLink="false">v03-remote-song</guid><enclosure url="' + MOCK + '/files/Remote.Song.mp3?token=AUDIO-QUERY-SECRET" type="audio/mpeg" length="' + audio.length + '"/></item>' +
      '<item><title>磁力忽略</title><guid>v03-magnet</guid><link>magnet:?xt=urn:btih:0123456789abcdef</link></item></channel></rss>';
    return sendText(res, 200, 'application/rss+xml; charset=utf-8', xml);
  }
  if ((method === 'GET' || method === 'HEAD') && pathname.startsWith('/files/')) {
    const name = pathname.slice('/files/'.length); mock.fileQueries.push({ name, query: u.search, range: req.headers.range, method });
    if (name === 'Remote.Song.mp3') return mediaResponse(req, res, audio, 'audio/mpeg');
    if (name === 'cloud115-link.mp4' && u.searchParams.get('sign') !== 'FRESH-SECRET') return sendText(res, 403, 'text/plain', 'expired signature');
    if (['Interstellar.2014.mp4', 'strm-link-secret.mp4', 'Assrt.Remote.Movie.mp4', 'AutoSub.Link.mp4', 'Telegram.Link.mp4', 'cloud115-link.mp4'].includes(name)) return mediaResponse(req, res, video, 'video/mp4');
    return sendText(res, 404, 'text/plain', 'no such mock file');
  }
  const tg = pathname.match(/^\/telegram\/bot([^/]+)\/(getUpdates|getFile)$/);
  if (tg && tg[1] === TG_TOKEN) {
    if (tg[2] === 'getUpdates' && method === 'POST') { const body = JSON.parse((await readBody(req)).toString('utf8') || '{}'); if (body.offset <= 501) return sendJson(res, 200, { ok: true, result: [{ update_id: 501, channel_post: { message_id: 21, chat: { id: -100777, type: 'channel' }, caption: '来自频道的链接视频\n第二行说明', video: { file_id: 'v03-good', file_name: 'Telegram.Link.mp4', mime_type: 'video/mp4', file_size: video.length } } }] }); return sendJson(res, 200, { ok: true, result: [] }); }
    if (tg[2] === 'getFile') { const fid = u.searchParams.get('file_id'); if (fid === 'v03-good') return sendJson(res, 200, { ok: true, result: { file_id: fid, file_size: video.length, file_path: 'videos/Telegram.Link.mp4' } }); return sendJson(res, 200, { ok: false, error_code: 400, description: 'bad file ' + TG_TOKEN }); }
  }
  const tf = pathname.match(/^\/telegram\/file\/bot([^/]+)\/(.+)$/);
  if (tf && tf[1] === TG_TOKEN && (method === 'GET' || method === 'HEAD')) { mock.tgFiles++; if (tf[2] === 'videos/Telegram.Link.mp4') return mediaResponse(req, res, video, 'video/mp4'); return sendText(res, 404, 'text/plain', 'no such telegram file'); }
  if (pathname === '/cloud115/open/ufile/files' && method === 'GET') { if (auth !== 'Bearer ' + TOKEN115) return sendJson(res, 200, { state: false, code: 401, message: 'bad access token ' + TOKEN115 }); return sendJson(res, 200, { state: true, code: 0, data: [{ file_id: 'v03-f1', file_name: 'cloud115-link.mp4', pick_code: 'v03-pick', file_size: video.length }] }); }
  if (pathname === '/cloud115/open/ufile/downurl' && method === 'POST') {
    if (auth !== 'Bearer ' + TOKEN115) return sendJson(res, 200, { state: false, code: 401, message: 'bad token' });
    const pick = new URLSearchParams((await readBody(req)).toString('utf8')).get('pick_code'); if (pick !== 'v03-pick') return sendJson(res, 200, { state: false, code: 404, message: 'missing pick' });
    mock.downurlCalls++; const sign = mock.downurlCalls > 1 ? 'FRESH-SECRET' : 'EXPIRED-SECRET'; return sendJson(res, 200, { state: true, data: { 'v03-f1': { url: { url: MOCK + '/files/cloud115-link.mp4?sign=' + sign + '&token=V03-SIGNED-URL-SECRET' } } } });
  }
  if (pathname === '/assrt/v1/sub/search' && method === 'GET') {
    mock.assrtAuths.push(auth); if (auth !== 'Bearer ' + ASSRT_TOKEN) return sendJson(res, 200, { status: 1001, errmsg: 'unauthorized' });
    const q = u.searchParams.get('q') || ''; mock.assrtQueries.push(q);
    if (q.toLowerCase().includes('assrt')) return sendJson(res, 200, { status: 0, sub: { subs: [{ id: 7301, native_name: 'Assrt 远程中文字幕', videoname: 'Assrt Remote Movie', lang: { desc: '中文字幕', langlist: { langcht: true } } }] } });
    return sendJson(res, 200, { status: 0, sub: { subs: [] } });
  }
  if (pathname === '/assrt/v1/sub/detail' && method === 'GET') { mock.assrtAuths.push(auth); if (auth !== 'Bearer ' + ASSRT_TOKEN) return sendJson(res, 200, { status: 1001 }); return sendJson(res, 200, { status: 0, sub: { subs: [{ id: 7301, filelist: [{ url: MOCK + '/assrt/files/trad.zip', f: 'remote-traditional.zip' }], lang: { desc: '中文字幕', langlist: { langcht: true } } }] } }); }
  if (pathname === '/assrt/files/trad.zip' && method === 'GET') { if (auth !== 'Bearer ' + ASSRT_TOKEN) return sendText(res, 401, 'text/plain', 'token required'); return sendBuf(res, 200, 'application/zip', Buffer.from(ZIP_TRAD, 'base64')); }
  if (pathname === '/opensubtitles/login' && method === 'POST') { const b = JSON.parse((await readBody(req)).toString('utf8')); if (req.headers['api-key'] !== OS_KEY || b.username !== OS_USER || b.password !== OS_PASS) return sendJson(res, 401, { message: 'bad credentials' }); return sendJson(res, 200, { token: OS_JWT, base_url: MOCK + '/opensubtitles', user: { allowed_downloads: 100 } }); }
  if (pathname === '/opensubtitles/subtitles' && method === 'GET') { mock.osSearchHeaders.push({ apiKey: req.headers['api-key'], authorization: auth }); mock.osQueries.push(Object.fromEntries(u.searchParams.entries())); if (req.headers['api-key'] !== OS_KEY || auth !== 'Bearer ' + OS_JWT) return sendJson(res, 401, { message: 'unauthorized' }); return sendJson(res, 200, { data: [{ attributes: { language: 'zh-cn', files: [{ file_id: 4242, file_name: 'mock-zh.srt' }] } }] }); }
  if (pathname === '/opensubtitles/download' && method === 'POST') { const b = JSON.parse((await readBody(req)).toString('utf8')); if (req.headers['api-key'] !== OS_KEY || auth !== 'Bearer ' + OS_JWT || b.file_id !== 4242) return sendJson(res, 401, { message: 'unauthorized download' }); return sendJson(res, 200, { link: MOCK + '/os-cdn/v03.srt', file_name: 'mock-zh.srt', remaining: 99 }); }
  if (pathname === '/os-cdn/v03.srt' && method === 'GET') { mock.osCdnHeaders.push({ apiKey: req.headers['api-key'], authorization: auth }); return sendText(res, 200, 'text/plain; charset=utf-8', SRT_SIMP); }
  return sendJson(res, 404, { error: 'unhandled mock route ' + method + ' ' + pathname });
}

const state = { uid: '', dir: '', libIds: [], sourceIds: [], libs: {}, items: {}, jobs: {}, secrets: [TMDB_KEY, TG_TOKEN, TOKEN115, OS_KEY, OS_PASS, OS_JWT, ASSRT_TOKEN, 'FEED-QUERY-SECRET', 'AUDIO-QUERY-SECRET', 'STRM-QUERY-SECRET', 'V03-SIGNED-URL-SECRET', 'EXPIRED-SECRET', 'FRESH-SECRET'] };
async function snapshot() { const r = await get(ADMIN + '/automation'); expect(r, 200, 'automation snapshot'); return r.json; }
async function createSource(name, kind, config, target, enabled) { const r = await post(ADMIN + '/sources', { name: name + ' ' + RUN, kind, config, target_library_id: target, enabled: enabled === true }); expect(r, 200, 'create source ' + name); state.sourceIds.push(r.json.Source.Id); return r.json.Source; }
async function pollSource(id) { const r = await post(ADMIN + '/sources/' + id + '/poll'); expect(r, 200, 'poll'); return r.json; }
async function createLibrary(label, type, paths) { const r = await post(ADMIN + '/libraries', { name: label + ' ' + RUN, collection_type: type, paths }); expect(r, 200, 'create library ' + label); state.libIds.push(r.json.Id); return r.json; }
async function listItems(libId) { const r = await get('/emby/Users/' + state.uid + '/Items?Recursive=true&ParentId=' + libId + '&Limit=500&Fields=MediaSources,MediaStreams,Overview,ProviderIds'); expect(r, 200, 'list items'); return r.json.Items || []; }
async function detail(id) { const r = await get('/emby/Users/' + state.uid + '/Items/' + id + '?Fields=MediaSources,MediaStreams,Overview,ProviderIds'); expect(r, 200, 'item detail'); return r.json; }
function assertNoLeaks(value, label) { const raw = JSON.stringify(value); for (const s of state.secrets) assert.equal(raw.includes(s), false, (label || 'response') + ' leaked ' + s); }
function subStream(item) { return item.MediaSources[0].MediaStreams.filter((s) => s.Type === 'Subtitle'); }

async function run() {
  console.log('Lumen v0.3 link-first E2E against ' + BASE + ' (run ' + RUN + ')');
  mockServer = http.createServer((req, res) => { handleMock(req, res).catch((e) => { try { sendJson(res, 500, { error: String(e && e.stack || e) }); } catch (_) {} }); });
  await new Promise((resolve) => mockServer.listen(0, '127.0.0.1', resolve)); MOCK = 'http://127.0.0.1:' + mockServer.address().port;
  const ov = await get(ADMIN + '/overview'); expect(ov, 200, 'overview'); state.uid = ov.json.LocalUser.Id; state.dir = ov.json.DataDir;
  assert.equal(fs.existsSync(path.resolve(state.dir)), true, 'server data directory');

  await test('official TMDB catalog polls as a library-independent cache, paginates and never exposes its API key', async () => {
    assert.equal(ov.json.Architecture, 'x86_64'); assert.ok(ov.json.Links && typeof ov.json.Links.Items === 'number');
    let r = await post(ADMIN + '/sources', { name: '非法 TMDB ' + RUN, kind: 'tmdb', config: { media_type: 'tv', chart: 'now_playing', pages: 1 } }); expect(r, 400, 'invalid chart for tv');
    r = await post(ADMIN + '/sources', { name: '非法页数 ' + RUN, kind: 'tmdb', config: { media_type: 'movie', chart: 'popular', pages: 4 } }); expect(r, 400, 'pages out of range');
    const movie = await createSource('TMDB 热门电影', 'tmdb', { media_type: 'movie', chart: 'popular', pages: 2 }, undefined, false);
    assert.equal(movie.TargetLibraryId, null); assert.equal(Object.keys(movie.Config).length, 3);
    let report = await pollSource(movie.Id); assert.equal(report.Ok, false); assert.ok(report.Error.includes('TMDB API Key'), report.Error);
    r = await put(ADMIN + '/settings', { tmdb_api_key: TMDB_KEY, tmdb_language: 'zh-CN', tmdb_region: 'CN', tmdb_api_base: MOCK + '/tmdb', tmdb_image_base: MOCK + '/tmdb-img' }); expect(r, 200, 'configure TMDB');
    assert.equal(r.json.Settings.TmdbApiKeyConfigured, true); assert.equal(r.json.Settings.TmdbLanguage, 'zh-CN'); assertNoLeaks(r.json, 'settings'); assert.equal(r.text.includes('tmdb_api_key'), false);
    r = await put(ADMIN + '/settings', { tmdb_language: 'bad language!' }); expect(r, 400, 'invalid locale rejected'); assert.equal((await snapshot()).Settings.TmdbLanguage, 'zh-CN', 'bad locale must not partially persist');
    report = await pollSource(movie.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Discovered, 3); assert.equal(report.Catalog, 3); assert.equal(report.Linked, 0); assert.equal(report.Queued, 0); assertNoLeaks(report, 'TMDB report');
    assert.equal(mock.tmdbQueries.length, 2); assert.deepEqual(mock.tmdbQueries.map((q) => q.page), ['1', '2']); assert.ok(mock.tmdbQueries.every((q) => q.key === TMDB_KEY && q.language === 'zh-CN' && q.region === 'CN'));
    const tv = await createSource('TMDB 今日剧集', 'tmdb', { media_type: 'tv', chart: 'on_the_air', pages: 1 }, undefined, false); report = await pollSource(tv.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Catalog, 1);
    assert.ok(mock.tmdbQueries.some((q) => q.path === '/tmdb/tv/on_the_air' && q.region === null), 'tv chart must not send movie region');
    let s = await snapshot(); assert.equal(s.Catalog.length, 4); const e = s.Catalog.find((x) => x.TmdbId === 157336); assert.ok(e); assert.equal(e.Title, '星际穿越'); assert.equal(e.Year, 2014); assert.equal(e.PosterUrl, MOCK + '/tmdb-img/w500/interstellar-poster.jpg'); assert.equal(e.BackdropUrl, MOCK + '/tmdb-img/w780/interstellar-bg.jpg');
    assertNoLeaks(s, 'snapshot after TMDB'); state.jobs.tmdb = movie.Id;
  });

  await test('RSS registers zero-copy Movie and Audio links, enriches from cached TMDB, deduplicates tombstones and hides signed URLs', async () => {
    const mixed = await createLibrary('链接媒体库', 'mixed', []); state.libs.mixed = mixed.Id; assert.equal(mixed.CollectionType, 'mixed'); assert.deepEqual(mixed.Paths, []);
    let r = await post(ADMIN + '/libraries', { name: 'Bad Mixed ' + RUN, collection_type: 'mixed', paths: [os.tmpdir()] }); expect(r, 400, 'mixed library must not bind local folders');
    const rss = await createSource('RSS 链接订阅', 'rss', { url: MOCK + '/rss-links.xml', title: '链接订阅' }, mixed.Id, false); state.jobs.rss = rss.Id;
    assert.equal(rss.Config.delivery, undefined, 'default delivery is link'); assert.equal(rss.TargetLibraryId, mixed.Id);
    let report = await pollSource(rss.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Discovered, 2); assert.equal(report.Linked, 2); assert.equal(report.Queued, 0); assert.equal(report.Skipped, 0); assertNoLeaks(report, 'RSS report'); assertNoLeaks(await snapshot(), 'snapshot after RSS');
    const items = await listItems(mixed.Id); assert.equal(items.length, 2, JSON.stringify(items.map((x) => [x.Type, x.Name])));
    const movie = items.find((x) => x.Type === 'Movie'); const song = items.find((x) => x.Type === 'Audio'); assert.ok(movie && song); state.items.rssMovie = movie.Id;
    assert.equal(movie.Name, '星际穿越'); assert.ok(movie.Overview.includes('来自 TMDB')); assert.equal(movie.OriginalTitle, 'Interstellar'); assert.equal(movie.ProductionYear, 2014); assert.equal(movie.CommunityRating, 8.4); assert.equal(movie.ProviderIds.tmdb, '157336'); assert.ok(movie.ImageTags && movie.ImageTags.Primary && movie.ImageTags.Backdrop); assertNoLeaks(movie, 'enriched movie');
    const src = movie.MediaSources[0]; assert.equal(src.SupportsDirectStream, true); assert.equal(src.SupportsDirectPlay, true); assert.equal(src.SupportsTranscoding, false); assert.ok(src.TranscodingUrl === undefined || src.TranscodingUrl === null); assert.ok(src.DirectStreamUrl.includes('/stream')); assertNoLeaks(src, 'link MediaSource');
    assert.equal(song.Name, '远方的歌'); assert.equal(song.MediaSources[0].SupportsDirectStream, true); assert.ok(song.MediaSources[0].DirectStreamUrl.includes('/Audio/'));
    let s = await snapshot(); assert.equal(s.Links.length, 2); assert.equal(s.LinkCounts.ByProvider.http, 2); assert.equal(s.Jobs.some((j) => j.SourceId === rss.Id), false, 'link mode must never create downloads'); assert.equal(s.Sources.find((x) => x.Id === rss.Id).LastError, null);
    for (const l of s.Links) assert.equal('Url' in l || 'Target' in l || 'Headers' in l, false, 'overview exposes opaque references only'); assertNoLeaks(s, 'links snapshot');
    report = await pollSource(rss.Id); assert.equal(report.Ok, true); assert.equal(report.Linked, 0); assert.equal(report.Skipped, 2, 'tombstones prevent duplicates even when no job exists');
    expect(await del(ADMIN + '/links/' + song.Id), 204, 'remove link only'); assert.equal((await listItems(mixed.Id)).length, 1); assert.equal((await snapshot()).LinkCounts.Items, 1);
    report = await pollSource(rss.Id); assert.equal(report.Linked, 0); assert.equal(report.Skipped, 2, 'removed link stays tombstoned'); assert.equal((await listItems(mixed.Id)).length, 1);
    expect(await del(ADMIN + '/links/' + song.Id), 404, 'deleted link'); expect(await del(ADMIN + '/links/unknown-' + RUN), 404, 'unknown link cleanup');
  });

  await test('linked HTTP playback proxies ranges in memory, renews no local media and redirects artwork without caching', async () => {
    const movie = await detail(state.items.rssMovie); const src = movie.MediaSources[0]; mock.fileQueries.length = 0;
    let r = await get(src.DirectStreamUrl, { Range: 'bytes=0-187' }); expect(r, 206, 'proxy range'); assert.equal(r.buf.length, 188); assert.equal(r.headers.get('content-range'), 'bytes 0-187/' + video.length); assert.ok(r.headers.get('accept-ranges')); assert.match(r.headers.get('content-type'), /^video\/mp4/); assert.ok((r.headers.get('cache-control') || '').includes('no-store')); assert.equal(r.headers.get('x-content-type-options'), 'nosniff'); assert.deepEqual(r.buf, video.subarray(0, 188));
    assert.ok(mock.fileQueries.some((q) => q.name === 'Interstellar.2014.mp4' && q.query === '?token=FEED-QUERY-SECRET' && q.range === 'bytes=0-187'), 'upstream opaque URL and range must be preserved: ' + JSON.stringify(mock.fileQueries));
    r = await get(src.DirectStreamUrl); expect(r, 200, 'full proxy stream'); assert.equal(r.buf.length, video.length); assert.deepEqual(r.buf, video); assertNoLeaks(r.headers, 'proxy headers');
    r = await get(src.DirectStreamUrl, { Range: 'bytes=' + (video.length - 16) + '-' }); expect(r, 206); assert.deepEqual(r.buf, video.subarray(video.length - 16));
    r = await get(src.DirectStreamUrl, { Range: 'bytes=' + video.length + '-' }); expect(r, 416, 'unsatisfiable propagated');
    const before = mock.fileQueries.length; r = await req('HEAD', src.DirectStreamUrl); expect(r, 200, 'proxy HEAD'); assert.equal(r.buf.length, 0); assert.equal(r.headers.get('content-length'), String(video.length)); assert.ok(mock.fileQueries.length > before);
    const mediaDir = path.join(state.dir, 'movies'); assert.equal(fs.existsSync(mediaDir) && fs.readdirSync(mediaDir).some((n) => n.includes('Interstellar.2014')), false, 'no local media download expected');
    r = await get('/emby/Items/' + movie.Id + '/Images/Primary?tag=' + movie.ImageTags.Primary + '&maxWidth=480', undefined, true); expect(r, 307, 'remote poster redirect'); assert.equal(r.headers.get('location'), MOCK + '/tmdb-img/w500/interstellar-poster.jpg'); assert.ok((r.headers.get('cache-control') || '').includes('max-age=86400')); assert.equal(r.buf.length, 0);
    r = await get('/emby/Items/' + movie.Id + '/Images/Backdrop?tag=' + movie.ImageTags.Backdrop, undefined, true); expect(r, 307); assert.equal(r.headers.get('location'), MOCK + '/tmdb-img/w780/interstellar-bg.jpg');
    r = await get('/emby/Items/' + movie.Id + '/Images/Primary?tag=' + movie.ImageTags.Primary, undefined, true); expect(r, 307); assert.equal(r.headers.get('location'), MOCK + '/tmdb-img/w500/interstellar-poster.jpg');
  });

  await test('STRM placeholders are tiny local files; TMDB metadata and poster are reused, direct bytes and range come from upstream', async () => {
    const dir = path.join(state.tmp, 'strm'); fs.mkdirSync(dir, { recursive: true });
    const placeholder = path.join(dir, '星际穿越.2014.strm'); fs.writeFileSync(placeholder, '\ufeff# 仅保存链接，不保存媒体\n\n' + MOCK + '/files/strm-link-secret.mp4?token=STRM-QUERY-SECRET\n', 'utf8'); assert.ok(fs.statSync(placeholder).size < 300);
    const lib = await createLibrary('STRM 媒体库', 'movies', [dir]); state.libs.strm = lib.Id;
    let r = await post(ADMIN + '/libraries/' + lib.Id + '/scan'); expect(r, 200, 'scan STRM'); assert.equal(r.json.item_count, 1, JSON.stringify(r.json)); assert.equal(r.json.media_files, 1); assert.deepEqual(r.json.warnings, []);
    const items = await listItems(lib.Id); assert.equal(items.length, 1); const item = items[0]; state.items.strmMovie = item.Id; assert.equal(item.Name, '星际穿越'); assert.equal(item.ProviderIds.tmdb, '157336'); assert.ok(item.Overview.includes('来自 TMDB')); assert.equal(item.OriginalTitle, 'Interstellar'); assert.ok(item.ImageTags && item.ImageTags.Primary); assertNoLeaks(item, 'STRM item');
    const src = item.MediaSources[0]; assert.equal(src.Container, 'mp4'); assert.equal(src.SupportsDirectStream, true); assert.equal(src.SupportsTranscoding, false); assert.ok(src.DirectStreamUrl.includes('/stream.mp4')); assert.equal(src.MediaStreams.some((s) => s.Type === 'Audio' && s.Codec === 'aac'), false, 'remote streams must not fake probed codecs');
    r = await get(src.DirectStreamUrl, { Range: 'bytes=16-207' }); expect(r, 206, 'STRM proxy range'); assert.deepEqual(r.buf, video.subarray(16, 208)); assert.equal(r.headers.get('content-range'), 'bytes 16-207/' + video.length);
    assert.ok(mock.fileQueries.some((q) => q.name === 'strm-link-secret.mp4' && q.query === '?token=STRM-QUERY-SECRET'), 'opaque STRM target query preserved');
    r = await get('/emby/Items/' + item.Id + '/Images/Primary?tag=' + item.ImageTags.Primary, undefined, true); expect(r, 307); assert.equal(r.headers.get('location'), MOCK + '/tmdb-img/w500/interstellar-poster.jpg');
    const raw = fs.readFileSync(placeholder, 'utf8'); assert.ok(raw.includes('token=STRM-QUERY-SECRET'), 'placeholder itself is the user input'); const persistedFiles = fs.readdirSync(dir); assert.deepEqual(persistedFiles, ['星际穿越.2014.strm']); assertNoLeaks(await snapshot(), 'after STRM scan');
  });

  await test('Telegram and 115 keep only opaque references, resolve lazily at playback and redact credentials', async () => {
    let tg = await createSource('TG 链接频道', 'telegram', { bot_token: TG_TOKEN, chat_id: '-100777', api_base: MOCK + '/telegram' }, state.libs.mixed, false); state.jobs.tg = tg.Id; assert.equal(JSON.stringify(tg).includes(TG_TOKEN), false); assert.equal('bot_token' in tg.Config, false); assertNoLeaks(tg, 'TG source'); assert.equal(mock.tgFiles, 0, 'polling must not fetch file bytes');
    let report = await pollSource(tg.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Discovered, 1); assert.equal(report.Linked, 1); assert.equal(report.Queued, 0); assertNoLeaks(report, 'TG report'); assert.equal(mock.tgFiles, 0);
    let s = await snapshot(); const tl = s.Links.find((l) => l.Provider === 'telegram'); assert.ok(tl); assert.equal(tl.Title, '来自频道的链接视频'); state.items.tg = tl.ItemId; assert.equal(s.Jobs.some((j) => j.SourceId === tg.Id), false); assertNoLeaks(s, 'TG snapshot'); assert.equal(s.LinkCounts.ByProvider.telegram, 1);
    let item = await detail(tl.ItemId); let src = item.MediaSources[0]; let r = await get(src.DirectStreamUrl, { Range: 'bytes=0-127' }); expect(r, 206, 'Telegram lazy stream'); assert.deepEqual(r.buf, video.subarray(0, 128)); assert.equal(mock.tgFiles, 1); assertNoLeaks(r.headers, 'TG proxy headers');
    const c = await createSource('115 链接来源', 'cloud115', { access_token: TOKEN115, folder_id: '0', api_base: MOCK + '/cloud115' }, state.libs.mixed, false); state.jobs.cloud = c.Id; assert.equal(JSON.stringify(c).includes(TOKEN115), false); assert.equal('access_token' in c.Config, false); assertNoLeaks(c, '115 source'); assert.equal(mock.downurlCalls, 0);
    report = await pollSource(c.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Linked, 1); assertNoLeaks(report, '115 report'); assert.equal(mock.downurlCalls, 1, 'poll resolves opaque pick code once');
    s = await snapshot(); const cl = s.Links.find((l) => l.Provider === 'cloud115'); assert.ok(cl); assert.equal(cl.Ready, true); assert.equal(cl.SizeBytes, video.length); state.items.cloud = cl.ItemId; assertNoLeaks(s, '115 snapshot'); assert.equal(s.Jobs.some((j) => j.SourceId === c.Id), false);
    item = await detail(cl.ItemId); src = item.MediaSources[0]; r = await get(src.DirectStreamUrl, { Range: 'bytes=0-255' }); expect(r, 206, '115 freshly resolved stream'); assert.deepEqual(r.buf, video.subarray(0, 256)); assert.ok(mock.downurlCalls >= 2, 'playback must request a fresh signed URL: ' + mock.downurlCalls); assert.ok(mock.fileQueries.some((q) => q.name === 'cloud115-link.mp4' && q.query.includes('FRESH-SECRET')), 'fresh signature must be used'); assertNoLeaks(r.headers, '115 proxy headers');
  });

  await test('direct URL links ingest immediately and remote subtitle failures are isolated as not_found', async () => {
    const src = await createSource('直链远程字幕', 'url', { url: MOCK + '/files/Assrt.Remote.Movie.mp4', title: 'Assrt Remote Movie' }, state.libs.mixed, false); state.jobs.direct = src.Id;
    let report = await pollSource(src.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Linked, 1); assert.equal(report.Queued, 0);
    const items = await listItems(state.libs.mixed); const item = items.find((x) => x.Name === 'Assrt Remote Movie'); assert.ok(item, JSON.stringify(items.map((x) => x.Name))); state.items.direct = item.Id;
    let r = await put(ADMIN + '/settings', { assrt_api_base: MOCK + '/assrt', assrt_token: ASSRT_TOKEN }); expect(r, 200); assert.equal(r.json.Settings.AssrtTokenConfigured, true); assertNoLeaks(r.json, 'subtitle settings');
    r = await post(ADMIN + '/subtitles/scan', { provider: 'assrt' }); expect(r, 200, 'queue assrt'); assert.equal(r.json.Provider, 'assrt'); assert.equal(r.json.Queued, 5, 'four other link/STRM movies plus direct target');
    const settled = await waitFor(async () => { const s = await snapshot(); const js = s.Subtitles.filter((j) => j.Provider === 'assrt'); return js.length === 5 && js.every((j) => j.Status !== 'queued' && j.Status !== 'working') ? s : false; }, 'assrt remote jobs settle', 45000);
    const done = settled.Subtitles.filter((j) => j.Provider === 'assrt' && j.Status === 'completed'); assert.equal(done.length, 1, JSON.stringify(settled.Subtitles)); const job = done[0]; assert.equal(job.ItemId, state.items.direct); assert.equal(job.Language, 'zh-Hant'); assert.equal(path.basename(job.FilePath), job.ItemId + '.zh-Hant.srt'); assert.ok(path.resolve(job.FilePath).startsWith(path.resolve(state.dir) + path.sep), 'remote subtitle belongs in data dir: ' + job.FilePath); assert.ok(fs.readFileSync(job.FilePath, 'utf8').includes('來自射手的繁體字幕')); assert.equal(fs.existsSync(path.join(state.libs.mixed, 'x')), false);
    assert.ok(mock.assrtAuths.every((h) => h === 'Bearer ' + ASSRT_TOKEN)); assertNoLeaks(settled, 'assrt snapshot');
    const directItem = await detail(state.items.direct); const tracks = subStream(directItem); assert.equal(tracks.length, 1); const t = tracks[0]; assert.equal(t.Language, 'zh-Hant'); assert.equal(t.IsExternal, true); assert.ok(t.DeliveryUrl); let r2 = await get(t.DeliveryUrl); expect(r2, 200, 'remote SRT via Emby'); assert.ok(r2.text.includes('來自射手的繁體字幕')); assert.equal(path.resolve(job.FilePath).startsWith(path.resolve(state.dir) + path.sep), true);
    state.jobs.assrtDone = job.Id;
  });

  await test('OpenSubtitles fetches only new sidecars into the data dir; link items update in place and STRM rescans reattach them', async () => {
    let r = await put(ADMIN + '/settings', { os_api_key: OS_KEY, os_username: OS_USER, os_password: OS_PASS, os_api_base: MOCK + '/opensubtitles', auto_subtitles: true }); expect(r, 200, 'configure OS'); assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, true); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, true); assert.equal(r.json.Settings.AutoSubtitles, true); assertNoLeaks(r.json, 'OS settings');
    r = await post(ADMIN + '/subtitles/scan', { provider: 'opensubtitles' }); expect(r, 200, 'queue OS'); assert.equal(r.json.Queued, 4, 'Assrt Remote Movie already has Chinese subtitles');
    const settled = await waitFor(async () => { const s = await snapshot(); const js = s.Subtitles.filter((j) => j.Provider === 'opensubtitles'); return js.length === 4 && js.every((j) => j.Status !== 'queued' && j.Status !== 'working') ? s : false; }, 'OS remote jobs settle', 45000);
    const jobs = settled.Subtitles.filter((j) => j.Provider === 'opensubtitles'); for (const j of jobs) { assert.equal(j.Status, 'completed', j.Error || j.Status); assert.equal(j.Language, 'zh-Hans'); assert.equal(path.basename(j.FilePath), j.ItemId + '.zh-Hans.srt'); assert.ok(path.resolve(j.FilePath).startsWith(path.resolve(state.dir) + path.sep)); assert.ok(fs.readFileSync(j.FilePath, 'utf8').includes('开源字幕站提供的简体字幕')); }
    assert.deepEqual(jobs.map((j) => j.ItemId).sort(), [state.items.rssMovie, state.items.strmMovie, state.items.tg, state.items.cloud].sort()); assert.equal(settled.Subtitles.some((j) => j.ItemId === state.items.direct && j.Provider === 'opensubtitles'), false, 'Chinese hard-subtitle item must not be sent to a provider');
    assert.ok(mock.osCdnHeaders.length >= 4 && mock.osCdnHeaders.every((h) => h.apiKey === undefined && h.authorization === undefined)); assert.ok(mock.osQueries.some((q) => q.languages && q.languages.includes('zh-cn'))); assertNoLeaks(settled, 'OS snapshot');
    const movie = await detail(state.items.strmMovie); const t = subStream(movie).find((x) => x.Language === 'zh-Hans'); assert.ok(t && t.IsExternal && t.DeliveryUrl); let sub = await get(t.DeliveryUrl); expect(sub, 200, 'STRM subtitle'); assert.ok(sub.text.includes('开源字幕站提供的简体字幕'));
    r = await post(ADMIN + '/libraries/' + state.libs.strm + '/scan'); expect(r, 200, 'rescan STRM'); assert.equal(r.json.item_count, 1);
    const again = await detail(state.items.strmMovie); const persisted = subStream(again).find((x) => x.Language === 'zh-Hans'); assert.ok(persisted && persisted.DeliveryUrl, 'STRM rescan must restore fetched subtitle association: ' + JSON.stringify(subStream(again))); sub = await get(persisted.DeliveryUrl); expect(sub, 200, 'subtitle after rescan'); assert.ok(sub.text.includes('开源字幕站提供的简体字幕'));
    const link = await detail(state.items.rssMovie); assert.ok(subStream(link).some((x) => x.Language === 'zh-Hans' && x.IsExternal), 'remote link item carries fetched subtitle without rescanning');
    assert.ok(jobs.some((j) => j.ItemId === state.items.rssMovie)); state.jobs.osDone = jobs[0].Id;
  });

  await test('auto-subtitles follow a newly linked item without manual scan or downloading its media', async () => {
    const src = await createSource('自动字幕直链链接', 'url', { url: MOCK + '/files/AutoSub.Link.mp4', title: 'AutoSub.Link.mp4' }, state.libs.mixed, true); state.jobs.auto = src.Id; assert.equal(src.Enabled, true);
    const item = await waitFor(async () => (await listItems(state.libs.mixed)).find((x) => x.Name.includes('AutoSub')), 'new link item appears automatically', 25000); state.items.auto = item.Id;
    const settled = await waitFor(async () => { const s = await snapshot(); const js = s.Subtitles.filter((j) => j.ItemId === item.Id); const os = js.find((j) => j.Provider === 'opensubtitles'); const a = js.find((j) => j.Provider === 'assrt'); return os && os.Status === 'completed' && a && a.Status !== 'queued' && a.Status !== 'working' ? { s, os, a } : false; }, 'automatic providers settle for linked item', 35000);
    assert.ok(fs.existsSync(settled.os.FilePath)); assert.equal(path.basename(settled.os.FilePath), item.Id + '.zh-Hans.srt'); assert.ok(path.resolve(settled.os.FilePath).startsWith(path.resolve(state.dir) + path.sep)); assert.equal(settled.a.Status, 'not_found'); assertNoLeaks(settled.s, 'automatic link subtitles'); assert.equal(mock.tgFiles, 1, 'link playback stays on demand only');
    const detailItem = await detail(item.Id); const t = subStream(detailItem).find((x) => x.Provider !== 'x' && x.Language === 'zh-Hans'); assert.ok(t); let r = await get(t.DeliveryUrl); expect(r, 200); assert.ok(r.text.includes('开源字幕站提供的简体字幕'));
    assert.equal(settled.s.Jobs.some((j) => j.SourceId === src.Id), false, 'still no download job'); const active = settled.s.Counts.Jobs.queued + settled.s.Counts.Jobs.downloading; assert.equal(active, 0);
    r = await del(ADMIN + '/catalog'); expect(r, 200, 'clear catalog cache'); assert.equal(r.json.Removed, 4); assert.equal((await snapshot()).Catalog.length, 0); assert.equal((await snapshot()).Sources.some((x) => x.Id === state.jobs.tmdb), true, 'clearing cache leaves subscriptions');
  });

  if (EMBEDDED_DIR) {
    await test('native probing advertises embedded subtitle tracks and avoids external lookup when a Chinese track already exists', async () => {
      const lib = await createLibrary('内嵌字幕探测', 'movies', [EMBEDDED_DIR]); state.libs.embedded = lib.Id;
      let r = await post(ADMIN + '/libraries/' + lib.Id + '/scan'); expect(r, 200, 'scan embedded'); assert.ok(r.json.item_count >= 2, JSON.stringify(r.json)); const items = await listItems(lib.Id);
      const localVideos = items.filter((it) => /\.(mp4|mkv)$/i.test(it.Path || '')); assert.ok(localVideos.length >= 2, 'expected MP4 and MKV fixtures: ' + JSON.stringify(items.map((it) => [it.Name, it.Path]))); for (const it of localVideos) { const streams = it.MediaSources[0].MediaStreams; const subs = streams.filter((s) => s.Type === 'Subtitle'); assert.ok(subs.length >= 1, it.Name + ': ' + JSON.stringify(streams)); const s = subs[0]; console.log('      native embedded: ' + path.basename(it.Path || it.Name) + ' codec=' + s.Codec + ' lang=' + s.Language + ' title=' + s.Title); assert.ok(['mov_text', 'subrip'].includes(s.Codec)); assert.ok(s.Language === 'chi' || s.Language === 'zho'); assert.equal(s.IsExternal, false); }
      const before = await snapshot(); r = await post(ADMIN + '/subtitles/scan', { provider: 'opensubtitles' }); expect(r, 200); assert.ok(r.json.Queued <= items.length - localVideos.length, 'items with embedded Chinese subtitles should be skipped'); const after = await snapshot(); assert.equal(after.Subtitles.some((j) => localVideos.some((x) => x.Id === j.ItemId)), false);
      assert.ok(before.Links); // keep snapshot read meaningful even when no jobs are queued
    });
  }
}

async function cleanup() {
  try { const r = await put(ADMIN + '/settings', { auto_subtitles: false, clear_opensubtitles: true, clear_assrt: true, clear_tmdb: true }); expect(r, 200, 'reset settings'); } catch (_) {}
  try { const s = await snapshot(); for (const l of s.Links || []) { try { await del(ADMIN + '/links/' + l.ItemId); } catch (_) {} } for (const id of state.sourceIds) { try { await del(ADMIN + '/sources/' + id); } catch (_) {} } for (const id of state.jobs) { try { await del(ADMIN + '/jobs/' + id); } catch (_) {} } for (const j of s.Subtitles || []) { try { await del(ADMIN + '/subtitles/' + j.Id); } catch (_) {} } } catch (_) {}
  for (const id of state.libIds) { try { await del(ADMIN + '/libraries/' + id); } catch (_) {} }
  try { mockServer.close(); } catch (_) {} try { fs.rmSync(state.tmp, { recursive: true, force: true }); } catch (_) {}
}
try { state.tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'lumen-v03-')); await run(); } catch (e) { failures.push({ name: 'suite setup/teardown', e }); console.error(String(e && e.stack || e)); } finally { await cleanup(); }
console.log('\n' + passed + ' passed, ' + failures.length + ' failed');
if (failures.length) process.exitCode = 1;
