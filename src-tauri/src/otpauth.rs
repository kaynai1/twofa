//! 解析 otpauth:// 链接（二维码或文本）。

use crate::totp;

#[derive(Debug, Clone)]
pub struct ParsedOtp {
    pub issuer: String,
    pub name: String,
    pub secret: String,
    pub algorithm: String,
    pub digits: u32,
    pub period: u32,
    pub otp_type: String,
    pub counter: u64,
    pub url: String,
    pub note: String,
    pub group: String,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 解析 otpauth://totp/... 文本。
pub fn parse(text: &str) -> Result<ParsedOtp, String> {
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("otpauth://") {
        return Err("内容不是 otpauth:// 链接".into());
    }
    let rest = &trimmed["otpauth://".len()..];
    let (before_query, query) = match rest.split_once('?') {
        Some((a, b)) => (a, b),
        None => (rest, ""),
    };
    let (kind, raw_label) = before_query.split_once('/').unwrap_or((before_query, ""));
    let otp_type = match kind.to_ascii_lowercase().as_str() {
        "totp" => "totp",
        "hotp" => "hotp",
        "steam" => "steam",
        _ => return Err(format!("不支持的验证类型: {kind}")),
    }
    .to_string();
    let label = percent_decode(raw_label).trim().to_string();
    if label.is_empty() {
        return Err("链接里缺少账户名称".into());
    }

    let mut label_issuer = String::new();
    let mut name = label.clone();
    if let Some((a, b)) = label.split_once(':') {
        label_issuer = a.trim().to_string();
        name = b.trim().to_string();
    }
    if name.is_empty() {
        name = label.clone();
    }

    let mut issuer_param = String::new();
    let mut secret_raw = String::new();
    let mut algorithm = "SHA1".to_string();
    let mut digits: u32 = 6;
    let mut period: u32 = 30;
    let mut counter: u64 = 0;
    let mut url = String::new();
    let mut note = String::new();
    let mut group = String::new();

    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = k.to_ascii_lowercase();
        let val = percent_decode(v);
        match key.as_str() {
            "secret" => secret_raw = val,
            "issuer" => issuer_param = val.trim().to_string(),
            "algorithm" => algorithm = totp::normalize_algorithm(&val)?,
            "digits" => {
                digits = val
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("位数格式无效: {val}"))?;
                if !(4..=10).contains(&digits) {
                    return Err(format!("不支持的位数: {digits}（支持 4–10 位）"));
                }
            }
            "period" => {
                period = val
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("周期格式无效: {val}"))?;
                if !(1..=300).contains(&period) {
                    return Err(format!("不支持的周期: {period} 秒（支持 1–300 秒）"));
                }
            }
            "counter" => {
                counter = val
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| format!("计数器格式无效: {val}"))?;
            }
            "url" => url = val.trim().to_string(),
            "note" => note = val.trim().to_string(),
            "group" => group = val.trim().to_string(),
            _ => {}
        }
    }

    if secret_raw.is_empty() {
        return Err("链接里缺少 secret 密钥".into());
    }
    let secret = totp::normalize_secret(&secret_raw)?;
    let mut issuer = if !label_issuer.is_empty() {
        label_issuer
    } else {
        issuer_param
    };
    if otp_type == "steam" {
        algorithm = "SHA1".into();
        digits = 5;
        period = 30;
        if issuer.is_empty() {
            issuer = "Steam".into();
        }
    }

    Ok(ParsedOtp {
        issuer,
        name,
        secret,
        algorithm,
        digits,
        period,
        otp_type,
        counter,
        url,
        note,
        group,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_google_style_uri() {
        let uri = "otpauth://totp/Example%20Co:alice%40example.com?secret=jbswy3dpehpk3pxp&issuer=Example%20Co&algorithm=SHA256&digits=8&period=60";
        let p = parse(uri).unwrap();
        assert_eq!(p.issuer, "Example Co");
        assert_eq!(p.name, "alice@example.com");
        assert_eq!(p.secret, "JBSWY3DPEHPK3PXP");
        assert_eq!(p.algorithm, "SHA256");
        assert_eq!(p.digits, 8);
        assert_eq!(p.period, 60);
    }

    #[test]
    fn defaults_and_errors() {
        let p = parse("otpauth://totp/GitHub:me?secret=JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!(p.issuer, "GitHub");
        assert_eq!(p.name, "me");
        assert_eq!((p.algorithm.as_str(), p.digits, p.period), ("SHA1", 6, 30));

        let p2 = parse("otpauth://totp/justname?secret=JBSWY3DPEHPK3PXP&issuer=Acme").unwrap();
        assert_eq!(p2.issuer, "Acme");
        assert_eq!(p2.name, "justname");

        assert!(parse("https://example.com").is_err());
        assert!(parse("otpauth://totp/x?secret=").is_err());
        let hotp = parse("otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=5").unwrap();
        assert_eq!(hotp.otp_type, "hotp");
        assert_eq!(hotp.counter, 5);
        let steam = parse("otpauth://steam/Steam:bob?secret=JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!(steam.otp_type, "steam");
        assert_eq!(steam.digits, 5);
    }
}
