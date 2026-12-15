#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod batch;
mod crypto;
mod desktop;
mod diag;
mod extras;
mod net;
mod otpauth;
mod qr;
mod security;
mod steam;
mod totp;
mod vault;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use vault::{
    Account, BackupCheck, BackupDirHealth, BackupReport, Config, Core,
    ExternalBackup, MergeOutcome, RestoreOutcome, SnapshotDiff, SnapshotInfo, TrashEntry,
};
use zeroize::Zeroizing;

pub type Shared = Arc<Mutex<Core>>;

static COPY_SEQ: AtomicU64 = AtomicU64::new(0);
static LAST_WIN_SAVE: AtomicI64 = AtomicI64::new(0);
static PENDING_OPEN_FILE: Mutex<Option<String>> = Mutex::new(None);

/// 从命令行参数里找出第一个存在的 .2fa 文件（用于文件关联 / 拖到 exe 上打开）。
fn file_arg_from(args: &[String]) -> Option<String> {
    args.iter().skip(1).find_map(|a| {
        if a.starts_with('-') {
            return None;
        }
        let p = PathBuf::from(a);
        let is_2fa = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("2fa"))
            .unwrap_or(false);
        if is_2fa && p.is_file() {
            Some(p.display().to_string())
        } else {
            None
        }
    })
}

#[tauri::command]
fn move_account_to_vault(
    app: AppHandle,
    shared: State<'_, Shared>,
    id: String,
    target_vault_id: String,
    password: String,
) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    let report = c.move_account_to_vault(&id, &target_vault_id, &password)?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn take_pending_open_file() -> Option<String> {
    PENDING_OPEN_FILE.lock().ok().and_then(|mut g| g.take())
}

fn core(shared: &Shared) -> Result<std::sync::MutexGuard<'_, Core>, String> {
    shared
        .lock()
        .map_err(|_| "内部状态异常，请重启应用".to_string())
}

// ---------------------------------------------------------------------------
// 视图 / 输入结构
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusView {
    initialized: bool,
    locked: bool,
    data_dir: String,
    backup_dir: String,
    extra_backup_dirs: Vec<String>,
    last_backup_at: i64,
    auto_lock_secs: u32,
    keep_snapshots: u32,
    version: String,
    vault_id: String,
    vaults: Vec<vault::VaultInfo>,
    config: Config,
    last_unlock_note: String,
    crash_recovered: bool,
    hotkey_errors: Vec<String>,
    has_recovery: bool,
    password_hint: String,
    pending_backups: Vec<String>,
    backup_last_error: String,
    location_warnings: Vec<String>,
    last_crash: String,
}

impl StatusView {
    fn from_core(c: &Core) -> Self {
        let decoy = c.is_decoy_active();
        let mut cfg_view = c.config.clone();
        if decoy {
            cfg_view.vaults.retain(|v| v.is_decoy);
            cfg_view.decoy_prev_vault.clear();
            cfg_view.extra_backup_dirs.clear();
            cfg_view.pending_backup_dirs.clear();
            cfg_view.password_hint.clear();
        }
        Self {
            initialized: c.vault_path.exists(),
            locked: c.session.is_none(),
            data_dir: c.data_dir.display().to_string(),
            backup_dir: vault::backup_dir_for(&c.data_dir, &c.vault_id).display().to_string(),
            extra_backup_dirs: if decoy { Vec::new() } else { c.config.extra_backup_dirs.clone() },
            last_backup_at: c.config.last_backup_at,
            auto_lock_secs: c.config.auto_lock_secs,
            keep_snapshots: c.config.keep_snapshots,
            version: env!("CARGO_PKG_VERSION").to_string(),
            vault_id: c.vault_id.clone(),
            vaults: c.list_vaults(),
            config: cfg_view,
            last_unlock_note: c.last_unlock_note.clone(),
            crash_recovered: c.crash_recovered,
            hotkey_errors: c.hotkey_errors.clone(),
            has_recovery: !c.config.recovery_blob.is_empty(),
            password_hint: if decoy { String::new() } else { c.config.password_hint.clone() },
            pending_backups: if decoy { Vec::new() } else { c.config.pending_backup_dirs.clone() },
            backup_last_error: c.config.backup_last_error.clone(),
            location_warnings: location_warnings(&c.data_dir),
            last_crash: c.config.last_crash.clone(),
        }
    }
}

fn location_warnings(data_dir: &Path) -> Vec<String> {
    let lower = data_dir.display().to_string().to_lowercase();
    let synced = ["onedrive", "dropbox", "google drive", "googledrive", "icloud", "nutstore", "坚果云", "baidunetdisk", "百度网盘", "syncthing", "weiyun", "微云"];
    let mut out = Vec::new();
    for name in synced {
        if lower.contains(name) {
            out.push(format!("当前数据目录位于可能同步的目录（{name}）中；活动保险库不建议放在云同步盘，建议把云盘目录只用于额外备份目录，避免多设备同时写入造成冲突"));
            break;
        }
    }
    let s = data_dir.display().to_string();
    if s.len() >= 2 && &s[1..2] == ":" && !s.starts_with("\\") {
        // 可扩展检测网络映射盘；目前仅提示 UNC 路径
    }
    if s.starts_with("\\") {
        out.push("当前数据目录位于网络共享路径（UNC），网络中断或多人访问可能导致写入失败，建议使用本机目录".into());
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CodeView {
    pub id: String,
    pub issuer: String,
    pub name: String,
    pub note: String,
    pub code: String,
    pub remaining: u32,
    pub period: u32,
    pub digits: u32,
    pub algorithm: String,
    pub otp_type: String,
    pub counter: u64,
    pub url: String,
    pub group: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub sort_order: i64,
    pub last_used_at: i64,
    pub icon: String,
    pub icon_color: String,
    pub secure_note: String,
    pub offset_secs: i32,
    pub rotate_days: u32,
    pub secret_changed_at: i64,
}

pub(crate) fn codes_view(c: &Core) -> Result<Vec<CodeView>, String> {
    let session = c.session.as_ref().ok_or("LOCKED: 保险库已锁定")?;
    let base_now = vault::now_ts();
    let mut out = Vec::with_capacity(session.vault.accounts.len());
    for a in &session.vault.accounts {
        let now = (base_now + a.offset_secs as i64).max(0) as u64;
        let digits = if a.digits == 0 { 6 } else { a.digits };
        let period = if a.period == 0 { 30 } else { a.period };
        let otp_type = if a.otp_type.trim().is_empty() { "totp" } else { a.otp_type.as_str() };
        let (code, remaining, eff_period, eff_digits) = match otp_type {
            "steam" => {
                let (code, rem) = totp::generate_steam(&a.secret, period, now)
                    .map_err(|e| format!("计算「{}」的 Steam 令牌失败: {e}", a.name))?;
                (code, rem, period, 5u32)
            }
            "hotp" => {
                let code = totp::generate_hotp(&a.secret, &a.algorithm, digits, a.counter)
                    .map_err(|e| format!("计算「{}」的 HOTP 码失败: {e}", a.name))?;
                (code, period, period, digits)
            }
            _ => {
                let (code, remaining) =
                    totp::generate_now(&a.secret, &a.algorithm, digits, period, now)
                        .map_err(|e| format!("计算「{}」的动态码失败: {e}", a.name))?;
                (code, remaining, period, digits)
            }
        };
        out.push(CodeView {
            id: a.id.clone(),
            issuer: a.issuer.clone(),
            name: a.name.clone(),
            note: a.note.clone(),
            code,
            remaining,
            period: eff_period,
            digits: eff_digits,
            algorithm: a.algorithm.clone(),
            otp_type: otp_type.to_string(),
            counter: a.counter,
            url: a.url.clone(),
            group: a.group.clone(),
            tags: a.tags.clone(),
            pinned: a.pinned,
            sort_order: a.sort_order,
            last_used_at: a.last_used_at,
            icon: a.icon.clone(),
            icon_color: a.icon_color.clone(),
            secure_note: a.secure_note.clone(),
            offset_secs: a.offset_secs,
            rotate_days: a.rotate_days,
            secret_changed_at: a.secret_changed_at,
        });
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountInput {
    id: Option<String>,
    issuer: String,
    name: String,
    secret: String,
    algorithm: String,
    digits: u32,
    period: u32,
    note: String,
    otp_type: String,
    counter: u64,
    url: String,
    group: String,
    tags: Vec<String>,
    pinned: bool,
    icon: String,
    icon_color: String,
    secure_note: String,
    offset_secs: i32,
    rotate_days: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoreResult {
    restored: usize,
    status: StatusView,
    pre_restore_snapshot: Option<String>,
    recovery_cleared: bool,
    new_password_applied: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ParseImports {
    drafts: Vec<AccountInput>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResult {
    imported: usize,
    updated: usize,
    skipped: usize,
    report: BackupReport,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryResult {
    code: String,
    status: StatusView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimeCheck {
    local_ts: i64,
    offset_secs: Option<f64>,
    source: String,
    note: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    configured: bool,
    current: String,
    latest: Option<String>,
    url: Option<String>,
    api_url: Option<String>,
    file_name: Option<String>,
    sha256: Option<String>,
    notes: String,
    has_update: bool,
    error: String,
    page_url: Option<String>,
}

/// 内置更新源：GitHub Release 的 latest.json（随每次发版上传）。
/// 用户也可以在「关于 → 检查更新」里填自定义更新源覆盖它。
const BUILTIN_UPDATE_URL: &str =
    "https://github.com/kaynai1/twofa/releases/latest/download/latest.json";
/// GitHub Release API：latest.json 不可达时的兜底（api.github.com 在国内通常可直连）。
const BUILTIN_RELEASE_API: &str = "https://api.github.com/repos/kaynai1/twofa/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/kaynai1/twofa/releases/latest";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DuplicateGroup {
    ids: Vec<String>,
    labels: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportUri {
    id: String,
    label: String,
    uri: String,
}

fn draft_from_parsed(p: otpauth::ParsedOtp) -> AccountInput {
    AccountInput {
        id: None,
        issuer: p.issuer,
        name: p.name,
        secret: p.secret,
        algorithm: p.algorithm,
        digits: p.digits,
        period: p.period,
        note: p.note,
        otp_type: p.otp_type,
        counter: p.counter,
        url: p.url,
        group: p.group,
        tags: Vec::new(),
        pinned: false,
        icon: String::new(),
        icon_color: String::new(),
        secure_note: String::new(),
        offset_secs: 0,
        rotate_days: 0,
    }
}

fn draft_from_uri(text: &str) -> Result<AccountInput, String> {
    Ok(draft_from_parsed(otpauth::parse(text)?))
}

fn build_imports(content: &str) -> Result<ParseImports, String> {
    let (items, warnings) = batch::parse_text(content);
    if items.is_empty() {
        return Err(warnings
            .into_iter()
            .next()
            .unwrap_or_else(|| "没有找到可导入的账户".into()));
    }
    Ok(ParseImports {
        drafts: items.into_iter().map(draft_from_parsed).collect(),
        warnings,
    })
}

fn new_account_id() -> String {
    use rand::RngCore;
    let mut idb = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut idb);
    idb.iter().map(|b| format!("{b:02x}")).collect()
}

fn normalize_input(input: AccountInput) -> Result<AccountInput, String> {
    let issuer = input.issuer.trim().to_string();
    let name = input.name.trim().to_string();
    if issuer.is_empty() && name.is_empty() {
        return Err("请至少填写发行方或账户名".into());
    }
    if issuer.chars().count() > 100 {
        return Err("发行方名称过长（最多 100 字）".into());
    }
    if name.chars().count() > 150 {
        return Err("账户名过长（最多 150 字）".into());
    }
    let secret_raw = input.secret.trim();
    if secret_raw.is_empty() {
        return Err("请填写密钥（Base32），或先通过二维码 / 链接导入".into());
    }
    let secret = totp::normalize_secret(secret_raw)?;
    if secret.len() > 256 {
        return Err("密钥过长".into());
    }
    let kind_raw = input.otp_type.trim().to_ascii_lowercase();
    let otp_type = match kind_raw.as_str() {
        "" | "totp" => "totp",
        "hotp" => "hotp",
        "steam" => "steam",
        other => return Err(format!("不支持的验证类型: {other}")),
    }
    .to_string();
    let mut algorithm = totp::normalize_algorithm(if input.algorithm.trim().is_empty() { "SHA1" } else { &input.algorithm })?;
    let mut digits = if input.digits == 0 { 6 } else { input.digits };
    let mut period = if input.period == 0 { 30 } else { input.period };
    if otp_type == "steam" {
        algorithm = "SHA1".into();
        digits = 5;
        period = 30;
    } else {
        if !(4..=10).contains(&digits) {
            return Err("位数需在 4–10 之间".into());
        }
        if !(1..=300).contains(&period) {
            return Err("周期需在 1–300 秒之间".into());
        }
    }
    let note = input.note.trim().to_string();
    if note.chars().count() > 500 {
        return Err("备注过长（最多 500 字）".into());
    }
    let secure_note = input.secure_note.trim().to_string();
    if secure_note.chars().count() > 2000 {
        return Err("安全备忘过长（最多 2000 字）".into());
    }
    let offset_secs = input.offset_secs.clamp(-30, 30);
    let rotation_days = input.rotate_days;
    if rotation_days > 3650 {
        return Err("轮换周期过长（最多 3650 天）".into());
    }
    let url = input.url.trim().to_string();
    if !url.is_empty() {
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Err("网址需以 http:// 或 https:// 开头".into());
        }
        if url.chars().count() > 500 {
            return Err("网址过长".into());
        }
    }
    let group = input.group.trim().to_string();
    if group.chars().count() > 40 {
        return Err("分组名称过长（最多 40 字）".into());
    }
    let mut tags: Vec<String> = Vec::new();
    for t in input.tags.iter().take(20) {
        let t = t.trim().trim_start_matches('#').to_string();
        if t.is_empty() { continue; }
        if t.chars().count() > 24 { return Err("单个标签最多 24 字".into()); }
        if !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            tags.push(t);
        }
    }
    let icon = input.icon.trim().to_string();
    let icon_color = input.icon_color.trim().to_string();
    if !icon.is_empty() && !icon.starts_with("data:image/") && icon.chars().count() > 40 {
        return Err("图标标识过长".into());
    }
    if icon.starts_with("data:image/") && icon.len() > 80 * 1024 {
        return Err("自定义图标过大（最多约 60 KB）".into());
    }
    if !icon_color.is_empty()
        && !(icon_color.len() == 4 || icon_color.len() == 7)
    {
        return Err("图标颜色格式无效（例如 #ff3b5c）".into());
    }
    // 试算一次，确认密钥/算法/位数组合真的能出码
    match otp_type.as_str() {
        "steam" => {
            totp::generate_steam(&secret, 30, vault::now_ts() as u64)?;
        }
        "hotp" => {
            totp::generate_hotp(&secret, &algorithm, digits, input.counter)?;
        }
        _ => {
            totp::generate_now(&secret, &algorithm, digits, period, vault::now_ts() as u64)?;
        }
    }
    Ok(AccountInput {
        id: input.id,
        issuer,
        name,
        secret,
        algorithm,
        digits,
        period,
        note,
        otp_type,
        counter: input.counter,
        url,
        group,
        tags,
        pinned: input.pinned,
        icon,
        icon_color,
        secure_note,
        offset_secs,
        rotate_days: rotation_days,
    })
}

fn account_from_input(input: &AccountInput, id: String, now: i64, sort_order: i64) -> Account {
    Account {
        id,
        issuer: input.issuer.clone(),
        name: input.name.clone(),
        secret: input.secret.clone(),
        algorithm: input.algorithm.clone(),
        digits: input.digits,
        period: input.period,
        note: input.note.clone(),
        otp_type: input.otp_type.clone(),
        counter: input.counter,
        url: input.url.clone(),
        group: input.group.clone(),
        tags: input.tags.clone(),
        pinned: input.pinned,
        sort_order,
        last_used_at: 0,
        icon: input.icon.clone(),
        icon_color: input.icon_color.clone(),
        created_at: now,
        updated_at: now,
        steam_id: 0,
        steam_identity_secret: String::new(),
        steam_device_id: String::new(),
        offset_secs: input.offset_secs,
        secure_note: input.secure_note.clone(),
        rotate_days: input.rotate_days,
        secret_changed_at: now,
    }
}

fn to_pathbuf(fp: tauri_plugin_dialog::FilePath) -> Result<PathBuf, String> {
    fp.into_path().map_err(|e| format!("无效的文件路径: {e}"))
}

fn same_dir(a: &str, b: &str) -> bool {
    vault::same_dir(a, b)
}

fn notify_report(app: &AppHandle, report: &BackupReport) {
    if !report.warnings.is_empty() {
        let _ = app.emit("backup-warning", &report.warnings);
    }
}

// ---------------------------------------------------------------------------
// 基础状态 / 解锁
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_status(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let c = core(shared.inner())?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
async fn setup_vault(app: AppHandle, shared: State<'_, Shared>, password: String) -> Result<StatusView, String> {
    let shared = shared.inner().clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let password = Zeroizing::new(password);
        let mut c = core(&shared)?;
        c.setup(&password)?;
        Ok::<StatusView, String>(StatusView::from_core(&c))
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))??;
    desktop::update_tray_state(&app, false);
    Ok(st)
}

#[tauri::command]
async fn create_decoy_vault(
    shared: State<'_, Shared>,
    name: String,
    password: String,
) -> Result<vault::VaultInfo, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let password = Zeroizing::new(password);
        let mut c = core(&shared)?;
        c.create_decoy_vault(&name, &password)
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
async fn unlock_vault(app: AppHandle, shared: State<'_, Shared>, password: String) -> Result<StatusView, String> {
    let shared = shared.inner().clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let password = Zeroizing::new(password);
        let mut c = core(&shared)?;
        c.unlock(&password)?;
        Ok::<StatusView, String>(StatusView::from_core(&c))
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))??;
    desktop::update_tray_state(&app, false);
    Ok(st)
}

#[tauri::command]
async fn unlock_recovery(app: AppHandle, shared: State<'_, Shared>, code: String) -> Result<StatusView, String> {
    let shared = shared.inner().clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        c.unlock_recovery(&code)?;
        Ok::<StatusView, String>(StatusView::from_core(&c))
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))??;
    desktop::update_tray_state(&app, false);
    Ok(st)
}

#[tauri::command]
async fn unlock_hello(app: AppHandle, shared: State<'_, Shared>) -> Result<StatusView, String> {
    let shared = shared.inner().clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        c.unlock_hello()?;
        Ok::<StatusView, String>(StatusView::from_core(&c))
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))??;
    desktop::update_tray_state(&app, false);
    Ok(st)
}

#[tauri::command]
fn lock_vault(app: AppHandle, shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    let clear = c.config.clear_clipboard_on_lock;
    c.lock();
    let st = StatusView::from_core(&c);
    drop(c);
    if clear {
        desktop::clear_system_clipboard_if_ours();
    }
    desktop::update_tray_state(&app, true);
    Ok(st)
}

#[tauri::command]
fn touch(shared: State<'_, Shared>) {
    if let Ok(mut c) = shared.lock() {
        if c.session.is_some() {
            c.last_activity = vault::now_ts();
        }
    }
}

#[tauri::command]
fn get_password_hint(shared: State<'_, Shared>) -> Result<String, String> {
    let c = core(shared.inner())?;
    Ok(c.config.password_hint.clone())
}

#[tauri::command]
fn set_password_hint(shared: State<'_, Shared>, hint: String) -> Result<StatusView, String> {
    let hint = hint.trim().to_string();
    if hint.chars().count() > 100 {
        return Err("提示语过长（最多 100 字）".into());
    }
    let mut c = core(shared.inner())?;
    c.config.password_hint = hint;
    c.save_config()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn hello_available() -> Result<bool, String> {
    security::hello_available()
}

#[tauri::command]
fn enable_hello(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.enable_hello()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn disable_hello(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.disable_hello()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
async fn enable_recovery(shared: State<'_, Shared>) -> Result<RecoveryResult, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        let code = c.enable_recovery()?;
        Ok(RecoveryResult {
            code,
            status: StatusView::from_core(&c),
        })
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
fn disable_recovery(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.disable_recovery()?;
    Ok(StatusView::from_core(&c))
}

// ---------------------------------------------------------------------------
// 账户与动态码
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_codes(shared: State<'_, Shared>) -> Result<Vec<CodeView>, String> {
    let c = core(shared.inner())?;
    codes_view(&c)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewCodeView {
    code: String,
    remaining: u32,
    period: u32,
    digits: u32,
}

#[tauri::command]
fn preview_code(
    secret: String,
    algorithm: String,
    digits: Option<u32>,
    period: Option<u32>,
    otp_type: Option<String>,
    counter: Option<u64>,
    offset_secs: Option<i32>,
) -> Result<PreviewCodeView, String> {
    let now = (vault::now_ts() + offset_secs.unwrap_or(0).clamp(-30, 30) as i64).max(0) as u64;
    let (code, remaining, period, digits) = totp::preview(
        &secret,
        &algorithm,
        digits.unwrap_or(6),
        period.unwrap_or(30),
        otp_type.as_deref().unwrap_or("totp"),
        counter.unwrap_or(0),
        now,
    )?;
    Ok(PreviewCodeView { code, remaining, period, digits })
}

#[tauri::command]
fn get_account(shared: State<'_, Shared>, id: String) -> Result<Account, String> {
    let c = core(shared.inner())?;
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    session
        .vault
        .accounts
        .iter()
        .find(|a| a.id == id)
        .cloned()
        .ok_or_else(|| "账户不存在".to_string())
}

#[tauri::command]
fn save_account(app: AppHandle, shared: State<'_, Shared>, input: AccountInput) -> Result<BackupReport, String> {
    let input = normalize_input(input)?;
    let mut c = core(shared.inner())?;
    let now = vault::now_ts();
    c.save_undo();
    let editing = matches!(&input.id, Some(id) if !id.is_empty());
    let saved_id;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        match input.id.clone() {
            Some(id) if !id.is_empty() => {
                let acc = session
                    .vault
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == id)
                    .ok_or("要编辑的账户不存在")?;
                if acc.secret != input.secret {
                    acc.secret_changed_at = now;
                }
                acc.issuer = input.issuer.clone();
                acc.name = input.name.clone();
                acc.secret = input.secret.clone();
                acc.algorithm = input.algorithm.clone();
                acc.digits = input.digits;
                acc.period = input.period;
                acc.note = input.note.clone();
                acc.otp_type = input.otp_type.clone();
                acc.counter = input.counter;
                acc.url = input.url.clone();
                acc.group = input.group.clone();
                acc.tags = input.tags.clone();
                acc.pinned = input.pinned;
                acc.icon = input.icon.clone();
                acc.icon_color = input.icon_color.clone();
                acc.secure_note = input.secure_note.clone();
                acc.offset_secs = input.offset_secs;
                acc.rotate_days = input.rotate_days;
                acc.updated_at = now;
                saved_id = id;
            }
            _ => {
                let id = new_account_id();
                let sort_order = session.vault.accounts.len() as i64;
                saved_id = id.clone();
                session.vault.accounts.push(account_from_input(&input, id, now, sort_order));
            }
        }
    }
    c.audit(if editing { "edit-account" } else { "add-account" }, &format!("{}#{}", input.issuer, saved_id));
    let report = c.persist(false)?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn delete_account(app: AppHandle, shared: State<'_, Shared>, id: String) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    c.save_undo();
    let now = vault::now_ts();
    let issuer;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        let Some(pos) = session.vault.accounts.iter().position(|a| a.id == id) else {
            return Err("账户不存在".into());
        };
        let acc = session.vault.accounts.remove(pos);
        issuer = acc.issuer.clone();
        session.vault.trash.push(TrashEntry { account: acc, deleted_at: now });
    }
    c.audit("trash", &format!("{issuer}#{id}"));
    let report = c.persist(false)?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn restore_trash(app: AppHandle, shared: State<'_, Shared>, id: String) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        let pos = session
            .vault
            .trash
            .iter()
            .position(|t| t.account.id == id)
            .ok_or("回收站中没有该账户")?;
        let mut entry = session.vault.trash.remove(pos);
        entry.account.updated_at = vault::now_ts();
        entry.account.pinned = false;
        let order = session.vault.accounts.len() as i64;
        entry.account.sort_order = order;
        session.vault.accounts.push(entry.account);
    }
    c.audit("restore-trash", &format!("#{id}"));
    let report = c.persist(false)?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn purge_trash(app: AppHandle, shared: State<'_, Shared>, id: Option<String>) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        if let Some(id) = id {
            session.vault.trash.retain(|t| t.account.id != id);
        } else {
            session.vault.trash.clear();
        }
    }
    let report = c.persist(false)?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn list_trash(shared: State<'_, Shared>) -> Result<Vec<TrashEntry>, String> {
    let c = core(shared.inner())?;
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    Ok(session.vault.trash.clone())
}

#[tauri::command]
fn mark_used(app: AppHandle, shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let mut c = core(shared.inner())?;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        if let Some(a) = session.vault.accounts.iter_mut().find(|a| a.id == id) {
            a.last_used_at = vault::now_ts();
        } else {
            return Err("账户不存在".into());
        }
    }
    let report = c.persist(false)?;
    drop(c);
    notify_report(&app, &report);
    Ok(())
}

#[tauri::command]
fn increment_hotp(shared: State<'_, Shared>, id: String) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        let acc = session
            .vault
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("账户不存在")?;
        if acc.otp_type != "hotp" {
            return Err("只有 HOTP 账户可以推进计数器".into());
        }
        acc.counter = acc.counter.saturating_add(1);
        acc.updated_at = vault::now_ts();
    }
    c.persist(false)
}

#[tauri::command]
fn increment_hotp_steps(shared: State<'_, Shared>, id: String, steps: u32) -> Result<BackupReport, String> {
    if steps == 0 || steps > 1000 {
        return Err("推进步数需在 1–1000 之间".into());
    }
    let mut c = core(shared.inner())?;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        let acc = session
            .vault
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("账户不存在")?;
        if acc.otp_type != "hotp" {
            return Err("只有 HOTP 账户可以推进计数器".into());
        }
        acc.counter = acc.counter.saturating_add(steps as u64);
        acc.updated_at = vault::now_ts();
    }
    c.audit("hotp-advance", &format!("#{id} +{steps}"));
    c.persist(false)
}

#[tauri::command]
fn reorder_accounts(shared: State<'_, Shared>, ids: Vec<String>) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        for (i, id) in ids.iter().enumerate() {
            if let Some(a) = session.vault.accounts.iter_mut().find(|a| &a.id == id) {
                a.sort_order = i as i64;
            }
        }
    }
    c.persist(false)
}

#[tauri::command]
fn bulk_accounts(
    app: AppHandle,
    shared: State<'_, Shared>,
    ids: Vec<String>,
    action: String,
    value: String,
) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    c.save_undo();
    let now = vault::now_ts();
    {
        let session = c.session.as_mut().ok_or("保险库已锁定")?;
        match action.as_str() {
            "delete" => {
                let mut moved = Vec::new();
                session.vault.accounts.retain(|a| {
                    if ids.contains(&a.id) {
                        moved.push(a.clone());
                        false
                    } else {
                        true
                    }
                });
                for acc in moved {
                    session.vault.trash.push(TrashEntry { account: acc, deleted_at: now });
                }
            }
            "pin" | "unpin" => {
                for a in session.vault.accounts.iter_mut() {
                    if ids.contains(&a.id) {
                        a.pinned = action == "pin";
                        a.updated_at = now;
                    }
                }
            }
            "group" => {
                for a in session.vault.accounts.iter_mut() {
                    if ids.contains(&a.id) {
                        a.group = value.trim().to_string();
                        a.updated_at = now;
                    }
                }
            }
            "add_tag" => {
                let tag = value.trim().trim_start_matches('#').to_string();
                if tag.is_empty() {
                    return Err("标签不能为空".into());
                }
                for a in session.vault.accounts.iter_mut() {
                    if ids.contains(&a.id) && !a.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                        a.tags.push(tag.clone());
                        a.updated_at = now;
                    }
                }
            }
            "remove_tag" => {
                let tag = value.trim().trim_start_matches('#').to_lowercase();
                for a in session.vault.accounts.iter_mut() {
                    if ids.contains(&a.id) {
                        a.tags.retain(|t| t.to_lowercase() != tag);
                        a.updated_at = now;
                    }
                }
            }
            _ => return Err(format!("未知批量操作: {action}")),
        }
    }
    let report = c.persist(false)?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn undo_last_change(app: AppHandle, shared: State<'_, Shared>) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    let report = c.undo_last()?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn duplicate_secrets(shared: State<'_, Shared>) -> Result<Vec<DuplicateGroup>, String> {
    let c = core(shared.inner())?;
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let mut map: HashMap<&str, Vec<&Account>> = HashMap::new();
    for a in &session.vault.accounts {
        map.entry(a.secret.as_str()).or_default().push(a);
    }
    let mut out = Vec::new();
    let mut keys: Vec<&&str> = map.keys().collect();
    keys.sort();
    for k in keys {
        let list = &map[*k];
        if list.len() > 1 {
            out.push(DuplicateGroup {
                ids: list.iter().map(|a| a.id.clone()).collect(),
                labels: list
                    .iter()
                    .map(|a| {
                        let n = [a.issuer.as_str(), a.name.as_str()]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        if n.is_empty() { "未命名".into() } else { n }
                    })
                    .collect(),
            });
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 导入（剪贴板 / 图片二维码 / 拖拽 / 摄像头）
// ---------------------------------------------------------------------------

#[tauri::command]
async fn import_from_clipboard() -> Result<AccountInput, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cb = arboard::Clipboard::new().map_err(|e| format!("无法访问剪贴板: {e}"))?;
        if let Ok(text) = cb.get_text() {
            if text.to_ascii_lowercase().contains("otpauth://") {
                return draft_from_uri(text.trim());
            }
        }
        match cb.get_image() {
            Ok(img) => {
                let content = qr::decode_rgba(img.width, img.height, img.bytes.into_owned())?;
                draft_from_uri(&content)
            }
            Err(_) => Err(
                "剪贴板里既没有 otpauth:// 链接，也没有图片。请先把二维码截图（Win+Shift+S）再点「读取剪贴板」"
                    .into(),
            ),
        }
    })
    .await
    .map_err(|e| format!("识别失败: {e}"))?
}

#[tauri::command]
async fn import_from_image_dialog(app: AppHandle) -> Result<Option<AccountInput>, String> {
    let content = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let picked = app
            .dialog()
            .file()
            .add_filter("图片", &["png", "jpg", "jpeg", "bmp", "gif", "webp"])
            .blocking_pick_file();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = to_pathbuf(fp)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("读取图片失败: {e}"))?;
        Ok(Some(qr::decode_bytes(&bytes)?))
    })
    .await
    .map_err(|e| format!("识别失败: {e}"))??;
    match content {
        Some(c) => Ok(Some(draft_from_uri(&c)?)),
        None => Ok(None),
    }
}

#[tauri::command]
fn parse_imports_from_text(text: String) -> Result<ParseImports, String> {
    build_imports(&text)
}

#[tauri::command]
async fn parse_imports_from_clipboard() -> Result<ParseImports, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cb = arboard::Clipboard::new().map_err(|e| format!("无法访问剪贴板: {e}"))?;
        let mut content = String::new();
        if let Ok(text) = cb.get_text() {
            if text.to_ascii_lowercase().contains("otpauth") || text.contains("twofa-enc:") {
                content = text;
            }
        }
        if content.is_empty() {
            match cb.get_image() {
                Ok(img) => {
                    content = qr::decode_rgba(img.width, img.height, img.bytes.into_owned())?;
                }
                Err(_) => {
                    return Err(
                        "剪贴板里既没有 otpauth:// 链接或迁移链接，也没有二维码图片。请先复制链接，或截图（Win+Shift+S）后再试"
                            .into(),
                    )
                }
            }
        }
        build_imports(&content)
    })
    .await
    .map_err(|e| format!("识别失败: {e}"))?
}

#[derive(serde::Serialize)]
struct ClipboardHint {
    kind: String,
    digest: String,
}

/// 静默检查剪贴板里是否有可导入的 2FA 文本链接；只返回类型与不可逆指纹，不返回内容。
#[tauri::command]
async fn clipboard_import_hint() -> Option<ClipboardHint> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cb = arboard::Clipboard::new().ok()?;
        let text = cb.get_text().ok()?;
        if text.len() > 64 * 1024 {
            return None;
        }
        let t = text.trim();
        let kind = if t.starts_with("otpauth-migration://") {
            "migration"
        } else if t.starts_with("otpauth://") {
            "otpauth"
        } else if t.starts_with("twofa-enc:") {
            "twofa-enc"
        } else {
            return None;
        };
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        t.hash(&mut h);
        Some(ClipboardHint {
            kind: kind.to_string(),
            digest: format!("{:016x}", h.finish()),
        })
    })
    .await
    .ok()
    .flatten()
}

/// 用户点击「导入」后才读取剪贴板中的 TwoFA 加密分享密文（本身仍是加密内容）。
#[tauri::command]
async fn clipboard_share_text() -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cb = arboard::Clipboard::new().ok()?;
        let text = cb.get_text().ok()?;
        if text.len() > 64 * 1024 {
            return None;
        }
        let t = text.trim();
        if t.starts_with("twofa-enc:v1:") {
            Some(t.to_string())
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten()
}

/// 仅在剪贴板内容是 Steam 官方 s.team 链接时返回，供「批准登录」一键粘贴。
#[tauri::command]
async fn clipboard_steam_challenge() -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cb = arboard::Clipboard::new().ok()?;
        let text = cb.get_text().ok()?;
        if text.len() > 4096 {
            return None;
        }
        crate::steam::extract_challenge_link(&text)
    })
    .await
    .ok()
    .flatten()
}

/// 从剪贴板文本（或截图二维码）识别 Steam 登录批准链接。
#[tauri::command]
async fn steam_challenge_from_clipboard() -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cb = arboard::Clipboard::new().ok()?;
        if let Ok(text) = cb.get_text() {
            if text.len() <= 8192 {
                if let Some(link) = crate::steam::extract_challenge_link(&text) {
                    return Some(link);
                }
            }
        }
        let img = cb.get_image().ok()?;
        let decoded = qr::decode_rgba(img.width, img.height, img.bytes.into_owned()).ok()?;
        crate::steam::extract_challenge_link(&decoded)
    })
    .await
    .ok()
    .flatten()
}

/// 选择一张截图 / 图片，识别其中的 Steam 登录二维码并返回 s.team 链接。
#[tauri::command]
async fn steam_challenge_from_image_dialog(app: AppHandle) -> Result<Option<String>, String> {
    let content = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let picked = app
            .dialog()
            .file()
            .add_filter("图片", &["png", "jpg", "jpeg", "bmp", "gif", "webp"])
            .blocking_pick_file();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = to_pathbuf(fp)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("读取图片失败: {e}"))?;
        Ok(Some(qr::decode_bytes(&bytes)?))
    })
    .await
    .map_err(|e| format!("识别失败: {e}"))??;
    match content {
        None => Ok(None),
        Some(text) => match crate::steam::extract_challenge_link(&text) {
            Some(link) => Ok(Some(link)),
            None => Err("图片中的二维码不是 Steam 登录链接（需要 https://s.team/q/...）".into()),
        },
    }
}

#[tauri::command]
async fn parse_imports_from_image_dialog(app: AppHandle) -> Result<Option<ParseImports>, String> {
    let content = tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let picked = app
            .dialog()
            .file()
            .add_filter("图片", &["png", "jpg", "jpeg", "bmp", "gif", "webp"])
            .blocking_pick_file();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = to_pathbuf(fp)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("读取图片失败: {e}"))?;
        Ok(Some(qr::decode_bytes(&bytes)?))
    })
    .await
    .map_err(|e| format!("识别失败: {e}"))??;
    match content {
        Some(c) => Ok(Some(build_imports(&c)?)),
        None => Ok(None),
    }
}

#[tauri::command]
fn decode_qr_frame(width: usize, height: usize, rgba: Vec<u8>) -> Result<String, String> {
    if width == 0 || height == 0 || width > 2000 || height > 2000 {
        return Err("画面尺寸无效".into());
    }
    qr::decode_rgba(width, height, rgba)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DropResult {
    kind: String,
    path: String,
    drafts: Vec<AccountInput>,
    warnings: Vec<String>,
}

#[tauri::command]
async fn parse_dropped_path(path: String) -> Result<DropResult, String> {
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "2fa" {
        return Ok(DropResult {
            kind: "backup".into(),
            path,
            drafts: Vec::new(),
            warnings: Vec::new(),
        });
    }
    if ["png", "jpg", "jpeg", "bmp", "gif", "webp"].contains(&ext.as_str()) {
        let content = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
            let bytes = std::fs::read(&p).map_err(|e| format!("读取图片失败: {e}"))?;
            qr::decode_bytes(&bytes)
        })
        .await
        .map_err(|e| format!("识别失败: {e}"))??;
        let imports = build_imports(&content)?;
        return Ok(DropResult {
            kind: "imports".into(),
            path,
            drafts: imports.drafts,
            warnings: imports.warnings,
        });
    }
    if ["json", "csv", "txt"].contains(&ext.as_str()) {
        let content = std::fs::read_to_string(&p).map_err(|e| format!("读取文件失败: {e}"))?;
        let imports = build_imports(&content)?;
        return Ok(DropResult {
            kind: "imports".into(),
            path,
            drafts: imports.drafts,
            warnings: imports.warnings,
        });
    }
    Err("不支持拖入该类型的文件（支持二维码图片、.2fa 备份、JSON / CSV / TXT）".into())
}

fn do_import(
    c: &mut Core,
    inputs: Vec<AccountInput>,
    policy: &str,
) -> Result<(usize, usize, usize), String> {
    if inputs.is_empty() {
        return Err("没有要导入的账户".into());
    }
    if inputs.len() > 500 {
        return Err("一次最多导入 500 个账户".into());
    }
    let mut normalized = Vec::with_capacity(inputs.len());
    for input in inputs {
        let mut n = normalize_input(input)?;
        n.id = None;
        normalized.push(n);
    }
    let now = vault::now_ts();
    let session = c.session.as_mut().ok_or("保险库已锁定")?;
    let mut imported = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    for input in normalized {
        let dup_idx = session.vault.accounts.iter().position(|a| {
            (a.issuer.eq_ignore_ascii_case(&input.issuer) && a.name.eq_ignore_ascii_case(&input.name))
                || (a.secret == input.secret
                    && a.issuer.eq_ignore_ascii_case(&input.issuer)
                    && a.name.eq_ignore_ascii_case(&input.name))
        });
        match dup_idx {
            Some(i) => match policy {
                "overwrite" => {
                    let id = session.vault.accounts[i].id.clone();
                    let created = session.vault.accounts[i].created_at;
                    let sort = session.vault.accounts[i].sort_order;
                    let pinned = session.vault.accounts[i].pinned;
                    let last_used = session.vault.accounts[i].last_used_at;
                    let mut acc = account_from_input(&input, id, now, sort);
                    acc.created_at = created;
                    acc.pinned = pinned;
                    acc.last_used_at = last_used;
                    session.vault.accounts[i] = acc;
                    updated += 1;
                }
                "merge" => {
                    let a = &mut session.vault.accounts[i];
                    if a.note.is_empty() { a.note = input.note.clone(); }
                    if a.url.is_empty() { a.url = input.url.clone(); }
                    if a.group.is_empty() { a.group = input.group.clone(); }
                    if a.icon.is_empty() { a.icon = input.icon.clone(); }
                    if a.icon_color.is_empty() { a.icon_color = input.icon_color.clone(); }
                    for t in &input.tags {
                        if !a.tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                            a.tags.push(t.clone());
                        }
                    }
                    if !a.tags.is_empty() || !a.url.is_empty() || !a.note.is_empty() {
                        updated += 1;
                    } else {
                        skipped += 1;
                    }
                }
                _ => skipped += 1,
            },
            None => {
                let id = new_account_id();
                let sort_order = session.vault.accounts.len() as i64;
                session.vault
                    .accounts
                    .push(account_from_input(&input, id, now, sort_order));
                imported += 1;
            }
        }
    }
    Ok((imported, updated, skipped))
}

#[tauri::command]
fn import_accounts(
    app: AppHandle,
    shared: State<'_, Shared>,
    inputs: Vec<AccountInput>,
) -> Result<ImportResult, String> {
    let mut c = core(shared.inner())?;
    let (imported, updated, skipped) = do_import(&mut c, inputs, "skip")?;
    c.audit("import", &format!("+{imported} ~{updated} skip{skipped}"));
    let report = c.persist(true)?;
    drop(c);
    notify_report(&app, &report);
    Ok(ImportResult { imported, updated, skipped, report })
}

#[tauri::command]
fn import_accounts_ex(
    app: AppHandle,
    shared: State<'_, Shared>,
    inputs: Vec<AccountInput>,
    policy: String,
) -> Result<ImportResult, String> {
    let policy = match policy.as_str() {
        "overwrite" | "merge" | "skip" => policy,
        _ => "skip".to_string(),
    };
    let mut c = core(shared.inner())?;
    let (imported, updated, skipped) = do_import(&mut c, inputs, &policy)?;
    c.audit("import", &format!("{policy} +{imported} ~{updated} skip{skipped}"));
    let report = c.persist(true)?;
    drop(c);
    notify_report(&app, &report);
    Ok(ImportResult { imported, updated, skipped, report })
}

#[tauri::command]
fn copy_text(app: AppHandle, shared: State<'_, Shared>, text: String) -> Result<(), String> {
    let (clear_secs, exclude_history) = {
        let c = core(shared.inner())?;
        (
            c.config.clipboard_clear_secs.clamp(0, 600),
            c.config.clipboard_exclude_history,
        )
    };
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("无法访问剪贴板: {e}"))?;
    cb.set_text(text.clone())
        .map_err(|e| format!("复制失败: {e}"))?;
    desktop::remember_copied_text(&text);
    if exclude_history {
        security::mark_clipboard_private();
    }
    let _ = app.emit("clipboard-copied", clear_secs);
    if clear_secs == 0 {
        return Ok(());
    }
    // 到时间后若剪贴板里仍是这次复制的内容，就自动清空；期间有新复制则跳过。
    let seq = COPY_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(clear_secs as u64));
        if COPY_SEQ.load(Ordering::SeqCst) != seq {
            return;
        }
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(current) = cb.get_text() {
                if current == text {
                    let _ = cb.clear();
                }
            }
        }
    });
    let _ = app;
    Ok(())
}

// ---------------------------------------------------------------------------
// 导出 / 二维码
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_export_uris(shared: State<'_, Shared>, ids: Vec<String>) -> Result<Vec<ExportUri>, String> {
    let c = core(shared.inner())?;
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let mut out = Vec::new();
    for a in &session.vault.accounts {
        if !ids.is_empty() && !ids.contains(&a.id) {
            continue;
        }
        let label = [a.issuer.as_str(), a.name.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        out.push(ExportUri {
            id: a.id.clone(),
            label,
            uri: batch::build_otpauth_uri(a),
        });
    }
    Ok(out)
}

#[tauri::command]
fn build_migration_qr(shared: State<'_, Shared>, ids: Vec<String>) -> Result<Option<String>, String> {
    let c = core(shared.inner())?;
    let session = c.session.as_ref().ok_or("保险库已锁定")?;
    let accounts: Vec<Account> = session
        .vault
        .accounts
        .iter()
        .filter(|a| {
            (ids.is_empty() || ids.contains(&a.id))
                && a.otp_type != "steam"
                && (a.digits == 6 || a.digits == 8)
                && a.algorithm != "SHA1"
                || (ids.is_empty() || ids.contains(&a.id))
                    && a.otp_type != "steam"
                    && (a.digits == 6 || a.digits == 8)
                    && a.algorithm == "SHA1"
        })
        .cloned()
        .collect();
    if accounts.is_empty() {
        return Err("选中的账户中没有可生成 Google 迁移二维码的项（Steam 或非 6/8 位账户请用 otpauth 二维码导出）".into());
    }
    if accounts.len() > 100 {
        return Err("一次最多打包 100 个账户到迁移二维码".into());
    }
    Ok(Some(batch::build_migration_uri(&accounts)))
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn open_save_dialog(app: &AppHandle, title: &str, name: &str, exts: &[&str]) -> Option<PathBuf> {
    let mut d = app.dialog().file().set_file_name(name).set_title(title);
    for e in exts {
        d = d.add_filter(title, &[*e]);
    }
    let picked = d.blocking_save_file()?;
    to_pathbuf(picked).ok()
}

#[tauri::command]
async fn export_csv_dialog(
    app: AppHandle,
    shared: State<'_, Shared>,
    ids: Vec<String>,
    confirm: bool,
) -> Result<Option<String>, String> {
    if !confirm {
        return Err("明文 CSV 包含可直接生成验证码的密钥，需要二次确认".into());
    }
    let lines: Vec<String> = {
        let c = core(shared.inner())?;
        let session = c.session.as_ref().ok_or("保险库已锁定")?;
        let mut out = vec!["issuer,name,secret,algorithm,digits,period,type,counter,url,note,group,tags".to_string()];
        for a in &session.vault.accounts {
            if !ids.is_empty() && !ids.contains(&a.id) {
                continue;
            }
            out.push(
                [
                    csv_escape(&a.issuer),
                    csv_escape(&a.name),
                    csv_escape(&a.secret),
                    csv_escape(&a.algorithm),
                    a.digits.to_string(),
                    a.period.to_string(),
                    csv_escape(&a.otp_type),
                    a.counter.to_string(),
                    csv_escape(&a.url),
                    csv_escape(&a.note),
                    csv_escape(&a.group),
                    csv_escape(&a.tags.join(";")),
                ]
                .join(","),
            );
        }
        out
    };
    let name = format!("twofa-plain-{}.csv", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let Some(path) = open_save_dialog(&app, "CSV", &name, &["csv"]) else { return Ok(None) };
    let content = format!("\u{feff}{}\n", lines.join("\n"));
    vault::atomic_write(&path, content.as_bytes())?;
    if let Ok(c) = shared.lock() {
        c.audit("export-csv", &path.display().to_string());
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn export_json_dialog(
    app: AppHandle,
    shared: State<'_, Shared>,
    ids: Vec<String>,
    confirm: bool,
) -> Result<Option<String>, String> {
    if !confirm {
        return Err("明文 JSON 包含密钥，需要二次确认".into());
    }
    let json_text = {
        let c = core(shared.inner())?;
        let session = c.session.as_ref().ok_or("保险库已锁定")?;
        let accounts: Vec<Account> = session
            .vault
            .accounts
            .iter()
            .filter(|a| ids.is_empty() || ids.contains(&a.id))
            .cloned()
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({
            "app": "TwoFA",
            "format": "twofa-plain-json",
            "exportedAt": vault::now_ts(),
            "accounts": accounts,
        }))
        .map_err(|e| e.to_string())?
    };
    let name = format!("twofa-plain-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let Some(path) = open_save_dialog(&app, "JSON", &name, &["json"]) else { return Ok(None) };
    vault::atomic_write(&path, json_text.as_bytes())?;
    if let Ok(c) = shared.lock() {
        c.audit("export-json", &path.display().to_string());
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn export_subset_dialog(
    app: AppHandle,
    shared: State<'_, Shared>,
    ids: Vec<String>,
    password: Option<String>,
) -> Result<Option<String>, String> {
    let bytes = {
        let c = core(shared.inner())?;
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
        let mut subset = vault::VaultData::new();
        subset.accounts = accounts;
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&subset).map_err(|e| format!("序列化失败: {e}"))?,
        );
        match password {
            Some(pw) if !pw.is_empty() => {
                if pw.chars().count() < 8 {
                    return Err("新密码至少需要 8 个字符".into());
                }
                let salt = crypto::random_salt();
                let kdf = crypto::KdfParams::default();
                let key = crypto::derive_key(&pw, &salt, &kdf)?;
                crypto::encrypt(&key, &salt, &kdf, &plaintext)?
            }
            _ => crypto::encrypt(&session.key, &session.salt, &session.kdf, &plaintext)?,
        }
    };
    let name = format!("twofa-subset-{}.2fa", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let Some(path) = open_save_dialog(&app, "加密子集", &name, &["2fa"]) else { return Ok(None) };
    vault::atomic_write(&path, &bytes)?;
    if let Ok(c) = shared.lock() {
        c.audit("export-subset", &path.display().to_string());
    }
    Ok(Some(path.display().to_string()))
}

// ---------------------------------------------------------------------------
// 备份 / 恢复 / 快照 / 多保险库
// ---------------------------------------------------------------------------

#[tauri::command]
fn backup_now(app: AppHandle, shared: State<'_, Shared>) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    let report = c.backup_now()?;
    drop(c);
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
async fn export_backup(app: AppHandle, shared: State<'_, Shared>) -> Result<Option<String>, String> {
    let vault_path = {
        let c = core(shared.inner())?;
        c.vault_path.clone()
    };
    if !vault_path.exists() {
        return Err("保险库尚未创建".into());
    }
    let bytes = std::fs::read(&vault_path).map_err(|e| format!("读取保险库失败: {e}"))?;
    let default_name = format!(
        "twofa-backup-{}.2fa",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let picked = app
            .dialog()
            .file()
            .add_filter("2FA 备份", &["2fa"])
            .set_file_name(&default_name)
            .blocking_save_file();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = to_pathbuf(fp)?;
        vault::atomic_write(&path, &bytes)?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|e| format!("导出失败: {e}"))?
}

#[tauri::command]
async fn pick_backup_file(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let picked = app
            .dialog()
            .file()
            .add_filter("2FA 备份", &["2fa"])
            .blocking_pick_file();
        match picked {
            Some(fp) => Ok(Some(to_pathbuf(fp)?.display().to_string())),
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("打开文件选择失败: {e}"))?
}

fn restore_result(c: &mut Core, outcome: RestoreOutcome) -> RestoreResult {
    RestoreResult {
        restored: outcome.restored,
        status: StatusView::from_core(c),
        pre_restore_snapshot: outcome.pre_restore_snapshot,
        recovery_cleared: outcome.recovery_cleared,
        new_password_applied: outcome.new_password_applied,
    }
}

#[tauri::command]
async fn restore_backup(
    app: AppHandle,
    shared: State<'_, Shared>,
    path: String,
    password: String,
) -> Result<RestoreResult, String> {
    let shared = shared.inner().clone();
    let result = restore_backup_inner(app.clone(), shared, path, password, None).await?;
    desktop::update_tray_state(&app, false);
    Ok(result)
}

#[tauri::command]
async fn restore_backup_ex(
    app: AppHandle,
    shared: State<'_, Shared>,
    path: String,
    password: String,
    new_password: Option<String>,
) -> Result<RestoreResult, String> {
    let shared = shared.inner().clone();
    let result = restore_backup_inner(app.clone(), shared, path, password, new_password).await?;
    desktop::update_tray_state(&app, false);
    Ok(result)
}

async fn restore_backup_inner(
    app: AppHandle,
    shared: Shared,
    path: String,
    password: String,
    new_password: Option<String>,
) -> Result<RestoreResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let password = Zeroizing::new(password);
        let mut c = core(&shared)?;
        let outcome = c.restore_from_backup(
            Path::new(&path),
            &password,
            new_password.as_deref().filter(|s| !s.is_empty()),
        )?;
        let result = restore_result(&mut c, outcome);
        drop(c);
        notify_report(&app, &BackupReport::default());
        Ok::<RestoreResult, String>(result)
    })
    .await
    .map_err(|e| format!("恢复失败: {e}"))?
}

#[tauri::command]
async fn pick_backup_dir(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let picked = app.dialog().file().blocking_pick_folder();
        match picked {
            Some(fp) => Ok(Some(to_pathbuf(fp)?.display().to_string())),
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("打开目录选择失败: {e}"))?
}

#[tauri::command]
async fn add_backup_dir(app: AppHandle, shared: State<'_, Shared>, path: String) -> Result<StatusView, String> {
    let shared = shared.inner().clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let path = path.trim().to_string();
        if path.is_empty() {
            return Err("目录不能为空".into());
        }
        let p = PathBuf::from(&path);
        std::fs::create_dir_all(&p).map_err(|e| format!("无法创建目录 {path}: {e}"))?;
        let probe = p.join(format!(".twofa-write-test-{}", std::process::id()));
        std::fs::write(&probe, b"ok").map_err(|e| format!("该目录无法写入 {path}: {e}"))?;
        let _ = std::fs::remove_file(&probe);

        let mut c = core(&shared)?;
        if !c.config.extra_backup_dirs.iter().any(|d| same_dir(d, &path)) {
            c.config.extra_backup_dirs.push(path.clone());
            c.config.pending_backup_dirs.retain(|d| !same_dir(d, &path));
            c.save_config()?;
        }
        if c.session.is_some() {
            c.persist(false)?;
        } else if let Ok(bytes) = std::fs::read(&c.vault_path) {
            let report = vault::write_backups(&c.config, &c.data_dir, &bytes, false);
            c.config.last_backup_at = report.at;
            let _ = c.save_config();
        }
        Ok::<StatusView, String>(StatusView::from_core(&c))
    })
    .await
    .map_err(|e| format!("添加备份目录失败: {e}"))??;
    let _ = app;
    Ok(st)
}

#[tauri::command]
fn remove_backup_dir(shared: State<'_, Shared>, path: String) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.config.extra_backup_dirs.retain(|d| !same_dir(d, &path));
    c.config.pending_backup_dirs.retain(|d| !same_dir(d, &path));
    c.save_config()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn get_backup_health(shared: State<'_, Shared>) -> Result<Vec<BackupDirHealth>, String> {
    let c = core(shared.inner())?;
    Ok(c.backup_health())
}

#[tauri::command]
fn list_snapshots(shared: State<'_, Shared>) -> Result<Vec<SnapshotInfo>, String> {
    let c = core(shared.inner())?;
    Ok(c.list_snapshot_infos())
}

#[tauri::command]
async fn restore_snapshot(
    app: AppHandle,
    shared: State<'_, Shared>,
    path: String,
    password: Option<String>,
) -> Result<RestoreResult, String> {
    let shared = shared.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        let outcome = c.restore_snapshot(Path::new(&path), password.as_deref().filter(|s| !s.is_empty()))?;
        let result = restore_result(&mut c, outcome);
        Ok::<RestoreResult, String>(result)
    })
    .await
    .map_err(|e| format!("恢复快照失败: {e}"))??;
    desktop::update_tray_state(&app, false);
    Ok(result)
}

#[tauri::command]
fn diff_snapshot(shared: State<'_, Shared>, path: String) -> Result<SnapshotDiff, String> {
    let c = core(shared.inner())?;
    c.diff_snapshot(Path::new(&path))
}

#[tauri::command]
fn verify_backups(shared: State<'_, Shared>) -> Result<Vec<BackupCheck>, String> {
    let c = core(shared.inner())?;
    Ok(c.verify_backups())
}

#[tauri::command]
fn scan_external(shared: State<'_, Shared>) -> Result<Vec<ExternalBackup>, String> {
    let c = core(shared.inner())?;
    c.scan_external_backups()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MergeResult {
    added: usize,
    updated: usize,
    total: usize,
    report: BackupReport,
    status: StatusView,
}

#[tauri::command]
async fn merge_external(
    app: AppHandle,
    shared: State<'_, Shared>,
    path: String,
    password: Option<String>,
) -> Result<MergeResult, String> {
    let shared = shared.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        let outcome: MergeOutcome = c.merge_external(
            Path::new(&path),
            password.as_deref().filter(|s| !s.is_empty()),
        )?;
        let report = c.persist(true)?;
        Ok::<MergeResult, String>(MergeResult {
            added: outcome.added,
            updated: outcome.updated,
            total: outcome.total,
            report: report.clone(),
            status: StatusView::from_core(&c),
        })
    })
    .await
    .map_err(|e| format!("合并失败: {e}"))??;
    notify_report(&app, &result.report);
    Ok(result)
}

#[tauri::command]
fn mark_drill_done(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.config.last_drill_at = vault::now_ts();
    c.save_config()?;
    c.audit("drill", "restore drill completed");
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn list_vaults(shared: State<'_, Shared>) -> Result<Vec<vault::VaultInfo>, String> {
    let c = core(shared.inner())?;
    Ok(c.list_vaults())
}

#[tauri::command]
fn create_vault(shared: State<'_, Shared>, name: String) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.create_vault(&name)?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn switch_vault(shared: State<'_, Shared>, id: String) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.switch_vault(&id)?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn rename_vault(shared: State<'_, Shared>, id: String, name: String) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.rename_vault(&id, &name)?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn delete_vault(shared: State<'_, Shared>, id: String) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.delete_vault(&id)?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn open_dir(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.is_dir() {
        return Err(format!("目录不存在: {path}"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .arg(p)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("无法打开目录: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(p)
            .spawn()
            .map_err(|e| format!("无法打开目录: {e}"))?;
        Ok(())
    }
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let lower = url.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("只允许打开 http / https 链接".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url.as_str()])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("无法打开链接: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("无法打开链接: {e}"))?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 设置
// ---------------------------------------------------------------------------

fn jbool(v: &serde_json::Value, k: &str) -> Option<bool> {
    v.get(k).and_then(|x| x.as_bool())
}
fn ju64(v: &serde_json::Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|x| x.as_u64())
}
fn jstr(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string())
}

fn apply_config_patch(c: &mut Core, patch: &serde_json::Value) -> Result<(), String> {
    if let Some(n) = ju64(patch, "autoLockSecs") {
        if n > 86_400 { return Err("自动锁定时间超出范围".into()); }
        c.config.auto_lock_secs = n as u32;
    }
    if let Some(n) = ju64(patch, "keepSnapshots") { c.config.keep_snapshots = (n as u32).clamp(1, 500); }
    if let Some(n) = ju64(patch, "retentionDays") { c.config.retention_days = (n as u32).min(3650); }
    if let Some(n) = ju64(patch, "drillIntervalDays") { c.config.drill_interval_days = (n as u32).clamp(0, 365); }
    if let Some(n) = ju64(patch, "autoSnapshotHours") {
        if n > 168 { return Err("定时快照间隔需在 0–168 小时之间".into()); }
        c.config.auto_snapshot_hours = n as u32;
    }
    if let Some(n) = ju64(patch, "clipboardClearSecs") { c.config.clipboard_clear_secs = (n as u32).min(600); }
    if let Some(n) = ju64(patch, "maxFailedAttempts") { c.config.max_failed_attempts = (n as u32).clamp(1, 20); }
    if let Some(n) = ju64(patch, "failedLockoutSecs") { c.config.failed_lockout_secs = (n as u32).min(3600); }
    if let Some(n) = ju64(patch, "trashDays") { c.config.trash_days = (n as u32).min(3650); }
    if let Some(n) = ju64(patch, "apiPort") {
        if n < 1024 || n > 65535 { return Err("端口需在 1024–65535 之间".into()); }
        c.config.api_port = n as u16;
    }
    if let Some(n) = ju64(patch, "lanPort") {
        if n < 1024 || n > 65535 { return Err("端口需在 1024–65535 之间".into()); }
        c.config.lan_port = n as u16;
    }
    if let Some(n) = patch.get("uiScale").and_then(|x| x.as_f64()) {
        c.config.ui_scale = n.clamp(0.6, 1.6);
    }
    if let Some(b) = jbool(patch, "lockOnHide") { c.config.lock_on_hide = b; }
    if let Some(b) = jbool(patch, "lockOnMinimize") { c.config.lock_on_minimize = b; }
    if let Some(b) = jbool(patch, "lockOnSystemLock") { c.config.lock_on_system_lock = b; }
    if let Some(b) = jbool(patch, "lockOnSleep") { c.config.lock_on_sleep = b; }
    if let Some(b) = jbool(patch, "lockOnExit") { c.config.lock_on_exit = b; }
    if let Some(b) = jbool(patch, "clearClipboardOnLock") { c.config.clear_clipboard_on_lock = b; }
    if let Some(b) = jbool(patch, "clipboardExcludeHistory") { c.config.clipboard_exclude_history = b; }
    if let Some(b) = jbool(patch, "privacyMode") { c.config.privacy_mode = b; }
    if let Some(b) = jbool(patch, "expiryGuard") { c.config.expiry_guard = b; }
    if let Some(b) = jbool(patch, "preventScreenshots") { c.config.prevent_screenshots = b; }
    if let Some(b) = jbool(patch, "auditEnabled") { c.config.audit_enabled = b; }
    if let Some(b) = jbool(patch, "verifyBackupAfterWrite") { c.config.verify_backup_after_write = b; }
    if let Some(b) = jbool(patch, "gfsRetention") { c.config.gfs_retention = b; }
    if let Some(s) = jstr(patch, "listDensity") {
        c.config.list_density = if matches!(s.as_str(), "compact" | "grid" | "comfortable") { s } else { "comfortable".into() };
    }
    if let Some(s) = jstr(patch, "webdavUrl") {
        let s = s.trim().to_string();
        if !s.is_empty() && !(s.starts_with("http://") || s.starts_with("https://")) {
            return Err("WebDAV 地址需以 http:// 或 https:// 开头".into());
        }
        if s.len() > 500 { return Err("WebDAV 地址过长".into()); }
        c.config.webdav_url = s;
    }
    if let Some(s) = jstr(patch, "webdavUsername") {
        if s.len() > 200 { return Err("WebDAV 用户名过长".into()); }
        c.config.webdav_username = s;
    }
    if let Some(s) = jstr(patch, "webdavPassword") {
        c.config.webdav_password_enc = if s.is_empty() { String::new() } else { vault::protect_text(&s) };
    }
    if let Some(b) = jbool(patch, "webdavAutoBackup") { c.config.webdav_auto_backup = b; }
    if let Some(s) = jstr(patch, "s3Endpoint") {
        let s = s.trim().to_string();
        if !s.is_empty() && !(s.starts_with("http://") || s.starts_with("https://")) {
            return Err("S3 Endpoint 需以 http:// 或 https:// 开头".into());
        }
        if s.len() > 500 { return Err("S3 Endpoint 过长".into()); }
        c.config.s3_endpoint = s;
    }
    if let Some(s) = jstr(patch, "s3Region") {
        let s = s.trim().to_string();
        if s.len() > 64 || !s.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
            return Err("S3 Region 格式无效".into());
        }
        c.config.s3_region = if s.is_empty() { "us-east-1".into() } else { s };
    }
    if let Some(s) = jstr(patch, "s3Bucket") {
        let s = s.trim().to_string();
        if s.len() > 255 || s.contains('/') {
            return Err("S3 Bucket 名称无效".into());
        }
        c.config.s3_bucket = s;
    }
    if let Some(s) = jstr(patch, "s3Prefix") {
        let mut s = s.trim().trim_start_matches('/').to_string();
        if s.len() > 200 { return Err("S3 前缀过长".into()); }
        if !s.is_empty() && !s.ends_with('/') { s.push('/'); }
        c.config.s3_prefix = s;
    }
    if let Some(s) = jstr(patch, "s3AccessKey") {
        let s = s.trim().to_string();
        if s.len() > 200 { return Err("S3 Access Key 过长".into()); }
        c.config.s3_access_key = s;
    }
    if let Some(s) = jstr(patch, "s3SecretKey") {
        c.config.s3_secret_enc = if s.is_empty() { String::new() } else { vault::protect_text(&s) };
    }
    if let Some(b) = jbool(patch, "s3PathStyle") { c.config.s3_path_style = b; }
    if let Some(b) = jbool(patch, "s3AutoBackup") { c.config.s3_auto_backup = b; }
    if let Some(b) = jbool(patch, "autoStart") { c.config.auto_start = b; }
    if let Some(b) = jbool(patch, "startMinimized") { c.config.start_minimized = b; }
    if let Some(b) = jbool(patch, "alwaysOnTop") { c.config.always_on_top = b; }
    if let Some(b) = jbool(patch, "reduceMotion") { c.config.reduce_motion = b; }
    if let Some(b) = jbool(patch, "highContrast") { c.config.high_contrast = b; }
    if let Some(b) = jbool(patch, "apiEnabled") { c.config.api_enabled = b; }
    if let Some(b) = jbool(patch, "lanEnabled") { c.config.lan_enabled = b; }
    if let Some(b) = jbool(patch, "lanHttps") { c.config.lan_https = b; }
    if let Some(b) = jbool(patch, "lanPairConfirm") { c.config.lan_pair_confirm = b; }
    if let Some(b) = jbool(patch, "syncSettingsWithBackup") { c.config.sync_settings_with_backup = b; }
    if let Some(b) = jbool(patch, "onboardingDone") { c.config.onboarding_done = b; }
    for (key, field) in [
        ("passwordHint", 0),
        ("hotkeyShow", 1),
        ("hotkeyLock", 2),
        ("hotkeySearch", 3),
        ("theme", 4),
        ("accentColor", 5),
        ("bgStyle", 6),
        ("language", 7),
        ("updateUrl", 8),
        ("customBackground", 9),
    ] {
        if let Some(s) = jstr(patch, key) {
            let s = s.trim().to_string();
            match field {
                0 => {
                    if s.chars().count() > 100 { return Err("提示语过长".into()); }
                    c.config.password_hint = s;
                }
                1 => c.config.hotkey_show = s,
                2 => c.config.hotkey_lock = s,
                3 => c.config.hotkey_search = s,
                4 => c.config.theme = if matches!(s.as_str(), "light" | "dark" | "system") { s } else { "system".into() },
                5 => {
                    if s.starts_with('#') && (s.len() == 4 || s.len() == 7) {
                        c.config.accent_color = s;
                    } else {
                        return Err("主题色格式无效（例如 #ff3b5c）".into());
                    }
                }
                6 => c.config.bg_style = s,
                7 => c.config.language = if matches!(s.as_str(), "en" | "zh") { s } else { "zh".into() },
                8 => c.config.update_url = s,
                9 => {
                    if s.len() > 200_000 { return Err("自定义背景过大".into()); }
                    c.config.custom_background = s;
                }
                _ => {}
            }
        }
    }
    if let Some(b) = jbool(patch, "autoStart") {
        desktop::set_autostart(b)?;
    }
    // 确保令牌 / 配对码存在
    if c.config.api_enabled && c.config.api_token.is_empty() {
        c.config.api_token = new_token(40);
    }
    if c.config.api_enabled && c.config.api_read_token.is_empty() {
        c.config.api_read_token = new_token(40);
    }
    if c.config.lan_enabled && c.config.lan_code.is_empty() {
        c.config.lan_code = gen_lan_code();
    }
    Ok(())
}

fn new_token(len: usize) -> String {
    use rand::RngCore;
    let mut b = vec![0u8; len / 2 + 1];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect::<String>()[..len].to_string()
}

fn gen_lan_code() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    format!("{:06}", rng.gen_range(0..1_000_000))
}

#[tauri::command]
fn update_config(
    app: AppHandle,
    shared: State<'_, Shared>,
    patch: serde_json::Value,
) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    apply_config_patch(&mut c, &patch)?;
    c.save_config()?;
    c.audit("settings", "updated");
    let sync_settings = c.config.sync_settings_with_backup;
    let st = StatusView::from_core(&c);
    let needs_persist = sync_settings && c.session.is_some();
    if needs_persist {
        let _ = c.persist(false);
    }
    drop(c);
    // 窗口相关副作用
    if let Some(w) = app.get_webview_window("main") {
        let always_top = patch.get("alwaysOnTop").and_then(|v| v.as_bool());
        if let Some(b) = always_top {
            let _ = w.set_always_on_top(b);
        }
        if patch.get("preventScreenshots").is_some() {
            desktop::set_capture_protection(&w, st.config.prevent_screenshots);
        }
    }
    Ok(st)
}

#[tauri::command]
fn update_settings(
    shared: State<'_, Shared>,
    auto_lock_secs: u32,
    keep_snapshots: u32,
) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    if auto_lock_secs > 86_400 {
        return Err("自动锁定时间超出范围".into());
    }
    c.config.auto_lock_secs = auto_lock_secs;
    c.config.keep_snapshots = keep_snapshots.clamp(1, 500);
    c.save_config()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
async fn change_password(
    app: AppHandle,
    shared: State<'_, Shared>,
    old_password: String,
    new_password: String,
) -> Result<StatusView, String> {
    let shared = shared.inner().clone();
    let st = tauri::async_runtime::spawn_blocking(move || {
        let old_password = Zeroizing::new(old_password);
        let new_password = Zeroizing::new(new_password);
        let mut c = core(&shared)?;
        c.change_password(&old_password, &new_password)?;
        Ok::<StatusView, String>(StatusView::from_core(&c))
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))??;
    let _ = app;
    Ok(st)
}

#[tauri::command]
fn regenerate_api_token(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.config.api_token = new_token(40);
    c.save_config()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn regenerate_api_read_token(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.config.api_read_token = new_token(40);
    c.save_config()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn regenerate_lan_code(shared: State<'_, Shared>) -> Result<StatusView, String> {
    let mut c = core(shared.inner())?;
    c.config.lan_code = gen_lan_code();
    c.save_config()?;
    Ok(StatusView::from_core(&c))
}

#[tauri::command]
fn get_lan_info(shared: State<'_, Shared>) -> Result<net::LanInfo, String> {
    net::lan_info(shared.inner())
}

#[tauri::command]
fn list_lan_sessions() -> Vec<net::LanSessionInfo> {
    net::list_lan_sessions()
}

#[tauri::command]
fn respond_lan_pair(id: String, allow: bool) -> bool {
    net::respond_lan_pair(&id, allow)
}

#[tauri::command]
fn revoke_lan_session(id: String) -> bool {
    net::revoke_lan_session(&id)
}

#[tauri::command]
fn revoke_all_lan_sessions() -> usize {
    net::revoke_all_lan_sessions()
}

#[tauri::command]
async fn export_lan_cert(app: AppHandle, shared: State<'_, Shared>) -> Result<Option<String>, String> {
    let data_dir = {
        let c = core(shared.inner())?;
        c.data_dir.clone()
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let ip = net::local_ip();
        let cert = net::load_or_create_lan_cert(&data_dir, &ip)?;
        let Some(path) = open_save_dialog(&app, "导出局域网 HTTPS 证书", "twofa-lan-cert.pem", &["pem"])
        else {
            return Ok(None);
        };
        std::fs::write(&path, cert.cert_pem.as_bytes())
            .map_err(|e| format!("写入证书失败: {e}"))?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|e| format!("导出证书失败: {e}"))?
}

// ---------------------------------------------------------------------------
// 审计 / 诊断 / 时间 / 更新 / 系统
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_audit_log(shared: State<'_, Shared>, limit: Option<usize>) -> Result<Vec<serde_json::Value>, String> {
    let c = core(shared.inner())?;
    Ok(c.read_audit_log(limit.unwrap_or(300).min(2000)))
}

#[tauri::command]
fn clear_audit_log(shared: State<'_, Shared>) -> Result<(), String> {
    let c = core(shared.inner())?;
    c.clear_audit_log()
}

#[tauri::command]
fn health_check(shared: State<'_, Shared>) -> Result<extras::HealthReport, String> {
    let c = core(shared.inner())?;
    extras::health_report(&c)
}

#[tauri::command]
fn encrypt_share(
    shared: State<'_, Shared>,
    ids: Vec<String>,
    password: String,
) -> Result<String, String> {
    let c = core(shared.inner())?;
    extras::encrypt_share(&c, &ids, &password)
}

#[tauri::command]
fn decrypt_share(text: String, password: String) -> Result<Vec<String>, String> {
    extras::decrypt_share(&text, &password)
}

#[tauri::command]
fn shamir_split(secret: String, threshold: usize, shares: usize) -> Result<Vec<String>, String> {
    if secret.trim().is_empty() {
        return Err("待拆分的恢复密钥不能为空".into());
    }
    let parts = extras::shamir_split(secret.trim().as_bytes(), threshold, shares)?;
    Ok(parts)
}

#[tauri::command]
fn shamir_combine(shares: Vec<String>) -> Result<String, String> {
    let bytes = extras::shamir_combine(&shares)?;
    String::from_utf8(bytes).map_err(|_| "分片恢复出的内容不是有效文本（可能分片不属于同一组）".to_string())
}

#[tauri::command]
async fn download_update(
    url: String,
    sha256: String,
    api_url: Option<String>,
    file_name: Option<String>,
) -> Result<extras::UpdateDownload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let direct = extras::download_update(&url, &sha256);
        match (direct, api_url) {
            (Ok(info), _) => Ok(info),
            (Err(direct_err), Some(api)) if !api.trim().is_empty() => {
                // github.com 直连失败时改走 api.github.com 资产接口
                let name = file_name.unwrap_or_else(|| "twofa-update.exe".into());
                extras::download_update_from_api(&api, &sha256, &name)
                    .map_err(|e| format!("{direct_err}；改用 GitHub API 下载也失败：{e}"))
            }
            (Err(e), _) => Err(e),
        }
    })
    .await
    .map_err(|e| format!("后台任务失败: {e}"))?
}

#[tauri::command]
fn install_update(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err("安装包不存在，请重新下载".into());
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "exe" && ext != "msi" {
        return Err("只允许运行 .exe 或 .msi 安装包".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("无法启动安装包: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        return Err("当前平台暂不支持自动运行安装包".into());
    }
    Ok(())
}

#[tauri::command]
async fn export_interop_dialog(
    app: AppHandle,
    shared: State<'_, Shared>,
    format: String,
    ids: Vec<String>,
    confirm: bool,
) -> Result<Option<String>, String> {
    if !confirm {
        return Err("明文导出包含密钥，需要二次确认".into());
    }
    let (content, name, label) = {
        let c = core(shared.inner())?;
        match format.as_str() {
            "aegis" => (
                extras::export_aegis_json(&c, &ids)?,
                format!("twofa-aegis-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S")),
                "Aegis JSON",
            ),
            "2fas" => (
                extras::export_2fas_json(&c, &ids)?,
                format!("twofa-2fas-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S")),
                "2FAS JSON",
            ),
            _ => return Err("不支持的导出格式".into()),
        }
    };
    let Some(path) = open_save_dialog(&app, label, &name, &["json"]) else { return Ok(None) };
    vault::atomic_write(&path, content.as_bytes())?;
    if let Ok(c) = shared.lock() {
        c.audit("export-interop", &format!("{} -> {}", format, path.display()));
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn verify_audit_chain(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let c = core(shared.inner())?;
    let (entries, ok, broken_at, message) = c.verify_audit_chain();
    Ok(serde_json::json!({
        "entries": entries,
        "ok": ok,
        "brokenAt": broken_at,
        "message": message,
    }))
}

#[tauri::command]
async fn export_audit_dialog(
    app: AppHandle,
    shared: State<'_, Shared>,
) -> Result<Option<String>, String> {
    let content = {
        let c = core(shared.inner())?;
        c.export_audit_text()
    };
    if content.trim().is_empty() {
        return Err("还没有审计日志（请先在安全页启用审计日志并产生操作记录）".into());
    }
    let name = format!("twofa-audit-{}.jsonl", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let Some(path) = open_save_dialog(&app, "审计日志", &name, &["jsonl"]) else { return Ok(None) };
    vault::atomic_write(&path, content.as_bytes())?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn save_png_dialog(
    app: AppHandle,
    data_url: String,
    name: Option<String>,
) -> Result<Option<String>, String> {
    let b64 = data_url
        .strip_prefix("data:image/png;base64,")
        .ok_or("图片数据格式无效")?;
    let bytes = data_encoding::BASE64
        .decode(b64.as_bytes())
        .map_err(|_| "图片数据解码失败".to_string())?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("图片过大".into());
    }
    let default_name = name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("twofa-recovery-card-{}.png", chrono::Local::now().format("%Y%m%d")));
    let Some(path) = open_save_dialog(&app, "PNG 图片", &default_name, &["png"]) else { return Ok(None) };
    vault::atomic_write(&path, &bytes)?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn panic_wipe(app: AppHandle, shared: State<'_, Shared>, phrase: String) -> Result<StatusView, String> {
    if phrase.trim() != "永久销毁" {
        return Err("确认短语不正确，请输入「永久销毁」".into());
    }
    let mut c = core(shared.inner())?;
    c.panic_wipe()?;
    let st = StatusView::from_core(&c);
    drop(c);
    desktop::clear_system_clipboard();
    desktop::update_tray_state(&app, true);
    Ok(st)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagInfo {
    log_dir: String,
    crash_recovered: bool,
    version: String,
    data_dir: String,
    running_platform: String,
}

#[tauri::command]
fn get_diag_info(shared: State<'_, Shared>) -> Result<DiagInfo, String> {
    let c = core(shared.inner())?;
    Ok(DiagInfo {
        log_dir: diag::log_dir(),
        crash_recovered: c.crash_recovered,
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: c.data_dir.display().to_string(),
        running_platform: std::env::consts::OS.to_string(),
    })
}

#[tauri::command]
fn get_logs(limit: Option<usize>) -> Result<Vec<String>, String> {
    Ok(diag::read_logs(limit.unwrap_or(200).min(1000)))
}

#[tauri::command]
async fn open_mini_window(app: AppHandle) -> Result<(), String> {
    desktop::show_mini_window(&app);
    Ok(())
}

#[tauri::command]
fn show_main_window(app: AppHandle) -> Result<(), String> {
    desktop::show_main_window(&app);
    Ok(())
}

#[tauri::command]
async fn check_time_skew() -> Result<TimeCheck, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let local_ts = vault::now_ts();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let out = std::process::Command::new("w32tm")
                .args([
                    "/stripchart",
                    "/computer:time.windows.com",
                    "/samples:1",
                    "/dataonly",
                ])
                .creation_flags(0x0800_0000)
                .output();
            match out {
                Ok(o) => {
                    let text = String::from_utf8_lossy(&o.stdout);
                    let combined = format!("{text}\n{}", String::from_utf8_lossy(&o.stderr));
                    let mut offset: Option<f64> = None;
                    for token in combined.split(|c: char| c.is_whitespace() || c == ',') {
                        if let Some(rest) = token.strip_prefix('+').or_else(|| token.strip_prefix('-')) {
                            if let Some(num) = rest.strip_suffix('s') {
                                if let Ok(v) = num.parse::<f64>() {
                                    let signed = if token.starts_with('-') { -v } else { v };
                                    offset = Some(signed);
                                    break;
                                }
                            }
                        }
                    }
                    let note = match offset {
                        Some(off) => {
                            if off.abs() > 30.0 {
                                format!("系统时间偏差较大（{off:+.1} 秒），可能影响 TOTP 验证码，请在 Windows 设置里同步时间")
                            } else {
                                "系统时间与网络时间基本一致".to_string()
                            }
                        }
                        None => "未能解析时间服务器返回，请确认系统时间服务（w32tm）可用".to_string(),
                    };
                    Ok(TimeCheck {
                        local_ts,
                        offset_secs: offset,
                        source: "time.windows.com（w32tm）".into(),
                        note,
                    })
                }
                Err(e) => Ok(TimeCheck {
                    local_ts,
                    offset_secs: None,
                    source: "time.windows.com（w32tm）".into(),
                    note: format!("无法运行时间检查：{e}"),
                }),
            }
        }
        #[cfg(not(windows))]
        {
            Ok(TimeCheck {
                local_ts,
                offset_secs: None,
                source: "system".into(),
                note: "当前平台暂不支持在线时间偏差检查".into(),
            })
        }
    })
    .await
    .map_err(|e| format!("时间检查失败: {e}"))?
}

fn semver_tuple(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches('v');
    let parts: Vec<u32> = clean
        .split(|c: char| c == '.' || c == '-' || c == '+')
        .take(3)
        .map(|p| p.parse::<u32>().unwrap_or(0))
        .collect();
    (
        *parts.first().unwrap_or(&0),
        *parts.get(1).unwrap_or(&0),
        *parts.get(2).unwrap_or(&0),
    )
}

#[tauri::command]
async fn check_update(shared: State<'_, Shared>) -> Result<UpdateInfo, String> {
    let custom = {
        let c = core(shared.inner())?;
        c.config.update_url.trim().to_string()
    };
    let current = env!("CARGO_PKG_VERSION").to_string();
    tauri::async_runtime::spawn_blocking(move || {
        // 先走 Release API（api.github.com 在国内通常可直连，且能拿到资产直链与 digest），
        // 不可用时退回 releases/latest/download/latest.json。自定义源优先。
        let sources: Vec<&str> = if custom.is_empty() {
            vec![BUILTIN_RELEASE_API, BUILTIN_UPDATE_URL]
        } else {
            vec![custom.as_str()]
        };
        let mut last_error = String::new();
        for source in sources {
            match extras::http_get_text(source, 12) {
                Ok(text) => match extras::parse_update_source(&text) {
                    Ok(parsed) => {
                        let has_update = semver_tuple(&parsed.version) > semver_tuple(&current);
                        return Ok(UpdateInfo {
                            configured: true,
                            current,
                            latest: Some(parsed.version),
                            url: parsed.url,
                            api_url: parsed.api_url,
                            file_name: parsed.file_name,
                            sha256: parsed.sha256,
                            notes: parsed.notes,
                            has_update,
                            error: String::new(),
                            page_url: parsed.page_url.or_else(|| Some(RELEASES_PAGE.to_string())),
                        });
                    }
                    Err(e) => last_error = e,
                },
                Err(e) => last_error = e,
            }
        }
        Ok(UpdateInfo {
            configured: true,
            current,
            latest: None,
            url: None,
            api_url: None,
            file_name: None,
            sha256: None,
            notes: String::new(),
            has_update: false,
            error: last_error,
            page_url: Some(RELEASES_PAGE.to_string()),
        })
    })
    .await
    .map_err(|e| format!("更新检查失败: {e}"))?
}

// ---------------------------------------------------------------------------
// 启动
// ---------------------------------------------------------------------------

fn resolve_data_dir(app: &tauri::App) -> Result<PathBuf, String> {
    let args: Vec<String> = std::env::args().collect();
    let mut dir: Option<PathBuf> = None;
    let mut portable = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(rest) = a.strip_prefix("--data-dir=") {
            dir = Some(PathBuf::from(rest));
        } else if a == "--data-dir" && i + 1 < args.len() {
            dir = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if a == "--portable" {
            portable = true;
        }
        i += 1;
    }
    if let Some(d) = dir {
        return Ok(d);
    }
    if portable {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {e}"))?;
        let base = exe.parent().ok_or("无法获取程序目录")?;
        return Ok(base.join("TwoFA-Data"));
    }
    app.path()
        .app_data_dir()
        .map_err(|e| format!("无法获取数据目录: {e}"))
}

#[tauri::command]
async fn verify_master_password(shared: State<'_, Shared>, password: String) -> Result<bool, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let password = Zeroizing::new(password);
        let c = core(&shared)?;
        let s = c.session.as_ref().ok_or("保险库已锁定")?;
        let derived = crypto::derive_key(&password, &s.salt, &s.kdf)?;
        Ok(crypto::ct_eq(&derived, &s.key))
    })
    .await
    .map_err(|e| format!("验证失败: {e}"))?
}

#[tauri::command]
fn rotate_account_secret(shared: State<'_, Shared>, id: String, secret: String) -> Result<BackupReport, String> {
    let mut c = core(shared.inner())?;
    c.rotate_account_secret(&id, &secret)
}

#[tauri::command]
fn account_timeline(shared: State<'_, Shared>, id: String) -> Result<Vec<serde_json::Value>, String> {
    let c = core(shared.inner())?;
    Ok(c.account_timeline(&id))
}

#[tauri::command]
async fn preview_restore_backup(shared: State<'_, Shared>, path: String, password: Option<String>) -> Result<SnapshotDiff, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let password = password.map(Zeroizing::new);
        let c = core(&shared)?;
        c.preview_backup_diff(Path::new(&path), password.as_deref().map(|s| s.as_str()))
    })
    .await
    .map_err(|e| format!("预览失败: {e}"))?
}

#[tauri::command]
async fn list_backup_accounts(shared: State<'_, Shared>, path: String, password: Option<String>) -> Result<Vec<serde_json::Value>, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let password = password.map(Zeroizing::new);
        let c = core(&shared)?;
        c.list_backup_accounts(Path::new(&path), password.as_deref().map(|s| s.as_str()))
    })
    .await
    .map_err(|e| format!("读取备份失败: {e}"))?
}

#[tauri::command]
async fn restore_account_from_backup(
    app: AppHandle,
    shared: State<'_, Shared>,
    path: String,
    password: Option<String>,
    account_id: String,
) -> Result<BackupReport, String> {
    let shared = shared.inner().clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let password = password.map(Zeroizing::new);
        let mut c = core(&shared)?;
        c.restore_account_from_backup(Path::new(&path), password.as_deref().map(|s| s.as_str()), &account_id)
    })
    .await
    .map_err(|e| format!("恢复账户失败: {e}"))??;
    notify_report(&app, &report);
    Ok(report)
}

#[tauri::command]
fn restore_drill(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let mut c = core(shared.inner())?;
    c.restore_drill()
}

#[tauri::command]
fn preview_snapshot_cleanup(shared: State<'_, Shared>) -> Result<Vec<serde_json::Value>, String> {
    let c = core(shared.inner())?;
    Ok(c.snapshot_cleanup_preview())
}

#[tauri::command]
fn cleanup_snapshots_now(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let mut c = core(shared.inner())?;
    c.cleanup_snapshots_now()
}

#[tauri::command]
fn clean_temp_files() -> Result<serde_json::Value, String> {
    let dir = std::env::temp_dir().join("twofa-update");
    let mut removed = Vec::new();
    let mut freed = 0u64;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.is_file() {
                    freed += meta.len();
                    if std::fs::remove_file(&p).is_ok() {
                        removed.push(p.display().to_string());
                    }
                }
            }
        }
    }
    Ok(serde_json::json!({"dir": dir.display().to_string(), "removed": removed, "freed": freed}))
}

#[tauri::command]
fn reset_window_position(app: AppHandle) -> Result<(), String> {
    desktop::reset_main_window_position(&app);
    Ok(())
}

#[tauri::command]
fn generate_random_secret(kind: String, length: Option<usize>) -> Result<String, String> {
    extras::generate_random_secret(&kind, length.unwrap_or(0))
}

#[tauri::command]
async fn webdav_test(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let (url, user, pass) = webdav_settings(&c);
        if url.is_empty() { return Err("尚未配置 WebDAV 地址".into()); }
        let probe = b"TwoFA webdav test";
        let status = extras::webdav_put(&url, &user, &pass, "twofa-webdav-test.txt", probe)?;
        Ok(serde_json::json!({"ok": true, "status": status}))
    })
    .await
    .map_err(|e| format!("WebDAV 测试失败: {e}"))?
}

fn webdav_upload_core(c: &mut Core) -> Result<serde_json::Value, String> {
    if c.session.is_none() { return Err("保险库已锁定".into()); }
    if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
    let result = (|| -> Result<serde_json::Value, String> {
        let (url, user, pass) = webdav_settings(c);
        if url.is_empty() { return Err("尚未配置 WebDAV 地址".into()); }
        let bytes = std::fs::read(&c.vault_path).map_err(|e| format!("读取保险库失败: {e}"))?;
        let name = format!("twofa-{}.2fa", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let status = extras::webdav_put(&url, &user, &pass, "twofa-latest.2fa", &bytes)?;
        let status2 = extras::webdav_put(&url, &user, &pass, &name, &bytes)?;
        Ok(serde_json::json!({"ok": true, "latestStatus": status, "snapshotStatus": status2, "file": name, "size": bytes.len()}))
    })();
    match &result {
        Ok(res) => {
            c.config.webdav_retry_at = 0;
            c.config.webdav_retry_attempts = 0;
            c.config.webdav_last_error.clear();
            c.config.webdav_last_upload_at = vault::now_ts();
            let _ = c.save_config();
            if let Some(name) = res.get("file").and_then(|v| v.as_str()) {
                c.audit("webdav-backup", name);
            }
        }
        Err(e) => {
            let now = vault::now_ts();
            let delay = extras::remote_backoff_secs(c.config.webdav_retry_attempts);
            c.config.webdav_retry_attempts = c.config.webdav_retry_attempts.saturating_add(1);
            c.config.webdav_retry_at = now + delay;
            c.config.webdav_last_error = e.clone();
            let _ = c.save_config();
            c.audit("webdav-backup-failed", e);
        }
    }
    result
}

#[tauri::command]
async fn webdav_backup_now(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        webdav_upload_core(&mut c)
    })
    .await
    .map_err(|e| format!("WebDAV 上传失败: {e}"))?
}

#[tauri::command]
async fn webdav_list_snapshots(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let (url, user, pass) = webdav_settings(&c);
        if url.is_empty() {
            return Err("尚未配置 WebDAV 地址".into());
        }
        let files = extras::webdav_list(&url, &user, &pass)?;
        Ok(serde_json::json!({"ok": true, "files": files}))
    })
    .await
    .map_err(|e| format!("WebDAV 列目录失败: {e}"))?
}

#[tauri::command]
async fn webdav_download_latest(
    shared: State<'_, Shared>,
    name: Option<String>,
) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let (url, user, pass) = webdav_settings(&c);
        if url.is_empty() {
            return Err("尚未配置 WebDAV 地址".into());
        }
        let fname = name.unwrap_or_else(|| "twofa-latest.2fa".to_string());
        // 只允许 twofa-*.2fa 文件名，避免路径穿越；最大 64 MB。
        let bytes = extras::webdav_get(&url, &user, &pass, &fname, 64 * 1024 * 1024)?;
        let dir = vault::backup_dir_for(&c.data_dir, &c.vault_id).join("webdav");
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建 WebDAV 缓存目录: {e}"))?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let stem = fname.trim_end_matches(".2fa");
        let path = dir.join(format!("{}-{}.2fa", stem, stamp));
        vault::atomic_write(&path, &bytes)?;
        c.audit("webdav-download", &format!("{fname} -> {}", path.display()));
        Ok(serde_json::json!({
            "ok": true,
            "name": fname,
            "path": path.display().to_string(),
            "size": bytes.len()
        }))
    })
    .await
    .map_err(|e| format!("WebDAV 下载失败: {e}"))?
}


#[tauri::command]
async fn webdav_cleanup_remote(
    shared: State<'_, Shared>,
    keep: u32,
) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let (url, user, pass) = webdav_settings(&c);
        if url.is_empty() {
            return Err("尚未配置 WebDAV 地址".into());
        }
        let keep = keep.min(500);
        let files = extras::webdav_list(&url, &user, &pass)?;
        let total = files.len();
        let targets = extras::plan_remote_cleanup(&files, keep);
        let mut removed: Vec<String> = Vec::new();
        let mut failed: Vec<serde_json::Value> = Vec::new();
        for name in targets {
            match extras::webdav_delete(&url, &user, &pass, &name) {
                Ok(_) => removed.push(name),
                Err(e) => failed.push(serde_json::json!({"name": name, "error": e})),
            }
        }
        c.audit("webdav-cleanup", &format!("keep {keep}, removed {}", removed.len()));
        Ok(serde_json::json!({
            "ok": true,
            "total": total,
            "removed": removed,
            "failed": failed
        }))
    })
    .await
    .map_err(|e| format!("WebDAV 清理失败: {e}"))?
}

#[tauri::command]
async fn s3_cleanup_remote(
    shared: State<'_, Shared>,
    keep: u32,
) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let cfg = s3_settings(&c);
        cfg.validate()?;
        let keep = keep.min(500);
        let files = extras::s3_list(&cfg)?;
        let total = files.len();
        let targets = extras::plan_remote_cleanup(&files, keep);
        let mut removed: Vec<String> = Vec::new();
        let mut failed: Vec<serde_json::Value> = Vec::new();
        for name in targets {
            let key = cfg.object_key(&name);
            match extras::s3_delete(&cfg, &key) {
                Ok(_) => removed.push(name),
                Err(e) => failed.push(serde_json::json!({"name": name, "error": e})),
            }
        }
        c.audit("s3-cleanup", &format!("keep {keep}, removed {}", removed.len()));
        Ok(serde_json::json!({
            "ok": true,
            "total": total,
            "removed": removed,
            "failed": failed
        }))
    })
    .await
    .map_err(|e| format!("S3 清理失败: {e}"))?
}

fn webdav_settings(c: &Core) -> (String, String, String) {
    let pass = if c.config.webdav_password_enc.is_empty() {
        String::new()
    } else {
        vault::unprotect_text(&c.config.webdav_password_enc).unwrap_or_default()
    };
    (c.config.webdav_url.clone(), c.config.webdav_username.clone(), pass)
}


#[tauri::command]
async fn s3_test(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let cfg = s3_settings(&c);
        cfg.validate()?;
        let key = cfg.object_key("twofa-s3-test.txt");
        let status = extras::s3_put(&cfg, &key, b"TwoFA s3 test")?;
        Ok(serde_json::json!({"ok": true, "status": status, "key": key}))
    })
    .await
    .map_err(|e| format!("S3 测试失败: {e}"))?
}

fn s3_upload_core(c: &mut Core) -> Result<serde_json::Value, String> {
    if c.session.is_none() { return Err("保险库已锁定".into()); }
    if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
    let result = (|| -> Result<serde_json::Value, String> {
        let cfg = s3_settings(c);
        cfg.validate()?;
        let bytes = std::fs::read(&c.vault_path).map_err(|e| format!("读取保险库失败: {e}"))?;
        let name = format!("twofa-{}.2fa", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let latest_key = cfg.object_key("twofa-latest.2fa");
        let snap_key = cfg.object_key(&name);
        let status = extras::s3_put(&cfg, &latest_key, &bytes)?;
        let status2 = extras::s3_put(&cfg, &snap_key, &bytes)?;
        Ok(serde_json::json!({"ok": true, "latestStatus": status, "snapshotStatus": status2, "file": name, "size": bytes.len()}))
    })();
    match &result {
        Ok(res) => {
            c.config.s3_retry_at = 0;
            c.config.s3_retry_attempts = 0;
            c.config.s3_last_error.clear();
            c.config.s3_last_upload_at = vault::now_ts();
            let _ = c.save_config();
            if let Some(name) = res.get("file").and_then(|v| v.as_str()) {
                c.audit("s3-backup", name);
            }
        }
        Err(e) => {
            let now = vault::now_ts();
            let delay = extras::remote_backoff_secs(c.config.s3_retry_attempts);
            c.config.s3_retry_attempts = c.config.s3_retry_attempts.saturating_add(1);
            c.config.s3_retry_at = now + delay;
            c.config.s3_last_error = e.clone();
            let _ = c.save_config();
            c.audit("s3-backup-failed", e);
        }
    }
    result
}

#[tauri::command]
async fn s3_backup_now(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        s3_upload_core(&mut c)
    })
    .await
    .map_err(|e| format!("S3 上传失败: {e}"))?
}

#[tauri::command]
async fn s3_list_snapshots(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let cfg = s3_settings(&c);
        cfg.validate()?;
        let files = extras::s3_list(&cfg)?;
        Ok(serde_json::json!({"ok": true, "files": files}))
    })
    .await
    .map_err(|e| format!("S3 列目录失败: {e}"))?
}

#[tauri::command]
async fn s3_download_latest(
    shared: State<'_, Shared>,
    name: Option<String>,
) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let c = core(&shared)?;
        if c.is_decoy_active() { return Err("诱饵保险库模式下不允许异地备份".into()); }
        let cfg = s3_settings(&c);
        cfg.validate()?;
        let fname = name.unwrap_or_else(|| "twofa-latest.2fa".to_string());
        extras::validate_webdav_name(&fname)?;
        let key = cfg.object_key(&fname);
        let bytes = extras::s3_get(&cfg, &key, 64 * 1024 * 1024)?;
        let dir = vault::backup_dir_for(&c.data_dir, &c.vault_id).join("s3");
        std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建 S3 缓存目录: {e}"))?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let stem = fname.trim_end_matches(".2fa");
        let path = dir.join(format!("{stem}-{stamp}.2fa"));
        vault::atomic_write(&path, &bytes)?;
        c.audit("s3-download", &format!("{fname} -> {}", path.display()));
        Ok(serde_json::json!({
            "ok": true,
            "name": fname,
            "path": path.display().to_string(),
            "size": bytes.len()
        }))
    })
    .await
    .map_err(|e| format!("S3 下载失败: {e}"))?
}

#[tauri::command]
async fn remote_auto_tick(shared: State<'_, Shared>) -> Result<serde_json::Value, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = core(&shared)?;
        if c.session.is_none() || c.is_decoy_active() {
            return Ok(serde_json::json!({"ran": []}));
        }
        let now = vault::now_ts();
        let mut ran: Vec<serde_json::Value> = Vec::new();
        if c.config.webdav_auto_backup
            && !c.config.webdav_url.is_empty()
            && c.config.webdav_retry_attempts > 0
            && c.config.webdav_retry_at > 0
            && now >= c.config.webdav_retry_at
        {
            match webdav_upload_core(&mut c) {
                Ok(res) => ran.push(serde_json::json!({"kind": "webdav", "ok": true, "file": res.get("file"), "size": res.get("size")})),
                Err(e) => ran.push(serde_json::json!({"kind": "webdav", "ok": false, "error": e})),
            }
        }
        if c.config.s3_auto_backup
            && !c.config.s3_endpoint.is_empty()
            && !c.config.s3_bucket.is_empty()
            && c.config.s3_retry_attempts > 0
            && c.config.s3_retry_at > 0
            && now >= c.config.s3_retry_at
        {
            match s3_upload_core(&mut c) {
                Ok(res) => ran.push(serde_json::json!({"kind": "s3", "ok": true, "file": res.get("file"), "size": res.get("size")})),
                Err(e) => ran.push(serde_json::json!({"kind": "s3", "ok": false, "error": e})),
            }
        }
        Ok(serde_json::json!({"ran": ran}))
    })
    .await
    .map_err(|e| format!("后台重试失败: {e}"))?
}

fn s3_settings(c: &Core) -> extras::S3Config {
    let secret = if c.config.s3_secret_enc.is_empty() {
        String::new()
    } else {
        vault::unprotect_text(&c.config.s3_secret_enc).unwrap_or_default()
    };
    extras::S3Config {
        endpoint: c.config.s3_endpoint.clone(),
        region: c.config.s3_region.clone(),
        bucket: c.config.s3_bucket.clone(),
        prefix: c.config.s3_prefix.clone(),
        access_key: c.config.s3_access_key.clone(),
        secret_key: secret,
        path_style: c.config.s3_path_style,
    }
}

fn main() {
    security::init_hardening();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            if let Some(path) = file_arg_from(&args) {
                if let Ok(mut g) = PENDING_OPEN_FILE.lock() {
                    *g = Some(path.clone());
                }
                let _ = app.emit("open-backup-file", path);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if window.label() == "main" && !desktop::QUITTING.load(Ordering::SeqCst) {
                        api.prevent_close();
                        if let Ok(w) = window.app_handle().get_webview_window("main").ok_or(()) {
                            desktop::save_window_state(&w);
                        }
                        desktop::hide_main_to_tray(window.app_handle());
                    } else if window.label() == "mini" {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                    if window.label() == "main" {
                        let now = vault::now_ts();
                        if now - LAST_WIN_SAVE.load(Ordering::Relaxed) >= 1 {
                            LAST_WIN_SAVE.store(now, Ordering::Relaxed);
                            if let Ok(w) = window.app_handle().get_webview_window("main").ok_or(()) {
                                desktop::save_window_state(&w);
                            }
                        }
                    }
                }
                _ => {}
            }
        })
        .setup(|app| {
            let launch_args: Vec<String> = std::env::args().collect();
            if let Some(path) = file_arg_from(&launch_args) {
                if let Ok(mut g) = PENDING_OPEN_FILE.lock() {
                    *g = Some(path);
                }
            }
            let data_dir = resolve_data_dir(app)?;
            std::fs::create_dir_all(&data_dir)
                .map_err(|e| format!("无法创建数据目录 {}: {e}", data_dir.display()))?;
            diag::init(&data_dir);
            let core_state = Core::new(data_dir);
            if core_state.crash_recovered {
                diag::log("WARN", "检测到上次异常退出（崩溃恢复）");
            }
            let shared: Shared = Arc::new(Mutex::new(core_state));
            app.manage(shared.clone());
            app.manage(steam::SteamState::default());
            desktop::create_mini_window(app.handle());

            if let Err(e) = desktop::setup_tray(app.handle()) {
                eprintln!("托盘初始化失败: {e}");
                diag::log("WARN", &format!("托盘初始化失败: {e}"));
            }
            desktop::register_hotkeys(app.handle().clone());
            desktop::apply_window_settings(app.handle());
            {
                let locked = core(&shared).map(|c| c.session.is_none()).unwrap_or(true);
                desktop::update_tray_state(app.handle(), locked);
            }
            net::spawn_servers(shared.clone(), app.handle().clone());
            desktop::spawn_auto_lock_watcher(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            setup_vault,
            unlock_vault,
            unlock_recovery,
            unlock_hello,
            lock_vault,
            touch,
            get_password_hint,
            set_password_hint,
            hello_available,
            enable_hello,
            disable_hello,
            enable_recovery,
            disable_recovery,
            get_codes,
            preview_code,
            get_account,
            save_account,
            delete_account,
            restore_trash,
            purge_trash,
            list_trash,
            mark_used,
            increment_hotp,
            reorder_accounts,
            bulk_accounts,
            duplicate_secrets,
            import_from_clipboard,
            import_from_image_dialog,
            parse_imports_from_text,
            parse_imports_from_clipboard,
            clipboard_import_hint,
            clipboard_share_text,
            clipboard_steam_challenge,
            steam_challenge_from_clipboard,
            steam_challenge_from_image_dialog,
            parse_imports_from_image_dialog,
            decode_qr_frame,
            parse_dropped_path,
            import_accounts,
            import_accounts_ex,
            copy_text,
            get_export_uris,
            build_migration_qr,
            export_csv_dialog,
            export_json_dialog,
            export_subset_dialog,
            backup_now,
            export_backup,
            pick_backup_file,
            restore_backup,
            restore_backup_ex,
            pick_backup_dir,
            add_backup_dir,
            remove_backup_dir,
            get_backup_health,
            list_snapshots,
            restore_snapshot,
            diff_snapshot,
            verify_backups,
            scan_external,
            merge_external,
            mark_drill_done,
            list_vaults,
            create_decoy_vault,
            create_vault,
            switch_vault,
            rename_vault,
            delete_vault,
            open_dir,
            open_url,
            update_config,
            update_settings,
            change_password,
            regenerate_api_token,
            regenerate_api_read_token,
            regenerate_lan_code,
            get_lan_info,
            export_lan_cert,
            list_lan_sessions,
            take_pending_open_file,
            move_account_to_vault,
            respond_lan_pair,
            revoke_lan_session,
            revoke_all_lan_sessions,
            get_audit_log,
            clear_audit_log,
            get_diag_info,
            get_logs,
            open_mini_window,
            show_main_window,
            check_time_skew,
            check_update,
            steam::steam_login_begin,
            steam::steam_login_submit_code,
            steam::steam_login_poll,
            steam::steam_login_retry_link,
            steam::steam_link_finalize,
            steam::steam_login_cancel,
            steam::steam_op_begin,
            steam::steam_op_remove,
            steam::steam_op_transfer_start,
            steam::steam_op_transfer_finish,
            steam::steam_op_approve,
            steam::steam_op_confirmations,
            steam::steam_op_confirmation,
            health_check,
            encrypt_share,
            decrypt_share,
            shamir_split,
            shamir_combine,
            download_update,
            install_update,
            export_interop_dialog,
            verify_audit_chain,
            export_audit_dialog,
            save_png_dialog,
            panic_wipe,
            verify_master_password,
            rotate_account_secret,
            account_timeline,
            preview_restore_backup,
            list_backup_accounts,
            restore_account_from_backup,
            restore_drill,
            preview_snapshot_cleanup,
            cleanup_snapshots_now,
            clean_temp_files,
            reset_window_position,
            generate_random_secret,
            webdav_test,
            webdav_backup_now,
            webdav_list_snapshots,
            webdav_download_latest,
            s3_test,
            s3_backup_now,
            s3_list_snapshots,
            s3_download_latest,
            webdav_cleanup_remote,
            s3_cleanup_remote,
            remote_auto_tick,
            increment_hotp_steps,
            undo_last_change,
        ])
        .run(tauri::generate_context!())
        .expect("启动 2FA 验证器失败");
}
