//! RFC 4226 (HOTP) / RFC 6238 (TOTP) 实现。

use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};

/// 规整并校验 Base32 密钥，返回解码后的原始字节。
pub fn decode_secret(secret: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = secret
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .collect::<String>()
        .to_ascii_uppercase();
    if cleaned.is_empty() {
        return Err("密钥不能为空".into());
    }
    if !cleaned
        .chars()
        .all(|c| ('A'..='Z').contains(&c) || ('2'..='7').contains(&c))
    {
        return Err("密钥不是有效的 Base32（只能包含 A–Z 和 2–7）".into());
    }
    let bytes = BASE32_NOPAD
        .decode(cleaned.as_bytes())
        .map_err(|_| "密钥不是有效的 Base32".to_string())?;
    if bytes.is_empty() {
        return Err("密钥不能为空".into());
    }
    Ok(bytes)
}

/// 规范化用于存储的密钥文本（大写、去空格与填充）。
pub fn normalize_secret(secret: &str) -> Result<String, String> {
    decode_secret(secret)?;
    Ok(secret
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .collect::<String>()
        .to_ascii_uppercase())
}

pub fn normalize_algorithm(algorithm: &str) -> Result<String, String> {
    let a = if algorithm.trim().is_empty() {
        "SHA1"
    } else {
        algorithm.trim()
    }
    .to_ascii_uppercase();
    match a.as_str() {
        "SHA1" | "SHA256" | "SHA512" => Ok(a),
        _ => Err(format!("不支持的哈希算法: {algorithm}（支持 SHA1 / SHA256 / SHA512）")),
    }
}

fn hmac_sha(algo: &str, secret_bytes: &[u8], msg: &[u8]) -> Result<Vec<u8>, String> {
    let digest: Vec<u8> = match normalize_algorithm(algo)?.as_str() {
        "SHA1" => {
            let mut mac =
                Hmac::<Sha1>::new_from_slice(secret_bytes).map_err(|_| "HMAC 初始化失败")?;
            mac.update(msg);
            mac.finalize().into_bytes().to_vec()
        }
        "SHA256" => {
            let mut mac =
                Hmac::<Sha256>::new_from_slice(secret_bytes).map_err(|_| "HMAC 初始化失败")?;
            mac.update(msg);
            mac.finalize().into_bytes().to_vec()
        }
        _ => {
            let mut mac =
                Hmac::<Sha512>::new_from_slice(secret_bytes).map_err(|_| "HMAC 初始化失败")?;
            mac.update(msg);
            mac.finalize().into_bytes().to_vec()
        }
    };
    Ok(digest)
}

fn truncate(digest: &[u8]) -> u32 {
    let offset = (digest[digest.len() - 1] & 0x0f) as usize;
    ((digest[offset] as u32 & 0x7f) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32)
}

/// 计算指定计数器的 HOTP 动态码（RFC 4226）。
pub fn generate_hotp(
    secret: &str,
    algorithm: &str,
    digits: u32,
    counter: u64,
) -> Result<String, String> {
    let bytes = decode_secret(secret)?;
    let digest = hmac_sha(algorithm, &bytes, &counter.to_be_bytes())?;
    let bin = truncate(&digest);
    let digits = digits.clamp(4, 10);
    let modulo = 10u32.pow(digits);
    Ok(format!("{:0width$}", bin % modulo, width = digits as usize))
}

/// 计算指定时间点的 TOTP 动态码。
pub fn generate(
    secret_bytes: &[u8],
    algorithm: &str,
    digits: u32,
    period: u32,
    unix_time: u64,
) -> Result<String, String> {
    let period = period.max(1) as u64;
    let counter = unix_time / period;
    let digest = hmac_sha(algorithm, secret_bytes, &counter.to_be_bytes())?;
    let bin = truncate(&digest);
    let digits = digits.clamp(4, 10);
    let modulo = 10u32.pow(digits);
    Ok(format!("{:0width$}", bin % modulo, width = digits as usize))
}

/// Steam 令牌：HMAC-SHA1 + 26 字符字母表，取 5 位。
pub fn generate_steam(secret: &str, period: u32, unix_time: u64) -> Result<(String, u32), String> {
    const ALPHABET: &[u8] = b"23456789BCDFGHJKMNPQRTVWXY";
    let bytes = decode_secret(secret)?;
    let period = period.max(1);
    let counter = unix_time / period as u64;
    let digest = hmac_sha("SHA1", &bytes, &counter.to_be_bytes())?;
    let mut value = truncate(&digest);
    let mut code = String::new();
    for _ in 0..5 {
        code.push(ALPHABET[(value % 26) as usize] as char);
        value /= 26;
    }
    let remaining = period - (unix_time % period as u64) as u32;
    Ok((code, remaining))
}

/// 表单预览：按给定 OTP 参数计算当前动态码，返回 (code, remaining, period, digits)。
pub fn preview(
    secret: &str,
    algorithm: &str,
    digits: u32,
    period: u32,
    otp_type: &str,
    counter: u64,
    unix_time: u64,
) -> Result<(String, u32, u32, u32), String> {
    let secret = secret.trim();
    if secret.is_empty() {
        return Err("请输入密钥".into());
    }
    let digits = if digits == 0 { 6 } else { digits };
    let period = if period == 0 { 30 } else { period };
    let otp = if otp_type.trim().is_empty() { "totp" } else { otp_type.trim() };
    match otp {
        "steam" => {
            let (code, rem) = generate_steam(secret, period, unix_time)?;
            Ok((code, rem, period, 5))
        }
        "hotp" => {
            let code = generate_hotp(secret, algorithm, digits, counter)?;
            Ok((code, 0, period, digits))
        }
        _ => {
            let (code, rem) = generate_now(secret, algorithm, digits, period, unix_time)?;
            Ok((code, rem, period, digits))
        }
    }
}

/// 返回当前动态码以及本周期剩余秒数。
pub fn generate_now(
    secret: &str,
    algorithm: &str,
    digits: u32,
    period: u32,
    unix_time: u64,
) -> Result<(String, u32), String> {
    let bytes = decode_secret(secret)?;
    let period = period.max(1);
    let code = generate(&bytes, algorithm, digits, period, unix_time)?;
    let remaining = period - (unix_time % period as u64) as u32;
    Ok((code, remaining))
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_encoding::BASE32_NOPAD;

    fn b32(ascii: &[u8]) -> String {
        BASE32_NOPAD.encode(ascii)
    }

    #[test]
    fn rfc6238_sha1_vectors() {
        // RFC 6238 附录 B：secret = "12345678901234567890"（20 字节）
        let secret = b32(b"12345678901234567890");
        let cases: [(u64, &str); 6] = [
            (59, "94287082"),
            (1111111109, "07081804"),
            (1111111111, "14050471"),
            (1234567890, "89005924"),
            (2000000000, "69279037"),
            (20000000000, "65353130"),
        ];
        for (t, expected) in cases {
            let (code, _) = generate_now(&secret, "SHA1", 8, 30, t).unwrap();
            assert_eq!(code, expected, "t={t}");
        }
    }

    #[test]
    fn rfc6238_sha256_sha512_vectors() {
        let secret256 = b32(b"12345678901234567890123456789012");
        let (c, _) = generate_now(&secret256, "SHA256", 8, 30, 59).unwrap();
        assert_eq!(c, "46119246");
        let secret512 = b32(b"1234567890123456789012345678901234567890123456789012345678901234");
        let (c, _) = generate_now(&secret512, "SHA512", 8, 30, 59).unwrap();
        assert_eq!(c, "90693936");
    }

    #[test]
    fn preview_totp_hotp_steam_and_errors() {
        let secret = b32(b"12345678901234567890");
        let (code, rem, period, digits) = preview(&secret, "SHA1", 8, 30, "totp", 0, 59).unwrap();
        assert_eq!((code.as_str(), rem, period, digits), ("94287082", 1, 30, 8));
        let (code, rem, period, digits) = preview(&secret, "SHA1", 0, 0, "", 0, 59).unwrap();
        assert_eq!((code.as_str(), rem, period, digits), ("287082", 1, 30, 6));
        let (code, rem, period, digits) = preview(&secret, "SHA1", 6, 30, "hotp", 0, 0).unwrap();
        assert_eq!((code.len(), rem, period, digits), (6, 0, 30, 6));
        assert_eq!(code, generate_hotp(&secret, "SHA1", 6, 0).unwrap());
        let (steam_code, steam_rem, steam_period, steam_digits) =
            preview(&secret, "SHA1", 6, 30, "steam", 0, 59).unwrap();
        assert_eq!((steam_code.len(), steam_rem, steam_period, steam_digits), (5, 1, 30, 5));
        assert_eq!(steam_code, generate_steam(&secret, 30, 59).unwrap().0);
        assert!(preview("", "SHA1", 6, 30, "totp", 0, 0).is_err());
        assert!(preview("NOT-BASE32!", "SHA1", 6, 30, "totp", 0, 0).is_err());
        assert!(preview(&secret, "MD5", 6, 30, "totp", 0, 0).is_err());
    }

    #[test]
    fn six_digit_padding_and_secret_normalization() {
        let secret = "JBSWY3DPEHPK3PXP";
        let (code, rem) = generate_now(&secret.to_lowercase(), "SHA1", 6, 30, 1_700_000_000).unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
        assert!(rem >= 1 && rem <= 30);
        assert_eq!(normalize_secret("jbsw y3dp ehpk 3pxp").unwrap(), secret);
        assert!(decode_secret("INVALID!!").is_err());
    }

    #[test]
    fn hotp_and_steam_vectors() {
        // RFC 4226 附录 D：secret = "12345678901234567890"，计数器 0..9
        let secret = b32(b"12345678901234567890");
        let expected = [
            "755224", "287082", "359152", "969429", "338314",
            "254676", "287922", "162583", "399871", "520489",
        ];
        for (i, exp) in expected.iter().enumerate() {
            assert_eq!(generate_hotp(&secret, "SHA1", 6, i as u64).unwrap(), *exp);
        }
        let (steam, rem) = generate_steam("JBSWY3DPEHPK3PXP", 30, 1_700_000_000).unwrap();
        assert_eq!(steam.len(), 5);
        assert!(steam.chars().all(|c| "23456789BCDFGHJKMNPQRTVWXY".contains(c)));
        assert!(rem >= 1 && rem <= 30);
    }
}
