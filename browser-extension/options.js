const $ = (id) => document.getElementById(id);
chrome.storage.local.get(['apiUrl', 'apiToken']).then(({ apiUrl, apiToken }) => {
  $('url').value = apiUrl || 'http://127.0.0.1:17632';
  $('token').value = apiToken || '';
});
$('save').onclick = async () => {
  const apiUrl = $('url').value.trim().replace(/\/+$/, '') || 'http://127.0.0.1:17632';
  const apiToken = $('token').value.trim();
  const msg = $('msg');
  if (!/^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/i.test(apiUrl)) {
    msg.textContent = '地址只能是 http://127.0.0.1:<端口> 或 http://localhost:<端口>';
    msg.className = 'bad';
    return;
  }
  try {
    const r = await fetch(`${apiUrl}/api/status`, { headers: { Authorization: `Bearer ${apiToken}` } });
    if (!r.ok) throw new Error(r.status === 401 ? '令牌不正确' : `HTTP ${r.status}`);
    const data = await r.json();
    await chrome.storage.local.set({ apiUrl, apiToken });
    msg.textContent = `连接成功：TwoFA ${data.version}（API v${data.apiVersion || 1} · ${data.scope === 'admin' ? '管理令牌' : data.scope === 'read' ? '只读令牌' : '令牌'}），${data.locked ? '当前已锁定' : `共 ${data.accounts} 个账户`}${(data.capabilities || []).length ? ' · 支持：' + data.capabilities.join(', ') : ''}`;
    msg.className = '';
  } catch (e) {
    msg.textContent = '连接失败：' + (e && e.message ? e.message : e) + '（请确认 TwoFA 正在运行且已启用本地 API）';
    msg.className = 'bad';
  }
};
