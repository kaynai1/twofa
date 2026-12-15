//! 保险库数据模型、配置、原子写入与实时备份。

use crate::crypto::{self, KdfParams};
use crate::security;
use data_encoding::BASE64;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::{Zeroize, Zeroizing};

const LATEST_FILE: &str = "twofa-latest.2fa";
const SNAPSHOT_INTERVAL_SECS: i64 = 600; // 每 10 分钟最多留一份历史快照
pub const CURRENT_VERSION: u32 = 2;

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn default_algorithm() -> String {
    "SHA1".into()
}
fn default_digits() -> u32 {
    6
}
fn default_period() -> u32 {
    30
}
fn default_otp_type() -> String {
    "totp".into()
}
fn default_theme() -> String {
    "system".into()
}
fn default_lang() -> String {
    "zh".into()
}
fn default_accent() -> String {
    "#ff3b5c".into()
}
fn default_bg_style() -> String {
    "plain".into()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default = "default_algorithm")]
    pub algorithm: String,
    #[serde(default = "default_digits")]
    pub digits: u32,
    #[serde(default = "default_period")]
    pub period: u32,
    #[serde(default)]
    pub note: String,
    #[serde(default = "default_otp_type")]
    pub otp_type: String,
    #[serde(default)]
    pub counter: u64,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub last_used_at: i64,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub icon_color: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    /// Steam 令牌附加信息（随保险库加密保存）：steam_id、identity_secret、device_id
    #[serde(default)]
    pub steam_id: u64,
    #[serde(default)]
    pub steam_identity_secret: String,
    #[serde(default)]
    pub steam_device_id: String,
    /// 单账户 TOTP 时间偏移（秒，-30..30）
    #[serde(default)]
    pub offset_secs: i32,
    /// 加密备注（随保险库加密保存，适合放恢复码/备用邮箱等）
    #[serde(default)]
    pub secure_note: String,
    /// 建议轮换周期（天，0 表示不提醒）
    #[serde(default)]
    pub rotate_days: u32,
    /// 密钥最近一次变更时间
    #[serde(default)]
    pub secret_changed_at: i64,
}

impl Account {
    pub fn title(&self) -> String {
        if !self.issuer.is_empty() {
            self.issuer.clone()
        } else if !self.name.is_empty() {
            self.name.clone()
        } else {
            "未命名".into()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TrashEntry {
    pub account: Account,
    #[serde(default)]
    pub deleted_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VaultData {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub trash: Vec<TrashEntry>,
    #[serde(default)]
    pub settings: Option<serde_json::Value>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    /// 单调递增的保险库写入序号（用于检测被替换成旧备份）
    #[serde(default)]
    pub seq: u64,
}

impl VaultData {
    pub fn new() -> Self {
        let now = now_ts();
        Self {
            version: CURRENT_VERSION,
            accounts: Vec::new(),
            trash: Vec::new(),
            settings: None,
            created_at: now,
            updated_at: now,
            seq: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VaultMeta {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub is_decoy: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    pub exists: bool,
    pub active: bool,
    pub is_decoy: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub extra_backup_dirs: Vec<String>,
    pub auto_lock_secs: u32,
    pub keep_snapshots: u32,
    pub last_backup_at: i64,
    pub last_backup_ok_at: i64,
    pub backup_last_error: String,
    pub pending_backup_dirs: Vec<String>,
    pub retention_days: u32,
    pub last_drill_at: i64,
    pub drill_interval_days: u32,
    pub lock_on_hide: bool,
    pub lock_on_minimize: bool,
    pub lock_on_system_lock: bool,
    pub lock_on_sleep: bool,
    pub lock_on_exit: bool,
    pub clear_clipboard_on_lock: bool,
    pub clipboard_clear_secs: u32,
    pub clipboard_exclude_history: bool,
    pub privacy_mode: bool,
    pub expiry_guard: bool,
    pub prevent_screenshots: bool,
    pub max_failed_attempts: u32,
    pub failed_lockout_secs: u32,
    pub password_hint: String,
    pub recovery_blob: String,
    pub hello_enabled: bool,
    pub hello_blob: String,
    pub audit_enabled: bool,
    pub hotkey_show: String,
    pub hotkey_lock: String,
    pub hotkey_search: String,
    pub auto_start: bool,
    pub start_minimized: bool,
    pub always_on_top: bool,
    pub window_state: Option<WindowState>,
    pub theme: String,
    pub accent_color: String,
    pub bg_style: String,
    pub language: String,
    pub reduce_motion: bool,
    pub high_contrast: bool,
    pub ui_scale: f64,
    pub update_url: String,
    pub api_enabled: bool,
    pub api_port: u16,
    pub api_token: String,
    pub api_read_token: String,
    pub lan_enabled: bool,
    pub lan_port: u16,
    pub lan_code: String,
    pub lan_https: bool,
    pub lan_pair_confirm: bool,
    pub active_vault: String,
    pub vaults: Vec<VaultMeta>,
    pub sync_settings_with_backup: bool,
    pub trash_days: u32,
    pub onboarding_done: bool,
    pub custom_background: String,
    pub verify_backup_after_write: bool,
    pub password_hint_enc: String,
    pub gfs_retention: bool,
    pub list_density: String,
    pub device_id: String,
    pub last_vault_seq: u64,
    pub last_crash: String,
    pub webdav_url: String,
    pub webdav_username: String,
    pub webdav_password_enc: String,
    pub webdav_auto_backup: bool,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_bucket: String,
    pub s3_prefix: String,
    pub s3_access_key: String,
    pub s3_secret_enc: String,
    pub s3_path_style: bool,
    pub s3_auto_backup: bool,
    pub last_audit_anchor: String,
    pub auto_snapshot_hours: u32,
    pub last_auto_snapshot_at: i64,
    pub webdav_retry_at: i64,
    pub webdav_retry_attempts: u32,
    pub webdav_last_error: String,
    pub webdav_last_upload_at: i64,
    pub s3_retry_at: i64,
    pub s3_retry_attempts: u32,
    pub s3_last_error: String,
    pub s3_last_upload_at: i64,
    pub decoy_prev_vault: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            extra_backup_dirs: Vec::new(),
            auto_lock_secs: 300,
            keep_snapshots: 30,
            last_backup_at: 0,
            last_backup_ok_at: 0,
            backup_last_error: String::new(),
            pending_backup_dirs: Vec::new(),
            retention_days: 0,
            last_drill_at: 0,
            drill_interval_days: 30,
            lock_on_hide: false,
            lock_on_minimize: false,
            lock_on_system_lock: true,
            lock_on_sleep: true,
            lock_on_exit: true,
            clear_clipboard_on_lock: true,
            clipboard_clear_secs: 30,
            clipboard_exclude_history: true,
            privacy_mode: false,
            expiry_guard: true,
            prevent_screenshots: false,
            max_failed_attempts: 5,
            failed_lockout_secs: 30,
            password_hint: String::new(),
            recovery_blob: String::new(),
            hello_enabled: false,
            hello_blob: String::new(),
            audit_enabled: false,
            hotkey_show: "Ctrl+Alt+T".into(),
            hotkey_lock: "Ctrl+Alt+L".into(),
            hotkey_search: "Ctrl+Alt+F".into(),
            auto_start: false,
            start_minimized: false,
            always_on_top: false,
            window_state: None,
            theme: default_theme(),
            accent_color: default_accent(),
            bg_style: default_bg_style(),
            language: default_lang(),
            reduce_motion: false,
            high_contrast: false,
            ui_scale: 1.0,
            update_url: String::new(),
            api_enabled: false,
            api_port: 17632,
            api_token: String::new(),
            api_read_token: String::new(),
            lan_enabled: false,
            lan_port: 17633,
            lan_code: String::new(),
            lan_https: false,
            lan_pair_confirm: false,
            active_vault: "default".into(),
            vaults: Vec::new(),
            sync_settings_with_backup: true,
            trash_days: 30,
            onboarding_done: false,
            custom_background: String::new(),
            verify_backup_after_write: true,
            password_hint_enc: String::new(),
            gfs_retention: false,
            list_density: "comfortable".into(),
            device_id: String::new(),
            last_vault_seq: 0,
            last_crash: String::new(),
            webdav_url: String::new(),
            webdav_username: String::new(),
            webdav_password_enc: String::new(),
            webdav_auto_backup: false,
            s3_endpoint: String::new(),
            s3_region: "us-east-1".into(),
            s3_bucket: String::new(),
            s3_prefix: "twofa/".into(),
            s3_access_key: String::new(),
            s3_secret_enc: String::new(),
            s3_path_style: true,
            s3_auto_backup: false,
            last_audit_anchor: String::new(),
            auto_snapshot_hours: 0,
            last_auto_snapshot_at: 0,
            webdav_retry_at: 0,
            webdav_retry_attempts: 0,
            webdav_last_error: String::new(),
            webdav_last_upload_at: 0,
            s3_retry_at: 0,
            s3_retry_attempts: 0,
            s3_last_error: String::new(),
            s3_last_upload_at: 0,
            decoy_prev_vault: String::new(),
        }
    }
}

impl Config {
    /// 存在保险库里随备份迁移的便携设置（不含本机路径、令牌等）。
    pub fn portable_snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "autoLockSecs": self.auto_lock_secs,
            "keepSnapshots": self.keep_snapshots,
            "retentionDays": self.retention_days,
            "lockOnHide": self.lock_on_hide,
            "lockOnMinimize": self.lock_on_minimize,
            "lockOnSystemLock": self.lock_on_system_lock,
            "lockOnSleep": self.lock_on_sleep,
            "clearClipboardOnLock": self.clear_clipboard_on_lock,
            "clipboardClearSecs": self.clipboard_clear_secs,
            "clipboardExcludeHistory": self.clipboard_exclude_history,
            "privacyMode": self.privacy_mode,
            "expiryGuard": self.expiry_guard,
            "preventScreenshots": self.prevent_screenshots,
            "maxFailedAttempts": self.max_failed_attempts,
            "failedLockoutSecs": self.failed_lockout_secs,
            "auditEnabled": self.audit_enabled,
            "hotkeyShow": self.hotkey_show,
            "hotkeyLock": self.hotkey_lock,
            "hotkeySearch": self.hotkey_search,
            "theme": self.theme,
            "accentColor": self.accent_color,
            "bgStyle": self.bg_style,
            "language": self.language,
            "reduceMotion": self.reduce_motion,
            "highContrast": self.high_contrast,
            "uiScale": self.ui_scale,
            "verifyBackupAfterWrite": self.verify_backup_after_write,
            "gfsRetention": self.gfs_retention,
            "listDensity": self.list_density,
        })
    }

    pub fn apply_portable(&mut self, v: &serde_json::Value) {
        fn u32v(v: &serde_json::Value, k: &str) -> Option<u32> {
            v.get(k).and_then(|x| x.as_u64()).map(|n| n as u32)
        }
        fn boolv(v: &serde_json::Value, k: &str) -> Option<bool> {
            v.get(k).and_then(|x| x.as_bool())
        }
        fn strv(v: &serde_json::Value, k: &str) -> Option<String> {
            v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string())
        }
        if let Some(n) = u32v(v, "autoLockSecs") { self.auto_lock_secs = n.min(86_400); }
        if let Some(n) = u32v(v, "keepSnapshots") { self.keep_snapshots = n.clamp(1, 500); }
        if let Some(n) = u32v(v, "retentionDays") { self.retention_days = n.min(3650); }
        if let Some(b) = boolv(v, "lockOnHide") { self.lock_on_hide = b; }
        if let Some(b) = boolv(v, "lockOnMinimize") { self.lock_on_minimize = b; }
        if let Some(b) = boolv(v, "lockOnSystemLock") { self.lock_on_system_lock = b; }
        if let Some(b) = boolv(v, "lockOnSleep") { self.lock_on_sleep = b; }
        if let Some(b) = boolv(v, "clearClipboardOnLock") { self.clear_clipboard_on_lock = b; }
        if let Some(n) = u32v(v, "clipboardClearSecs") { self.clipboard_clear_secs = n.min(600); }
        if let Some(b) = boolv(v, "clipboardExcludeHistory") { self.clipboard_exclude_history = b; }
        if let Some(b) = boolv(v, "privacyMode") { self.privacy_mode = b; }
        if let Some(b) = boolv(v, "expiryGuard") { self.expiry_guard = b; }
        if let Some(b) = boolv(v, "preventScreenshots") { self.prevent_screenshots = b; }
        if let Some(n) = u32v(v, "maxFailedAttempts") { self.max_failed_attempts = n.clamp(1, 20); }
        if let Some(n) = u32v(v, "failedLockoutSecs") { self.failed_lockout_secs = n.min(3600); }
        if let Some(b) = boolv(v, "auditEnabled") { self.audit_enabled = b; }
        if let Some(s) = strv(v, "hotkeyShow") { if !s.trim().is_empty() { self.hotkey_show = s; } }
        if let Some(s) = strv(v, "hotkeyLock") { if !s.trim().is_empty() { self.hotkey_lock = s; } }
        if let Some(s) = strv(v, "hotkeySearch") { if !s.trim().is_empty() { self.hotkey_search = s; } }
        if let Some(s) = strv(v, "theme") { self.theme = s; }
        if let Some(s) = strv(v, "accentColor") { self.accent_color = s; }
        if let Some(s) = strv(v, "bgStyle") { self.bg_style = s; }
        if let Some(s) = strv(v, "language") { self.language = s; }
        if let Some(b) = boolv(v, "reduceMotion") { self.reduce_motion = b; }
        if let Some(b) = boolv(v, "highContrast") { self.high_contrast = b; }
        if let Some(s) = strv(v, "customBackground") { self.custom_background = s; }
        if let Some(n) = v.get("uiScale").and_then(|x| x.as_f64()) {
            self.ui_scale = n.clamp(0.6, 1.6);
        }
        if let Some(b) = boolv(v, "verifyBackupAfterWrite") { self.verify_backup_after_write = b; }
        if let Some(b) = boolv(v, "gfsRetention") { self.gfs_retention = b; }
        if let Some(s) = strv(v, "listDensity") { self.list_density = s; }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupReport {
    pub at: i64,
    pub files: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupDirHealth {
    pub path: String,
    pub is_default: bool,
    pub exists: bool,
    pub writable: bool,
    pub latest_exists: bool,
    pub latest_size: u64,
    pub latest_at: i64,
    pub snapshot_count: usize,
    pub pending: bool,
    pub error: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupCheck {
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub format_ok: bool,
    pub decrypt_ok: bool,
    pub error: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub format_ok: bool,
    pub current_key_ok: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged: usize,
    pub snapshot_accounts: usize,
    pub current_accounts: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExternalBackup {
    pub path: String,
    pub modified: i64,
    pub account_count: usize,
    pub updated_at: i64,
    pub newer: bool,
    pub readable: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MergeOutcome {
    pub added: usize,
    pub updated: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub restored: usize,
    pub pre_restore_snapshot: Option<String>,
    pub recovery_cleared: bool,
    pub new_password_applied: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct UnlockInfo {
    pub fallback_from: Option<String>,
    pub account_count: usize,
}

#[derive(Clone)]
pub struct Session {
    pub key: Zeroizing<[u8; 32]>,
    pub salt: [u8; 16],
    pub kdf: KdfParams,
    pub vault: VaultData,
}

pub struct Core {
    pub data_dir: PathBuf,
    pub vault_id: String,
    pub vault_path: PathBuf,
    pub config_path: PathBuf,
    pub config: Config,
    pub session: Option<Session>,
    pub last_activity: i64,
    pub failed_attempts: u32,
    pub locked_until: i64,
    pub last_unlock_note: String,
    pub crash_recovered: bool,
    pub hotkey_errors: Vec<String>,
    pub last_hidden_at: i64,
    pub last_undo: Option<VaultData>,
}

// ---------------------------------------------------------------------------
// 路径 / 原子写入 / 备份
// ---------------------------------------------------------------------------

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建目录 {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let result = (|| -> Result<(), String> {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| format!("无法写入 {}: {e}", path.display()))?;
        f.write_all(bytes)
            .map_err(|e| format!("写入 {} 失败: {e}", path.display()))?;
        f.sync_all().map_err(|e| format!("同步磁盘失败: {e}"))?;
        drop(f);
        fs::rename(&tmp, path).map_err(|e| format!("保存 {} 失败: {e}", path.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

pub fn vault_path_for(data_dir: &Path, id: &str) -> PathBuf {
    if id == "default" || id.is_empty() {
        data_dir.join("vault.2fa")
    } else {
        data_dir.join(format!("vault-{}.2fa", sanitize_id(id)))
    }
}

pub fn backup_dir_for(data_dir: &Path, id: &str) -> PathBuf {
    if id == "default" || id.is_empty() {
        data_dir.join("backups")
    } else {
        data_dir.join(format!("backups-{}", sanitize_id(id)))
    }
}

pub fn default_backup_dir(data_dir: &Path) -> PathBuf {
    backup_dir_for(data_dir, "default")
}

/// 识别历史快照文件名 twofa-YYYYMMDD-HHMMSS.2fa，返回时间戳字符串。
fn snapshot_stamp(name: &str) -> Option<String> {
    let rest = name.strip_prefix("twofa-")?.strip_suffix(".2fa")?;
    if rest.len() == 15
        && rest.as_bytes()[8] == b'-'
        && rest
            .chars()
            .enumerate()
            .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
    {
        Some(rest.to_string())
    } else {
        None
    }
}

fn list_snapshots(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if let Some(stamp) = snapshot_stamp(name) {
                    out.push((stamp, path));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn stamp_to_naive(stamp: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S").ok()
}

fn file_mtime_ts(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn stale_enough(stamp: &str, cutoff: chrono::NaiveDateTime) -> bool {
    stamp_to_naive(stamp).map(|t| t < cutoff).unwrap_or(false)
}

/// 某份历史快照在 GFS 分层保留策略下是否保留：最近 1 小时全部保留，之后每小时 1 份（24 小时）、
/// 每天 1 份（30 天）、每月 1 份（12 个月）。
fn gfs_should_keep(stamp: &str, now: chrono::NaiveDateTime, keep_set: &mut std::collections::HashSet<String>, keep_date: &mut std::collections::HashSet<String>, keep_month: &mut std::collections::HashSet<String>) -> bool {
    let Some(t) = stamp_to_naive(stamp) else { return true };
    let age = now - t;
    if age.num_seconds() < 3600 {
        keep_set.insert(stamp.to_string());
        return true;
    }
    if age.num_hours() < 24 {
        let key = format!("h{}", t.format("%Y%m%d%H"));
        if keep_date.insert(key) { keep_set.insert(stamp.to_string()); return true; }
        return false;
    }
    if age.num_days() < 30 {
        let key = format!("d{}", t.format("%Y%m%d"));
        if keep_date.insert(key) { keep_set.insert(stamp.to_string()); return true; }
        return false;
    }
    if age.num_days() < 366 {
        let key = format!("m{}", t.format("%Y%m"));
        if keep_month.insert(key) { keep_set.insert(stamp.to_string()); return true; }
        return false;
    }
    false
}

/// 计算在本次写入/清理中会被删除的快照列表（供界面预览）。
pub fn snapshot_cleanup_preview(config: &Config, dir: &Path) -> Vec<(String, u64)> {
    let snaps = list_snapshots(dir);
    if snaps.is_empty() { return Vec::new(); }
    let now = chrono::Local::now().naive_local();
    let mut keep: std::collections::HashSet<String> = std::collections::HashSet::new();
    if config.gfs_retention {
        let mut h = std::collections::HashSet::new();
        let mut m = std::collections::HashSet::new();
        for (stamp, _) in snaps.iter().rev() {
            gfs_should_keep(stamp, now, &mut keep, &mut h, &mut m);
        }
    } else {
        let k = config.keep_snapshots.clamp(1, 500) as usize;
        for (stamp, _) in snaps.iter().skip(snaps.len().saturating_sub(k)) {
            keep.insert(stamp.clone());
        }
    }
    let cutoff = if config.retention_days > 0 {
        Some(now - chrono::Duration::days(config.retention_days as i64))
    } else { None };
    snaps.into_iter().filter_map(|(stamp, path)| {
        let expired = cutoff.map(|c| stale_enough(&stamp, c)).unwrap_or(false);
        if keep.contains(&stamp) && !expired { return None; }
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Some((path.display().to_string(), size))
    }).collect()
}

fn write_default_dir(
    dir: &Path,
    bytes: &[u8],
    now: chrono::DateTime<chrono::Local>,
    force_snapshot: bool,
    config: &Config,
    report: &mut BackupReport,
) {
    if let Err(e) = fs::create_dir_all(dir) {
        report
            .warnings
            .push(format!("默认备份目录不可用 {}: {e}", dir.display()));
        return;
    }
    let latest = dir.join(LATEST_FILE);
    match atomic_write(&latest, bytes) {
        Ok(_) => report.files.push(latest.display().to_string()),
        Err(e) => report.warnings.push(e),
    }
    let snaps = list_snapshots(dir);
    let need_snapshot = force_snapshot
        || snaps.is_empty()
        || snaps
            .last()
            .and_then(|(s, _)| stamp_to_naive(s))
            .map(|t| (now.naive_local() - t).num_seconds() >= SNAPSHOT_INTERVAL_SECS)
            .unwrap_or(true);
    if need_snapshot {
        let snap = dir.join(format!("twofa-{}.2fa", now.format("%Y%m%d-%H%M%S")));
        match atomic_write(&snap, bytes) {
            Ok(_) => report.files.push(snap.display().to_string()),
            Err(e) => report.warnings.push(e),
        }
    }
    // 清理超量 / 超期快照
    let mut snaps = list_snapshots(dir);
    if config.gfs_retention {
        let naive = now.naive_local();
        let mut keep: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut h = std::collections::HashSet::new();
        let mut m = std::collections::HashSet::new();
        for (stamp, _) in snaps.iter().rev() {
            gfs_should_keep(stamp, naive, &mut keep, &mut h, &mut m);
        }
        for (stamp, path) in snaps.drain(..) {
            if !keep.contains(&stamp) {
                let _ = fs::remove_file(path);
            }
        }
    } else {
        let keep = config.keep_snapshots.clamp(1, 500) as usize;
        if snaps.len() > keep {
            let remove_n = snaps.len() - keep;
            for (_, path) in snaps.drain(0..remove_n) {
                let _ = fs::remove_file(path);
            }
        }
    }
    if config.retention_days > 0 {
        let cutoff = now.naive_local() - chrono::Duration::days(config.retention_days as i64);
        for (stamp, path) in list_snapshots(dir) {
            if stale_enough(&stamp, cutoff) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn write_extra_dir(
    dir_str: &str,
    bytes: &[u8],
    now: chrono::DateTime<chrono::Local>,
    config: &Config,
    report: &mut BackupReport,
    pending: &mut Vec<String>,
) -> Result<(), String> {
    let dir = Path::new(dir_str);
    if let Err(e) = fs::create_dir_all(dir) {
        let msg = format!("备份目录不可用 {dir_str}（{e}），已稍后重试");
        report.warnings.push(msg.clone());
        if !pending.iter().any(|d| d == dir_str) {
            pending.push(dir_str.to_string());
        }
        return Err(msg);
    }
    let latest = dir.join(LATEST_FILE);
    if let Err(e) = atomic_write(&latest, bytes) {
        report.warnings.push(e.clone());
        if !pending.iter().any(|d| d == dir_str) {
            pending.push(dir_str.to_string());
        }
        return Err(e);
    }
    report.files.push(latest.display().to_string());
    let daily = dir.join(format!("twofa-{}.2fa", now.format("%Y%m%d")));
    match atomic_write(&daily, bytes) {
        Ok(_) => report.files.push(daily.display().to_string()),
        Err(e) => report.warnings.push(e),
    }
    // 清理按天保留的旧备份
    if config.retention_days > 0 {
        let cutoff = now.naive_local() - chrono::Duration::days(config.retention_days as i64);
        if let Ok(rd) = fs::read_dir(dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if let Some(rest) = name.strip_prefix("twofa-").and_then(|s| s.strip_suffix(".2fa")) {
                        if rest.len() == 8 && rest.chars().all(|c| c.is_ascii_digit()) {
                            if let Ok(d) = chrono::NaiveDate::parse_from_str(rest, "%Y%m%d") {
                                if d.and_hms_opt(0, 0, 0).map(|t| t < cutoff).unwrap_or(false) {
                                    let _ = fs::remove_file(p);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    pending.retain(|d| d != dir_str);
    Ok(())
}

fn write_backups_at(
    config: &Config,
    data_dir: &Path,
    vault_id: &str,
    bytes: &[u8],
    force_snapshot: bool,
    pending: &mut Vec<String>,
) -> BackupReport {
    let now = chrono::Local::now();
    let mut report = BackupReport {
        at: now.timestamp(),
        files: Vec::new(),
        warnings: Vec::new(),
    };
    let backup_dir = backup_dir_for(data_dir, vault_id);
    write_default_dir(&backup_dir, bytes, now, force_snapshot, config, &mut report);
    for dir_str in &config.extra_backup_dirs {
        let _ = write_extra_dir(dir_str, bytes, now, config, &mut report, pending);
    }
    report
}

/// 是否到达定时自动快照时间：以最近一次自动快照或任意备份中较晚者为起点。
pub fn auto_snapshot_due(now: i64, last_auto_snapshot_at: i64, last_backup_at: i64, hours: u32) -> bool {
    hours > 0 && now - last_auto_snapshot_at.max(last_backup_at) >= hours as i64 * 3600
}

/// 把加密后的保险库字节写入默认备份目录和所有额外备份目录。
pub fn write_backups(
    config: &Config,
    data_dir: &Path,
    bytes: &[u8],
    force_snapshot: bool,
) -> BackupReport {
    let mut pending = Vec::new();
    write_backups_at(config, data_dir, "default", bytes, force_snapshot, &mut pending)
}

fn validate_vault(v: &VaultData) -> Result<(), String> {
    if v.version > CURRENT_VERSION {
        return Err(format!(
            "备份来自更新版本的 2FA 验证器（数据版本 {}），请先升级应用",
            v.version
        ));
    }
    Ok(())
}

pub fn migrate_vault(mut v: VaultData) -> Result<VaultData, String> {
    validate_vault(&v)?;
    if v.version < CURRENT_VERSION {
        // v1 -> v2：补全 HOTP/Steam/分组/回收站等新字段
        for a in v.accounts.iter_mut().chain(v.trash.iter_mut().map(|t| &mut t.account)) {
            if a.otp_type.trim().is_empty() {
                a.otp_type = "totp".into();
            }
            if a.digits == 0 {
                a.digits = 6;
            }
            if a.period == 0 {
                a.period = 30;
            }
            if a.algorithm.trim().is_empty() {
                a.algorithm = "SHA1".into();
            }
        }
        v.version = CURRENT_VERSION;
    }
    Ok(v)
}

fn decrypt_vault_with_key(
    key: &[u8; 32],
    data: &[u8],
) -> Result<(Zeroizing<[u8; 32]>, [u8; 16], KdfParams, VaultData), String> {
    let env = crypto::parse_envelope(data)?;
    let plaintext = crypto::decrypt(key, &env)?;
    let vault: VaultData = serde_json::from_slice(&plaintext)
        .map_err(|_| "保险库数据格式无效，文件可能已损坏".to_string())?;
    let vault = migrate_vault(vault)?;
    let mut k = [0u8; 32];
    k.copy_from_slice(key);
    Ok((Zeroizing::new(k), env.salt, env.kdf, vault))
}

fn gen_token(len: usize) -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let mut out = String::new();
    for _ in 0..len {
        out.push(CHARS[(rng.next_u32() as usize) % CHARS.len()] as char);
    }
    out
}

fn normalize_recovery_code(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

pub fn password_score(password: &str) -> (u8, String) {
    let chars: Vec<char> = password.chars().collect();
    let mut score = 0u8;
    if chars.len() >= 8 { score += 1; }
    if chars.len() >= 12 { score += 1; }
    if chars.len() >= 16 { score += 1; }
    let has_lower = chars.iter().any(|c| c.is_ascii_lowercase());
    let has_upper = chars.iter().any(|c| c.is_ascii_uppercase());
    let has_digit = chars.iter().any(|c| c.is_ascii_digit());
    let has_sym = chars.iter().any(|c| !c.is_ascii_alphanumeric() && !c.is_whitespace());
    if has_lower && has_upper { score += 1; }
    if has_digit { score += 1; }
    if has_sym { score += 1; }
    if chars.len() < 8 { score = score.min(1); }
    let label = match score {
        0..=2 => "较弱",
        3..=4 => "一般",
        5 => "较强",
        _ => "很强",
    };
    (score, label.to_string())
}

fn audit_hash(body: &serde_json::Value) -> String {
    let canonical = serde_json::to_string(body).unwrap_or_default();
    let mut h = Sha256::new();
    h.update(canonical.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn read_lockout_state(data_dir: &Path) -> (u32, i64) {
    let path = data_dir.join("lockout.dat");
    let Ok(raw) = fs::read_to_string(&path) else { return (0, 0) };
    let Some(text) = unprotect_text(raw.trim()) else { return (0, 0) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return (0, 0) };
    let failed = v.get("failed").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let until = v.get("until").and_then(|x| x.as_i64()).unwrap_or(0);
    if until <= now_ts() { (0, 0) } else { (failed, until) }
}

pub(crate) fn protect_text(text: &str) -> String {
    match security::protect_bytes(text.as_bytes()) {
        Ok(v) => v,
        Err(_) => format!("plain:{}", BASE64.encode(text.as_bytes())),
    }
}

pub(crate) fn unprotect_text(b64: &str) -> Option<String> {
    if b64.is_empty() { return None; }
    if let Some(rest) = b64.strip_prefix("plain:") {
        return BASE64.decode(rest.as_bytes()).ok().and_then(|b| String::from_utf8(b).ok());
    }
    security::unprotect_bytes(b64).ok().and_then(|b| String::from_utf8(b).ok())
}

impl Core {
    pub fn new(data_dir: PathBuf) -> Self {
        let config_path = data_dir.join("config.json");
        let raw_config = fs::read(&config_path).ok();
        let mut corrupt_backed_up = false;
        let mut config = match raw_config.as_ref().and_then(|b| serde_json::from_slice::<Config>(b).ok()) {
            Some(c) => c,
            None => {
                if let Some(bytes) = raw_config {
                    if !bytes.is_empty() && bytes.iter().any(|b| !b.is_ascii_whitespace()) {
                        let dest = data_dir.join(format!("config.corrupt-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S")));
                        let _ = fs::write(&dest, &bytes);
                        corrupt_backed_up = true;
                    }
                }
                Config::default()
            }
        };
        if let Some(hint) = unprotect_text(&config.password_hint_enc) {
            if config.password_hint.is_empty() {
                config.password_hint = hint;
            }
        }
        if config.device_id.is_empty() {
            config.device_id = gen_token(16).to_lowercase();
        }
        if config.list_density.trim().is_empty() {
            config.list_density = "comfortable".into();
        }
        let crash_log = data_dir.join("crash.log");
        if crash_log.exists() {
            config.last_crash = fs::read_to_string(&crash_log).unwrap_or_default();
            let _ = fs::remove_file(&crash_log);
        }
        if corrupt_backed_up {
            crate::diag::log("WARN", "配置文件解析失败，已备份为 config.corrupt-*.json 并使用默认设置");
        }
        if config.vaults.is_empty() {
            config.vaults.push(VaultMeta {
                id: "default".into(),
                name: "默认保险库".into(),
                created_at: now_ts(),
                is_decoy: false,
            });
        }
        if config.vaults.iter().all(|v| v.id != "default") {
            config.vaults.insert(0, VaultMeta {
                id: "default".into(),
                name: "默认保险库".into(),
                created_at: now_ts(),
                is_decoy: false,
            });
        }
        if config.active_vault.is_empty() || config.vaults.iter().all(|v| v.id != config.active_vault) {
            config.active_vault = "default".into();
        }
        if config.max_failed_attempts == 0 {
            config.max_failed_attempts = 5;
        }
        if config.clipboard_clear_secs == 0 {
            config.clipboard_clear_secs = 30;
        }
        if config.ui_scale <= 0.0 {
            config.ui_scale = 1.0;
        }
        // 清理可能落在磁盘上的旧版测试/迁移残留，并检查上次是否异常退出
        let crash_marker = data_dir.join(".running");
        let crash_recovered = crash_marker.exists();
        let _ = fs::write(&crash_marker, format!("{}", std::process::id()));
        let vault_id = config.active_vault.clone();
        let vault_path = vault_path_for(&data_dir, &vault_id);
        let (failed_attempts, locked_until) = read_lockout_state(&data_dir);
        let crash_recovered = crash_recovered || !config.last_crash.is_empty();
        Self {
            data_dir,
            vault_id,
            vault_path,
            config_path,
            config,
            session: None,
            last_activity: 0,
            failed_attempts,
            locked_until,
            last_unlock_note: String::new(),
            crash_recovered,
            hotkey_errors: Vec::new(),
            last_hidden_at: 0,
            last_undo: None,
        }
    }

    pub fn mark_clean_exit(&self) {
        let _ = fs::remove_file(self.data_dir.join(".running"));
    }

    pub fn save_config(&self) -> Result<(), String> {
        let mut out = self.config.clone();
        out.password_hint = String::new();
        out.password_hint_enc = if self.config.password_hint.is_empty() {
            String::new()
        } else {
            protect_text(&self.config.password_hint)
        };
        let bytes = serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?;
        atomic_write(&self.config_path, &bytes)
    }

    fn save_lockout_state(&self) {
        let path = self.data_dir.join("lockout.dat");
        let body = serde_json::json!({
            "failed": self.failed_attempts,
            "until": self.locked_until,
        });
        let payload = protect_text(&body.to_string());
        let _ = atomic_write(&path, payload.as_bytes());
    }

    fn clear_lockout_state(&self) {
        self.save_lockout_state();
    }

    pub fn audit(&self, event: &str, detail: &str) {
        if !self.config.audit_enabled {
            return;
        }
        let path = self.data_dir.join("audit.log");
        // 审计日志超过 5 MB 时轮转，保留旧文件并开启新的哈希链
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() > 5 * 1024 * 1024 {
                let rotated = self.data_dir.join(format!("audit-{}.log", chrono::Local::now().format("%Y%m%d-%H%M%S")));
                let _ = fs::rename(&path, rotated);
                let _ = fs::remove_file(self.data_dir.join("audit.anchor"));
            }
        }
        let prev = fs::read_to_string(&path)
            .ok()
            .and_then(|t| {
                t.lines().rev().find(|l| !l.trim().is_empty()).and_then(|l| {
                    serde_json::from_str::<serde_json::Value>(l)
                        .ok()
                        .and_then(|v| v.get("hash").and_then(|h| h.as_str()).map(|s| s.to_string()))
                })
            })
            .unwrap_or_default();
        let body = serde_json::json!({
            "at": now_ts(),
            "event": event,
            "detail": detail,
            "prev": prev,
        });
        let hash = audit_hash(&body);
        let mut line = body;
        if let Some(obj) = line.as_object_mut() {
            obj.insert("hash".into(), serde_json::Value::String(hash));
        }
        let last_hash = line.get("hash").and_then(|h| h.as_str()).unwrap_or("").to_string();
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{}", line);
            if !last_hash.is_empty() {
                let _ = fs::write(self.data_dir.join("audit.anchor"), last_hash.as_bytes());
            }
        }
    }

    /// 校验审计日志哈希链，返回 (总条数, 是否完整, 首个异常位置与原因)。
    pub fn verify_audit_chain(&self) -> (usize, bool, Option<usize>, String) {
        let path = self.data_dir.join("audit.log");
        let Ok(text) = fs::read_to_string(&path) else {
            return (0, true, None, String::new());
        };
        let mut prev = String::new();
        let mut count = 0usize;
        let mut last_got = String::new();
        for (idx, line) in text.lines().enumerate() {
            if line.trim().is_empty() { continue; }
            count += 1;
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                return (count, false, Some(idx + 1), "该行不是有效 JSON（日志被截断或改写）".into());
            };
            let got = v.get("hash").and_then(|h| h.as_str()).unwrap_or("").to_string();
            if got.is_empty() {
                // 旧版无哈希链的日志行：作为链起点之前的兼容内容，不判定为篡改。
                prev = String::new();
                continue;
            }
            let recorded_prev = v.get("prev").and_then(|p| p.as_str()).unwrap_or("").to_string();
            if !prev.is_empty() && recorded_prev != prev {
                return (count, false, Some(idx + 1), "prev 与上一条记录的 hash 不一致（中间可能有记录被删除、插入或改写）".into());
            }
            let mut body = v.clone();
            if let Some(obj) = body.as_object_mut() { obj.remove("hash"); }
            if audit_hash(&body) != got {
                return (count, false, Some(idx + 1), "记录内容的哈希与记录的 hash 不一致（内容被改写）".into());
            }
            last_got = got.clone();
            prev = got;
        }
        if let Ok(anchor) = fs::read_to_string(self.data_dir.join("audit.anchor")) {
            let anchor = anchor.trim().to_string();
            if !anchor.is_empty() && anchor != last_got && anchor != prev {
                return (count, false, Some(count.max(1)), "日志末尾哈希与本地链头锚点不一致（日志可能被截断或删除）".into());
            }
        }
        (count, true, None, String::new())
    }

    pub fn export_audit_text(&self) -> String {
        fs::read_to_string(self.data_dir.join("audit.log")).unwrap_or_default()
    }

    /// 紧急销毁：清空内存密钥并擦除保险库、备份、配置、审计与诊断日志。
    pub fn panic_wipe(&mut self) -> Result<(), String> {
        self.lock();
        let mut files: Vec<PathBuf> = Vec::new();
        files.push(self.data_dir.join("vault.2fa"));
        files.push(self.data_dir.join("config.json"));
        files.push(self.data_dir.join("audit.log"));
        files.push(self.data_dir.join(".running"));
        if let Ok(rd) = fs::read_dir(&self.data_dir) {
            for e in rd.flatten() {
                let p = e.path();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.starts_with("vault-") && name.ends_with(".2fa") {
                    files.push(p);
                }
            }
        }
        let mut dirs: Vec<PathBuf> = vec![self.data_dir.join("backups"), self.data_dir.join("logs")];
        if let Ok(rd) = fs::read_dir(&self.data_dir) {
            for e in rd.flatten() {
                let p = e.path();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.starts_with("backups-") && p.is_dir() {
                    dirs.push(p);
                }
            }
        }
        for d in &self.config.extra_backup_dirs {
            let dir = PathBuf::from(d);
            if let Ok(rd) = fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if name.ends_with(".2fa") && (name.starts_with("twofa-") || name.starts_with("pre-restore-")) {
                        files.push(p);
                    }
                }
            }
        }
        let wipe = |p: &Path| {
            if let Ok(meta) = fs::metadata(p) {
                let len = meta.len() as usize;
                if len <= 256 * 1024 * 1024 {
                    if let Ok(mut f) = fs::OpenOptions::new().write(true).open(p) {
                        let zeros = vec![0u8; len.min(1024 * 1024)];
                        let mut left = len;
                        while left > 0 {
                            let n = left.min(zeros.len());
                            if f.write_all(&zeros[..n]).is_err() { break; }
                            left -= n;
                        }
                        let _ = f.sync_all();
                    }
                }
            }
            let _ = fs::remove_file(p);
        };
        for f in &files { wipe(f); }
        for d in &dirs {
            if d.is_dir() {
                if let Ok(rd) = fs::read_dir(d) {
                    for e in rd.flatten() { wipe(&e.path()); }
                }
                let _ = fs::remove_dir_all(d);
            }
        }
        self.config = Config::default();
        self.config.vaults = vec![VaultMeta { id: "default".into(), name: "默认保险库".into(), created_at: now_ts(), is_decoy: false }];
        self.vault_id = "default".into();
        self.vault_path = vault_path_for(&self.data_dir, "default");
        self.failed_attempts = 0;
        self.locked_until = 0;
        self.last_activity = 0;
        self.last_unlock_note.clear();
        let _ = self.save_config();
        let _ = fs::remove_file(&self.config_path);
        Ok(())
    }

    pub fn read_audit_log(&self, limit: usize) -> Vec<serde_json::Value> {
        let path = self.data_dir.join("audit.log");
        let Ok(text) = fs::read_to_string(&path) else {
            return Vec::new();
        };
        let mut lines: Vec<serde_json::Value> = text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if lines.len() > limit {
            lines.drain(0..lines.len() - limit);
        }
        lines
    }

    pub fn clear_audit_log(&self) -> Result<(), String> {
        let path = self.data_dir.join("audit.log");
        if path.exists() {
            atomic_write(&path, b"")?;
        }
        Ok(())
    }

    pub fn save_undo(&mut self) {
        if let Some(s) = self.session.as_ref() {
            self.last_undo = Some(s.vault.clone());
        }
    }

    pub fn undo_last(&mut self) -> Result<BackupReport, String> {
        let vault = self.last_undo.take().ok_or("没有可以撤销的操作")?;
        {
            let s = self.session.as_mut().ok_or("保险库已锁定")?;
            s.vault = vault;
        }
        self.audit("undo", "last-change");
        self.persist(true)
    }

    pub fn lock(&mut self) {
        self.last_undo = None;
        if let Some(mut s) = self.session.take() {
            for a in s.vault.accounts.iter_mut().chain(s.vault.trash.iter_mut().map(|t| &mut t.account)) {
                a.secret.zeroize();
                a.note.zeroize();
                a.url.zeroize();
                a.icon.zeroize();
            }
        }
        self.last_activity = 0;
    }

    /// 用内存中缓存的密钥重新加密并保存保险库，同时写出全部备份。
    pub fn persist(&mut self, force_snapshot: bool) -> Result<BackupReport, String> {
        let snapshot_settings = self.config.portable_snapshot();
        let sync_settings = self.config.sync_settings_with_backup;
        let trash_days = self.config.trash_days;
        let next_seq = self.config.last_vault_seq.saturating_add(1).max(1);
        if let Some(s) = self.session.as_mut() {
            let now = now_ts();
            s.vault.updated_at = now;
            s.vault.version = CURRENT_VERSION;
            s.vault.seq = next_seq;
            if trash_days > 0 {
                let cutoff = now - trash_days as i64 * 86_400;
                s.vault.trash.retain(|t| t.deleted_at >= cutoff);
            }
            if sync_settings {
                s.vault.settings = Some(snapshot_settings);
            }
        }
        let bytes = {
            let session = self.session.as_ref().ok_or("保险库已锁定")?;
            let plaintext = Zeroizing::new(
                serde_json::to_vec(&session.vault).map_err(|e| format!("序列化失败: {e}"))?,
            );
            crypto::encrypt(&session.key, &session.salt, &session.kdf, &plaintext)?
        };
        atomic_write(&self.vault_path, &bytes)?;
        self.config.last_vault_seq = next_seq;
        let mut pending = self.config.pending_backup_dirs.clone();
        let report = if self.is_decoy_active() {
            // 诱饵保险库不写入真实保险库的额外备份目录，避免覆盖真实备份
            let mut cfg = self.config.clone();
            cfg.extra_backup_dirs.clear();
            let mut ignored = Vec::new();
            write_backups_at(
                &cfg,
                &self.data_dir,
                &self.vault_id,
                &bytes,
                force_snapshot,
                &mut ignored,
            )
        } else {
            let r = write_backups_at(
                &self.config,
                &self.data_dir,
                &self.vault_id,
                &bytes,
                force_snapshot,
                &mut pending,
            );
            self.config.pending_backup_dirs = pending;
            r
        };
        self.config.last_backup_at = report.at;
        let mut report = report;
        if self.config.verify_backup_after_write {
            if let Some(session) = self.session.as_ref() {
                for f in &report.files {
                    let p = Path::new(f);
                    let ok = fs::read(p)
                        .ok()
                        .and_then(|data| {
                            crypto::parse_envelope(&data)
                                .ok()
                                .and_then(|env| crypto::decrypt(&session.key, &env).ok())
                                .map(|_| ())
                        })
                        .is_some();
                    if !ok {
                        report.warnings.push(format!("写入后校验失败：{}", p.display()));
                    }
                }
            }
        }
        if report.warnings.is_empty() {
            self.config.last_backup_ok_at = report.at;
            self.config.backup_last_error.clear();
        } else {
            self.config.backup_last_error = report.warnings.join("；");
        }
        let _ = self.save_config();
        Ok(report)
    }

    fn check_lockout(&self) -> Result<(), String> {
        let now = now_ts();
        if self.locked_until > now {
            return Err(format!(
                "尝试次数过多，请在 {} 秒后重试",
                self.locked_until - now
            ));
        }
        Ok(())
    }

    fn record_failure(&mut self, base: String) -> String {
        self.failed_attempts += 1;
        let max = self.config.max_failed_attempts.max(1);
        let msg = if self.failed_attempts >= max {
            let secs = self.config.failed_lockout_secs.max(1) as i64;
            self.locked_until = now_ts() + secs;
            self.failed_attempts = 0;
            let _ = self.rename_log("unlock-failed", "too many attempts");
            format!("密码错误次数过多，已锁定 {secs} 秒")
        } else {
            let left = max - self.failed_attempts;
            format!("{base}（还可尝试 {left} 次）")
        };
        self.save_lockout_state();
        msg
    }

    fn rename_log(&self, event: &str, detail: &str) {
        self.audit(event, detail);
    }

    pub fn setup(&mut self, password: &str) -> Result<(), String> {
        if self.vault_path.exists() {
            return Err("保险库已存在，请直接解锁".into());
        }
        if password.chars().count() < 8 {
            return Err("主密码至少需要 8 个字符".into());
        }
        let salt = crypto::random_salt();
        let kdf = KdfParams::default();
        let key = crypto::derive_key(password, &salt, &kdf)?;
        security::lock_memory(key.as_ref());
        self.session = Some(Session {
            key,
            salt,
            kdf,
            vault: VaultData::new(),
        });
        self.last_activity = now_ts();
        self.last_unlock_note.clear();
        self.persist(true)?;
        self.audit("setup", "");
        Ok(())
    }

    fn try_unlock_candidates(&mut self, password: &str) -> Result<UnlockInfo, String> {
        let primary = fs::read(&self.vault_path);
        let mut first_err: Option<String> = None;
        match primary {
            Ok(data) => match crypto::open_with_password(password, &data) {
                Ok((key, salt, kdf, plaintext)) => {
                    match serde_json::from_slice::<VaultData>(&plaintext)
                        .map_err(|_| "保险库数据格式无效".to_string())
                        .and_then(migrate_vault)
                    {
                        Ok(vault) => {
                            let count = vault.accounts.len();
                            self.session = Some(Session { key, salt, kdf, vault });
                            return Ok(UnlockInfo { fallback_from: None, account_count: count });
                        }
                        Err(e) => first_err = Some(e),
                    }
                }
                Err(e) => first_err = Some(e),
            },
            Err(e) => first_err = Some(format!("读取保险库失败: {e}")),
        }

        // 本地保险库损坏/丢失时，尝试从默认备份和额外备份目录的 latest / 最新快照恢复
        let mut candidates: Vec<PathBuf> = Vec::new();
        let bdir = backup_dir_for(&self.data_dir, &self.vault_id);
        let latest = bdir.join(LATEST_FILE);
        if latest.exists() && latest != self.vault_path {
            candidates.push(latest);
        }
        let mut snaps = list_snapshots(&bdir);
        snaps.reverse();
        for (_, p) in snaps {
            if p != self.vault_path { candidates.push(p); }
        }
        if !self.is_decoy_active() {
            for d in &self.config.extra_backup_dirs {
                let p = Path::new(d).join(LATEST_FILE);
                if p.exists() { candidates.push(p); }
            }
        }
        for cand in candidates {
            let Ok(data) = fs::read(&cand) else { continue };
            let Ok((key, salt, kdf, plaintext)) = crypto::open_with_password(password, &data) else {
                continue;
            };
            let Ok(vault) = serde_json::from_slice::<VaultData>(&plaintext)
                .map_err(|_| "保险库数据格式无效".to_string())
                .and_then(migrate_vault)
            else {
                continue;
            };
            let count = vault.accounts.len();
            let from = cand.display().to_string();
            self.session = Some(Session { key, salt, kdf, vault });
            self.last_activity = now_ts();
            self.last_unlock_note = format!("本地保险库损坏，已自动从备份恢复：{from}");
            // 立刻用恢复出的数据重建本地保险库与 latest
            let _ = self.persist(true);
            return Ok(UnlockInfo {
                fallback_from: Some(from),
                account_count: count,
            });
        }
        Err(first_err.unwrap_or_else(|| "解锁失败".into()))
    }

    fn check_rollback_note(&mut self) {
        let Some(s) = self.session.as_ref() else { return };
        let seq = s.vault.seq;
        let last = self.config.last_vault_seq;
        if seq > 0 && last > 0 && seq < last {
            let msg = format!("安全提示：保险库序号（{seq}）低于本机记录（{last}），可能被替换成了旧备份，请核对账户是否完整");
            self.last_unlock_note = if self.last_unlock_note.is_empty() { msg.clone() } else { format!("{}；{msg}", self.last_unlock_note) };
            self.audit("vault-rollback", &format!("seq {seq} < {last}"));
        }
    }

    pub fn is_decoy_active(&self) -> bool {
        self.config.vaults.iter().any(|v| v.id == self.vault_id && v.is_decoy)
    }

    fn try_unlock_vault_by_password(&mut self, id: &str, password: &str, entering_decoy: bool) -> Option<UnlockInfo> {
        let path = vault_path_for(&self.data_dir, id);
        let data = fs::read(&path).ok()?;
        let (key, salt, kdf, plaintext) = crypto::open_with_password(password, &data).ok()?;
        let vault = serde_json::from_slice::<VaultData>(&plaintext)
            .ok()
            .and_then(|v| migrate_vault(v).ok())?;
        let count = vault.accounts.len();
        if entering_decoy {
            self.config.decoy_prev_vault = self.vault_id.clone();
        } else {
            self.config.decoy_prev_vault.clear();
        }
        self.vault_id = id.to_string();
        self.vault_path = path;
        self.config.active_vault = id.to_string();
        self.session = Some(Session { key, salt, kdf, vault });
        self.last_unlock_note.clear();
        let _ = self.save_config();
        Some(UnlockInfo { fallback_from: None, account_count: count })
    }

    pub fn unlock(&mut self, password: &str) -> Result<UnlockInfo, String> {
        self.check_lockout()?;
        let mut switched_vault = false;
        let res = match self.try_unlock_candidates(password) {
            Ok(info) => Ok(info),
            Err(e) => {
                let alt = if self.is_decoy_active() {
                    let prev = self.config.decoy_prev_vault.clone();
                    if !prev.is_empty() { self.try_unlock_vault_by_password(&prev, password, false) } else { None }
                } else {
                    let decoy = self.config.vaults.iter()
                        .find(|v| v.is_decoy && vault_path_for(&self.data_dir, &v.id).exists())
                        .map(|v| v.id.clone());
                    match decoy {
                        Some(id) => self.try_unlock_vault_by_password(&id, password, true),
                        None => None,
                    }
                };
                match alt {
                    Some(info) => { switched_vault = true; Ok(info) }
                    None => Err(e),
                }
            }
        };
        match res {
            Ok(info) => {
                self.failed_attempts = 0;
                self.locked_until = 0;
                self.save_lockout_state();
                self.last_activity = now_ts();
                if info.fallback_from.is_none() && !switched_vault {
                    self.last_unlock_note.clear();
                }
                if !switched_vault {
                    self.check_rollback_note();
                }
                self.audit("unlock", if info.fallback_from.is_some() { "backup-fallback" } else { "password" });
                Ok(info)
            }
            Err(e) => Err(self.record_failure(e)),
        }
    }

    fn unlock_with_key(&mut self, raw_key: &[u8; 32]) -> Result<UnlockInfo, String> {
        let mut fallback_from: Option<String> = None;
        let mut result: Option<(Zeroizing<[u8; 32]>, [u8; 16], KdfParams, VaultData)> = None;
        match fs::read(&self.vault_path) {
            Ok(data) => {
                if let Ok(v) = decrypt_vault_with_key(raw_key, &data) {
                    result = Some(v);
                }
            }
            Err(_) => {}
        }
        if result.is_none() {
            let mut candidates: Vec<PathBuf> = Vec::new();
            let bdir = backup_dir_for(&self.data_dir, &self.vault_id);
            let latest = bdir.join(LATEST_FILE);
            if latest.exists() && latest != self.vault_path { candidates.push(latest); }
            let mut snaps = list_snapshots(&bdir);
            snaps.reverse();
            for (_, p) in snaps {
                if p != self.vault_path { candidates.push(p); }
            }
            if !self.is_decoy_active() {
                for d in &self.config.extra_backup_dirs {
                    let p = Path::new(d).join(LATEST_FILE);
                    if p.exists() { candidates.push(p); }
                }
            }
            for cand in candidates {
                let Ok(data) = fs::read(&cand) else { continue };
                if let Ok(v) = decrypt_vault_with_key(raw_key, &data) {
                    fallback_from = Some(cand.display().to_string());
                    result = Some(v);
                    break;
                }
            }
        }
        let Some((key, salt, kdf, vault)) = result else {
            return Err("保险库与备份都已损坏，无法用该方式解锁".into());
        };
        security::lock_memory(key.as_ref());
        let count = vault.accounts.len();
        self.session = Some(Session { key, salt, kdf, vault });
        self.last_activity = now_ts();
        if fallback_from.is_some() {
            self.last_unlock_note = format!(
                "本地保险库损坏，已自动从备份恢复：{}",
                fallback_from.clone().unwrap_or_default()
            );
            let _ = self.persist(true);
        } else {
            self.last_unlock_note.clear();
        }
        Ok(UnlockInfo { fallback_from, account_count: count })
    }

    pub fn unlock_recovery(&mut self, code: &str) -> Result<UnlockInfo, String> {
        self.check_lockout()?;
        let normalized = normalize_recovery_code(code);
        let blob = self.config.recovery_blob.clone();
        let result = (|| -> Result<UnlockInfo, String> {
            if blob.is_empty() {
                return Err("尚未启用一次性恢复密钥".into());
            }
            let bytes = BASE64
                .decode(blob.as_bytes())
                .map_err(|_| "恢复密钥数据损坏".to_string())?;
            let (rkey, _, _, plaintext) = crypto::open_with_password(&normalized, &bytes)
                .map_err(|_| "恢复密钥不正确".to_string())?;
            if plaintext.len() != 32 {
                return Err("恢复密钥数据损坏".into());
            }
            let mut vault_key = [0u8; 32];
            vault_key.copy_from_slice(&plaintext);
            let info = self.unlock_with_key(&vault_key);
            vault_key.zeroize();
            let _ = rkey;
            info
        })();
        match result {
            Ok(info) => {
                self.failed_attempts = 0;
                self.locked_until = 0;
                self.save_lockout_state();
                if !self.config.recovery_blob.is_empty() {
                    self.config.recovery_blob.clear();
                    let _ = self.save_config();
                    self.audit("recovery", "used-and-invalidated");
                    self.last_unlock_note = if self.last_unlock_note.is_empty() {
                        "一次性恢复密钥已使用并失效，请尽快重新生成新的恢复密钥".into()
                    } else {
                        format!("{}；一次性恢复密钥已使用并失效，请重新生成", self.last_unlock_note)
                    };
                }
                self.audit("unlock", "recovery-key");
                self.check_rollback_note();
                Ok(info)
            }
            Err(e) => Err(self.record_failure(e)),
        }
    }

    pub fn enable_recovery(&mut self) -> Result<String, String> {
        let key_bytes: [u8; 32] = {
            let s = self.session.as_ref().ok_or("保险库已锁定")?;
            *s.key
        };
        let mut code = gen_token(24);
        let grouped = code
            .as_bytes()
            .chunks(6)
            .map(|c| std::str::from_utf8(c).unwrap_or("").to_string())
            .collect::<Vec<_>>()
            .join("-");
        let salt = crypto::random_salt();
        let kdf = KdfParams::default();
        let rkey = crypto::derive_key(&code, &salt, &kdf)?;
        let blob = crypto::encrypt(&rkey, &salt, &kdf, &key_bytes)?;
        code.zeroize();
        self.config.recovery_blob = BASE64.encode(&blob);
        self.config.password_hint = String::new();
        self.save_config()?;
        self.audit("recovery", "enabled");
        Ok(grouped)
    }

    pub fn disable_recovery(&mut self) -> Result<(), String> {
        self.config.recovery_blob.clear();
        self.save_config()?;
        self.audit("recovery", "disabled");
        Ok(())
    }

    pub fn unlock_hello(&mut self) -> Result<UnlockInfo, String> {
        self.check_lockout()?;
        let result = (|| -> Result<UnlockInfo, String> {
            if !self.config.hello_enabled || self.config.hello_blob.is_empty() {
                return Err("尚未启用 Windows Hello 解锁".into());
            }
            security::verify_hello("解锁 TwoFA 保险库")?;
            let raw = security::unprotect_bytes(&self.config.hello_blob)?;
            if raw.len() != 32 {
                return Err("Windows Hello 数据损坏".into());
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            let info = self.unlock_with_key(&key);
            key.zeroize();
            info
        })();
        match result {
            Ok(info) => {
                self.failed_attempts = 0;
                self.locked_until = 0;
                self.save_lockout_state();
                self.audit("unlock", "windows-hello");
                self.check_rollback_note();
                Ok(info)
            }
            Err(e) => Err(self.record_failure(e)),
        }
    }

    pub fn enable_hello(&mut self) -> Result<(), String> {
        let key_bytes: [u8; 32] = {
            let s = self.session.as_ref().ok_or("保险库已锁定")?;
            *s.key
        };
        security::verify_hello("启用 Windows Hello 解锁")?;
        let blob = security::protect_bytes(&key_bytes)?;
        self.config.hello_enabled = true;
        self.config.hello_blob = blob;
        self.save_config()?;
        self.audit("hello", "enabled");
        Ok(())
    }

    pub fn disable_hello(&mut self) -> Result<(), String> {
        self.config.hello_enabled = false;
        self.config.hello_blob.clear();
        self.save_config()?;
        self.audit("hello", "disabled");
        Ok(())
    }

    fn refresh_hello_blob(&mut self) {
        if !self.config.hello_enabled {
            return;
        }
        let Some(s) = self.session.as_ref() else { return };
        if let Ok(blob) = security::protect_bytes(s.key.as_ref()) {
            self.config.hello_blob = blob;
        }
    }

    fn pre_restore_snapshot(&self) -> Option<String> {
        if !self.vault_path.exists() {
            return None;
        }
        let bytes = fs::read(&self.vault_path).ok()?;
        let dir = backup_dir_for(&self.data_dir, &self.vault_id);
        let _ = fs::create_dir_all(&dir);
        let name = format!("pre-restore-{}.2fa", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let path = dir.join(name);
        if atomic_write(&path, &bytes).is_ok() {
            Some(path.display().to_string())
        } else {
            None
        }
    }

    /// 从备份文件恢复（覆盖当前保险库），返回恢复出的账户数量等信息。
    pub fn restore_from_backup(
        &mut self,
        path: &Path,
        password: &str,
        new_password: Option<&str>,
    ) -> Result<RestoreOutcome, String> {
        let data = fs::read(path).map_err(|e| format!("读取备份文件失败: {e}"))?;
        let (key, mut salt, mut kdf, plaintext) = crypto::open_with_password(password, &data)?;
        let mut vault: VaultData = serde_json::from_slice(&plaintext)
            .map_err(|_| "备份文件内容包括损坏，不是有效的保险库数据".to_string())?;
        let vault = migrate_vault(vault)?;
        let mut key = key;
        let mut new_password_applied = false;
        if let Some(np) = new_password {
            if !np.is_empty() {
                if np.chars().count() < 8 {
                    return Err("新密码至少需要 8 个字符".into());
                }
                salt = crypto::random_salt();
                kdf = KdfParams::default();
                key = crypto::derive_key(np, &salt, &kdf)?;
                new_password_applied = true;
            }
        }
        let pre = self.pre_restore_snapshot();
        let count = vault.accounts.len();
        if let Some(settings) = vault.settings.clone() {
            let keep_dirs = self.config.extra_backup_dirs.clone();
            self.config.apply_portable(&settings);
            self.config.extra_backup_dirs = keep_dirs;
        }
        let mut vault = vault;
        vault.updated_at = now_ts();
        self.session = Some(Session { key, salt, kdf, vault });
        self.last_activity = now_ts();
        let recovery_cleared = !self.config.recovery_blob.is_empty();
        self.config.recovery_blob.clear();
        self.refresh_hello_blob();
        self.persist(true)?;
        self.audit("restore", &format!("{count} accounts"));
        Ok(RestoreOutcome {
            restored: count,
            pre_restore_snapshot: pre,
            recovery_cleared,
            new_password_applied,
        })
    }

    pub fn restore_snapshot(&mut self, path: &Path, password: Option<&str>) -> Result<RestoreOutcome, String> {
        if let Some(pw) = password {
            if !pw.is_empty() {
                return self.restore_from_backup(path, pw, None);
            }
        }
        let data = fs::read(path).map_err(|e| format!("读取快照失败: {e}"))?;
        let key = {
            let s = self.session.as_ref().ok_or("保险库已锁定，请输入该快照的密码")?;
            *s.key
        };
        let (_, _, _, vault) = decrypt_vault_with_key(&key, &data)?;
        let pre = self.pre_restore_snapshot();
        let count = vault.accounts.len();
        let s = self.session.as_mut().ok_or("保险库已锁定")?;
        s.vault = vault;
        if let Some(settings) = s.vault.settings.clone() {
            let dirs = self.config.extra_backup_dirs.clone();
            self.config.apply_portable(&settings);
            self.config.extra_backup_dirs = dirs;
        }
        self.persist(true)?;
        self.audit("restore-snapshot", &format!("{count} accounts"));
        Ok(RestoreOutcome {
            restored: count,
            pre_restore_snapshot: pre,
            recovery_cleared: false,
            new_password_applied: false,
        })
    }

    pub fn change_password(&mut self, old: &str, new: &str) -> Result<usize, String> {
        if new.chars().count() < 8 {
            return Err("新密码至少需要 8 个字符".into());
        }
        let (old_key, old_salt, old_kdf) = {
            let s = self.session.as_ref().ok_or("保险库已锁定")?;
            let derived = crypto::derive_key(old, &s.salt, &s.kdf)?;
            if !crypto::ct_eq(&derived, &s.key) {
                return Err("旧密码不正确".into());
            }
            (*s.key, s.salt, s.kdf)
        };
        let new_salt = crypto::random_salt();
        let new_kdf = KdfParams::default();
        let new_key = crypto::derive_key(new, &new_salt, &new_kdf)?;

        // 改密码前先用旧密钥留一份安全快照（pre-change-password-*.2fa），同时写入事务标记
        if self.vault_path.exists() {
            if let Ok(bytes) = fs::read(&self.vault_path) {
                let dir = backup_dir_for(&self.data_dir, &self.vault_id);
                let _ = fs::create_dir_all(&dir);
                let path = dir.join(format!("pre-change-password-{}.2fa", chrono::Local::now().format("%Y%m%d-%H%M%S")));
                let _ = atomic_write(&path, &bytes);
            }
        }
        let marker = self.data_dir.join("change-password.pending");
        let _ = fs::write(&marker, format!("{}", now_ts()));
        // 把历史快照 / 额外目录里用旧密钥加密的备份全部重新加密
        let mut reencrypted = 0usize;
        let mut failed = Vec::new();
        let mut dirs = vec![backup_dir_for(&self.data_dir, &self.vault_id)];
        for d in &self.config.extra_backup_dirs {
            dirs.push(PathBuf::from(d));
        }
        for d in dirs {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("2fa") {
                    continue;
                }
                let Ok(data) = fs::read(&p) else { continue };
                let Ok(env) = crypto::parse_envelope(&data) else { continue };
                let Ok(pt) = crypto::decrypt(&old_key, &env) else { continue };
                match crypto::encrypt(&new_key, &new_salt, &new_kdf, &pt) {
                    Ok(enc) => {
                        if atomic_write(&p, &enc).is_ok() {
                            reencrypted += 1;
                        } else {
                            failed.push(p.display().to_string());
                        }
                    }
                    Err(_) => failed.push(p.display().to_string()),
                }
            }
        }
        let _ = (old_salt, old_kdf);

        if let Some(s) = self.session.as_mut() {
            s.salt = new_salt;
            s.kdf = new_kdf;
            s.key = new_key;
        }
        let recovery_cleared = !self.config.recovery_blob.is_empty();
        self.config.recovery_blob.clear();
        security::lock_memory(self.session.as_ref().unwrap().key.as_ref());
        self.refresh_hello_blob();
        self.persist(true)?;
        let _ = fs::remove_file(&marker);
        self.audit("change-password", &format!("{reencrypted} backups re-encrypted"));
        if !failed.is_empty() {
            self.audit("change-password-incomplete", &format!("{} files failed", failed.len()));
            return Err(format!("主密码已修改，但有 {} 个旧备份未能重新加密（仍为旧密码）：{}", failed.len(), failed[0]));
        }
        Ok(reencrypted)
    }

    pub fn set_password_after_restore(&mut self, new: &str) -> Result<(), String> {
        // 恢复后用户可选择立即换新主密码；无需旧密码（当前会话刚解锁）
        if new.chars().count() < 8 {
            return Err("新密码至少需要 8 个字符".into());
        }
        let salt = crypto::random_salt();
        let kdf = KdfParams::default();
        let key = crypto::derive_key(new, &salt, &kdf)?;
        if let Some(s) = self.session.as_mut() {
            s.salt = salt;
            s.kdf = kdf;
            s.key = key;
        }
        self.config.recovery_blob.clear();
        self.refresh_hello_blob();
        self.persist(true)?;
        self.audit("change-password", "after-restore");
        Ok(())
    }

    pub fn backup_now(&mut self) -> Result<BackupReport, String> {
        if self.session.is_none() {
            return Err("保险库已锁定".into());
        }
        self.persist(true)
    }

    pub fn retry_pending_backups(&mut self) -> Option<BackupReport> {
        if self.session.is_none() {
            return None;
        }
        if self.config.pending_backup_dirs.is_empty() {
            return None;
        }
        self.persist(false).ok()
    }

    // -----------------------------------------------------------------------
    // 多保险库
    // -----------------------------------------------------------------------

    pub fn list_vaults(&self) -> Vec<VaultInfo> {
        let decoy_active = self.is_decoy_active();
        self.config
            .vaults
            .iter()
            .filter(|v| !decoy_active || v.is_decoy)
            .map(|v| VaultInfo {
                id: v.id.clone(),
                name: v.name.clone(),
                exists: vault_path_for(&self.data_dir, &v.id).exists(),
                active: v.id == self.vault_id,
                is_decoy: v.is_decoy,
            })
            .collect()
    }

    pub fn create_decoy_vault(&mut self, name: &str, password: &str) -> Result<VaultInfo, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("请输入诱饵保险库名称".into());
        }
        if name.chars().count() > 40 {
            return Err("名称过长（最多 40 字）".into());
        }
        if password.chars().count() < 8 {
            return Err("诱饵保险库密码至少 8 位".into());
        }
        if self.config.vaults.iter().any(|v| v.is_decoy) {
            return Err("已存在诱饵保险库；请先解锁真实保险库，在安全页删除旧诱饵后再创建".into());
        }
        let id = format!("d{}", gen_token(8).to_lowercase());
        let salt = crypto::random_salt();
        let kdf = KdfParams::default();
        let key = crypto::derive_key(password, &salt, &kdf)?;
        let vault = VaultData::new();
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&vault).map_err(|e| format!("序列化失败: {e}"))?,
        );
        let bytes = crypto::encrypt(&key, &salt, &kdf, &plaintext)?;
        let path = vault_path_for(&self.data_dir, &id);
        atomic_write(&path, &bytes)?;
        {
            let mut cfg = self.config.clone();
            cfg.extra_backup_dirs.clear();
            let mut ignored = Vec::new();
            let _ = write_backups_at(&cfg, &self.data_dir, &id, &bytes, true, &mut ignored);
        }
        self.config.vaults.push(VaultMeta {
            id: id.clone(),
            name: name.to_string(),
            created_at: now_ts(),
            is_decoy: true,
        });
        self.save_config()?;
        self.audit("decoy-create", name);
        Ok(VaultInfo {
            id,
            name: name.to_string(),
            exists: true,
            active: false,
            is_decoy: true,
        })
    }

    pub fn create_vault(&mut self, name: &str) -> Result<VaultInfo, String> {
        if self.is_decoy_active() {
            return Err("诱饵保险库模式下不能创建保险库".into());
        }
        let name = name.trim();
        if name.is_empty() {
            return Err("请输入保险库名称".into());
        }
        if name.chars().count() > 40 {
            return Err("名称过长（最多 40 字）".into());
        }
        let id = format!("v{}", gen_token(8).to_lowercase());
        self.config.vaults.push(VaultMeta {
            id: id.clone(),
            name: name.to_string(),
            created_at: now_ts(),
            is_decoy: false,
        });
        self.lock();
        self.vault_id = id.clone();
        self.vault_path = vault_path_for(&self.data_dir, &id);
        self.config.active_vault = id.clone();
        self.save_config()?;
        self.audit("vault-create", name);
        Ok(VaultInfo { id, name: name.to_string(), exists: false, active: true, is_decoy: false })
    }

    pub fn switch_vault(&mut self, id: &str) -> Result<(), String> {
        if self.is_decoy_active() {
            return Err("诱饵保险库模式下请通过锁定后输入主密码切换".into());
        }
        if self.config.vaults.iter().any(|v| v.is_decoy && v.id == id) {
            return Err("请锁定后输入诱饵密码进入诱饵保险库".into());
        }
        if self.config.vaults.iter().all(|v| v.id != id) {
            return Err("保险库不存在".into());
        }
        self.lock();
        self.vault_id = id.to_string();
        self.vault_path = vault_path_for(&self.data_dir, id);
        self.config.active_vault = id.to_string();
        self.save_config()?;
        self.audit("vault-switch", id);
        Ok(())
    }

    pub fn rename_vault(&mut self, id: &str, name: &str) -> Result<(), String> {
        if self.is_decoy_active() {
            return Err("诱饵保险库模式下不能重命名保险库".into());
        }
        let name = name.trim();
        if name.is_empty() {
            return Err("名称不能为空".into());
        }
        let meta = self
            .config
            .vaults
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or("保险库不存在")?;
        meta.name = name.to_string();
        self.save_config()
    }

    /// 把当前保险库里的某个账户移动到另一个已存在的保险库（需要目标保险库主密码）。
    pub fn move_account_to_vault(
        &mut self,
        account_id: &str,
        target_id: &str,
        target_password: &str,
    ) -> Result<BackupReport, String> {
        if self.is_decoy_active() {
            return Err("诱饵保险库模式下不能移动账户".into());
        }
        if self.config.vaults.iter().any(|v| v.is_decoy && (v.id == target_id || v.id == self.vault_id)) {
            return Err("不能与诱饵保险库之间移动账户".into());
        }
        if target_id == self.vault_id {
            return Err("目标保险库就是当前保险库".into());
        }
        let meta = self
            .config
            .vaults
            .iter()
            .find(|v| v.id == target_id)
            .cloned()
            .ok_or("目标保险库不存在")?;
        let target_path = vault_path_for(&self.data_dir, target_id);
        if !target_path.exists() {
            return Err(format!(
                "目标保险库「{}」尚未创建，请先切换过去设置主密码并解锁一次",
                meta.name
            ));
        }
        if target_password.is_empty() {
            return Err("请输入目标保险库的主密码".into());
        }
        let account = {
            let session = self.session.as_ref().ok_or("保险库已锁定")?;
            session
                .vault
                .accounts
                .iter()
                .find(|a| a.id == account_id)
                .cloned()
                .ok_or("要移动的账户不存在")?
        };
        let data = fs::read(&target_path).map_err(|e| format!("读取目标保险库失败: {e}"))?;
        let (tkey, tsalt, tkdf, tpt) = crypto::open_with_password(target_password, &data)
            .map_err(|_| "目标保险库主密码不正确".to_string())?;
        let tv: VaultData = serde_json::from_slice(&tpt)
            .map_err(|_| "目标保险库数据格式无效，文件可能已损坏".to_string())?;
        let mut tvault = migrate_vault(tv)?;
        let title = account.title();
        let mut moved = account.clone();
        moved.updated_at = now_ts();
        if tvault.accounts.iter().any(|a| a.id == moved.id) {
            let mut idb = [0u8; 8];
            rand::thread_rng().fill_bytes(&mut idb);
            moved.id = idb.iter().map(|b| format!("{b:02x}")).collect();
        }
        moved.sort_order = tvault.accounts.len() as i64;
        tvault.accounts.push(moved);
        tvault.updated_at = now_ts();
        tvault.version = CURRENT_VERSION;
        tvault.seq = tvault.seq.saturating_add(1).max(1);
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&tvault).map_err(|e| format!("序列化失败: {e}"))?,
        );
        let bytes = crypto::encrypt(&tkey, &tsalt, &tkdf, &plaintext)?;
        atomic_write(&target_path, &bytes)?;
        {
            let session = self.session.as_mut().ok_or("保险库已锁定")?;
            session.vault.accounts.retain(|a| a.id != account_id);
        }
        self.audit(
            "move-vault",
            &format!("{title}#{account_id} -> {target_id}"),
        );
        self.persist(true)
    }

    pub fn delete_vault(&mut self, id: &str) -> Result<(), String> {
        if self.is_decoy_active() {
            return Err("诱饵保险库模式下不能删除保险库".into());
        }
        if id == self.vault_id {
            return Err("不能删除当前正在使用的保险库".into());
        }
        if id == "default" {
            return Err("默认保险库不能删除".into());
        }
        let path = vault_path_for(&self.data_dir, id);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("删除保险库失败: {e}"))?;
        }
        let _ = fs::remove_dir_all(backup_dir_for(&self.data_dir, id));
        self.config.vaults.retain(|v| v.id != id);
        self.save_config()?;
        self.audit("vault-delete", id);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // 备份巡检 / 快照
    // -----------------------------------------------------------------------

    pub fn backup_health(&self) -> Vec<BackupDirHealth> {
        let mut dirs: Vec<(String, bool)> = vec![(
            backup_dir_for(&self.data_dir, &self.vault_id).display().to_string(),
            true,
        )];
        for d in &self.config.extra_backup_dirs {
            dirs.push((d.clone(), false));
        }
        dirs.into_iter()
            .map(|(path, is_default)| {
                let p = Path::new(&path);
                let exists = p.is_dir();
                let mut writable = false;
                let mut error = String::new();
                if exists {
                    let probe = p.join(format!(".twofa-health-{}", std::process::id()));
                    match fs::write(&probe, b"ok") {
                        Ok(_) => {
                            writable = true;
                            let _ = fs::remove_file(&probe);
                        }
                        Err(e) => error = e.to_string(),
                    }
                } else {
                    error = "目录不存在".into();
                }
                let latest = p.join(LATEST_FILE);
                let latest_meta = fs::metadata(&latest).ok();
                BackupDirHealth {
                    path: path.clone(),
                    is_default,
                    exists,
                    writable,
                    latest_exists: latest_meta.is_some(),
                    latest_size: latest_meta.as_ref().map(|m| m.len()).unwrap_or(0),
                    latest_at: latest_meta
                        .as_ref()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0),
                    snapshot_count: if is_default { list_snapshots(p).len() } else { 0 },
                    pending: self.config.pending_backup_dirs.iter().any(|d| same_path_str(d, &path)),
                    error,
                }
            })
            .collect()
    }

    pub fn list_snapshot_infos(&self) -> Vec<SnapshotInfo> {
        let dir = backup_dir_for(&self.data_dir, &self.vault_id);
        let key = self.session.as_ref().map(|s| *s.key);
        let mut out: Vec<SnapshotInfo> = list_snapshots(&dir)
            .into_iter()
            .rev()
            .map(|(stamp, path)| {
                let data = fs::read(&path).unwrap_or_default();
                let format_ok = crypto::parse_envelope(&data).is_ok();
                let current_key_ok = match (&key, format_ok) {
                    (Some(k), true) => decrypt_vault_with_key(k, &data).is_ok(),
                    _ => false,
                };
                let meta = fs::metadata(&path).ok();
                let modified = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or_else(|| {
                        stamp_to_naive(&stamp)
                            .map(|t| t.and_utc().timestamp())
                            .unwrap_or(0)
                    });
                SnapshotInfo {
                    name: format!("twofa-{stamp}.2fa"),
                    path: path.display().to_string(),
                    size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                    modified,
                    format_ok,
                    current_key_ok,
                }
            })
            .collect();
        out.sort_by(|a, b| b.modified.cmp(&a.modified));
        out
    }

    pub fn verify_backups(&self) -> Vec<BackupCheck> {
        let key = self.session.as_ref().map(|s| *s.key);
        let mut dirs: Vec<PathBuf> = vec![backup_dir_for(&self.data_dir, &self.vault_id)];
        for d in &self.config.extra_backup_dirs {
            dirs.push(PathBuf::from(d));
        }
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for d in dirs {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("2fa") {
                    continue;
                }
                let ps = p.display().to_string();
                if !seen.insert(ps.clone()) {
                    continue;
                }
                let data = fs::read(&p).unwrap_or_default();
                let (format_ok, decrypt_ok, mut error) = match crypto::parse_envelope(&data) {
                    Ok(env) => {
                        if let Some(k) = &key {
                            match crypto::decrypt(k, &env) {
                                Ok(pt) => match serde_json::from_slice::<VaultData>(&pt) {
                                    Ok(v) if validate_vault(&v).is_ok() => (true, true, String::new()),
                                    Ok(v) => (true, false, validate_vault(&v).err().unwrap_or_default()),
                                    Err(_) => (true, false, "内容不是有效 JSON".into()),
                                },
                                Err(e) => (true, false, e),
                            }
                        } else {
                            (true, false, String::new())
                        }
                    }
                    Err(e) => (false, false, e),
                };
                if error.is_empty() && !format_ok {
                    error = "文件损坏或格式不正确".into();
                }
                out.push(BackupCheck {
                    path: ps,
                    size: data.len() as u64,
                    modified: file_mtime_ts(&p),
                    format_ok,
                    decrypt_ok,
                    error,
                });
            }
        }
        out.sort_by(|a, b| b.modified.cmp(&a.modified));
        out
    }

    pub fn diff_snapshot(&self, path: &Path) -> Result<SnapshotDiff, String> {
        let key = {
            let s = self.session.as_ref().ok_or("保险库已锁定")?;
            *s.key
        };
        let data = fs::read(path).map_err(|e| format!("读取快照失败: {e}"))?;
        let (_, _, _, snap) = decrypt_vault_with_key(&key, &data)
            .map_err(|_| "无法用当前主密码解密该快照（可能由旧密码加密）".to_string())?;
        let current = self.session.as_ref().ok_or("保险库已锁定")?;
        let cur_map: std::collections::HashMap<&str, &Account> =
            current.vault.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
        let snap_map: std::collections::HashMap<&str, &Account> =
            snap.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        let mut unchanged = 0usize;
        for a in &snap.accounts {
            match cur_map.get(a.id.as_str()) {
                None => added.push(a.title()),
                Some(c) => {
                    if c.secret != a.secret
                        || c.issuer != a.issuer
                        || c.name != a.name
                        || c.algorithm != a.algorithm
                        || c.digits != a.digits
                        || c.period != a.period
                        || c.counter != a.counter
                        || c.otp_type != a.otp_type
                        || c.note != a.note
                    {
                        changed.push(a.title());
                    } else {
                        unchanged += 1;
                    }
                }
            }
        }
        for a in &current.vault.accounts {
            if !snap_map.contains_key(a.id.as_str()) {
                removed.push(a.title());
            }
        }
        Ok(SnapshotDiff {
            added,
            removed,
            changed,
            unchanged,
            snapshot_accounts: snap.accounts.len(),
            current_accounts: current.vault.accounts.len(),
        })
    }

    pub fn scan_external_backups(&self) -> Result<Vec<ExternalBackup>, String> {
        let key = {
            let s = self.session.as_ref().ok_or("保险库已锁定")?;
            *s.key
        };
        let local_mtime = file_mtime_ts(&self.vault_path);
        let mut paths = Vec::new();
        let bdir = backup_dir_for(&self.data_dir, &self.vault_id);
        let latest = bdir.join(LATEST_FILE);
        if latest.exists() { paths.push(latest); }
        for d in &self.config.extra_backup_dirs {
            let p = Path::new(d).join(LATEST_FILE);
            if p.exists() { paths.push(p); }
            if let Ok(rd) = fs::read_dir(d) {
                let mut daily: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| {
                                n.starts_with("twofa-")
                                    && n.ends_with(".2fa")
                                    && !snapshot_stamp(n).is_some()
                            })
                            .unwrap_or(false)
                    })
                    .collect();
                daily.sort();
                if let Some(last) = daily.last() {
                    if !paths.contains(last) { paths.push(last.clone()); }
                }
            }
        }
        let mut out = Vec::new();
        for p in paths {
            let data = fs::read(&p).unwrap_or_default();
            let modified = file_mtime_ts(&p);
            match decrypt_vault_with_key(&key, &data) {
                Ok((_, _, _, v)) => out.push(ExternalBackup {
                    path: p.display().to_string(),
                    modified,
                    account_count: v.accounts.len(),
                    updated_at: v.updated_at,
                    newer: modified > local_mtime + 1 || v.updated_at > self.session.as_ref().map(|s| s.vault.updated_at).unwrap_or(i64::MAX),
                    readable: true,
                }),
                Err(_) => out.push(ExternalBackup {
                    path: p.display().to_string(),
                    modified,
                    account_count: 0,
                    updated_at: 0,
                    newer: modified > local_mtime + 1,
                    readable: false,
                }),
            }
        }
        Ok(out)
    }

    pub fn merge_external(&mut self, path: &Path, password: Option<&str>) -> Result<MergeOutcome, String> {
        let data = fs::read(path).map_err(|e| format!("读取备份失败: {e}"))?;
        let mut external: VaultData = match password {
            Some(pw) if !pw.is_empty() => {
                let (_, _, _, pt) = crypto::open_with_password(pw, &data)?;
                serde_json::from_slice(&pt).map_err(|_| "备份内容不是有效数据".to_string())?
            }
            _ => {
                let key = {
                    let s = self.session.as_ref().ok_or("保险库已锁定")?;
                    *s.key
                };
                decrypt_vault_with_key(&key, &data)
                    .map_err(|_| "无法解密该备份（可能是旧主密码加密，请输入备份密码）".to_string())?
                    .3
            }
        };
        external = migrate_vault(external)?;
        let session = self.session.as_mut().ok_or("保险库已锁定")?;
        let now = now_ts();
        let mut added = 0usize;
        let mut updated = 0usize;
        for ext in external.accounts {
            let idx_id = session.vault.accounts.iter().position(|a| a.id == ext.id);
            if let Some(i) = idx_id {
                if ext.updated_at > session.vault.accounts[i].updated_at {
                    session.vault.accounts[i] = ext;
                    updated += 1;
                }
                continue;
            }
            let idx_same = session.vault.accounts.iter().position(|a| {
                a.issuer.eq_ignore_ascii_case(&ext.issuer)
                    && a.name.eq_ignore_ascii_case(&ext.name)
            });
            if let Some(i) = idx_same {
                if ext.updated_at > session.vault.accounts[i].updated_at {
                    let keep_id = session.vault.accounts[i].id.clone();
                    let mut e = ext;
                    e.id = keep_id;
                    session.vault.accounts[i] = e;
                    updated += 1;
                }
                continue;
            }
            let mut e = ext;
            if e.id.is_empty() {
                e.id = format!("m{}{}", now, gen_token(4).to_lowercase());
            }
            session.vault.accounts.push(e);
            added += 1;
        }
        let total = session.vault.accounts.len();
        self.persist(true)?;
        self.audit("merge-external", &format!("+{added} ~{updated}"));
        Ok(MergeOutcome { added, updated, total })
    }

    pub fn save_account_meta(&self) {
        let _ = self.save_config();
    }

    /// 自动恢复演练：用当前密钥验证最新备份可解密、账户数量正常，并更新演练时间。
    pub fn restore_drill(&mut self) -> Result<serde_json::Value, String> {
        let key = {
            let s = self.session.as_ref().ok_or("保险库已锁定")?;
            *s.key
        };
        let dir = backup_dir_for(&self.data_dir, &self.vault_id);
        let candidates: Vec<PathBuf> = {
            let mut v = Vec::new();
            let latest = dir.join(LATEST_FILE);
            if latest.exists() { v.push(latest); }
            let mut snaps = list_snapshots(&dir);
            snaps.reverse();
            for (_, p) in snaps.into_iter().take(3) { v.push(p); }
            v
        };
        let mut last_err = String::from("没有可用的备份文件");
        for cand in candidates {
            let data = fs::read(&cand).map_err(|e| format!("读取备份失败: {e}"))?;
            match decrypt_vault_with_key(&key, &data) {
                Ok((_, _, _, vault)) => {
                    self.config.last_drill_at = now_ts();
                    self.config.last_backup_ok_at = self.config.last_backup_ok_at.max(now_ts());
                    let _ = self.save_config();
                    self.audit("restore-drill", &format!("ok {} accounts", vault.accounts.len()));
                    return Ok(serde_json::json!({
                        "ok": true,
                        "at": self.config.last_drill_at,
                        "file": cand.display().to_string(),
                        "accounts": vault.accounts.len(),
                        "message": "恢复演练通过：最新备份可用当前密钥完整解密",
                    }));
                }
                Err(e) => last_err = e,
            }
        }
        self.audit("restore-drill", "failed");
        Err(format!("恢复演练失败：{last_err}"))
    }

    /// 用给定密码或当前密钥解密一份备份并与当前保险库比较（预览恢复，不修改数据）。
    pub fn preview_backup_diff(&self, path: &Path, password: Option<&str>) -> Result<SnapshotDiff, String> {
        let data = fs::read(path).map_err(|e| format!("读取备份失败: {e}"))?;
        let other: VaultData = match password {
            Some(pw) if !pw.is_empty() => {
                let (_, _, _, pt) = crypto::open_with_password(pw, &data)?;
                let v: VaultData = serde_json::from_slice(&pt).map_err(|_| "备份内容不是有效数据".to_string())?;
                migrate_vault(v)?
            }
            _ => {
                let key = { let s = self.session.as_ref().ok_or("保险库已锁定，请输入备份密码")?; *s.key };
                decrypt_vault_with_key(&key, &data)
                    .map_err(|_| "无法用当前主密钥解密该备份，请输入备份原密码".to_string())?
                    .3
            }
        };
        let empty = VaultData::new();
        let current = self.session.as_ref().map(|s| &s.vault).unwrap_or(&empty);
        let cur_map: std::collections::HashMap<&str, &Account> =
            current.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
        let other_map: std::collections::HashMap<&str, &Account> =
            other.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        let mut unchanged = 0usize;
        for a in &other.accounts {
            match cur_map.get(a.id.as_str()) {
                None => added.push(a.title()),
                Some(c) => {
                    if c.secret != a.secret || c.issuer != a.issuer || c.name != a.name
                        || c.algorithm != a.algorithm || c.digits != a.digits || c.period != a.period
                        || c.counter != a.counter || c.otp_type != a.otp_type || c.note != a.note
                    {
                        changed.push(a.title());
                    } else {
                        unchanged += 1;
                    }
                }
            }
        }
        for a in &current.accounts {
            if !other_map.contains_key(a.id.as_str()) { removed.push(a.title()); }
        }
        Ok(SnapshotDiff {
            added, removed, changed, unchanged,
            snapshot_accounts: other.accounts.len(),
            current_accounts: current.accounts.len(),
        })
    }

    /// 从历史备份中只恢复单个账户（按 id），其余账户保持不变。
    pub fn list_backup_accounts(&self, path: &Path, password: Option<&str>) -> Result<Vec<serde_json::Value>, String> {
        let data = fs::read(path).map_err(|e| format!("读取备份失败: {e}"))?;
        let external: VaultData = match password {
            Some(pw) if !pw.is_empty() => {
                let (_, _, _, pt) = crypto::open_with_password(pw, &data)?;
                let v: VaultData = serde_json::from_slice(&pt).map_err(|_| "备份内容不是有效数据".to_string())?;
                migrate_vault(v)?
            }
            _ => {
                let key = { let s = self.session.as_ref().ok_or("保险库已锁定")?; *s.key };
                decrypt_vault_with_key(&key, &data)?.3
            }
        };
        let mut out = Vec::new();
        for acc in external.accounts.iter().chain(external.trash.iter().map(|t| &t.account)) {
            out.push(serde_json::json!({
                "id": acc.id,
                "title": acc.title(),
                "issuer": acc.issuer,
                "name": acc.name,
                "otpType": acc.otp_type,
                "group": acc.group,
            }));
        }
        Ok(out)
    }

    pub fn restore_account_from_backup(&mut self, path: &Path, password: Option<&str>, account_id: &str) -> Result<BackupReport, String> {
        let data = fs::read(path).map_err(|e| format!("读取备份失败: {e}"))?;
        let external: VaultData = match password {
            Some(pw) if !pw.is_empty() => {
                let (_, _, _, pt) = crypto::open_with_password(pw, &data)?;
                let v: VaultData = serde_json::from_slice(&pt).map_err(|_| "备份内容不是有效数据".to_string())?;
                migrate_vault(v)?
            }
            _ => {
                let key = { let s = self.session.as_ref().ok_or("保险库已锁定")?; *s.key };
                decrypt_vault_with_key(&key, &data)?.3
            }
        };
        let Some(mut acc) = external.accounts.iter().chain(external.trash.iter().map(|t| &t.account)).find(|a| a.id == account_id).cloned() else {
            return Err("该备份中找不到这个账户".into());
        };
        acc.updated_at = now_ts();
        let title = acc.title();
        {
            let session = self.session.as_mut().ok_or("保险库已锁定")?;
            if let Some(cur) = session.vault.accounts.iter_mut().find(|a| a.id == account_id) {
                *cur = acc;
            } else {
                let order = session.vault.accounts.len() as i64;
                acc.sort_order = order;
                session.vault.accounts.push(acc);
            }
        }
        self.audit("restore-account-from-backup", &format!("{title}#{account_id}"));
        self.persist(true)
    }

    /// 原地轮换账户密钥，保留名称、分组、标签、图标、备注等元数据。
    pub fn rotate_account_secret(&mut self, id: &str, new_secret: &str) -> Result<BackupReport, String> {
        let normalized = crate::totp::normalize_secret(new_secret)?;
        let title;
        {
            let session = self.session.as_mut().ok_or("保险库已锁定")?;
            let acc = session.vault.accounts.iter_mut().find(|a| a.id == id).ok_or("账户不存在")?;
            title = acc.title();
            if acc.secret == normalized {
                return Err("新密钥与当前密钥相同".into());
            }
            acc.secret = normalized;
            acc.secret_changed_at = now_ts();
            acc.updated_at = now_ts();
        }
        self.audit("rotate-secret", &format!("{title}#{id}"));
        self.persist(true)
    }

    pub fn account_timeline(&self, id: &str) -> Vec<serde_json::Value> {
        let needle = format!("#{id}");
        let path = self.data_dir.join("audit.log");
        let Ok(text) = fs::read_to_string(&path) else { return Vec::new() };
        text.lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|v| v.get("detail").and_then(|d| d.as_str()).map(|d| d.contains(&needle)).unwrap_or(false))
            .collect()
    }

    pub fn snapshot_cleanup_preview(&self) -> Vec<serde_json::Value> {
        let dir = backup_dir_for(&self.data_dir, &self.vault_id);
        snapshot_cleanup_preview(&self.config, &dir)
            .into_iter()
            .map(|(path, size)| serde_json::json!({"path": path, "size": size}))
            .collect()
    }

    pub fn cleanup_snapshots_now(&mut self) -> Result<serde_json::Value, String> {
        let dir = backup_dir_for(&self.data_dir, &self.vault_id);
        let targets = snapshot_cleanup_preview(&self.config, &dir);
        let mut removed = 0usize;
        let mut freed = 0u64;
        for (path, size) in &targets {
            if fs::remove_file(path).is_ok() {
                removed += 1;
                freed += *size;
            }
        }
        if removed > 0 {
            self.audit("snapshot-cleanup", &format!("removed {removed} snapshots"));
        }
        Ok(serde_json::json!({"removed": removed, "freed": freed, "total": targets.len()}))
    }
}

fn same_path_str(a: &str, b: &str) -> bool {
    let ca = fs::canonicalize(a).unwrap_or_else(|_| PathBuf::from(a));
    let cb = fs::canonicalize(b).unwrap_or_else(|_| PathBuf::from(b));
    if cfg!(windows) {
        ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
    } else {
        ca == cb
    }
}

pub fn same_dir(a: &str, b: &str) -> bool {
    same_path_str(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_snapshot_interval_due_logic() {
        assert!(!auto_snapshot_due(1000, 0, 0, 0));
        assert!(!auto_snapshot_due(1000, 0, 900, 1));
        assert!(auto_snapshot_due(4600, 0, 1000, 1));
        assert!(auto_snapshot_due(9000, 4600, 1000, 1));
        assert!(!auto_snapshot_due(9000, 4600, 8000, 1));
    }

    #[test]
    fn snapshot_name_parsing() {
        assert!(snapshot_stamp("twofa-20261214-153012.2fa").is_some());
        assert!(snapshot_stamp("twofa-latest.2fa").is_none());
        assert!(snapshot_stamp("twofa-20261214.2fa").is_none());
        assert!(snapshot_stamp("pre-restore-20261214-153012.2fa").is_none());
        assert!(snapshot_stamp("other.2fa").is_none());
    }

    #[test]
    fn move_account_between_vaults() {
        let dir = std::env::temp_dir().join(format!("twofa-move-vault-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut core = Core::new(dir.clone());
        core.setup("password-one-123").unwrap();
        {
            let s = core.session.as_mut().unwrap();
            s.vault.accounts.push(Account {
                id: "a-move".into(),
                issuer: "GitHub".into(),
                name: "me".into(),
                secret: "JBSWY3DPEHPK3PXP".into(),
                algorithm: "SHA1".into(),
                digits: 6,
                period: 30,
                note: String::new(),
                otp_type: "totp".into(),
                counter: 0,
                url: String::new(),
                group: String::new(),
                tags: vec![],
                pinned: false,
                sort_order: 0,
                last_used_at: 0,
                icon: String::new(),
                icon_color: String::new(),
                created_at: now_ts(),
                updated_at: now_ts(),
                steam_id: 0,
                steam_identity_secret: String::new(),
                steam_device_id: String::new(),
                offset_secs: 0,
                secure_note: String::new(),
                rotate_days: 0,
                secret_changed_at: 0,
            });
        }
        core.persist(true).unwrap();
        core.config.vaults.push(VaultMeta {
            id: "v2".into(),
            name: "目标保险库".into(),
            created_at: now_ts(),
            is_decoy: false,
        });
        core.save_config().unwrap();
        let kdf = crypto::KdfParams { m_cost_kib: 8 * 1024, t_cost: 1, p_cost: 1 };
        let salt = crypto::random_salt();
        let key = crypto::derive_key("password-two-456", &salt, &kdf).unwrap();
        let pt = Zeroizing::new(serde_json::to_vec(&VaultData::new()).unwrap());
        let bytes = crypto::encrypt(&key, &salt, &kdf, &pt).unwrap();
        let target_path = vault_path_for(&dir, "v2");
        if let Some(parent) = target_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        atomic_write(&target_path, &bytes).unwrap();

        // 错误密码必须失败且不能删除当前账户
        assert!(core.move_account_to_vault("a-move", "v2", "wrong-password").is_err());
        assert_eq!(core.session.as_ref().unwrap().vault.accounts.len(), 1);

        let report = core.move_account_to_vault("a-move", "v2", "password-two-456").unwrap();
        assert!(!report.files.is_empty());
        assert!(core.session.as_ref().unwrap().vault.accounts.is_empty());
        let data = fs::read(&target_path).unwrap();
        let (_, _, _, tpt) = crypto::open_with_password("password-two-456", &data).unwrap();
        let tv: VaultData = serde_json::from_slice(&tpt).unwrap();
        assert_eq!(tv.accounts.len(), 1);
        assert_eq!(tv.accounts[0].issuer, "GitHub");
        assert_eq!(tv.accounts[0].id, "a-move");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_writes_latest_snapshot_and_prunes() {
        let dir = std::env::temp_dir().join(format!("twofa-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = Config::default();
        cfg.keep_snapshots = 2;
        let bdir = default_backup_dir(&dir);
        fs::create_dir_all(&bdir).unwrap();
        for stamp in ["20260101-000000", "20260102-000000", "20260103-000000"] {
            fs::write(bdir.join(format!("twofa-{stamp}.2fa")), b"old").unwrap();
        }
        let report = write_backups(&cfg, &dir, b"payload", true);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert!(bdir.join(LATEST_FILE).exists());
        let snaps = list_snapshots(&bdir);
        assert_eq!(snaps.len(), 2);
        assert!(!bdir.join("twofa-20260101-000000.2fa").exists());
        assert!(!bdir.join("twofa-20260102-000000.2fa").exists());
        let extra = dir.join("extra");
        cfg.extra_backup_dirs.push(extra.display().to_string());
        let report = write_backups(&cfg, &dir, b"payload2", false);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert!(extra.join(LATEST_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vault_roundtrip_recovery_trash_and_fallback() {
        let dir = std::env::temp_dir().join(format!("twofa-vault-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut core = Core::new(dir.clone());
        core.setup("correct horse battery").unwrap();
        {
            let s = core.session.as_mut().unwrap();
            s.vault.accounts.push(Account {
                id: "a1".into(),
                issuer: "GitHub".into(),
                name: "me".into(),
                secret: "JBSWY3DPEHPK3PXP".into(),
                algorithm: "SHA1".into(),
                digits: 6,
                period: 30,
                note: String::new(),
                otp_type: "totp".into(),
                counter: 0,
                url: String::new(),
                group: String::new(),
                tags: vec![],
                pinned: false,
                sort_order: 0,
                last_used_at: 0,
                icon: String::new(),
                icon_color: String::new(),
                created_at: now_ts(),
                updated_at: now_ts(),
                steam_id: 0,
                steam_identity_secret: String::new(),
                steam_device_id: String::new(),
                offset_secs: 0,
                secure_note: String::new(),
                rotate_days: 0,
                secret_changed_at: 0,
            });
        }
        core.persist(true).unwrap();
        core.lock();
        let info = core.unlock("correct horse battery").unwrap();
        assert_eq!(info.account_count, 1);
        // 恢复密钥
        let code = core.enable_recovery().unwrap();
        assert_eq!(normalize_recovery_code(&code).len(), 24);
        // 错误密码累计锁定（把次数调小避免测试太慢）
        core.config.max_failed_attempts = 2;
        core.lock();
        assert!(core.unlock("wrong password").is_err());
        let err = core.unlock("wrong password").unwrap_err();
        assert!(err.contains("锁定"), "{err}");
        assert!(core.unlock("correct horse battery").is_err());
        core.failed_attempts = 0;
        core.locked_until = 0;
        // 损坏本地保险库后自动从备份回退
        fs::write(&core.vault_path, b"corrupted").unwrap();
        core.lock();
        let info = core.unlock_recovery(&code).unwrap();
        assert!(info.fallback_from.is_some(), "应从备份自动回退恢复");
        assert_eq!(info.account_count, 1);
        // 本地保险库应已被重建为有效文件
        core.lock();
        assert_eq!(core.unlock("correct horse battery").unwrap().account_count, 1);
        // 版本迁移
        let v = VaultData {
            version: 1,
            accounts: vec![],
            trash: vec![],
            settings: None,
            created_at: 0,
            updated_at: 0,
            seq: 0,
        };
        assert_eq!(migrate_vault(v).unwrap().version, CURRENT_VERSION);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migration_and_corrupt_inputs_do_not_panic() {
        assert!(migrate_vault(VaultData {
            version: 99,
            accounts: vec![],
            trash: vec![],
            settings: None,
            created_at: 0,
            updated_at: 0,
            seq: 0,
        })
        .is_err());
        for n in 0..64usize {
            let data: Vec<u8> = (0..n).map(|i| (i * 37 % 256) as u8).collect();
            assert!(crypto::parse_envelope(&data).is_err());
            let _ = serde_json::from_slice::<VaultData>(&data);
        }
    }

    #[test]
    fn decoy_vault_switch_isolation_and_return() {
        let dir = std::env::temp_dir().join(format!("twofa-decoy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let extra = dir.join("extra");
        fs::create_dir_all(&extra).unwrap();
        let mut core = Core::new(dir.clone());
        core.setup("real-password-123").unwrap();
        core.config.extra_backup_dirs.push(extra.display().to_string());
        core.persist(true).unwrap();
        let real_latest = extra.join(LATEST_FILE);
        let before = fs::read(&real_latest).unwrap();
        let info = core.create_decoy_vault("备用保险库", "decoy-pass-456").unwrap();
        assert!(info.is_decoy);
        assert!(core.create_decoy_vault("再来", "decoy-pass-789").is_err());
        assert_eq!(core.list_vaults().iter().filter(|v| v.is_decoy).count(), 1);
        let decoy_id = info.id.clone();

        // 输入诱饵密码进入诱饵保险库，列表隐藏真实保险库
        core.lock();
        core.unlock("decoy-pass-456").unwrap();
        assert!(core.is_decoy_active());
        assert_eq!(core.vault_id, decoy_id);
        let listed = core.list_vaults();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].is_decoy && listed[0].active);
        assert!(core.create_vault("x").is_err());
        // 诱饵保险库写入不会覆盖真实验证额外备份目录
        core.session.as_mut().unwrap().vault.accounts.clear();
        core.persist(true).unwrap();
        assert_eq!(fs::read(&real_latest).unwrap(), before);

        // 诱饵模式下输入真实密码返回真实保险库
        core.lock();
        core.unlock("real-password-123").unwrap();
        assert!(!core.is_decoy_active());
        let listed2 = core.list_vaults();
        assert_eq!(listed2.len(), 2);
        assert!(listed2.iter().any(|v| v.active && !v.is_decoy));

        // 真实保险库解锁状态下可以删除诱饵保险库
        core.delete_vault(&decoy_id).unwrap();
        assert!(!core.list_vaults().iter().any(|v| v.is_decoy));
        let _ = fs::remove_dir_all(&dir);
    }
}
