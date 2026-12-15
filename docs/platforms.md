# 跨平台与移动端伴侣说明

## Windows（主要目标）

完整功能在 Windows 上构建与验证。构建与测试命令见 `README.md`。

## macOS / Linux

- 源码中已对非 Windows 平台做了回退：
  - 剪贴板不调用 Windows API（`arboard` 跨平台）；
  - DPAPI / Windows Hello / 防截屏 / 注册表自启等在非 Windows 分支返回明确错误或跳过；
  - 局域网与本地 API 使用标准 `TcpListener`，跨平台可用。
- `.github/workflows/cross-platform.yml` 会在 Ubuntu 22.04 与 macOS 14 上执行 `cargo test` 与 `cargo check`，以及前端语法检查。
- **本机（Windows）没有构建或实测过 macOS / Linux 安装包**。要发布这两个平台：
  1. 在对应平台安装 Tauri 依赖（Linux 需要 `libwebkit2gtk-4.1-dev` 等）。
  2. 运行 `cargo tauri build`（需要 `@tauri-apps/cli`）。
  3. 补全托盘/热键/防截屏等平台差异测试。
- Tauri 在 macOS/Linux 上仍依赖系统 WebView（WKWebView / WebKitGTK），摄像头扫码、拖拽路径与 Windows 路径格式不同，需要逐项实机验证。

## 移动端伴侣

原生 Android / iOS 应用未包含在此仓库的当前构建中。可行的伴侣形态已经落地为**局域网 PWA**：

1. 电脑端在「安全 → 本地 API 与局域网」启用局域网看码，手机与电脑连接同一 Wi-Fi。
2. 手机扫描「配对二维码」或手动打开局域网地址，输入 6 位配对码。
3. 浏览器菜单选择「添加到主屏幕」。
   - 页面提供 `manifest.webmanifest`、`icon.svg` 与 `sw.js`（仅缓存页面外壳，**绝不缓存 `/api/` 请求**）。
   - 注意：Chrome 在非 HTTPS 的局域网 IP 上通常不会把 Service Worker 视为可安装 PWA，此时会作为普通快捷方式添加；看码、复制、手动刷新与倒计时进度条仍可正常使用。在 TwoFA 安全页开启「局域网上启用 HTTPS（自签名证书）」后可导出证书并在手机安装/信任，届时配对码与会话加密传输且 Service Worker 生效（首次访问浏览器会提示自签名证书不受信任，需手动确认继续或安装导出的 PEM 证书）。
4. 该页面可查看动态码、点击复制、手动刷新、退出配对，以及下载最新加密备份文件用于迁移。

如果需要原生 App 级体验（后台推送、扫码迁移、离线备份解密），可以在现有加密格式（`TWOFA01` Argon2id+AES-256-GCM）上实现，但需要在 Xcode / Android Studio 环境中构建并实机测试，本机无法完成。
