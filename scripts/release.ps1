<#
.SYNOPSIS
  一键发布打包：构建（可选）、生成 SHA256SUMS、release.json 与便携版 zip。

.DESCRIPTION
  默认先运行 scripts\build.bat build 生成 NSIS 安装包与 release 二进制，然后：
  - 把 SHA256SUMS.txt 和 release.json 写到 dist\
  - 生成 dist\TwoFA-portable-<版本>.zip（twofa.exe、uninstall.exe、README.md、browser-extension\）
  - 在终端列出 winget / choco / scoop 模板需要的 SHA256 与版本号
  不会自动上传或修改打包模板，避免误提交。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\release.ps1

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -SkipBuild
#>
param(
  [switch]$SkipBuild,
  [switch]$NoPortable
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $SkipBuild) {
  Write-Host '== 构建 release 与 NSIS 安装包 ==' -ForegroundColor Cyan
  cmd /c "scripts\build.bat build"
  if ($LASTEXITCODE -ne 0) { Write-Error '构建失败'; exit 1 }
}

$confPath = Join-Path $root 'src-tauri\tauri.conf.json'
$conf = Get-Content -Raw -Encoding UTF8 -Path $confPath | ConvertFrom-Json
$version = [string]$conf.version
$bundleDir = Join-Path $root 'src-tauri\target\release\bundle\nsis'
$installer = Join-Path $bundleDir ("TwoFA_{0}_x64-setup.exe" -f $version)
if (-not (Test-Path $installer)) {
  $candidate = Get-ChildItem -Path $bundleDir -Filter 'TwoFA_*_x64-setup.exe' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $candidate) { Write-Error "找不到 NSIS 安装包：$installer"; exit 1 }
  $installer = $candidate.FullName
}
$exe = Join-Path $root 'src-tauri\target\release\twofa.exe'
if (-not (Test-Path $exe)) { Write-Error "找不到 release 可执行文件：$exe"; exit 1 }

$dist = Join-Path $root 'dist'
if (-not (Test-Path $dist)) { New-Item -ItemType Directory -Force -Path $dist | Out-Null }
# 把安装包复制到 dist，便于与便携包、SHA256SUMS、latest.json 一起上传或分发
$distInstaller = Join-Path $dist (Split-Path -Leaf $installer)
if ($distInstaller -ne $installer) {
  Copy-Item -Path $installer -Destination $distInstaller -Force
}

$files = @($installer, $exe)
if (Test-Path (Join-Path $root 'uninstall.exe')) { $files += (Join-Path $root 'uninstall.exe') }

$hashes = @{}
$sumLines = @()
foreach ($f in $files) {
  $h = (Get-FileHash -Algorithm SHA256 -Path $f).Hash.ToLower()
  $name = Split-Path -Leaf $f
  $hashes[$name] = $h
  $sumLines += ("{0}  {1}" -f $h, $name)
}
$sumPath = Join-Path $dist 'SHA256SUMS.txt'
Set-Content -Path $sumPath -Value ($sumLines -join "`n") -Encoding ASCII

$portableName = $null
if (-not $NoPortable) {
  $stage = Join-Path $dist ("_portable_{0}" -f $version)
  if (Test-Path $stage) { Remove-Item -Recurse -Force -Path $stage }
  New-Item -ItemType Directory -Force -Path $stage | Out-Null
  Copy-Item -Path $exe -Destination (Join-Path $stage 'twofa.exe')
  if (Test-Path (Join-Path $root 'uninstall.exe')) { Copy-Item -Path (Join-Path $root 'uninstall.exe') -Destination $stage }
  foreach ($doc in @('README.md', 'LICENSE', 'LICENSE.md', 'SECURITY.md', 'CHANGELOG.md')) {
    $p = Join-Path $root $doc
    if (Test-Path $p) { Copy-Item -Path $p -Destination $stage }
  }
  $ext = Join-Path $root 'browser-extension'
  if (Test-Path $ext) { Copy-Item -Path $ext -Destination (Join-Path $stage 'browser-extension') -Recurse }
  $portableName = "TwoFA-portable-{0}.zip" -f $version
  $zipPath = Join-Path $dist $portableName
  if (Test-Path $zipPath) { Remove-Item -Force -Path $zipPath }
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  [System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $zipPath, [System.IO.Compression.CompressionLevel]::Optimal, $false)
  Remove-Item -Recurse -Force -Path $stage
  $h = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLower()
  $hashes[$portableName] = $h
  Add-Content -Path $sumPath -Value ("{0}  {1}" -f $h, $portableName) -Encoding ASCII
}

$release = [ordered]@{
  name = 'TwoFA'
  version = $version
  builtAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  installer = [ordered]@{
    file = Split-Path -Leaf $installer
    bytes = (Get-Item $installer).Length
    sha256 = $hashes[(Split-Path -Leaf $installer)]
  }
  portable = $(if ($portableName) { [ordered]@{ file = $portableName; bytes = (Get-Item (Join-Path $dist $portableName)).Length; sha256 = $hashes[$portableName] } } else { $null })
}
$releaseJson = Join-Path $dist 'release.json'
$release | ConvertTo-Json -Depth 5 | Set-Content -Path $releaseJson -Encoding UTF8

Write-Host ''
Write-Host ("版本：{0}" -f $version) -ForegroundColor Green
Write-Host ("安装包：{0}" -f $installer)
Write-Host ("SHA256：{0}" -f $hashes[(Split-Path -Leaf $installer)])
if ($portableName) { Write-Host ("便携包：{0}（SHA256 {1}）" -f (Join-Path $dist $portableName), $hashes[$portableName]) }
Write-Host ("已写入：{0}" -f $sumPath)
Write-Host ("已写入：{0}" -f $releaseJson)
Write-Host ''
Write-Host '发布前请把上面的 SHA256 填入 packaging\winget / chocolatey / scoop 模板，并核对版本号。' -ForegroundColor Yellow
