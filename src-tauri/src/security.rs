//! 平台安全辅助：Windows Hello、DPAPI 保护密钥、内存锁定、剪贴板隐私标记。

use data_encoding::BASE64;

#[cfg(windows)]
pub fn lock_memory(bytes: &[u8]) {
    use windows_sys::Win32::System::Memory::VirtualLock;
    if bytes.is_empty() {
        return;
    }
    unsafe {
        let _ = VirtualLock(bytes.as_ptr() as *const core::ffi::c_void, bytes.len());
    }
}

#[cfg(not(windows))]
pub fn lock_memory(_bytes: &[u8]) {}

#[cfg(windows)]
pub fn init_hardening() {
    // 减少系统崩溃对话框 / 错误框，并禁止系统为进程生成完整内存转储（尽力而为）
    use windows_sys::Win32::System::Diagnostics::Debug::SetErrorMode;
    unsafe {
        let _ = SetErrorMode(0x0001 | 0x0002); // SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX
    }
    let _ = set_local_dumps_disabled();
}

#[cfg(windows)]
fn set_local_dumps_disabled() -> Result<(), ()> {
    // 仅写 HKCU 下的 WER 设置，避免创建崩溃转储文件
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\Windows Error Reporting\LocalDumps\twofa.exe")
        .map_err(|_| ())?;
    let _ = key.set_value("DumpType", &0u32);
    Ok(())
}

#[cfg(not(windows))]
pub fn init_hardening() {}

// ---------------------------------------------------------------------------
// DPAPI
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn protect_bytes(data: &[u8]) -> Result<String, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    // CRYPTPROTECT_UI_FORBIDDEN = 0x1
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &mut input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0x1,
            &mut output,
        )
    };
    if ok == 0 {
        return Err("Windows 数据保护（DPAPI）加密失败".into());
    }
    let out = unsafe {
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let v = slice.to_vec();
        let _ = LocalFree(output.pbData as *mut core::ffi::c_void);
        v
    };
    Ok(BASE64.encode(&out))
}

#[cfg(windows)]
pub fn unprotect_bytes(b64: &str) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let data = BASE64
        .decode(b64.as_bytes())
        .map_err(|_| "Windows 数据保护数据损坏".to_string())?;
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &mut input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0x1,
            &mut output,
        )
    };
    if ok == 0 {
        return Err("Windows 数据保护（DPAPI）解密失败（可能换了 Windows 账户或电脑）".into());
    }
    let out = unsafe {
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let v = slice.to_vec();
        let _ = LocalFree(output.pbData as *mut core::ffi::c_void);
        v
    };
    Ok(out)
}

#[cfg(not(windows))]
pub fn protect_bytes(_data: &[u8]) -> Result<String, String> {
    Err("当前平台不支持 DPAPI".into())
}

#[cfg(not(windows))]
pub fn unprotect_bytes(_b64: &str) -> Result<Vec<u8>, String> {
    Err("当前平台不支持 DPAPI".into())
}

// ---------------------------------------------------------------------------
// Windows Hello
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn clone(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn noop(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = Box::pin(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::sleep(std::time::Duration::from_millis(15)),
        }
    }
}

#[cfg(windows)]
pub fn hello_available() -> Result<bool, String> {
    use windows::Security::Credentials::UI::{UserConsentVerifier, UserConsentVerifierAvailability};
    let op = UserConsentVerifier::CheckAvailabilityAsync()
        .map_err(|e| format!("Windows Hello 不可用: {e}"))?;
    let avail = block_on(std::future::IntoFuture::into_future(op)).map_err(|e| format!("Windows Hello 检查失败: {e}"))?;
    Ok(avail == UserConsentVerifierAvailability::Available)
}

#[cfg(not(windows))]
pub fn hello_available() -> Result<bool, String> {
    Ok(false)
}

#[cfg(windows)]
pub fn verify_hello(reason: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Security::Credentials::UI::{UserConsentVerifier, UserConsentVerificationResult};
    let avail = UserConsentVerifier::CheckAvailabilityAsync()
        .map_err(|e| format!("Windows Hello 不可用: {e}"))?;
    let avail = block_on(std::future::IntoFuture::into_future(avail)).map_err(|e| format!("Windows Hello 检查失败: {e}"))?;
    use windows::Security::Credentials::UI::UserConsentVerifierAvailability;
    if avail != UserConsentVerifierAvailability::Available {
        return Err("此设备未配置 Windows Hello（PIN / 指纹 / 人脸），请先在系统设置中配置".into());
    }
    let op = UserConsentVerifier::RequestVerificationAsync(&HSTRING::from(reason))
        .map_err(|e| format!("Windows Hello 请求失败: {e}"))?;
    let res = block_on(std::future::IntoFuture::into_future(op)).map_err(|e| format!("Windows Hello 验证失败: {e}"))?;
    if res == UserConsentVerificationResult::Verified {
        Ok(())
    } else if res == UserConsentVerificationResult::Canceled {
        Err("已取消 Windows Hello 验证".into())
    } else {
        Err("Windows Hello 验证未通过".into())
    }
}

#[cfg(not(windows))]
pub fn verify_hello(_reason: &str) -> Result<(), String> {
    Err("当前平台不支持 Windows Hello".into())
}

// ---------------------------------------------------------------------------
// 剪贴板隐私标记（不进入 Windows 剪贴板历史 / 云同步）
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn mark_clipboard_private() {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let formats = [
        "CanIncludeInClipboardHistory",
        "CanUploadToCloudClipboard",
        "ExcludeClipboardContentFromMonitorProcessing",
    ];
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return;
        }
        for name in formats {
            let w = wide(name);
            let fmt = RegisterClipboardFormatW(w.as_ptr());
            if fmt == 0 {
                continue;
            }
            let handle = GlobalAlloc(GMEM_MOVEABLE, 4);
            if handle.is_null() {
                continue;
            }
            let ptr = GlobalLock(handle);
            if !ptr.is_null() {
                *(ptr as *mut u32) = 0;
                GlobalUnlock(handle);
                if SetClipboardData(fmt, handle).is_null() {
                    let _ = GlobalFree(handle);
                }
            } else {
                let _ = GlobalFree(handle);
            }
        }
        CloseClipboard();
    }
}

#[cfg(not(windows))]
pub fn mark_clipboard_private() {}
