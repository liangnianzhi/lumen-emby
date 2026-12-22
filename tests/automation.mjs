#!/usr/bin/env node
// Lumen v0.3 automation E2E: real HTTP worker against a local mock of each upstream protocol.
// Dependency-free (Node 20+). No real credentials or external network access are used.
// Usage: LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_MEDIA=/path/to/generated/media node tests/automation.mjs
// Use a fresh data directory. The suite creates its own libraries/sources and removes its test records in finally.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const BASE = (process.env.LUMEN_TEST_BASE || 'http://127.0.0.1:18096').replace(/\/+$/, '');
const MEDIA = path.resolve(process.env.LUMEN_TEST_MEDIA || 'fixtures/generated/media');
const ADMIN = '/lumen/admin';
const RUN = 'auto-' + Date.now().toString(36);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const TG_TOKEN = '123456:SECRET-TELEGRAM-TOKEN';
const TOKEN115 = 'CLOUD115-SECRET-TOKEN';
const OS_KEY = 'OS-API-SECRET';
const OS_USER = 'lumen-user';
const OS_PASS = 'OS-PASS-SECRET';
const OS_JWT = 'OS-JWT-SECRET';
const ASSRT_TOKEN = 'ASSRT-SECRET-TOKEN';
const ZIP_TRAD = 'UEsDBBQAAAAIAOtbll2A58B1UAAAAG0AAAAIAAAAdHJhZC5zcnQz5DIwsAIjHVMDAwVdXTsFqICxjoGBAdeTfW0v2lc93dDyrLP7+ayW5zsbX66e8nTt9Kc7p3JxGcE0m4DUIms2B2t+vmbNk109Lxb2QDUAAFBLAQIUABQAAAAIAOtbll2A58B1UAAAAG0AAAAIAAAAAAAAAAAAAACAAQAAAAB0cmFkLnNydFBLBQYAAAAAAQABADYAAAB2AAAAAAA=';
const ZIP_SIMP = 'UEsDBBQAAAAIAOtbll0gQPNAUAAAAG0AAAAIAAAAc2ltcC5zcnQz5DIwsAIjHVMDAwVdXTsFqICxjoGBAdezuUtftK96uqHlWWf381ktz9c1PNk7+ena6U93TuXiMoJpNgGpRdZsDtb8fM2aJ7t6XizsgWoAAFBLAQIUABQAAAAIAOtbll0gQPNAUAAAAG0AAAAIAAAAAAAAAAAAAACAAQAAAABzaW1wLnNydFBLBQYAAAAAAQABADYAAAB2AAAAAAA=';
const SRT_SIMP = '1\n00:00:00,500 --> 00:00:03,000\n开源字幕站提供的简体字幕\n\n2\n00:00:04,000 --> 00:00:07,000\n第二行字幕\n';

let passed = 0;
const failures = [];
async function test(name, fn) {
  try { await fn(); passed++; console.log('  ok  ' + name); }
  catch (err) { failures.push({ name, err }); console.log('FAIL  ' + name + '\n      ' + String(err && err.stack || err).split('\n').join('\n      ')); }
}
async function req(method, target, body) {
  const headers = {};
  let payload;
  if (body !== undefined) { headers['Content-Type'] = 'application/json'; payload = JSON.stringify(body); }
  const res = await fetch(BASE + target, { method, headers, body: payload });
  const text = await res.text();
  let json = null;
  if (text) { try { json = JSON.parse(text); } catch (_) {} }
  return { status: res.status, text, json };
}
const get = (p) => req('GET', p);
const post = (p, b) => req('POST', p, b === undefined ? {} : b);
const patch = (p, b) => req('PATCH', p, b);
const put = (p, b) => req('PUT', p, b);
const del = (p) => req('DELETE', p);
function expect(r, status, label) { assert.equal(r.status, status, (label || 'request') + ': expected HTTP ' + status + ', got ' + r.status + ' body=' + r.text.slice(0, 500)); }
async function waitFor(fn, label, timeoutMs = 30000) {
  const start = Date.now(); let last;
  while (Date.now() - start < timeoutMs) { try { last = await fn(); if (last) return last; } catch (e) { last = e.message; } await sleep(160); }
  throw new Error('Timed out waiting for ' + label + '; last=' + JSON.stringify(last));
}

const video = fs.readFileSync(path.join(MEDIA, 'Movies', '2001 A Space Odyssey (1968)', '2001 A Space Odyssey (1968).mp4'));
const audio = fs.readFileSync(path.join(MEDIA, 'Music', 'Test Artist', 'Signals', '01 - First Light.mp3'));
const mock = { counts: {}, flaky: 0, goodDownurl: 0, tgUpdates: [], assrtQueries: [], assrtAuths: [], assrtDownloadAuths: [], osLoginHeaders: [], osSearchHeaders: [], osDownloadHeaders: [], osCdnHeaders: [], osQueries: [] };
let MOCK = '';
let mockServer;
function count(k) { mock.counts[k] = (mock.counts[k] || 0) + 1; }
function sendBuf(res, status, type, buf, extra) {
  res.writeHead(status, Object.assign({ 'Content-Type': type, 'Content-Length': String(buf.length), 'Cache-Control': 'no-store' }, extra || {}));
  res.end(buf);
}
function sendText(res, status, type, text) { sendBuf(res, status, type, Buffer.from(text, 'utf8')); }
function sendJson(res, status, obj, extra) { sendBuf(res, status, 'application/json; charset=utf-8', Buffer.from(JSON.stringify(obj), 'utf8'), extra); }
function readBody(req) { return new Promise((resolve, reject) => { const chunks = []; req.on('data', (c) => chunks.push(c)); req.on('end', () => resolve(Buffer.concat(chunks))); req.on('error', reject); }); }

async function handleMock(req, res) {
  const method = req.method;
  const u = new URL(req.url, 'http://127.0.0.1');
  const pathname = decodeURIComponent(u.pathname);
  const auth = req.headers.authorization;
  if (method === 'GET' && pathname === '/rss.xml') {
    count('rss'); const xml = '<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>Lumen Mock Feed</title><link>' + MOCK + '/</link><description>automation fixture</description><item><title>Assrt 测试影片</title><guid isPermaLink="false">rss-assrt-1</guid><enclosure url="' + MOCK + '/files/Assrt.Test.Movie.mp4" type="video/mp4" length="' + video.length + '"/></item><item><title>不应下载的磁力</title><guid>rss-magnet</guid><link>magnet:?xt=urn:btih:0123456789abcdef</link></item></channel></rss>';
    return sendText(res, 200, 'application/rss+xml; charset=utf-8', xml);
  }
  if (method === 'GET' && pathname === '/atom.xml') {
    count('atom'); const xml = '<?xml version="1.0" encoding="utf-8"?><feed xmlns="http://www.w3.org/2005/Atom"><title>Lumen Mock Atom</title><id>urn:lumen:mock</id><updated>2026-12-22T00:00:00Z</updated><entry><title>Atom 测试音频</title><id>urn:lumen:mock:audio:1</id><updated>2026-12-22T00:00:00Z</updated><link rel="enclosure" href="' + MOCK + '/files/atom-song.mp3" type="audio/mpeg" length="' + audio.length + '"/></entry></feed>';
    return sendText(res, 200, 'application/atom+xml; charset=utf-8', xml);
  }
  if (method === 'GET' && pathname === '/bad-feed.xml') { count('badfeed'); return sendText(res, 200, 'text/html', '<html><body>Not a feed</body></html>'); }
  if (method === 'GET' && pathname.startsWith('/files/')) {
    const name = pathname.slice('/files/'.length); count('file:' + name);
    if (name === 'NotMedia.mp4') return sendText(res, 200, 'text/html; charset=utf-8', '<html><body>This is a login page, not a video</body></html>');
    if (name === 'Stall.mp4') { res.writeHead(200, { 'Content-Type': 'video/mp4', 'Content-Length': String(video.length) }); res.write(video.subarray(0, 1024)); return; }
    if (name === 'flaky.mp4') { mock.flaky++; if (mock.flaky === 1) return sendText(res, 503, 'text/plain', 'temporarily overloaded'); return sendBuf(res, 200, 'video/mp4', video); }
    if (name === 'atom-song.mp3') return sendBuf(res, 200, 'audio/mpeg', audio);
    if (name === '115.Cloud.Movie.mp4') { if (u.searchParams.get('sign') !== 'FRESH-SECRET') return sendText(res, 403, 'text/plain', 'expired signature'); return sendBuf(res, 200, 'video/mp4', video); }
    if (['Assrt.Test.Movie.mp4', 'Direct.Play.mp4', 'RateLimitTest.mp4', 'AutoSub.NewMovie.mp4'].includes(name)) return sendBuf(res, 200, 'video/mp4', video);
    return sendText(res, 404, 'text/plain', 'no such mock file');
  }
  const tm = pathname.match(/^\/telegram\/bot([^/]+)\/(getUpdates|getFile)$/);
  if (tm && tm[1] === TG_TOKEN) {
    if (tm[2] === 'getUpdates' && method === 'POST') {
      const body = JSON.parse((await readBody(req)).toString('utf8') || '{}'); mock.tgUpdates.push(body); count('tg:updates');
      const offset = body.offset || 0; const result = [];
      if (offset <= 101) result.push({ update_id: 101, channel_post: { message_id: 11, chat: { id: -100777, type: 'channel', title: 'Lumen Mock' }, caption: '来自频道的自动入库\n第二行说明', video: { file_id: 'good-file', file_name: 'Telegram.Channel.mp4', mime_type: 'video/mp4', file_size: video.length } } });
      if (offset <= 102) result.push({ update_id: 102, channel_post: { message_id: 12, chat: { id: -100777 }, caption: '过大的附件', video: { file_id: 'too-big', file_name: 'TooBig.mp4', mime_type: 'video/mp4', file_size: 999999999 } } });
      return sendJson(res, 200, { ok: true, result });
    }
    if (tm[2] === 'getFile' && method === 'GET') {
      const fid = u.searchParams.get('file_id'); count('tg:getfile');
      if (fid === 'good-file') return sendJson(res, 200, { ok: true, result: { file_id: fid, file_size: video.length, file_path: 'videos/Telegram.Channel.mp4' } });
      if (fid === 'too-big') return sendJson(res, 200, { ok: false, error_code: 400, description: 'Bad Request: file is too big for bot' + TG_TOKEN });
    }
    return sendJson(res, 400, { ok: false, error_code: 400, description: 'unexpected mock request' });
  }
  const tf = pathname.match(/^\/telegram\/file\/bot([^/]+)\/(.+)$/);
  if (tf && tf[1] === TG_TOKEN && method === 'GET') {
    count('tg:file');
    if (tf[2] === 'videos/Telegram.Channel.mp4') return sendBuf(res, 200, 'video/mp4', video);
    return sendText(res, 404, 'text/plain', 'no such telegram file');
  }
  if (pathname === '/cloud115/open/ufile/files' && method === 'GET') {
    count('115:list'); mock.last115Auth = auth;
    if (auth !== 'Bearer ' + TOKEN115) return sendJson(res, 200, { state: false, code: 401, message: 'bad access token' });
    return sendJson(res, 200, { state: true, code: 0, data: [{ file_id: 'f-good', file_name: '115.Cloud.Movie.mp4', pick_code: 'pick-good', file_size: video.length }, { file_id: 'f-bad', file_name: 'Broken.Cloud.Clip.mp4', pick_code: 'pick-bad', file_size: 1 }] });
  }
  if (pathname === '/cloud115/open/ufile/downurl' && method === 'POST') {
    count('115:downurl');
    if (auth !== 'Bearer ' + TOKEN115) return sendJson(res, 200, { state: false, code: 401, message: 'bad access token' });
    const pick = new URLSearchParams((await readBody(req)).toString('utf8')).get('pick_code');
    if (pick === 'pick-bad') return sendJson(res, 200, { state: false, code: 500, message: 'upstream rejected http://signed.invalid/private?sign=POLL-LEAK-SECRET with ' + TOKEN115 });
    if (pick === 'pick-good') { mock.goodDownurl++; const fresh = mock.goodDownurl > 1; return sendJson(res, 200, { state: true, data: { 'f-good': { url: { url: MOCK + '/files/115.Cloud.Movie.mp4?sign=' + (fresh ? 'FRESH-SECRET' : 'EXPIRED-SECRET') } } } }); }
    return sendJson(res, 200, { state: false, code: 404, message: 'missing pick code' });
  }
  if (pathname === '/assrt/v1/sub/search' && method === 'GET') {
    count('assrt:search'); mock.assrtAuths.push(auth);
    if (auth !== 'Bearer ' + ASSRT_TOKEN) return sendJson(res, 200, { status: 1001, errmsg: 'unauthorized' });
    const q = u.searchParams.get('q') || ''; mock.assrtQueries.push(q); const lower = q.toLowerCase();
    if (lower.includes('ratelimit')) {
      count('assrt:ratelimit');
      if (mock.counts['assrt:ratelimit'] === 1) return sendJson(res, 200, { status: 30900, errmsg: 'exceed request limits' });
      return sendJson(res, 200, { status: 0, sub: { subs: [{ id: 7002, native_name: 'RateLimit 简体字幕', videoname: 'RateLimitTest', lang: { desc: '简体中文', langlist: { langchs: true } } }] } });
    }
    if (lower.includes('assrt')) return sendJson(res, 200, { status: 0, sub: { subs: [{ id: 7001, native_name: 'Assrt 中文字幕', videoname: 'Assrt Test Movie', lang: { desc: '中文字幕', langlist: { langcht: true } } }] } });
    return sendJson(res, 200, { status: 0, sub: { subs: [] } });
  }
  if (pathname === '/assrt/v1/sub/detail' && method === 'GET') {
    count('assrt:detail'); mock.assrtAuths.push(auth);
    if (auth !== 'Bearer ' + ASSRT_TOKEN) return sendJson(res, 200, { status: 1001, errmsg: 'unauthorized' });
    const id = u.searchParams.get('id'); const zipUrl = id === '7001' ? MOCK + '/assrt/files/trad.zip' : MOCK + '/assrt/files/simp.zip';
    return sendJson(res, 200, { status: 0, sub: { subs: [{ id: Number(id), filelist: [{ url: zipUrl, f: 'mock.zip' }], lang: { desc: '中文字幕', langlist: id === '7001' ? { langcht: true } : { langchs: true } } }] } });
  }
  if ((pathname === '/assrt/files/trad.zip' || pathname === '/assrt/files/simp.zip') && method === 'GET') {
    count('assrt:zip'); mock.assrtDownloadAuths.push(auth);
    if (auth !== 'Bearer ' + ASSRT_TOKEN) return sendText(res, 403, 'text/plain', 'missing bearer');
    return sendBuf(res, 200, 'application/zip', Buffer.from(pathname.endsWith('trad.zip') ? ZIP_TRAD : ZIP_SIMP, 'base64'));
  }
  if (pathname === '/opensubtitles/login' && method === 'POST') {
    count('os:login'); mock.osLoginHeaders.push({ apiKey: req.headers['api-key'], accept: req.headers.accept });
    const b = JSON.parse((await readBody(req)).toString('utf8'));
    if (req.headers['api-key'] !== OS_KEY || b.username !== OS_USER || b.password !== OS_PASS) return sendJson(res, 401, { message: 'bad credentials' });
    return sendJson(res, 200, { token: OS_JWT, base_url: MOCK + '/opensubtitles', user: { allowed_downloads: 100 } });
  }
  if (pathname === '/opensubtitles/subtitles' && method === 'GET') {
    count('os:search'); mock.osSearchHeaders.push({ apiKey: req.headers['api-key'], accept: req.headers.accept, authorization: auth }); mock.osQueries.push(Object.fromEntries(u.searchParams.entries()));
    if (req.headers['api-key'] !== OS_KEY || auth !== 'Bearer ' + OS_JWT) return sendJson(res, 401, { message: 'unauthorized' });
    return sendJson(res, 200, { data: [{ attributes: { language: 'zh-cn', files: [{ file_id: 4242, file_name: 'mock-zh.srt' }] } }] });
  }
  if (pathname === '/opensubtitles/download' && method === 'POST') {
    count('os:download'); mock.osDownloadHeaders.push({ apiKey: req.headers['api-key'], accept: req.headers.accept, authorization: auth });
    const b = JSON.parse((await readBody(req)).toString('utf8'));
    if (req.headers['api-key'] !== OS_KEY || auth !== 'Bearer ' + OS_JWT || b.file_id !== 4242) return sendJson(res, 401, { message: 'unauthorized download' });
    return sendJson(res, 200, { link: MOCK + '/os-cdn/zh.srt', file_name: 'mock-zh.srt', remaining: 99 });
  }
  if (pathname === '/os-cdn/zh.srt' && method === 'GET') {
    count('os:cdn'); mock.osCdnHeaders.push({ apiKey: req.headers['api-key'], authorization: auth });
    return sendText(res, 200, 'text/plain; charset=utf-8', SRT_SIMP);
  }
  return sendJson(res, 404, { error: 'unhandled mock route ' + method + ' ' + pathname });
}

const state = { libIds: [], sourceIds: [], root: null, moviesDir: null, musicDir: null, uid: null, movieLib: null, musicLib: null };
async function snapshot() { const r = await get(ADMIN + '/automation'); expect(r, 200, 'automation snapshot'); return r.json; }
async function createSource(name, kind, config, target, enabled) {
  // This suite verifies the explicit download mode. Link-first delivery is covered by tests/v03.mjs.
  const r = await post(ADMIN + '/sources', { name: name + ' ' + RUN, kind, config: { ...config, delivery: 'download' }, target_library_id: target, enabled: enabled === true }); expect(r, 200, 'create source ' + name);
  state.sourceIds.push(r.json.Source.Id); return r.json.Source;
}
async function poll(id) { const r = await post(ADMIN + '/sources/' + id + '/poll'); expect(r, 200, 'poll source'); return r.json; }
async function setEnabled(id, enabled) { const r = await patch(ADMIN + '/sources/' + id, { enabled }); expect(r, 200, 'update enabled'); return r.json.Source; }
function jobBy(snap, needle) { return snap.Jobs.find((j) => [j.Url, j.Title, j.FileName, j.TargetPath].some((v) => typeof v === 'string' && v.includes(needle))); }
function ourJobs(snap) { return snap.Jobs.filter((j) => state.sourceIds.includes(j.SourceId)); }
async function inventory() { const r = await get('/emby/Users/' + state.uid + '/Items?Recursive=true&Limit=1000&Fields=MediaSources'); expect(r, 200, 'inventory'); return r.json.Items; }

async function run() {
  console.log('Lumen v0.3 automation E2E against ' + BASE + ' (run ' + RUN + ')');
  mockServer = http.createServer((req, res) => { handleMock(req, res).catch((err) => { try { sendJson(res, 500, { error: String(err && err.message || err) }); } catch (_) {} }); });
  await new Promise((resolve) => mockServer.listen(0, '127.0.0.1', resolve));
  MOCK = 'http://127.0.0.1:' + mockServer.address().port;
  const overview = (await get(ADMIN + '/overview')).json; state.uid = overview.LocalUser.Id;
  state.root = fs.mkdtempSync(path.join(os.tmpdir(), 'lumen-auto-')); state.moviesDir = path.join(state.root, 'Movies'); state.musicDir = path.join(state.root, 'Music'); fs.mkdirSync(state.moviesDir); fs.mkdirSync(state.musicDir);
  for (const [key, type, name, dir] of [['movieLib', 'movies', '自动化电影', state.moviesDir], ['musicLib', 'music', '自动化音乐', state.musicDir]]) {
    const r = await post(ADMIN + '/libraries', { name: name + ' ' + RUN, collection_type: type, paths: [dir] }); expect(r, 200, 'create ' + type + ' library'); state.libIds.push(r.json.Id); state[key] = r.json.Id;
  }

  await test('settings are write-only; blank values and base URL changes follow credential rules', async () => {
    let s = await snapshot(); assert.ok(Array.isArray(s.Sources) && Array.isArray(s.Jobs) && Array.isArray(s.Subtitles)); assert.equal(s.Settings.OpenSubtitlesApiKeyConfigured, false); assert.equal(s.Settings.AssrtTokenConfigured, false); assert.equal(s.Settings.AutoSubtitles, false);
    let r = await put(ADMIN + '/settings', { os_api_base: 'ftp://not-allowed', os_api_key: 'SHOULD-NOT-PERSIST' }); expect(r, 400, 'invalid OS base');
    s = await snapshot(); assert.equal(s.Settings.OpenSubtitlesApiKeyConfigured, false, 'invalid request must not persist');
    r = await put(ADMIN + '/settings', { assrt_api_base: 'not a url', assrt_token: 'NOPE' }); expect(r, 400, 'invalid Assrt base'); s = await snapshot(); assert.equal(s.Settings.AssrtTokenConfigured, false);
    r = await put(ADMIN + '/settings', { os_api_base: MOCK + '/opensubtitles', os_api_key: OS_KEY, os_username: OS_USER, os_password: OS_PASS, auto_subtitles: false }); expect(r, 200, 'configure OS');
    assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, true); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, true); assert.equal(r.json.Settings.OpenSubtitlesUsername, OS_USER); assert.equal(r.json.Settings.OpenSubtitlesApiBase, MOCK + '/opensubtitles');
    for (const secret of [OS_KEY, OS_PASS]) assert.equal(r.text.includes(secret), false, 'secret echoed by settings API');
    r = await put(ADMIN + '/settings', { os_password: '' }); expect(r, 200); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, true, 'blank password preserves stored one');
    r = await put(ADMIN + '/settings', { os_username: '' }); expect(r, 200); assert.equal(r.json.Settings.OpenSubtitlesUsername, ''); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, true); assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, true);
    r = await put(ADMIN + '/settings', { os_username: OS_USER, os_password: '' }); expect(r, 200); assert.equal(r.json.Settings.OpenSubtitlesUsername, OS_USER); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, true);
    r = await put(ADMIN + '/settings', { os_api_base: MOCK + '/opensubtitles-alt' }); expect(r, 200, 'change OS base'); assert.equal(r.json.Settings.OpenSubtitlesApiBase, MOCK + '/opensubtitles-alt'); assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, false); assert.equal(r.json.Settings.OpenSubtitlesUsername, ''); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, false, 'changing base revokes old credentials');
    r = await put(ADMIN + '/settings', { os_api_base: MOCK + '/opensubtitles', os_api_key: OS_KEY, os_username: OS_USER, os_password: OS_PASS }); expect(r, 200); assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, true); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, true);
    r = await put(ADMIN + '/settings', { assrt_api_base: MOCK + '/assrt', assrt_token: ASSRT_TOKEN }); expect(r, 200); assert.equal(r.json.Settings.AssrtTokenConfigured, true); assert.equal(r.text.includes(ASSRT_TOKEN), false, 'Assrt token echoed');
    r = await put(ADMIN + '/settings', { assrt_token: '' }); expect(r, 200); assert.equal(r.json.Settings.AssrtTokenConfigured, true);
    r = await put(ADMIN + '/settings', { assrt_api_base: MOCK + '/assrt-alt' }); expect(r, 200); assert.equal(r.json.Settings.AssrtTokenConfigured, false, 'changing Assrt base revokes token');
    r = await put(ADMIN + '/settings', { assrt_api_base: MOCK + '/assrt', assrt_token: ASSRT_TOKEN }); expect(r, 200); assert.equal(r.json.Settings.AssrtTokenConfigured, true);
    assert.equal(r.text.includes(ASSRT_TOKEN), false); assert.equal(r.text.includes(OS_KEY), false); assert.equal(r.text.includes(OS_PASS), false);
  });

  await test('RSS/Atom feeds validate XML, skip magnets, deduplicate on re-poll and reject HTML masquerading as a feed', async () => {
    const bad = await createSource('坏订阅', 'rss', { url: MOCK + '/bad-feed.xml' }, state.movieLib, false);
    let report = await poll(bad.Id); assert.equal(report.Ok, false); assert.ok(report.Error.includes('RSS/Atom'), 'bad feed error: ' + report.Error);
    let s = await snapshot(); assert.ok(s.Sources.find((x) => x.Id === bad.Id).LastError.includes('RSS/Atom')); expect(await del(ADMIN + '/sources/' + bad.Id), 204); state.sourceIds = state.sourceIds.filter((id) => id !== bad.Id);
    const rss = await createSource('RSS 订阅', 'rss', { url: MOCK + '/rss.xml', title: '测试订阅' }, state.movieLib, false);
    report = await poll(rss.Id); assert.equal(report.Ok, true); assert.equal(report.Discovered, 1, 'magnet must be ignored'); assert.equal(report.Queued, 1); assert.equal(report.Skipped, 0); assert.equal(report.Partial, false);
    report = await poll(rss.Id); assert.equal(report.Ok, true); assert.equal(report.Discovered, 1); assert.equal(report.Queued, 0); assert.equal(report.Skipped, 1, 'persistent dedupe');
    let updated = await setEnabled(rss.Id, true); assert.equal(updated.Enabled, true); state.rssId = rss.Id;
    const atom = await createSource('Atom 订阅', 'atom', { url: MOCK + '/atom.xml', title: '原子订阅' }, state.musicLib, false);
    report = await poll(atom.Id); assert.equal(report.Ok, true); assert.equal(report.Discovered, 1); assert.equal(report.Queued, 1);
    s = await snapshot(); const aj = s.Jobs.find((j) => j.SourceId === atom.Id); assert.equal(aj.Kind, 'atom'); assert.ok(aj.FileName.endsWith('.mp3'), 'atom audio file name ' + aj.FileName); assert.equal(aj.Status === 'completed' || aj.Status === 'queued' || aj.Status === 'downloading', true);
  });

  await test('Telegram channel polling isolates oversized attachments, advances its cursor and redacts the bot token', async () => {
    const tg = await createSource('TG 频道', 'telegram', { bot_token: TG_TOKEN, chat_id: '-100777', api_base: MOCK + '/telegram' }, state.movieLib, false); state.tgId = tg.Id;
    assert.equal(JSON.stringify(tg).includes(TG_TOKEN), false, 'source creation echoed bot token'); assert.equal(Object.prototype.hasOwnProperty.call(tg.Config, 'bot_token'), false, 'secret config value leaked'); assert.ok(tg.ConfiguredSecrets.includes('bot_token'), 'write-only credential state should be reported');
    const report = await poll(tg.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Discovered, 1); assert.equal(report.Queued, 1); assert.equal(report.Partial, true); assert.equal(report.Warnings.length, 1);
    assert.ok(report.Warnings[0].includes('已跳过') && report.Warnings[0].includes('file is too big') && report.Warnings[0].includes('20 MB'), 'warning text ' + report.Warnings[0]); assert.equal(report.Warnings[0].includes(TG_TOKEN), false); assert.equal(report.Warnings[0].includes('SECRET-TELEGRAM-TOKEN'), false); assert.ok(report.Warnings[0].includes('bot***'), 'token should be visibly masked: ' + report.Warnings[0]);
    const s = await snapshot(); const raw = JSON.stringify(s); assert.equal(raw.includes(TG_TOKEN), false); assert.equal(raw.includes('SECRET-TELEGRAM-TOKEN'), false); const src = s.Sources.find((x) => x.Id === tg.Id); assert.ok(src.LastError.includes('已跳过')); const job = s.Jobs.find((j) => j.SourceId === tg.Id); assert.equal(job.Title, '来自频道的自动入库'); assert.equal(job.FileName, 'Telegram.Channel.mp4'); assert.ok(job.Url.includes('bot***'), 'job url should be masked: ' + job.Url); assert.equal(job.Url.includes(TG_TOKEN), false);
    assert.ok(mock.tgUpdates.length >= 1); assert.ok(mock.tgUpdates[0].allowed_updates.includes('channel_post')); assert.equal(mock.tgUpdates[0].offset, 0);
  });

  await test('115 adapter advances past a failed file, keeps signed URLs internal and re-resolves at download time', async () => {
    const c = await createSource('115 官方开放平台', 'cloud115', { access_token: TOKEN115, folder_id: '987654', api_base: MOCK + '/cloud115' }, state.movieLib, false); state.cloudId = c.Id;
    assert.equal(JSON.stringify(c).includes(TOKEN115), false); assert.equal('access_token' in c.Config, false);
    const report = await poll(c.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Discovered, 1); assert.equal(report.Queued, 1); assert.equal(report.Partial, true); assert.equal(report.Warnings.length, 1); assert.ok(report.Warnings[0].includes('Broken.Cloud.Clip.mp4') && report.Warnings[0].includes('已跳过'));
    for (const leak of ['POLL-LEAK-SECRET', 'signed.invalid', TOKEN115, 'EXPIRED-SECRET', 'FRESH-SECRET']) { assert.equal(JSON.stringify(report).includes(leak), false, 'poll report leaked ' + leak); }
    const s = await snapshot(); const raw = JSON.stringify(s); for (const leak of ['POLL-LEAK-SECRET', 'signed.invalid', TOKEN115, 'EXPIRED-SECRET', 'FRESH-SECRET', '_lumen_pick_code']) assert.equal(raw.includes(leak), false, 'snapshot leaked ' + leak);
    const job = s.Jobs.find((j) => j.SourceId === c.Id); assert.ok(job); assert.equal(job.FileName, '115.Cloud.Movie.mp4'); assert.equal(job.Url.includes('http'), false, '115 job URL should be hidden: ' + job.Url); assert.equal(Object.prototype.hasOwnProperty.call(job, 'headers'), false); assert.equal(mock.goodDownurl, 1, 'poll should resolve a signed URL once');
  });

  const directNames = ['Direct.Play.mp4', 'RateLimitTest.mp4', 'flaky.mp4', 'NotMedia.mp4', 'Stall.mp4'];
  await test('downloads are atomic and isolated; bad content, idle stalls and retryable HTTP failures behave correctly', async () => {
    for (const name of directNames) { const src = await createSource('直链 ' + name, 'url', { url: MOCK + '/files/' + name, title: name }, state.movieLib, false); const report = await poll(src.Id); assert.equal(report.Ok, true, JSON.stringify(report)); assert.equal(report.Queued, 1); state['src_' + name] = src.Id; }
    const settled = await waitFor(async () => { const s = await snapshot(); const jobs = ourJobs(s); if (jobs.length !== 9) return false; return jobs.every((j) => j.Status === 'completed' || j.Status === 'failed') ? s : false; }, 'nine isolated download jobs to settle', 60000);
    for (const needle of ['Assrt.Test.Movie.mp4', 'atom-song.mp3', 'Telegram.Channel.mp4', '115.Cloud.Movie.mp4', 'Direct.Play.mp4', 'RateLimitTest.mp4']) {
      const j = jobBy(settled, needle); assert.ok(j, 'missing completed job ' + needle); assert.equal(j.Status, 'completed', needle + ': ' + j.Status + ' ' + j.Error); assert.ok(j.TargetPath && fs.existsSync(j.TargetPath), 'missing file ' + needle); assert.equal(j.BytesDone, j.BytesTotal); assert.equal(j.BytesDone, fs.statSync(j.TargetPath).size); assert.ok(!j.Error);
    }
    assert.equal(fs.statSync(jobBy(settled, 'Assrt.Test.Movie.mp4').TargetPath).size, video.length); assert.equal(fs.statSync(jobBy(settled, 'atom-song.mp3').TargetPath).size, audio.length); assert.ok(mock.goodDownurl >= 2, 'download must request a fresh 115 URL; downurl calls=' + mock.goodDownurl);
    const html = jobBy(settled, 'NotMedia.mp4'); assert.equal(html.Status, 'failed'); assert.ok(/html/i.test(html.Error), 'HTML rejection error: ' + html.Error); assert.equal(fs.existsSync(path.join(state.moviesDir, 'NotMedia.mp4')), false);
    const stall = jobBy(settled, 'Stall.mp4'); assert.equal(stall.Status, 'failed'); assert.ok(stall.Error.includes('下载空闲超时') && stall.Error.includes('3 秒'), 'idle timeout error: ' + stall.Error);
    const flaky = jobBy(settled, 'flaky.mp4'); assert.equal(flaky.Status, 'failed'); assert.ok(flaky.Error.includes('HTTP 503'), 'flaky first error: ' + flaky.Error); assert.equal(mock.flaky, 1);
    expect(await post(ADMIN + '/jobs/' + flaky.Id + '/retry'), 200, 'retry failed job');
    const retried = await waitFor(async () => { const s = await snapshot(); const j = s.Jobs.find((x) => x.Id === flaky.Id); return j && j.Status === 'completed' ? j : false; }, 'retried job completes', 15000);
    assert.equal(fs.statSync(retried.TargetPath).size, video.length); assert.ok(mock.flaky >= 2, 'retry should hit the endpoint again');
    expect(await post(ADMIN + '/jobs/' + flaky.Id + '/retry'), 409, 'completed job cannot be retried');
    for (const dir of [state.moviesDir, state.musicDir]) assert.equal(fs.readdirSync(dir).some((n) => n.startsWith('.lumen-') || n.endsWith('.part')), false, 'temporary partial file left behind in ' + dir);
    const rssJob = jobBy(settled, 'Assrt.Test.Movie.mp4'); expect(await del(ADMIN + '/jobs/' + rssJob.Id), 204, 'delete completed job'); assert.ok(fs.existsSync(rssJob.TargetPath), 'deleting history never deletes media');
    const again = await poll(state.rssId); assert.equal(again.Ok, true); assert.equal(again.Queued, 0); assert.equal(again.Skipped, 1, 'deleted job must not be re-downloaded');
    const after = await snapshot(); assert.equal(after.Jobs.some((j) => j.Id === rssJob.Id), false);
  });

  let eligibleCount = 0;
  await test('Assrt queues subtitles, backs off on rate limits, respects traditional hints and returns clean SRT files', async () => {
    const inv = await inventory(); eligibleCount = inv.filter((x) => x.Type === 'Movie' || x.Type === 'Episode').length; assert.equal(eligibleCount, 6, 'expected six downloaded video items, got ' + inv.map((x) => x.Type + ':' + x.Name).join(', '));
    let r = await post(ADMIN + '/subtitles/scan', { provider: 'assrt' }); expect(r, 200, 'queue Assrt'); assert.equal(r.json.Provider, 'assrt'); assert.equal(r.json.Queued, eligibleCount);
    const settled = await waitFor(async () => { const s = await snapshot(); const jobs = s.Subtitles.filter((j) => j.Provider === 'assrt'); if (jobs.length !== eligibleCount) return false; return jobs.every((j) => j.Status !== 'queued' && j.Status !== 'working') ? s : false; }, 'Assrt subtitle jobs to settle', 45000);
    const jobs = settled.Subtitles.filter((j) => j.Provider === 'assrt'); const completed = jobs.filter((j) => j.Status === 'completed'); const missing = jobs.filter((j) => j.Status === 'not_found');
    assert.equal(completed.length, 2, 'Assrt completed: ' + JSON.stringify(jobs.map((j) => [j.Status, j.Language, j.Error]))); assert.equal(missing.length, eligibleCount - 2); assert.equal(jobs.some((j) => j.Status === 'failed'), false, 'Assrt should not hard-fail ordinary misses');
    assert.ok(mock.counts['assrt:ratelimit'] >= 2, 'rate-limited job should be retried automatically');
    const trad = completed.find((j) => j.Language === 'zh-Hant'); assert.ok(trad, 'nested langcht hint should produce zh-Hant'); assert.equal(path.basename(trad.FilePath), 'Assrt.Test.Movie.zh-Hant.srt'); assert.ok(fs.readFileSync(trad.FilePath, 'utf8').includes('繁體字幕'));
    const simp = completed.find((j) => j.Language === 'zh-Hans'); assert.ok(simp); assert.equal(path.basename(simp.FilePath), 'RateLimitTest.zh-Hans.srt'); assert.ok(fs.readFileSync(simp.FilePath, 'utf8').includes('简体字幕'));
    assert.ok(mock.assrtAuths.length >= 4 && mock.assrtAuths.every((h) => h === 'Bearer ' + ASSRT_TOKEN)); assert.ok(mock.assrtDownloadAuths.length === 2 && mock.assrtDownloadAuths.every((h) => h === 'Bearer ' + ASSRT_TOKEN));
    assert.ok(mock.assrtQueries.some((q) => q.includes('Assrt')) && mock.assrtQueries.some((q) => q.includes('RateLimit'))); assert.equal(JSON.stringify(settled).includes(ASSRT_TOKEN), false);
    expect(await post(ADMIN + '/subtitles/' + trad.Id + '/retry'), 409, 'completed subtitle cannot be retried');
    const drop = missing[0]; expect(await del(ADMIN + '/subtitles/' + drop.Id), 204, 'delete terminal subtitle job'); assert.equal((await snapshot()).Subtitles.some((j) => j.Id === drop.Id), false);
    const rescanned = await waitFor(async () => { const items = await inventory(); const withSubs = items.filter((x) => JSON.stringify(x.MediaSources || []).toLowerCase().includes('.zh-')); return withSubs.length >= 2 ? items : false; }, 'rescanned items expose downloaded Chinese subtitle', 10000);
    assert.ok(rescanned.some((x) => JSON.stringify(x.MediaSources || []).includes('zh-Hant') || JSON.stringify(x.MediaSources || []).includes('zh-Hans')));
  });

  await test('OpenSubtitles logs in, searches by item, downloads SRT without credentials on the CDN and is idempotent', async () => {
    let r = await post(ADMIN + '/subtitles/scan', { provider: 'opensubtitles' }); expect(r, 200, 'queue OpenSubtitles'); assert.equal(r.json.Provider, 'opensubtitles'); const queued = r.json.Queued; assert.equal(queued, 4, 'four videos still lack Chinese subtitles');
    const settled = await waitFor(async () => { const s = await snapshot(); const jobs = s.Subtitles.filter((j) => j.Provider === 'opensubtitles'); if (jobs.length !== queued) return false; return jobs.every((j) => j.Status === 'completed' || j.Status === 'failed' || j.Status === 'not_found') ? s : false; }, 'OpenSubtitles jobs to settle', 45000);
    const jobs = settled.Subtitles.filter((j) => j.Provider === 'opensubtitles'); assert.equal(jobs.length, queued); for (const j of jobs) { assert.equal(j.Status, 'completed', j.Error || j.Status); assert.equal(j.Language, 'zh-Hans'); assert.ok(fs.existsSync(j.FilePath)); assert.ok(fs.readFileSync(j.FilePath, 'utf8').includes('开源字幕站提供的简体字幕')); }
    const names = jobs.map((j) => path.basename(j.FilePath)).sort(); assert.deepEqual(names, ['115.Cloud.Movie.zh-Hans.srt', 'Direct.Play.zh-Hans.srt', 'Telegram.Channel.zh-Hans.srt', 'flaky.zh-Hans.srt'].sort());
    assert.ok(mock.counts['os:login'] >= queued); assert.ok(mock.counts['os:search'] >= queued); assert.ok(mock.counts['os:download'] >= queued); assert.ok(mock.counts['os:cdn'] >= queued);
    assert.ok(mock.osLoginHeaders.every((h) => h.apiKey === OS_KEY && h.accept.includes('application/json'))); assert.ok(mock.osSearchHeaders.every((h) => h.apiKey === OS_KEY && h.authorization === 'Bearer ' + OS_JWT)); assert.ok(mock.osDownloadHeaders.every((h) => h.apiKey === OS_KEY && h.authorization === 'Bearer ' + OS_JWT));
    assert.ok(mock.osCdnHeaders.length >= queued && mock.osCdnHeaders.every((h) => h.apiKey === undefined && h.authorization === undefined), 'CDN link download must not receive API credentials'); assert.ok(mock.osQueries.some((q) => q.languages && q.languages.includes('zh-cn') && q.languages.includes('zh-tw')), 'language query: ' + JSON.stringify(mock.osQueries[0]));
    assert.equal(JSON.stringify(settled).includes(OS_KEY), false); assert.equal(JSON.stringify(settled).includes(OS_PASS), false); assert.equal(JSON.stringify(settled).includes(OS_JWT), false);
    r = await post(ADMIN + '/subtitles/scan', { provider: 'opensubtitles' }); expect(r, 200); assert.equal(r.json.Queued, 0, 'completed subtitles are not queued again');
    const first = jobs[0]; expect(await post(ADMIN + '/subtitles/' + first.Id + '/retry'), 409); expect(await del(ADMIN + '/subtitles/' + first.Id), 204); assert.ok(fs.existsSync(first.FilePath), 'removing subtitle history must not delete the SRT file');
  });

  await test('auto-subtitles follow a newly downloaded item without any manual scan', async () => {
    let r = await put(ADMIN + '/settings', { auto_subtitles: true }); expect(r, 200); assert.equal(r.json.Settings.AutoSubtitles, true); assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, true); assert.equal(r.json.Settings.AssrtTokenConfigured, true);
    const src = await createSource('自动入库直链', 'url', { url: MOCK + '/files/AutoSub.NewMovie.mp4', title: 'AutoSub.NewMovie.mp4' }, state.movieLib, true); assert.equal(src.Enabled, true);
    const done = await waitFor(async () => { const s = await snapshot(); const j = s.Jobs.find((x) => x.SourceId === src.Id); return j && j.Status === 'completed' ? j : false; }, 'enabled direct source to poll and download automatically', 25000);
    assert.ok(fs.existsSync(done.TargetPath)); assert.ok(done.TargetPath.endsWith('AutoSub.NewMovie.mp4'));
    const osFile = path.join(state.moviesDir, 'AutoSub.NewMovie.zh-Hans.srt');
    const auto = await waitFor(async () => { const s = await snapshot(); const fresh = s.Subtitles.filter((j) => j.FilePath === osFile || (j.Provider === 'opensubtitles' && j.Status === 'completed' && j.FilePath && j.FilePath.includes('AutoSub.NewMovie'))); if (!fs.existsSync(osFile)) return false; const os = fresh.find((j) => j.Provider === 'opensubtitles' && j.Status === 'completed' && j.FilePath === osFile); if (!os) return false; const related = s.Subtitles.filter((j) => j.ItemId === os.ItemId); return related.every((j) => j.Status !== 'queued' && j.Status !== 'working') ? { os, related } : false; }, 'automatic OpenSubtitles/Assrt jobs for new item', 35000);
    assert.ok(fs.readFileSync(osFile, 'utf8').includes('开源字幕站提供的简体字幕')); assert.equal(auto.os.Language, 'zh-Hans'); assert.ok(auto.related.some((j) => j.Provider === 'assrt' && j.Status === 'not_found'), 'configured Assrt should also auto-query the new item: ' + JSON.stringify(auto.related.map((j) => [j.Provider, j.Status])));
    assert.ok(mock.osQueries.some((q) => (q.query || '').toLowerCase().includes('autosub')), 'OpenSubtitles was queried for the new item');
    r = await put(ADMIN + '/settings', { auto_subtitles: false, clear_opensubtitles: true, clear_assrt: true }); expect(r, 200); assert.equal(r.json.Settings.AutoSubtitles, false); assert.equal(r.json.Settings.OpenSubtitlesApiKeyConfigured, false); assert.equal(r.json.Settings.OpenSubtitlesPasswordConfigured, false); assert.equal(r.json.Settings.OpenSubtitlesUsername, ''); assert.equal(r.json.Settings.OpenSubtitlesApiBase, ''); assert.equal(r.json.Settings.AssrtTokenConfigured, false); assert.equal(r.json.Settings.AssrtApiBase, '');
    const s = await snapshot(); assert.equal(s.Sources.every((x) => !x.Name.startsWith('自动入库直链') || x.Enabled === true), true); for (const secret of [OS_KEY, OS_PASS, ASSRT_TOKEN, TG_TOKEN, TOKEN115]) assert.equal(JSON.stringify(s).includes(secret), false, 'final snapshot leaked ' + secret);
  });
}

async function cleanup() {
  try {
    const s = await snapshot();
    for (const src of s.Sources) if (state.sourceIds.includes(src.Id)) { try { await del(ADMIN + '/sources/' + src.Id); } catch (_) {} }
    for (const j of s.Jobs) if (state.sourceIds.includes(j.SourceId)) { try { await del(ADMIN + '/jobs/' + j.Id); } catch (_) {} }
    for (const j of s.Subtitles) if (j.Status !== 'queued' && j.Status !== 'working') { try { await del(ADMIN + '/subtitles/' + j.Id); } catch (_) {} }
    for (const id of state.libIds) { try { await del(ADMIN + '/libraries/' + id); } catch (_) {} }
    try { await put(ADMIN + '/settings', { auto_subtitles: false, clear_opensubtitles: true, clear_assrt: true }); } catch (_) {}
  } catch (err) { console.log('cleanup warning: ' + String(err && err.message || err)); }
  if (state.root) { try { fs.rmSync(state.root, { recursive: true, force: true }); } catch (_) {} }
  if (mockServer) { try { mockServer.closeAllConnections(); await new Promise((resolve) => mockServer.close(() => resolve())); } catch (_) {} }
}
try { await run(); } catch (err) { failures.push({ name: 'suite setup/teardown', err }); console.log('SUITE ERROR ' + String(err && err.stack || err)); } finally { await cleanup(); }
if (failures.length) { console.log('\n' + passed + ' passed, ' + failures.length + ' failed'); process.exitCode = 1; } else console.log('\n' + passed + ' passed, 0 failed');
