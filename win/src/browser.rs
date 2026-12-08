//! Detects browsers, whose address bars select an inline suggestion after the caret.
//! The first Backspace then only removes that suggestion, so edits must clear it first.

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

/// Executable names of browsers with inline address-bar completion ("browser.exe" is Coc Coc).
const BROWSERS: [&str; 7] =
    ["msedge.exe", "chrome.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "browser.exe"];

pub fn is_browser_exe(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_ascii_lowercase();
    BROWSERS.contains(&name.as_str())
}

/// True when `window` belongs to a browser. Unknown processes (e.g. elevated ones) count as not.
pub fn window_is_browser(window: HWND) -> bool {
    process_path(window).is_some_and(|path| is_browser_exe(Path::new(&path)))
}

fn process_path(window: HWND) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: the calls only read process information; the handle is closed before returning.
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_browsers_by_file_name() {
        assert!(is_browser_exe(Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")));
        assert!(is_browser_exe(Path::new(r"C:\x\Chrome.EXE")));
        assert!(!is_browser_exe(Path::new(r"C:\Windows\notepad.exe")));
        assert!(!is_browser_exe(Path::new("")));
    }

    #[test]
    fn no_window_is_not_a_browser() {
        assert!(!window_is_browser(std::ptr::null_mut()));
    }
}
