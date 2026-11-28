use std::{os::windows::ffi::OsStrExt, path::Path, ptr};
use windows_sys::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName},
};

/// Select the actual shell item in Explorer, including a directory selected in its parent.
pub(crate) fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    let name: Vec<_> = dunce::simplified(&path)
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    std::thread::spawn(move || unsafe {
        let initialized = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if initialized < 0 {
            return Err(format!("无法初始化资源管理器（{initialized:#x}）"));
        }
        let mut item = ptr::null_mut();
        let parsed = SHParseDisplayName(
            name.as_ptr(),
            ptr::null_mut(),
            &mut item,
            0,
            ptr::null_mut(),
        );
        let status = if parsed >= 0 {
            let status = SHOpenFolderAndSelectItems(item, 0, ptr::null(), 0);
            CoTaskMemFree(item.cast());
            status
        } else {
            parsed
        };
        CoUninitialize();
        if status < 0 {
            Err(format!("资源管理器无法定位此项（{status:#x}）"))
        } else {
            Ok(())
        }
    })
    .join()
    .map_err(|_| "资源管理器调用中断".to_owned())?
}

pub(crate) fn clipboard_files() -> Result<Vec<std::path::PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        System::{
            DataExchange::{
                CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
            },
            Ole::CF_HDROP,
        },
        UI::Shell::DragQueryFileW,
    };
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.into()) == 0 {
            return Ok(vec![]);
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let handle = GetClipboardData(CF_HDROP.into());
        let result = if handle.is_null() {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            let count = DragQueryFileW(handle, u32::MAX, ptr::null_mut(), 0);
            let mut paths = Vec::new();
            for index in 0..count {
                let len = DragQueryFileW(handle, index, ptr::null_mut(), 0);
                let mut buf = vec![0; len as usize + 1];
                let copied = DragQueryFileW(handle, index, buf.as_mut_ptr(), len + 1);
                if copied > 0 {
                    paths.push(std::ffi::OsString::from_wide(&buf[..copied as usize]).into());
                }
            }
            Ok(paths)
        };
        CloseClipboard();
        result
    }
}
