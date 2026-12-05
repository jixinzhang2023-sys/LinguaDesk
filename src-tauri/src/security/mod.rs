use crate::core::error::AppError;
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND},
    Security::Credentials::*,
};
use zeroize::Zeroizing;

const TARGET: windows_sys::core::PCWSTR = windows_sys::w!("LinguaDesk/Qwen");
pub fn read_key() -> Result<Zeroizing<String>, AppError> {
    let mut entry = std::ptr::null_mut();
    // CredReadW returns one allocated record, valid until CredFree.
    unsafe {
        if CredReadW(TARGET, CRED_TYPE_GENERIC, 0, &mut entry) == 0 {
            return Err(if GetLastError() == ERROR_NOT_FOUND {
                AppError::Validation("请在 Windows 凭据管理器添加 LinguaDesk/Qwen 普通凭据".into())
            } else {
                AppError::Validation("无法读取当前用户的 Windows 凭据".into())
            });
        }
        let record = &*entry;
        let key = if record.CredentialBlob.is_null() || !record.CredentialBlobSize.is_multiple_of(2)
        {
            None
        } else {
            let bytes = std::slice::from_raw_parts(
                record.CredentialBlob,
                record.CredentialBlobSize as usize,
            );
            let utf16: Zeroizing<Vec<u16>> = Zeroizing::new(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect(),
            );
            String::from_utf16(&utf16).ok().map(Zeroizing::new)
        };
        CredFree(entry.cast());
        key.filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or_else(|| AppError::Validation("凭据的密码必须是有效的百炼 API Key".into()))
    }
}

pub fn edit_key(parent: isize) -> crate::core::error::Result<()> {
    let mut name = [0u16; 514];
    for (dst, src) in name.iter_mut().zip("LinguaDesk".encode_utf16()) {
        *dst = src;
    }
    let mut password = Zeroizing::new([0u16; 256]);
    let info = CREDUI_INFOW {
        cbSize: std::mem::size_of::<CREDUI_INFOW>() as u32,
        hwndParent: parent as _,
        pszCaptionText: windows_sys::w!("LinguaDesk · 阿里云百炼"),
        pszMessageText: windows_sys::w!(
            "请在密码栏输入百炼 API Key。凭据仅保存到当前 Windows 用户。"
        ),
        ..Default::default()
    };
    // Both buffers outlive the modal native dialog and subsequent write.
    unsafe {
        let code = CredUIPromptForCredentialsW(
            &info,
            TARGET,
            std::ptr::null(),
            0,
            name.as_mut_ptr(),
            name.len() as _,
            password.as_mut_ptr(),
            password.len() as _,
            std::ptr::null_mut(),
            CREDUI_FLAGS_ALWAYS_SHOW_UI
                | CREDUI_FLAGS_GENERIC_CREDENTIALS
                | CREDUI_FLAGS_DO_NOT_PERSIST
                | CREDUI_FLAGS_KEEP_USERNAME,
        );
        if code == 1223 {
            return Ok(());
        }
        if code != 0 {
            return Err(AppError::Validation("无法打开 Windows 凭据输入窗口".into()));
        }
        let len = password
            .iter()
            .position(|x| *x == 0)
            .unwrap_or(password.len());
        if len == 0 || !password[..len].iter().all(|v| (33..=126).contains(v)) {
            return Err(AppError::Validation("Key 为空或含有无效字符".into()));
        }
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: TARGET.cast_mut(),
            UserName: name.as_mut_ptr(),
            CredentialBlob: password.as_mut_ptr().cast(),
            CredentialBlobSize: (len * 2) as _,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        if CredWriteW(&cred, 0) == 0 {
            return Err(AppError::Validation("写入 Windows 凭据管理器失败".into()));
        }
    }
    Ok(())
}
