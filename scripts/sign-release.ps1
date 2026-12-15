<#
.SYNOPSIS
  用 Windows SDK 的 signtool 给 TwoFA 可执行文件与安装包做代码签名。

.DESCRIPTION
  需要你自己的代码签名证书（PFX 或证书存储中的证书）。
  当前仓库构建默认未签名；没有证书时不要运行本脚本。
  设置环境变量后运行：
    $env:TWOfa_PFX_PASSWORD = '证书密码'
    powershell -ExecutionPolicy Bypass -File scripts\sign-release.ps1 -PfxPath C:\certs\codesign.pfx

  使用证书存储里的证书：
    powershell -ExecutionPolicy Bypass -File scripts\sign-release.ps1 -Thumbprint 0123456789ABCDEF...
#>
param(
  [string]$PfxPath = '',
  [string]$Thumbprint = '',
  [string]$TimestampUrl = 'http://timestamp.digicert.com',
  [switch]$WhatIf
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$files = @(
  (Join-Path $root 'src-tauri\target\release\twofa.exe'),
  (Join-Path $root 'src-tauri\target\release\bundle\nsis\TwoFA_0.1.0_x64-setup.exe')
)
$signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
if (-not $signtool) {
  $candidates = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match 'x64' } | Sort-Object FullName -Descending
  if ($candidates) { $signtool = $candidates[0] } else { throw '未找到 signtool.exe，请安装 Windows SDK。' }
}
$signtoolPath = if ($signtool.Source) { $signtool.Source } else { $signtool.FullName }

$argsCommon = @()
if ($PfxPath) {
  if (-not (Test-Path $PfxPath)) { throw "证书文件不存在：$PfxPath" }
  $pw = $env:TWOfa_PFX_PASSWORD
  if (-not $pw) { $pw = Read-Host -AsSecureString '请输入 PFX 证书密码' | ForEach-Object { [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($_)) } }
  $argsCommon += @('/f', $PfxPath, '/p', $pw)
} elseif ($Thumbprint) {
  $argsCommon += @('/sha1', $Thumbprint)
} else {
  throw '请指定 -PfxPath 或 -Thumbprint（需要你自己的代码签名证书）。'
}

foreach ($f in $files) {
  if (-not (Test-Path $f)) { Write-Warning "跳过不存在文件：$f"; continue }
  $cmd = @('sign', '/fd', 'sha256', '/tr', $TimestampUrl, '/td', 'sha256') + $argsCommon + @($f)
  if ($WhatIf) {
    Write-Output "signtool $($cmd -join ' ')"
  } else {
    & $signtoolPath @cmd
    if ($LASTEXITCODE -ne 0) { throw "签名失败：$f" }
    Write-Output "已签名：$f"
  }
}
Write-Output '完成。请用 signtool verify /pa <文件> 验证签名，并把证书公钥/指纹与下载页的 SHA256 一并发布。'
