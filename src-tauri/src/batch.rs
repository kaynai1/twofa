//! 批量导入：解析文本/二维码里的多条 `otpauth://` 链接和
//! Google Authenticator 导出用的 `otpauth-migration://offline?data=...` 数据。

use crate::otpauth::{self, ParsedOtp};
use crate::totp;
use data_encoding::{BASE32_NOPAD, BASE64};
use std::collections::HashSet;

/// 严格的 URL 百分号解码（不把 '+' 当空格，避免破坏 Base64）。
fn percent_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(out)
}

/// 从任意文本中找出所有 otpauth / otpauth-migration 链接（按出现顺序）。
fn extract_links(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for pat in ["otpauth-migration://", "otpauth://"] {
        let mut from = 0;
        while let Some(rel) = lower[from..].find(pat) {
            let start = from + rel;
            let rest = &text[start..];
            let end_rel = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let raw = rest[..end_rel].trim_end_matches(|c: char| {
                matches!(c, '"' | '\'' | '>' | ')' | ']' | '}' | ',' | ';' | '。' | '，' | '；')
            });
            if !spans.iter().any(|(s, _)| *s == start) {
                spans.push((start, start + raw.len()));
            }
            from = start + pat.len();
        }
    }
    spans.sort_by_key(|s| s.0);
    spans
        .into_iter()
        .map(|(s, e)| text[s..e].to_string())
        .collect()
}

struct Pb<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Pb<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn eof(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let b = *self.data.get(self.pos).ok_or("迁移数据被截断")?;
            self.pos += 1;
            if shift >= 64 {
                return Err("迁移数据编码异常".into());
            }
            result |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
        }
    }

    fn bytes(&mut self) -> Result<&'a [u8], String> {
        let len = self.varint()? as usize;
        let end = self
            .pos
            .checked_add(len)
            .filter(|e| *e <= self.data.len())
            .ok_or("迁移数据被截断")?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, wire: u64) -> Result<(), String> {
        match wire {
            0 => {
                self.varint()?;
                Ok(())
            }
            1 => {
                self.pos += 8;
                if self.pos > self.data.len() {
                    Err("迁移数据被截断".into())
                } else {
                    Ok(())
                }
            }
            2 => {
                self.bytes()?;
                Ok(())
            }
            5 => {
                self.pos += 4;
                if self.pos > self.data.len() {
                    Err("迁移数据被截断".into())
                } else {
                    Ok(())
                }
            }
            _ => Err("不支持的迁移数据字段".into()),
        }
    }
}

/// 解析单条 OtpParameters 子消息（支持 HOTP，保留计数器）。
fn parse_otp_parameters(data: &[u8]) -> Result<ParsedOtp, String> {
    let mut pb = Pb::new(data);
    let mut secret_bytes: Vec<u8> = Vec::new();
    let mut name = String::new();
    let mut issuer = String::new();
    let mut algorithm_raw: u64 = 0;
    let mut digits_raw: u64 = 0;
    let mut otp_type: u64 = 0;
    let mut counter: u64 = 0;

    while !pb.eof() {
        let key = pb.varint()?;
        let field = key >> 3;
        let wire = key & 7;
        match (field, wire) {
            (1, 2) => secret_bytes = pb.bytes()?.to_vec(),
            (2, 2) => {
                name = String::from_utf8(pb.bytes()?.to_vec())
                    .map_err(|_| "账户名不是有效文本".to_string())?
            }
            (3, 2) => {
                issuer = String::from_utf8(pb.bytes()?.to_vec())
                    .map_err(|_| "发行方不是有效文本".to_string())?
            }
            (4, 0) => algorithm_raw = pb.varint()?,
            (5, 0) => digits_raw = pb.varint()?,
            (6, 0) => otp_type = pb.varint()?,
            (7, 0) => counter = pb.varint()?,
            (_, _) => pb.skip(wire)?,
        }
    }

    let algorithm = match algorithm_raw {
        0 | 1 => "SHA1",
        2 => "SHA256",
        3 => "SHA512",
        4 => return Err("不支持 MD5 算法".into()),
        _ => return Err("未知算法".into()),
    }
    .to_string();
    let digits = match digits_raw {
        0 | 1 => 6u32,
        2 => 8u32,
        _ => return Err("不支持的位数".into()),
    };
    let kind = match otp_type {
        1 => "hotp",
        0 | 2 => "totp",
        _ => return Err("不支持的验证类型".into()),
    }
    .to_string();
    if secret_bytes.is_empty() {
        return Err("密钥为空".into());
    }
    let secret = totp::normalize_secret(&BASE32_NOPAD.encode(&secret_bytes))?;

    let mut issuer = issuer.trim().to_string();
    let mut name = name.trim().to_string();
    if let Some((left, right)) = name.split_once(':') {
        let left = left.trim();
        if issuer.is_empty() {
            issuer = left.to_string();
            name = right.trim().to_string();
        } else if left.eq_ignore_ascii_case(&issuer) {
            name = right.trim().to_string();
        }
    }
    if issuer.is_empty() && name.is_empty() {
        name = "未命名".into();
    }

    Ok(ParsedOtp {
        issuer,
        name,
        secret,
        algorithm,
        digits,
        period: 30,
        otp_type: kind,
        counter,
        url: String::new(),
        note: String::new(),
        group: String::new(),
    })
}

fn otp_from_fields(
    issuer: &str,
    name: &str,
    secret_raw: &str,
    otp_type: &str,
    algorithm: &str,
    digits: u32,
    period: u32,
    counter: u64,
    url: &str,
    note: &str,
    group: &str,
) -> Result<ParsedOtp, String> {
    let secret_raw = secret_raw.trim();
    if secret_raw.to_ascii_lowercase().starts_with("otpauth://") {
        let mut p = otpauth::parse(secret_raw)?;
        if issuer.trim() != "" { p.issuer = issuer.trim().to_string(); }
        if name.trim() != "" { p.name = name.trim().to_string(); }
        if url.trim() != "" { p.url = url.trim().to_string(); }
        if note.trim() != "" { p.note = note.trim().to_string(); }
        if group.trim() != "" { p.group = group.trim().to_string(); }
        return Ok(p);
    }
    let secret = totp::normalize_secret(secret_raw)?;
    let kind = match otp_type.trim().to_ascii_lowercase().as_str() {
        "" | "totp" | "0" | "2" => "totp",
        "hotp" | "1" => "hotp",
        "steam" => "steam",
        other => return Err(format!("不支持的验证类型: {other}")),
    }
    .to_string();
    let mut algorithm = totp::normalize_algorithm(if kind == "steam" { "SHA1" } else { algorithm })?;
    let mut digits = digits;
    let mut period = period;
    if digits == 0 { digits = if kind == "steam" { 5 } else { 6 }; }
    if period == 0 { period = 30; }
    if kind == "steam" {
        algorithm = "SHA1".into();
        digits = 5;
        period = 30;
    }
    if !(1..=300).contains(&period) { return Err("周期需在 1–300 秒之间".into()); }
    if kind != "steam" && !(4..=10).contains(&digits) { return Err("位数需在 4–10 之间".into()); }
    let mut issuer = issuer.trim().to_string();
    let mut name = name.trim().to_string();
    if issuer.is_empty() && name.is_empty() {
        name = "未命名".into();
    }
    if issuer.is_empty() && kind == "steam" {
        issuer = "Steam".into();
    }
    Ok(ParsedOtp {
        issuer,
        name,
        secret,
        algorithm,
        digits,
        period,
        otp_type: kind,
        counter,
        url: url.trim().to_string(),
        note: note.trim().to_string(),
        group: group.trim().to_string(),
    })
}

fn parse_migration(uri: &str) -> Result<(Vec<ParsedOtp>, Vec<String>), String> {
    let (_, query) = uri.split_once('?').ok_or("迁移链接缺少 data 参数")?;
    let mut data_val: Option<&str> = None;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k.eq_ignore_ascii_case("data") {
            data_val = Some(v);
            break;
        }
    }
    let raw = data_val.ok_or("迁移链接缺少 data 参数")?;
    let decoded = percent_decode(raw).ok_or("迁移链接的 data 不是有效的 URL 编码")?;
    let text = String::from_utf8_lossy(&decoded);
    // Base64 兼容 URL-safe 变体，并补齐缺失的 '='
    let mut normalized: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    while normalized.len() % 4 != 0 {
        normalized.push('=');
    }
    let bytes = BASE64
        .decode(normalized.as_bytes())
        .map_err(|_| "迁移数据不是有效的 Base64".to_string())?;

    let mut pb = Pb::new(&bytes);
    let mut items: Vec<ParsedOtp> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    while !pb.eof() {
        let key = pb.varint()?;
        let field = key >> 3;
        let wire = key & 7;
        if field == 1 && wire == 2 {
            let sub = pb.bytes()?;
            match parse_otp_parameters(sub) {
                Ok(item) => items.push(item),
                Err(e) => warnings.push(format!("已跳过 1 个账户：{e}")),
            }
        } else {
            pb.skip(wire)?;
        }
    }
    if items.is_empty() && warnings.is_empty() {
        warnings.push("迁移二维码里没有账户".into());
    }
    Ok((items, warnings))
}

fn jstr(v: &serde_json::Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
    }
    String::new()
}
fn jnum(v: &serde_json::Value, keys: &[&str]) -> u64 {
    for k in keys {
        if let Some(n) = v.get(*k).and_then(|x| x.as_u64()) {
            return n;
        }
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            if let Ok(n) = s.trim().parse::<u64>() { return n; }
        }
    }
    0
}

fn parse_json_accounts(text: &str) -> Option<(Vec<ParsedOtp>, Vec<String>)> {
    let val: serde_json::Value = serde_json::from_str(text).ok()?;
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    fn push_item(items: &mut Vec<ParsedOtp>, warnings: &mut Vec<String>, r: Result<ParsedOtp, String>) {
        match r {
            Ok(p) => items.push(p),
            Err(e) => warnings.push(format!("已跳过 1 个账户：{e}")),
        }
    }

    // Google Authenticator 有时会以 JSON 包裹 otpauth 链接
    if let Some(uris) = val.get("otpauth").and_then(|v| v.as_array()) {
        for u in uris {
            if let Some(s) = u.as_str() {
                let (ps, ws) = parse_text_links(s);
                items.extend(ps);
                warnings.extend(ws);
            }
        }
        return Some((items, warnings));
    }
    // Aegis
    let aegis_entries = val
        .get("db").and_then(|d| d.get("entries"))
        .or_else(|| val.get("entries"))
        .and_then(|e| e.as_array());
    if let Some(entries) = aegis_entries {
        for e in entries {
            let typ = jstr(e, &["type"]);
            if !typ.is_empty() && typ != "totp" && typ != "hotp" && typ != "steam" {
                warnings.push("已跳过 1 个不支持的条目类型".into());
                continue;
            }
            let info = e.get("info").unwrap_or(e);
            let secret = jstr(info, &["secret"]);
            if secret.is_empty() { warnings.push("已跳过 1 个缺少密钥的账户".into()); continue; }
            push_item(&mut items, &mut warnings, otp_from_fields(
                &jstr(e, &["issuer", "issuerName"]),
                &jstr(e, &["name", "label", "account"]),
                &secret,
                if typ.is_empty() { "totp" } else { &typ },
                &jstr(info, &["algo", "algorithm"]),
                jnum(info, &["digits"]) as u32,
                jnum(info, &["period"]) as u32,
                jnum(info, &["counter"]) as u64,
                &jstr(info, &["url"]),
                &jstr(info, &["note"]),
                &jstr(e, &["group"]),
            ));
        }
        return Some((dedup_wrap(items, warnings)));
    }
    // 2FAS
    if let Some(services) = val.get("services").and_then(|v| v.as_array()) {
        for s in services {
            if let Some(t) = s.get("type").and_then(|v| v.as_str()) {
                if t.eq_ignore_ascii_case("file") { continue; }
            }
            let otp = s.get("otp").unwrap_or(s);
            let secret = jstr(s, &["secret"]).to_string();
            let secret = if secret.is_empty() { jstr(otp, &["secret"]) } else { secret };
            if secret.is_empty() { warnings.push("已跳过 1 个缺少密钥的账户".into()); continue; }
            let issuer = {
                let v = jstr(otp, &["issuer"]);
                if v.is_empty() { jstr(s, &["issuer"]) } else { v }
            };
            let name = {
                let v = jstr(otp, &["account"]);
                if v.is_empty() { jstr(s, &["name", "label"]) } else { v }
            };
            let typ = jstr(s, &["tokenType", "otpType", "type"]);
            push_item(&mut items, &mut warnings, otp_from_fields(
                &issuer,
                &name,
                &secret,
                if typ == "hotp" || typ == "1" { "hotp" } else { "totp" },
                &jstr(otp, &["algorithm", "algo"]),
                jnum(otp, &["digits"]) as u32,
                jnum(otp, &["period"]) as u32,
                jnum(otp, &["counter"]) as u64,
                "", "", "",
            ));
        }
        return Some((dedup_wrap(items, warnings)));
    }
    // Bitwarden
    if let Some(list) = val.get("items").and_then(|v| v.as_array()) {
        for it in list {
            if jnum(it, &["type"]) != 1 { continue; }
            let login = it.get("login");
            let totp = login.map(|l| jstr(l, &["totp"])).unwrap_or_default();
            if totp.trim().is_empty() { continue; }
            let user = login.map(|l| jstr(l, &["username"])).unwrap_or_default();
            let name = jstr(it, &["name"]);
            push_item(&mut items, &mut warnings, otp_from_fields(
                &name, &user, &totp, "", "", 0, 0, 0, &jstr(it, &["notes"]), "", "",
            ));
        }
        if !items.is_empty() || !warnings.is_empty() {
            return Some((dedup_wrap(items, warnings)));
        }
        warnings.push("Bitwarden JSON 里没有找到带 TOTP 的登录项".into());
        return Some((items, warnings));
    }
    // 通用 accounts / 顶层数组
    let generic = val
        .get("accounts").and_then(|v| v.as_array())
        .or_else(|| val.as_array());
    if let Some(list) = generic {
        for e in list {
            let secret = jstr(e, &["secret", "key"]);
            if secret.is_empty() { warnings.push("已跳过 1 个缺少密钥的账户".into()); continue; }
            push_item(&mut items, &mut warnings, otp_from_fields(
                &jstr(e, &["issuer", "service", "website"]),
                &jstr(e, &["name", "account", "username", "label"]),
                &secret,
                &jstr(e, &["otpType", "type", "kind"]),
                &jstr(e, &["algorithm", "algo"]),
                jnum(e, &["digits"]) as u32,
                jnum(e, &["period"]) as u32,
                jnum(e, &["counter"]) as u64,
                &jstr(e, &["url", "website"]),
                &jstr(e, &["note", "notes"]),
                &jstr(e, &["group", "folder"]),
            ));
        }
        return Some((dedup_wrap(items, warnings)));
    }
    if val.get("db").is_some() || val.get("header").is_some() {
        warnings.push("这看起来是加密的 Aegis 导出文件，请先在 Aegis 中导出未加密 JSON".into());
        return Some((items, warnings));
    }
    None
}

fn detect_csv_delimiter(text: &str) -> Option<char> {
    let first = text.lines().next()?;
    let mut counts = [0usize; 3];
    let delims = [',', ';', '\t'];
    let mut in_q = false;
    for c in first.chars() {
        if c == '"' {
            in_q = !in_q;
        } else if !in_q {
            for (i, d) in delims.iter().enumerate() {
                if c == *d {
                    counts[i] += 1;
                }
            }
        }
    }
    let (idx, max) = counts
        .iter()
        .enumerate()
        .max_by_key(|(_, n)| **n)
        .map(|(i, n)| (i, *n))?;
    if max == 0 {
        None
    } else {
        Some(delims[idx])
    }
}

/// 支持引号、转义双引号与引号内换行的 CSV / TSV 解析。
fn parse_csv_rows(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_q {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_q = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_q = true;
        } else if c == delim {
            row.push(std::mem::take(&mut cur));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cur));
            if row.iter().any(|cell| !cell.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        if row.iter().any(|cell| !cell.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}

fn parse_csv_accounts(text: &str) -> Option<(Vec<ParsedOtp>, Vec<String>)> {
    let delim = detect_csv_delimiter(text)?;
    let rows = parse_csv_rows(text, delim);
    if rows.len() < 2 { return None; }
    let headers: Vec<String> = rows[0]
        .iter()
        .map(|h| h.trim().trim_start_matches('\u{feff}').to_ascii_lowercase())
        .collect();
    let find = |names: &[&str]| {
        for n in names {
            if let Some(i) = headers.iter().position(|h| h == n) {
                return Some(i);
            }
        }
        for n in names {
            if let Some(i) = headers.iter().position(|h| h.contains(n)) {
                return Some(i);
            }
        }
        None
    };
    let i_secret = find(&[
        "secret", "totp", "login_totp", "otpauth", "otp", "2fa",
        "one-time", "one_time", "onetime", "key", "密钥",
    ])?;
    let i_issuer = find(&["issuer", "service", "发行方", "title", "name", "网站", "website"]);
    let i_name = find(&["login_username", "username", "account", "账户", "label", "name"]);
    let i_algo = find(&["algorithm", "algo", "算法"]);
    let i_digits = find(&["digits", "位数"]);
    let i_period = find(&["period", "周期"]);
    let i_type = find(&["type", "otp_type", "类型"]);
    let i_counter = find(&["counter", "计数器"]);
    let i_url = find(&["url", "网址", "website", "login_uri", "uri"]);
    let i_note = find(&["note", "notes", "备注", "extra"]);
    let i_group = find(&["group", "grouping", "folder", "tags", "分组"]);

    let mut items = Vec::new();
    let mut warnings = Vec::new();
    let mut skipped = 0;
    for cols in rows.iter().skip(1) {
        let get = |idx: Option<usize>| idx.and_then(|i| cols.get(i)).map(|s| s.trim()).unwrap_or("");
        let secret = get(Some(i_secret));
        if secret.is_empty() { skipped += 1; continue; }
        let mut issuer = get(i_issuer).to_string();
        let mut name = get(i_name).to_string();
        if i_issuer == i_name && i_issuer.is_some() {
            let old = issuer.clone();
            if let Some((a, b)) = old.split_once(':') {
                issuer = a.trim().to_string();
                name = b.trim().to_string();
            }
        }
        let algo = if get(i_algo).is_empty() { "SHA1" } else { get(i_algo) };
        let digits: u32 = get(i_digits).parse().unwrap_or(0);
        let period: u32 = get(i_period).parse().unwrap_or(0);
        let counter: u64 = get(i_counter).parse().unwrap_or(0);
        match otp_from_fields(
            &issuer, &name, secret, get(i_type), algo, digits, period, counter,
            get(i_url), get(i_note), get(i_group),
        ) {
            Ok(p) => items.push(p),
            Err(_) => skipped += 1,
        }
    }
    if skipped > 0 { warnings.push(format!("已跳过 {skipped} 行无法识别的数据")); }
    if items.is_empty() && warnings.is_empty() {
        warnings.push("CSV 里没有找到可导入的账户".into());
    }
    Some((dedup_wrap(items, warnings)))
}

fn dedup_wrap(mut items: Vec<ParsedOtp>, warnings: Vec<String>) -> (Vec<ParsedOtp>, Vec<String>) {
    dedup(&mut items);
    (items, warnings)
}

fn dedup(items: &mut Vec<ParsedOtp>) {
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    items.retain(|p| {
        seen.insert((
            p.issuer.to_lowercase(),
            p.name.to_lowercase(),
            p.secret.clone(),
        ))
    });
}

fn parse_text_links(text: &str) -> (Vec<ParsedOtp>, Vec<String>) {
    let links = extract_links(text);
    let mut out: Vec<ParsedOtp> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if links.is_empty() {
        return (out, warnings);
    }
    for link in links {
        if link.to_ascii_lowercase().starts_with("otpauth-migration://") {
            match parse_migration(&link) {
                Ok((items, warns)) => {
                    out.extend(items);
                    warnings.extend(warns);
                }
                Err(e) => warnings.push(format!("迁移链接解析失败：{e}")),
            }
        } else {
            match otpauth::parse(&link) {
                Ok(p) => out.push(p),
                Err(e) => warnings.push(format!("已跳过一条链接：{e}")),
            }
        }
    }
    dedup(&mut out);
    (out, warnings)
}

/// 解析任意文本：可包含多条 `otpauth://` 链接、`otpauth-migration://` 链接，
/// 或 Aegis / 2FAS / Bitwarden / 通用 JSON、CSV 导出文本。
/// 返回 (解析出的账户, 跳过的警告)。
pub fn parse_text(text: &str) -> (Vec<ParsedOtp>, Vec<String>) {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Some(res) = parse_json_accounts(trimmed) {
            return res;
        }
    }
    // 首行像 CSV 表头且能解析出账户时优先按 CSV 处理（单元格里可能是 otpauth:// 链接，需保留其它列）
    let lower = trimmed.to_ascii_lowercase();
    let first_line = trimmed.lines().next().unwrap_or("").to_ascii_lowercase();
    if detect_csv_delimiter(trimmed).is_some() && !first_line.contains("otpauth://") {
        if let Some(res) = parse_csv_accounts(trimmed) {
            if !res.0.is_empty()
                || (!lower.contains("otpauth://") && !lower.contains("otpauth-migration://"))
            {
                return res;
            }
        }
    }
    // 其余情况按链接解析；没有找到链接时再尝试 CSV 或给出提示
    if !lower.contains("otpauth://") && !lower.contains("otpauth-migration://") {
        return (
            Vec::new(),
            vec!["没有找到 otpauth:// 链接或可识别的 JSON / CSV 导出数据。".into()],
        );
    }
    let (items, warnings) = parse_text_links(trimmed);
    if items.is_empty() && warnings.iter().all(|w| w.contains("已跳过")) {
        if let Some(res) = parse_csv_accounts(trimmed) {
            if !res.0.is_empty() { return res; }
        }
    }
    (items, warnings)
}

fn pct_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// 把账户编码为 otpauth:// 链接（用于每账户二维码导出）。
pub fn build_otpauth_uri(a: &crate::vault::Account) -> String {
    let kind = match a.otp_type.as_str() {
        "hotp" => "hotp",
        "steam" => "steam",
        _ => "totp",
    };
    let label = if a.issuer.is_empty() {
        a.name.clone()
    } else if a.name.is_empty() {
        a.issuer.clone()
    } else {
        format!("{}:{}", a.issuer, a.name)
    };
    let mut q = vec![format!("secret={}", pct_encode(&a.secret))];
    if !a.issuer.is_empty() {
        q.push(format!("issuer={}", pct_encode(&a.issuer)));
    }
    if kind == "hotp" {
        q.push("algorithm=".to_string() + &a.algorithm);
        q.push(format!("digits={}", a.digits));
        q.push(format!("counter={}", a.counter));
    } else if kind == "totp" {
        q.push("algorithm=".to_string() + &a.algorithm);
        q.push(format!("digits={}", a.digits));
        q.push(format!("period={}", a.period));
    }
    if !a.url.is_empty() { q.push(format!("url={}", pct_encode(&a.url))); }
    if !a.note.is_empty() { q.push(format!("note={}", pct_encode(&a.note))); }
    if !a.group.is_empty() { q.push(format!("group={}", pct_encode(&a.group))); }
    format!("otpauth://{}/{}?{}", kind, pct_encode(&label), q.join("&"))
}

fn pb_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 { b |= 0x80; }
        out.push(b);
        if v == 0 { break; }
    }
}

fn pb_bytes_field(out: &mut Vec<u8>, field: u64, data: &[u8]) {
    pb_varint(out, (field << 3) | 2);
    pb_varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

fn pb_varint_field(out: &mut Vec<u8>, field: u64, v: u64) {
    pb_varint(out, (field << 3) | 0);
    pb_varint(out, v);
}

/// 生成 Google Authenticator 兼容的批量迁移二维码链接（仅支持 6/8 位 TOTP/HOTP）。
pub fn build_migration_uri(accounts: &[crate::vault::Account]) -> String {
    let mut payload = Vec::new();
    for a in accounts {
        let Ok(secret_bytes) = crate::totp::decode_secret(&a.secret) else { continue };
        let digits_enum: u64 = if a.digits == 8 { 2 } else { 1 };
        let algo_enum: u64 = match a.algorithm.as_str() {
            "SHA256" => 2,
            "SHA512" => 3,
            _ => 1,
        };
        let otp_type: u64 = if a.otp_type == "hotp" { 1 } else { 2 };
        let mut sub = Vec::new();
        pb_bytes_field(&mut sub, 1, &secret_bytes);
        pb_bytes_field(&mut sub, 2, a.name.as_bytes());
        if !a.issuer.is_empty() {
            pb_bytes_field(&mut sub, 3, a.issuer.as_bytes());
        }
        pb_varint_field(&mut sub, 4, algo_enum);
        pb_varint_field(&mut sub, 5, digits_enum);
        pb_varint_field(&mut sub, 6, otp_type);
        if otp_type == 1 {
            pb_varint_field(&mut sub, 7, a.counter);
        }
        pb_bytes_field(&mut payload, 1, &sub);
    }
    pb_varint_field(&mut payload, 2, 1);
    pb_varint_field(&mut payload, 3, 1);
    pb_varint_field(&mut payload, 4, 0);
    pb_varint_field(&mut payload, 5, 1);
    let encoded = data_encoding::BASE64.encode(&payload);
    format!(
        "otpauth-migration://offline?data={}",
        pct_encode(&encoded)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
        out
    }

    fn field_bytes(num: u32, data: &[u8]) -> Vec<u8> {
        let mut out = varint(((num as u64) << 3) | 2);
        out.extend(varint(data.len() as u64));
        out.extend_from_slice(data);
        out
    }

    fn field_varint(num: u32, v: u64) -> Vec<u8> {
        let mut out = varint((num as u64) << 3);
        out.extend(varint(v));
        out
    }

    fn otp_params(
        secret: &[u8],
        name: &str,
        issuer: &str,
        algo: u64,
        digits: u64,
        otp_type: u64,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(field_bytes(1, secret));
        out.extend(field_bytes(2, name.as_bytes()));
        out.extend(field_bytes(3, issuer.as_bytes()));
        out.extend(field_varint(4, algo));
        out.extend(field_varint(5, digits));
        out.extend(field_varint(6, otp_type));
        out
    }

    fn encode_query(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(b as char)
                }
                other => out.push_str(&format!("%{other:02X}")),
            }
        }
        out
    }

    fn migration_uri(params: &[Vec<u8>]) -> String {
        let mut payload = Vec::new();
        for p in params {
            payload.extend(field_bytes(1, p));
        }
        payload.extend(field_varint(2, 1));
        format!(
            "otpauth-migration://offline?data={}",
            encode_query(&BASE64.encode(&payload))
        )
    }

    #[test]
    fn parses_migration_payload() {
        let secret = b"12345678901234567890";
        let p = otp_params(secret, "GitHub:alice", "GitHub", 1, 1, 2);
        let uri = migration_uri(&[p]);
        let (items, warnings) = parse_text(&uri);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(items.len(), 1);
        let a = &items[0];
        assert_eq!(a.issuer, "GitHub");
        assert_eq!(a.name, "alice");
        assert_eq!(a.secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(a.algorithm, "SHA1");
        assert_eq!((a.digits, a.period), (6, 30));
    }

    #[test]
    fn parses_mixed_text_links_and_migration() {
        let migration = migration_uri(&[
            otp_params(b"12345678901234567890", "Acme:bob", "Acme", 2, 2, 2),
            otp_params(b"12345678901234567890", "Example:carol", "", 3, 1, 2),
        ]);
        let text = format!(
            "第一条 otpauth://totp/Example%20Co:dave%40example.com?secret=jbswy3dpehpk3pxp&issuer=Example%20Co\n第二条 {migration}\n以及 otpauth://totp/Other:eve?secret=GEZDGNBVGY3TQOJQ"
        );
        let (items, warnings) = parse_text(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(items.len(), 4);
        assert_eq!((items[0].issuer.as_str(), items[0].name.as_str()), ("Example Co", "dave@example.com"));
        assert_eq!((items[1].issuer.as_str(), items[1].name.as_str()), ("Acme", "bob"));
        assert_eq!(items[1].algorithm, "SHA256");
        assert_eq!(items[1].digits, 8);
        assert_eq!((items[2].issuer.as_str(), items[2].name.as_str()), ("Example", "carol"));
        assert_eq!(items[2].algorithm, "SHA512");
        assert_eq!((items[3].issuer.as_str(), items[3].name.as_str()), ("Other", "eve"));
    }

    #[test]
    fn skips_hotp_and_dedups() {
        let migration = migration_uri(&[
            otp_params(b"12345678901234567890", "TOTP:keep", "TOTP", 1, 1, 2),
            otp_params(b"12345678901234567890", "HOTP:keep", "HOTP", 1, 1, 1),
        ]);
        let text = format!(
            "{migration}\n\"otpauth://totp/TOTP:keep?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ\","
        );
        let (items, warnings) = parse_text(&text);
        assert_eq!(items.len(), 2, "重复账户应去重，HOTP 应保留");
        assert_eq!(items[0].otp_type, "totp");
        assert_eq!(items[1].otp_type, "hotp");
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn parses_aegis_2fas_bitwarden_and_csv() {
        let aegis = r#"{"db":{"entries":[{"type":"totp","name":"alice","issuer":"GitHub","info":{"secret":"JBSWY3DPEHPK3PXP","algo":"SHA1","digits":6,"period":30}}]}}"#;
        let (items, warns) = parse_text(aegis);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].issuer, "GitHub");

        let twosas = r#"{"services":[{"name":"Acme","secret":"GEZDGNBVGY3TQOJQ","otp":{"account":"bob","issuer":"Acme","digits":6,"period":30,"algorithm":"SHA1"}}]}"#;
        let (items, warns) = parse_text(twosas);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].name, "bob");

        let bw = r#"{"items":[{"type":1,"name":"Example","login":{"username":"carol","totp":"JBSWY3DPEHPK3PXP"}}]}"#;
        let (items, warns) = parse_text(bw);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].name, "carol");

        let csv = "issuer,name,secret,algorithm,digits,period\nGitHub,dave,JBSWY3DPEHPK3PXP,SHA1,6,30\n";
        let (items, warns) = parse_text(csv);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].issuer, "GitHub");
    }

    #[test]
    fn parses_lastpass_1password_bitwarden_csv_and_multiline() {
        let lastpass = "url,username,password,totp,extra,name,grouping,fav\nhttps://github.com,dave,pw,JBSWY3DPEHPK3PXP,my note,GitHub,Work,0\n";
        let (items, warns) = parse_text(lastpass);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].issuer, "GitHub");
        assert_eq!(items[0].name, "dave");
        assert_eq!(items[0].note, "my note");
        assert_eq!(items[0].group, "Work");
        assert_eq!(items[0].secret, "JBSWY3DPEHPK3PXP");

        let onepw = "Title,Website,Username,Password,OTPAuth,Notes,Tags\nGitHub,https://github.com,alice,pw,otpauth://totp/GitHub:alice?secret=GEZDGNBVGY3TQOJQ&issuer=GitHub,,dev\n";
        let (items, warns) = parse_text(onepw);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].issuer, "GitHub");
        assert_eq!(items[0].name, "alice");
        assert_eq!(items[0].secret, "GEZDGNBVGY3TQOJQ");
        assert_eq!(items[0].url, "https://github.com");
        assert_eq!(items[0].group, "dev");

        let bw = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nWork,0,1,GitHub,note,,0,https://github.com,bob,pw,JBSWY3DPEHPK3PXP\n";
        let (items, warns) = parse_text(bw);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].issuer, "GitHub");
        assert_eq!(items[0].name, "bob");
        assert_eq!(items[0].url, "https://github.com");
        assert_eq!(items[0].note, "note");
        assert_eq!(items[0].group, "Work");

        let multi = "issuer;name;secret;note\nGitHub;carol;JBSWY3DPEHPK3PXP;\"line1\nline2\"\n";
        let (items, warns) = parse_text(multi);
        assert_eq!(items.len(), 1, "{warns:?}");
        assert_eq!(items[0].note, "line1\nline2");
    }

    #[test]
    fn empty_or_invalid_input_reports_warning() {
        let (items, warnings) = parse_text("hello world");
        assert!(items.is_empty());
        assert!(!warnings.is_empty());
        let (items, warnings) = parse_text("otpauth://totp/x?secret=");
        assert!(items.is_empty());
        assert!(warnings[0].contains("跳过"));
    }
}
