use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{EM_GETPASSWORDCHAR, EM_GETSEL, EM_REPLACESEL},
        Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::*,
    },
};

pub fn show_overlay(window: &impl HasWindowHandle) {
    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Win32(handle) = handle.as_raw()
    {
        let hwnd = handle.hwnd.get() as HWND;
        unsafe {
            SetWindowLongW(
                hwnd,
                GWL_EXSTYLE,
                GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_NOACTIVATE as i32,
            );
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
}
#[derive(Default)]
pub struct Keyboard;
impl Keyboard {
    pub fn available(&self) -> bool {
        true
    }
    pub fn poll(&self, key: Key, cycle: bool) -> Keys {
        classify(
            key,
            cycle,
            [0xa3, 0xa5, 0x5c, 0x81, 0x82, 0xa4, 0x1b],
            |c| unsafe { GetAsyncKeyState(c as i32) < 0 },
            (8..=254).filter(|c| !matches!(*c, 16..=18)),
        )
    }
}

#[derive(PartialEq)]
pub struct Target {
    app: HWND,
    field: HWND,
    pid: u32,
    value: String,
    start: usize,
    end: usize,
}
fn send(field: HWND, msg: u32, w: usize, l: isize) -> Option<usize> {
    let mut result = 0;
    (unsafe {
        SendMessageTimeoutW(
            field,
            msg,
            w,
            l,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            150,
            &mut result,
        )
    } != 0)
        .then_some(result)
}
fn read(field: HWND) -> Option<String> {
    let len = send(field, WM_GETTEXTLENGTH, 0, 0)?;
    if len > 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u16; len + 1];
    let n = send(field, WM_GETTEXT, len + 1, buf.as_mut_ptr() as isize)?;
    if n != len {
        return None;
    }
    String::from_utf16(&buf[..n]).ok()
}
impl Target {
    pub fn capture() -> Option<Self> {
        unsafe {
            let app = GetForegroundWindow();
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(app, &mut pid);
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as _,
                ..Default::default()
            };
            if thread == 0
                || pid == std::process::id()
                || GetGUIThreadInfo(thread, &mut info) == 0
                || info.hwndActive != app
            {
                return None;
            }
            let field = info.hwndFocus;
            let mut name = [0; 64];
            let n = GetClassNameW(field, name.as_mut_ptr(), 64) as usize;
            if !String::from_utf16_lossy(&name[..n]).eq_ignore_ascii_case("edit")
                || GetWindowLongW(field, GWL_STYLE) & (ES_PASSWORD | ES_READONLY) != 0
                || send(field, EM_GETPASSWORDCHAR, 0, 0)? != 0
            {
                return None;
            }
            let range = send(field, EM_GETSEL, 0, 0)?;
            if range >= u32::MAX as usize {
                return None;
            }
            Some(Self {
                app,
                field,
                pid,
                value: read(field)?,
                start: range & 65535,
                end: range >> 16,
            })
        }
    }
    pub fn valid(&self) -> bool {
        Self::capture().as_ref() == Some(self)
    }
    pub fn insert(&self, text: &str) -> Option<()> {
        let expected = replaced(&self.value, self.start, self.end, text)?;
        let chars: Vec<_> = text.encode_utf16().chain([0]).collect();
        if !self.valid() {
            return None;
        }
        send(self.field, EM_REPLACESEL, 1, chars.as_ptr() as isize)?;
        (read(self.field)? == expected).then_some(())
    }
}
