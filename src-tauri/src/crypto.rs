//! 保险库文件加密格式（本地保险库与备份文件共用同一种格式，备份可跨电脑恢复）。
//!
//! 布局（小端）：
//!   0..8   魔数 "TWOFA01\n"
//!   8      KDF 标识（1 = Argon2id）
//!   9..13  m_cost_kib (u32)
//!   13..17 t_cost (u32)
//!   17..21 p_cost (u32)
//!   21..37 salt (16)
//!   37..49 nonce (12)
//!   49..   AES-256-GCM 密文（尾部 16 字节为认证标签）
//!
//! AAD 使用 0..37 字节（魔数 + KDF 参数 + salt），防止参数被篡改。

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub const MAGIC: &[u8; 8] = b"TWOFA01\n";
const KDF_ARGON2ID: u8 = 1;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const AAD_LEN: usize = 8 + 1 + 4 + 4 + 4 + SALT_LEN; // 37
const HEADER_LEN: usize = AAD_LEN + NONCE_LEN; // 49
const TAG_LEN: usize = 16;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_cost_kib: 64 * 1024, // 64 MiB
            t_cost: 3,
            p_cost: 1,
        }
    }
}

pub struct Envelope {
    pub kdf: KdfParams,
    pub salt: [u8; SALT_LEN],
    pub nonce: [u8; NONCE_LEN],
    pub aad: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    rand::thread_rng().fill_bytes(&mut buf);
    buf
}

pub fn random_salt() -> [u8; SALT_LEN] {
    random_bytes::<SALT_LEN>()
}

pub fn derive_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    kdf: &KdfParams,
) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(kdf.m_cost_kib, kdf.t_cost, kdf.p_cost, Some(32))
        .map_err(|e| format!("无效的加密参数: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|e| format!("密钥派生失败: {e}"))?;
    Ok(key)
}

pub fn encrypt(
    key: &[u8; 32],
    salt: &[u8; SALT_LEN],
    kdf: &KdfParams,
    plaintext: &[u8],
) -> Result<Vec<u8>, String> {
    let nonce = random_bytes::<NONCE_LEN>();
    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(MAGIC);
    header.push(KDF_ARGON2ID);
    header.extend_from_slice(&kdf.m_cost_kib.to_le_bytes());
    header.extend_from_slice(&kdf.t_cost.to_le_bytes());
    header.extend_from_slice(&kdf.p_cost.to_le_bytes());
    header.extend_from_slice(salt);
    let aad = header[..AAD_LEN].to_vec();
    header.extend_from_slice(&nonce);

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| "加密失败".to_string())?;
    header.extend_from_slice(&ct);
    Ok(header)
}

pub fn parse_envelope(data: &[u8]) -> Result<Envelope, String> {
    if data.len() < HEADER_LEN + TAG_LEN {
        return Err("文件不是有效的 2FA 保险库，或文件已损坏".into());
    }
    if &data[..8] != MAGIC {
        return Err("文件不是有效的 2FA 保险库（文件头不匹配）".into());
    }
    if data[8] != KDF_ARGON2ID {
        return Err("不支持的保险库加密算法".into());
    }
    let m = u32::from_le_bytes(data[9..13].try_into().unwrap());
    let t = u32::from_le_bytes(data[13..17].try_into().unwrap());
    let p = u32::from_le_bytes(data[17..21].try_into().unwrap());
    // 防止恶意备份文件要求超大内存或超多轮次（拒绝服务 / 卡死）
    if !(8 * 1024..=1024 * 1024).contains(&m) || !(1..=20).contains(&t) || !(1..=16).contains(&p) {
        return Err("保险库加密参数超出安全范围，已拒绝".into());
    }
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&data[21..21 + SALT_LEN]);
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&data[37..37 + NONCE_LEN]);
    Ok(Envelope {
        kdf: KdfParams {
            m_cost_kib: m,
            t_cost: t,
            p_cost: p,
        },
        salt,
        nonce,
        aad: data[..AAD_LEN].to_vec(),
        ciphertext: data[HEADER_LEN..].to_vec(),
    })
}

pub fn decrypt(
    key: &[u8; 32],
    env: &Envelope,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let pt = cipher
        .decrypt(
            Nonce::from_slice(&env.nonce),
            Payload {
                msg: &env.ciphertext,
                aad: &env.aad,
            },
        )
        .map_err(|_| "密码错误，或文件已损坏".to_string())?;
    Ok(Zeroizing::new(pt))
}

/// 用密码解密一个完整保险库文件；返回派生出的密钥、salt、KDF 参数和明文。
pub fn open_with_password(
    password: &str,
    data: &[u8],
) -> Result<
    (
        Zeroizing<[u8; 32]>,
        [u8; SALT_LEN],
        KdfParams,
        Zeroizing<Vec<u8>>,
    ),
    String,
> {
    let env = parse_envelope(data)?;
    let key = derive_key(password, &env.salt, &env.kdf)?;
    let pt = decrypt(&key, &env)?;
    Ok((key, env.salt, env.kdf, pt))
}

/// 常量时间比较两个密钥。
pub fn ct_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_wrong_password() {
        let kdf = KdfParams {
            m_cost_kib: 8 * 1024,
            t_cost: 1,
            p_cost: 1,
        };
        let salt = random_salt();
        let key = derive_key("correct horse battery staple", &salt, &kdf).unwrap();
        let blob = encrypt(&key, &salt, &kdf, b"{\"hello\":1}").unwrap();
        // 重新用密码打开
        let (key2, salt2, kdf2, pt) =
            open_with_password("correct horse battery staple", &blob).unwrap();
        assert_eq!(salt, salt2);
        assert_eq!(kdf.m_cost_kib, kdf2.m_cost_kib);
        assert!(ct_eq(&key, &key2));
        assert_eq!(pt.as_slice(), b"{\"hello\":1}");

        // 错误密码必须失败
        assert!(open_with_password("wrong password", &blob).is_err());
        // 篡改一个字节必须失败
        let mut tampered = blob.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert!(open_with_password("correct horse battery staple", &tampered).is_err());
    }

    #[test]
    fn malformed_blobs_never_panic() {
        let mut state = 0x9e3779b97f4a7c15u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u8
        };
        for len in [0usize, 1, 5, 8, 12, 20, 40, 64, 100, 300, 1024] {
            for _ in 0..12 {
                let blob: Vec<u8> = (0..len).map(|_| next()).collect();
                assert!(open_with_password("pw", &blob).is_err());
            }
        }
        // 正确的魔数 + 超范围 KDF 参数必须被拒绝而不是卡死
        let mut huge = b"TWOFA01\n".to_vec();
        huge.push(KDF_ARGON2ID);
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&[0u8; SALT_LEN + NONCE_LEN + TAG_LEN]);
        assert!(open_with_password("pw", &huge).is_err());
    }
}
