//! Steam 账号登录并添加 Steam Guard 令牌。
//!
//! 登录密码、Steam 验证码只发送给 Steam 官方接口（api.steampowered.com），
//! 不写入磁盘、不写入审计/诊断日志；最终只把生成的 shared_secret 以 Base32
//! 交给本机加密保险库保存。

use crate::vault::{self, BackupReport};
use crate::{account_from_input, new_account_id, normalize_input, AccountInput, Shared};
use base64::Engine;
use data_encoding::BASE32_NOPAD;
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use steamguard::accountlinker::{AccountLinkConfirmType, AccountLinker};
use steamguard::protobufs::custom::CAuthentication_BeginAuthSessionViaCredentials_Request_BinaryGuardData;
use steamguard::protobufs::enums::ESessionPersistence;
use steamguard::protobufs::steammessages_auth_steamclient::{
    CAuthentication_AllowedConfirmation, CAuthentication_DeviceDetails,
    CAuthentication_PollAuthSessionStatus_Request,
    CAuthentication_UpdateAuthSessionWithSteamGuardCode_Request, EAuthSessionGuardType,
    EAuthTokenPlatformType,
};
use steamguard::refresher::TokenRefresher;
use steamguard::steamapi::{
    ApiRequest, ApiResponse, AuthenticationClient, BuildableRequest, EResult,
};
use steamguard::token::{Tokens, TwoFactorSecret};
use steamguard::transport::{Transport, TransportError, WebApiTransport};
use steamguard::{
    AccountLinkError, Confirmer, ConfirmerError, ConfirmationId, ExposeSecret,
    FinalizeLinkError, LoginApprover, SteamGuardAccount,
};
use tauri::State;
use zeroize::Zeroizing;

#[derive(Clone, Default)]
pub struct SteamState {
    flow: Arc<Mutex<Option<SteamFlow>>>,
}

#[derive(Clone)]
enum Purpose {
    Add,
    Op { action: String, account_id: String },
}

struct PendingAuth {
    client_id: u64,
    request_id: Vec<u8>,
    steamid: u64,
    account_name: String,
    confirmations: Vec<ConfirmOption>,
    purpose: Purpose,
}

enum SteamFlow {
    AwaitConfirm(PendingAuth),
    AwaitTokens(PendingAuth),
    AwaitEmailLink {
        linker: AccountLinker<SteamTransport>,
        account_name: String,
    },
    AwaitFinalize {
        linker: AccountLinker<SteamTransport>,
        account: Box<SteamGuardAccount>,
        server_time: u64,
        confirm_type: String,
        phone_hint: String,
    },
    AwaitOp {
        tokens: Tokens,
        action: String,
        account_id: String,
        account_name: String,
    },
    AwaitTransferSms {
        tokens: Tokens,
        account_id: String,
    },
}

#[derive(Clone)]
struct ConfirmOption {
    kind: String,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamBeginView {
    account_name: String,
    confirmations: Vec<SteamConfirmOption>,
    interval: f32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamConfirmOption {
    kind: String,
    message: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SteamPollView {
    Pending,
    AwaitEmailConfirm {
        message: String,
    },
    AwaitFinalize {
        confirm_type: String,
        phone_hint: String,
        account_name: String,
    },
    AwaitOp {
        action: String,
        account_id: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamOpResult {
    pub message: String,
    pub report: Option<BackupReport>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SteamConfirmationView {
    pub id: String,
    pub nonce: String,
    pub type_name: String,
    pub headline: String,
    pub summary: String,
    pub creation_time: u64,
    pub icon: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAddResult {
    account_name: String,
    revocation_code: String,
    confirm_type: String,
    report: BackupReport,
}

/// 带重试与多候选回退的 Steam 传输层。
///
/// 国内网络访问 api.steampowered.com / steamcommunity.com 经常超时、被重置，
/// 或只有经过本地加速器代理才通：
/// - 候选通道按「本地/系统代理（SOCKS5 / HTTP）→ 直连」排列，逐个尝试，记住最近成功的通道；
/// - 连接失败、超时、网关返回异常内容时自动重试；
/// - 某个通道网络失败时自动换下一个候选，避免失效代理让整个登录完全不可用。
#[derive(Clone)]
struct SteamTransport {
    candidates: Vec<WebApiTransport>,
    preferred: Arc<AtomicUsize>,
}

impl SteamTransport {
    fn send_with_retry<Req, Res>(
        transport: &WebApiTransport,
        req: &ApiRequest<Req>,
    ) -> Result<ApiResponse<Res>, TransportError>
    where
        Req: BuildableRequest + protobuf::MessageFull,
        Res: protobuf::MessageFull,
    {
        let mut attempt = 1usize;
        loop {
            match transport.send_request(req.clone()) {
                Ok(resp) => return Ok(resp),
                Err(err) => {
                    if attempt >= retry_attempts(&err) {
                        return Err(err);
                    }
                    std::thread::sleep(Duration::from_millis(500 * attempt as u64));
                    attempt += 1;
                }
            }
        }
    }

    /// 最近成功的通道优先，其余候选保持构建顺序（代理 → 直连）。
    fn ordered_candidates(&self) -> Vec<usize> {
        let len = self.candidates.len();
        if len == 0 {
            return Vec::new();
        }
        let preferred = self.preferred.load(Ordering::Relaxed).min(len - 1);
        let mut order = Vec::with_capacity(len);
        order.push(preferred);
        for index in 0..len {
            if index != preferred {
                order.push(index);
            }
        }
        order
    }
}

fn retry_attempts(err: &TransportError) -> usize {
    match err {
        TransportError::NetworkFailure(re) => {
            if re.is_timeout() {
                2
            } else if re.is_connect() || re.is_request() || re.is_body() {
                3
            } else {
                1
            }
        }
        // 网关 / 代理偶发返回 5xx、HTML 错误页或非 protobuf 内容时再试一次。
        TransportError::ProtobufError(_) | TransportError::HeaderParseFailure { .. } => 2,
        _ => 1,
    }
}

fn is_network_ish(err: &TransportError) -> bool {
    matches!(
        err,
        TransportError::NetworkFailure(_)
            | TransportError::ProtobufError(_)
            | TransportError::HeaderParseFailure { .. }
    )
}

impl Transport for SteamTransport {
    fn send_request<Req: BuildableRequest + protobuf::MessageFull, Res: protobuf::MessageFull>(
        &self,
        req: ApiRequest<Req>,
    ) -> Result<ApiResponse<Res>, TransportError> {
        let mut first_error: Option<TransportError> = None;
        for index in self.ordered_candidates() {
            match Self::send_with_retry(&self.candidates[index], &req) {
                Ok(resp) => {
                    self.preferred.store(index, Ordering::Relaxed);
                    return Ok(resp);
                }
                Err(err) => {
                    if is_network_ish(&err) {
                        if first_error.is_none() {
                            first_error = Some(err);
                        }
                        continue;
                    }
                    // 业务错误（例如 401 / 登录失效）不换通道重试。
                    return Err(err);
                }
            }
        }
        Err(first_error.unwrap_or_else(|| {
            TransportError::Unknown(anyhow::anyhow!("没有可用的 Steam 网络通道"))
        }))
    }

    fn close(&mut self) {
        for candidate in &mut self.candidates {
            candidate.close();
        }
    }

    fn innner_http_client(&self) -> anyhow::Result<reqwest::blocking::Client> {
        // steamcommunity.com 在部分网络下直连会被重置：优先使用第一个代理候选（若有）。
        self.candidates[0].innner_http_client()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProxyKind {
    Http,
    Socks5,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProxySpec {
    kind: ProxyKind,
    url: String,
}

impl ProxySpec {
    fn host_port(&self) -> &str {
        let rest = self
            .url
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(&self.url);
        rest.trim_end_matches('/')
    }
}

fn push_unique_spec(specs: &mut Vec<ProxySpec>, spec: Option<ProxySpec>) {
    if let Some(spec) = spec {
        if !specs.iter().any(|existing| existing.url == spec.url) {
            specs.push(spec);
        }
    }
}

fn http_proxy_spec(addr: &str) -> Option<ProxySpec> {
    let addr = addr.trim();
    if addr.is_empty() {
        return None;
    }
    let lower = addr.to_ascii_lowercase();
    if lower.starts_with("socks") {
        return None;
    }
    let url = if lower.starts_with("http://") || lower.starts_with("https://") {
        addr.to_string()
    } else if addr.contains("://") {
        return None;
    } else {
        format!("http://{addr}")
    };
    Some(ProxySpec {
        kind: ProxyKind::Http,
        url,
    })
}

fn socks_proxy_spec(addr: &str) -> Option<ProxySpec> {
    let addr = addr.trim();
    if addr.is_empty() {
        return None;
    }
    let lower = addr.to_ascii_lowercase();
    let rest = if lower.starts_with("socks5h://") {
        &addr[10..]
    } else if lower.starts_with("socks5://") {
        &addr[9..]
    } else if lower.starts_with("socks://") {
        &addr[8..]
    } else if lower.starts_with("socks4://") || lower.starts_with("socks4a://") {
        return None;
    } else if addr.contains("://") {
        return None;
    } else {
        addr
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    Some(ProxySpec {
        kind: ProxyKind::Socks5,
        url: format!("socks5h://{rest}"),
    })
}

fn host_without_port(addr: &str) -> &str {
    let addr = addr.trim();
    if let Some(rest) = addr.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    addr.rsplit_once(':').map(|(host, _)| host).unwrap_or(addr)
}

fn is_loopback_addr(addr: &str) -> bool {
    let host = host_without_port(addr).to_ascii_lowercase();
    host == "localhost" || host == "::1" || host.starts_with("127.")
}

/// 解析 ProxyServer 字符串为有序的代理候选。
///
/// `ProxyServer` 可能是 `127.0.0.1:7890`，也可能是
/// `http=127.0.0.1:7890;https=127.0.0.1:7891;socks=127.0.0.1:7892`。
/// 裸地址同时生成 HTTP 与 SOCKS5 两个候选（Clash 等混合端口两者都支持；
/// 是否优先 SOCKS5 由 `system_proxy_specs` 探测决定，这里保持纯函数便于单测）。
fn parse_proxy_server(server: &str) -> Vec<ProxySpec> {
    let raw = server.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    let mut specs = Vec::new();
    if raw.contains('=') {
        let mut https_addr: Option<&str> = None;
        let mut http_addr: Option<&str> = None;
        let mut socks_addr: Option<&str> = None;
        for part in raw.split(';') {
            let Some((scheme, addr)) = part.split_once('=') else {
                continue;
            };
            let scheme = scheme.trim().to_ascii_lowercase();
            let addr = addr.trim();
            if addr.is_empty() {
                continue;
            }
            match scheme.as_str() {
                "https" => {
                    if https_addr.is_none() {
                        https_addr = Some(addr);
                    }
                }
                "http" => {
                    if http_addr.is_none() {
                        http_addr = Some(addr);
                    }
                }
                "socks" | "socks5" | "socks5h" => {
                    if socks_addr.is_none() {
                        socks_addr = Some(addr);
                    }
                }
                _ => {}
            }
        }
        push_unique_spec(&mut specs, http_proxy_spec(https_addr.or(http_addr).unwrap_or("")));
        push_unique_spec(&mut specs, socks_proxy_spec(socks_addr.unwrap_or("")));
    } else if raw.to_ascii_lowercase().starts_with("socks") {
        push_unique_spec(&mut specs, socks_proxy_spec(raw));
    } else if raw.contains("://") {
        push_unique_spec(&mut specs, http_proxy_spec(raw));
    } else {
        push_unique_spec(&mut specs, http_proxy_spec(raw));
        push_unique_spec(&mut specs, socks_proxy_spec(raw));
    }
    specs
}

/// 对本地代理做一次 SOCKS5 无认证握手，判断它是否支持 SOCKS5。
fn probe_socks5(addr: &str) -> bool {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    let Some((host, port)) = addr.rsplit_once(':') else {
        return false;
    };
    let Ok(port) = port.parse::<u16>() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    let Some(sock) = addrs.into_iter().next() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&sock, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(600)));
    if stream.write_all(&[0x05, 0x01, 0x00]).is_err() {
        return false;
    }
    let mut reply = [0u8; 2];
    stream.read_exact(&mut reply).is_ok() && reply == [0x05, 0x00]
}

/// 读取 Windows 系统代理候选。
///
/// 系统代理开关打开时使用注册表 `ProxyServer`；开关关闭时，Windows 仍可能保留
/// 上次写入的本地代理地址（例如 Clash Verge / mihomo 的混合端口）。不少代理 / 加速器
/// 只给浏览器配置了本地代理而没有打开系统代理开关，因此指向本机回环地址的
/// `ProxyServer` 仍作为候选尝试；未监听时连接失败很快，会自动回退直连。
#[cfg(windows)]
fn system_proxy_specs() -> Vec<ProxySpec> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
    else {
        return Vec::new();
    };
    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    let server: String = key.get_value("ProxyServer").unwrap_or_default();
    let mut specs = parse_proxy_server(&server);

    // 本机地址同时有 HTTP 与 SOCKS5 候选时先探测 SOCKS5；支持则优先（Clash 混合端口上 SOCKS5 更稳）。
    if let Some(http_index) = specs
        .iter()
        .position(|spec| spec.kind == ProxyKind::Http && is_loopback_addr(spec.host_port()))
    {
        let addr = specs[http_index].host_port().to_string();
        if let Some(socks_index) = specs
            .iter()
            .position(|spec| spec.kind == ProxyKind::Socks5 && spec.host_port() == addr)
        {
            if probe_socks5(&addr) {
                let socks = specs.remove(socks_index);
                let insert_at = http_index.min(socks_index);
                specs.insert(insert_at, socks);
            }
        }
    }

    if enabled != 0 {
        return specs;
    }
    specs
        .into_iter()
        .filter(|spec| is_loopback_addr(spec.host_port()))
        .collect()
}

#[cfg(not(windows))]
fn system_proxy_specs() -> Vec<ProxySpec> {
    Vec::new()
}

fn env_proxy_specs() -> Vec<ProxySpec> {
    let mut specs: Vec<ProxySpec> = Vec::new();
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        let raw = match std::env::var(key) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let spec = if raw.to_ascii_lowercase().starts_with("socks") {
            socks_proxy_spec(raw)
        } else {
            http_proxy_spec(raw)
        };
        if let Some(spec) = spec {
            if !specs.iter().any(|existing| existing.url == spec.url) {
                specs.push(spec);
            }
        }
    }
    specs
}

fn build_client(proxy: Option<&str>) -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder()
        .user_agent(format!("TwoFA/{} (Windows)", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(15));
    match proxy {
        Some(proxy) => {
            let parsed = reqwest::Proxy::all(proxy).map_err(|_| "无法初始化网络客户端".to_string())?;
            builder = builder.proxy(parsed);
        }
        // 直连客户端不读取环境变量代理，环境代理已作为显式候选加入。
        None => builder = builder.no_proxy(),
    }
    builder
        .build()
        .map_err(|_| "无法初始化网络客户端".to_string())
}

fn build_transport() -> Result<SteamTransport, String> {
    let mut specs = system_proxy_specs();
    for spec in env_proxy_specs() {
        if !specs.iter().any(|existing| existing.url == spec.url) {
            specs.push(spec);
        }
    }
    let mut candidates: Vec<WebApiTransport> = Vec::new();
    for spec in &specs {
        // 单个代理地址解析失败时跳过，仍保留直连通道。
        if let Ok(client) = build_client(Some(&spec.url)) {
            candidates.push(WebApiTransport::new(client));
        }
    }
    // 直连始终作为最后一个回退候选。
    candidates.push(WebApiTransport::new(build_client(None)?));
    Ok(SteamTransport {
        candidates,
        preferred: Arc::new(AtomicUsize::new(0)),
    })
}

fn map_transport(e: TransportError) -> String {
    match e {
        TransportError::NetworkFailure(ref re) => {
            if re.is_timeout() {
                "连接 Steam 服务器超时，已自动重试仍未成功；请确认网络或 Steam 加速器正常后重试"
                    .into()
            } else if re.is_connect() {
                "无法连接 Steam 服务器（api.steampowered.com），已自动重试；请检查网络或加速器"
                    .into()
            } else {
                "与 Steam 服务器通信失败，请检查网络后重试".into()
            }
        }
        TransportError::Unauthorized => "Steam 登录会话已失效，请重新登录".into(),
        TransportError::HeaderParseFailure { .. } | TransportError::ProtobufError(_) => {
            "Steam 返回了无法识别的响应，请稍后重试".into()
        }
        TransportError::Unknown(_) => "与 Steam 服务器通信失败，请稍后重试".into(),
    }
}

fn eref_msg(r: EResult) -> String {
    match r {
        EResult::InvalidPassword => "Steam 账号或密码不正确".into(),
        EResult::RateLimitExceeded | EResult::AccountLoginDeniedThrottle => {
            "请求过于频繁，Steam 已暂时限制登录，请稍后再试".into()
        }
        EResult::NeedCaptcha => {
            "Steam 要求人机验证，请稍后再试，或先在浏览器登录一次 Steam 后重试".into()
        }
        EResult::Expired | EResult::FileNotFound => {
            "Steam 登录会话已过期，请关闭后重新登录".into()
        }
        EResult::TwoFactorCodeMismatch | EResult::InvalidLoginAuthCode => {
            "Steam 验证码不正确，请重新输入".into()
        }
        EResult::DuplicateRequest => "该登录请求已被确认".into(),
        other => format!("Steam 返回错误（{:?}）", other),
    }
}

fn encrypt_password(
    rsa_resp: &steamguard::protobufs::steammessages_auth_steamclient::CAuthentication_GetPasswordRSAPublicKey_Response,
    password: &str,
) -> Result<String, String> {
    let exponent = rsa::BigUint::parse_bytes(rsa_resp.publickey_exp().as_bytes(), 16)
        .ok_or_else(|| "Steam 公钥格式异常".to_string())?;
    let modulus = rsa::BigUint::parse_bytes(rsa_resp.publickey_mod().as_bytes(), 16)
        .ok_or_else(|| "Steam 公钥格式异常".to_string())?;
    let public_key = rsa::RsaPublicKey::new(modulus, exponent)
        .map_err(|_| "Steam 公钥格式异常".to_string())?;
    let mut rng = rsa::rand_core::OsRng;
    let encrypted = public_key
        .encrypt(&mut rng, rsa::Pkcs1v15Encrypt, password.as_bytes())
        .map_err(|_| "无法加密登录密码".to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(encrypted))
}

fn confirmation_options(list: &[CAuthentication_AllowedConfirmation]) -> Vec<ConfirmOption> {
    let mut out = Vec::new();
    for c in list {
        let kind = match c.confirmation_type() {
            EAuthSessionGuardType::k_EAuthSessionGuardType_EmailCode => "email_code",
            EAuthSessionGuardType::k_EAuthSessionGuardType_DeviceCode => "device_code",
            EAuthSessionGuardType::k_EAuthSessionGuardType_DeviceConfirmation => {
                "device_confirmation"
            }
            EAuthSessionGuardType::k_EAuthSessionGuardType_EmailConfirmation => {
                "email_confirmation"
            }
            EAuthSessionGuardType::k_EAuthSessionGuardType_None => "none",
            _ => continue,
        };
        if out.iter().any(|o: &ConfirmOption| o.kind == kind) {
            continue;
        }
        out.push(ConfirmOption {
            kind: kind.to_string(),
            message: c.associated_message().to_string(),
        });
    }
    out
}

fn guard_type_for(kind: &str) -> Option<EAuthSessionGuardType> {
    match kind {
        "email_code" => Some(EAuthSessionGuardType::k_EAuthSessionGuardType_EmailCode),
        "device_code" => Some(EAuthSessionGuardType::k_EAuthSessionGuardType_DeviceCode),
        _ => None,
    }
}

fn put_flow(state: &SteamState, flow: Option<SteamFlow>) {
    if let Ok(mut g) = state.flow.lock() {
        *g = flow;
    }
}

fn take_flow(state: &SteamState) -> Result<SteamFlow, String> {
    let mut g = state
        .flow
        .lock()
        .map_err(|_| "内部状态异常，请重启应用".to_string())?;
    g.take()
        .ok_or_else(|| "Steam 登录会话不存在或已取消，请重新登录".to_string())
}

fn link_error_message(err: AccountLinkError) -> String {
    match err {
        AccountLinkError::MustProvidePhoneNumber => {
            "该 Steam 账号尚未绑定手机号。Steam 要求先在账号上绑定并验证手机号，才能添加 Steam 令牌。"
                .into()
        }
        AccountLinkError::MustConfirmEmail => {
            "Steam 需要先完成邮箱确认，请点击邮件里的确认链接后重试。".into()
        }
        AccountLinkError::AuthenticatorPresent => {
            "该 Steam 账号已经绑定了 Steam 令牌（手机令牌）。一个账号只能绑定一个令牌；如需转移，请先在 Steam 中移除旧令牌后再试。"
                .into()
        }
        AccountLinkError::RateLimitExceeded => {
            "操作过于频繁，Steam 已限流，请稍后再试。".into()
        }
        AccountLinkError::GenericFailure => {
            "Steam 未能添加令牌：账号可能尚未满足 Steam 的条件（例如需要先在 Steam 绑定并验证手机号）。"
                .into()
        }
        AccountLinkError::UnknownEResult(r) => {
            format!("Steam 未能添加令牌：{}", eref_msg(r))
        }
        AccountLinkError::Unknown(_) => "与 Steam 通信失败，请稍后重试。".into(),
    }
}

enum LinkOutcome {
    Ready(Box<SteamGuardAccount>, u64, String, String),
    EmailConfirm,
    Transient,
}

/// 用已获取的登录令牌调用 AddAuthenticator。
fn try_link(linker: &mut AccountLinker<SteamTransport>) -> Result<LinkOutcome, String> {
    match linker.link() {
        Ok(link) => {
            let server_time = link.server_time();
            let phone_hint = link.phone_number_hint().to_string();
            let confirm_type = match link.confirm_type() {
                AccountLinkConfirmType::Email => "email",
                AccountLinkConfirmType::SMS => "sms",
                AccountLinkConfirmType::Unknown(_) => "unknown",
            }
            .to_string();
            let account = link.into_account();
            Ok(LinkOutcome::Ready(
                Box::new(account),
                server_time,
                confirm_type,
                phone_hint,
            ))
        }
        Err(AccountLinkError::MustConfirmEmail) => Ok(LinkOutcome::EmailConfirm),
        Err(AccountLinkError::Unknown(_)) => Ok(LinkOutcome::Transient),
        Err(e) => Err(link_error_message(e)),
    }
}

async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
pub async fn steam_login_begin(
    state: State<'_, SteamState>,
    account_name: String,
    password: String,
) -> Result<SteamBeginView, String> {
    let flow_slot = state.flow.clone();
    run_blocking(move || begin_auth(flow_slot, account_name, password, Purpose::Add)).await
}

#[tauri::command]
pub async fn steam_op_begin(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
    action: String,
    account_id: String,
    account_name: String,
    password: String,
) -> Result<SteamBeginView, String> {
    if !matches!(
        action.as_str(),
        "remove" | "transfer" | "approve" | "confirmations"
    ) {
        return Err("不支持的 Steam 操作".into());
    }
    {
        let c = shared
            .lock()
            .map_err(|_| "内部状态异常，请重启应用".to_string())?;
        let session = c.session.as_ref().ok_or("保险库已锁定，请先解锁")?;
        let acc = session
            .vault
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .ok_or("找不到对应的 Steam 账户")?;
        if acc.otp_type != "steam" || acc.steam_id == 0 {
            return Err("该账户缺少 Steam 令牌附加信息（可能是旧版本添加或手动导入的）。请重新通过「Steam 登录」添加后再使用高级功能。".into());
        }
    }
    let flow_slot = state.flow.clone();
    let account_name = account_name.trim().to_string();
    run_blocking(move || {
        begin_auth(
            flow_slot,
            account_name,
            password,
            Purpose::Op {
                action,
                account_id,
            },
        )
    })
    .await
}

fn begin_auth(
    flow_slot: Arc<Mutex<Option<SteamFlow>>>,
    account_name: String,
    password: String,
    purpose: Purpose,
) -> Result<SteamBeginView, String> {
    let uname = account_name.trim().to_ascii_lowercase();
    if uname.is_empty() {
        return Err("请填写 Steam 账号名".into());
    }
    if password.is_empty() {
        return Err("请填写 Steam 密码".into());
    }
    let password = Zeroizing::new(password);
    let transport = build_transport()?;
    let mut client = AuthenticationClient::new(transport);
    let rsa = client.fetch_rsa_key(uname.clone()).map_err(map_transport)?;
    if rsa.result() != EResult::OK {
        return Err(eref_msg(rsa.result()));
    }
    let rsa_resp = rsa.into_response_data();
    let encrypted_password = encrypt_password(&rsa_resp, &password)?;

    let mut req = CAuthentication_BeginAuthSessionViaCredentials_Request_BinaryGuardData::new();
    req.set_device_friendly_name("TwoFA Desktop".into());
    req.set_account_name(uname.clone());
    req.set_encrypted_password(encrypted_password);
    req.set_encryption_timestamp(rsa_resp.timestamp());
    req.set_persistence(ESessionPersistence::k_ESessionPersistence_Persistent);
    let mut details = CAuthentication_DeviceDetails::new();
    details.set_device_friendly_name("TwoFA Desktop".into());
    details.set_platform_type(EAuthTokenPlatformType::k_EAuthTokenPlatformType_MobileApp);
    details.set_os_type(-500);
    details.set_gaming_device_type(528);
    req.device_details = Some(details).into();
    req.set_language(0);
    req.set_qos_level(2);

    let resp = client
        .begin_auth_session_via_credentials(req)
        .map_err(map_transport)?;
    if resp.result() != EResult::OK {
        return Err(eref_msg(resp.result()));
    }
    let data = resp.into_response_data();
    let confirmations = confirmation_options(&data.allowed_confirmations);
    let options = confirmations
        .iter()
        .map(|c| SteamConfirmOption {
            kind: c.kind.clone(),
            message: c.message.clone(),
        })
        .collect();
    let interval = if data.interval().is_finite() && data.interval() > 0.0 {
        data.interval()
    } else {
        2.0
    };
    let pending = PendingAuth {
        client_id: data.client_id(),
        request_id: data.request_id().to_vec(),
        steamid: data.steamid(),
        account_name: uname.clone(),
        confirmations,
        purpose,
    };
    let auto_poll = pending.confirmations.is_empty()
        || pending.confirmations.iter().any(|c| c.kind == "none");
    let mut g = flow_slot
        .lock()
        .map_err(|_| "内部状态异常，请重启应用".to_string())?;
    *g = Some(if auto_poll {
        SteamFlow::AwaitTokens(pending)
    } else {
        SteamFlow::AwaitConfirm(pending)
    });
    Ok(SteamBeginView {
        account_name: uname,
        confirmations: options,
        interval,
    })
}

#[tauri::command]
pub async fn steam_login_submit_code(
    state: State<'_, SteamState>,
    guard_type: String,
    code: String,
) -> Result<(), String> {
    let flow_slot = state.flow.clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let flow = take_flow(&st)?;
        let auth = match flow {
            SteamFlow::AwaitConfirm(auth) => auth,
            other => {
                put_flow(&st, Some(other));
                return Err("当前步骤不需要输入验证码".into());
            }
        };
        let Some(gt) = guard_type_for(&guard_type) else {
            put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
            return Err("不支持的验证方式".into());
        };
        if !auth.confirmations.iter().any(|c| c.kind == guard_type) {
            put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
            return Err("当前 Steam 登录不支持该验证方式".into());
        }
        let code = code.trim().to_string();
        if code.is_empty() {
            put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
            return Err("请输入验证码".into());
        }
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
                return Err(e);
            }
        };
        let mut client = AuthenticationClient::new(transport);
        let mut req = CAuthentication_UpdateAuthSessionWithSteamGuardCode_Request::new();
        req.set_client_id(auth.client_id);
        req.set_steamid(auth.steamid);
        req.set_code(code);
        req.set_code_type(gt);
        match client.update_session_with_steam_guard_code(req) {
            Ok(resp) => {
                let r = resp.result();
                if r == EResult::OK || r == EResult::DuplicateRequest {
                    put_flow(&st, Some(SteamFlow::AwaitTokens(auth)));
                    Ok(())
                } else if matches!(
                    r,
                    EResult::Expired | EResult::RateLimitExceeded | EResult::AccountLoginDeniedThrottle
                ) {
                    // 不可恢复，丢弃会话
                    Err(eref_msg(r))
                } else {
                    put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
                    Err(eref_msg(r))
                }
            }
            Err(e) => {
                put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
                Err(map_transport(e))
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn steam_login_poll(state: State<'_, SteamState>) -> Result<SteamPollView, String> {
    let flow_slot = state.flow.clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let flow = take_flow(&st)?;
        let auth = match flow {
            SteamFlow::AwaitTokens(auth) => auth,
            SteamFlow::AwaitConfirm(auth) => {
                put_flow(&st, Some(SteamFlow::AwaitConfirm(auth)));
                return Ok(SteamPollView::Pending);
            }
            SteamFlow::AwaitEmailLink {
                linker,
                account_name,
            } => {
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitEmailLink {
                        linker,
                        account_name,
                    }),
                );
                return Ok(SteamPollView::AwaitEmailConfirm {
                    message: "Steam 已发送确认邮件，请打开邮件并点击确认链接，然后点击「我已完成邮箱确认」。".into(),
                });
            }
            SteamFlow::AwaitFinalize {
                linker,
                account,
                server_time,
                confirm_type,
                phone_hint,
            } => {
                let view = SteamPollView::AwaitFinalize {
                    confirm_type: confirm_type.clone(),
                    phone_hint: phone_hint.clone(),
                    account_name: account.account_name.clone(),
                };
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitFinalize {
                        linker,
                        account,
                        server_time,
                        confirm_type,
                        phone_hint,
                    }),
                );
                return Ok(view);
            }
            SteamFlow::AwaitOp {
                tokens,
                action,
                account_id,
                account_name,
            } => {
                let view = SteamPollView::AwaitOp {
                    action: action.clone(),
                    account_id: account_id.clone(),
                };
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitOp {
                        tokens,
                        action,
                        account_id,
                        account_name,
                    }),
                );
                return Ok(view);
            }
            SteamFlow::AwaitTransferSms {
                tokens,
                account_id,
            } => {
                put_flow(&st, Some(SteamFlow::AwaitTransferSms { tokens, account_id }));
                return Ok(SteamPollView::Pending);
            }
        };

        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                put_flow(&st, Some(SteamFlow::AwaitTokens(auth)));
                return Err(e);
            }
        };
        let mut client = AuthenticationClient::new(transport.clone());
        let mut req = CAuthentication_PollAuthSessionStatus_Request::new();
        req.set_client_id(auth.client_id);
        req.set_request_id(auth.request_id.clone());
        let resp = match client.poll_auth_session(req) {
            Ok(r) => r,
            Err(e) => {
                put_flow(&st, Some(SteamFlow::AwaitTokens(auth)));
                return Err(map_transport(e));
            }
        };
        let r = resp.result();
        if r != EResult::OK {
            if matches!(r, EResult::Expired | EResult::FileNotFound) {
                return Err(eref_msg(r));
            }
            put_flow(&st, Some(SteamFlow::AwaitTokens(auth)));
            return Err(eref_msg(r));
        }
        let mut data = resp.into_response_data();
        let has_access = data.has_access_token() && !data.access_token().is_empty();
        let has_refresh = data.has_refresh_token() && !data.refresh_token().is_empty();
        if !has_access && !has_refresh {
            put_flow(&st, Some(SteamFlow::AwaitTokens(auth)));
            return Ok(SteamPollView::Pending);
        }

        let access = data.take_access_token();
        let refresh = data.take_refresh_token();
        let tokens = if access.is_empty() {
            let mut tokens = Tokens::new(String::new(), refresh);
            let steam_id = match tokens.refresh_token().decode() {
                Ok(j) => j.steam_id(),
                Err(_) => return Err("Steam 返回的登录令牌格式异常，请重新登录".into()),
            };
            let mut refresher = TokenRefresher::new(AuthenticationClient::new(transport.clone()));
            match refresher.refresh(steam_id, &tokens) {
                Ok(new_access) => {
                    tokens.set_access_token(new_access);
                    tokens
                }
                Err(_) => return Err("获取 Steam 访问令牌失败，请重新登录".into()),
            }
        } else {
            Tokens::new(access, refresh)
        };

        let account_name = if data.account_name().is_empty() {
            auth.account_name.clone()
        } else {
            data.account_name().to_string()
        };
        if let Purpose::Op { action, account_id } = auth.purpose {
            let view = SteamPollView::AwaitOp {
                action: action.clone(),
                account_id: account_id.clone(),
            };
            put_flow(
                &st,
                Some(SteamFlow::AwaitOp {
                    tokens,
                    action,
                    account_id,
                    account_name,
                }),
            );
            return Ok(view);
        }
        let mut linker = AccountLinker::new(transport, tokens);
        match try_link(&mut linker) {
            Ok(LinkOutcome::Ready(account, server_time, confirm_type, phone_hint)) => {
                let view = SteamPollView::AwaitFinalize {
                    confirm_type: confirm_type.clone(),
                    phone_hint: phone_hint.clone(),
                    account_name: account.account_name.clone(),
                };
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitFinalize {
                        linker,
                        account,
                        server_time,
                        confirm_type,
                        phone_hint,
                    }),
                );
                Ok(view)
            }
            Ok(LinkOutcome::EmailConfirm) => {
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitEmailLink {
                        linker,
                        account_name,
                    }),
                );
                Ok(SteamPollView::AwaitEmailConfirm {
                    message: "Steam 需要确认你的邮箱：请打开邮箱点击 Steam 发来的确认链接，然后点击下方按钮继续。".into(),
                })
            }
            Ok(LinkOutcome::Transient) => {
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitEmailLink {
                        linker,
                        account_name,
                    }),
                );
                Ok(SteamPollView::AwaitEmailConfirm {
                    message: "与 Steam 通信时出现临时问题。请点击下方按钮重试；如果邮箱里收到 Steam 的确认邮件，请先点击邮件里的确认链接。".into(),
                })
            }
            Err(e) => Err(e),
        }
    })
    .await
}

#[tauri::command]
pub async fn steam_login_retry_link(state: State<'_, SteamState>) -> Result<SteamPollView, String> {
    let flow_slot = state.flow.clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let flow = take_flow(&st)?;
        let (mut linker, account_name) = match flow {
            SteamFlow::AwaitEmailLink {
                linker,
                account_name,
            } => (linker, account_name),
            other => {
                put_flow(&st, Some(other));
                return Err("当前步骤不需要邮箱确认".into());
            }
        };
        match try_link(&mut linker) {
            Ok(LinkOutcome::Ready(account, server_time, confirm_type, phone_hint)) => {
                let view = SteamPollView::AwaitFinalize {
                    confirm_type: confirm_type.clone(),
                    phone_hint: phone_hint.clone(),
                    account_name: account.account_name.clone(),
                };
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitFinalize {
                        linker,
                        account,
                        server_time,
                        confirm_type,
                        phone_hint,
                    }),
                );
                Ok(view)
            }
            Ok(LinkOutcome::EmailConfirm) => {
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitEmailLink {
                        linker,
                        account_name,
                    }),
                );
                Ok(SteamPollView::AwaitEmailConfirm {
                    message: "还没有检测到邮箱确认。请先在邮箱里点击 Steam 的确认链接，然后再点「我已完成邮箱确认」。".into(),
                })
            }
            Ok(LinkOutcome::Transient) => {
                put_flow(
                    &st,
                    Some(SteamFlow::AwaitEmailLink {
                        linker,
                        account_name,
                    }),
                );
                Err("与 Steam 通信失败，请稍后点击「我已完成邮箱确认」重试。".into())
            }
            Err(e) => Err(e),
        }
    })
    .await
}

#[tauri::command]
pub async fn steam_link_finalize(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
    code: String,
) -> Result<SteamAddResult, String> {
    let flow_slot = state.flow.clone();
    let shared = shared.inner().clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let flow = take_flow(&st)?;
        let (mut linker, mut account, mut server_time, confirm_type, phone_hint) = match flow {
            SteamFlow::AwaitFinalize {
                linker,
                account,
                server_time,
                confirm_type,
                phone_hint,
            } => (linker, account, server_time, confirm_type, phone_hint),
            other => {
                put_flow(&st, Some(other));
                return Err("当前步骤不需要确认验证码".into());
            }
        };
        let restore = |st: &SteamState,
                       linker: AccountLinker<SteamTransport>,
                       account: Box<SteamGuardAccount>,
                       server_time: u64,
                       confirm_type: &str,
                       phone_hint: &str| {
            put_flow(
                st,
                Some(SteamFlow::AwaitFinalize {
                    linker,
                    account,
                    server_time,
                    confirm_type: confirm_type.to_string(),
                    phone_hint: phone_hint.to_string(),
                }),
            );
        };
        {
            let c = shared
                .lock()
                .map_err(|_| "内部状态异常，请重启应用".to_string())?;
            if c.session.is_none() {
                restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                return Err("保险库已锁定，请先解锁后重试".into());
            }
        }
        let code = code.trim().to_string();
        if code.is_empty() {
            restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
            let where_ = if confirm_type == "email" { "邮件" } else { "短信" };
            return Err(format!("请输入 Steam 发送到{}的确认验证码", where_));
        }
        let mut tries = 0;
        loop {
            match linker.finalize(server_time, &mut account, code.clone()) {
                Ok(()) => break,
                Err(FinalizeLinkError::WantMore { server_time: s }) => {
                    server_time = s;
                    tries += 1;
                    if tries >= 30 {
                        restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                        return Err("Steam 未接受当前动态码，请检查系统时间后重试".into());
                    }
                }
                Err(FinalizeLinkError::BadSmsCode) => {
                    restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                    let where_ = if confirm_type == "email" { "邮件" } else { "短信" };
                    return Err(format!("确认验证码不正确，请检查{}后重试", where_));
                }
                Err(FinalizeLinkError::TransportError(e)) => {
                    let msg = map_transport(e);
                    restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                    return Err(msg);
                }
                Err(FinalizeLinkError::UnknownEResult(r)) => {
                    restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                    return Err(format!("Steam 确认失败：{}", eref_msg(r)));
                }
                Err(FinalizeLinkError::Unknown(_)) => {
                    restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                    return Err("Steam 确认失败，请稍后重试".into());
                }
            }
        }
        match linker.query_status(&account) {
            Ok(status) => {
                if status.state() == 0 {
                    restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                    return Err("Steam 尚未确认令牌绑定完成，请检查验证码后重试".into());
                }
            }
            Err(e) => {
                let msg = map_transport(e);
                restore(&st, linker, account, server_time, &confirm_type, &phone_hint);
                return Err(msg);
            }
        }

        let account_name = account.account_name.trim().to_string();
        let revocation_code = account.revocation_code.expose_secret().to_string();
        let secret = BASE32_NOPAD.encode(account.shared_secret.expose_secret().as_slice());
        let steam_id_saved = account.steam_id;
        let steam_identity_saved = account.identity_secret.expose_secret().to_string();
        let steam_device_saved = account.device_id.clone();
        drop(linker);
        drop(account);

        let input = AccountInput {
            id: None,
            issuer: "Steam".into(),
            name: if account_name.is_empty() {
                "Steam 账号".into()
            } else {
                account_name.clone()
            },
            secret,
            algorithm: "SHA1".into(),
            digits: 5,
            period: 30,
            note: String::new(),
            otp_type: "steam".into(),
            counter: 0,
            url: "https://steamcommunity.com/".into(),
            group: String::new(),
            tags: Vec::new(),
            pinned: false,
            icon: String::new(),
            icon_color: String::new(),
            secure_note: String::new(),
            offset_secs: 0,
            rotate_days: 0,
        };
        let input = normalize_input(input)?;
        let report = {
            let mut c = shared
                .lock()
                .map_err(|_| "内部状态异常，请重启应用".to_string())?;
            let now = vault::now_ts();
            {
                let session = c.session.as_mut().ok_or("保险库已锁定，请先解锁后重试")?;
                let sort_order = session.vault.accounts.len() as i64;
                let id = new_account_id();
                let mut acc = account_from_input(&input, id, now, sort_order);
                acc.steam_id = steam_id_saved;
                acc.steam_identity_secret = steam_identity_saved;
                acc.steam_device_id = steam_device_saved;
                session.vault.accounts.push(acc);
            }
            c.audit("add-account", "Steam");
            c.persist(false)?
        };
        Ok(SteamAddResult {
            account_name: input.name,
            revocation_code,
            confirm_type,
            report,
        })
    })
    .await
}

#[tauri::command]
pub fn steam_login_cancel(state: State<'_, SteamState>) -> Result<(), String> {
    put_flow(&state, None);
    Ok(())
}

// ---------------------------------------------------------------------------
// Steam 高级操作：移除令牌、转移令牌、批准登录、交易确认
// ---------------------------------------------------------------------------

fn decode_base32(secret: &str) -> Result<Vec<u8>, String> {
    let clean: String = secret
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase();
    let mut out = Vec::new();
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for ch in clean.chars() {
        let v = match ch {
            'A'..='Z' => ch as u32 - 'A' as u32,
            '2'..='7' => ch as u32 - '2' as u32 + 26,
            _ => continue,
        };
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn find_steam_account(shared: &Shared, id: &str) -> Result<vault::Account, String> {
    let c = shared
        .lock()
        .map_err(|_| "内部状态异常，请重启应用".to_string())?;
    let session = c.session.as_ref().ok_or("保险库已锁定，请先解锁")?;
    session
        .vault
        .accounts
        .iter()
        .find(|a| a.id == id)
        .cloned()
        .ok_or_else(|| "找不到对应的 Steam 账户".to_string())
}

fn guard_account_from(a: &vault::Account, tokens: Tokens) -> Result<SteamGuardAccount, String> {
    if a.otp_type != "steam" || a.steam_id == 0 {
        return Err("该账户缺少 Steam 令牌附加信息（可能是旧版本添加或手动导入的）。请重新通过「Steam 登录」添加后再使用高级功能。".into());
    }
    let bytes = decode_base32(&a.secret)?;
    if bytes.is_empty() {
        return Err("该账户的 Steam 密钥为空".into());
    }
    Ok(SteamGuardAccount {
        account_name: a.name.clone(),
        steam_id: a.steam_id,
        serial_number: String::new(),
        revocation_code: String::new().into(),
        shared_secret: TwoFactorSecret::from_bytes(bytes),
        token_gid: String::new(),
        identity_secret: a.steam_identity_secret.clone().into(),
        uri: String::new().into(),
        device_id: a.steam_device_id.clone(),
        secret_1: String::new().into(),
        tokens: Some(tokens),
    })
}

fn op_flow(st: &SteamState, want: &str) -> Result<(Tokens, String, String), String> {
    let flow = take_flow(st)?;
    match flow {
        SteamFlow::AwaitOp {
            tokens,
            action,
            account_id,
            account_name,
        } => {
            if action != want {
                put_flow(
                    st,
                    Some(SteamFlow::AwaitOp {
                        tokens,
                        action,
                        account_id,
                        account_name,
                    }),
                );
                return Err("当前 Steam 操作类型不匹配，请重新开始".into());
            }
            Ok((tokens, account_id, account_name))
        }
        other => {
            put_flow(st, Some(other));
            Err("当前 Steam 会话不在可执行操作的状态，请重新登录".into())
        }
    }
}

fn restore_op(st: &SteamState, tokens: Tokens, action: &str, account_id: &str, account_name: &str) {
    put_flow(
        st,
        Some(SteamFlow::AwaitOp {
            tokens,
            action: action.to_string(),
            account_id: account_id.to_string(),
            account_name: account_name.to_string(),
        }),
    );
}

fn map_confirmer_error(e: ConfirmerError) -> String {
    match e {
        ConfirmerError::InvalidTokens => "Steam 登录会话已失效，请重新登录".into(),
        ConfirmerError::NetworkFailure(re) => {
            if re.is_timeout() {
                "连接 Steam 超时，已自动重试仍未成功；请确认网络或 Steam 加速器正常后重试"
                    .into()
            } else {
                "与 Steam 通信失败，请检查网络后重试".into()
            }
        }
        ConfirmerError::RemoteFailureWithMessage(m) => format!("Steam 返回：{m}"),
        ConfirmerError::RemoteFailure => "Steam 确认服务暂时不可用，请稍后再试".into(),
        ConfirmerError::DeserializeError(_) => "Steam 返回了无法识别的确认数据，请稍后重试".into(),
        ConfirmerError::Unknown(_) => "Steam 确认操作失败，请稍后重试".into(),
    }
}

fn map_steam_text_error(prefix: &str, raw: &str) -> String {
    let low = raw.to_ascii_lowercase();
    if low.contains("unauthorized") || low.contains("invalid tokens") {
        return "Steam 登录会话已失效，请重新登录".into();
    }
    if low.contains("incorrect revocation code") {
        return "撤销代码不正确或已失效，请核对 R 开头的撤销代码".into();
    }
    if low.contains("expired") {
        return "Steam 请求已过期，请重新开始".into();
    }
    if low.contains("already been used") || low.contains("duplicate") {
        return "该登录请求已被确认或已失效，请在另一端重新发起".into();
    }
    if low.contains("phone") {
        format!("{prefix}：Steam 要求账号先绑定手机号")
    } else {
        format!("{prefix}：{raw}")
    }
}

#[tauri::command]
pub async fn steam_op_remove(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
    revocation_code: String,
) -> Result<SteamOpResult, String> {
    let flow_slot = state.flow.clone();
    let shared = shared.inner().clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let (tokens, account_id, account_name) = op_flow(&st, "remove")?;
        let rev = revocation_code.trim().to_string();
        let restore = |st: &SteamState, tokens: Tokens| {
            restore_op(st, tokens, "remove", &account_id, &account_name);
        };
        if rev.is_empty() {
            restore(&st, tokens);
            return Err("请输入撤销代码（R#####）".into());
        }
        let acc = match find_steam_account(&shared, &account_id) {
            Ok(a) => a,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let linker = AccountLinker::new(transport, tokens.clone());
        if let Err(e) = linker.remove_authenticator(Some(&rev)) {
            restore(&st, tokens);
            return Err(map_steam_text_error("移除 Steam 令牌失败", &format!("{e}")));
        }
        let report = {
            let mut c = shared
                .lock()
                .map_err(|_| "内部状态异常，请重启应用".to_string())?;
            {
                let session = c.session.as_mut().ok_or("保险库已锁定，请先解锁")?;
                session.vault.accounts.retain(|a| a.id != acc.id);
            }
            c.audit("steam-remove", &acc.name);
            c.persist(false)?
        };
        Ok(SteamOpResult {
            message: format!("已移除 Steam 账号「{}」的令牌，并已从保险库删除该账户", acc.name),
            report: Some(report),
        })
    })
    .await
}

#[tauri::command]
pub async fn steam_op_transfer_start(state: State<'_, SteamState>) -> Result<(), String> {
    let flow_slot = state.flow.clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let (tokens, account_id, account_name) = op_flow(&st, "transfer")?;
        let restore = |st: &SteamState, tokens: Tokens| {
            restore_op(st, tokens, "transfer", &account_id, &account_name);
        };
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let mut linker = AccountLinker::new(transport, tokens.clone());
        if let Err(e) = linker.transfer_start() {
            restore(&st, tokens);
            return Err(map_steam_text_error("开始转移 Steam 令牌失败", &format!("{e}")));
        }
        put_flow(
            &st,
            Some(SteamFlow::AwaitTransferSms {
                tokens,
                account_id,
            }),
        );
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn steam_op_transfer_finish(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
    sms_code: String,
) -> Result<SteamAddResult, String> {
    let flow_slot = state.flow.clone();
    let shared = shared.inner().clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let flow = take_flow(&st)?;
        let (tokens, account_id) = match flow {
            SteamFlow::AwaitTransferSms {
                tokens,
                account_id,
            } => (tokens, account_id),
            other => {
                put_flow(&st, Some(other));
                return Err("当前步骤不需要输入短信验证码".into());
            }
        };
        let restore = |st: &SteamState, tokens: Tokens| {
            put_flow(
                st,
                Some(SteamFlow::AwaitTransferSms {
                    tokens,
                    account_id: account_id.clone(),
                }),
            );
        };
        let code = sms_code.trim().to_string();
        if code.is_empty() {
            restore(&st, tokens);
            return Err("请输入 Steam 发送到手机的短信验证码".into());
        }
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let mut linker = AccountLinker::new(transport, tokens.clone());
        let account = match linker.transfer_finish(code) {
            Ok(acc) => acc,
            Err(e) => {
                let raw = format!("{e}");
                let msg = if raw.to_ascii_lowercase().contains("invalid")
                    || raw.to_ascii_lowercase().contains("code")
                    || raw.to_ascii_lowercase().contains("twofactor")
                {
                    "短信验证码不正确，请重新输入".to_string()
                } else {
                    map_steam_text_error("转移 Steam 令牌失败", &raw)
                };
                restore(&st, tokens);
                return Err(msg);
            }
        };
        drop(linker);
        let account_name = account.account_name.trim().to_string();
        let revocation_code = account.revocation_code.expose_secret().to_string();
        let secret = BASE32_NOPAD.encode(account.shared_secret.expose_secret().as_slice());
        let steam_id_saved = account.steam_id;
        let steam_identity_saved = account.identity_secret.expose_secret().to_string();
        let steam_device_saved = account.device_id.clone();

        let (report, display_name) = {
            let mut c = shared
                .lock()
                .map_err(|_| "内部状态异常，请重启应用".to_string())?;
            let now = vault::now_ts();
            let report;
            let display_name;
            {
                let session = c.session.as_mut().ok_or("保险库已锁定，请先解锁")?;
                if let Some(existing) = session.vault.accounts.iter_mut().find(|a| a.id == account_id) {
                    existing.secret = secret;
                    existing.otp_type = "steam".into();
                    existing.digits = 5;
                    existing.period = 30;
                    existing.algorithm = "SHA1".into();
                    existing.url = "https://steamcommunity.com/".into();
                    existing.steam_id = steam_id_saved;
                    existing.steam_identity_secret = steam_identity_saved;
                    existing.steam_device_id = steam_device_saved;
                    existing.updated_at = now;
                    display_name = existing.name.clone();
                } else {
                    let input = normalize_input(AccountInput {
                        id: None,
                        issuer: "Steam".into(),
                        name: if account_name.is_empty() {
                            "Steam 账号".into()
                        } else {
                            account_name.clone()
                        },
                        secret,
                        algorithm: "SHA1".into(),
                        digits: 5,
                        period: 30,
                        note: String::new(),
                        otp_type: "steam".into(),
                        counter: 0,
                        url: "https://steamcommunity.com/".into(),
                        group: String::new(),
                        tags: Vec::new(),
                        pinned: false,
                        icon: String::new(),
                        icon_color: String::new(),
                        secure_note: String::new(),
                        offset_secs: 0,
                        rotate_days: 0,
                    })?;
                    let sort_order = session.vault.accounts.len() as i64;
                    let id = new_account_id();
                    let mut acc = account_from_input(&input, id, now, sort_order);
                    acc.steam_id = steam_id_saved;
                    acc.steam_identity_secret = steam_identity_saved;
                    acc.steam_device_id = steam_device_saved;
                    display_name = input.name.clone();
                    session.vault.accounts.push(acc);
                }
            }
            c.audit("steam-transfer", &display_name);
            report = c.persist(false)?;
            (report, display_name)
        };
        Ok(SteamAddResult {
            account_name: display_name,
            revocation_code,
            confirm_type: "sms".into(),
            report,
        })
    })
    .await
}

#[tauri::command]
pub async fn steam_op_approve(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
    challenge_url: String,
) -> Result<SteamOpResult, String> {
    let flow_slot = state.flow.clone();
    let shared = shared.inner().clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let (tokens, account_id, account_name) = op_flow(&st, "approve")?;
        let restore = |st: &SteamState, tokens: Tokens| {
            restore_op(st, tokens, "approve", &account_id, &account_name);
        };
        let url = challenge_url.trim().to_string();
        if url.is_empty() {
            restore(&st, tokens);
            return Err("请粘贴或扫描 Steam 登录二维码内容（https://s.team/q/... 链接）".into());
        }
        let acc = match find_steam_account(&shared, &account_id) {
            Ok(a) => a,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let guard = match guard_account_from(&acc, tokens.clone()) {
            Ok(g) => g,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let mut approver = LoginApprover::new(transport, &tokens);
        if let Err(e) = approver.approve_from_challenge_url(
            &guard,
            url.as_str(),
            ESessionPersistence::k_ESessionPersistence_Persistent,
        ) {
            restore(&st, tokens);
            let raw = format!("{e}");
            if raw.to_ascii_lowercase().contains("invalid challenge url") {
                return Err("链接格式无效：需要 Steam 登录二维码里的 https://s.team/q/... 链接".into());
            }
            return Err(map_steam_text_error("批准登录失败", &raw));
        }
        drop(approver);
        restore(&st, tokens);
        if let Ok(c) = shared.lock() {
            c.audit("steam-approve", &acc.name);
        }
        Ok(SteamOpResult {
            message: "已批准该次 Steam 登录".into(),
            report: None,
        })
    })
    .await
}

#[tauri::command]
pub async fn steam_op_confirmations(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
) -> Result<Vec<SteamConfirmationView>, String> {
    let flow_slot = state.flow.clone();
    let shared = shared.inner().clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let (tokens, account_id, account_name) = op_flow(&st, "confirmations")?;
        let restore = |st: &SteamState, tokens: Tokens| {
            restore_op(st, tokens, "confirmations", &account_id, &account_name);
        };
        let acc = match find_steam_account(&shared, &account_id) {
            Ok(a) => a,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        if acc.steam_identity_secret.is_empty() || acc.steam_device_id.is_empty() {
            restore(&st, tokens);
            return Err("该账户没有保存交易确认所需的信息（identity_secret / device_id）。请重新通过「Steam 登录」添加令牌。".into());
        }
        let guard = match guard_account_from(&acc, tokens.clone()) {
            Ok(g) => g,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let confirmer = Confirmer::new(transport, &guard);
        let list = match confirmer.get_confirmations() {
            Ok(l) => l,
            Err(e) => {
                restore(&st, tokens);
                return Err(map_confirmer_error(e));
            }
        };
        restore(&st, tokens);
        Ok(list
            .into_iter()
            .map(|c| SteamConfirmationView {
                id: c.id,
                nonce: c.nonce,
                type_name: c.type_name,
                headline: c.headline,
                summary: c.summary.join(" · "),
                creation_time: c.creation_time,
                icon: c.icon,
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn steam_op_confirmation(
    shared: State<'_, Shared>,
    state: State<'_, SteamState>,
    id: String,
    nonce: String,
    accept: bool,
) -> Result<SteamOpResult, String> {
    let flow_slot = state.flow.clone();
    let shared = shared.inner().clone();
    run_blocking(move || {
        let st = SteamState { flow: flow_slot };
        let (tokens, account_id, account_name) = op_flow(&st, "confirmations")?;
        let restore = |st: &SteamState, tokens: Tokens| {
            restore_op(st, tokens, "confirmations", &account_id, &account_name);
        };
        let acc = match find_steam_account(&shared, &account_id) {
            Ok(a) => a,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let guard = match guard_account_from(&acc, tokens.clone()) {
            Ok(g) => g,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let transport = match build_transport() {
            Ok(t) => t,
            Err(e) => {
                restore(&st, tokens);
                return Err(e);
            }
        };
        let confirmer = Confirmer::new(transport, &guard);
        let cid = ConfirmationId::new(&id, &nonce);
        let res = if accept {
            confirmer.accept_confirmation(cid)
        } else {
            confirmer.deny_confirmation(cid)
        };
        restore(&st, tokens);
        if let Err(e) = res {
            return Err(map_confirmer_error(e));
        }
        if let Ok(c) = shared.lock() {
            c.audit("steam-confirm", if accept { "accepted" } else { "denied" });
        }
        Ok(SteamOpResult {
            message: if accept {
                "已接受该确认".into()
            } else {
                "已拒绝该确认".into()
            },
            report: None,
        })
    })
    .await
}

/// 从剪贴板文本或二维码内容中提取 Steam 登录批准链接（仅接受 s.team）。
pub fn extract_challenge_link(text: &str) -> Option<String> {
    let t = text.trim();
    if t.len() <= 2048 && (t.starts_with("https://s.team/") || t.starts_with("http://s.team/")) {
        return Some(t.to_string());
    }
    for tok in t.split_whitespace() {
        for prefix in ["https://s.team/", "http://s.team/"] {
            if let Some(idx) = tok.find(prefix) {
                let cleaned = tok[idx..].trim_end_matches(|c| {
                    matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '，' | '。' | '；' | '、' | ',')
                });
                if cleaned.len() <= 2048 && cleaned.len() > prefix.len() {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::totp;

    #[test]
    fn extracts_steam_challenge_links() {
        assert_eq!(
            extract_challenge_link("https://s.team/q/1/1234567890").as_deref(),
            Some("https://s.team/q/1/1234567890")
        );
        assert_eq!(
            extract_challenge_link("扫码登录：https://s.team/q/2/abcDEF_-123 。").as_deref(),
            Some("https://s.team/q/2/abcDEF_-123")
        );
        assert_eq!(extract_challenge_link("https://evil.example/s.team/q/1"), None);
        assert_eq!(extract_challenge_link(""), None);
    }

    #[test]
    fn steam_secret_base32_matches_crate_codes() {
        let bytes: Vec<u8> = (0u8..20)
            .map(|i| i.wrapping_mul(37).wrapping_add(11))
            .collect();
        let secret = steamguard::token::TwoFactorSecret::from_bytes(bytes.clone());
        let b32 = BASE32_NOPAD.encode(&bytes);
        for t in [0u64, 30, 1_700_000_000, 1_700_000_029, 1_800_000_000] {
            let expected = secret.generate_code(t);
            let (got, rem) = totp::generate_steam(&b32, 30, t).unwrap();
            assert_eq!(got, expected, "t={t}");
            assert_eq!(rem, 30 - (t % 30) as u32);
        }
    }

    #[test]
    fn guard_type_mapping() {
        assert_eq!(
            guard_type_for("email_code"),
            Some(EAuthSessionGuardType::k_EAuthSessionGuardType_EmailCode)
        );
        assert_eq!(
            guard_type_for("device_code"),
            Some(EAuthSessionGuardType::k_EAuthSessionGuardType_DeviceCode)
        );
        assert_eq!(guard_type_for("email_confirmation"), None);
        assert!(eref_msg(EResult::InvalidPassword).contains("密码"));
        assert!(link_error_message(AccountLinkError::AuthenticatorPresent).contains("已经绑定"));
    }

    fn proxy_spec_urls(server: &str) -> Vec<String> {
        parse_proxy_server(server)
            .into_iter()
            .map(|spec| spec.url)
            .collect()
    }

    #[test]
    fn parses_windows_proxy_server_values() {
        assert_eq!(
            proxy_spec_urls("127.0.0.1:7890"),
            vec!["http://127.0.0.1:7890", "socks5h://127.0.0.1:7890"]
        );
        assert_eq!(
            proxy_spec_urls("http=127.0.0.1:7890;https=127.0.0.1:7891;socks=127.0.0.1:7892"),
            vec!["http://127.0.0.1:7891", "socks5h://127.0.0.1:7892"]
        );
        assert_eq!(
            proxy_spec_urls("http=127.0.0.1:7890"),
            vec!["http://127.0.0.1:7890"]
        );
        assert_eq!(
            proxy_spec_urls("socks=127.0.0.1:1080"),
            vec!["socks5h://127.0.0.1:1080"]
        );
        assert_eq!(
            proxy_spec_urls("socks5://127.0.0.1:1080"),
            vec!["socks5h://127.0.0.1:1080"]
        );
        assert_eq!(proxy_spec_urls("  "), Vec::<String>::new());
        assert_eq!(
            proxy_spec_urls("http://proxy.local:8080"),
            vec!["http://proxy.local:8080"]
        );
        assert!(is_loopback_addr("127.0.0.1:7897"));
        assert!(is_loopback_addr("localhost:7890"));
        assert!(is_loopback_addr("[::1]:7890"));
        assert!(!is_loopback_addr("proxy.local:8080"));
    }
}
