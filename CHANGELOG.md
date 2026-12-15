# 更新日志

## 0.1.3 — 2026-12-16

- **修复开了加速器 / 本地代理仍连不上 Steam**：
  - 之前只在 Windows「系统代理」开关（`ProxyEnable=1`）打开时才读取 `ProxyServer`；但很多加速器 / 代理工具（Clash Verge、mihomo 等本地混合端口）没有打开系统代理开关，只把本地代理地址留在注册表里，浏览器走本地代理能打开 Steam，TwoFA 却只能直连导致失败。现在系统代理开关关闭时，指向本机回环地址（`127.*`、`localhost`、`::1`）的 `ProxyServer` 仍会作为候选尝试；未监听时快速失败并回退直连。
  - 支持 SOCKS5 代理（启用 reqwest `socks` 特性）：`ProxyServer` 中的 `socks=` 项、`socks5://` / `socks5h://` 环境变量以及裸 `host:port` 地址都会生成 SOCKS5 候选；对本机地址先做一次 SOCKS5 握手探测，支持则优先 SOCKS5（混合端口上更稳），否则仍用 HTTP 代理。
  - 传输层改为按「代理候选（SOCKS5 → HTTP）→ 直连」逐个尝试，并记住最近成功的通道；单个通道超时、连接失败或返回异常内容时自动重试并回退下一个候选，业务错误（例如 401）不换通道重试。
  - 同时读取 `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` 环境变量作为显式候选；直连客户端不读取环境代理。
  - 单测 `steam::tests::parses_windows_proxy_server_values` 更新覆盖裸地址、scheme 列表、`socks=`、`socks5://` 与回环地址判定；已在本机实测 `ProxyEnable=0` + `ProxyServer=127.0.0.1:7897` 时自动选用 `socks5h://127.0.0.1:7897` 并成功请求 Steam RSA 公钥接口。
- 版本号 0.1.2 → 0.1.3。

## 0.1.2 — 2026-12-15

- **修复 Steam 连接不稳定**：Steam 登录、令牌添加与 Steam 工具请求现在自动读取 Windows 系统代理（加速器 / 系统代理设置），并在超时、连接被重置、网关返回异常内容时自动重试（超时重试 2 次，连接失败最多 3 次）；若走代理失败会自动改走直连再试一次，避免残留的失效代理导致完全连不上。错误提示会说明已自动重试。
- 新增单测 `steam::tests::parses_windows_proxy_server_values`。
- 新增官网（`docs/`）：首页与下载页沿用 ScreenWall 官网的浅色极光风格，界面示意全部用纯 CSS / SVG 绘制，不含真实截图；发布流程改为推 `v*` 标签由 GitHub Actions 自动构建并发布。
- 版本号 0.1.1 → 0.1.2。

## 0.1.1 — 2026-12-15

- **内置 GitHub 更新源**：更新检查默认走 `https://api.github.com/repos/kaynai1/twofa/releases/latest`，失败时退回 `releases/latest/download/latest.json`；「关于 → 检查更新」里的更新源地址留空即用内置源，填写则覆盖。
- **启动自动检查更新**：解锁进入主界面约 2.6 秒后检查一次，发现新版本弹窗提示「下载并安装 / 以后再说 / 跳过这个版本」；跳过的版本记在本地，不再重复弹。
- **更新下载**：优先直连 `github.com` 资产地址；失败自动改走 `api.github.com` 资产接口（`Accept: application/octet-stream`），下载后校验 SHA256，不匹配则删除文件并报错。
- **界面**：智能分组从侧栏移到验证码页工具栏下方的横向筛选胶囊（全部 / 最近未使用 / Steam 账户 / 需轮换密钥 / 带加密备忘 / 自定义 / ＋），空库也显示；侧栏顺序调整为 验证码 → 验证库 → 备份与恢复 / 安全 / 关于 → 备份状态；修复 `index.html` 里重复三份 `#smart-groups` 与侧栏顶部裁切。
- 版本号 0.1.0 → 0.1.1；新增 `.gitignore`、`scripts/push_via_api.py`（github.com 被阻断时用 Git Data API 推送）。
- 新增单测 `extras::tests::parses_github_release_and_custom_update_source`；实测 GitHub Release API 检查更新、资产接口下载 5.1 MB 安装包并通过 SHA256 校验（约 2 分钟）。

## 未发布 — 2026-12-15 大批量增强

### 本批次追加：重试队列 / 定时快照 / 多帧二维码 / 诱饵保险库 / CDP 回归
- WebDAV / S3 自动上传失败持久化重试队列：失败后记录次数、下次重试时间与最后错误，按 30 秒 / 2 分钟 / 5 分钟 / 15 分钟退避；新增 `remote_auto_tick` 命令由前端每 30 秒检查并在到期时自动补传，成功或手动上传成功后清空队列；备份页显示「失败 N 次 · 计划时间自动重试」，诱饵保险库模式下拒绝异地备份与自动重试。
- 定时自动快照：备份页新增「定时自动快照（小时，0 = 关闭）」，桌面后台循环在解锁状态到期后自动调用 `persist(false)` 写快照、记录 `last_auto_snapshot_at` 并写审计 `auto-snapshot`；新增纯函数 `auto_snapshot_due` 与单测。
- 多帧动态二维码：长内容（超过 600 字符）自动拆分为 `twofa-qr:v1:<id>:<index>:<total>:<chunk>` 帧并约每 1.2 秒轮播，用于加密分享与聚合迁移二维码；摄像头扫码端收集各帧并显示「已收集 i / n 帧」，集齐拼接后走原有导入流程；非法帧被拒绝。
- 诱饵保险库（多保险库标记 `isDecoy`）：安全页可创建独立密码的诱饵保险库；锁定时输入诱饵密码进入诱饵保险库，列表与状态隐藏真实保险库、额外备份目录、密码提示与 WebDAV / S3 面板；输入真实主密码返回真实保险库；诱饵保险库不写入额外备份目录、不允许异地备份/移动账户/管理保险库；单测覆盖切换、隔离与返回。
- 修复 S3 SigV4 请求重复发送 `x-amz-content-sha256` / `x-amz-date` 请求头的问题（会导致真实 S3 对重复头参与签名校验时报 `SignatureDoesNotMatch`）；本地 Mock 服务器已校验请求只发送一次。
- WebView2 CDP 端到端测试已重新跑通：`ui-test.mjs`（21 项）、`extra-test.mjs`（9 项）、`feature-test.mjs`（更新 HOTP 确认弹窗与旧密码快照提示后通过）、`desktop-test.mjs`（12 项），并新增 `scripts/batch-test.mjs` 覆盖多帧二维码、定时快照设置、WebDAV / S3 Mock 联调（含失败退避与 `remote_auto_tick`）及诱饵保险库；Rust 单元测试 39 项通过。
- 密钥文件第二因素暂未启用：涉及解锁、sudo、改密码、恢复备份、跨保险库移动等全部密码入口的格式迁移，评估与落地步骤见 `docs/keyfile-design.md`。

### 安全与解锁
- 敏感操作（明文 CSV / JSON / Aegis / 2FAS 导出、紧急销毁）前再次验证主密码（sudo 窗口 2 分钟）。
- 一次性恢复密钥使用后立即失效并写入提示与审计；修改主密码生成 pre-change 快照并检测失败备份目录。
- 失败解锁冷却持久化到 `lockout.dat`（DPAPI 保护，重启仍生效）；启动时损坏配置自愈并保留 `config.corrupt-*.json`。
- 密码提示语改为 DPAPI 加密保存；WebDAV 密码同样加密保存。
- 保险库 `seq` 序号与回滚检测警告；审计日志 5 MB 轮转 + 尾部哈希锚点校验。
- 解锁后 / 锁定时清空弹窗与 toast DOM；修改密钥保留元数据并自动留快照。
- 崩溃时写 `crash.log`，下次启动在状态与关于页提示；目录位于云同步盘时给出警告。
- 统一默认配置与本地 API：`Authorization: Bearer` 支持、`/api/version` 能力发现、配对限流 429、`/api/lock`、`/api/backup-now`、`/api/vaults`。
- 本地 API 令牌分作用域：管理令牌（全部权限）与只读令牌（仅 `/api/codes`、`/api/status`、`/api/version`）；越权调用返回 `403 insufficient scope`；可分别重置，前端安全页分别复制 / 重置。
- WebDAV：新增远端备份列表（PROPFIND 解析 `twofa-*.2fa`）、下载到本机备份目录 `webdav/` 子目录并走现有差异预览 / 恢复流程、上传文件名白名单（防路径穿越）、64 MB 下载上限、保存后自动上传开关。
- CLI 识别 403 权限不足并提示改用管理令牌；浏览器扩展选项页显示当前令牌作用域并推荐只读令牌。
- 局域网看码 / 迁移新增可选 **HTTPS**（自签名证书，SAN 含本机 IP / localhost / twofa.local，IP 变化自动重签；私钥用 DPAPI 保护存放在 `lan-tls/key.dpapi`）；安全页显示 SHA-256 证书指纹、可复制指纹与导出 PEM 证书；配对码与会话在 HTTPS 下加密传输，手机浏览器 Service Worker 可用（需手动信任自签名证书）。

### 局域网与本地 API
- 新增「局域网新设备配对需要电脑端确认」（`lanPairConfirm`）：手机配对码正确后请求挂起并触发桌面端弹窗（显示来源 IP、设备友好名称、User-Agent、HTTP/HTTPS）；允许后签发会话，拒绝 / 关闭弹窗 / 60 秒超时均不建立会话并写审计 `lan-pair-denied` / `lan-pair-timeout`；手机页面配对时显示「等待电脑确认…」并禁用按钮。
- 局域网配对会话改为全局注册表：`/api/pair` 成功后签发 `HttpOnly; SameSite=Strict` Cookie（HTTPS 时加 `Secure`），令牌不落 URL；新增 `/api/signout`；配对成功 / 失败写入审计；安全页显示已配对设备（IP、浏览器、HTTPS、配对时间、过期时间）并支持单个踢出与全部踢出。
- 本地 API 移除 `?token=` 查询参数认证，只接受 `Authorization: Bearer` 或 `X-TwoFA-Token`；统一附加安全响应头（`nosniff` / `DENY` / `no-referrer` / HTML CSP）；CORS 允许头补齐 `Authorization`。
- 局域网页面 Service Worker 缓存版本升级到 `twofa-lan-shell-v2`。

### 账户与界面
- 新增加密保险库之间的账户移动：右键账户「移动到其他保险库…」，选择目标保险库并输入其主密码；后端先用目标密码解密并校验成功后再写入目标（同 ID 自动换新 ID、更新时间与序号），然后从当前保险库移除并留快照，审计 `move-vault`；目标保险库主文件立即更新（不生成目标保险库历史快照）。
- 新增 `.2fa` 文件关联（NSIS `fileAssociations`）：启动参数与单实例二次启动参数中的 `.2fa` 文件会被识别；已解锁 / 安装向导界面自动进入备份恢复流程（需确认覆盖），锁定时等待解锁后再弹出；新增 `take_pending_open_file` 命令与 `open-backup-file` 事件。
- Steam 批准登录新增「识别剪贴板截图二维码」与「从图片识别…」：从截屏 / 图片二维码中提取 `https://s.team/...` 链接并自动填入（只接受 s.team 链接，错误类型明确提示）；`extract_challenge_link` 支持从带前后的文本中提取链接并有单测。
- 剪贴板隐私增强：切回应用时静默检测剪贴板中的 `otpauth://`、`otpauth-migration://` 与 `twofa-enc:v1:` 内容，弹出「导入」提示；只返回类型与不可逆指纹，用户点击后才读取并进入导入流程；密码输入框增加 Caps Lock 提示。
- 恢复卡新增「打印…」；Shamir 分片结果改为可视化分片卡片（编号、门槛、复制）并支持打印分片卡片；新增统一页内打印区域与打印样式。
- Steam：交易确认显示类型徽标、支持「查看详情」弹窗、接受前二次确认；批准登录新增「从剪贴板粘贴 s.team 链接」按钮（仅当剪贴板内容为 s.team 链接时读取）。
- 快照对比升级为「快照对比与单账户恢复」：任意历史快照（包括旧主密码加密的快照）输入原主密码后可对比差异，并只恢复其中某一个账户。
- 局域网已配对设备列表显示友好的系统 / 浏览器名称（如 `Windows · Edge`、`Android · Chrome`），原始 User-Agent 保留在悬停提示中。
- 账户新增「加密备忘」、每账户时间偏移（±30 秒）、密钥轮换提醒天数；列表显示标记，支持搜索 `has:secure` / `is:due` / `is:expiring` / `used:7d` / `-tag:` / `OR` / 引号短语与关键词高亮。
- 智能分组（内置 + 保存当前搜索条件）；`Ctrl+K` 命令面板；右键账户菜单（复制、编辑、置顶、二维码、更改密钥、移动分组、标签、账户时间线、删除）。
- 多选增强：`Ctrl+A` 仅选筛选结果、`Shift+点击` 范围选择、`Space` 切换、`Delete` 批量删除；批量操作 toast 可「撤销」。
- HOTP 支持一次推进 1–1000 步并提供撤销；保存/上下文操作可撤销上一步。
- 密钥输入检测 OCR 混淆字符（0→O、1→I、8→B、9→G）并弹出确认后修正。
- 列表密度切换（舒适 / 紧凑 / 网格）；离线生成器（强密码 / 恢复码 / Base32）；重置窗口位置、清理临时文件。
- Steam 账户卡片与右键菜单新增「Steam 工具」入口并预选该账户；加密分享设置 / 解密输入框改为密码输入。
- 修复 `ui/index.html` 末尾重复的 `#ctx-menu` 元素；右下角新增剪贴板自动清空倒计时提示，锁定时隐藏。
- 导出：二维码保存 PNG、A4 二维码迁移清单打印（白底黑码 + 静区）；备份页新增差异预览、单账户恢复、快照清理预览、GFS 策略、实际恢复演练、新鲜度与目录警告、WebDAV 上传面板。
- 浏览器扩展改为 Bearer 认证、增加倒计时、记住最近使用的账户并优先排序；CLI 增加 `-Action status|version|vaults|lock|backup-now|codes`、Bearer 请求与 Windows DPAPI 令牌存储（`-SaveToken` / `-ForgetToken`）。
- 崩溃摘要 `crash.log` 增加版本号与 panic 位置；新增畸形加密输入模糊测试；新增发布打包脚本 `scripts/release.ps1`（SHA256SUMS / release.json / 便携版 zip）。

### 文档 / 工程
- 新增 `SECURITY.md`、`docs/threat-model.md`、`docs/release-checklist.md`、`CHANGELOG.md`、静态下载页模板与打包清单模板。
- 新增 CI：`cargo audit` / `cargo deny`、Dependabot、覆盖率与无障碍审计脚本说明。
- 新增 **S3 兼容对象存储加密备份**（备份页）：支持 AWS S3 / Cloudflare R2 / MinIO 等（AWS Signature V4 签名，路径寻址 / 虚拟主机寻址可切换，自定义对象前缀）；保存设置、测试连接、立即上传（`twofa-latest.2fa` + 时间戳快照）、列目录、下载到本机 `s3/` 缓存子目录后走现有恢复流程；支持每次保存后自动上传；Secret Key 由 DPAPI 加密保存（`s3-secret-enc`），只上传 `.2fa` 密文，文件名白名单与 64 MB 下载上限，审计 `s3-backup` / `s3-download`。
- 主窗口设置严格 CSP（`tauri.conf.json` 的 `app.security.csp`），限制脚本 / 样式 / 图片 / 网络来源并显式放行 Tauri IPC。
- 剪贴板清空改为「只清空仍是本应用最近复制的内容」：`copy_text` 记住最近复制文本；锁定、隐藏到托盘锁定、自动锁定、退出时仅在剪贴板内容仍匹配时清空，用户后来复制的其他内容不会被误删；紧急销毁仍无条件清空；新增纯函数判定单测 `clipboard_clear_only_when_content_matches_last_copy`。
- 添加账户手动表单新增「常用服务模板」：GitHub / Google / Microsoft / Apple / GitLab / AWS / Cloudflare / Dropbox / Bitwarden / Facebook / Steam Guard，选择后自动填入发行方、网址与 OTP 参数。
- WebDAV / S3 新增「清理远端旧快照…」：先列出远端备份并显示时间戳快照数量与预览，输入要保留的最新份数（0–500）后确认；`twofa-latest.2fa` 始终保留，仅删除 `twofa-*.2fa` 白名单内的旧快照并逐个报告失败；新增 `extras::webdav_delete`、`extras::s3_delete`、`extras::plan_remote_cleanup`、命令 `webdav_cleanup_remote` / `s3_cleanup_remote` 与审计 `webdav-cleanup` / `s3-cleanup`；单测 `remote_cleanup_keeps_latest_and_newest_snapshots`。
- 添加账户手动表单新增实时动态码预览：输入有效 Base32 密钥后每秒调用 `preview_code` 显示当前动态码 / 剩余刷新秒数（支持 TOTP / HOTP / Steam，随算法、位数、周期、计数器、时间偏移与模板切换更新；无效密钥即时提示）；后端 `totp::preview` 纯函数 + 单测 `preview_totp_hotp_steam_and_errors`。
- 右键菜单新增「大屏验证码」：聚焦弹窗以超大字号显示所选账户动态码、「issuer · 账户名」、进度条与倒计时，支持一键复制（会遵循过期保护）、HOTP 可在弹窗内推进 1 步并刷新；弹窗关闭自动释放定时器。
- CSV 导入兼容性增强：支持 Bitwarden CSV（`login_totp` / `login_uri` / `login_username` / `folder`）、LastPass CSV（`totp` / `extra` / `grouping`）、1Password CSV（`Title` / `Website` / `OTPAuth`）与通用表头别名；表头匹配改为优先精确匹配再子串匹配；新增完整 CSV 解析器支持引号、`""` 转义、字段内换行与逗号 / 分号 / 制表符分隔；首行像 CSV 且能解析账户时优先按 CSV 处理（保留 `otpauth://` 单元格之外的列信息）；单测 `parses_lastpass_1password_bitwarden_csv_and_multiline`。
- Rust 单元测试 39 项通过；前端通过 `node --check`、release 构建与 WebView2 CDP 端到端测试（`ui-test` / `extra-test` / `feature-test` / `desktop-test` / 新增 `batch-test`，含本地 Mock WebDAV / S3 联调）。

### 未完成 / 需要外部条件或硬件
TPM 封装、FIDO2/YubiKey、正式代码签名、Windows ARM64 原生安装包、macOS/Linux 真机验证、原生 Android/iOS、局域网 HTTPS/TLS 与端到端加密增量同步、按用途 scoped API 令牌、真实 Steam 账号全流程、真实摄像头/Windows Hello 硬件复测、浏览器扩展站点匹配自动输入完整版仍待后续。
