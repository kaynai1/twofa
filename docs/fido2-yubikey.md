# FIDO2 / YubiKey 支持评估（尚未启用）

本构建**没有**启用 FIDO2 / YubiKey 解锁或第二因素。本机没有可测试的硬件密钥，WebView2 上实现 `hmac-secret` / PRF 也需要额外的 CTAP2 桥接，因此在未实测硬件的情况下不放入主流程。

## 目前可用的替代解锁方式

- 主密码（Argon2id + AES-256-GCM）
- Windows Hello（DPAPI 保护，PIN / 指纹 / 人脸）
- 一次性 24 位恢复密钥（可拆分为 Shamir 分片）

## 后续实现方案（如果要做）

1. **用途**：把 32 字节保险库密钥用一个由硬件派生的密钥包裹（类似 `hello_blob`），解锁时要求插入 YubiKey 并触摸。
2. **协议**：
   - 通过 WebAuthn 的 `hmac-secret` 扩展（`hmacCreateSecret: true`）配合固定 salt 派生 32 字节；
   - WebView2 的 WebAuthn 依赖 Windows Hello 凭据提供程序，漫游认证器（YubiKey）支持取决于 Windows 版本与浏览器策略；更稳妥的是用 Rust 侧直接调用 CTAP2 over HID（如 `ctap-hid-fido2` / `fido2-ctap` crate）。
3. **存储**：`config.json` 只保存凭据 ID、salt、公钥与包裹后的 `fido_blob`（DPAPI 不必再包一层），绝不保存任何硬件密钥。
4. **流程**：启用时要求已有主密码解锁 → 注册硬件 → 用硬件派生密钥 + AES-GCM 包裹当前保险库密钥 → 解锁时 `security::verify_*` 成功后解包，失败计入 `record_failure` 冷却。
5. **回退**：主密码 / 恢复密钥始终保留，硬件丢失时用主密码解锁并重新绑定。
6. **测试清单**：真实 YubiKey 5 / 国产 FIDO2 Key、拔插重试、Windows Hello 冲突、休眠恢复、错误 PIN 次数限制。

在硬件与测试条件具备前，UI 中只保留说明，不提供半成品开关。
