// 本批次功能 CDP 验证：定时快照设置、多帧动态二维码、诱饵保险库、
// 以及本地 Mock 服务器上的 WebDAV / S3 上传、列目录、清理、下载、失败重试队列。
// 依赖应用已在 9223 调试端口运行且已初始化（先跑 ui-test.mjs）。密码固定 test-pass-1234。
import http from 'node:http';
import fs from 'node:fs';
import crypto from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';

const PORT = 9223;
const PASSWORD = 'test-pass-1234';
let failures = 0;
const check = (name, cond, extra = '') => {
  console.log(`${cond ? 'PASS' : 'FAIL'} ${name}${extra ? ' — ' + extra : ''}`);
  if (!cond) failures++;
};

const probeLabel = (t) => new Promise((resolve) => {
  let done = false;
  let p;
  const fin = (v) => { if (done) return; done = true; try { p.close(); } catch {} resolve(v); };
  setTimeout(() => fin(''), 1200);
  try { p = new WebSocket(t.webSocketDebuggerUrl); } catch { fin(''); return; }
  p.onopen = () => p.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: "(()=>{try{return window.__TAURI__.window.getCurrentWindow().label}catch(e){return ''}})()", returnByValue: true } }));
  p.onmessage = (ev) => { try { const m = JSON.parse(ev.data); if (m.id === 1) fin(m.result?.result?.value || ''); } catch { fin(''); } };
  p.onerror = () => fin('');
});

let page = null;
for (let i = 0; i < 40 && !page; i++) {
  try {
    const targets = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
    for (const t of targets.filter((x) => x.type === 'page')) {
      if ((await probeLabel(t)) === 'main') { page = t; break; }
    }
  } catch {}
  if (!page) await sleep(300);
}
if (!page) throw new Error('没有找到主窗口调试目标');

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let msgId = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    const { res, rej } = pending.get(m.id);
    pending.delete(m.id);
    m.error ? rej(new Error(m.error.message)) : res(m.result);
  }
};
function send(method, params = {}) {
  return new Promise((res, rej) => {
    const id = ++msgId;
    pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
async function evalJS(expression) {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) {
    throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text || '页面脚本异常');
  }
  return r.result?.value;
}
const invoke = (cmd, args = {}) => evalJS(`window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
const invokeTry = (cmd, args = {}) => evalJS(`window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}).then((v) => ({ ok: true, value: v }), (e) => ({ ok: false, error: String(e) }))`);

// ---------- Mock WebDAV / S3 服务器 ----------
const webdavFiles = new Map();
const s3Files = new Map();
let webdavFailWrites = false;
let s3FailWrites = false;
let s3AuthHeaders = [];

function readBody(req) {
  return new Promise((resolve) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => resolve(Buffer.concat(chunks)));
  });
}
const xmlEscape = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

const server = http.createServer(async (req, res) => {
  try {
    const u = new URL(req.url, 'http://127.0.0.1');
    const path = decodeURIComponent(u.pathname);
    // WebDAV: /dav/<name>
    if (path === '/dav/' || path === '/dav') {
      if (req.method === 'PROPFIND') {
        const items = [...webdavFiles.keys()].map((name) =>
          `<d:response><d:href>/dav/${xmlEscape(name)}</d:href></d:response>`).join('');
        res.writeHead(207, { 'Content-Type': 'application/xml' });
        res.end(`<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/dav/</d:href></d:response>${items}</d:multistatus>`);
        return;
      }
      res.writeHead(200, { 'Content-Type': 'text/plain' });
      res.end('mock dav');
      return;
    }
    if (path.startsWith('/dav/')) {
      const name = path.slice('/dav/'.length);
      if (req.method === 'PUT') {
        if (webdavFailWrites) { await readBody(req); res.writeHead(500); res.end('injected failure'); return; }
        webdavFiles.set(name, await readBody(req));
        res.writeHead(201); res.end();
        return;
      }
      if (req.method === 'GET') {
        if (!webdavFiles.has(name)) { res.writeHead(404); res.end(); return; }
        const b = webdavFiles.get(name);
        res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': b.length });
        res.end(b);
        return;
      }
      if (req.method === 'DELETE') {
        if (!webdavFiles.delete(name)) { res.writeHead(404); res.end(); return; }
        res.writeHead(204); res.end();
        return;
      }
      res.writeHead(405); res.end();
      return;
    }
    // S3 path-style: /<bucket>/<key...>
    if (path.startsWith('/testbucket')) {
      const auth = String(req.headers.authorization || '');
      s3AuthHeaders.push({ method: req.method, path, auth, sha: req.headers['x-amz-content-sha256'] || '' });
      let key = path.slice('/testbucket'.length).replace(/^\//, '');
      if (req.method === 'GET' && (u.searchParams.get('list-type') === '2' || key === '')) {
        const prefix = u.searchParams.get('prefix') || '';
        const contents = [...s3Files.keys()].filter((k) => k.startsWith(prefix))
          .map((k) => `<Contents><Key>${xmlEscape(k)}</Key></Contents>`).join('');
        res.writeHead(200, { 'Content-Type': 'application/xml' });
        res.end(`<?xml version="1.0"?><ListBucketResult><Name>testbucket</Name>${contents}</ListBucketResult>`);
        return;
      }
      if (req.method === 'PUT') {
        if (s3FailWrites) { await readBody(req); res.writeHead(503); res.end('injected failure'); return; }
        s3Files.set(key, await readBody(req));
        res.writeHead(200); res.end();
        return;
      }
      if (req.method === 'GET') {
        if (!s3Files.has(key)) { res.writeHead(404); res.end(); return; }
        const b = s3Files.get(key);
        res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': b.length });
        res.end(b);
        return;
      }
      if (req.method === 'DELETE') {
        s3Files.delete(key);
        res.writeHead(204); res.end();
        return;
      }
      res.writeHead(405); res.end();
      return;
    }
    res.writeHead(404); res.end();
  } catch (e) {
    res.writeHead(500); res.end(String(e));
  }
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const mockPort = server.address().port;
const mockBase = `http://127.0.0.1:${mockPort}`;
console.log('Mock server on', mockBase);

try {
  // 确保已解锁
  let st = await invoke('get_status');
  if (st.locked) st = await invoke('unlock_vault', { password: PASSWORD });
  check('保险库已解锁', st.locked === false);

  // ---------- 1. 多帧动态二维码纯函数 ----------
  const qr = await evalJS(`(() => {
    const text = 'twofa-enc:v1:' + 'ABCDEF0123456789'.repeat(120);
    const frames = splitQrFrames(text);
    const parsed = frames.map((f) => parseQrFrame(f));
    const rebuilt = parsed.map((p) => p ? p.chunk : '').join('');
    const host = document.createElement('div');
    document.body.appendChild(host);
    renderQrInto(host, text);
    const meta = host.querySelector('[data-qr-frame-meta]')?.textContent || '';
    const svgCount = host.querySelectorAll('[data-qr-frame] svg').length;
    stopQrFrameTimer();
    host.remove();
    return {
      count: frames.length, rebuiltOk: rebuilt === text,
      prefixOk: frames.every((f) => f.startsWith('twofa-qr:v1:')),
      sameId: new Set(parsed.map((p) => p.id)).size === 1,
      idxOk: parsed.every((p, i) => p.index === i + 1 && p.total === frames.length),
      bad: parseQrFrame('twofa-qr:v1:deadbeef:9:3:x'),
      shortFrames: splitQrFrames('short').length,
      meta, svgCount,
      id: qrPayloadId(text),
    };
  })()`);
  check('长内容拆分多帧二维码并可拼回', qr.count >= 3 && qr.rebuiltOk && qr.prefixOk && qr.sameId && qr.idxOk, `frames=${qr.count}`);
  check('多帧二维码非法帧被拒绝、短内容单帧', qr.bad === null && qr.shortFrames === 1);
  check('多帧二维码渲染轮播提示与 SVG', qr.meta.includes(`1 / ${qr.count}`) && qr.svgCount === 1, qr.meta);

  // ---------- 2. 定时自动快照设置 ----------
  st = await invoke('update_config', { patch: { autoSnapshotHours: 2 } });
  check('定时快照设置保存', st.config.autoSnapshotHours === 2);
  const badAutoR = await invokeTry('update_config', { patch: { autoSnapshotHours: 999 } });
  check('定时快照超范围被拒绝', !badAutoR.ok && /168/.test(badAutoR.error), badAutoR.error || "");
  const uiAuto = await evalJS(`window.__TAURI__.core.invoke('get_status').then((st) => {
    state.status = st; renderStatus(st); renderSettingsPages();
    const el = document.querySelector('[data-setting-num="autoSnapshotHours"]');
    return { exists: !!el, value: el ? Number(el.value) : null };
  })`);
  check('备份页存在定时快照设置项', uiAuto.exists && uiAuto.value === 2, JSON.stringify(uiAuto));
  await invoke('update_config', { patch: { autoSnapshotHours: 0 } });

  // ---------- 3. WebDAV Mock 联调 ----------
  st = await invoke('update_config', { patch: {
    webdavUrl: `${mockBase}/dav/`, webdavUsername: 'alice', webdavPassword: 'secret-pass', webdavAutoBackup: true,
  } });
  const wdTest = await invoke('webdav_test');
  check('WebDAV Mock 测试连接', wdTest.ok === true && webdavFiles.has('twofa-webdav-test.txt'));
  const wdUp = await invoke('webdav_backup_now');
  check('WebDAV Mock 上传 latest 与快照', wdUp.ok === true && webdavFiles.has('twofa-latest.2fa') && webdavFiles.has(wdUp.file), wdUp.file);
  check('WebDAV 上传文件为 .2fa 加密魔数', webdavFiles.get('twofa-latest.2fa').subarray(0, 8).toString() === 'TWOFA01\n');
  st = await invoke('get_status');
  check('WebDAV 成功后重试状态清零并记录上传时间', st.config.webdavRetryAttempts === 0 && st.config.webdavRetryAt === 0 && st.config.webdavLastError === '' && st.config.webdavLastUploadAt > 0);
  webdavFiles.set('twofa-20260101-000000.2fa', Buffer.from('old1'));
  webdavFiles.set('twofa-20260102-000000.2fa', Buffer.from('old2'));
  const wdClean = await invoke('webdav_cleanup_remote', { keep: 1 });
  check('WebDAV 远端清理只删更旧快照并保留 latest', wdClean.removed.length === 2 && webdavFiles.has('twofa-latest.2fa') && !webdavFiles.has('twofa-20260101-000000.2fa'), JSON.stringify(wdClean));
  const wdDl = await invoke('webdav_download_latest', { name: 'twofa-latest.2fa' });
  check('WebDAV 下载 latest 到本机缓存', fs.existsSync(wdDl.path) && wdDl.size > 100, wdDl.path);
  webdavFailWrites = true;
  const wdFailR = await invokeTry('webdav_backup_now');
  const wdFail = wdFailR.ok ? 'NO_ERROR' : wdFailR.error;
  check('WebDAV 失败返回明确错误', wdFail !== 'NO_ERROR' && /HTTP 500/.test(wdFail), wdFail);
  st = await invoke('get_status');
  check('WebDAV 失败写入持久化重试队列', st.config.webdavRetryAttempts >= 1 && st.config.webdavRetryAt > Math.floor(Date.now() / 1000) && st.config.webdavLastError.includes('HTTP 500'));
  webdavFailWrites = false;
  const wdOk2 = await invoke('webdav_backup_now');
  st = await invoke('get_status');
  check('WebDAV 重试成功清空队列', wdOk2.ok === true && st.config.webdavRetryAttempts === 0 && st.config.webdavRetryAt === 0 && st.config.webdavLastError === '');

  // ---------- 4. S3 Mock 联调 ----------
  st = await invoke('update_config', { patch: {
    s3Endpoint: mockBase, s3Region: 'us-east-1', s3Bucket: 'testbucket', s3Prefix: 'twofa/',
    s3AccessKey: 'AKTEST', s3SecretKey: 'SKTEST', s3PathStyle: true, s3AutoBackup: true,
  } });
  const s3Test = await invoke('s3_test');
  check('S3 Mock 测试连接（SigV4）', s3Test.ok === true && s3Files.has('twofa/twofa-s3-test.txt'));
  check('S3 请求带 SigV4 Authorization 与内容哈希', s3AuthHeaders.length > 0 && s3AuthHeaders.every((h) => h.auth.startsWith('AWS4-HMAC-SHA256 Credential=AKTEST/') && /^[0-9a-f]{64}$/.test(h.sha)), JSON.stringify(s3AuthHeaders));
  const s3Up = await invoke('s3_backup_now');
  check('S3 Mock 上传 latest 与快照', s3Up.ok === true && s3Files.has('twofa/twofa-latest.2fa') && s3Files.has(`twofa/${s3Up.file}`), s3Up.file);
  check('S3 上传文件为 .2fa 加密魔数', s3Files.get('twofa/twofa-latest.2fa').subarray(0, 8).toString() === 'TWOFA01\n');
  st = await invoke('get_status');
  check('S3 成功后重试状态清零并记录上传时间', st.config.s3RetryAttempts === 0 && st.config.s3RetryAt === 0 && st.config.s3LastError === '' && st.config.s3LastUploadAt > 0);
  const s3List = await invoke('s3_list_snapshots');
  check('S3 Mock 列目录包含 latest', s3List.files.includes('twofa-latest.2fa') && s3List.files.length >= 2, s3List.files.join(','));
  s3Files.set('twofa/twofa-20260101-000000.2fa', Buffer.from('old1'));
  s3Files.set('twofa/twofa-20260102-000000.2fa', Buffer.from('old2'));
  const s3Clean = await invoke('s3_cleanup_remote', { keep: 1 });
  check('S3 远端清理只删更旧快照并保留 latest', s3Clean.removed.length === 2 && s3Files.has('twofa/twofa-latest.2fa') && !s3Files.has('twofa/twofa-20260101-000000.2fa'), JSON.stringify(s3Clean));
  const s3Dl = await invoke('s3_download_latest', { name: 'twofa-latest.2fa' });
  check('S3 下载 latest 到本机缓存', fs.existsSync(s3Dl.path) && s3Dl.size > 100, s3Dl.path);
  s3FailWrites = true;
  const s3FailR = await invokeTry('s3_backup_now');
  const s3Fail = s3FailR.ok ? 'NO_ERROR' : s3FailR.error;
  check('S3 失败返回明确错误', s3Fail !== 'NO_ERROR' && /HTTP 503/.test(s3Fail), s3Fail);
  st = await invoke('get_status');
  check('S3 失败写入持久化重试队列', st.config.s3RetryAttempts >= 1 && st.config.s3RetryAt > Math.floor(Date.now() / 1000) && st.config.s3LastError.includes('HTTP 503'));
  s3FailWrites = false;
  // 等待 30 秒退避后由 remote_auto_tick 自动补传（WebDAV 已成功，只应尝试 S3）
  console.log('等待 31 秒以验证 remote_auto_tick 自动补传…');
  await sleep(31000);
  const tick = await invoke('remote_auto_tick');
  const ranS3 = (tick.ran || []).find((r) => r.kind === 's3');
  st = await invoke('get_status');
  check('remote_auto_tick 到期自动补传 S3 并清空队列', ranS3 && ranS3.ok === true && st.config.s3RetryAttempts === 0, JSON.stringify(tick));
  await invoke('update_config', { patch: { webdavAutoBackup: false, s3AutoBackup: false } });

  // ---------- 5. 诱饵保险库 ----------
  // 清理可能残留的诱饵
  st = await invoke('get_status');
  for (const v of (st.vaults || []).filter((x) => x.isDecoy)) {
    try { await invoke('delete_vault', { id: v.id }); } catch {}
  }
  const decoy = await invoke('create_decoy_vault', { name: '备用保险库', password: 'decoy-pass-456' });
  check('创建诱饵保险库', decoy.isDecoy === true && decoy.id.startsWith('d'));
  const dupDecoyR = await invokeTry('create_decoy_vault', { name: 'x', password: 'decoy-pass-456' });
  check('重复创建诱饵保险库被拒绝', !dupDecoyR.ok, dupDecoyR.error || "");
  await invoke('lock_vault');
  st = await invoke('unlock_vault', { password: 'decoy-pass-456' });
  check('诱饵密码进入诱饵保险库并隐藏真实保险库', st.locked === false && st.vaults.length === 1 && st.vaults[0].isDecoy === true && st.vaults[0].active === true && !(st.config.vaults || []).some((v) => !v.isDecoy), JSON.stringify(st.vaults));
  check('诱饵模式状态不暴露额外备份目录与密码提示', (st.extraBackupDirs || []).length === 0 && (st.pendingBackups || []).length === 0 && !st.passwordHint);
  const decoyRemoteR = await invokeTry('webdav_backup_now');
  check('诱饵模式下异地备份被拒绝', !decoyRemoteR.ok && /诱饵/.test(decoyRemoteR.error), decoyRemoteR.error || "");
  const decoyUi = await evalJS(`window.__TAURI__.core.invoke('get_status').then((st) => {
    state.status = st; renderStatus(st); renderSettingsPages();
    state.page = 'backup'; navigate('backup');
    return { s3: !!document.querySelector('#s3-panel'), webdav: !!document.querySelector('#webdav-panel') };
  })`);
  check('诱饵模式备份页隐藏 WebDAV / S3 面板', decoyUi.s3 === false && decoyUi.webdav === false, JSON.stringify(decoyUi));
  await invoke('lock_vault');
  st = await invoke('unlock_vault', { password: PASSWORD });
  check('真实密码从诱饵模式返回真实保险库', st.locked === false && st.vaults.some((v) => v.isDecoy) && st.vaults.some((v) => v.active && !v.isDecoy));
  await invoke('delete_vault', { id: decoy.id });
  st = await invoke('get_status');
  check('真实保险库下可删除诱饵保险库', !(st.vaults || []).some((v) => v.isDecoy));
  // 恢复界面状态
  await evalJS(`refreshStatus().then(() => true)`);
} finally {
  server.close();
  ws.close();
}

if (failures) {
  console.log(`\n${failures} 项失败`);
  process.exit(1);
}
console.log('\nALL_BATCH_TESTS_PASSED');
