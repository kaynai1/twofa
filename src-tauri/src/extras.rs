//! 体检、加密分享、Shamir 分片、更新下载与导出互操作。

use crate::crypto;
use crate::vault::{now_ts, Account, Core};
use data_encoding::BASE64;
use rand::RngCore;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::{Zeroize, Zeroizing};

// ---------------------------------------------------------------------------
// 密钥健康检查
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HealthIssue {
    pub id: String,
    pub label: String,
    pub severity: String, // "warn" | "info"
    pub kind: String,
    pub message: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub checked_at: i64,
    pub accounts: usize,
    pub issues: Vec<HealthIssue>,
    pub duplicate_groups: Vec<Vec<String>>,
}

pub fn health_report(c: &Core) -> Result<HealthReport, String> {
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let now = now_ts();
    let mut issues: Vec<HealthIssue> = Vec::new();
    let mut by_secret: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    for a in &session.vault.accounts {
        let label = if a.issuer.is_empty() && a.name.is_empty() {
            "未命名".to_string()
        } else if a.issuer.is_empty() {
            a.name.clone()
        } else if a.name.is_empty() {
            a.issuer.clone()
        } else {
            format!("{} · {}", a.issuer, a.name)
        };
        let secret_clean: String = a
            .secret
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .collect();
        let secret_clean = secret_clean.to_ascii_uppercase();
        by_secret.entry(secret_clean.clone()).or_default().push(a.id.clone());
        let is_base32 = secret_clean
            .chars()
            .all(|ch| (ch as u8).is_ascii_uppercase() || (b'2'..=b'7').contains(&(ch as u8)) || ch.is_ascii_digit());
        if secret_clean.len() < 16 {
            issues.push(HealthIssue {
                id: a.id.clone(),
                label: label.clone(),
                severity: "warn".into(),
                kind: "short-secret".into(),
                message: format!("密钥长度偏短（{} 个字符），建议至少 16 个 Base32 字符（80 位）", secret_clean.len()),
            });
        }
        if !is_base32 {
            issues.push(HealthIssue {
                id: a.id.clone(),
                label: label.clone(),
                severity: "warn".into(),
                kind: "bad-secret".into(),
                message: "密钥含有 Base32 之外的字符，可能无法被部分验证器接受".into(),
            });
        }
        let digits = if a.digits == 0 { 6 } else { a.digits };
        match a.otp_type.as_str() {
            "steam" => {
                if digits != 5 {
                    issues.push(HealthIssue {
                        id: a.id.clone(),
                        label: label.clone(),
                        severity: "info".into(),
                        kind: "unusual-param".into(),
                        message: "Steam 令牌固定为 5 位，当前位数设置不会生效".into(),
                    });
                }
            }
            "hotp" => {
                if digits != 6 && digits != 8 {
                    issues.push(HealthIssue {
                        id: a.id.clone(),
                        label: label.clone(),
                        severity: "info".into(),
                        kind: "unusual-param".into(),
                        message: format!("非常规 HOTP 位数（{digits} 位）"),
                    });
                }
            }
            _ => {
                if digits != 6 && digits != 8 {
                    issues.push(HealthIssue {
                        id: a.id.clone(),
                        label: label.clone(),
                        severity: "info".into(),
                        kind: "unusual-param".into(),
                        message: format!("非常规动态码位数（{digits} 位）"),
                    });
                }
                if a.period != 30 && a.period != 60 {
                    issues.push(HealthIssue {
                        id: a.id.clone(),
                        label: label.clone(),
                        severity: "info".into(),
                        kind: "unusual-param".into(),
                        message: format!("非常规周期（{} 秒）", a.period),
                    });
                }
            }
        }
        if a.last_used_at > 0 && now - a.last_used_at > 180 * 86_400 {
            let days = (now - a.last_used_at) / 86_400;
            issues.push(HealthIssue {
                id: a.id.clone(),
                label: label.clone(),
                severity: "info".into(),
                kind: "stale".into(),
                message: format!("已 {days} 天未使用，如果不再需要可以移除以缩小暴露面"),
            });
        }
    }
    let duplicate_groups: Vec<Vec<String>> = by_secret
        .into_iter()
        .filter(|(k, v)| !k.is_empty() && v.len() > 1)
        .map(|(_, v)| v)
        .collect();
    Ok(HealthReport {
        checked_at: now,
        accounts: session.vault.accounts.len(),
        issues,
        duplicate_groups,
    })
}

// ---------------------------------------------------------------------------
// 加密分享二维码
// ---------------------------------------------------------------------------

pub const SHARE_PREFIX: &str = "twofa-enc:v1:";

pub fn encrypt_share(c: &Core, ids: &[String], password: &str) -> Result<String, String> {
    if password.chars().count() < 6 {
        return Err("分享密码至少需要 6 个字符".into());
    }
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let accounts: Vec<Account> = session
        .vault
        .accounts
        .iter()
        .filter(|a| ids.is_empty() || ids.contains(&a.id))
        .cloned()
        .collect();
    if accounts.is_empty() {
        return Err("没有选中任何账户".into());
    }
    if accounts.len() > 10 {
        return Err("加密分享二维码最多打包 10 个账户，账户较多时请改用加密子集文件".into());
    }
    let mut vault = crate::vault::VaultData::new();
    vault.accounts = accounts;
    let plaintext = Zeroizing::new(
        serde_json::to_vec(&vault).map_err(|e| format!("序列化失败: {e}"))?,
    );
    let salt = crypto::random_salt();
    let kdf = crypto::KdfParams::default();
    let key = crypto::derive_key(password, &salt, &kdf)?;
    let bytes = crypto::encrypt(&key, &salt, &kdf, &plaintext)?;
    Ok(format!("{SHARE_PREFIX}{}", BASE64.encode(&bytes)))
}

pub fn decrypt_share(text: &str, password: &str) -> Result<Vec<String>, String> {
    let trimmed = text.trim();
    let b64 = trimmed
        .strip_prefix(SHARE_PREFIX)
        .ok_or("不是 TwoFA 加密分享二维码内容")?;
    let bytes = BASE64
        .decode(b64.as_bytes())
        .map_err(|_| "加密分享数据损坏".to_string())?;
    let (_, _, _, plaintext) = crypto::open_with_password(password, &bytes)
        .map_err(|_| "分享密码不正确，或分享内容已损坏".to_string())?;
    let vault: crate::vault::VaultData =
        serde_json::from_slice(&plaintext).map_err(|_| "分享内容格式无效".to_string())?;
    let uris = vault
        .accounts
        .iter()
        .map(crate::batch::build_otpauth_uri)
        .collect();
    Ok(uris)
}

// ---------------------------------------------------------------------------
// Shamir 秘密分享（GF(256)）
// ---------------------------------------------------------------------------

const SHAMIR_TAG: &str = "TFS1";

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if b & 1 != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

fn gf_pow(mut a: u8, mut e: u16) -> u8 {
    let mut r = 1u8;
    while e > 0 {
        if e & 1 != 0 {
            r = gf_mul(r, a);
        }
        a = gf_mul(a, a);
        e >>= 1;
    }
    r
}

fn gf_inv(a: u8) -> u8 {
    // a^254 in GF(2^8)
    gf_pow(a, 254)
}

fn gf_div(a: u8, b: u8) -> u8 {
    gf_mul(a, gf_inv(b))
}

pub fn shamir_split(secret: &[u8], threshold: usize, shares: usize) -> Result<Vec<String>, String> {
    if secret.is_empty() {
        return Err("待拆分的密钥不能为空".into());
    }
    if threshold < 2 || shares < threshold || shares > 255 {
        return Err("需要满足 2 ≤ 门槛 ≤ 份数 ≤ 255".into());
    }
    let mut rng = rand::thread_rng();
    let mut out = vec![Vec::<u8>::new(); shares];
    for (byte_idx, &s) in secret.iter().enumerate() {
        let mut coeffs = vec![s];
        for _ in 1..threshold {
            coeffs.push(rng.next_u32() as u8);
        }
        for (i, share) in out.iter_mut().enumerate() {
            let x = (i + 1) as u8;
            let mut y = 0u8;
            // Horner: ((c_{t-1}*x + c_{t-2})*x + ...)*x + c_0
            for c in coeffs.iter().rev() {
                y = gf_mul(y, x) ^ *c;
            }
            let _ = byte_idx;
            share.push(y);
        }
    }
    Ok(out
        .into_iter()
        .enumerate()
        .map(|(i, ys)| format!("{SHAMIR_TAG}-{}-{}-{}", i + 1, threshold, hex_encode(&ys)))
        .collect())
}

pub fn shamir_combine(shares: &[String]) -> Result<Vec<u8>, String> {
    let mut parsed: Vec<(u8, usize, Vec<u8>)> = Vec::new();
    for raw in shares {
        let s = raw.trim();
        if s.is_empty() {
            continue;
        }
        let parts: Vec<&str> = s.split('-').collect();
        if parts.len() != 4 || parts[0] != SHAMIR_TAG {
            return Err("分片格式无效（应为 TFS1-序号-门槛-数据）".into());
        }
        let x: u8 = parts[1].parse().map_err(|_| "分片序号无效".to_string())?;
        let threshold: usize = parts[2].parse().map_err(|_| "分片门槛无效".to_string())?;
        if x == 0 {
            return Err("分片序号不能为 0".into());
        }
        let data = hex_decode(parts[3])?;
        if let Some(prev) = parsed.iter().find(|(px, _, _)| *px == x) {
            let _ = prev;
            return Err(format!("分片序号 {x} 重复"));
        }
        parsed.push((x, threshold, data));
    }
    if parsed.is_empty() {
        return Err("请至少提供一个分片".into());
    }
    let threshold = parsed[0].1;
    if threshold < 2 {
        return Err("分片门槛无效".into());
    }
    if parsed.len() < threshold {
        return Err(format!("至少需要 {threshold} 个不同分片才能恢复，当前只有 {} 个", parsed.len()));
    }
    let len = parsed[0].2.len();
    if parsed.iter().any(|(_, _, d)| d.len() != len) {
        return Err("分片长度不一致".into());
    }
    let use_shares: Vec<&(u8, usize, Vec<u8>)> = parsed.iter().take(threshold).collect();
    let mut out = vec![0u8; len];
    for idx in 0..len {
        let mut acc = 0u8;
        for (i, (xi, _, di)) in use_shares.iter().enumerate() {
            let xi = *xi;
            let yi = di[idx];
            let mut num = 1u8;
            let mut den = 1u8;
            for (j, (xj, _, _)) in use_shares.iter().enumerate() {
                if i == j {
                    continue;
                }
                let xj = *xj;
                num = gf_mul(num, xj);
                den = gf_mul(den, xi ^ xj);
            }
            acc ^= gf_mul(yi, gf_div(num, den));
        }
        out[idx] = acc;
    }
    Ok(out)
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("分片数据长度无效".into());
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char).to_digit(16).ok_or("分片数据不是有效十六进制")?;
        let lo = (bytes[i + 1] as char).to_digit(16).ok_or("分片数据不是有效十六进制")?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 自动更新：检查更新源（GitHub Release API 或自定义 latest.json）
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSource {
    pub version: String,
    pub url: Option<String>,
    /// GitHub Release 资产的 API 地址（api.github.com）。github.com 直连被阻断时用它下载。
    pub api_url: Option<String>,
    pub file_name: Option<String>,
    pub sha256: Option<String>,
    pub notes: String,
    pub page_url: Option<String>,
}

/// 解析更新源 JSON。兼容两种格式：
/// - GitHub Release API：`{"tag_name":"v0.2.0","body":"...","html_url":"...","assets":[{"name":"...","browser_download_url":"...","digest":"sha256:..."}]}`
/// - 自定义 latest.json：`{"version":"0.2.0","url":"...","sha256":"...","notes":"..."}`
pub fn parse_update_source(text: &str) -> Result<UpdateSource, String> {
    let v: serde_json::Value = serde_json::from_str(text)
        .map_err(|_| "更新源返回的不是有效 JSON".to_string())?;
    let str_of = |key: &str| v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string());

    if let Some(tag) = str_of("tag_name") {
        let version = tag.trim().trim_start_matches('v').to_string();
        if version.is_empty() {
            return Err("更新源没有版本号".into());
        }
        let assets = v.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();
        let pick = |pred: &dyn Fn(&str) -> bool| {
            assets.iter().find(|a| {
                a.get("name").and_then(|n| n.as_str()).map(pred).unwrap_or(false)
            })
        };
        let asset = pick(&|n| n.ends_with("_x64-setup.exe"))
            .or_else(|| pick(&|n| n.ends_with(".exe")))
            .or_else(|| pick(&|n| n.ends_with(".msi")));
        let url = asset
            .and_then(|a| a.get("browser_download_url"))
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        let api_url = asset
            .and_then(|a| a.get("url"))
            .and_then(|x| x.as_str())
            .filter(|u| u.starts_with("https://api.github.com/"))
            .map(|s| s.to_string());
        let file_name = asset
            .and_then(|a| a.get("name"))
            .and_then(|x| x.as_str())
            .filter(|n| !n.is_empty() && n.len() < 120)
            .map(|s| s.to_string());
        let sha256 = asset
            .and_then(|a| a.get("digest"))
            .and_then(|x| x.as_str())
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s.len() == 64);
        return Ok(UpdateSource {
            version,
            url,
            api_url,
            file_name,
            sha256,
            notes: str_of("body").unwrap_or_default(),
            page_url: str_of("html_url"),
        });
    }

    let version = str_of("version")
        .map(|s| s.trim().trim_start_matches('v').to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "更新源缺少 version 字段".to_string())?;
    Ok(UpdateSource {
        version,
        url: str_of("url"),
        api_url: None,
        file_name: None,
        sha256: str_of("sha256")
            .or_else(|| str_of("checksum"))
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s.len() == 64),
        notes: str_of("notes").or_else(|| str_of("body")).unwrap_or_default(),
        page_url: str_of("page").or_else(|| str_of("html_url")),
    })
}

/// 用 reqwest 取文本（GitHub 要求带 User-Agent）。
pub fn http_get_text(url: &str, timeout_secs: u64) -> Result<String, String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("更新地址必须是 http/https 链接".into());
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("TwoFA/{} (Windows)", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("初始化请求失败: {e}"))?;
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("请求更新源失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("更新源返回 HTTP {}", resp.status().as_u16()));
    }
    resp.text().map_err(|e| format!("读取更新源失败: {e}"))
}

// ---------------------------------------------------------------------------
// 自动更新：下载 + SHA256 校验
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownload {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub verified: bool,
}

pub fn download_update(url: &str, expected_sha256: &str) -> Result<UpdateDownload, String> {
    download_update_with(url, expected_sha256, false, None)
}

/// 从 GitHub 资产 API 地址下载（api.github.com/repos/.../releases/assets/<id>）。
/// 这个地址默认返回 JSON，需要 `Accept: application/octet-stream` 才会重定向到二进制；
/// 在国内 github.com 常被阻断时，api.github.com 通常仍可直连。
pub fn download_update_from_api(
    api_url: &str,
    expected_sha256: &str,
    file_name: &str,
) -> Result<UpdateDownload, String> {
    download_update_with(api_url, expected_sha256, true, Some(file_name))
}

fn download_update_with(
    url: &str,
    expected_sha256: &str,
    via_api: bool,
    name_hint: Option<&str>,
) -> Result<UpdateDownload, String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("更新地址必须是 http/https 链接".into());
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("TwoFA/{} (Windows)", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("初始化下载失败: {e}"))?;
    let mut req = client.get(url);
    if via_api {
        req = req.header("Accept", "application/octet-stream");
    }
    let resp = req
        .send()
        .map_err(|e| format!("下载更新失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载更新失败（HTTP {}）", resp.status().as_u16()));
    }
    let file_name = name_hint
        .map(|s| s.to_string())
        .or_else(|| {
            url.split(['?', '#'])
                .next()
                .unwrap_or(url)
                .rsplit('/')
                .next()
                .filter(|n| !n.is_empty() && n.len() < 120)
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| "twofa-update.exe".to_string());
    let safe_name: String = file_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' })
        .collect();
    let dir = std::env::temp_dir().join("twofa-update");
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录: {e}"))?;
    let path: PathBuf = dir.join(safe_name);
    let mut f = fs::File::create(&path).map_err(|e| format!("无法写入更新文件: {e}"))?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buf = [0u8; 64 * 1024];
    let mut reader = resp;
    loop {
        use std::io::Read;
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("下载中断: {e}"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| format!("写入更新文件失败: {e}"))?;
        hasher.update(&buf[..n]);
        total += n as u64;
        if total > 512 * 1024 * 1024 {
            let _ = fs::remove_file(&path);
            return Err("更新文件过大（超过 512 MB），已中止".into());
        }
    }
    drop(f);
    let sha = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>();
    let expected = expected_sha256.trim().to_ascii_lowercase();
    let verified = !expected.is_empty() && expected == sha;
    if !expected.is_empty() && !verified {
        let _ = fs::remove_file(&path);
        return Err(format!("SHA256 校验失败：期望 {expected}，实际 {sha}；已删除下载文件"));
    }
    Ok(UpdateDownload {
        path: path.display().to_string(),
        size: total,
        sha256: sha,
        verified,
    })
}

// ---------------------------------------------------------------------------
// 导出互操作：Aegis / 2FAS
// ---------------------------------------------------------------------------

fn b64url(bytes: &[u8]) -> String {
    BASE64.encode(bytes).replace('+', "-").replace('/', "_").replace('=', "")
}

/// 把 Base32 密钥解码为原始字节（用于 Aegis 的 Base64 secret 字段）。
fn base32_decode(secret: &str) -> Vec<u8> {
    let clean: String = secret
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
        .trim_end_matches('=')
        .to_string();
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
    out
}

pub fn export_aegis_json(c: &Core, ids: &[String]) -> Result<String, String> {
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let mut entries = Vec::new();
    for (idx, a) in session
        .vault
        .accounts
        .iter()
        .filter(|a| ids.is_empty() || ids.contains(&a.id))
        .enumerate()
    {
        let secret_b64 = if a.otp_type == "steam" || true {
            BASE64.encode(&base32_decode(&a.secret))
        } else {
            String::new()
        };
        let kind = match a.otp_type.as_str() {
            "hotp" => "hotp",
            "steam" => "steam",
            _ => "totp",
        };
        let mut info = serde_json::json!({
            "secret": secret_b64,
            "algo": a.algorithm.to_ascii_uppercase(),
            "digits": a.digits,
        });
        if kind == "hotp" {
            info["counter"] = serde_json::json!(a.counter);
        } else {
            info["period"] = serde_json::json!(a.period);
            if kind == "steam" {
                info["digits"] = serde_json::json!(5);
            }
        }
        entries.push(serde_json::json!({
            "type": kind,
            "uuid": a.id,
            "name": a.name,
            "issuer": a.issuer,
            "note": a.note,
            "icon": serde_json::Value::Null,
            "info": info,
        }));
        let _ = idx;
    }
    if entries.is_empty() {
        return Err("没有可导出的账户".into());
    }
    let out = serde_json::json!({
        "version": 1,
        "header": { "slots": null, "params": null },
        "db": {
            "version": 2,
            "entries": entries,
            "groups": [],
        }
    });
    serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
}

pub fn export_2fas_json(c: &Core, ids: &[String]) -> Result<String, String> {
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let mut services = Vec::new();
    for a in session
        .vault
        .accounts
        .iter()
        .filter(|a| ids.is_empty() || ids.contains(&a.id))
    {
        let kind = match a.otp_type.as_str() {
            "hotp" => "HOTP",
            "steam" => "STEAM",
            _ => "TOTP",
        };
        let mut obj = serde_json::json!({
            "name": a.name,
            "secret": a.secret,
            "updatedAt": a.updated_at.max(a.created_at) * 1000,
            "otp": {
                "tokenType": kind,
                "algorithm": a.algorithm.to_ascii_uppercase(),
                "digits": if a.otp_type == "steam" { 5 } else { a.digits },
                "period": a.period,
            },
        });
        if !a.issuer.is_empty() {
            obj["name"] = serde_json::json!(if a.name.is_empty() { a.issuer.clone() } else { a.name.clone() });
        }
        if a.otp_type == "hotp" {
            obj["otp"]["counter"] = serde_json::json!(a.counter);
        }
        services.push(obj);
    }
    if services.is_empty() {
        return Err("没有可导出的账户".into());
    }
    let out = serde_json::json!({
        "services": services,
        "groups": [],
        "schemaVersion": 4,
        "updatedAt": now_ts() * 1000,
    });
    serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// 离线随机凭据生成 / WebDAV 备份
// ---------------------------------------------------------------------------

pub fn generate_random_secret(kind: &str, length: usize) -> Result<String, String> {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    match kind {
        "password" => {
            let len = length.clamp(12, 128);
            const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
            const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
            const DIGIT: &[u8] = b"23456789";
            const SYM: &[u8] = b"!@#$%^&*-_=+?";
            let all: Vec<u8> = [LOWER, UPPER, DIGIT, SYM].concat();
            let mut out: Vec<char> = Vec::with_capacity(len);
            for set in [LOWER, UPPER, DIGIT, SYM] {
                out.push(set[rng.gen_range(0..set.len())] as char);
            }
            while out.len() < len {
                out.push(all[rng.gen_range(0..all.len())] as char);
            }
            for i in (1..out.len()).rev() {
                let j = rng.gen_range(0..=i);
                out.swap(i, j);
            }
            Ok(out.into_iter().collect())
        }
        "recovery_codes" => {
            let count = length.clamp(4, 30);
            const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
            let mut lines = Vec::new();
            for _ in 0..count {
                let mut code = String::new();
                for i in 0..10 {
                    if i == 5 { code.push('-'); }
                    code.push(CHARS[rng.gen_range(0..CHARS.len())] as char);
                }
                lines.push(code);
            }
            Ok(lines.join("\n"))
        }
        "base32" => {
            let len = length.clamp(16, 128);
            const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
            let mut out = String::new();
            for _ in 0..len { out.push(CHARS[rng.gen_range(0..CHARS.len())] as char); }
            Ok(out)
        }
        _ => Err(format!("不支持的随机类型: {kind}")),
    }
}

pub fn validate_webdav_name(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name.len() <= 128
        && name.starts_with("twofa-")
        && name.ends_with(".2fa")
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(name)
    } else {
        Err("WebDAV 备份文件名无效".into())
    }
}

fn webdav_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent(format!("TwoFA/{} (Windows)", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("无法创建 HTTP 客户端: {e}"))
}

pub fn webdav_put(base_url: &str, username: &str, password: &str, filename: &str, bytes: &[u8]) -> Result<u16, String> {
    let url = format!("{}/{}", base_url.trim_end_matches('/'), filename);
    let client = webdav_client(20)?;
    let mut req = client.put(&url).header("Content-Type", "application/octet-stream").body(bytes.to_vec());
    if !username.is_empty() {
        req = req.basic_auth(username, Some(password));
    }
    let resp = req.send().map_err(|e| format!("WebDAV 请求失败: {e}"))?;
    let status = resp.status();
    if status.is_success() {
        Ok(status.as_u16())
    } else {
        Err(format!("WebDAV 服务器返回 HTTP {}", status.as_u16()))
    }
}

/// 删除远端 WebDAV 上的一个备份文件（仅允许 twofa-*.2fa 文件名）。
pub fn webdav_delete(base_url: &str, username: &str, password: &str, filename: &str) -> Result<u16, String> {
    let name = validate_webdav_name(filename)?;
    let url = format!("{}/{}", base_url.trim_end_matches('/'), name);
    let client = webdav_client(20)?;
    let mut req = client.delete(&url);
    if !username.is_empty() {
        req = req.basic_auth(username, Some(password));
    }
    let resp = req.send().map_err(|e| format!("WebDAV 删除失败: {e}"))?;
    let status = resp.status();
    if status.is_success() {
        Ok(status.as_u16())
    } else {
        Err(format!("WebDAV 删除失败: HTTP {}", status.as_u16()))
    }
}

/// 下载远端加密备份（.2fa 密文），限制最大体积防止服务器返回异常内容占满内存。
pub fn webdav_get(
    base_url: &str,
    username: &str,
    password: &str,
    filename: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let name = validate_webdav_name(filename)?;
    let url = format!("{}/{}", base_url.trim_end_matches('/'), name);
    let client = webdav_client(30)?;
    let mut req = client.get(&url);
    if !username.is_empty() {
        req = req.basic_auth(username, Some(password));
    }
    let resp = req.send().map_err(|e| format!("WebDAV 下载失败: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("WebDAV 服务器返回 HTTP {}", status.as_u16()));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err(format!("远端备份文件过大（{len} 字节）"));
        }
    }
    let mut buf = Vec::new();
    resp.take(max_bytes as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取 WebDAV 响应失败: {e}"))?;
    if buf.len() > max_bytes {
        return Err("远端备份文件超过大小限制".into());
    }
    if buf.is_empty() {
        return Err("远端备份文件为空".into());
    }
    Ok(buf)
}

/// 从 PROPFIND 多状态 XML 中提取 `twofa-*.2fa` 文件名。
pub fn parse_webdav_backup_hrefs(xml: &str) -> Vec<String> {
    let lower = xml.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut idx = 0usize;
    while let Some(rel) = lower[idx..].find("href>") {
        let start = idx + rel;
        let before = lower[..start].chars().last();
        let value_start = start + 5;
        idx = value_start;
        if before == Some('/') {
            continue;
        }
        if let Some(end) = xml[value_start..].find('<') {
            let raw = &xml[value_start..value_start + end];
            let seg = raw.trim().trim_end_matches('/').rsplit('/').next().unwrap_or("");
            if validate_webdav_name(seg).is_ok() && !out.iter().any(|x| x == seg) {
                out.push(seg.to_string());
            }
            idx = value_start + end;
        }
    }
    out
}

/// 列出 WebDAV 目录中的加密备份文件名（最近上传的在前）。
pub fn webdav_list(base_url: &str, username: &str, password: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/", base_url.trim_end_matches('/'));
    let client = webdav_client(20)?;
    let body = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/></d:prop></d:propfind>"#;
    let mut req = client
        .request(
            reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?,
            &url,
        )
        .header("Depth", "1")
        .header("Content-Type", "application/xml; charset=utf-8")
        .body(body);
    if !username.is_empty() {
        req = req.basic_auth(username, Some(password));
    }
    let resp = req.send().map_err(|e| format!("WebDAV 列目录失败: {e}"))?;
    let status = resp.status();
    if !(status.is_success() || status.as_u16() == 207) {
        return Err(format!("WebDAV 列目录失败: HTTP {}", status.as_u16()));
    }
    let text = resp.text().map_err(|e| format!("读取 WebDAV 目录失败: {e}"))?;
    let mut names = parse_webdav_backup_hrefs(&text);
    // 时间戳文件名按名称倒序即最新在前；twofa-latest.2fa 单独排在最前。
    names.sort_by(|a, b| b.cmp(a));
    if let Some(pos) = names.iter().position(|n| n == "twofa-latest.2fa") {
        let latest = names.remove(pos);
        names.insert(0, latest);
    }
    Ok(names)
}


// ---------------------------------------------------------------------------
// S3 兼容对象存储（AWS SigV4，支持 AWS S3 / Cloudflare R2 / MinIO 等）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub prefix: String,
    pub access_key: String,
    pub secret_key: String,
    pub path_style: bool,
}

impl S3Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.endpoint.is_empty() { return Err("尚未配置 S3 Endpoint".into()); }
        let ep = self.endpoint.trim();
        if !(ep.starts_with("http://") || ep.starts_with("https://")) {
            return Err("S3 Endpoint 需以 http:// 或 https:// 开头".into());
        }
        if self.bucket.trim().is_empty() { return Err("尚未配置 S3 Bucket".into()); }
        if self.bucket.contains('/') || self.bucket.len() > 255 {
            return Err("S3 Bucket 名称无效".into());
        }
        if self.region.trim().is_empty() { return Err("尚未配置 S3 Region".into()); }
        if self.access_key.trim().is_empty() || self.secret_key.is_empty() {
            return Err("尚未配置 S3 Access Key / Secret Key".into());
        }
        Ok(())
    }

    pub fn object_key(&self, name: &str) -> String {
        let p = self.prefix.trim().trim_start_matches('/');
        if p.is_empty() {
            name.to_string()
        } else if p.ends_with('/') {
            format!("{p}{name}")
        } else {
            format!("{p}/{name}")
        }
    }
}

fn s3_uri_encode(s: &str, keep_slash: bool) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') || (keep_slash && c == '/') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex_lower(&h.finalize())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    use hmac::{Hmac, Mac};
    type HmacSha256 = Hmac<Sha256>;
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC key");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

struct S3Target {
    url: String,
    host: String,
    canonical_path: String,
}

fn s3_target(cfg: &S3Config, key: &str, query: &str) -> Result<S3Target, String> {
    let ep = cfg.endpoint.trim().trim_end_matches('/');
    let (scheme, rest) = ep.split_once("://").ok_or_else(|| "S3 Endpoint 格式无效".to_string())?;
    if scheme != "http" && scheme != "https" {
        return Err("S3 Endpoint 仅支持 http / https".into());
    }
    let (hostport, base) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if hostport.is_empty() {
        return Err("S3 Endpoint 缺少主机名".into());
    }
    let base = base.trim_end_matches('/');
    let bucket_enc = s3_uri_encode(cfg.bucket.trim(), false);
    let key_enc = s3_uri_encode(key, true);
    if cfg.path_style {
        let canonical_path = format!("{base}/{bucket_enc}/{key_enc}");
        Ok(S3Target {
            url: format!("{scheme}://{hostport}{canonical_path}{query}"),
            host: hostport.to_string(),
            canonical_path,
        })
    } else {
        let bucket = cfg.bucket.trim();
        if !bucket.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') {
            return Err("Bucket 名称不符合虚拟主机寻址格式，请改用路径寻址（Path Style）".into());
        }
        let host = format!("{bucket}.{hostport}");
        let canonical_path = format!("{base}/{key_enc}");
        Ok(S3Target {
            url: format!("{scheme}://{host}{canonical_path}{query}"),
            host,
            canonical_path,
        })
    }
}

fn s3_request(
    cfg: &S3Config,
    method: &str,
    key: &str,
    query_pairs: &[(&str, &str)],
    body: &[u8],
    extra_headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<reqwest::blocking::Response, String> {
    cfg.validate()?;
    let mut pairs: Vec<(String, String)> = query_pairs
        .iter()
        .map(|(k, v)| (s3_uri_encode(k, false), s3_uri_encode(v, false)))
        .collect();
    pairs.sort();
    let canonical_query = pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    let query = if canonical_query.is_empty() {
        String::new()
    } else {
        format!("?{canonical_query}")
    };
    let target = s3_target(cfg, key, &query)?;
    let now = chrono::Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date = now.format("%Y%m%d").to_string();
    let payload_hash = sha256_hex(body);

    let mut headers: Vec<(String, String)> = vec![
        ("host".into(), target.host.clone()),
        ("x-amz-content-sha256".into(), payload_hash.clone()),
        ("x-amz-date".into(), amz_date.clone()),
    ];
    for (k, v) in extra_headers {
        headers.push((k.to_ascii_lowercase(), v.to_string()));
    }
    headers.sort_by(|a, b| a.0.cmp(&b.0));
    let canonical_headers = headers
        .iter()
        .map(|(k, v)| format!("{k}:{}\n", v.trim()))
        .collect::<String>();
    let signed_headers = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_request = format!(
        "{method}\n{}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}",
        target.canonical_path
    );
    let region = cfg.region.trim();
    let scope = format!("{date}/{region}/s3/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );
    let k_date = hmac_sha256(format!("AWS4{}", cfg.secret_key).as_bytes(), date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex_lower(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    let auth = format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        cfg.access_key.trim()
    );

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent(format!("TwoFA/{} (Windows)", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("无法创建 HTTP 客户端: {e}"))?;
    let method_obj = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
    let mut req = client
        .request(method_obj, &target.url)
        .header("x-amz-content-sha256", &payload_hash)
        .header("x-amz-date", &amz_date)
        .header("Authorization", auth);
    for (k, v) in &headers {
        // host 由 HTTP 客户端生成，x-amz-content-sha256 / x-amz-date / Authorization 已在上面单独设置，
        // 避免重复发送同名请求头导致服务器按 "a, a" 参与签名校验而失败。
        if k != "host" && k != "x-amz-content-sha256" && k != "x-amz-date" && k != "authorization" {
            req = req.header(k, v);
        }
    }
    if !body.is_empty() || method == "PUT" {
        req = req.body(body.to_vec());
    }
    req.send().map_err(|e| format!("S3 请求失败: {e}"))
}

pub fn s3_put(cfg: &S3Config, key: &str, bytes: &[u8]) -> Result<u16, String> {
    let resp = s3_request(
        cfg,
        "PUT",
        key,
        &[],
        bytes,
        &[("content-type", "application/octet-stream")],
        30,
    )?;
    let status = resp.status();
    if status.is_success() {
        Ok(status.as_u16())
    } else {
        Err(format!("S3 服务器返回 HTTP {}", status.as_u16()))
    }
}

pub fn s3_delete(cfg: &S3Config, key: &str) -> Result<u16, String> {
    let resp = s3_request(cfg, "DELETE", key, &[], &[], &[], 20)?;
    let status = resp.status();
    if status.is_success() {
        Ok(status.as_u16())
    } else {
        Err(format!("S3 删除失败: HTTP {}", status.as_u16()))
    }
}

pub fn s3_get(cfg: &S3Config, key: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let resp = s3_request(cfg, "GET", key, &[], &[], &[], 30)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("S3 服务器返回 HTTP {}", status.as_u16()));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err(format!("远端备份文件过大（{len} 字节）"));
        }
    }
    let mut buf = Vec::new();
    resp.take(max_bytes as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取 S3 响应失败: {e}"))?;
    if buf.len() > max_bytes {
        return Err("远端备份文件超过大小限制".into());
    }
    if buf.is_empty() {
        return Err("远端备份文件为空".into());
    }
    Ok(buf)
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// 从 ListObjectsV2 XML 中提取对象 Key。
pub fn parse_s3_list_keys(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(rel) = xml[idx..].find("<Key>") {
        let start = idx + rel + 5;
        let Some(end_rel) = xml[start..].find("</Key>") else { break };
        let key = xml_unescape(xml[start..start + end_rel].trim());
        if !key.is_empty() && !out.contains(&key) {
            out.push(key);
        }
        idx = start + end_rel + 6;
    }
    out
}

/// 列出指定前缀下的加密备份文件名（最近上传的在前）。
pub fn s3_list(cfg: &S3Config) -> Result<Vec<String>, String> {
    let prefix = cfg.prefix.trim().trim_start_matches('/');
    let prefix_norm = if prefix.is_empty() {
        String::new()
    } else if prefix.ends_with('/') {
        prefix.to_string()
    } else {
        format!("{prefix}/")
    };
    let resp = s3_request(
        cfg,
        "GET",
        "",
        &[("list-type", "2"), ("prefix", &prefix_norm)],
        &[],
        &[],
        20,
    )?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("S3 列目录失败: HTTP {}", status.as_u16()));
    }
    let text = resp.text().map_err(|e| format!("读取 S3 目录失败: {e}"))?;
    let mut names: Vec<String> = parse_s3_list_keys(&text)
        .into_iter()
        .filter_map(|k| k.strip_prefix(&prefix_norm).map(|s| s.to_string()))
        .filter(|n| validate_webdav_name(n).is_ok())
        .collect();
    names.sort_by(|a, b| b.cmp(a));
    if let Some(pos) = names.iter().position(|n| n == "twofa-latest.2fa") {
        let latest = names.remove(pos);
        names.insert(0, latest);
    }
    Ok(names)
}

/// 自动异地备份失败后的重试退避秒数：30 秒、2 分钟、5 分钟，之后每 15 分钟一次。
pub fn remote_backoff_secs(attempts: u32) -> i64 {
    match attempts {
        0 => 30,
        1 => 120,
        2 => 300,
        _ => 900,
    }
}

/// 规划远端清理：保留 twofa-latest.2fa，并按名称倒序（时间戳最新在前）保留最近 keep 份快照，
/// 返回应从远端删除的旧快照文件名。
pub fn plan_remote_cleanup(files: &[String], keep: u32) -> Vec<String> {
    let mut snaps: Vec<String> = files
        .iter()
        .filter(|n| n.as_str() != "twofa-latest.2fa" && validate_webdav_name(n).is_ok())
        .cloned()
        .collect();
    snaps.sort_by(|a, b| b.cmp(a));
    snaps.dedup();
    let keep = keep as usize;
    if snaps.len() <= keep {
        return Vec::new();
    }
    snaps.into_iter().skip(keep).collect()
}

// ---------------------------------------------------------------------------
// 单元测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_release_and_custom_update_source() {
        let gh = r#"{
          "tag_name": "v0.2.0",
          "body": "修复若干问题",
          "html_url": "https://github.com/kaynai1/twofa/releases/tag/v0.2.0",
          "assets": [
            {"name": "TwoFA-portable-0.2.0.zip", "browser_download_url": "https://example.com/p.zip"},
            {"name": "TwoFA_0.2.0_x64-setup.exe", "browser_download_url": "https://example.com/setup.exe",
             "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}
          ]
        }"#;
        let src = parse_update_source(gh).unwrap();
        assert_eq!(src.version, "0.2.0");
        assert_eq!(src.url.as_deref(), Some("https://example.com/setup.exe"));
        assert_eq!(src.sha256.as_deref(), Some("a".repeat(64).as_str()));
        assert_eq!(src.notes, "修复若干问题");
        assert!(src.page_url.unwrap().contains("releases/tag/v0.2.0"));

        let custom = r#"{"version":"0.3.1","url":"https://example.com/twofa.exe","sha256":"BBBB","notes":"n"}"#;
        let src = parse_update_source(custom).unwrap();
        assert_eq!(src.version, "0.3.1");
        assert_eq!(src.url.as_deref(), Some("https://example.com/twofa.exe"));
        // 非 64 位十六进制的 sha 不采信
        assert!(src.sha256.is_none());
        assert!(src.page_url.is_none());

        assert!(parse_update_source("not json").is_err());
        assert!(parse_update_source(r#"{"foo":1}"#).is_err());
    }

    #[test]
    fn shamir_roundtrip_and_threshold() {
        let secret = b"JBSWY3DPEHPK3PXP";
        let shares = shamir_split(secret, 3, 5).unwrap();
        assert_eq!(shares.len(), 5);
        let subset = vec![shares[0].clone(), shares[2].clone(), shares[4].clone()];
        assert_eq!(shamir_combine(&subset).unwrap(), secret.to_vec());
        let other = vec![shares[1].clone(), shares[3].clone()];
        assert!(shamir_combine(&other).is_err());
        let wrong = vec![shares[0].clone(), shares[0].clone(), shares[2].clone()];
        assert!(shamir_combine(&wrong).is_err());
    }

    #[test]
    fn shamir_any_threshold_subset() {
        let secret = b"recovery-code-1234567890";
        let shares = shamir_split(secret, 4, 6).unwrap();
        for combo in [[0usize, 1, 2, 3], [0, 2, 4, 5], [1, 3, 4, 5]] {
            let subset: Vec<String> = combo.iter().map(|i| shares[*i].clone()).collect();
            assert_eq!(shamir_combine(&subset).unwrap(), secret.to_vec());
        }
    }

    #[test]
    fn base32_decode_simple() {
        assert_eq!(base32_decode("JBSWY3DP"), b"Hello".to_vec());
    }

    #[test]
    fn s3_sigv4_helpers_and_list_parse() {
        assert_eq!(s3_uri_encode("a b/中文", true), "a%20b/%E4%B8%AD%E6%96%87");
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let mac = hmac_sha256(&[0x0b; 20], b"Hi There");
        assert_eq!(hex_lower(&mac), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        let cfg = S3Config {
            endpoint: "https://s3.us-east-1.amazonaws.com/".into(),
            region: "us-east-1".into(),
            bucket: "my-bucket".into(),
            prefix: "twofa".into(),
            access_key: "AK".into(),
            secret_key: "SK".into(),
            path_style: true,
        };
        assert_eq!(cfg.object_key("twofa-latest.2fa"), "twofa/twofa-latest.2fa");
        let t = s3_target(&cfg, "twofa/a b.2fa", "").unwrap();
        assert_eq!(t.canonical_path, "/my-bucket/twofa/a%20b.2fa");
        assert!(t.url.starts_with("https://s3.us-east-1.amazonaws.com/"));
        let mut vcfg = cfg.clone();
        vcfg.path_style = false;
        let vt = s3_target(&vcfg, "twofa-latest.2fa", "").unwrap();
        assert_eq!(vt.host, "my-bucket.s3.us-east-1.amazonaws.com");
        assert_eq!(vt.canonical_path, "/twofa-latest.2fa");
        let keys = parse_s3_list_keys("<ListBucketResult><Contents><Key>twofa/twofa-1.2fa</Key></Contents><Contents><Key>twofa/a&amp;b.2fa</Key></Contents></ListBucketResult>");
        assert_eq!(keys, vec!["twofa/twofa-1.2fa", "twofa/a&b.2fa"]);
        assert!(S3Config::default().validate().is_err());
    }

    #[test]
    fn remote_backoff_grows_and_caps() {
        assert_eq!(remote_backoff_secs(0), 30);
        assert_eq!(remote_backoff_secs(1), 120);
        assert_eq!(remote_backoff_secs(2), 300);
        assert_eq!(remote_backoff_secs(3), 900);
        assert_eq!(remote_backoff_secs(99), 900);
    }

    #[test]
    fn remote_cleanup_keeps_latest_and_newest_snapshots() {
        let files: Vec<String> = vec![
            "twofa-latest.2fa",
            "twofa-20261215-100000.2fa",
            "twofa-20261215-120000.2fa",
            "twofa-20261215-110000.2fa",
            "../evil.2fa",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(
            plan_remote_cleanup(&files, 2),
            vec!["twofa-20261215-100000.2fa"]
        );
        assert_eq!(
            plan_remote_cleanup(&files, 1),
            vec!["twofa-20261215-110000.2fa", "twofa-20261215-100000.2fa"]
        );
        assert!(plan_remote_cleanup(&files, 3).is_empty());
        assert!(plan_remote_cleanup(&files, 500).is_empty());
        assert_eq!(
            plan_remote_cleanup(&["twofa-latest.2fa".to_string()], 0),
            Vec::<String>::new()
        );
        assert_eq!(
            plan_remote_cleanup(&["twofa-20260101-000000.2fa".to_string()], 0),
            vec!["twofa-20260101-000000.2fa"]
        );
    }

    #[test]
    fn webdav_names_and_hrefs() {
        assert!(validate_webdav_name("twofa-latest.2fa").is_ok());
        assert!(validate_webdav_name("twofa-20261215-010203.2fa").is_ok());
        assert!(validate_webdav_name("../evil.2fa").is_err());
        assert!(validate_webdav_name("twofa-..2fa").is_err());
        assert!(validate_webdav_name("other.2fa").is_err());
        assert!(validate_webdav_name("twofa-x.txt").is_err());
        let xml = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/dav/TwoFA/twofa-latest.2fa</d:href></d:response><d:response><d:href>/dav/TwoFA/twofa-20261215-010203.2fa</d:href></d:response><d:response><d:href>/dav/TwoFA/notes.txt</d:href></d:response></d:multistatus>"#;
        let mut names = parse_webdav_backup_hrefs(xml);
        names.sort();
        assert_eq!(names, vec!["twofa-20261215-010203.2fa".to_string(), "twofa-latest.2fa".to_string()]);
    }

    #[test]
    fn random_secret_generators() {
        let pw = generate_random_secret("password", 24).unwrap();
        assert_eq!(pw.chars().count(), 24);
        let codes = generate_random_secret("recovery_codes", 6).unwrap();
        assert_eq!(codes.lines().count(), 6);
        let b32 = generate_random_secret("base32", 32).unwrap();
        assert_eq!(b32.len(), 32);
        assert!(b32.chars().all(|c| c.is_ascii_uppercase() || ('2'..='7').contains(&c)));
    }
}
