#!/usr/bin/env node
// Lumen v0.4 live protocol E2E (legacy Emby regression). Dependency-free (Node 20+). No credentials are needed: LAN-open is the product contract.
// Usage: LUMEN_TEST_BASE=http://127.0.0.1:18096 LUMEN_TEST_MEDIA=/path/to/generated/media node tests/e2e.mjs
// Fixtures: scripts/make_fixtures.py. The suite creates its own temporary libraries and removes only their index entries.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const BASE = (process.env.LUMEN_TEST_BASE || 'http://127.0.0.1:18096').replace(/\/+$/, '');
const MEDIA = path.resolve(process.env.LUMEN_TEST_MEDIA || 'fixtures/generated/media');
const RUN = 'e2e-' + Date.now().toString(36);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
let passed = 0;
const failures = [];
async function test(name, fn) {
  try { await fn(); passed++; console.log('  ok  ' + name); }
  catch (err) { failures.push({ name, err }); console.log('FAIL  ' + name + '\n      ' + String(err && err.message || err).split('\n').join('\n      ')); }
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
const put = (p, body, o = {}) => req('PUT', p, Object.assign({ body }, o));
function expectStatus(r, status, label) { assert.equal(r.status, status, (label || 'request') + ': expected HTTP ' + status + ', got ' + r.status + ' body=' + r.text.slice(0, 300)); }
const state = { libIds: [], tempDirs: [], loginToken: null, sessionId: null };
async function waitFor(fn, label, timeoutMs = 15000) {
  const start = Date.now(); let last;
  while (Date.now() - start < timeoutMs) { try { last = await fn(); if (last) return last; } catch (e) { last = e.message; } await sleep(180); }
  throw new Error('Timed out waiting for ' + label + '; last=' + JSON.stringify(last));
}
function pickItems() {
  const by = Object.fromEntries(state.allItems.map((x) => [x.Name, x]));
  state.movie = by['Lumen Test Movie']; state.otherMovie = by['2001 A Space Odyssey']; state.series = by['Orbital Shift'];
  state.season = by['Season 1']; state.ep1 = by['Cold Start']; state.ep2 = by['Warm Cache']; state.album = by['Signals']; state.artist = by['Test Artist']; state.audio = by['01 - First Light']; state.audio2 = by['02 - Night Signal'];
  for (const k of ['movie','otherMovie','series','season','ep1','ep2','album','artist','audio','audio2']) assert.ok(state[k], 'missing fixture item ' + k);
}

async function run() {
  console.log('Lumen v0.4 protocol E2E against ' + BASE + ' (run ' + RUN + ')');
  for (const sub of ['Movies', 'TV', 'Music']) assert.ok(fs.existsSync(path.join(MEDIA, sub)), 'Missing fixture directory ' + path.join(MEDIA, sub) + '. Run scripts/make_fixtures.py.');
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'lumen-e2e-')); state.tempDirs.push(tempRoot);
  for (const sub of ['Movies', 'TV', 'Music']) fs.cpSync(path.join(MEDIA, sub), path.join(tempRoot, sub), { recursive: true });
  const before = (await get('/lumen/admin/overview')).json; assert.ok(before && before.TotalItems !== undefined);
  for (const [type, label] of [['movies', 'Movies'], ['tvshows', 'TV'], ['music', 'Music']]) {
    const r = await post('/lumen/admin/libraries', { name: 'E2E ' + label + ' ' + RUN, collection_type: type, paths: [path.join(tempRoot, label)] });
    expectStatus(r, 200, 'create library ' + type); state.libIds.push(r.json.Id);
  }
  await waitFor(async () => { const o = (await get('/lumen/admin/overview')).json; return o.TotalItems >= before.TotalItems + 10 && state.libIds.every((id) => { const l = o.Libraries.find((x) => x.Id === id); return l && l.LastScanAt; }) && o; }, 'native scan of ten fixture items');

  await test('LAN-open public system endpoints and local identity need no login', async () => {
    let r = await get('/health'); expectStatus(r, 200); assert.equal(r.json.status, 'ok'); assert.equal(r.json.service, 'lumen');
    r = await get('/emby/System/Info/Public'); expectStatus(r, 200); assert.equal(r.json.ProductName, 'Lumen'); assert.ok(r.json.Id); assert.ok(r.json.ServerName); assert.ok(r.json.ServerVersion);
    assert.equal(r.json.StartupWizardCompleted, true);
    const mixed = await get('/EMBY/system/INFO/public'); expectStatus(mixed, 200); assert.equal(mixed.json.Id, r.json.Id);
    expectStatus(await get('/System/Info/Public'), 200);
    r = await get('/emby/System/Info'); expectStatus(r, 200); assert.equal(r.json.Id, mixed.json.Id);
    r = await get('/emby/Users/Public'); expectStatus(r, 200); assert.ok(Array.isArray(r.json)); assert.equal(r.json.length, 1); assert.equal(r.json[0].Id, before.LocalUser.Id); assert.equal(r.json[0].Name, before.LocalUser.Name); assert.equal(r.json[0].HasPassword, false);
    assert.equal(JSON.stringify(r.json).toLowerCase().includes('passwordhash'), false);
    r = await get('/emby/Users/me'); expectStatus(r, 200); assert.equal(r.json.Id, before.LocalUser.Id); assert.equal(r.json.Policy.IsAdministrator, true);
    r = await get('/emby/Users/' + before.LocalUser.Id + '/Items?Recursive=true&Limit=1'); expectStatus(r, 200); assert.equal(r.json.Items.length, 1);
    expectStatus(await get('/emby/System/Ping'), 200);
  });

  await test('compatibility login issues a real Emby token without gating LAN access', async () => {
    const headers = { 'X-Emby-Authorization': 'Emby Client="Lumen E2E", Device="Protocol Tests", DeviceId="' + RUN + '-client", Version="1.0.0"' };
    let r = await post('/emby/Users/AuthenticateByName', { Username: 'ignored', Pw: 'ignored' }, { headers }); expectStatus(r, 200, 'compat login');
    assert.ok(r.json.AccessToken && r.json.AccessToken.length >= 32); assert.equal(r.json.User.Id, before.LocalUser.Id); assert.equal(r.json.User.Policy.IsAdministrator, true); assert.ok(r.json.SessionInfo.Id); assert.equal(r.json.SessionInfo.DeviceId, RUN + '-client');
    state.loginToken = r.json.AccessToken; state.sessionId = r.json.SessionInfo.Id;
    assert.equal(JSON.stringify(r.json).includes('passwordHash'), false);
    r = await get('/emby/Users/me?api_key=' + encodeURIComponent(state.loginToken)); expectStatus(r, 200); assert.equal(r.json.Id, before.LocalUser.Id);
    r = await get('/emby/Sessions', { token: state.loginToken }); expectStatus(r, 200); assert.ok(Array.isArray(r.json)); assert.ok(r.json.some((x) => x.Id === state.sessionId));
    expectStatus(await post('/emby/Sessions/Logout', {}, { token: state.loginToken }), 204);
    r = await get('/emby/Sessions', { token: state.loginToken }); expectStatus(r, 200); assert.equal(r.json.some((x) => x.Id === state.sessionId), false, 'logout revokes the token');
    r = await get('/emby/Users/me'); expectStatus(r, 200, 'LAN access continues without a token'); assert.equal(r.json.Id, before.LocalUser.Id);
  });

  await test('overview exposes v0.4 native probing, direct-only playback and LAN-open administration', async () => {
    const r = await get('/lumen/admin/overview'); expectStatus(r, 200);
    assert.match(r.json.Version, /^0\.5\./); assert.equal(r.json.Access.Mode, 'lan-open'); assert.equal(r.json.Access.LoginRequired, false); assert.equal(r.json.LocalUser.Name, before.LocalUser.Name);
    assert.equal(r.json.Transcoding.Enabled, false); assert.equal(r.json.MetadataProbe.Native, true); assert.equal(r.json.MetadataProbe.Ffprobe, null);
    assert.ok(r.json.TotalItems >= before.TotalItems + 10); for (const k of ['Movie','Episode','Audio','Series','Season','MusicAlbum','MusicArtist']) assert.ok(r.json.ItemCounts[k] >= 1, 'missing type ' + k);
    const libs = (await get('/lumen/admin/libraries')).json; assert.ok(Array.isArray(libs)); for (const id of state.libIds) assert.ok(libs.some((l) => l.Id === id && Array.isArray(l.Paths) && l.LastScanAt > 0));
    const auto = await get('/lumen/admin/automation'); expectStatus(auto, 200); for (const k of ['Sources','Jobs','Subtitles','Settings','Counts']) assert.ok(auto.json[k], 'automation snapshot missing ' + k);
  });

  await test('embedded interface is Chinese-only and needs no account', async () => {
    let r = await get('/'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /text\/html/); assert.match(r.text, /<html lang="zh-CN">/); assert.ok(r.text.includes('Lumen 媒体中心')); assert.ok(r.text.includes('免登录')); assert.ok(r.text.includes('自动化与设置')); assert.equal(r.text.includes('id="login-password"'), false); assert.equal(r.text.includes('login-view'), false);
    r = await get('/web/app.js'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /javascript/); assert.ok(r.buf.length > 40000); assert.ok(r.text.includes('媒体库')); assert.ok(r.text.includes('自动化')); assert.equal(r.text.includes('Sign in'), false);
    r = await get('/web/app.css'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /text\/css/); assert.ok(r.buf.length > 20000);
    r = await get('/web/manifest.json'); expectStatus(r, 200); assert.ok(r.json.name.includes('Lumen')); assert.equal(r.json.display, 'standalone');
    r = await get('/favicon.ico'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /svg/);
    r = await get('/definitely-not-a-route'); expectStatus(r, 404); assert.ok(r.json.error);
  });

  await test('views, recursive inventory and NFO metadata use Emby envelopes', async () => {
    let r = await get('/emby/Users/' + before.LocalUser.Id + '/Views'); expectStatus(r, 200); assert.equal(r.json.StartIndex, 0); assert.ok(r.json.TotalRecordCount >= 3);
    for (const id of state.libIds) assert.ok(r.json.Items.some((x) => x.Id === id && x.Type === 'CollectionFolder'));
    r = await get('/emby/Users/' + before.LocalUser.Id + '/Items?Recursive=true&Limit=500'); expectStatus(r, 200); assert.equal(r.json.Items.length, r.json.TotalRecordCount); assert.ok(r.json.TotalRecordCount >= 10); state.allItems = r.json.Items; pickItems();
    for (const it of state.allItems) { assert.ok(it.Id && it.Type && it.Name); assert.equal(it.UserData.ItemId, it.Id); assert.equal(it.UserData.Key, it.Id); if (it.Path) assert.equal(it.Path.startsWith('\\\\\\\\?\\\\'), false, 'verbatim Windows path prefix leaked'); }
    const m = state.movie; assert.equal(m.Type, 'Movie'); assert.equal(m.ProductionYear, 2024); assert.match(m.Overview, /adaptive streaming/); assert.match(m.Overview, /轻量/);
    assert.equal(m.ProviderIds.imdb, 'tt1234567'); assert.equal(m.ProviderIds.tmdb, '987654'); assert.ok(m.Genres.includes('Science Fiction')); assert.ok(m.Genres.includes('Drama')); assert.ok(m.People.length >= 3); assert.ok(m.ImageTags.Primary); assert.ok(m.ImageTags.Backdrop); assert.ok(m.BackdropImageTags.length >= 1);
    assert.equal(state.ep1.SeriesName, 'Orbital Shift'); assert.equal(state.ep1.IndexNumber, 1); assert.equal(state.ep1.ParentIndexNumber, 1);
    assert.equal(state.series.Type, 'Series'); assert.equal(state.album.Type, 'MusicAlbum'); assert.ok(state.album.AlbumArtists && state.album.AlbumArtists.length >= 1); assert.equal(state.audio.Type, 'Audio'); assert.equal(state.audio.MediaType, 'Audio');
    assert.equal(state.audio.Album, 'Signals'); assert.equal(state.audio.IndexNumber, 1); assert.ok(state.audio.AlbumArtists && state.audio.AlbumArtists.length >= 1);
  });

  await test('pure-Rust probe reports real container facts without FFmpeg or FFprobe', async () => {
    const m = state.otherMovie; assert.equal(m.RunTimeTicks, 50000000, 'native mvhd duration of the 5 second clip'); assert.equal(m.MediaSources.length, 1);
    const src = m.MediaSources[0]; assert.equal(src.Container, 'mp4'); assert.ok(src.Size > 1000000); const streams = src.MediaStreams;
    const video = streams.find((s) => s.Type === 'Video'); assert.ok(video); assert.equal(video.Codec, 'h264'); assert.equal(video.Width, 640); assert.equal(video.Height, 360);
    const audio = streams.find((s) => s.Type === 'Audio'); assert.ok(audio); assert.equal(audio.Codec, 'aac'); assert.equal(audio.Channels, 1); assert.equal(audio.SampleRate, 48000);
    const full = state.movie.MediaSources[0]; assert.equal(full.Container, 'mp4'); assert.ok(full.Size > 2000000);
    assert.ok(full.MediaStreams.some((s) => s.Type === 'Video' && s.Codec === 'h264' && s.Width === 640 && s.Height === 360)); assert.ok(full.MediaStreams.some((s) => s.Type === 'Audio' && s.Codec === 'aac' && s.Channels === 1 && s.SampleRate === 48000));
    const subs = full.MediaStreams.filter((s) => s.Type === 'Subtitle'); assert.equal(subs.length, 2); assert.ok(subs.some((s) => s.Language === 'eng' && s.IsDefault && s.IsTextSubtitleStream && s.DeliveryUrl)); assert.ok(subs.some((s) => s.Language === 'zho' && s.IsForced));
    assert.ok(state.audio.MediaSources.length === 1); const music = state.audio.MediaSources[0].MediaStreams.find((s) => s.Type === 'Audio'); assert.ok(music); assert.equal(music.Codec, 'mp3'); assert.ok(music.SampleRate >= 32000 && music.SampleRate <= 48000);
  });

  await test('filters, search, sorting and paging operate on the query engine', async () => {
    const base = '/emby/Users/' + before.LocalUser.Id + '/Items?Recursive=true';
    let r = await get(base + '&IncludeItemTypes=Movie&Limit=50'); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 2); assert.ok(r.json.Items.every((x) => x.Type === 'Movie'));
    r = await get(base + '&IncludeItemTypes=Movie&SortBy=ProductionYear&SortOrder=Descending'); expectStatus(r, 200); assert.equal(r.json.Items[0].Name, 'Lumen Test Movie');
    r = await get(base + '&SearchTerm=Orbital'); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Name === 'Orbital Shift'));
    r = await get(base + '&IncludeItemTypes=Episode&SortBy=IndexNumber&SortOrder=Ascending&Limit=1&StartIndex=1'); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 2); assert.equal(r.json.Items.length, 1); assert.equal(r.json.Items[0].Name, 'Warm Cache'); assert.equal(r.json.StartIndex, 1);
    r = await get(base + '&IncludeItemTypes=Movie&Genres=Science%20Fiction'); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Id === state.movie.Id));
    r = await get(base + '&IncludeItemTypes=Movie&Years=1968'); expectStatus(r, 200); assert.equal(r.json.Items[0].Name, '2001 A Space Odyssey');
    r = await get(base + '&Limit=3&SearchTerm=&ParentId=&IsFavorite='); expectStatus(r, 200, 'blank optional query values'); assert.equal(r.json.Items.length, 3);
    r = await get('/emby/Users/' + before.LocalUser.Id + '/Items/Latest?Limit=2'); expectStatus(r, 200); assert.ok(Array.isArray(r.json)); assert.ok(r.json.length <= 2);
    r = await get('/emby/Search/Hints?SearchTerm=Lumen&UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.ok(r.json.SearchHints.some((x) => x.Id === state.movie.Id));
    r = await get('/emby/Genres?UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Name === 'Drama'));
    r = await get('/emby/Years?UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Name === '2024'));
    r = await get('/emby/Items/' + state.movie.Id + '/Similar?UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.equal(r.json.Items.some((x) => x.Id === state.movie.Id), false);
    r = await get('/emby/Users/' + before.LocalUser.Id + '/Items/' + state.movie.Id); expectStatus(r, 200); assert.equal(r.json.Id, state.movie.Id);
  });

  await test('series aliases return seasons, ordered episodes and next-up', async () => {
    const q = '?UserId=' + before.LocalUser.Id;
    let r = await get('/emby/Shows/' + state.series.Id + '/Seasons' + q); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 1); assert.equal(r.json.Items[0].Type, 'Season'); assert.equal(r.json.Items[0].IndexNumber, 1);
    r = await get('/emby/Shows/' + state.series.Id + '/Episodes' + q); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Name), ['Cold Start', 'Warm Cache']);
    r = await get('/emby/Shows/' + state.series.Id + '/Episodes?SeasonId=' + state.season.Id + '&UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.equal(r.json.Items.length, 2);
    expectStatus(await get('/emby/Shows/' + state.movie.Id + '/Episodes' + q), 400);
    expectStatus(await get('/emby/Shows/does-not-exist/Episodes' + q), 404);
    r = await get('/emby/Shows/NextUp' + q); expectStatus(r, 200); assert.equal(r.json.Items[0].Name, 'Cold Start');
  });

  await test('artwork serves real JPEG bytes with validators and episode/audio fallbacks', async () => {
    let r = await get('/emby/Items/' + state.movie.Id + '/Images/Primary'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/); assert.ok(r.buf.length > 500); assert.equal(r.buf[0], 0xff); assert.equal(r.buf[1], 0xd8); const tag = r.headers.get('etag'); assert.ok(tag);
    expectStatus(await get('/emby/Items/' + state.movie.Id + '/Images/Primary', { headers: { 'If-None-Match': tag } }), 304);
    r = await get('/emby/Items/' + state.ep1.Id + '/Images/Primary'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/); assert.ok(r.buf.length > 500);
    r = await get('/emby/Items/' + state.audio.Id + '/Images/Primary'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/); assert.ok(r.buf.length > 300);
    r = await get('/emby/Items/' + state.movie.Id + '/Images/Backdrop/0'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/);
    r = await get('/emby/Items/' + state.movie.Id + '/Images/Primary/0/' + encodeURIComponent(tag) + '/jpeg/300/450/1/0'); expectStatus(r, 200); assert.match(r.headers.get('content-type'), /^image\/jpeg/);
    expectStatus(await get('/emby/Items/' + state.ep2.Id + '/Images/Backdrop'), 404);
  });

  await test('direct play supports query-only access, Range, HEAD, ETag, downloads and audio', async () => {
    const src = state.movie.MediaSources[0]; assert.ok(src.DirectStreamUrl.includes('api_key=')); assert.equal(src.DirectStreamUrl.includes('+'), false); const total = src.Size;
    let r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=0-99' } }); expectStatus(r, 206, 'range first 100'); assert.equal(r.buf.length, 100); assert.equal(r.headers.get('content-range'), 'bytes 0-99/' + total); assert.equal(r.headers.get('accept-ranges'), 'bytes'); assert.match(r.headers.get('content-type'), /^video\/mp4/);
    r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=' + (total - 32) + '-' + (total - 1) } }); expectStatus(r, 206); assert.equal(r.buf.length, 32); assert.equal(r.headers.get('content-range'), 'bytes ' + (total - 32) + '-' + (total - 1) + '/' + total);
    r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=-16' } }); expectStatus(r, 206); assert.equal(r.buf.length, 16);
    r = await req('HEAD', src.DirectStreamUrl); expectStatus(r, 200); assert.equal(r.buf.length, 0); assert.equal(r.headers.get('content-length'), String(total)); assert.equal(r.headers.get('accept-ranges'), 'bytes');
    r = await get(src.DirectStreamUrl, { headers: { Range: 'bytes=' + total + '-' } }); expectStatus(r, 416);
    r = await get(src.DirectStreamUrl); expectStatus(r, 200); assert.equal(r.buf.length, total); assert.equal(r.buf.subarray(4, 8).toString('latin1'), 'ftyp'); const etag = r.headers.get('etag'); assert.ok(etag); expectStatus(await get(src.DirectStreamUrl, { headers: { 'If-None-Match': etag } }), 304);
    r = await get('/emby/Videos/' + state.movie.Id + '/' + state.movie.Id + '/stream.mp4?api_key=stale-or-anything', { headers: { Range: 'bytes=10-19' } }); expectStatus(r, 206); assert.equal(r.buf.length, 10, 'LAN-open ignores stale client tokens rather than locking playback');
    r = await get('/emby/Items/' + state.movie.Id + '/Download'); expectStatus(r, 200); assert.equal(r.buf.length, total); assert.match(r.headers.get('content-disposition') || '', /attachment/i);
    r = await get('/emby/Audio/' + state.audio.Id + '/stream.mp3', { headers: { Range: 'bytes=0-255' } }); expectStatus(r, 206); assert.equal(r.buf.length, 256); assert.match(r.headers.get('content-type'), /^audio\/(mpeg|mp3)/);
    expectStatus(await get('/emby/Videos/not-a-real-id/stream.mp4'), 404);
  });

  await test('external subtitles convert to WebVTT, honour offsets and report converted lengths', async () => {
    const subs = state.movie.MediaSources[0].MediaStreams.filter((s) => s.Type === 'Subtitle'); const en = subs.find((s) => s.Language === 'eng'); const zh = subs.find((s) => s.Language === 'zho');
    assert.ok(en.DeliveryUrl.includes('api_key=')); assert.ok(en.DeliveryUrl.includes('Stream.srt'));
    let r = await get(en.DeliveryUrl); expectStatus(r, 200, 'english srt'); assert.match(r.headers.get('content-type'), /application\/x-subrip/); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.ok(r.buf.length > 50); assert.match(r.text, /Hello from Lumen/);
    r = await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt')); expectStatus(r, 200, 'english vtt'); assert.match(r.headers.get('content-type'), /text\/vtt/); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.ok(r.text.startsWith('WEBVTT')); assert.match(r.text, /00:00:00\.500 --> 00:00:03\.000/);
    r = await get(en.DeliveryUrl + '&StartPositionTicks=2000000'); expectStatus(r, 200, 'shifted srt'); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.match(r.text, /00:00:00,300 --> 00:00:02,800/); assert.match(r.text, /00:00:03,800 --> 00:00:07,050/);
    r = await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt') + '&StartPositionTicks=2000000'); expectStatus(r, 200, 'shifted vtt'); assert.equal(Number(r.headers.get('content-length')), r.buf.length); assert.match(r.text, /00:00:00\.300 --> 00:00:02\.800/); assert.match(r.text, /00:00:03\.800 --> 00:00:07\.050/);
    r = await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt') + '&StartPositionTicks=100000000'); expectStatus(r, 200); assert.match(r.text, /00:00:00\.000 --> 00:00:00\.000/);
    r = await req('HEAD', en.DeliveryUrl.replace('Stream.srt', 'Stream.vtt')); expectStatus(r, 200); assert.equal(r.buf.length, 0); assert.ok(Number(r.headers.get('content-length')) > 0);
    r = await get(zh.DeliveryUrl); expectStatus(r, 200, 'chinese srt'); assert.ok(r.buf.length > 20); assert.match(r.text, /[\u4e00-\u9fff]/);
    expectStatus(await get(en.DeliveryUrl.replace('Stream.srt', 'Stream.ass')), 400);
    expectStatus(await get('/emby/Videos/' + state.movie.Id + '/' + state.movie.Id + '/Subtitles/999/Stream.srt'), 404);
  });

  await test('PlaybackInfo is direct-only; transcoding and HLS surfaces are gone', async () => {
    let r = await get('/emby/Items/' + state.movie.Id + '/PlaybackInfo?UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.ok(r.json.PlaySessionId); assert.equal(r.json.ErrorCode, null); const s = r.json.MediaSources[0];
    assert.equal(s.SupportsDirectPlay, true); assert.equal(s.SupportsDirectStream, true); assert.equal(s.SupportsTranscoding, false); assert.ok(s.TranscodingUrl === undefined || s.TranscodingUrl === null); assert.ok(s.DirectStreamUrl.includes('/stream.mp4')); assert.equal(s.DefaultAudioStreamIndex, 1);
    r = await post('/emby/Items/' + state.movie.Id + '/PlaybackInfo?UserId=' + before.LocalUser.Id, { DeviceId: RUN + '-tv', PlaySessionId: 'session-' + RUN, MaxStreamingBitrate: 2500000, StartTimeTicks: 50000000, EnableTranscoding: true }); expectStatus(r, 200, 'POST playbackinfo still negotiates without transcoding');
    assert.equal(r.json.PlaySessionId, 'session-' + RUN); assert.equal(r.json.MediaSources[0].SupportsTranscoding, false); assert.ok(r.json.MediaSources[0].TranscodingUrl === undefined || r.json.MediaSources[0].TranscodingUrl === null);
    r = await get('/emby/Items/' + state.audio.Id + '/PlaybackInfo?UserId=' + before.LocalUser.Id); expectStatus(r, 200); assert.ok(r.json.MediaSources[0].DirectStreamUrl.includes('/Audio/')); assert.equal(r.json.MediaSources[0].SupportsTranscoding, false);
    expectStatus(await get('/emby/Videos/' + state.movie.Id + '/master.m3u8'), 404); expectStatus(await get('/emby/Videos/' + state.movie.Id + '/main.m3u8'), 404); expectStatus(await get('/emby/Audio/' + state.audio.Id + '/master.m3u8'), 404);
  });

  await test('favorites, played flags and ratings persist for the local household user', async () => {
    const uid = before.LocalUser.Id; const fav = '/emby/Users/' + uid + '/FavoriteItems/' + state.movie.Id;
    let r = await post(fav); expectStatus(r, 200); assert.equal(r.json.IsFavorite, true); assert.equal(r.json.ItemId, state.movie.Id);
    r = await get('/emby/Users/' + uid + '/Items?Recursive=true&Filters=IsFavorite'); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Id === state.movie.Id && x.UserData.IsFavorite));
    r = await post(fav + '/Delete'); expectStatus(r, 200); assert.equal(r.json.IsFavorite, false);
    expectStatus(await post(fav), 200); r = await del(fav); expectStatus(r, 200); assert.equal(r.json.IsFavorite, false); assert.equal((await get('/emby/Users/' + uid + '/Items/' + state.movie.Id + '/UserData')).json.IsFavorite, false);
    const played = '/emby/Users/' + uid + '/PlayedItems/' + state.otherMovie.Id;
    r = await post(played); expectStatus(r, 200); assert.equal(r.json.Played, true); assert.equal(r.json.PlayCount, 1); assert.equal(r.json.PlaybackPositionTicks, state.otherMovie.RunTimeTicks);
    r = await get('/emby/Users/' + uid + '/Items?Recursive=true&Filters=IsPlayed'); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Id === state.otherMovie.Id)); assert.equal(r.json.Items.some((x) => x.Id === state.movie.Id), false);
    r = await post(played + '/Delete'); expectStatus(r, 200); assert.equal(r.json.Played, false); assert.equal(r.json.PlayCount, 0); assert.equal(r.json.PlaybackPositionTicks, 0);
    r = await post('/emby/Users/' + uid + '/Items/' + state.otherMovie.Id + '/Rating?Likes=true'); expectStatus(r, 200); assert.equal(r.json.Rating, 5); assert.equal(r.json.ItemId, state.otherMovie.Id);
  });

  await test('playback check-ins persist progress, live session state, Resume and auto-played', async () => {
    const uid = before.LocalUser.Id; const movie = state.movie; const ticks = 120000000;
    const auth = await post('/emby/Users/AuthenticateByName', {}, { headers: { 'X-Emby-Authorization': 'Emby Client="Lumen E2E", Device="Playback Probe", DeviceId="' + RUN + '-play", Version="1.0.0"' } }); expectStatus(auth, 200); const token = auth.json.AccessToken; const sessionId = auth.json.SessionInfo.Id;
    expectStatus(await post('/emby/Sessions/Playing', { ItemId: movie.Id, MediaSourceId: movie.Id, PositionTicks: ticks, PlayMethod: 'DirectPlay', CanSeek: true }, { token }), 204);
    let r = await get('/emby/Users/' + uid + '/Items/' + movie.Id + '/UserData'); expectStatus(r, 200); assert.equal(r.json.PlaybackPositionTicks, ticks); assert.equal(r.json.Played, false); assert.equal(r.json.PlayCount, 0); assert.ok(r.json.LastPlayedDate);
    let s = (await get('/emby/Sessions', { token })).json.find((x) => x.Id === sessionId); assert.ok(s, 'current session listed'); assert.equal(s.PlayState.PositionTicks, ticks); assert.equal(s.PlayState.PlayMethod, 'DirectPlay'); assert.equal(s.PlayState.IsPaused, false);
    r = await get('/emby/Users/' + uid + '/Items/Resume'); expectStatus(r, 200); assert.ok(r.json.Items.some((x) => x.Id === movie.Id && x.UserData.PlaybackPositionTicks === ticks));
    expectStatus(await post('/emby/Sessions/Playing/Progress', { ItemId: movie.Id, PositionTicks: ticks + 30000000, IsPaused: true, EventName: 'Pause' }, { token }), 204);
    r = await get('/emby/Users/' + uid + '/Items/' + movie.Id + '/UserData'); assert.equal(r.json.PlaybackPositionTicks, ticks + 30000000); assert.equal(r.json.Played, false);
    s = (await get('/emby/Sessions', { token })).json.find((x) => x.Id === sessionId); assert.equal(s.PlayState.IsPaused, true); assert.equal(s.PlayState.PositionTicks, ticks + 30000000); assert.equal(s.PlayState.EventName, 'Pause');
    expectStatus(await post('/emby/Sessions/Playing/Ping', {}, { token }), 204);
    expectStatus(await post('/emby/Sessions/Playing/Stopped', { ItemId: movie.Id, PositionTicks: ticks + 40000000 }, { token }), 204);
    r = await get('/emby/Users/' + uid + '/Items/' + movie.Id + '/UserData'); assert.equal(r.json.PlaybackPositionTicks, ticks + 40000000); assert.equal(r.json.Played, false);
    expectStatus(await post('/emby/Sessions/Playing/Progress', { ItemId: movie.Id, PositionTicks: Math.floor(movie.RunTimeTicks * 0.95), IsPaused: false }, { token }), 204);
    r = await get('/emby/Users/' + uid + '/Items/' + movie.Id + '/UserData'); assert.equal(r.json.Played, true); assert.equal(r.json.PlayCount, 1);
    r = await get('/emby/Users/' + uid + '/Items/Resume'); assert.equal(r.json.Items.some((x) => x.Id === movie.Id), false);
    expectStatus(await post('/emby/Sessions/Playing/Stopped', { ItemId: movie.Id }, { token }), 204);
    expectStatus(await post('/emby/Sessions/Playing', {}, { token }), 400); expectStatus(await post('/emby/Sessions/Playing', { ItemId: 'missing-item' }, { token }), 404);
    expectStatus(await post('/emby/Sessions/Logout', {}, { token }), 204);
  });

  await test('NextUp advances after a watched episode; explicit UserData writes round-trip', async () => {
    const uid = before.LocalUser.Id;
    let r = await post('/emby/Users/' + uid + '/PlayedItems/' + state.ep1.Id); expectStatus(r, 200); assert.equal(r.json.Played, true);
    r = await get('/emby/Shows/NextUp?UserId=' + uid); expectStatus(r, 200); assert.deepEqual(r.json.Items.map((x) => x.Id), [state.ep2.Id]);
    r = await get('/emby/Shows/' + state.series.Id + '/NextUp?UserId=' + uid); expectStatus(r, 200); assert.equal(r.json.Items[0].Id, state.ep2.Id);
    r = await get('/emby/Users/' + uid + '/Items/Resume?IncludeItemTypes=Episode'); expectStatus(r, 200); assert.equal(r.json.Items.length, 0);
    r = await post('/emby/Users/' + uid + '/Items/' + state.ep2.Id + '/UserData', { Played: true, PlaybackPositionTicks: 0, IsFavorite: true }); expectStatus(r, 200); assert.equal(r.json.Played, true); assert.equal(r.json.IsFavorite, true); assert.equal(r.json.PlaybackPositionTicks, 0);
    r = await post('/emby/Users/' + uid + '/Items/' + state.ep2.Id + '/UserData', { Played: false, IsFavorite: false }); expectStatus(r, 200); assert.equal(r.json.Played, false); assert.equal(r.json.IsFavorite, false); assert.equal(r.json.PlayCount, 0);
  });

  await test('library CRUD validates paths, scans a copied file and deletes only the index', async () => {
    const uid = before.LocalUser.Id; const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'lumen-e2e-lib-')); state.tempDirs.push(dir); const copied = path.join(dir, 'Another Copy (2025).mp4'); fs.copyFileSync(state.movie.Path, copied);
    expectStatus(await post('/lumen/admin/libraries', { name: 'Bad Path', collection_type: 'movies', paths: [path.join(dir, 'missing')] }), 400);
    expectStatus(await post('/lumen/admin/libraries', { name: '', collection_type: 'movies', paths: [dir] }), 400);
    let r = await post('/lumen/admin/libraries', { name: 'Temporary Library ' + RUN, collection_type: 'movies', paths: [dir] }); expectStatus(r, 200, 'create library'); const libId = r.json.Id; state.libIds.push(libId); assert.deepEqual(r.json.Paths, [dir]);
    r = await post('/lumen/admin/libraries/' + libId + '/scan'); expectStatus(r, 200, 'scan library'); assert.equal(r.json.item_count, 1); assert.equal(r.json.media_files, 1); assert.equal(r.json.removed_count, 0);
    r = await get('/emby/Users/' + uid + '/Items?Recursive=true&SearchTerm=Another%20Copy'); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 1); assert.equal(r.json.Items[0].ProductionYear, 2025); assert.equal(r.json.Items[0].Type, 'Movie');
    r = await put('/lumen/admin/libraries/' + libId, { name: 'Temporary Library Renamed ' + RUN, paths: [dir] }); expectStatus(r, 200); assert.equal(r.json.Name, 'Temporary Library Renamed ' + RUN); assert.equal(r.json.CollectionType, 'movies');
    r = await del('/lumen/admin/libraries/' + libId); expectStatus(r, 204); state.libIds = state.libIds.filter((x) => x !== libId);
    r = await get('/emby/Users/' + uid + '/Items?Recursive=true&SearchTerm=Another%20Copy'); expectStatus(r, 200); assert.equal(r.json.TotalRecordCount, 0); assert.ok(fs.existsSync(copied), 'deleting a library must never delete source media');
    expectStatus(await post('/lumen/admin/libraries/' + libId + '/scan'), 404);
    r = await get('/emby/Users/' + uid + '/Views'); expectStatus(r, 200); assert.equal(r.json.Items.some((x) => x.Id === libId), false);
    expectStatus(await post('/emby/Library/Refresh'), 204);
  });
}
try { await run(); }
catch (err) { failures.push({ name: 'fatal setup', err }); console.error('FATAL ' + (err && err.stack || err)); }
finally {
  for (const id of state.libIds) { try { await del('/lumen/admin/libraries/' + id); } catch (_) {} }
  for (const dir of state.tempDirs) { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} }
}
console.log('\n' + passed + ' passed, ' + failures.length + ' failed');
if (failures.length) { for (const f of failures) console.log('\n--- ' + f.name + ' ---\n' + (f.err && f.err.stack || f.err)); process.exitCode = 1; }
