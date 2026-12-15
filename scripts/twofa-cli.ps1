<#
.SYNOPSIS
  从本机 TwoFA 的本地 API 读取动态验证码或执行管理操作。

.DESCRIPTION
  需要先在 TwoFA「安全 → 本地 API 与局域网」中启用本地 API 并复制令牌。
  令牌可用 -Token 传入，或设置环境变量 TWOFA_TOKEN，或用 -SaveToken 通过 Windows DPAPI
  加密保存到 %APPDATA%\com.twofa.app\cli-token.dpapi（仅当前 Windows 账户可解密）。
  请求通过 Authorization: Bearer <token> 发送（不再接受 URL 查询参数）。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\twofa-cli.ps1 -Token <令牌> -SaveToken

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\twofa-cli.ps1 -ForgetToken
  只读令牌可用于 codes / status / version；lock / backup-now / vaults 需要管理令牌。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\twofa-cli.ps1 -Query GitHub -Copy

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\twofa-cli.ps1 -Query "group:工作 type:totp" -Json

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\twofa-cli.ps1 -Action status

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\twofa-cli.ps1 -Action backup-now
#>
param(
  [ValidateSet('codes', 'status', 'version', 'lock', 'backup-now', 'vaults')]
  [string]$Action = 'codes',
  [string]$Query = '',
  [string]$Token = '',
  [string]$BaseUrl = '',
  [int]$Port = 17632,
  [switch]$Copy,
  [switch]$Json,
  [switch]$List,
  [switch]$SaveToken,
  [switch]$ForgetToken
)

$ErrorActionPreference = 'Stop'

$dataDir = Join-Path $env:APPDATA 'com.twofa.app'
$dpapiFile = Join-Path $dataDir 'cli-token.dpapi'
$tokenFile = Join-Path $dataDir 'cli-token.txt'

function Protect-Token([string]$plain) {
  Add-Type -AssemblyName System.Security
  $bytes = [Text.Encoding]::UTF8.GetBytes($plain)
  $enc = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
  return 'DPAPI1:' + [Convert]::ToBase64String($enc)
}

function Unprotect-Token([string]$stored) {
  if (-not $stored.StartsWith('DPAPI1:')) { return $stored }
  Add-Type -AssemblyName System.Security
  $enc = [Convert]::FromBase64String($stored.Substring(7))
  $bytes = [Security.Cryptography.ProtectedData]::Unprotect($enc, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
  return [Text.Encoding]::UTF8.GetString($bytes)
}

if ($ForgetToken) {
  foreach ($f in @($dpapiFile, $tokenFile)) {
    if (Test-Path $f) {
      Remove-Item -Force -Path $f
      Write-Output "已删除 $f"
    }
  }
  Write-Output '已清除本机保存的 API 令牌。'
  exit 0
}

if (-not $Token) { $Token = $env:TWOFA_TOKEN }
if ($SaveToken) {
  if (-not $Token) {
    Write-Error '保存令牌需要同时传入 -Token <令牌>（或先设置环境变量 TWOFA_TOKEN）。'
    exit 1
  }
  if (-not (Test-Path $dataDir)) { New-Item -ItemType Directory -Force -Path $dataDir | Out-Null }
  $stored = Protect-Token $Token.Trim()
  Set-Content -Path $dpapiFile -Value $stored -NoNewline -Encoding ASCII
  if (Test-Path $tokenFile) { Remove-Item -Force -Path $tokenFile }
  Write-Output "已用 Windows DPAPI 加密保存令牌到 $dpapiFile"
  exit 0
}
if (-not $Token -and (Test-Path $dpapiFile)) {
  try { $Token = Unprotect-Token ((Get-Content -Raw -Path $dpapiFile).Trim()) } catch { $Token = '' }
}
if (-not $Token -and (Test-Path $tokenFile)) {
  $Token = (Get-Content -Raw -Path $tokenFile).Trim()
}
if (-not $Token) {
  Write-Error '缺少 API 令牌：请在 TwoFA 安全页启用本地 API 并复制令牌，然后用 -Token 传入、设置环境变量 TWOFA_TOKEN，或运行 -Token <令牌> -SaveToken 用 DPAPI 保存。'
  exit 1
}
if (-not $BaseUrl) {
  $apiPort = $Port
  $cfgFile = Join-Path $env:APPDATA 'com.twofa.app\config.json'
  if (Test-Path $cfgFile) {
    try {
      $cfg = Get-Content -Raw -Path $cfgFile | ConvertFrom-Json
      if ($cfg.apiPort) { $apiPort = [int]$cfg.apiPort }
    } catch { }
  }
  $BaseUrl = "http://127.0.0.1:$apiPort"
}
$Headers = @{ Authorization = "Bearer $Token" }

function Invoke-Api([string]$Method, [string]$Path) {
  try {
    return Invoke-RestMethod -Method $Method -Uri "$BaseUrl$Path" -Headers $Headers -TimeoutSec 8
  } catch {
    $status = $null
    if ($_.Exception.Response) { $status = [int]$_.Exception.Response.StatusCode }
    if ($status -eq 401) { Write-Error 'API 令牌不正确，请在 TwoFA 安全页重新复制或重置令牌。'; exit 1 }
    if ($status -eq 403) { Write-Error "令牌权限不足：只读令牌不能执行该操作（$Path），请改用管理令牌。"; exit 1 }
    if ($status -eq 423) { Write-Error 'TwoFA 当前已锁定，请先在电脑上解锁保险库。'; exit 1 }
    if ($status -eq 404) { Write-Error "当前 TwoFA 版本不支持该接口：$Path（请更新应用）。"; exit 1 }
    Write-Error "无法连接本机 TwoFA（$BaseUrl）：$($_.Exception.Message)"
    exit 1
  }
}

# 支持与桌面端相同的搜索语法：group: / tag: / type: / is: / -排除 / OR
function Test-Match($code, [string]$q) {
  if (-not $q) { return $true }
  $hay = (($code.issuer, $code.name, $code.note, $code.url, $code.group, ($code.tags -join ' ')) -join ' ').ToLower()
  foreach ($group in ($q.Trim() -split '\s+(?:OR|or|\|)\s+')) {
    if (-not $group.Trim()) { continue }
    $ok = $true
    foreach ($tok in ($group.Trim() -split '\s+')) {
      if (-not $tok) { continue }
      $neg = $false
      if ($tok.Length -gt 1 -and $tok.StartsWith('-')) { $neg = $true; $tok = $tok.Substring(1) }
      $matched = $false
      if ($tok -match '^([a-zA-Z]+):(.*)$') {
        $k = $Matches[1].ToLower(); $v = $Matches[2].ToLower()
        if ($k -eq 'group') { $matched = (($code.group | Out-String).ToLower().Contains($v)) }
        elseif ($k -eq 'tag') { $matched = [bool](($code.tags | ForEach-Object { $_.ToLower() }) -match [regex]::Escape($v)) }
        elseif ($k -eq 'type') { $matched = ((($code.otpType | Out-String).ToLower().Trim()) -eq $v) }
        elseif ($k -eq 'is') {
          if ($v -eq 'pinned') { $matched = [bool]$code.pinned }
          elseif ($v -eq 'unpinned') { $matched = -not $code.pinned }
          elseif ($v -eq 'steam') { $matched = ($code.otpType -eq 'steam') }
          elseif ($v -eq 'hotp') { $matched = ($code.otpType -eq 'hotp') }
          elseif ($v -eq 'totp') { $matched = (-not $code.otpType -or $code.otpType -eq 'totp') }
          elseif ($v -eq 'unused') { $matched = -not $code.lastUsedAt }
        } else {
          $matched = $hay.Contains($tok.ToLower())
        }
      } else {
        $matched = $hay.Contains($tok.ToLower())
      }
      if ($neg) { $matched = -not $matched }
      if (-not $matched) { $ok = $false; break }
    }
    if ($ok) { return $true }
  }
  return $false
}

if ($Action -eq 'status') {
  $st = Invoke-Api 'GET' '/api/status'
  if ($Json) { $st | ConvertTo-Json -Depth 6 } else { Write-Output ("TwoFA {0} · {1} · 账户 {2} · capabilities: {3}" -f $st.version, ($(if ($st.locked) { '已锁定' } else { '已解锁' })), $st.accounts, (($st.capabilities) -join ', ')) }
  exit 0
}
if ($Action -eq 'version') {
  $v = Invoke-Api 'GET' '/api/version'
  if ($Json) { $v | ConvertTo-Json -Depth 6 } else { Write-Output ("TwoFA {0} · API v{1} · {2}" -f $v.version, $v.apiVersion, (($v.capabilities) -join ', ')) }
  exit 0
}
if ($Action -eq 'lock') {
  $r = Invoke-Api 'POST' '/api/lock'
  if ($Json) { $r | ConvertTo-Json } else { Write-Output '已锁定保险库' }
  exit 0
}
if ($Action -eq 'backup-now') {
  $r = Invoke-Api 'POST' '/api/backup-now'
  if ($Json) { $r | ConvertTo-Json -Depth 5 } else {
    Write-Output ("已备份到 {0} 个文件" -f @($r.files).Count)
    if ($r.warnings) { $r.warnings | ForEach-Object { Write-Warning $_ } }
  }
  exit 0
}
if ($Action -eq 'vaults') {
  $v = Invoke-Api 'GET' '/api/vaults'
  if ($Json) { $v | ConvertTo-Json -Depth 5 } else {
    $v.vaults | ForEach-Object { '{0} {1}' -f ($(if ($_.active) { '*' } else { ' ' })), $_.name }
  }
  exit 0
}

$resp = Invoke-Api 'GET' '/api/codes'
$codes = @($resp.codes | Where-Object { Test-Match $_ $Query })

if ($List) {
  if ($Json) { $codes | ConvertTo-Json -Depth 5 } else {
    $codes | ForEach-Object { '{0,-28} {1} ({2}s)' -f (($_.issuer, $_.name | Where-Object { $_ }) -join ' · '), $_.code, $_.remaining }
  }
  exit 0
}

if ($codes.Count -eq 0) {
  Write-Error "没有找到匹配「$Query」的账户。"
  exit 2
}

$pick = $codes[0]
$label = ($pick.issuer, $pick.name | Where-Object { $_ }) -join ' · '
if ($Json) {
  $pick | ConvertTo-Json -Depth 5
} else {
  Write-Output $pick.code
  if ($Copy) {
    try {
      Set-Clipboard -Value $pick.code
      [Console]::Error.WriteLine("已复制 $label 的验证码到剪贴板（剩余 $($pick.remaining) 秒）。")
    } catch {
      Write-Error "复制到剪贴板失败：$($_.Exception.Message)"
      exit 1
    }
  }
}
