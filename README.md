# TwoFA — 本地 2FA 验证器

一个纯本地运行的 2FA 两步验证器（类似腾讯验证器 / Google Authenticator），Windows 桌面端。
所有密钥用主密码加密后只保存在本机；每次改动都会实时写入加密备份，换电脑也能从备份文件恢复。

## 下载

- 官网：<https://kaynai1.github.io/twofa/>（[下载页](https://kaynai1.github.io/twofa/download/)）
- 最新版本：[github.com/kaynai1/twofa/releases/latest](https://github.com/kaynai1/twofa/releases/latest)
- 安装包：`TwoFA_<版本>_x64-setup.exe`（Windows 10/11 x64，需要 WebView2）
- 便携包：`TwoFA-portable-<版本>.zip`
- 安装后启动时会自动检查更新并弹窗提示；下载的安装包会校验 SHA256

## 功能

### 验证码与账户管理

- **TOTP / HOTP / Steam Guard**
  - TOTP：支持 SHA1 / SHA256 / SHA512，4–10 位，任意周期（默认 30 秒）；RFC 6238 测试向量全部通过
  - HOTP：计数器型，列表显示当前计数器并支持「下一个」推进
  - Steam Guard：5 位字母数字令牌
    - **Steam 账号登录添加**：在「添加账户 → Steam 登录」输入 Steam 账号名与密码，按 Steam 提示完成邮箱 / 已有令牌验证码、手机确认或邮箱确认链接；由 Steam 为该账号生成令牌并自动保存到本机保险库
    - 登录密码只用于当次登录并直接发送给 Steam 官方接口（`api.steampowered.com`），不写入磁盘、不写入审计或诊断日志
    - 完成绑定时显示一次性的「撤销代码（R#####）」，应用不保存它，请自行离线保管
    - **Steam 账号工具**（安全页）：登录 Steam 账号后可**移除令牌**（输入撤销代码 R#####）、**转移已有 Steam 手机令牌**（短信验证码，旧手机令牌失效并保存新令牌到本机）、**批准 Steam 登录**（粘贴登录二维码里的 `https://s.team/q/...` 链接）以及**查看并处理交易确认**（显示类型徽标、支持查看完整详情、接受前二次确认、可拒绝；批准登录支持一键粘贴剪贴板里的 `s.team` 链接、识别剪贴板截图二维码、选择图片识别二维码）。绑定时会把 `steam_id`、`identity_secret`、`device_id` 随保险库加密保存，供交易确认使用；旧版本添加或手动导入的账户缺少这些信息，需重新通过 Steam 登录绑定
    - 仍保留手动填写 Base32 密钥（用于导入已有 `shared_secret`）与二维码 / 批量导入
- **多种导入方式**
  - 截图二维码后点「读取剪贴板」（`Win+Shift+S` 截图，或复制 `otpauth://` 链接 / 迁移链接）
  - 选择二维码图片文件识别
  - **摄像头扫码**（WebView2 摄像头权限，本机识别）
  - **批量粘贴 / 批量导入**：粘贴多条 `otpauth://` 链接、Google Authenticator `otpauth-migration://offline?data=...` 迁移链接，或 Aegis / 2FAS / Bitwarden JSON 与 CSV（Bitwarden / LastPass / 1Password / 通用 CSV，表头别名识别，支持引号、转义双引号、多行字段、单元格内 `otpauth://` 链接与逗号 / 分号 / 制表符分隔）；预览列表可勾选 / 排除 / 直接修改发行方与账户名，重复账户可选跳过 / 覆盖 / 合并
  - **拖拽导入**：把二维码图片、`.2fa` 备份、JSON / CSV / TXT 文件拖进窗口即可
  - 手动填写 Base32 密钥与高级选项（类型 / 算法 / 位数 / 周期 / 计数器），输入有效密钥时实时显示当前动态码与剩余刷新秒数预览；新增「常用服务模板」下拉（GitHub / Google / Microsoft / Apple / GitLab / AWS / Cloudflare / Dropbox / Bitwarden / Facebook / Steam Guard），选择后自动填入发行方、网址、类型、算法、位数与周期（不覆盖账户名与密钥）
- **账户整理**：分组与标签、置顶、手动拖拽排序 / 按名称 / 最近使用 / 按分组排序、分组筛选、搜索（发行方 / 账户名 / 备注 / 加密备忘 / 网址 / 分组 / 标签 / 中文拼音首字母）支持语法 `group:工作`、`tag:重要`、`type:steam`、`url:`、`has:secure`、`is:pinned` / `is:unpinned` / `is:totp` / `is:hotp` / `is:steam` / `is:unused` / `is:due` / `is:expiring`、`used:7d`、`-tag:` 排除、`OR`、引号短语与关键词高亮；智能分组（内置 + 保存当前搜索）；`Ctrl+K` 命令面板；右键账户菜单（复制、编辑、置顶、二维码、大屏验证码、更改密钥、移动分组、标签、账户时间线、移动到其他保险库、删除）；「大屏验证码」以超大字号显示当前动态码、进度条与倒计时，并支持一键复制（HOTP 可推进计数器）；多选支持 `Ctrl+A` 仅选筛选结果、`Shift+点击` 范围选择、`Space` 切换、`Delete` 批量删除与撤销；账户支持加密备忘、时间偏移（±30 秒）、密钥轮换提醒天数与原地更换密钥（保留元数据并自动留快照）；OCR 混淆字符（0/1/8/9）修正确认；列表密度（舒适 / 紧凑 / 网格）；记住最近 8 条搜索历史、品牌图标与自定义图标（短文字或图片 + 颜色）、备注与网址、复制用户名、打开网址
- **批量操作**：多选后批量置顶 / 取消置顶 / 移动分组 / 添加或移除标签 / 导出 / 删除，操作后可在提示条中撤销
- **重复密钥检测**：发现多个账户共用同一密钥时在列表顶部提示并可查看分组
- **回收站**：删除先进入回收站（默认保留 30 天），可恢复或彻底清除

### 导出与备份

- **导出账户**：每账户二维码、聚合迁移二维码（Google Authenticator 兼容）、加密子集 `.2fa`（可设独立密码）、明文 CSV / JSON（需二次确认）、**Aegis JSON / 2FAS JSON 互操作导出**（需二次确认）、**加密分享二维码**（临时密码经 Argon2id 派生 + AES-256-GCM 加密，最多 10 个账户，对方在导入页粘贴/扫码后输入密码导入）
- **加密保险库**：Argon2id 派生密钥（64 MiB / 3 轮）+ AES-256-GCM 认证加密；错误密码或文件被篡改都会拒绝打开
- **实时备份**
  - 默认备份目录：`%APPDATA%\com.twofa.app\backups`
  - 每次添加 / 编辑 / 删除都立即写 `twofa-latest.2fa`，每 10 分钟留一份历史快照（默认保留 30 份，可按份数 / 天数清理，可调）
  - 可添加任意多个额外备份目录（OneDrive / 网盘同步目录 / 移动硬盘）；失败的备份目录进入离线重试队列，下次自动重试
  - **备份巡检**：检查各目录存在性 / 可写性 / latest 状态 / 快照数量；备份新鲜度与数据目录位于 OneDrive 等同步盘时的警告
  - **快照清理预览 / GFS 保留**：清理前列出将被删除的快照与占用空间；可切换「最近 / 每日 / 每月」分层保留
  - **恢复前差异预览与单账户恢复**：预览恢复备份的新增 / 缺失 / 变化账户，并可从备份或任意历史快照（含旧主密码加密的快照）只恢复某一个账户
  - **实际恢复演练**：实际解密最新备份并更新演练时间（失败则明确报错）
  - **WebDAV 异地加密备份（可选）**：上传 / 列出远端备份 / 从远端下载并恢复已加密的 .2fa（只接受 `twofa-*.2fa` 文件名，最大 64 MB）；支持「每次保存后自动上传」开关；失败自动进入持久化重试队列（30 秒 / 2 分钟 / 5 分钟 / 15 分钟退避，每 30 秒检查补传，面板显示失败次数与下次重试时间）；可「清理远端旧快照…」（保留 `twofa-latest.2fa` 与最新 N 份时间戳快照，预览后二次确认删除更旧快照，审计 `webdav-cleanup`）；密码由 DPAPI 保护
  - **S3 兼容对象存储加密备份（可选）**：支持 AWS S3 / Cloudflare R2 / MinIO 等 S3 兼容服务（AWS SigV4 签名、路径寻址或虚拟主机寻址、自定义前缀）；测试连接 / 上传 / 列出 / 下载并恢复 `.2fa` 密文；支持「每次保存后自动上传」与同样的持久化失败重试队列；可「清理远端旧快照…」（保留 `twofa-latest.2fa` 与最新 N 份时间戳快照，预览后二次确认删除更旧快照，审计 `s3-cleanup`）；Secret Key 由 DPAPI 保护，未配置时绝不联网
  - **完整性校验**：批量验证备份文件格式与当前主密码可解密性
  - **历史快照**：恢复前自动为当前保险库创建 `pre-restore` 快照；支持快照对比（新增 / 缺失 / 变化）与旧密码快照恢复，也可在快照对比弹窗中单独恢复某一个账户
  - **外部备份检测与合并**：扫描备份目录中的其他备份文件，按更新时间合并缺失或更新的账户
  - **备份写入后自动校验**：每次写备份后读回并用当前密钥解密校验，失败立即提示（可在备份页关闭）
  - **定时自动快照**：备份页可设置每隔 N 小时（0 = 关闭）自动生成一份本机加密快照（即使没有修改账户），审计 `auto-snapshot`
  - **恢复演练提醒** + 便携设置随备份加密保存（恢复时自动带入）
  - **应急恢复卡**：生成包含恢复步骤与一次性恢复密钥的卡片，可保存为 PNG 或直接「打印…」，离线保管
  - **恢复密钥分片（Shamir，GF(256)）**：把恢复密钥拆成 2–255 份、自定义门槛份数，任意门槛份数可拼回，分片格式 `TFS1-序号-门槛-数据`；拆分结果以可视化分片卡片展示（编号 / 门槛 / 复制），支持直接打印分片卡片
- **从备份恢复**：可选设置新主密码；恢复后所有备份立即同步

### 安全与隐私

- **锁定**：无操作自动锁定；隐藏到托盘 / 最小化 / 系统锁屏 / 睡眠 / 退出时可选自动锁定；锁定后清空内存密钥并尝试 `VirtualLock`、清空本应用复制到剪贴板的剪贴板内容（若期间用户复制了其他内容则保留，不误删）
- **主密码**：强度提示、提示语经 DPAPI 加密保存、连续输错临时冷却并持久化到 `lockout.dat`（重启仍生效）；修改主密码时先生成 pre-change 快照，再用新密码重新加密本地保险库与全部历史备份
- **解锁方式**：主密码、Windows Hello（DPAPI 保护，需本机 Windows 账户）、一次性 24 位恢复密钥（只显示一次，**使用后立即失效**，修改主密码 / 恢复备份后失效）
- **剪贴板保护**：复制验证码默认 30 秒自动清空（被替换则不动）；锁定 / 退出 / 托盘中锁定时只清空仍是本应用最近复制的那段文本（记住最近复制内容，用户后来复制的其他文本不会被误删；紧急销毁仍无条件清空）；不写入 Windows 剪贴板历史 / 云剪贴板；界面右下角实时显示「剪贴板将在 N 秒后清空」倒计时，锁定时一并隐藏；切回应用时若检测到剪贴板里有 `otpauth://`、Google 迁移链接或 TwoFA 加密分享内容，会弹出「导入」提示（只比较不可逆指纹，不展示或记录内容）
- **显示保护**：隐私模式遮住验证码（悬停 / 点击显示）、验证码最后 2 秒禁止复制、防截屏（`SetWindowDisplayAffinity`）
- **多保险库**：每个保险库独立主密码、加密文件与备份目录，可创建 / 切换 / 重命名 / 删除；右键账户可「移动到其他保险库…」（输入目标保险库主密码，先校验解密成功再移动，移动前为当前保险库留快照；目标已有同 ID 账户时自动分配新 ID）
  - **诱饵保险库**：安全页可创建独立密码的诱饵保险库；锁定时输入诱饵密码进入诱饵保险库（隐藏真实保险库列表、额外备份目录、密码提示与 WebDAV / S3 面板），输入真实主密码返回真实保险库；诱饵保险库不写入额外备份目录、不自动上传、不允许异地备份与管理保险库
- **`.2fa` 文件关联**：NSIS 安装包注册 `.2fa` 关联；双击 / 拖到 exe 上启动，或应用已运行时再打开 `.2fa`，会自动弹出备份恢复流程（锁定状态下先解锁，安装向导界面则直接进入恢复；若当前有弹窗会等待关闭后自动打开）
- **本地 API 与局域网**（默认全部关闭）
  - 本地 API：`127.0.0.1` + 随机令牌（仅接受 `Authorization: Bearer` 或 `X-TwoFA-Token` 请求头，不再接受 URL 查询参数），分**管理令牌**（全部权限）与**只读令牌**（仅 `/api/codes`、`/api/status`、`/api/version`；`/api/lock`、`/api/backup-now`、`/api/vaults` 返回 `403 insufficient scope`；常量时间比较，可分别重置）；`/api/version` 返回能力与作用域列表；配套 `browser-extension/`（Chrome / Edge / Firefox 109+ MV3 扩展，Bearer 认证、优先当前站点匹配、记住最近使用账户并优先排序、倒计时、自动填充，推荐填只读令牌）与 `scripts/twofa-cli.ps1`（`-Action codes|status|version|lock|backup-now|vaults`，支持 `-Query`、`-Copy`、`-Json`、`-List`；可用 `-Token <令牌> -SaveToken` 通过 Windows DPAPI 保存到 `cli-token.dpapi`，`-ForgetToken` 清除）
  - 局域网看码：手机浏览器打开 `http://<本机IP>:<端口>`（可开启**局域网上 HTTPS**，使用自签名证书），用 6 位配对码查看动态码或下载加密备份；仅允许私网来源；配对成功后使用 `HttpOnly; SameSite=Strict` Cookie 会话（令牌不落 URL / 页面脚本，令牌登录接口需登录态 + 404/401 统一响应），可开启「局域网新设备配对需要电脑端确认」（手机提交正确配对码后电脑弹出确认窗口，显示来源 IP 与设备信息，约 60 秒内允许 / 拒绝，关闭或超时自动拒绝并写审计；手机端显示「等待电脑确认…」）；安全页可查看已配对设备列表（显示友好的系统 / 浏览器名称）并单独 / 全部踢出，也可显示「配对二维码」、HTTPS 证书指纹、复制指纹与导出证书（PEM），页面提供 `manifest.webmanifest`、`icon.svg` 与 `sw.js`（Service Worker 不缓存 `/api/`），支持手动刷新、点击复制、倒计时进度条与「添加到主屏幕」作为移动端 PWA 伴侣（开启 HTTPS 并信任自签名证书后 Service Worker 可正常使用；HTTP 下部分浏览器只添加为快捷方式）
- **主窗口 CSP**：桌面应用主窗口设置严格内容安全策略（`default-src 'self'`、`script-src 'self'`、`connect-src 'self' ipc: http://ipc.localhost https://ipc.localhost`、`img-src 'self' data: blob:`、`style-src 'self' 'unsafe-inline'`、禁用 frame / object / base-uri 外链），与本地 API / 局域网页面的安全头一致
- **HTTP 安全头**：本地 API 与局域网页面统一附加 `X-Content-Type-Options: nosniff`、`X-Frame-Options: DENY`、`Referrer-Policy: no-referrer`，HTML 页面附加 CSP（`default-src 'self'` 等），CORS 只放行 `Content-Type, Authorization, X-TwoFA-Token`
- **审计与诊断**：本地 JSON Lines 审计日志（不记录密钥 / 动态码）带 SHA256 哈希链（`prev` + `hash`）与尾部锚点，超过 5 MB 自动轮转；安全页可一键校验链完整性并导出、查看账户时间线；离线健康检查（过短 / 非常规密钥、长期未使用、重复密钥）；诊断日志、崩溃摘要 `crash.log`、时间偏差检测；**紧急销毁 / 恐慌模式**（需重新验证主密码 + 二次确认 + 输入「永久销毁」后清空内存密钥并覆写删除保险库、全部备份、配置、审计与诊断日志）
- **敏感操作二次验证**：明文 CSV / JSON / Aegis / 2FAS 导出与紧急销毁前需重新输入主密码（2 分钟内免重复）
- **Steam 工具入口**：Steam 账户卡片操作栏与右键菜单可直接打开「Steam 账号工具」并预选当前账户；加密分享的临时密码输入框改为密码类型输入（不回显）；主密码输入框检测 Caps Lock 并给出提示
- **发布脚本**：`scripts/release.ps1` 构建安装包、生成 `dist/SHA256SUMS.txt`、`dist/release.json` 与 `dist/TwoFA-portable-<版本>.zip` 便携版（含 `twofa.exe`、`uninstall.exe`、文档与 `browser-extension/`），不自动上传
- **配置与回滚防护**：损坏的 `config.json` 自动备份为 `config.corrupt-*.json` 并自愈；保险库 `seq` 序号检测旧文件回滚并提示；密码提示语、WebDAV 密码与 S3 Secret Key 经 DPAPI 保护
- **离线生成器**：本机生成随机强密码 / 恢复码 / Base32 密钥，不保存
- **多帧动态二维码**：加密分享 / 聚合迁移二维码内容超过 600 字符时自动拆分为 `twofa-qr:v1:<id>:<index>:<total>:<chunk>` 多帧轮播，摄像头扫码端显示「已收集 i / n 帧」，集齐后自动拼接导入
- **界面增强**：二维码保存 PNG（白底黑码 + 静区）、A4 二维码迁移单打印 / 另存 PDF；命令面板、右键菜单、智能分组、撤销提示、列表密度、重置窗口位置、清理临时文件
- **便携模式**：`--portable` 或 `--data-dir=<目录>`
- **Steam 登录添加的联网边界**：会主动联网的功能只有「Steam 登录添加 / Steam 账号工具」「启动与手动检查更新」「时间偏差」「WebDAV / S3 备份」；Steam 登录只连接 Steam 官方接口，验证码与密钥不会发送给任何第三方，生成的 `shared_secret` 只加密保存在本机保险库与备份中
- **内置自动更新**：默认从 GitHub（`kaynai1/twofa`）Releases 检查新版本，启动后弹窗提示下载安装（可跳过该版本）；更新包下载后校验 SHA256；`github.com` 直连不通时自动改走 `api.github.com` 资产接口；「关于 → 检查更新」可手动检查或自填更新源覆盖

### 桌面集成与界面

- **系统托盘**：关闭主窗口缩到托盘；托盘菜单支持打开 / 迷你悬浮窗 / 锁定 / 退出；再次运行 exe 会唤起已有窗口
- **迷你悬浮窗**：始终置顶的紧凑快速面板，点击账户即可复制验证码
- **全局快捷键**：默认 `Ctrl+Alt+T` 呼出窗口、`Ctrl+Alt+L` 锁定、`Ctrl+Alt+F` 快速搜索；可在安全页自定义并显示注册失败原因
- **窗口**：记忆窗口位置与大小、开机自启到托盘、启动最小化、主窗口始终置顶
- **应用内快捷键**：`/` 或 `Ctrl+F` 搜索、`Ctrl+N` 添加、`Ctrl+L` 锁定、`Ctrl+B` 复制用户名、`Ctrl+E` 导出、`Ctrl+ +/-/0` 缩放、`↑` / `↓` 选择、`Enter` 复制、`Esc` 清空 / 关闭弹窗
- **外观**：浅色 / 深色 / 跟随系统、主题色、背景风格（纯色 / 柔和渐变 / 网格 / 自定义背景图）、界面缩放、减少动画、高对比度、简体中文 / English
- **布局**：桌面软件布局（Tauri 无边框窗口 + 自绘标题栏与窗口按钮、左侧导航、宽屏列表与独立设置页）；浅色扁平风格配红色强调色：左侧栏包含品牌、搜索框、导航、验证库条目和底部备份状态 / 锁定按钮（可收起）；主区域顶部显示日期与时段问候语；右上角为圆形主题按钮和胶囊形窗口控制按钮；列表使用白色圆角卡片，底部为悬浮状态条

## 界面预览

| 浅色 | 深色 |
| --- | --- |
| ![浅色主界面](screenshots/main.png) | ![深色主界面](screenshots/main-dark.png) |
| ![备份与恢复](screenshots/settings.png) | ![深色备份与恢复](screenshots/settings-dark.png) |
| ![安全设置](screenshots/security.png) | ![深色安全设置](screenshots/security-dark.png) |

| Steam 账号登录添加 |
| --- |
| ![Steam 登录添加](screenshots/steam-login.png) |

## 安装

从 [Releases](https://github.com/kaynai1/twofa/releases/latest) 下载 `TwoFA_0.1.3_x64-setup.exe` 并运行；或使用本地构建产物：

```
src-tauri\target\release\bundle\nsis\TwoFA_0.1.3_x64-setup.exe
```

按提示安装（当前用户，无需管理员）。首次启动会要求创建主密码，可填写主密码提示语并选择额外备份目录。

> 主密码无法找回，请务必牢记；建议创建保险库后立即在「安全」页生成一次性恢复密钥并离线保存。

> 点窗口右上角关闭按钮会把应用缩到系统托盘；要完全退出请右键托盘图标（或托盘菜单）选择「退出 TwoFA」。

## 从备份恢复（换电脑）

1. 在新电脑安装 TwoFA（或直接运行 `twofa.exe`）。
2. 启动后选择「从备份文件恢复…」，或进入「备份与恢复 → 从备份文件恢复…」；也可以把 `.2fa` 文件直接拖进窗口。
3. 选择备份文件（如 `twofa-latest.2fa` 或 `twofa-YYYYMMDD-HHMMSS.2fa`），输入该备份的主密码；可选设置新的主密码。
4. 恢复完成即自动解锁；之后所有备份都会立即同步。

建议至少添加一个**不在本机硬盘上**的备份目录（云盘同步盘或移动硬盘），否则电脑损坏时本机备份也会一起丢失。

## 数据位置

| 内容 | 路径 |
| --- | --- |
| 加密保险库 | `%APPDATA%\com.twofa.app\vault.2fa`（多保险库为 `vault-<id>.2fa`） |
| 默认备份 | `%APPDATA%\com.twofa.app\backups\`（多保险库为 `backups-<id>\`） |
| 非敏感配置 | `%APPDATA%\com.twofa.app\config.json` |
| 审计日志 | `%APPDATA%\com.twofa.app\audit.log` |
| 诊断日志 | `%APPDATA%\com.twofa.app\logs\twofa.log` |

`config.json` 只保存备份目录、自动锁定时间、界面偏好、恢复密钥密文与令牌等，不含明文密钥。

## 备份文件格式

```
偏移  内容
0..8  魔数 "TWOFA01\n"
8     KDF 标识（1 = Argon2id）
9..21 m_cost / t_cost / p_cost（小端 u32）
21..37 salt (16)
37..49 nonce (12)
49..   AES-256-GCM 密文（尾部 16 字节认证标签）
```

密钥由密码 + salt 经 Argon2id 派生；AAD 覆盖文件头与 KDF 参数，参数被篡改会解密失败。
备份文件与本地保险库是同一种格式，所以备份可以独立恢复。修改主密码会重新加密本地保险库与全部历史备份；恢复旧密码备份后可再用「修改主密码」统一重新加密。

## 构建

需要 Rust（MSVC 工具链）、Node.js 和 Visual Studio Build Tools。

```
scripts\build.bat build
```

产物：

- 可执行文件：`src-tauri\target\release\twofa.exe`
- 安装包：`src-tauri\target\release\bundle\nsis\TwoFA_0.1.3_x64-setup.exe`

开发运行：

```
scripts\build.bat dev
```

## 测试

后端单元测试（TOTP / HOTP / Steam 标准向量与 Steam 密钥编码一致性、加密往返与篡改检测、备份轮转、otpauth 解析、批量与迁移解析、多保险库 / 恢复密钥 / 回收站 / 备份回退、Shamir 分片 / Base32 / 随机生成器 / API 令牌作用域 / WebDAV 文件名与目录解析 / 局域网 TLS 证书生成与握手 / 局域网 Cookie 会话注册与踢出 / 配对桌面确认状态流转 / Steam 登录链接提取 / 跨保险库移动账户 / S3 SigV4 辅助函数与列表解析 / 剪贴板匹配清空判定 / 远端旧快照保留规划 / 表单动态码预览（TOTP / HOTP / Steam）/ LastPass / 1Password / Bitwarden CSV 与多行 CSV 解析 / 远端自动备份退避 / 定时快照判定 / 诱饵保险库切换与隔离 / 畸形加密输入模糊测试 / Windows 代理地址解析等 41 项）：

```
scripts\cargo.bat test
```

界面端到端测试（真实 WebView2 主窗口，通过 CDP 驱动；21 项主流程 + 9 项备份/自动锁定 + 38 项新功能 + 35 项批次功能与本地 Mock WebDAV/S3 联调）：

```
$env:APPDATA = 'D:\twofa\.test-appdata'
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\launch-test.ps1
node scripts\ui-test.mjs
node scripts\extra-test.mjs
node scripts\feature-test.mjs
node scripts\batch-test.mjs
```

桌面特性测试（关闭到托盘、单实例唤起、全局快捷键 `Ctrl+Alt+T` / `Ctrl+Alt+L`、剪贴板 30 秒自动清空及替换后不清空；约 70 秒）：

```
node scripts\desktop-test.mjs
```

截图（亮色 / 暗色 / 锁屏）：

```
node scripts\shot.mjs
```

测试会创建临时保险库（主密码 `test-pass-1234`，数据目录 `D:\twofa\.test-appdata`），验证完成后可删除 `.test-appdata`、`.test-extra` 以免占用真实数据。

## 发布新版本

推荐走 GitHub Actions 自动发布（`.github/workflows/release.yml`）：

1. 修改 `src-tauri/Cargo.toml` 与 `src-tauri/tauri.conf.json` 的 `version`，并在 `CHANGELOG.md` 顶部记录该版本。
2. 提交并推送代码。若 `github.com:443` 被阻断，用 Git Data API 推送并同时打标签（标签必须是 `v<版本>`，否则工作流会因版本不一致失败）：

```
py -3 scripts\push_via_api.py --tag v0.1.3
```

3. 推送 `v*` 标签后，Actions 会在 `windows-latest` 上跑单测、`tauri build --bundles nsis`、`scripts\release.ps1 -SkipBuild`，自动生成 `latest.json`（取 `CHANGELOG.md` 对应版本小节作更新说明）并创建 Release，上传安装包、便携包、`latest.json` 与 `SHA256SUMS.txt`。若 Release 已存在（重新打标签或重跑），会更新说明并覆盖资产。

也可以本地手动发布：`scripts\build.bat build` → `powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -SkipBuild` → 推送代码 → 在 GitHub 创建 Release（tag `v<版本>`）并上传安装包、便携包和 `latest.json`。`latest.json` 格式：

```json
{
  "version": "0.1.3",
  "url": "https://github.com/kaynai1/twofa/releases/download/v0.1.3/TwoFA_0.1.3_x64-setup.exe",
  "sha256": "<安装包 SHA256>",
  "notes": "更新说明",
  "page": "https://github.com/kaynai1/twofa/releases/tag/v0.1.3"
}
```

客户端更新检查优先用 GitHub Release API（自动取资产直链与 `digest`），因此即使不传 `latest.json` 也能工作；`latest.json` 是兜底源。

## 文档

- 安全策略：[SECURITY.md](SECURITY.md)
- 威胁模型：[docs/threat-model.md](docs/threat-model.md)
- 密钥文件第二因素设计评估：[docs/keyfile-design.md](docs/keyfile-design.md)
- 发布与人工验收清单：[docs/release-checklist.md](docs/release-checklist.md)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)
- 官网源码：[docs/index.html](docs/index.html)（首页）、[docs/download/index.html](docs/download/index.html)（下载页）、[docs/site.css](docs/site.css)；线上 <https://kaynai1.github.io/twofa/>

## 已知限制

- 主要面向 Windows（依赖 WebView2、Windows 剪贴板、DPAPI、Windows Hello 与资源管理器）；macOS / Linux 已提供非 Windows 回退代码、CI 配置（`.github/workflows/cross-platform.yml`）与说明（`docs/platforms.md`），但尚未在本机实测。
- FIDO2 / YubiKey 尚未启用（本机无硬件可测，设计与落地步骤见 `docs/fido2-yubikey.md`）；Windows Hello 与摄像头扫码的真实硬件流程尚未在本机逐项验证。
- 安装包尚未做代码签名（没有证书）；可提供证书后用 `scripts/sign-release.ps1` 签名。
- 移动端：原生 Android / iOS 应用未包含在本次构建中；可行伴侣形态为局域网 PWA（见 `docs/platforms.md`）。
- 应用自身没有云同步；异地备份依赖你选择的云盘同步目录或手动导出。
- **Steam 高级功能**：应用内移除令牌、转移手机令牌、批准登录、交易确认已实现并通过编译与单测；账户卡片与右键菜单均提供「Steam 工具」入口并预选该账户，但依赖真实 Steam 账号与手机令牌，**未在自动化测试中跑通真实账号流程**；旧版本添加或手动导入的账户缺少 `identity_secret` / `device_id`，需要重新绑定后才能使用交易确认等工具；Steam 对操作频率、手机号绑定与账号状态有限制，错误会原样提示。
- Aegis / 2FAS 互操作导出为按公开格式尽力生成的明文 JSON，未逐一与对应 App 实测导入；导入 1Password 等更多 CSV 变体也未新增专门解析。
- 2026-12-15 大批量增强与后续追加功能（含令牌作用域、WebDAV / S3 备份与清理、局域网 HTTPS / Cookie 会话、CSP、剪贴板按内容清空、服务模板、实时动态码预览、大屏验证码、CSV 增强、自动上传重试队列、定时快照、多帧动态二维码、诱饵保险库等）已通过 39 项 Rust 单测、`node --check`、release 构建与 WebView2 CDP 端到端测试；WebDAV / S3 仅通过本地 Mock 服务器（含 SigV4 请求头检查、失败退避与自动补传）验证，未连接真实云服务账号。
- 密钥文件第二因素（keyfile）暂未启用：需要把 token 派生贯穿解锁、sudo、修改密码、恢复备份、跨保险库移动等所有密码入口，设计与分阶段迁移步骤见 `docs/keyfile-design.md`。
- 仍未完成或需要外部条件：TPM 封装、FIDO2 / YubiKey、正式代码签名、Windows ARM64 原生安装包、macOS / Linux 真机验证、原生 Android / iOS、端到端加密增量同步、真实 Steam 账号全流程、真实 WebDAV / S3 云服务账号、真实摄像头 / Windows Hello / 手机浏览器 HTTPS 证书信任硬件复测。
- Steam 登录添加需要联网访问 Steam 官方接口；如果账号已绑定其他 Steam 令牌，需要先在 Steam 中移除或转移；如果 Steam 要求先绑定手机号，需要先在 Steam 完成手机号验证。自动化测试未使用真实 Steam 账号跑通完整绑定流程（已验证界面流程、错误分支、IPC 命令与密钥编码一致性）。
