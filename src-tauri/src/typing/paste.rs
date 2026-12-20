//! One-shot insertion into a verified native edit control. Never send global keystrokes.
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{EM_GETPASSWORDCHAR, EM_GETSEL, EM_REPLACESEL},
        WindowsAndMessaging::*,
    },
};

#[derive(Debug, PartialEq)]
pub(super) struct Target {
    window: usize,
    field: usize,
    pid: u32,
    tid: u32,
    class: String,
    position: u16,
}

pub(super) fn foreground_handle() -> usize {
    unsafe { GetForegroundWindow() as usize }
}

fn editable(class: &str, style: i32) -> bool {
    matches!(
        class,
        "edit" | "richedit20w" | "richedit50w" | "richeditd2dpt"
    ) && style != 0
        && style & (ES_PASSWORD | ES_READONLY | ES_NUMBER | WS_DISABLED as i32) == 0
}

fn caret(selection: usize) -> Option<u16> {
    // EM_GETSEL returns -1 when either offset doesn't fit in 16 bits.
    let offset = selection as u16;
    (selection < u32::MAX as usize && selection >> 16 == usize::from(offset)).then_some(offset)
}

fn message(field: HWND, code: u32, text: Option<&[u16]>) -> Option<usize> {
    let mut result = 0;
    // Only system messages below WM_USER. The caller excludes our own process.
    let sent = unsafe {
        SendMessageTimeoutW(
            field,
            code,
            usize::from(text.is_some()),
            text.map_or(0, |t| t.as_ptr() as isize),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            150,
            &mut result,
        )
    };
    (sent != 0).then_some(result)
}

impl Target {
    pub(super) fn capture(window: usize) -> Option<Self> {
        if window == 0 || foreground_handle() != window {
            return None;
        }
        let root = window as HWND;
        let mut pid = 0;
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let mut name = [0u16; 64];
        // Query only window identity, control type, style and caret offsets, never the text.
        let (tid, class) = unsafe {
            let tid = GetWindowThreadProcessId(root, &mut pid);
            if tid == 0
                || pid == std::process::id()
                || GetGUIThreadInfo(tid, &mut info) == 0
                || info.hwndActive != root
                || info.hwndFocus.is_null()
                || info.flags != 0 && info.flags != GUI_CARETBLINKING
            {
                return None;
            }
            let field = info.hwndFocus;
            let mut owner = 0;
            if GetWindowThreadProcessId(field, &mut owner) != tid
                || owner != pid
                || GetAncestor(field, GA_ROOT) != root
                || IsWindowVisible(field) == 0
                || IsWindowUnicode(field) == 0
            {
                return None;
            }
            let n = GetClassNameW(field, name.as_mut_ptr(), name.len() as i32);
            let class = String::from_utf16(&name[..n as usize])
                .ok()?
                .to_ascii_lowercase();
            if !editable(&class, GetWindowLongW(field, GWL_STYLE)) {
                return None;
            }
            (tid, class)
        };
        let field = info.hwndFocus;
        if message(field, EM_GETPASSWORDCHAR, None)? != 0 {
            return None;
        }
        let position = caret(message(field, EM_GETSEL, None)?)?;
        if foreground_handle() != window {
            return None;
        }
        Some(Self {
            window,
            field: field as usize,
            pid,
            tid,
            class,
            position,
        })
    }

    pub(super) fn insert(self, text: &str) -> bool {
        let mut pid = 0;
        let root = self.window as HWND;
        let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
        if unsafe { GetWindowThreadProcessId(root, &mut pid) } != self.tid
            || pid != self.pid
            || unsafe { SetForegroundWindow(root) } == 0
        {
            return false;
        }
        // Give the target thread a bounded chance to process foreground activation.
        if message(root, WM_NULL, None).is_none() {
            return false;
        }
        // Keep the clipboard available for manual paste. Never paste arbitrary clipboard data.
        Self::capture(self.window).as_ref() == Some(&self)
            && message(self.field as HWND, EM_REPLACESEL, Some(&wide)).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_paste_roundtrip() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            process::{Command, Stdio},
            thread::sleep,
            time::{Duration, Instant},
        };
        const CHILD: &str = "LINGUADESK_EDIT_FIXTURE";
        if std::env::var_os(CHILD).is_some() {
            // Only the child process owns a window. It is invisible and never takes focus.
            let field = unsafe {
                CreateWindowExW(
                    0,
                    windows_sys::w!("EDIT"),
                    std::ptr::null(),
                    WS_POPUP,
                    0,
                    0,
                    180,
                    32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!field.is_null());
            println!("\nfixture={}", field as usize);
            std::io::stdout().flush().unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut value = [0u16; 32];
            while Instant::now() < deadline {
                let len = unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, field, 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&msg);
                    }
                    GetWindowTextW(field, value.as_mut_ptr(), value.len() as i32)
                };
                if len > 0 {
                    unsafe {
                        DestroyWindow(field);
                    }
                    assert_eq!(String::from_utf16_lossy(&value[..len as usize]), "测试成功");
                    return;
                }
                sleep(Duration::from_millis(5));
            }
            panic!("fixture received no text");
        }
        let mut fixture = Command::new(std::env::current_exe().unwrap())
            .args(["isolated_paste_roundtrip", "--nocapture"])
            .env(CHILD, "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(fixture.stdout.take().unwrap());
        let field = stdout
            .by_ref()
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("fixture=")?.parse::<usize>().ok())
            .unwrap() as HWND;
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(field, &mut pid);
        }
        assert_eq!(pid, fixture.id());
        assert_eq!(message(field, EM_GETPASSWORDCHAR, None), Some(0));
        assert_eq!(message(field, EM_GETSEL, None).and_then(caret), Some(0));
        let wide: Vec<_> = "测试成功".encode_utf16().chain([0]).collect();
        assert!(message(field, EM_REPLACESEL, Some(&wide)).is_some());
        assert!(fixture.wait().unwrap().success());
    }
    #[test]
    fn refuses_nonempty_or_unrepresentable_selections() {
        assert_eq!(caret(0), Some(0));
        assert_eq!(caret(0x000a000a), Some(10));
        for x in [0x000a0001, 0xffffffff, usize::MAX] {
            assert_eq!(caret(x), None);
        }
    }
    #[test]
    fn allow_only_writable_text_fields() {
        let style = WS_CHILD as i32;
        assert!(editable("edit", style));
        assert!(editable("richedit50w", style));
        for flag in [ES_PASSWORD, ES_READONLY, ES_NUMBER, WS_DISABLED as i32] {
            assert!(!editable("edit", style | flag));
        }
        for class in ["_wwg", "chrome_renderwidgethosthwnd", "button"] {
            assert!(!editable(class, style));
        }
    }
}
