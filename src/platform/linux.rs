use super::*;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::null_mut,
    sync::OnceLock,
};
use x11rb::{
    connection::Connection, protocol::xproto::ConnectionExt, rust_connection::RustConnection,
};
pub struct Keyboard(Option<(RustConnection, [u16; 7])>, Portal);
impl Default for Keyboard {
    fn default() -> Self {
        Self(
            (|| {
                if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                    return None;
                }
                let (conn, _) = x11rb::connect(None).ok()?;
                let setup = conn.setup();
                let first = setup.min_keycode;
                let map = conn
                    .get_keyboard_mapping(first, setup.max_keycode - first + 1)
                    .ok()?
                    .reply()
                    .ok()?;
                let codes = [0xffe4, 0xffea, 0xffec, 0xffcf, 0xffd0, 0xffe9, 0xff1b].map(|key| {
                    map.keysyms
                        .chunks_exact(map.keysyms_per_keycode as usize)
                        .position(|group| group[0] == key)
                        .map_or(0, |i| first as u16 + i as u16)
                });
                Some((conn, codes))
            })(),
            Portal::default(),
        )
    }
}
impl Keyboard {
    pub fn portal_status(&self) -> &str {
        &self.1.status
    }
    pub fn enable_portal(&mut self) {
        if self.0.is_none() && self.1.events.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.1.events = Some(rx);
            self.1.status = "Waiting for your desktop…".into();
            std::thread::spawn(move || {
                if let Err(err) = futures_lite::future::block_on(bind_shortcuts(&tx)) {
                    let _ = tx.send(Shortcut::Failed(err.to_string()));
                }
            });
        }
    }

    pub fn available(&self) -> bool {
        self.0.is_some()
    }
    pub fn poll(&mut self, key: Key, cycle: bool) -> Keys {
        let Some((conn, codes)) = &self.0 else {
            return self.1.poll(cycle);
        };
        let Some(map) = conn
            .query_keymap()
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            return Keys::default();
        };
        classify(
            key,
            cycle,
            *codes,
            |c| map.keys[c as usize / 8] & (1 << (c % 8)) != 0,
            8..=255,
        )
    }
}

// AT-SPI objects below are transfer-full references, held on the UI thread.
type Ptr = *mut c_void;
type Error = *mut Ptr;
#[link(name = "atspi")]
unsafe extern "C" {
    fn atspi_init() -> i32;
    fn atspi_set_timeout(timeout: i32, startup: i32);
    fn atspi_get_desktop(index: i32) -> Ptr;
    fn atspi_accessible_get_child_count(obj: Ptr, err: Error) -> i32;
    fn atspi_accessible_get_child_at_index(obj: Ptr, index: i32, err: Error) -> Ptr;
    fn atspi_accessible_get_state_set(obj: Ptr) -> Ptr;
    fn atspi_accessible_clear_cache(obj: Ptr);
    fn atspi_state_set_contains(set: Ptr, state: i32) -> i32;
    fn atspi_accessible_get_role(obj: Ptr, err: Error) -> i32;
    fn atspi_accessible_get_text_iface(obj: Ptr) -> Ptr;
    fn atspi_accessible_get_editable_text_iface(obj: Ptr) -> Ptr;
    fn atspi_text_get_n_selections(obj: Ptr, err: Error) -> i32;
    fn atspi_text_get_caret_offset(obj: Ptr, err: Error) -> i32;
    fn atspi_text_get_text(obj: Ptr, start: i32, end: i32, err: Error) -> *mut c_char;
    fn atspi_editable_text_insert_text(
        obj: Ptr,
        at: i32,
        text: *const c_char,
        len: i32,
        err: Error,
    ) -> i32;
}
#[link(name = "gobject-2.0")]
unsafe extern "C" {
    fn g_object_unref(obj: Ptr);
}
#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_free(p: Ptr);
}
#[derive(PartialEq)]
struct Object(Ptr);
impl Drop for Object {
    fn drop(&mut self) {
        unsafe { g_object_unref(self.0) }
    }
}
impl Object {
    fn take(ptr: Ptr) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }
    fn has(&self, state: i32) -> bool {
        unsafe {
            Self::take(atspi_accessible_get_state_set(self.0))
                .is_some_and(|set| atspi_state_set_contains(set.0, state) != 0)
        }
    }
    fn children(&self) -> impl Iterator<Item = Self> + '_ {
        let count = unsafe { atspi_accessible_get_child_count(self.0, null_mut()) };
        (0..count.min(256)).filter_map(|i| {
            Self::take(unsafe { atspi_accessible_get_child_at_index(self.0, i, null_mut()) })
        })
    }
    fn focused(self, depth: u8, budget: &mut usize) -> Option<Self> {
        if depth == 0 || *budget == 0 {
            return None;
        }
        *budget -= 1;
        if self.has(12) && self.has(7) {
            return Some(self);
        } // FOCUSED, EDITABLE
        for node in self.children() {
            if *budget == 0 {
                break;
            }
            if let Some(found) = node.focused(depth - 1, budget) {
                return Some(found);
            }
        }
        None
    }
    fn text(&self) -> Option<String> {
        unsafe {
            let ptr = atspi_text_get_text(self.0, 0, -1, null_mut());
            if ptr.is_null() {
                return None;
            }
            let s = CStr::from_ptr(ptr).to_str().ok().map(str::to_owned);
            g_free(ptr.cast());
            s
        }
    }
}
pub struct Target {
    window: Object,
    field: Object,
    caret: i32,
    value: String,
}
impl Target {
    pub fn capture() -> Option<Self> {
        static READY: OnceLock<bool> = OnceLock::new();
        unsafe {
            if !*READY.get_or_init(|| {
                let status = atspi_init();
                atspi_set_timeout(100, 200);
                status == 0 || status == 1
            }) {
                return None;
            }
            let desktop = Object::take(atspi_get_desktop(0))?;
            for app in desktop.children() {
                for window in app.children() {
                    atspi_accessible_clear_cache(window.0);
                    if !window.has(1) {
                        continue;
                    } // ACTIVE
                    let mut budget = 512;
                    let field = window
                        .children()
                        .find_map(|child| child.focused(28, &mut budget));
                    if let Some(field) = field {
                        let (caret, value) = Self::snapshot(&window, &field)?;
                        return Some(Self {
                            window,
                            field,
                            caret,
                            value,
                        });
                    }
                }
            }
        }
        None
    }
    fn snapshot(window: &Object, field: &Object) -> Option<(i32, String)> {
        unsafe {
            atspi_accessible_clear_cache(window.0);
            atspi_accessible_clear_cache(field.0);
            if !window.has(1)
                || !field.has(12)
                || !field.has(7)
                || !matches!(atspi_accessible_get_role(field.0, null_mut()), 61 | 79)
            {
                return None;
            } // TEXT or ENTRY only
            let text = Object::take(atspi_accessible_get_text_iface(field.0))?;
            if atspi_text_get_n_selections(text.0, null_mut()) != 0 {
                return None;
            }
            let caret = atspi_text_get_caret_offset(text.0, null_mut());
            if caret < 0 {
                return None;
            }
            Some((caret, text.text()?))
        }
    }
    pub fn valid(&self) -> bool {
        Self::snapshot(&self.window, &self.field)
            .is_some_and(|(c, s)| c == self.caret && s == self.value)
    }
    pub fn insert(&self, text: &str) -> Option<()> {
        let offset = self
            .value
            .char_indices()
            .map(|(i, _)| i)
            .chain([self.value.len()])
            .nth(self.caret as usize)?;
        let mut expected = self.value.clone();
        expected.insert_str(offset, text);
        let data = CString::new(text).ok()?;
        unsafe {
            let edit = Object::take(atspi_accessible_get_editable_text_iface(self.field.0))?;
            if !self.valid()
                || atspi_editable_text_insert_text(
                    edit.0,
                    self.caret,
                    data.as_ptr(),
                    text.len().try_into().ok()?,
                    null_mut(),
                ) == 0
            {
                return None;
            }
            (Object::take(atspi_accessible_get_text_iface(self.field.0))?.text()? == expected)
                .then_some(())
        }
    }
}

// Wayland compositors own global shortcuts. Ask the portal on explicit user
// action and consume only the three shortcuts approved for this session.
use std::sync::mpsc::{Receiver, Sender};
enum Shortcut {
    Bound(String),
    Failed(String),
    Change(String, bool),
    Closed,
}
#[derive(Default)]
struct Portal {
    events: Option<Receiver<Shortcut>>,
    status: String,
    keys: Keys,
}
impl Portal {
    fn poll(&mut self, cycle: bool) -> Keys {
        if let Some(rx) = &self.events {
            match rx.try_recv() {
                Ok(Shortcut::Change(id, down)) => match id.as_str() {
                    "record" => self.keys.trigger = down,
                    "project" => self.keys.alt = down,
                    "cancel" => self.keys.esc = down,
                    _ => {}
                },
                Ok(Shortcut::Bound(label)) => self.status = label,
                Ok(Shortcut::Failed(e)) => {
                    self.status = format!("Shortcuts unavailable. {e}");
                    self.events = None;
                    self.keys = Keys::default();
                }
                Ok(Shortcut::Closed) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.status = "Desktop session closed".into();
                    self.events = None;
                    self.keys = Keys::default();
                }
                _ => {}
            }
        }
        Keys {
            alt: self.keys.alt && cycle,
            ..self.keys
        }
    }
}
async fn bind_shortcuts(tx: &Sender<Shortcut>) -> anyhow::Result<()> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use futures_lite::StreamExt;
    let proxy = GlobalShortcuts::new().await?;
    let session = proxy.create_session().await?;
    let path = serde_json::to_value(&session)?;
    let requested = [
        NewShortcut::new("record", "Start or finish VocalFlow dictation")
            .preferred_trigger("CTRL+SHIFT+space"),
        NewShortcut::new("project", "Cycle VocalFlow projects").preferred_trigger("CTRL+SHIFT+p"),
        NewShortcut::new("cancel", "Cancel VocalFlow capture")
            .preferred_trigger("CTRL+SHIFT+Escape"),
    ];
    let current = proxy.list_shortcuts(&session).await?.response()?;
    let bound = if current.shortcuts().is_empty() {
        proxy
            .bind_shortcuts(&session, &requested, None)
            .await?
            .response()?
            .shortcuts()
            .to_vec()
    } else {
        current.shortcuts().to_vec()
    };
    anyhow::ensure!(
        bound.iter().any(|k| k.id() == "record"),
        "No recording shortcut selected."
    );
    let label = bound
        .iter()
        .map(|k| format!("{} · {}", k.id(), k.trigger_description()))
        .collect::<Vec<_>>()
        .join("    ");
    let down = proxy
        .receive_activated()
        .await?
        .filter(|e| Some(e.session_handle().as_str()) == path.as_str())
        .map(|e| Shortcut::Change(e.shortcut_id().to_owned(), true));
    let up = proxy
        .receive_deactivated()
        .await?
        .filter(|e| Some(e.session_handle().as_str()) == path.as_str())
        .map(|e| Shortcut::Change(e.shortcut_id().to_owned(), false));
    let closed = session.receive_closed().await?.map(|_| Shortcut::Closed);
    let events = down.or(up).or(closed);
    futures_lite::pin!(events);
    tx.send(Shortcut::Bound(label))?;
    while let Some(event) = events.next().await {
        let done = matches!(event, Shortcut::Closed);
        if tx.send(event).is_err() || done {
            break;
        }
    }
    Ok(())
}
