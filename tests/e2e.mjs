#!/usr/bin/env node
// Lumen live protocol E2E. Dependency-free (Node 20+ for fetch/Blob/FormData-free use).
// Usage: LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_ADMIN=admin LUMEN_TEST_PASSWORD=... node tests/e2e.mjs
// The server must contain the fixture library produced by scripts/make_fixtures.py (see docs/TESTING.md).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const BASE = (process.env.LUMEN_TEST_BASE || 'http://127.0.0.1:18096').replace(/\/+$/, '');
const ADMIN_USER = process.env.LUMEN_TEST_ADMIN || 'admin';
const ADMIN_PASSWORD = process.env.LUMEN_TEST_PASSWORD || 'lumen-e2e-pass';
const RUN = 'e2e-' + Date.now().toString(36);
const PASS = 'lumen-pass-' + RUN;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let passed = 0;
const failures = [];
async function test(name, fn) {
  try { await fn(); passed++; console.log('  ok  ' + name); }
  catch (err) { failures.push({ name, err }); console.log('FAIL  ' + name + '\n      ' + String(err && err.message || err).split('\n').join('\n      ')); }
}

function authHeader(deviceId) {
  return 'Emby Client="Lumen E2E", Device="Protocol Tests", DeviceId="' + deviceId + '", Version="1.0.0"';
}

async function req(method, target, options = {}) {
  const headers = Object.assign({}, options.headers || {});
  if (options.token) headers['X-Emby-Token'] = options.token;
  let payload;
  if (options.body !== undefined) { headers['Content-Type'] = 'application/json'; payload = JSON.stringify(options.body); }
  const url = /^https?:\/\//.test(target) ? target : BASE + target;
  const res = await fetch(url, { method, headers, body: payload, redirect: 'manual' });
  const buf = Buffer.from(await res.arrayBuffer());
  const ct = res.headers.get('content-type') || '';
  let json = null;
  if (buf.length && ct.includes('json')) { try { json = JSON.parse(buf.toString('utf8')); } catch (_) {} }
  return { status: res.status, headers: res.headers, buf, text: buf.toString('utf8'), json, url };
}
const get = (p, o = {}) => req('GET', p, o);
const post = (p, body, o = {}) => req('POST', p, Object.assign({ body }, o));
const del = (p, o = {}) => req('DELETE', p, o);
const patch = (p, body, o = {}) => req('PATCH', p, Object.assign({ body }, o));
const put = (p, body, o = {}) => req('PUT', p, Object.assign({ body }, o));

async function login(name, password, deviceId) {
  return post('/emby/Users/AuthenticateByName', { Username: name, Pw: password }, { headers: { 'X-Emby-Authorization': authHeader(deviceId) } });
}

function expectStatus(r, status, label) {
  assert.equal(r.status, status, (label || 'request') + ': expected HTTP ' + status + ', got ' + r.status + ' body=' + r.text.slice(0, 300));
}
function itemsOf(r) { assert.equal(r.status, 200, r.text.slice(0, 200)); return r.json.Items; }
function hasType(items, type) { return items.filter((it) => it.Type === type); }
function playlistUris(text) { return text.split(/\r?\n/).map((s) => s.trim()).filter((s) => s && !s.startsWith('#')); }
function extinfDurations(text) { return Array.from(text.matchAll(/#EXTINF:([0-9.]+)/g)).map((m) => Number(m[1])); }
async function waitPlaylist(url, done, timeoutMs = 25000) {
  const started = Date.now();
  let last = null;
  while (Date.now() - started < timeoutMs) {
    last = await get(url);
    if (last.status === 200 && done(last.text)) return last;
    await sleep(180);
  }
  throw new Error('Timed out waiting for HLS playlist ' + url + ' lastStatus=' + (last && last.status) + ' body=' + (last && last.text.slice(0, 220)));
}

const state = { adminToken: null, adminId: null, userId: null, token: null, sessionId: null, createdUsers: [], createdLibraries: [], tempDirs: [] };

async function run() {
  console.log('Lumen protocol E2E against ' + BASE + ' (run ' + RUN + ')');

  // ---------------------------------------------------------------- public + auth
  await test('health endpoint reports ok without authentication', async () => {
    const r = await get('/health');
    expectStatus(r, 200); assert.equal(r.json.status, 'ok'); assert.equal(r.json.service, 'lumen');
  });

  await test('public system info and user directory need no token', async () => {
    const r = await get('/emby/System/Info/Public'); expectStatus(r, 200);
    assert.equal(r.json.ProductName, 'Lumen'); assert.ok(r.json.Id); assert.ok(r.json.ServerName); assert.ok(r.json.ServerVersion);
    const mixed = await get('/EMBY/system/INFO/public'); expectStatus(mixed, 200); assert.equal(mixed.json.Id, r.json.Id);
    const noPrefix = await get('/System/Info/Public'); expectStatus(noPrefix, 200);
    const u = await get('/emby/Users/Public'); expectStatus(u, 200); assert.ok(Array.isArray(u.json)); assert.ok(u.json.some((x) => x.Name === ADMIN_USER));
    assert.equal(JSON.stringify(u.json).includes('password'), false);
    const ping = await get('/emby/System/Ping'); expectStatus(ping, 200);
  });

  await test('admin login rejects bad credentials and returns the Emby auth envelope', async () => {
    const bad = await login(ADMIN_USER, 'definitely-wrong', RUN + '-bad'); expectStatus(bad, 401);
    const r = await login(ADMIN_USER, ADMIN_PASSWORD, RUN + '-admin'); expectStatus(r, 200, 'admin login');
    assert.ok(r.json.AccessToken && r.json.AccessToken.length >= 32); assert.ok(r.json.ServerId); assert.ok(r.json.SessionInfo.Id);
    assert.equal(r.json.User.Name, ADMIN_USER); assert.equal(r.json.User.Policy.IsAdministrator, true);
    assert.equal(JSON.stringify(r.json).includes('passwordHash'), false);
    state.adminToken = r.json.AccessToken; state.adminId = r.json.User.Id;
    const me = await get('/emby/Users/me', { token: state.adminToken }); expectStatus(me, 200); assert.equal(me.json.Id, state.adminId);
    const info = await get('/emby/System/Info', { token: state.adminToken }); expectStatus(info, 200); assert.equal(info.json.Id, r.json.ServerId);
  });

  await test('protected routes reject missing, malformed and revoked tokens', async () => {
    expectStatus(await get('/emby/Users/' + state.adminId + '/Items'), 401);
    expectStatus(await get('/emby/Users/' + state.adminId + '/Items?api_key=not-a-real-token'), 401);
    expectStatus(await get('/emby/Users/me', { token: '0'.repeat(48) }), 401);
    const second = await post('/emby/Users/' + state.adminId + '/Authenticate', { Pw: ADMIN_PASSWORD }, { headers: { 'X-Emby-Authorization': authHeader(RUN + '-admin-second') } });
    expectStatus(second, 200); assert.ok(second.json.AccessToken); assert.notEqual(second.json.AccessToken, state.adminToken);
    expectStatus(await post('/emby/Sessions/Logout', {}, { token: second.json.AccessToken }), 204);
    expectStatus(await get('/emby/Users/me', { token: second.json.AccessToken }), 401);
    expectStatus(await get('/emby/Users/me', { token: state.adminToken }), 200);
  });

  // ---------------------------------------------------------------- admin creates regular user
  await test('administrator creates a standard user; admin surfaces enforce role', async () => {
    const created = await post('/emby/lumen/admin/users', { name: RUN, password: PASS, is_admin: false }, { token: state.adminToken });
    expectStatus(created, 200, 'create user'); assert.equal(created.json.Name, RUN); assert.equal(created.json.Policy.IsAdministrator, false); assert.equal(created.json.Policy.IsDisabled, false);
    state.userId = created.json.Id; state.createdUsers.push(state.userId);
    const r = await login(RUN, PASS, RUN + '-player'); expectStatus(r, 200, 'regular login');
    state.token = r.json.AccessToken; state.sessionId = r.json.SessionInfo.Id;
    expectStatus(await get('/emby/lumen/admin/overview', { token: state.token }), 403);
    expectStatus(await get('/emby/lumen/admin/users', { token: state.token }), 403);
    expectStatus(await post('/emby/lumen/admin/users', { name: 'intruder', password: '123456' }, { token: state.token }), 403);
    expectStatus(await get('/emby/Users/' + state.adminId + '/Items?Recursive=true', { token: state.token }), 403);
    expectStatus(await get('/emby/Users/' + state.userId + '/Items?Recursive=true&Limit=1', { token: state.token }), 200);
    const viaQuery = await get('/emby/Users/me?api_key=' + encodeURIComponent(state.token)); expectStatus(viaQuery, 200); assert.equal(viaQuery.json.Id, state.userId);
    const viaMediaBrowser = await get('/emby/Users/me', { headers: { 'X-MediaBrowser-Token': state.token } }); expectStatus(viaMediaBrowser, 200);
  });

  await test('admin overview reports real inventory and transcoder state', async () => {
    const r = await get('/emby/lumen/admin/overview', { token: state.adminToken }); expectStatus(r, 200);
    assert.equal(r.json.TotalItems, 10); assert.equal(r.json.ItemCounts.Movie, 2); assert.equal(r.json.ItemCounts.Episode, 2); assert.equal(r.json.ItemCounts.Audio, 2);
    assert.equal(r.json.Transcoding.Enabled, true); assert.equal(r.json.Libraries.length, 3);
    const libs = await get('/emby/lumen/admin/libraries', { token: state.adminToken }); expectStatus(libs, 200); assert.ok(Array.isArray(libs.json)); assert.ok(libs.json.every((l) => Array.isArray(l.Paths) && l.LastScanAt > 0));
  });

  // ---------------------------------------------------------------- browse
  await test('views and recursive library listing use Emby PascalCase envelopes', async () => {
    const v = await get('/emby/Users/' + state.userId + '/Views', { token: state.token }); expectStatus(v, 200);
    assert.equal(v.json.TotalRecordCount, 3); assert.equal(v.json.StartIndex, 0);
    const names = v.json.Items.map((x) => x.Name); for (const n of ['Movies', 'TV Shows', 'Music']) assert.ok(names.includes(n));
    assert.ok(v.json.Items.every((x) => x.Type === 'CollectionFolder'));
    const r = await get('/emby/Users/' + state.userId + '/Items?Recursive=true&Limit=100', { token: state.token }); expectStatus(r, 200);
    assert.equal(r.json.TotalRecordCount, 10); assert.equal(r.json.Items.length, 10); assert.equal(r.json.StartIndex, 0);
    const byName = Object.fromEntries(r.json.Items.map((x) => [x.Name, x]));
    for (const name of ['Lumen Test Movie', '2001 A Space Odyssey', 'Orbital Shift', 'Cold Start', 'Warm Cache', 'Signals', 'Test Artist', '01 - First Light', '02 - Night Signal']) assert.ok(byName[name], 'missing ' + name);
    state.movie = byName['Lumen Test Movie']; state.otherMovie = byName['2001 A Space Odyssey']; state.series = byName['Orbital Shift']; state.ep1 = byName['Cold Start']; state.ep2 = byName['Warm Cache']; state.album = byName['Signals']; state.audio = byName['01 - First Light'];
    for (const it of r.json.Items) { assert.ok(it.Id && it.Type && it.Name); assert.equal(typeof it.Path === 'string' && it.Path.includes('\\\\?\\'), false, 'verbatim path prefix leaked'); assert.equal(it.UserData.ItemId, it.Id); assert.equal(it.UserData.Key, it.Id); }
  });

  await test('NFO metadata, probe facts and external subtitle descriptors are exposed', async () => {
    const m = state.movie;
    assert.equal(m.Type, 'Movie'); assert.equal(m.ProductionYear, 2024); assert.match(m.Overview, /adaptive streaming/); assert.match(m.Overview, /轻量/);
    assert.equal(m.ProviderIds.imdb, 'tt1234567'); assert.equal(m.ProviderIds.tmdb, '987654'); assert.ok(m.Genres.includes('Science Fiction')); assert.ok(m.Genres.includes('Drama'));
    assert.ok(m.People.length >= 3); assert.ok(m.ImageTags.Primary); assert.ok(m.ImageTags.Backdrop); assert.ok(m.BackdropImageTags.length >= 1);
    assert.equal(m.MediaSources.length, 1); const src = m.MediaSources[0]; assert.equal(src.Container, 'mp4'); assert.ok(src.Size > 2000000); assert.ok(src.RunTimeTicks > 0);
    assert.ok(src.MediaStreams.some((s) => s.Type === 'Video' && s.Codec === 'h264' && s.Width === 640 && s.Height === 360 && s.BitRate > 0));
    assert.ok(src.MediaStreams.some((s) => s.Type === 'Audio' && s.Codec === 'aac' && s.Channels === 1 && s.SampleRate === 48000));
    const subs = src.MediaStreams.filter((s) => s.Type === 'Subtitle'); assert.equal(subs.length, 2);
    assert.ok(subs.some((s) => s.Language === 'eng' && s.IsDefault && s.IsTextSubtitleStream && s.DeliveryUrl)); assert.ok(subs.some((s) => s.Language === 'zho' && s.IsForced));
    assert.ok(m.MediaSources[0].Path && !m.MediaSources[0].Path.includes('\\\\?\\'));
    assert.equal(state.ep1.SeriesName, 'Orbital Shift'); assert.equal(state.ep1.IndexNumber, 1); assert.equal(state.ep1.ParentIndexNumber, 1); assert.ok(state.ep1.MediaSources.length === 1);
    assert.equal(state.series.Type, 'Series'); assert.ok(state.series.MediaSources === undefined || state.series.MediaSources === null || state.series.MediaSources.length === 0);
    assert.equal(state.album.Type, 'MusicAlbum'); assert.ok(state.album.AlbumArtists && state.album.AlbumArtists.length >= 1); assert.ok(state.album.MediaSources === undefined || state.album.MediaSources === null || state.album.MediaSources.length === 0);
    assert.equal(state.audio.Type, 'Audio'); assert.equal(state.audio.MediaType, 'Audio'); assert.ok(state.audio.MediaSources.length === 1);
  });

  await test('filters, search, sorting and paging operate on the query engine', async () => {
    const base = '/emby/Users/' + state.userId + '/Items?Recursive=true';
    let r = await get(base + '&IncludeItemTypes=Movie&Limit=50', { token: state.token }); expectStatus(r, 200);
    assert.equal(r.json.TotalRecordCount, 2); assert.ok(r.json.Items.every((x) => x.Type === 'Movie'));
    r = await get(base + '&IncludeItemTypes=Movie&SortBy=ProductionYear&SortOrder=Descending', { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items[0].Name, 'Lumen Test Movie');
    r = await get(base + '&SearchTerm=Orbital', { token: state.token }); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Name === 'Orbital Shift'));
    r = await get(base + '&IncludeItemTypes=Episode&SortBy=IndexNumber&SortOrder=Ascending&Limit=1&StartIndex=1', { token: state.token }); expectStatus(r, 200);
    assert.equal(r.json.TotalRecordCount, 2); assert.equal(r.json.Items.length, 1); assert.equal(r.json.Items[0].Name, 'Warm Cache'); assert.equal(r.json.StartIndex, 1);
    r = await get(base + '&IncludeItemTypes=Movie&Genres=Science%20Fiction', { token: state.token }); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Id === state.movie.Id));
    r = await get(base + '&IncludeItemTypes=Movie&Years=1968', { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items[0].Name, '2001 A Space Odyssey');
    r = await get(base + '&Limit=3&SearchTerm=&ParentId=&IsFavorite=', { token: state.token }); expectStatus(r, 200, 'blank optional query values'); assert.equal(r.json.Items.length, 3);
    r = await get('/emby/Users/' + state.userId + '/Items/Latest?Limit=2', { token: state.token }); expectStatus(r, 200); assert.ok(Array.isArray(r.json)); assert.ok(r.json.length <= 2);
    r = await get('/emby/Search/Hints?SearchTerm=Lumen&UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.ok(r.json.SearchHints.some((x) => x.Id === state.movie.Id)); assert.ok(r.json.TotalRecordCount >= 1);
    r = await get('/emby/Genres?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Name === 'Drama'));
    r = await get('/emby/Years?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Name === '2024'));
    r = await get('/emby/Items/' + state.movie.Id + '/Similar?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.ok(Array.isArray(r.json.Items)); assert.equal(r.json.Items.some((x) => x.Id === state.movie.Id), false);
    r = await get('/emby/Users/' + state.userId + '/Items/' + state.movie.Id, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Id, state.movie.Id);
  });

  await test('series aliases return seasons and ordered episodes', async () => {
    const q = '?UserId=' + state.userId;
    let r = await get('/emby/Shows/' + state.series.Id + '/Seasons' + q, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 1); assert.equal(r.json.Items[0].Type, 'Season'); assert.equal(r.json.Items[0].IndexNumber, 1);
    r = await get('/emby/Shows/' + state.series.Id + '/Episodes' + q, { token: state.token }); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Name), ['Cold Start', 'Warm Cache']);
    const seasonId = r.json.Items[0].ParentId || state.ep1.SeasonId;
    if (seasonId) { r = await get('/emby/Shows/' + state.series.Id + '/Episodes?SeasonId=' + seasonId + '&UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items.length, 2); }
    expectStatus(await get('/emby/Shows/' + state.movie.Id + '/Episodes' + q, { token: state.token }), 400);
    expectStatus(await get('/emby/Shows/does-not-exist/Episodes' + q, { token: state.token }), 404);
    r = await get('/emby/Shows/NextUp' + q, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items[0].Name, 'Cold Start'); assert.equal(r.json.Items.length, 1);
  });

  // ---------------------------------------------------------------- images
  await test('artwork serves real image bytes with validators and fallbacks', async () => {
    let r = await get('/emby/Items/' + state.movie.Id + '/Images/Primary', { token: state.token }); expectStatus(r, 200);
    assert.match(r.headers.get('content-type'), /^image\/jpeg/); assert.ok(r.buf.length > 500); assert.equal(r.buf[0], 0xff); assert.equal(r.buf[1], 0xd8); assert.ok(r.headers.get('etag'));
    const tag = r.headers.get('etag');
    expectStatus(await get('/emby/Items/' + state.movie.Id + '/Images/Primary', { token: state.token, headers: { 'If-None-Match': tag } }), 304);
    r = await get('/emby/Items/' + state.ep1.Id + '/Images/Primary', { token: state.token }); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/); assert.ok(r.buf.length > 500);
    r = await get('/emby/Items/' + state.audio.Id + '/Images/Primary', { token: state.token }); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/); assert.ok(r.buf.length > 300);
    r = await get('/emby/Items/' + state.movie.Id + '/Images/Backdrop/0', { token: state.token }); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/);
    r = await get('/emby/Items/' + state.movie.Id + '/Images/Primary/0/' + encodeURIComponent(tag) + '/jpeg/300/450/1/0', { token: state.token }); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/);
    expectStatus(await get('/emby/Items/' + state.movie.Id + '/Images/Primary?api_key=bad'), 401);
    expectStatus(await get('/emby/Items/' + state.ep2.Id + '/Images/Backdrop', { token: state.token }), 404);
  });

  // ---------------------------------------------------------------- direct play
  await test('direct play supports query-only tokens, Range, HEAD, validators and downloads', async () => {
    const src = state.movie.MediaSources[0]; assert.ok(src.DirectStreamUrl.includes('api_key=')); assert.equal(src.DirectStreamUrl.includes('+' ), false);
    const total = src.Size;
    let r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=0-99' } }); expectStatus(r, 206, 'range first 100'); assert.equal(r.buf.length, 100); assert.equal(r.headers.get('content-range'), 'bytes 0-99/' + total); assert.equal(r.headers.get('accept-ranges'), 'bytes'); assert.match(r.headers.get('content-type'), /^video\/mp4/);
    r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=' + (total - 32) + '-' + (total - 1) } }); expectStatus(r, 206); assert.equal(r.buf.length, 32); assert.equal(r.headers.get('content-range'), 'bytes ' + (total - 32) + '-' + (total - 1) + '/' + total);
    r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=-16' } }); expectStatus(r, 206); assert.equal(r.buf.length, 16);
    r = await req('HEAD', src.DirectStreamUrl); expectStatus(r, 200); assert.equal(r.buf.length, 0); assert.equal(r.headers.get('content-length'), String(total)); assert.equal(r.headers.get('accept-ranges'), 'bytes');
    r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=' + total + '-' } }); expectStatus(r, 416);
    r = await get(src.DirectStreamUrl); expectStatus(r, 200); assert.equal(r.buf.length, total); assert.equal(r.buf[4], 0x66); assert.equal(r.buf[5], 0x74); assert.equal(r.buf[6], 0x79); assert.equal(r.buf[7], 0x70);
    const etag = r.headers.get('etag'); assert.ok(etag); expectStatus(await get(src.DirectStreamUrl, { headers: { 'If-None-Match': etag } }), 304);
    r = await get('/emby/Videos/' + state.movie.Id + '/' + state.movie.Id + '/stream.mp4?api_key=' + encodeURIComponent(state.token), { headers: { Range: 'bytes=10-19' } }); expectStatus(r, 206); assert.equal(r.buf.length, 10);
    r = await get('/emby/Videos/' + state.movie.Id + '/stream.mp4?api_key=bad', { headers: { Range: 'bytes=0-9' } }); expectStatus(r, 401);
    r = await get('/emby/Items/' + state.movie.Id + '/Download', { token: state.token }); expectStatus(r, 200); assert.equal(r.buf.length, total); assert.match(r.headers.get('content-disposition') || '', /attachment/i);
    r = await get('/emby/Audio/' + state.audio.Id + '/stream.mp3', { token: state.token, headers: { Range: 'bytes=0-255' } }); expectStatus(r, 206); assert.equal(r.buf.length, 256); assert.match(r.headers.get('content-type'), /^audio\/(mpeg|mp3)/);
    expectStatus(await get('/emby/Videos/not-a-real-id/stream.mp4?api_key=' + encodeURIComponent(state.token)), 404);
  });

  await test('external subtitles convert to WebVTT, honour offsets and report converted lengths', async () => {
    const subs = state.movie.MediaSources[0].MediaStreams.filter((s) => s.Type === 'Subtitle'); const en = subs.find((s) => s.Language === 'eng'); const zh = subs.find((s) => s.Language === 'zho');
    assert.ok(en.DeliveryUrl.includes('api_key=')); assert.ok(en.DeliveryUrl.includes('Stream.srt'));
    let r = await get(en.DeliveryUrl); expectStatus(r, 200, 'english srt'); assert.match(r.headers.get('content-type'), /application\/x-subrip/); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.ok(r.buf.length > 50); assert.match(r.text, /Hello from Lumen/);
    r = await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt')); expectStatus(r, 200, 'english vtt'); assert.match(r.headers.get('content-type'), /text\/vtt/); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.ok(r.text.startsWith('WEBVTT')); assert.match(r.text, /00:00:00\.500 --> 00:00:03\.000/);
    r = await get(en.DeliveryUrl + '&StartPositionTicks=2000000'); expectStatus(r, 200, 'shifted srt'); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.match(r.text, /00:00:00,300 --> 00:00:02,800/); assert.match(r.text, /00:00:03,800 --> 00:00:07,050/);
    r = await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt') + '&StartPositionTicks=2000000'); expectStatus(r, 200, 'shifted vtt'); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.match(r.text, /00:00:00\.300 --> 00:00:02\.800/); assert.match(r.text, /00:00:03\.800 --> 00:00:07\.050/);
    r = await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt') + '&StartPositionTicks=100000000'); expectStatus(r, 200, 'offset past first cues clamps at zero'); assert.match(r.text, /00:00:00\.000 --> 00:00:00\.000/);
    r = await req('HEAD', en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt')); expectStatus(r, 200); assert.equal(r.buf.length, 0); assert.ok(Number(r.headers.get('content-length')) > 0);
    r = await get(zh.DeliveryUrl); expectStatus(r, 200, 'chinese srt'); assert.ok(r.buf.length > 20); assert.match(r.text, /[\u4e00-\u9fff]/);
    expectStatus(await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.ass')), 400, 'SRT-to-ASS conversion is intentionally unsupported');
    expectStatus(await get('/emby/Videos/' + state.movie.Id + '/' + state.movie.Id + '/Subtitles/999/Stream.srt?api_key=' + encodeURIComponent(state.token)), 404);
  });

  // ---------------------------------------------------------------- playback negotiation + HLS
  await test('PlaybackInfo negotiates direct play and per-request transcoding parameters', async () => {
    let r = await get('/emby/Items/' + state.movie.Id + '/PlaybackInfo?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200);
    assert.ok(r.json.PlaySessionId); assert.equal(r.json.ErrorCode, null); const s = r.json.MediaSources[0];
    assert.equal(s.SupportsDirectPlay, true); assert.equal(s.SupportsDirectStream, true); assert.equal(s.SupportsTranscoding, true); assert.ok(s.TranscodingUrl.includes('/master.m3u8')); assert.ok(s.DirectStreamUrl.includes('/stream.mp4'));
    assert.equal(s.DefaultAudioStreamIndex, 1); assert.equal(s.MediaStreams.filter((x) => x.Type === 'Audio').length, 1);
    r = await post('/emby/Items/' + state.movie.Id + '/PlaybackInfo?UserId=' + state.userId, { DeviceId: RUN + '-tv', PlaySessionId: 'session-' + RUN, MaxStreamingBitrate: 2500000, AudioStreamIndex: 1, StartTimeTicks: 50000000, EnableTranscoding: true }, { token: state.token }); expectStatus(r, 200, 'post playbackinfo');
    assert.equal(r.json.PlaySessionId, 'session-' + RUN); const t = r.json.MediaSources[0].TranscodingUrl;
    const tq = new URL(t, BASE).searchParams; assert.equal(tq.get('MaxStreamingBitrate'), '2500000'); assert.equal(tq.get('StartTimeTicks'), '50000000'); assert.equal(tq.get('PlaySessionId'), 'session-' + RUN); assert.equal(tq.get('api_key'), state.token); assert.equal(tq.get('DeviceId'), RUN + '-tv');
    r = await post('/emby/Items/' + state.movie.Id + '/PlaybackInfo?UserId=' + state.userId, { EnableTranscoding: false }, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.MediaSources[0].SupportsTranscoding, false); assert.equal(r.json.MediaSources[0].TranscodingUrl, undefined);
    r = await get('/emby/Items/' + state.audio.Id + '/PlaybackInfo?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.ok(r.json.MediaSources[0].DirectStreamUrl.includes('/Audio/')); assert.equal(r.json.MediaSources[0].SupportsTranscoding, false);
    expectStatus(await get('/emby/Items/' + state.series.Id + '/PlaybackInfo?UserId=' + state.userId, { token: state.token }), 404);
  });

  await test('HLS master, media playlist and real transcoded MPEG-TS segments work with query-only auth', async () => {
    const master = '/emby/Videos/' + state.movie.Id + '/master.m3u8?MediaSourceId=' + state.movie.Id + '&MaxStreamingBitrate=1200000&AudioStreamIndex=1&api_key=' + encodeURIComponent(state.token);
    let r = await get(master); expectStatus(r, 200, 'master'); assert.match(r.headers.get('content-type'), /mpegurl/); assert.ok(r.text.startsWith('#EXTM3U')); assert.match(r.text, /BANDWIDTH=1200000/); assert.match(r.text, /RESOLUTION=640x360/); assert.match(r.text, /CODECS="avc1\.640029,mp4a\.40\.2"/);
    const variant = playlistUris(r.text)[0]; assert.ok(variant.startsWith('main.m3u8?hls_job_id=')); assert.ok(variant.includes('api_key=' + state.token));
    const variantUrl = new URL(variant, BASE + master).toString(); state.hlsVariantA = variantUrl;
    const main = await waitPlaylist(variantUrl, (text) => text.includes('#EXT-X-ENDLIST') && extinfDurations(text).length > 0); assert.match(main.headers.get('content-type'), /mpegurl/);
    const durations = extinfDurations(main.text); const total = durations.reduce((a, b) => a + b, 0); assert.ok(total > 10 && total < 14, 'full transcode duration ' + total);
    const segs = playlistUris(main.text); assert.ok(segs.length >= 2); assert.ok(segs.every((s) => s.startsWith('hls/') && s.includes('api_key=' + state.token)));
    r = await get(new URL(segs[0], variantUrl).toString()); expectStatus(r, 200, 'first segment'); assert.equal(r.headers.get('content-type'), 'video/mp2t'); assert.ok(r.buf.length > 1000); assert.equal(r.buf[0], 0x47); assert.equal(r.buf.length % 188, 0, 'MPEG-TS packets are 188 bytes'); assert.equal(Number(r.headers.get('content-length')), r.buf.length);
    const head = await req('HEAD', new URL(segs[0], variantUrl).toString()); expectStatus(head, 200); assert.equal(head.buf.length, 0); assert.equal(head.headers.get('content-type'), 'video/mp2t');
    state.hlsJobA = new URL(variantUrl).searchParams.get('hls_job_id'); assert.match(state.hlsJobA, /^[a-f0-9]{32}$/);
  });

  await test('HLS resume seeks input and a third job recycles the least-recently-used finished slot', async () => {
    const master = '/emby/Videos/' + state.movie.Id + '/master.m3u8?MaxStreamingBitrate=1200000&AudioStreamIndex=1&StartTimeTicks=50000000&api_key=' + encodeURIComponent(state.token);
    let r = await get(master); expectStatus(r, 200, 'resume master'); const variantB = new URL(playlistUris(r.text)[0], BASE + master).toString(); assert.notEqual(variantB, state.hlsVariantA);
    const mainB = await waitPlaylist(variantB, (text) => text.includes('#EXT-X-ENDLIST') && extinfDurations(text).length > 0); const sumB = extinfDurations(mainB.text).reduce((a, b) => a + b, 0); assert.ok(sumB > 3 && sumB < 9.5, 'resumed duration should be shorter than the 12s source, got ' + sumB);
    // A new, distinct rendition recycles A (the least recently used finished job), not B.
    const masterC = '/emby/Videos/' + state.movie.Id + '/master.m3u8?MaxStreamingBitrate=1500000&AudioStreamIndex=1&api_key=' + encodeURIComponent(state.token);
    r = await get(masterC); expectStatus(r, 200, 'third job'); assert.match(r.text, /BANDWIDTH=1500000/); const variantC = new URL(playlistUris(r.text)[0], BASE + masterC).toString();
    await waitPlaylist(variantC, (text) => text.includes('#EXT-X-ENDLIST'));
    expectStatus(await get(state.hlsVariantA), 404, 'recycled job must no longer be addressable');
    expectStatus(await get(variantB), 200, 'more recently used finished job remains addressable');
    expectStatus(await get('/emby/Videos/' + state.otherMovie.Id + '/main.m3u8?hls_job_id=' + new URL(variantC).searchParams.get('hls_job_id') + '&api_key=' + encodeURIComponent(state.token)), 404, 'job is bound to its item');
    expectStatus(await get('/emby/Videos/' + state.movie.Id + '/hls/' + new URL(variantC).searchParams.get('hls_job_id') + '/..%2Flumen.db?api_key=' + encodeURIComponent(state.token)), 404);
    expectStatus(await get('/emby/Audio/' + state.audio.Id + '/master.m3u8?api_key=' + encodeURIComponent(state.token)), 404, 'HLS master is a video-only surface');
  });

  // ---------------------------------------------------------------- watch state
  await test('favorites and played flags persist through canonical and alias methods', async () => {
    const fav = '/emby/Users/' + state.userId + '/FavoriteItems/' + state.movie.Id;
    let r = await post(fav, undefined, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.IsFavorite, true); assert.equal(r.json.ItemId, state.movie.Id);
    r = await get('/emby/Users/' + state.userId + '/Items?Recursive=true&Filters=IsFavorite', { token: state.token }); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Id), [state.movie.Id]); assert.equal(r.json.Items[0].UserData.IsFavorite, true);
    r = await post(fav + '/Delete', undefined, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.IsFavorite, false);
    expectStatus(await post(fav, undefined, { token: state.token }), 200); r = await del(fav, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.IsFavorite, false); assert.equal((await get(fav.replace('FavoriteItems', 'Items') + '/UserData', { token: state.token })).json.IsFavorite, false);
    const played = '/emby/Users/' + state.userId + '/PlayedItems/' + state.otherMovie.Id;
    r = await post(played, undefined, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Played, true); assert.equal(r.json.PlayCount, 1); assert.equal(r.json.PlaybackPositionTicks, state.otherMovie.RunTimeTicks);
    r = await get('/emby/Users/' + state.userId + '/Items?Recursive=true&Filters=IsPlayed', { token: state.token }); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Id), [state.otherMovie.Id]);
    r = await post(played + '/Delete', undefined, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Played, false); assert.equal(r.json.PlayCount, 0); assert.equal(r.json.PlaybackPositionTicks, 0);
    r = await post('/emby/Users/' + state.userId + '/Items/' + state.otherMovie.Id + '/Rating?Likes=true', undefined, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Rating, 5); assert.equal(r.json.ItemId, state.otherMovie.Id);
  });

  await test('playback check-ins update Resume, Played and live Sessions state', async () => {
    const movie = state.movie; const ticks = 120000000;
    expectStatus(await post('/emby/Sessions/Playing', { ItemId: movie.Id, MediaSourceId: movie.Id, PositionTicks: ticks, PlayMethod: 'DirectPlay', CanSeek: true }, { token: state.token }), 204);
    let r = await get('/emby/Users/' + state.userId + '/Items/' + movie.Id + '/UserData', { token: state.token }); expectStatus(r, 200); assert.equal(r.json.PlaybackPositionTicks, ticks); assert.equal(r.json.Played, false); assert.equal(r.json.PlayCount, 0); assert.ok(r.json.LastPlayedDate);
    let s = (await get('/emby/Sessions', { token: state.token })).json.find((x) => x.Id === state.sessionId); assert.ok(s, 'current session listed'); assert.equal(s.PlayState.PositionTicks, ticks); assert.equal(s.PlayState.PlayMethod, 'DirectPlay'); assert.equal(s.PlayState.IsPaused, false);
    r = await get('/emby/Users/' + state.userId + '/Items/Resume', { token: state.token }); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Id), [movie.Id]); assert.equal(r.json.Items[0].UserData.PlaybackPositionTicks, ticks);
    expectStatus(await post('/emby/Sessions/Playing/Progress', { ItemId: movie.Id, PositionTicks: ticks + 30000000, IsPaused: true, EventName: 'Pause' }, { token: state.token }), 204);
    r = await get('/emby/Users/' + state.userId + '/Items/' + movie.Id + '/UserData', { token: state.token }); assert.equal(r.json.PlaybackPositionTicks, ticks + 30000000); assert.equal(r.json.Played, false);
    s = (await get('/emby/Sessions', { token: state.token })).json.find((x) => x.Id === state.sessionId); assert.equal(s.PlayState.IsPaused, true); assert.equal(s.PlayState.PositionTicks, ticks + 30000000); assert.equal(s.PlayState.EventName, 'Pause');
    expectStatus(await post('/emby/Sessions/Playing/Ping', {}, { token: state.token }), 204);
    expectStatus(await post('/emby/Sessions/Playing/Stopped', { ItemId: movie.Id, PositionTicks: ticks + 40000000 }, { token: state.token }), 204);
    r = await get('/emby/Users/' + state.userId + '/Items/' + movie.Id + '/UserData', { token: state.token }); assert.equal(r.json.PlaybackPositionTicks, ticks + 40000000); assert.equal(r.json.Played, false);
    s = (await get('/emby/Sessions', { token: state.token })).json.find((x) => x.Id === state.sessionId); assert.equal(s.PlayState.PositionTicks, 0); assert.equal(s.PlayState.IsPaused, false);
    // Crossing 90% marks the item watched and removes it from Resume.
    expectStatus(await post('/emby/Sessions/Playing/Progress', { ItemId: movie.Id, PositionTicks: Math.floor(movie.RunTimeTicks * 0.95), IsPaused: false }, { token: state.token }), 204);
    r = await get('/emby/Users/' + state.userId + '/Items/' + movie.Id + '/UserData', { token: state.token }); assert.equal(r.json.Played, true); assert.equal(r.json.PlayCount, 1);
    r = await get('/emby/Users/' + state.userId + '/Items/Resume', { token: state.token }); assert.equal(r.json.Items.some((x) => x.Id === movie.Id), false);
    expectStatus(await post('/emby/Sessions/Playing/Stopped', { ItemId: movie.Id }, { token: state.token }), 204);
    expectStatus(await post('/emby/Sessions/Playing', {}, { token: state.token }), 400);
    expectStatus(await post('/emby/Sessions/Playing', { ItemId: 'missing-item' }, { token: state.token }), 404);
  });

  await test('NextUp advances after the first episode is watched; explicit UserData writes round-trip', async () => {
    let r = await post('/emby/Users/' + state.userId + '/PlayedItems/' + state.ep1.Id, undefined, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Played, true);
    r = await get('/emby/Shows/NextUp?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Id), [state.ep2.Id]);
    r = await get('/emby/Shows/' + state.series.Id + '/NextUp?UserId=' + state.userId, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items[0].Id, state.ep2.Id);
    r = await get('/emby/Users/' + state.userId + '/Items/Resume?IncludeItemTypes=Episode', { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items.length, 0);
    r = await post('/emby/Users/' + state.userId + '/Items/' + state.ep2.Id + '/UserData', { Played: true, PlaybackPositionTicks: 0, IsFavorite: true }, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Played, true); assert.equal(r.json.IsFavorite, true); assert.equal(r.json.PlaybackPositionTicks, 0);
    r = await post('/emby/Users/' + state.userId + '/Items/' + state.ep2.Id + '/UserData', { Played: false, IsFavorite: false }, { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Played, false); assert.equal(r.json.IsFavorite, false); assert.equal(r.json.PlayCount, 0);
    r = await get('/emby/Users/' + state.userId + '/Items/Resume', { token: state.token }); expectStatus(r, 200); assert.equal(r.json.Items.some((x) => x.Id === state.movie.Id), false, 'watched movie must not resume');
  });

  // ---------------------------------------------------------------- admin CRUD
  await test('library CRUD validates paths, scans copied media and removes only the index', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'lumen-e2e-lib-')); state.tempDirs.push(dir);
    const copied = path.join(dir, 'Another Copy (2025).mp4'); fs.copyFileSync(state.movie.Path, copied);
    expectStatus(await post('/emby/lumen/admin/libraries', { name: 'Bad Path', collection_type: 'movies', paths: [path.join(dir, 'missing')] }, { token: state.adminToken }), 400);
    expectStatus(await post('/emby/lumen/admin/libraries', { name: '', collection_type: 'movies', paths: [dir] }, { token: state.adminToken }), 400);
    let r = await post('/emby/lumen/admin/libraries', { name: 'Temporary Library', collection_type: 'movies', paths: [dir] }, { token: state.adminToken }); expectStatus(r, 200, 'create library'); const libId = r.json.Id; state.createdLibraries.push(libId); assert.deepEqual(r.json.Paths, [dir]);
    r = await post('/emby/lumen/admin/libraries/' + libId + '/Scan', undefined, { token: state.adminToken }); expectStatus(r, 200, 'scan library'); assert.equal(r.json.item_count, 1); assert.equal(r.json.media_files, 1); assert.equal(r.json.removed_count, 0);
    r = await get('/emby/Users/' + state.userId + '/Items?Recursive=true&SearchTerm=Another%20Copy', { token: state.token }); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 1); assert.equal(r.json.Items[0].ProductionYear, 2025); assert.ok(r.json.Items[0].Id);
    r = await put('/emby/lumen/admin/libraries/' + libId, { name: 'Temporary Library Renamed', paths: [dir] }, { token: state.adminToken }); expectStatus(r, 200); assert.equal(r.json.Name, 'Temporary Library Renamed'); assert.equal(r.json.CollectionType, 'movies');
    expectStatus(await get('/emby/Users/' + state.userId + '/Items?Recursive=true&ParentId=' + libId, { token: state.token }), 200);
    r = await del('/emby/lumen/admin/libraries/' + libId, { token: state.adminToken }); expectStatus(r, 204); state.createdLibraries = state.createdLibraries.filter((x) => x !== libId);
    r = await get('/emby/Users/' + state.userId + '/Items?Recursive=true&SearchTerm=Another%20Copy', { token: state.token }); assert.equal(r.json.TotalRecordCount, 0); assert.ok(fs.existsSync(copied), 'deleting a library must never delete source media');
    expectStatus(await post('/emby/lumen/admin/libraries/' + libId + '/Scan', undefined, { token: state.adminToken }), 404);
    expectStatus(await get('/emby/Users/' + state.userId + '/Views', { token: state.token }).then((x) => { assert.equal(x.json.TotalRecordCount, 3); return x; }), 200);
  });

  await test('user lifecycle: password change, disable, re-enable, role update and revocation', async () => {
    const name = RUN + '-crud'; let r = await post('/emby/lumen/admin/users', { name, password: PASS, is_admin: false }, { token: state.adminToken }); expectStatus(r, 200); const id = r.json.Id; state.createdUsers.push(id);
    expectStatus(await post('/emby/lumen/admin/users', { name, password: PASS }, { token: state.adminToken }), 409);
    expectStatus(await post('/emby/lumen/admin/users', { name: name + '-short', password: '123' }, { token: state.adminToken }), 400);
    let session = await login(name, PASS, RUN + '-crud-a'); expectStatus(session, 200); const oldToken = session.json.AccessToken;
    r = await patch('/emby/lumen/admin/users/' + id, { password: PASS + '-new' }, { token: state.adminToken }); expectStatus(r, 200);
    expectStatus(await get('/emby/Users/me', { token: oldToken }), 401);
    expectStatus(await login(name, PASS, RUN + '-crud-b'), 401); session = await login(name, PASS + '-new', RUN + '-crud-b'); expectStatus(session, 200, 'new password login'); const newToken = session.json.AccessToken;
    r = await patch('/emby/lumen/admin/users/' + id, { enabled: false }, { token: state.adminToken }); expectStatus(r, 200); assert.equal(r.json.Policy.IsDisabled, true);
    expectStatus(await get('/emby/Users/me', { token: newToken }), 401); expectStatus(await login(name, PASS + '-new', RUN + '-crud-c'), 401);
    r = await patch('/emby/lumen/admin/users/' + id, { enabled: true, is_admin: true }, { token: state.adminToken }); expectStatus(r, 200); assert.equal(r.json.Policy.IsDisabled, false); assert.equal(r.json.Policy.IsAdministrator, true);
    session = await login(name, PASS + '-new', RUN + '-crud-d'); expectStatus(session, 200); const adminToken2 = session.json.AccessToken;
    r = await get('/emby/lumen/admin/overview', { token: adminToken2 }); expectStatus(r, 200, 'promoted user can administer');
    expectStatus(await post('/emby/lumen/admin/password', { current_password: 'wrong', new_password: PASS + '-x' }, { token: adminToken2 }), 400);
    expectStatus(await post('/emby/lumen/admin/password', { current_password: PASS + '-new', new_password: PASS + '-final' }, { token: adminToken2 }), 204);
    expectStatus(await get('/emby/Users/me', { token: adminToken2 }), 200, 'current session survives own password change');
    expectStatus(await login(name, PASS + '-new', RUN + '-crud-e'), 401); session = await login(name, PASS + '-final', RUN + '-crud-e'); expectStatus(session, 200, 'final password works'); const finalToken = session.json.AccessToken;
    expectStatus(await del('/emby/lumen/admin/users/' + id, { token: state.adminToken }), 204); state.createdUsers = state.createdUsers.filter((x) => x !== id);
    expectStatus(await get('/emby/Users/me', { token: finalToken }), 401); expectStatus(await login(name, PASS + '-final', RUN + '-crud-f'), 401);
    expectStatus(await del('/emby/lumen/admin/users/' + state.adminId, { token: state.adminToken }), 400, 'admin cannot delete self');
    expectStatus(await patch('/emby/lumen/admin/users/' + state.adminId, { enabled: false }, { token: state.adminToken }), 400, 'admin cannot disable self');
    expectStatus(await patch('/emby/lumen/admin/users/' + state.adminId, { is_admin: false }, { token: state.adminToken }), 400, 'last admin cannot be demoted');
  });

  await test('library refresh is accepted asynchronously and web assets are embedded', async () => {
    expectStatus(await post('/emby/Library/Refresh', undefined, { token: state.adminToken }), 204);
    expectStatus(await post('/emby/Library/Refresh', undefined, { token: state.token }), 403);
    let r = await get('/'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /text\/html/); assert.match(r.text, /Lumen/);
    r = await get('/web/app.js'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /javascript/); assert.ok(r.buf.length > 50000);
    r = await get('/web/app.css'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /text\/css/); assert.ok(r.buf.length > 20000);
    r = await get('/web/manifest.json'); expectStatus(r, 200); assert.equal(r.json.name, 'Lumen'); assert.equal(r.json.display, 'standalone');
    r = await get('/favicon.ico'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /svg/);
    r = await get('/definitely-not-a-route', { token: state.token }); expectStatus(r, 404); assert.ok(r.json.error);
  });
}

try {
  await run();
} catch (err) {
  failures.push({ name: 'fatal setup', err });
  console.error('FATAL ' + (err && err.stack || err));
} finally {
  if (state.adminToken) {
    for (const id of state.createdLibraries) { try { await del('/emby/lumen/admin/libraries/' + id, { token: state.adminToken }); } catch (_) {} }
    for (const id of state.createdUsers) { try { await del('/emby/lumen/admin/users/' + id, { token: state.adminToken }); } catch (_) {} }
    try { await post('/emby/Sessions/Logout', {}, { token: state.adminToken }); } catch (_) {}
  }
  for (const dir of state.tempDirs) { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} }
}
console.log('\n' + passed + ' passed, ' + failures.length + ' failed');
if (failures.length) { for (const f of failures) console.log('\n--- ' + f.name + ' ---\n' + (f.err && f.err.stack || f.err)); process.exitCode = 1; }