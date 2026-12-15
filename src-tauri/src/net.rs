//! 本地 API（127.0.0.1 + token，默认关闭）与局域网看码/迁移服务（默认关闭）。

use crate::{codes_view, Shared};
use data_encoding::BASE64;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LanInfo {
    pub enabled: bool,
    pub port: u16,
    pub ip: String,
    pub url: String,
    pub code: String,
    pub locked: bool,
    pub https: bool,
    pub fingerprint: String,
}

pub struct LanCert {
    pub cert_pem: String,
    pub key_pem: String,
    pub fingerprint: String,
}

fn cert_fingerprint(der: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(der);
    digest
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn certs_from_pem(cert_pem: &str) -> Result<Vec<rustls::pki_types::CertificateDer<'static>>, String> {
    rustls_pemfile::certs(&mut cert_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("解析局域网 HTTPS 证书失败: {e}"))
}

fn fingerprint_from_pem(cert_pem: &str) -> Result<String, String> {
    let certs = certs_from_pem(cert_pem)?;
    let first = certs.first().ok_or("局域网 HTTPS 证书为空")?;
    Ok(cert_fingerprint(first.as_ref()))
}

/// 读取或生成局域网 HTTPS 自签名证书（含本机当前 IP 的 SAN）。
/// 私钥用 DPAPI 加密后保存在数据目录的 `lan-tls/key.dpapi`，证书为 `cert.pem`。
pub fn load_or_create_lan_cert(data_dir: &std::path::Path, ip: &str) -> Result<LanCert, String> {
    let dir = data_dir.join("lan-tls");
    let cert_path = dir.join("cert.pem");
    let key_path = dir.join("key.dpapi");
    let san_path = dir.join("san.txt");
    let want_san = format!("{ip}\nlocalhost\ntwofa.local\n");
    let reusable = cert_path.exists()
        && key_path.exists()
        && san_path.exists()
        && std::fs::read_to_string(&san_path).map(|s| s == want_san).unwrap_or(false);
    if reusable {
        if let (Ok(cert_pem), Ok(key_wrapped)) = (
            std::fs::read_to_string(&cert_path),
            std::fs::read_to_string(&key_path),
        ) {
            if let (Ok(fp), Ok(key_bytes)) = (
                fingerprint_from_pem(&cert_pem),
                crate::security::unprotect_bytes(key_wrapped.trim()),
            ) {
                if let Ok(key_pem) = String::from_utf8(key_bytes) {
                    return Ok(LanCert {
                        cert_pem,
                        key_pem,
                        fingerprint: fp,
                    });
                }
            }
        }
    }
    let ck = rcgen::generate_simple_self_signed(vec![
        ip.to_string(),
        "localhost".to_string(),
        "twofa.local".to_string(),
    ])
    .map_err(|e| format!("生成局域网 HTTPS 证书失败: {e}"))?;
    let cert_pem = ck.cert.pem();
    let key_pem = ck.key_pair.serialize_pem();
    let fp = cert_fingerprint(ck.cert.der().as_ref());
    let wrapped = crate::security::protect_bytes(key_pem.as_bytes())?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建局域网 TLS 目录: {e}"))?;
    crate::vault::atomic_write(&cert_path, cert_pem.as_bytes())?;
    crate::vault::atomic_write(&key_path, wrapped.as_bytes())?;
    crate::vault::atomic_write(&san_path, want_san.as_bytes())?;
    Ok(LanCert {
        cert_pem,
        key_pem,
        fingerprint: fp,
    })
}

fn build_tls_server_config(cert_pem: &str, key_pem: &str) -> Result<Arc<rustls::ServerConfig>, String> {
    let certs = certs_from_pem(cert_pem)?;
    if certs.is_empty() {
        return Err("局域网 HTTPS 证书为空".into());
    }
    let key = rustls_pemfile::private_key(&mut key_pem.as_bytes())
        .map_err(|e| format!("解析局域网 HTTPS 私钥失败: {e}"))?
        .ok_or("局域网 HTTPS 私钥为空")?;
    let cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("构建局域网 HTTPS 配置失败: {e}"))?;
    Ok(Arc::new(cfg))
}

pub fn local_ip() -> String {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if !addr.ip().is_loopback() {
                    return addr.ip().to_string();
                }
            }
        }
    }
    "127.0.0.1".into()
}

pub fn lan_info(shared: &Shared) -> Result<LanInfo, String> {
    let c = shared.lock().map_err(|_| "内部状态异常".to_string())?;
    let ip = local_ip();
    let https = c.config.lan_https;
    let fingerprint = if https {
        load_or_create_lan_cert(&c.data_dir, &ip)
            .map(|x| x.fingerprint)
            .unwrap_or_default()
    } else {
        String::new()
    };
    Ok(LanInfo {
        enabled: c.config.lan_enabled,
        port: c.config.lan_port,
        url: format!("{}://{}:{}", if https { "https" } else { "http" }, ip, c.config.lan_port),
        code: c.config.lan_code.clone(),
        locked: c.session.is_none(),
        ip,
        https,
        fingerprint,
    })
}

pub fn lan_page_html() -> &'static str {
    r##"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<link rel="manifest" href="/manifest.webmanifest"><meta name="theme-color" content="#ff3b5c">
<meta name="apple-mobile-web-app-capable" content="yes"><meta name="apple-mobile-web-app-title" content="TwoFA"><meta name="apple-mobile-web-app-status-bar-style" content="default">
<link rel="apple-touch-icon" href="/icon.svg"><link rel="icon" href="/icon.svg">
<title>TwoFA 局域网看码</title>
<style>
:root{color-scheme:light;--r:#ff3b5c;}*{box-sizing:border-box}
body{margin:0;font-family:-apple-system,"Segoe UI","Microsoft YaHei",sans-serif;background:#f5f5f7;color:#17171a}
main{max-width:520px;margin:0 auto;padding:20px 16px 48px;padding-top:calc(20px + env(safe-area-inset-top))}
h1{font-size:20px;margin:8px 0 4px}p.sub{color:#777;font-size:13px;margin:0 0 18px}
.card{background:#fff;border-radius:16px;padding:16px;margin-bottom:12px;box-shadow:0 2px 10px rgba(0,0,0,.05);display:flex;align-items:center;gap:12px}
.meta{flex:1;min-width:0}.issuer{font-weight:600;font-size:15px}.name{color:#888;font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.code{font-family:ui-monospace,Consolas,monospace;font-size:24px;font-weight:700;letter-spacing:2px;color:var(--r);cursor:pointer;border:0;background:none;padding:0}
.rem{font-size:11px;color:#999;text-align:right;min-width:34px}
.bar{height:3px;background:#eee;border-radius:2px;overflow:hidden;margin-top:6px}.bar i{display:block;height:100%;background:var(--r);transition:width .25s linear}
.panel{background:#fff;border-radius:16px;padding:18px;box-shadow:0 2px 10px rgba(0,0,0,.05)}
input{width:100%;padding:12px;border:1px solid #e2e2e7;border-radius:10px;font-size:16px;letter-spacing:3px;text-align:center;margin:10px 0}
button{width:100%;padding:12px;border:0;border-radius:10px;background:var(--r);color:#fff;font-size:15px;font-weight:600}
.err{color:#d92c20;font-size:13px;margin-top:10px}.hidden{display:none}
.btn2{display:block;text-align:center;padding:11px;border-radius:10px;background:#fff;color:#333;text-decoration:none;font-size:13px;margin-top:12px;border:1px solid #e5e5ea}
.toolbar{display:flex;gap:8px;margin-bottom:12px}.toolbar button{background:#fff;color:#333;border:1px solid #e5e5ea;font-size:13px;padding:10px}
.toast{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);background:#17171a;color:#fff;padding:9px 16px;border-radius:20px;font-size:13px;opacity:0;transition:opacity .2s;pointer-events:none}.toast.show{opacity:.92}
</style></head><body><main>
<h1>TwoFA 局域网看码</h1><p class="sub">数据只在局域网内传输，离开此页面后会话失效。可「添加到主屏幕」作为 PWA 使用。</p>
<div class="panel" id="pairPanel">
  <div>请输入电脑上显示的 6 位配对码</div>
  <input id="code" inputmode="numeric" maxlength="6" placeholder="123456" autocomplete="one-time-code">
  <button id="pairBtn">配对并查看验证码</button>
  <div class="err hidden" id="err"></div>
</div>
<div id="codesPanel" class="hidden"></div>
<div id="toast" class="toast"></div>
</main><script>
let paired = sessionStorage.getItem('twofa_lan_paired') !== '0';
let lastCodes = [];
const $ = (id) => document.getElementById(id);
function toast(msg){ const t=$('toast'); t.textContent=msg; t.classList.add('show'); clearTimeout(toast._t); toast._t=setTimeout(()=>t.classList.remove('show'), 1800); }
async function copyCode(text){
  try{ await navigator.clipboard.writeText(text); toast('已复制验证码'); }
  catch(e){ const ta=document.createElement('textarea'); ta.value=text; document.body.appendChild(ta); ta.select(); document.execCommand('copy'); ta.remove(); toast('已复制验证码'); }
}
async function loadCodes(){
  if(!paired) return;
  try{
    const r = await fetch('/api/codes', {credentials:'same-origin'});
    if(r.status === 401){ paired=false; sessionStorage.setItem('twofa_lan_paired','0'); showPair('配对已过期或尚未配对，请输入配对码'); return; }
    if(r.status === 423){ $('codesPanel').innerHTML = '<div class="toolbar"><button id="refreshBtn">立即刷新</button><button id="signoutBtn">退出配对</button></div><div class="panel">电脑上的 TwoFA 已锁定，请先在电脑上解锁。</div>'; bindToolbar(); return; }
    const data = await r.json();
    lastCodes = data.codes || [];
    $('codesPanel').innerHTML = `<div class="toolbar"><button id="refreshBtn">立即刷新</button><button id="signoutBtn">退出配对</button></div>` + lastCodes.map(c => `<div class="card"><div class="meta"><div class="issuer">${esc(c.issuer || c.name || '未命名')}</div><div class="name">${esc(c.issuer ? (c.name||'') : '')}</div></div><div><button class="code" data-code="${escAttr(c.code)}">${esc(fmt(c.code,c.digits))}</button><div class="bar"><i style="width:${Math.max(0,Math.min(100, Math.round((c.remaining/(c.period||30))*100)))}%"></i></div></div><div class="rem">${c.remaining}s</div></div>`).join('') + `<div class="panel"><a class="btn2" href="/api/backup">下载加密备份文件（迁移到新电脑）</a></div>`;
    bindToolbar();
  }catch(e){ $('codesPanel').innerHTML = '<div class="panel">连接电脑失败，请确认在同一局域网。</div>'; }
}
function bindToolbar(){
  const rb=$('refreshBtn'); if(rb) rb.onclick = () => { loadCodes(); toast('已刷新'); };
  const sb=$('signoutBtn'); if(sb) sb.onclick = () => {
    paired=false; sessionStorage.setItem('twofa_lan_paired','0');
    fetch('/api/signout', {method:'POST', credentials:'same-origin'}).catch(()=>{});
    showPair('');
  };
  document.querySelectorAll('[data-code]').forEach(b => b.onclick = () => copyCode(b.dataset.code));
}
function esc(s){return String(s==null?'':s).replace(/[&<>"']/g,m=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m]));}
function escAttr(s){return esc(s);}
function fmt(c,d){if(!c)return '------';if(!/^\d+$/.test(c))return c;const h=Math.ceil((d||c.length)/2);return c.length>h?c.slice(0,h)+' '+c.slice(h):c;}
function showPair(msg){ $('pairPanel').classList.remove('hidden'); $('codesPanel').classList.add('hidden'); $('err').textContent=msg||''; $('err').classList.toggle('hidden',!msg); }
async function pair(){
  const code = $('code').value.trim();
  if(!code) return;
  const btn = $('pairBtn');
  const oldText = btn.textContent;
  btn.disabled = true; btn.textContent = '等待电脑确认…';
  try{
    const r = await fetch('/api/pair', {method:'POST', credentials:'same-origin', headers:{'Content-Type':'application/json'}, body: JSON.stringify({code})});
    const data = await r.json();
    if(!r.ok){ showPair(data.error || '配对失败'); return; }
    paired=true; sessionStorage.setItem('twofa_lan_paired','1');
    $('pairPanel').classList.add('hidden'); $('codesPanel').classList.remove('hidden');
    await loadCodes();
  }catch(e){ showPair('无法连接电脑'); }
  finally { btn.disabled = false; btn.textContent = oldText; }
}
$('pairBtn').onclick = pair;
$('code').addEventListener('keydown', e => { if(e.key==='Enter') pair(); });
if(paired){ $('pairPanel').classList.add('hidden'); $('codesPanel').classList.remove('hidden'); }
setInterval(() => { if(paired && !document.hidden) loadCodes(); }, 2000);
if('serviceWorker' in navigator){ navigator.serviceWorker.register('/sw.js').catch(()=>{}); }
loadCodes();
</script></body></html>"##
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: String,
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() { continue; }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let dec = |s: &str| {
            let mut bytes = Vec::new();
            let b = s.as_bytes();
            let mut i = 0;
            while i < b.len() {
                if b[i] == b'%' && i + 2 < b.len() {
                    if let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                        bytes.push(n);
                        i += 3;
                        continue;
                    }
                }
                bytes.push(if b[i] == b'+' { b' ' } else { b[i] });
                i += 1;
            }
            String::from_utf8_lossy(&bytes).into_owned()
        };
        out.insert(dec(k), dec(v));
    }
    out
}

fn read_request<S: Read + ?Sized>(stream: &mut S) -> Option<Request> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 32 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Some(Request {
        method,
        path: path.to_string(),
        query: parse_query(q),
        headers,
        body: body.to_string(),
    })
}

fn respond_with_headers<S: Write + ?Sized>(
    stream: &mut S,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    extra: &[(&str, &str)],
) {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-TwoFA-Token\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nConnection: close\r\n",
        body.len()
    );
    if content_type.starts_with("text/html") {
        head.push_str("Content-Security-Policy: default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n");
    }
    for (k, v) in extra {
        head.push_str(k);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn respond<S: Write + ?Sized>(stream: &mut S, status: u16, reason: &str, content_type: &str, body: &[u8]) {
    respond_with_headers(stream, status, reason, content_type, body, &[]);
}

fn json_resp<S: Write + ?Sized>(stream: &mut S, status: u16, reason: &str, val: serde_json::Value) {
    respond(stream, status, reason, "application/json; charset=utf-8", val.to_string().as_bytes());
}

fn codes_json(shared: &Shared, q: Option<&str>) -> Result<serde_json::Value, &'static str> {
    let c = shared.lock().map_err(|_| "locked")?;
    if c.session.is_none() {
        return Err("locked");
    }
    let codes = codes_view(&c).map_err(|_| "error")?;
    let filter = q.unwrap_or("").trim().to_lowercase();
    let arr: Vec<serde_json::Value> = codes
        .into_iter()
        .filter(|x| {
            if filter.is_empty() {
                return true;
            }
            format!("{} {} {}", x.issuer, x.name, x.note).to_lowercase().contains(&filter)
        })
        .map(|x| {
            serde_json::json!({
                "id": x.id,
                "issuer": x.issuer,
                "name": x.name,
                "code": x.code,
                "remaining": x.remaining,
                "period": x.period,
                "digits": x.digits,
                "otpType": x.otp_type,
            })
        })
        .collect();
    Ok(serde_json::json!({ "codes": arr, "at": crate::vault::now_ts() }))
}

fn gen_session_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ApiScope {
    Read,
    Admin,
}

fn token_eq(supplied: &str, expected: &str) -> bool {
    !expected.is_empty()
        && supplied.len() == expected.len()
        && supplied
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// 令牌作用域：管理令牌拥有全部权限；只读令牌只能读取动态码、状态和版本。
fn classify_api_scope(supplied: &str, admin: &str, read: &str) -> Option<ApiScope> {
    if supplied.is_empty() {
        return None;
    }
    if token_eq(supplied, admin) {
        return Some(ApiScope::Admin);
    }
    if token_eq(supplied, read) {
        return Some(ApiScope::Read);
    }
    None
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSessionInfo {
    pub id: String,
    pub ip: String,
    pub user_agent: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub https: bool,
}

#[derive(Clone, Debug)]
struct LanSession {
    id: String,
    ip: String,
    user_agent: String,
    created_at: i64,
    expires_at: i64,
    https: bool,
}

fn lan_sessions_map() -> &'static Mutex<HashMap<String, LanSession>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, LanSession>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prune_lan_sessions(map: &mut HashMap<String, LanSession>, now: i64) {
    map.retain(|_, s| s.expires_at > now);
}

fn lan_session_valid(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let now = crate::vault::now_ts();
    let Ok(mut map) = lan_sessions_map().lock() else { return false };
    prune_lan_sessions(&mut map, now);
    map.get(token).map(|s| s.expires_at > now).unwrap_or(false)
}

pub fn list_lan_sessions() -> Vec<LanSessionInfo> {
    let now = crate::vault::now_ts();
    let Ok(mut map) = lan_sessions_map().lock() else { return Vec::new() };
    prune_lan_sessions(&mut map, now);
    let mut out: Vec<LanSessionInfo> = map
        .values()
        .map(|s| LanSessionInfo {
            id: s.id.clone(),
            ip: s.ip.clone(),
            user_agent: s.user_agent.clone(),
            created_at: s.created_at,
            expires_at: s.expires_at,
            https: s.https,
        })
        .collect();
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn revoke_lan_session(id: &str) -> bool {
    let Ok(mut map) = lan_sessions_map().lock() else { return false };
    let before = map.len();
    map.retain(|_, s| s.id != id);
    map.len() < before
}

pub fn revoke_all_lan_sessions() -> usize {
    let Ok(mut map) = lan_sessions_map().lock() else { return 0 };
    let n = map.len();
    map.clear();
    n
}

fn cookie_value(req: &Request, name: &str) -> Option<String> {
    let raw = req.headers.get("cookie")?;
    raw.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(k, _)| k.trim() == name)
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
}

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPairRequest {
    pub id: String,
    pub ip: String,
    pub user_agent: String,
    pub https: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum PairDecision {
    Pending,
    Allowed,
    Denied,
}

struct PendingPair {
    decision: PairDecision,
    expires_at: i64,
}

fn pair_requests() -> &'static Mutex<HashMap<String, PendingPair>> {
    static REQUESTS: OnceLock<Mutex<HashMap<String, PendingPair>>> = OnceLock::new();
    REQUESTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 桌面端确认 / 拒绝一次待处理的局域网配对请求。
pub fn respond_lan_pair(id: &str, allow: bool) -> bool {
    let Ok(mut map) = pair_requests().lock() else { return false };
    let Some(req) = map.get_mut(id) else { return false };
    if req.decision != PairDecision::Pending {
        return false;
    }
    req.decision = if allow { PairDecision::Allowed } else { PairDecision::Denied };
    true
}

static PAIR_ATTEMPTS: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (u32, i64)>>> = std::sync::OnceLock::new();

fn pair_blocked(ip: &str) -> bool {
    let map = PAIR_ATTEMPTS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let now = crate::vault::now_ts();
    let Ok(mut m) = map.lock() else { return false };
    m.retain(|_, (_, exp)| *exp > now);
    m.get(ip).map(|(n, _)| *n >= 8).unwrap_or(false)
}

fn pair_failed(ip: &str) {
    let map = PAIR_ATTEMPTS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let now = crate::vault::now_ts();
    if let Ok(mut m) = map.lock() {
        let e = m.entry(ip.to_string()).or_insert((0, now + 300));
        e.0 += 1;
        e.1 = now + 300;
    }
}

fn pair_ok(ip: &str) {
    if let Some(map) = PAIR_ATTEMPTS.get() {
        if let Ok(mut m) = map.lock() {
            m.remove(ip);
        }
    }
}

fn handle_client<S: Read + Write + ?Sized>(
    shared: &Shared,
    stream: &mut S,
    remote_ip: &str,
    local_port: u16,
    is_https: bool,
) {
    let Some(req) = read_request(stream) else { return };
    let remote_ip = remote_ip.to_string();
    if req.method == "OPTIONS" {
        respond(stream, 204, "No Content", "text/plain", b"");
        return;
    }
    let (api_enabled, api_port, api_token, api_read_token, lan_enabled, lan_code, lan_port, lan_pair_confirm) = {
        match shared.lock() {
            Ok(c) => (
                c.config.api_enabled,
                c.config.api_port,
                c.config.api_token.clone(),
                c.config.api_read_token.clone(),
                c.config.lan_enabled,
                c.config.lan_code.clone(),
                c.config.lan_port,
                c.config.lan_pair_confirm,
            ),
            Err(_) => return,
        }
    };
    let local = local_port;
    let is_api = api_enabled && local == api_port;
    let is_lan = lan_enabled && local == lan_port;

    // ---------------- 本地 API（浏览器扩展自动填充） ----------------
    if is_api && !is_lan && req.path.starts_with("/api/") {
        if api_token.is_empty() && api_read_token.is_empty() {
            json_resp(stream, 403, "Forbidden", serde_json::json!({"error": "API token not configured"}));
            return;
        }
        let supplied = req
            .headers
            .get("authorization")
            .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
            .map(|s| s.trim().to_string())
            .or_else(|| req.headers.get("x-twofa-token").cloned())
            .unwrap_or_default();
        // 常量时间比较（长度不同直接拒绝）；管理令牌与只读令牌按作用域放行。
        let scope = match classify_api_scope(&supplied, &api_token, &api_read_token) {
            Some(s) => s,
            None => {
                json_resp(stream, 401, "Unauthorized", serde_json::json!({"error": "invalid token"}));
                return;
            }
        };
        let scope_name = if scope == ApiScope::Admin { "admin" } else { "read" };
        if req.path == "/api/codes" {
            let q = req.query.get("q").map(|s| s.as_str());
            match codes_json(shared, q) {
                Ok(v) => json_resp(stream, 200, "OK", v),
                Err("locked") => json_resp(stream, 423, "Locked", serde_json::json!({"error": "vault locked"})),
                Err(_) => json_resp(stream, 500, "Error", serde_json::json!({"error": "internal"})),
            }
            return;
        }
        if req.path == "/api/status" {
            let c = match shared.lock() {
                Ok(c) => c,
                Err(_) => return,
            };
            json_resp(stream, 200, "OK", serde_json::json!({
                "app": "TwoFA",
                "version": env!("CARGO_PKG_VERSION"),
                "apiVersion": 2,
                "capabilities": ["codes", "status", "version", "query", "search-syntax", "bearer-auth", "scoped-tokens"],
                "scope": scope_name,
                "locked": c.session.is_none(),
                "accounts": c.session.as_ref().map(|s| s.vault.accounts.len()).unwrap_or(0),
            }));
            return;
        }
        if req.path == "/api/version" {
            json_resp(stream, 200, "OK", serde_json::json!({
                "app": "TwoFA",
                "version": env!("CARGO_PKG_VERSION"),
                "apiVersion": 2,
                "capabilities": ["codes", "status", "version", "query", "search-syntax", "bearer-auth", "scoped-tokens", "lock", "backup-now", "vaults"],
                "scope": scope_name,
                "endpoints": {
                    "codes": "GET /api/codes?q=...",
                    "status": "GET /api/status",
                    "version": "GET /api/version",
                    "lock": "POST /api/lock",
                    "backup_now": "POST /api/backup-now",
                    "vaults": "GET /api/vaults"
                },
                "scopes": {"read": ["codes", "status", "version"], "admin": ["codes", "status", "version", "lock", "backup_now", "vaults"]},
                "errorFormat": {"error": "string", "status": "HTTP status code"},
            }));
            return;
        }
        if matches!(req.path.as_str(), "/api/lock" | "/api/backup-now" | "/api/vaults")
            && scope != ApiScope::Admin
        {
            json_resp(
                stream,
                403,
                "Forbidden",
                serde_json::json!({"error": "insufficient scope", "required": "admin"}),
            );
            return;
        }
        if req.path == "/api/lock" && req.method == "POST" {
            match shared.lock() {
                Ok(mut c) => {
                    c.lock();
                    json_resp(stream, 200, "OK", serde_json::json!({"ok": true, "locked": true}));
                }
                Err(_) => json_resp(stream, 500, "Error", serde_json::json!({"error": "internal"})),
            }
            return;
        }
        if req.path == "/api/backup-now" && req.method == "POST" {
            let res = match shared.lock() {
                Ok(mut c) => c.backup_now(),
                Err(_) => return,
            };
            match res {
                Ok(r) => json_resp(stream, 200, "OK", serde_json::json!({"ok": true, "files": r.files, "warnings": r.warnings})),
                Err(e) => json_resp(stream, 423, "Locked", serde_json::json!({"error": e})),
            }
            return;
        }
        if req.path == "/api/vaults" && req.method == "GET" {
            let c = match shared.lock() { Ok(c) => c, Err(_) => return };
            json_resp(stream, 200, "OK", serde_json::json!({"vaults": c.list_vaults(), "active": c.vault_id}));
            return;
        }
        json_resp(stream, 404, "Not Found", serde_json::json!({"error": "not found"}));
        return;
    }

    // ---------------- 局域网看码 / 迁移 ----------------
    if is_lan {
        if req.path == "/" && req.method == "GET" {
            respond(stream, 200, "OK", "text/html; charset=utf-8", lan_page_html().as_bytes());
            return;
        }
        if req.path == "/manifest.webmanifest" {
            let manifest = serde_json::json!({
                "name": "TwoFA 局域网看码",
                "short_name": "TwoFA",
                "description": "通过局域网查看电脑上 TwoFA 的动态验证码",
                "start_url": "/",
                "scope": "/",
                "display": "standalone",
                "background_color": "#f5f5f7",
                "theme_color": "#ff3b5c",
                "icons": [
                    {"src": "/icon.svg", "sizes": "any", "type": "image/svg+xml", "purpose": "any maskable"}
                ]
            });
            respond(stream, 200, "OK", "application/manifest+json; charset=utf-8", manifest.to_string().as_bytes());
            return;
        }
        if req.path == "/sw.js" {
            let sw = r#"const CACHE = 'twofa-lan-shell-v2';
self.addEventListener('install', (e) => { self.skipWaiting(); });
self.addEventListener('activate', (e) => { e.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  if (url.pathname.startsWith('/api/')) return; // 动态码与备份请求绝不缓存
  if (e.request.method !== 'GET') return;
  e.respondWith(fetch(e.request).catch(() => caches.match(e.request)));
});
"#;
            respond(stream, 200, "OK", "application/javascript; charset=utf-8", sw.as_bytes());
            return;
        }
        if req.path == "/icon.svg" {
            let icon = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" rx="112" fill="#ff3b5c"/><g fill="none" stroke="#fff" stroke-width="34" stroke-linecap="round"><path d="M150 214v84M216 158v196M278 110v292M336 178v156M394 214v84"/></g></svg>"##;
            respond(stream, 200, "OK", "image/svg+xml; charset=utf-8", icon.as_bytes());
            return;
        }
        if req.path == "/api/pair" && req.method == "POST" {
            if pair_blocked(&remote_ip) {
                json_resp(stream, 429, "Too Many Requests", serde_json::json!({"error": "配对尝试过多，请 5 分钟后再试"}));
                return;
            }
            let body_code = serde_json::from_str::<serde_json::Value>(&req.body)
                .ok()
                .and_then(|v| v.get("code").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .unwrap_or_default();
            let locked = shared.lock().map(|c| c.session.is_none()).unwrap_or(true);
            if locked {
                json_resp(stream, 423, "Locked", serde_json::json!({"error": "电脑上的 TwoFA 已锁定"}));
                return;
            }
            if lan_code.is_empty() || body_code.trim() != lan_code {
                pair_failed(&remote_ip);
                if let Ok(c) = shared.lock() {
                    c.audit("lan-pair-failed", &remote_ip);
                }
                json_resp(stream, 403, "Forbidden", serde_json::json!({"error": "配对码不正确"}));
                return;
            }
            pair_ok(&remote_ip);
            let ua: String = req
                .headers
                .get("user-agent")
                .cloned()
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect();
            if lan_pair_confirm {
                let req_id: String = gen_session_token().chars().take(12).collect();
                let info = LanPairRequest {
                    id: req_id.clone(),
                    ip: remote_ip.clone(),
                    user_agent: ua.clone(),
                    https: is_https,
                };
                let now = crate::vault::now_ts();
                let deadline = std::time::Instant::now() + Duration::from_secs(60);
                if let Ok(mut map) = pair_requests().lock() {
                    map.retain(|_, r| r.expires_at > now);
                    map.insert(
                        req_id.clone(),
                        PendingPair {
                            decision: PairDecision::Pending,
                            expires_at: now + 65,
                        },
                    );
                }
                if let Some(app) = APP_HANDLE.get() {
                    let _ = app.emit("lan-pair-request", &info);
                }
                let mut decision = PairDecision::Pending;
                loop {
                    if let Ok(mut map) = pair_requests().lock() {
                        if let Some(r) = map.get(&req_id) {
                            decision = r.decision;
                        }
                        if decision != PairDecision::Pending || crate::vault::now_ts() > now + 60 {
                            map.remove(&req_id);
                        }
                    }
                    if decision != PairDecision::Pending || std::time::Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                if decision == PairDecision::Denied {
                    if let Ok(c) = shared.lock() {
                        c.audit("lan-pair-denied", &remote_ip);
                    }
                    json_resp(stream, 403, "Forbidden", serde_json::json!({"error": "电脑端已拒绝本次配对"}));
                    return;
                }
                if decision != PairDecision::Allowed {
                    if let Ok(c) = shared.lock() {
                        c.audit("lan-pair-timeout", &remote_ip);
                    }
                    json_resp(stream, 408, "Request Timeout", serde_json::json!({"error": "等待电脑确认超时，请重新配对"}));
                    return;
                }
            }
            let token = gen_session_token();
            let now = crate::vault::now_ts();
            let session_id: String = gen_session_token().chars().take(8).collect();
            if let Ok(mut m) = lan_sessions_map().lock() {
                prune_lan_sessions(&mut m, now);
                m.insert(
                    token.clone(),
                    LanSession {
                        id: session_id.clone(),
                        ip: remote_ip.clone(),
                        user_agent: ua,
                        created_at: now,
                        expires_at: now + 12 * 3600,
                        https: is_https,
                    },
                );
            }
            if let Ok(c) = shared.lock() {
                c.audit(
                    "lan-pair",
                    &format!("{remote_ip} session={session_id} https={is_https}"),
                );
            }
            let cookie = format!(
                "twofa_lan={token}; HttpOnly; SameSite=Strict; Path=/{}{}",
                if is_https { "; Secure" } else { "" },
                ""
            );
            let body = serde_json::json!({"ok": true, "id": session_id}).to_string();
            respond_with_headers(
                stream,
                200,
                "OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
                &[("Set-Cookie", &cookie)],
            );
            return;
        }
        if req.path == "/api/signout" && req.method == "POST" {
            if let Some(token) = cookie_value(&req, "twofa_lan") {
                if let Ok(mut map) = lan_sessions_map().lock() {
                    map.remove(&token);
                }
            }
            let body = serde_json::json!({"ok": true}).to_string();
            respond_with_headers(
                stream,
                200,
                "OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
                &[(
                    "Set-Cookie",
                    "twofa_lan=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
                )],
            );
            return;
        }
        let valid_session = cookie_value(&req, "twofa_lan")
            .map(|t| lan_session_valid(&t))
            .unwrap_or(false);
        if req.path == "/api/codes" {
            if !valid_session {
                json_resp(stream, 401, "Unauthorized", serde_json::json!({"error": "pair first"}));
                return;
            }
            match codes_json(shared, None) {
                Ok(v) => json_resp(stream, 200, "OK", v),
                Err("locked") => json_resp(stream, 423, "Locked", serde_json::json!({"error": "vault locked"})),
                Err(_) => json_resp(stream, 500, "Error", serde_json::json!({"error": "internal"})),
            }
            return;
        }
        if req.path == "/api/backup" {
            // 迁移：使用配对码或已配对会话下载最新加密备份（文件本身仍由主密码加密）
            let code_ok = req.query.get("code").map(|c| !lan_code.is_empty() && c.trim() == lan_code).unwrap_or(false);
            if !valid_session && !code_ok {
                json_resp(stream, 401, "Unauthorized", serde_json::json!({"error": "pair first"}));
                return;
            }
            let path = {
                let c = match shared.lock() {
                    Ok(c) => c,
                    Err(_) => return,
                };
                crate::vault::backup_dir_for(&c.data_dir, &c.vault_id).join("twofa-latest.2fa")
            };
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let b64 = BASE64.encode(&bytes);
                    respond(
                        stream,
                        200,
                        "OK",
                        "application/octet-stream",
                        b64.as_bytes(),
                    );
                }
                Err(_) => json_resp(stream, 404, "Not Found", serde_json::json!({"error": "no backup yet"})),
            }
            return;
        }
        json_resp(stream, 404, "Not Found", serde_json::json!({"error": "not found"}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_token_scopes() {
        let admin = "a".repeat(40);
        let read = "b".repeat(40);
        assert_eq!(classify_api_scope(&admin, &admin, &read), Some(ApiScope::Admin));
        assert_eq!(classify_api_scope(&read, &admin, &read), Some(ApiScope::Read));
        assert_eq!(classify_api_scope("wrong", &admin, &read), None);
        assert_eq!(classify_api_scope("", &admin, &read), None);
        // 只读令牌为空（旧配置）时不能通过空字符串认证
        assert_eq!(classify_api_scope("", &admin, ""), None);
        assert_eq!(classify_api_scope("x", &admin, ""), None);
        // 长度或内容不同均拒绝
        assert_eq!(classify_api_scope(&admin[..39], &admin, &read), None);
        assert!(!token_eq("", ""));
    }

    #[test]
    fn tls_cert_generation_and_config() {
        let tmp = std::env::temp_dir().join(format!("twofa-tls-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let c = load_or_create_lan_cert(&tmp, "192.168.1.10").unwrap();
        assert!(c.cert_pem.contains("BEGIN CERTIFICATE"));
        assert_eq!(c.fingerprint.split(':').count(), 32);
        let cfg = build_tls_server_config(&c.cert_pem, &c.key_pem).unwrap();
        assert!(Arc::strong_count(&cfg) >= 1);
        let c2 = load_or_create_lan_cert(&tmp, "192.168.1.10").unwrap();
        assert_eq!(c.fingerprint, c2.fingerprint);
        let c3 = load_or_create_lan_cert(&tmp, "192.168.1.11").unwrap();
        assert_ne!(c.fingerprint, c3.fingerprint);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn lan_session_registry_and_cookie() {
        let now = crate::vault::now_ts();
        let mut map = HashMap::new();
        map.insert(
            "tok1".to_string(),
            LanSession {
                id: "id1".into(),
                ip: "10.0.0.2".into(),
                user_agent: "ua".into(),
                created_at: now,
                expires_at: now + 10,
                https: true,
            },
        );
        map.insert(
            "tok2".to_string(),
            LanSession {
                id: "id2".into(),
                ip: "10.0.0.3".into(),
                user_agent: "ua".into(),
                created_at: now - 20,
                expires_at: now - 1,
                https: false,
            },
        );
        prune_lan_sessions(&mut map, now);
        assert_eq!(map.len(), 1);
        assert!(map.contains_key("tok1"));
        let req = Request {
            method: "GET".into(),
            path: "/".into(),
            query: HashMap::new(),
            headers: HashMap::from([(
                "cookie".to_string(),
                "a=1; twofa_lan=tok1; b=2".to_string(),
            )]),
            body: String::new(),
        };
        assert_eq!(cookie_value(&req, "twofa_lan").as_deref(), Some("tok1"));
        assert_eq!(cookie_value(&req, "missing"), None);
    }

    #[test]
    fn lan_pair_request_decision_flow() {
        let id = format!("req-{}", std::process::id());
        if let Ok(mut map) = pair_requests().lock() {
            map.insert(
                id.clone(),
                PendingPair {
                    decision: PairDecision::Pending,
                    expires_at: crate::vault::now_ts() + 60,
                },
            );
        }
        assert!(respond_lan_pair(&id, true));
        assert!(!respond_lan_pair(&id, false));
        assert!(!respond_lan_pair("missing-request", true));
        if let Ok(mut map) = pair_requests().lock() {
            assert!(matches!(map.get(&id).map(|r| r.decision), Some(PairDecision::Allowed)));
            map.remove(&id);
        }
    }

    #[test]
    fn tls_handshake_smoke() {
        let tmp = std::env::temp_dir().join(format!("twofa-tls-smoke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let c = load_or_create_lan_cert(&tmp, "127.0.0.1").unwrap();
        let cfg = build_tls_server_config(&c.cert_pem, &c.key_pem).unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = sock.set_write_timeout(Some(Duration::from_secs(5)));
            let conn = rustls::ServerConnection::new(cfg).unwrap();
            let mut tls = rustls::StreamOwned::new(conn, sock);
            let req = read_request(&mut tls);
            assert!(req.is_some());
            respond(&mut tls, 200, "OK", "text/plain", b"tls-ok");
        });
        let client = reqwest::blocking::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        let resp = client
            .get(format!("https://127.0.0.1:{port}/"))
            .send()
            .unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        assert_eq!(resp.text().unwrap(), "tls-ok");
        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

pub fn spawn_servers(shared: Shared, app: AppHandle) {
    let _ = APP_HANDLE.set(app);
    std::thread::spawn(move || {
        let mut api_listener: Option<TcpListener> = None;
        let mut lan_listener: Option<TcpListener> = None;
        let mut tls_acceptor: Option<Arc<rustls::ServerConfig>> = None;
        let mut last_ports = (0u16, 0u16);
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let (api_enabled, api_port, lan_enabled, lan_https, lan_port, data_dir) = {
                let Ok(c) = shared.lock() else { continue };
                (
                    c.config.api_enabled,
                    c.config.api_port,
                    c.config.lan_enabled,
                    c.config.lan_https,
                    c.config.lan_port,
                    c.data_dir.clone(),
                )
            };
            if last_ports != (api_port, lan_port) {
                api_listener = None;
                lan_listener = None;
                last_ports = (api_port, lan_port);
            }
            if api_enabled && api_listener.is_none() {
                match TcpListener::bind(("127.0.0.1", api_port)) {
                    Ok(l) => {
                        let _ = l.set_nonblocking(true);
                        api_listener = Some(l);
                        crate::diag::log("INFO", &format!("本地 API 已启动 127.0.0.1:{api_port}"));
                    }
                    Err(e) => crate::diag::log("WARN", &format!("本地 API 绑定失败: {e}")),
                }
            } else if !api_enabled {
                api_listener = None;
            }
            if lan_enabled && lan_listener.is_none() {
                match TcpListener::bind(("0.0.0.0", lan_port)) {
                    Ok(l) => {
                        let _ = l.set_nonblocking(true);
                        lan_listener = Some(l);
                        crate::diag::log(
                            "INFO",
                            &format!("局域网看码服务已启动 0.0.0.0:{lan_port}（HTTPS={lan_https}）"),
                        );
                    }
                    Err(e) => crate::diag::log("WARN", &format!("局域网服务绑定失败: {e}")),
                }
            } else if !lan_enabled {
                lan_listener = None;
            }
            if lan_enabled && lan_https && tls_acceptor.is_none() {
                let ip = local_ip();
                match load_or_create_lan_cert(&data_dir, &ip)
                    .and_then(|cert| build_tls_server_config(&cert.cert_pem, &cert.key_pem))
                {
                    Ok(cfg) => {
                        tls_acceptor = Some(cfg);
                        crate::diag::log("INFO", &format!("局域网 HTTPS 已启用，证书 SAN 含 {ip}"));
                    }
                    Err(e) => crate::diag::log("WARN", &format!("局域网 HTTPS 初始化失败: {e}")),
                }
            } else if !lan_enabled || !lan_https {
                tls_acceptor = None;
            }
            for (listener, is_lan_listener) in
                [(api_listener.as_ref(), false), (lan_listener.as_ref(), true)]
            {
                let Some(listener) = listener else { continue };
                loop {
                    match listener.accept() {
                        Ok((stream, addr)) => {
                            let local_port =
                                stream.local_addr().map(|a| a.port()).unwrap_or(0);
                            // 简单限制：仅处理本机/私网来源
                            let ip = addr.ip();
                            let private = ip.is_loopback()
                                || match ip {
                                    std::net::IpAddr::V4(v4) => v4.is_private(),
                                    std::net::IpAddr::V6(v6) => v6.is_loopback(),
                                };
                            if !private {
                                continue;
                            }
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(5000)));
                            let remote_ip = ip.to_string();
                            let s = shared.clone();
                            if is_lan_listener && lan_https {
                                if let Some(cfg) = tls_acceptor.clone() {
                                    if let Ok(conn) = rustls::ServerConnection::new(cfg) {
                                        let mut tls = rustls::StreamOwned::new(conn, stream);
                                        handle_client(
                                            &s,
                                            &mut tls,
                                            &remote_ip,
                                            local_port,
                                            true,
                                        );
                                    }
                                }
                            } else {
                                let mut plain = stream;
                                handle_client(&s, &mut plain, &remote_ip, local_port, false);
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => break,
                    }
                }
            }
        }
    });
}
