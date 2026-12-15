# 密钥文件第二因素（Keyfile）设计评估

当前版本**未启用**密钥文件第二因素。本文记录原因与落地所需的改动范围，避免以「应用层校验」冒充真实第二因素。

## 目标

用户选择一个离线文件（建议随机 32 字节的密钥文件），解锁时必须同时提供主密码与该文件；只有保险库密文或只有密码都无法离线暴力破解。

## 推荐方案

1. 定义派生输入 `effective_password = format!("{}:{}", password, hex(sha256(keyfile_bytes)))`，沿用现有 Argon2id + AES-256-GCM 信封格式（无需改文件格式）。
2. `Config` 新增 `keyfile_required: bool`；不保存文件内容或哈希，解锁界面在启用时显示密钥文件选择框，由前端用 WebCrypto 计算 SHA-256 token 传给后端。
3. 启用 / 停用密钥文件时复用 `change_password` 的流程：先写 pre-change 快照，校验当前密钥，然后用新 salt + 新派生密钥重新加密本地保险库、默认备份目录与额外备份目录内全部 `.2fa` 文件，并记录失败文件列表。
4. 启用时必须清除 `recovery_blob` 并关闭 Windows Hello（二者当前直接保存 / 包装 vault key，会绕过第二因素）。
5. 解锁：`unlock_vault` 接受可选 `keyfile_token`，启用时拼接后走现有 `Core::unlock`；损坏配置 / 丢失密钥文件时只能通过备份与旧密码恢复，因此需要明确提示用户离线保管密钥文件。

## 必须同步改造的入口（为何暂未上线）

- 解锁界面（含恢复密钥 / Windows Hello 绕过路径）。
- `verify_master_password`（sudo 二次验证）：所有导出与紧急销毁弹窗都需要密钥文件输入。
- `change_password`：旧密码校验和新密钥派生都需 token；还要决定是否允许同时更换密钥文件。
- 恢复备份全链路：`restore_backup`、`preview_restore_backup`、`list_backup_accounts`、`restore_snapshot`、`restore_account_from_backup`、`diff_snapshot` 及其密码弹窗。
- 多保险库：`move_account_to_vault` 校验目标密码时若目标保险库启用 keyfile，需要目标 keyfile token。
- 远程备份与外部恢复说明、备份页文案、CLI / 本地 API（API 本身不解密用户主密码，但恢复命令等价影响）。

在上述入口全部改造并针对「启用 -> 改密码 -> 恢复旧快照 -> 停用」形成端到端测试前，不提供半成品开关，避免用户误以为已受第二因素保护或丢失历史快照访问能力。
