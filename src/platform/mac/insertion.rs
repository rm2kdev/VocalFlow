use super::{accessibility, attr, replaced, string};
use accessibility_sys::*;
use anyhow::{Context, Result, ensure};
use core_foundation::{
    array::CFArray,
    base::{CFRange, CFType, TCFType},
    boolean::CFBoolean,
    string::CFString,
};
use core_graphics::{
    event::{CGEvent, CGEventFlags},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardContentsOptions, NSPasteboardItem, NSPasteboardWriting, NSWorkspace,
};
use objc2_foundation::{NSArray, NSData, NSString};
use std::time::{Duration, Instant};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
}

pub fn insertion_access() -> bool {
    accessibility() && unsafe { CGPreflightPostEventAccess() }
}

fn selection(field: &CFType) -> Option<CFRange> {
    let value = attr(field, "AXSelectedTextRange")?;
    let mut range = CFRange {
        location: 0,
        length: 0,
    };
    unsafe {
        if value.type_of() != AXValueGetTypeID()
            || !AXValueGetValue(
                value.as_CFTypeRef() as _,
                kAXValueTypeCFRange,
                std::ptr::from_mut(&mut range).cast(),
            )
        {
            return None;
        }
    }
    (range.location >= 0 && range.length >= 0).then_some(range)
}
fn writable(field: &CFType, key: &str) -> bool {
    let mut settable = 0;
    unsafe {
        AXUIElementIsAttributeSettable(
            field.as_CFTypeRef() as _,
            CFString::new(key).as_concrete_TypeRef(),
            &mut settable,
        ) == 0
            && settable != 0
    }
}
const HERMES: &str = "com.nousresearch.hermes";

fn chat_client(bundle: &str) -> bool {
    matches!(
        bundle,
        HERMES | "com.openai.codex" | "com.openai.chat" | "com.openai.chatgpt"
    )
}

// Empty web editors sometimes omit the caret until the first edit. There is
// only one possible selection in an empty field. Never infer it for a draft.
fn editor_range(value: &str, reported: Option<CFRange>, rich: bool) -> Option<CFRange> {
    let range = reported.or_else(|| {
        (rich && value.is_empty()).then_some(CFRange {
            location: 0,
            length: 0,
        })
    })?;
    let end = range.location.checked_add(range.length)?;
    (range.location >= 0 && range.length >= 0 && end as usize <= value.encode_utf16().count())
        .then_some(range)
}

fn rich_editor(bundle: &str, field: &CFType) -> bool {
    if chat_client(bundle) {
        return true;
    }
    let mut node = field.clone();
    for _ in 0..12 {
        if string(&node, "AXRole").as_deref() == Some("AXWebArea") {
            return true;
        }
        let Some(parent) = attr(&node, "AXParent") else {
            break;
        };
        node = parent;
    }
    false
}

fn menu_children(element: &CFType) -> Vec<CFType> {
    let Some(children) = attr(element, "AXChildren").and_then(|a| a.downcast::<CFArray>()) else {
        return Vec::new();
    };
    // AXChildren is an array of AXUIElements. Retain each child past the
    // lifetime of the returned array and limit work to the native menu.
    children
        .iter()
        .take(64)
        .map(|child| unsafe { CFType::wrap_under_get_rule(*child) })
        .collect()
}

fn paste_command(id: Option<&str>, enabled: impl FnOnce() -> bool) -> bool {
    id == Some("paste:") && enabled()
}

fn hermes_paste_item(app: &CFType) -> Option<CFType> {
    // Use the native selector, independent of menu language or keyboard layout.
    // Do not open menus, change focus or walk the conversation's web content.
    let bar = attr(app, "AXMenuBar")?;
    for top in menu_children(&bar) {
        for menu in menu_children(&top) {
            if string(&menu, "AXRole").as_deref() != Some("AXMenu") {
                continue;
            }
            for item in menu_children(&menu) {
                let id = string(&item, "AXIdentifier");
                let enabled = || {
                    attr(&item, "AXEnabled")
                        .and_then(|v| v.downcast::<CFBoolean>())
                        .is_some_and(bool::from)
                };
                if paste_command(id.as_deref(), enabled)
                    && string(&item, "AXRole").as_deref() == Some("AXMenuItem")
                {
                    return Some(item);
                }
            }
        }
    }
    None
}

fn post_paste(pid: i32) -> Result<()> {
    ensure!(
        unsafe { CGPreflightPostEventAccess() },
        "Enable Device Control for VocalFlow to insert text. Copy your result."
    );
    let event = |down| -> Result<CGEvent> {
        let source = CGEventSource::new(CGEventSourceStateID::Private)
            .ok()
            .context(UNAVAILABLE)?;
        let event = CGEvent::new_keyboard_event(source, 9, down)
            .ok()
            .context(UNAVAILABLE)?;
        event.set_flags(CGEventFlags::CGEventFlagCommand);
        Ok(event)
    };
    let (down, up) = (event(true)?, event(false)?);
    down.post_to_pid(pid);
    up.post_to_pid(pid);
    Ok(())
}

pub struct Target {
    pid: i32,
    app: CFType,
    window: CFType,
    field: CFType,
    value: String,
    range: CFRange,
    paste: bool,
    hermes: bool,
}
// Electron can initially expose the whole document as the focused element.
// Give its accessibility tree time to populate without blocking the mic.
// Never search the page for an unfocused textbox or switch apps/windows.
pub struct PendingFocus {
    pid: i32,
    app: CFType,
    window: CFType,
    expires: Instant,
    next: Instant,
}

fn is_text(role: &str) -> bool {
    matches!(role, "AXTextField" | "AXTextArea" | "AXComboBox")
}
fn loading(role: Option<&str>) -> bool {
    matches!(role, None | Some("AXWebArea" | "AXGroup" | "AXWindow"))
}

impl PendingFocus {
    pub fn poll(pending: &mut Option<Self>) -> Option<Target> {
        let state = pending.as_ref()?;
        let now = Instant::now();
        if now < state.next {
            return None;
        }
        let mut state = pending.take()?;
        if now > state.expires || !same_window(state.pid, &state.app, &state.window) {
            return None;
        }
        let field = attr(&state.app, "AXFocusedUIElement");
        let role = field.as_ref().and_then(|f| string(f, "AXRole"));
        if loading(role.as_deref()) {
            state.next = now + Duration::from_millis(40);
            *pending = Some(state);
            return None;
        }
        let field = field?;
        // Only the message composer can be acquired late. A user switching
        // to Search or a different control cancels this attempt.
        if role.as_deref() != Some("AXTextArea")
            || string(&field, "AXDescription").as_deref() != Some("Message Hermes")
        {
            return None;
        }
        Target::from_field(state.pid, state.app, state.window, field, HERMES)
    }
}

fn same_window(pid: i32, app: &CFType, window: &CFType) -> bool {
    accessibility()
        && NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|a| a.processIdentifier() == pid)
        && attr(app, "AXFocusedWindow").as_ref() == Some(window)
}

impl Target {
    pub fn capture(pending: &mut Option<PendingFocus>) -> Option<Self> {
        *pending = None;
        if !accessibility() {
            return None;
        }
        let front = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = front.processIdentifier();
        if pid <= 0 || pid as u32 == std::process::id() {
            return None;
        }
        let bundle = front
            .bundleIdentifier()
            .map(|id| id.to_string())
            .unwrap_or_default();
        let app = unsafe {
            let raw = AXUIElementCreateApplication(pid);
            if raw.is_null() {
                return None;
            }
            AXUIElementSetMessagingTimeout(raw, 0.15);
            CFType::wrap_under_create_rule(raw.cast())
        };
        if bundle == HERMES {
            // Ask Electron to expose its web controls before querying focus.
            unsafe {
                AXUIElementSetAttributeValue(
                    app.as_CFTypeRef() as _,
                    CFString::new("AXManualAccessibility").as_concrete_TypeRef(),
                    CFBoolean::true_value().as_CFTypeRef(),
                );
            }
        }
        let window = attr(&app, "AXFocusedWindow")?;
        let field = attr(&app, "AXFocusedUIElement");
        if bundle == HERMES && loading(field.as_ref().and_then(|f| string(f, "AXRole")).as_deref())
        {
            let now = Instant::now();
            *pending = Some(PendingFocus {
                pid,
                app,
                window,
                expires: now + Duration::from_millis(450),
                next: now,
            });
            return None;
        }
        Self::from_field(pid, app, window, field?, &bundle)
    }
    fn from_field(
        pid: i32,
        app: CFType,
        window: CFType,
        field: CFType,
        bundle: &str,
    ) -> Option<Self> {
        if !is_text(&string(&field, "AXRole")?)
            || string(&field, "AXSubrole").as_deref() == Some("AXSecureTextField")
        {
            return None;
        }
        let direct = writable(&field, "AXSelectedText");
        if !direct && !writable(&field, "AXValue") {
            return None;
        }
        let paste = !direct || rich_editor(bundle, &field);
        let value = string(&field, "AXValue")?;
        let range = editor_range(&value, selection(&field), paste)?;
        Some(Self {
            pid,
            app,
            window,
            field,
            value,
            range,
            paste,
            hermes: bundle == HERMES,
        })
    }

    fn focused(&self) -> bool {
        same_window(self.pid, &self.app, &self.window)
            && attr(&self.app, "AXFocusedUIElement").as_ref() == Some(&self.field)
            && string(&self.field, "AXSubrole").as_deref() != Some("AXSecureTextField")
    }

    pub fn valid(&self) -> bool {
        self.focused()
            && editor_range(&self.value, selection(&self.field), self.paste) == Some(self.range)
            && string(&self.field, "AXValue").as_ref() == Some(&self.value)
    }

    pub fn insert(self, text: &str) -> Result<Option<Insertion>> {
        let start = self.range.location as usize;
        let expected = replaced(&self.value, start, start + self.range.length as usize, text)
            .context("The original selection could not be read. Copy your result.")?;
        ensure!(self.valid(), "{CHANGED}");
        if expected == self.value {
            return Ok(None);
        }
        // Pick one delivery method before dispatch. A delayed update must never
        // result in a second write to the editor.
        let clipboard = if self.paste {
            let mut board =
                Clipboard::write(NSPasteboard::generalPasteboard(), text, || self.valid())?;
            let command = if self.hermes {
                hermes_paste_item(&self.app)
            } else {
                None
            };
            ensure!(self.valid() && board.owned(), "{CHANGED}");
            if let Some(item) = command {
                // A timeout can still mean the action was delivered. Verify
                // the draft even on error, without a second paste attempt.
                unsafe {
                    AXUIElementPerformAction(
                        item.as_CFTypeRef() as _,
                        CFString::new("AXPress").as_concrete_TypeRef(),
                    );
                }
            } else {
                post_paste(self.pid)?;
            }
            board.posted = Some(Instant::now());
            Some(board)
        } else {
            let result = unsafe {
                AXUIElementSetAttributeValue(
                    self.field.as_CFTypeRef() as _,
                    CFString::new("AXSelectedText").as_concrete_TypeRef(),
                    CFString::new(text).as_CFTypeRef(),
                )
            };
            ensure!(
                result == 0,
                "The editor rejected the selection replacement. Copy your result."
            );
            None
        };
        Ok(Some(Insertion {
            target: self,
            expected,
            clipboard,
            started: Instant::now(),
            next: Duration::ZERO,
            lost_focus: false,
            matched_since: None,
        }))
    }
}

const CHANGED: &str = "The original field, selection or clipboard changed. Copy your result.";
const UNAVAILABLE: &str = "Paste is unavailable. Copy your result.";
const PROTECTED: &str = "The clipboard could not be preserved. Copy your result manually.";
const RESTORE: Duration = Duration::from_millis(420);
const DEADLINE: Duration = Duration::from_millis(820);

fn write_items(board: &NSPasteboard, items: &[Retained<NSPasteboardItem>]) -> bool {
    let values = items
        .iter()
        .map(|v| ProtocolObject::from_ref(&**v))
        .collect::<Vec<&ProtocolObject<dyn NSPasteboardWriting>>>();
    board.writeObjects(&NSArray::from_slice(&values))
}

struct Clipboard {
    board: Retained<NSPasteboard>,
    snapshot: Vec<Retained<NSPasteboardItem>>,
    change: isize,
    posted: Option<Instant>,
}
impl Clipboard {
    fn write(
        board: Retained<NSPasteboard>,
        text: &str,
        validate: impl FnOnce() -> bool,
    ) -> Result<Self> {
        use objc2::runtime::NSObjectProtocol;
        if board.respondsToSelector(objc2::sel!(accessBehavior)) {
            ensure!(
                board.accessBehavior() != objc2_app_kit::NSPasteboardAccessBehavior::AlwaysDeny,
                "{PROTECTED}"
            );
        }
        let before = board.changeCount();
        let mut snapshot = Vec::new();
        let mut bytes = 0usize;
        if let Some(items) = board.pasteboardItems() {
            for src in items.iter() {
                let types = src.types();
                ensure!(
                    types.count() > 0
                        && !types
                            .iter()
                            .any(|name| name.to_string() == "org.nspasteboard.ConcealedType"),
                    "{PROTECTED}"
                );
                let item = NSPasteboardItem::new();
                for kind in types.iter() {
                    let data = src.dataForType(&kind).context(PROTECTED)?;
                    bytes = bytes.saturating_add(data.length());
                    ensure!(
                        bytes <= 32 * 1024 * 1024 && item.setData_forType(&data, &kind),
                        "{PROTECTED}"
                    );
                }
                snapshot.push(item);
            }
        }
        ensure!(
            !snapshot.is_empty() || board.types().is_none_or(|types| types.count() == 0),
            "{PROTECTED}"
        );
        let item = NSPasteboardItem::new();
        ensure!(
            item.setString_forType(
                &NSString::from_str(text),
                &NSString::from_str("public.utf8-plain-text")
            ) && item.setData_forType(
                &NSData::new(),
                &NSString::from_str("org.nspasteboard.TransientType")
            ),
            "{UNAVAILABLE}"
        );
        ensure!(validate() && board.changeCount() == before, "{CHANGED}");
        board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        let written = write_items(&board, &[item]);
        let guard = Self {
            change: board.changeCount(),
            board,
            snapshot,
            posted: None,
        };
        ensure!(written, "{UNAVAILABLE}");
        Ok(guard)
    }
    fn owned(&self) -> bool {
        self.board.changeCount() == self.change
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        // Only an abrupt quit or cancel during delivery can take this path
        // before verification. Never swap the old contents under an in-flight paste.
        if let Some(t) = self.posted
            && self.owned()
        {
            std::thread::sleep(RESTORE.saturating_sub(t.elapsed()));
        }
        if self.owned() {
            self.board
                .prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
            if !self.snapshot.is_empty() {
                write_items(&self.board, &self.snapshot);
            }
        }
    }
}

pub struct Insertion {
    target: Target,
    expected: String,
    clipboard: Option<Clipboard>,
    started: Instant,
    next: Duration,
    lost_focus: bool,
    matched_since: Option<Duration>,
}

// Hermes may report an optimistic draft before its web editor reconciles
// state. Wait through clipboard restoration and require sustained readback.
fn confirmed(hermes: bool, since: &mut Option<Duration>, elapsed: Duration, matches: bool) -> bool {
    if !matches {
        *since = None;
        return false;
    }
    if !hermes {
        return true;
    }
    let first = *since.get_or_insert(elapsed);
    elapsed >= RESTORE + Duration::from_millis(100)
        && elapsed.saturating_sub(first) >= Duration::from_millis(250)
}

fn matches_result(original: &str, actual: &str, expected: &str) -> bool {
    fn normalize(text: &str) -> String {
        text.replace("\r\n", "\n")
            .replace('\u{a0}', " ")
            .trim_matches(['\r', '\n'])
            .to_owned()
    }
    actual != original && (actual == expected || normalize(actual) == normalize(expected))
}
impl Insertion {
    pub fn poll(&mut self) -> Option<bool> {
        let elapsed = self.started.elapsed();
        if elapsed >= RESTORE {
            self.clipboard = None;
        }
        if elapsed < self.next {
            return None;
        }
        self.next = elapsed + Duration::from_millis(if elapsed.as_millis() < 120 { 8 } else { 48 });
        self.lost_focus |= !self.target.focused();
        if self.lost_focus {
            return self.clipboard.is_none().then_some(false);
        }
        let matches = string(&self.target.field, "AXValue")
            .is_some_and(|actual| matches_result(&self.target.value, &actual, &self.expected));
        if confirmed(
            self.target.hermes,
            &mut self.matched_since,
            elapsed,
            matches,
        ) {
            if let Some(board) = &mut self.clipboard {
                board.posted = None;
            }
            return Some(true);
        }
        (elapsed >= DEADLINE).then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires access to the macOS pasteboard service"]
    fn private_board_preserves_formats_and_newer_copies() -> Result<()> {
        objc2::rc::autoreleasepool(|_| {
            let board = NSPasteboard::pasteboardWithUniqueName();
            let plain = NSString::from_str("public.utf8-plain-text");
            let html = NSString::from_str("public.html");
            let current = || board.stringForType(&plain).unwrap().to_string();
            let item = NSPasteboardItem::new();
            assert!(item.setString_forType(&NSString::from_str("original"), &plain));
            assert!(item.setString_forType(&NSString::from_str("<b>original</b>"), &html));
            board.clearContents();
            assert!(write_items(&board, &[item]));
            assert!(Clipboard::write(board.clone(), "unused", || false).is_err());
            assert_eq!(current(), "original");
            let guard = Clipboard::write(board.clone(), "dictation", || true)?;
            assert_eq!(current(), "dictation");
            drop(guard);
            assert_eq!(current(), "original");
            assert_eq!(
                board.stringForType(&html).unwrap().to_string(),
                "<b>original</b>"
            );
            let guard = Clipboard::write(board.clone(), "dictation", || true)?;
            board.clearContents();
            assert!(board.setString_forType(&NSString::from_str("newer"), &plain));
            drop(guard);
            assert_eq!(current(), "newer");
            board.clearContents();
            let concealed = NSString::from_str("org.nspasteboard.ConcealedType");
            assert!(board.setString_forType(&NSString::from_str("protected"), &concealed));
            let revision = board.changeCount();
            assert!(Clipboard::write(board.clone(), "unused", || true).is_err());
            assert_eq!(revision, board.changeCount());
            board.clearContents();
            Ok(())
        })
    }

    #[test]
    fn chat_targets_require_an_editable_field() {
        assert!(chat_client("com.nousresearch.hermes"));
        assert!(chat_client("com.openai.codex"));
        assert!(!chat_client("com.nousresearch.hermes.setup"));
        assert!(loading(Some("AXWebArea")));
        assert!(!is_text("AXWebArea"));
        assert!(is_text("AXTextArea"));
        assert!(!loading(Some("AXButton")));
        assert!(!loading(Some("AXTextField")));
    }

    #[test]
    fn missing_caret_is_safe_only_in_an_empty_editor() {
        assert_eq!(
            editor_range("", None, true),
            Some(CFRange {
                location: 0,
                length: 0
            })
        );
        assert!(editor_range("draft", None, true).is_none());
        assert!(editor_range("", None, false).is_none());
        let emoji = CFRange {
            location: 0,
            length: 2,
        };
        assert_eq!(editor_range("🦀", Some(emoji), true), Some(emoji));
        assert!(editor_range("", Some(emoji), true).is_none());
    }

    #[test]
    fn hermes_only_uses_enabled_standard_paste() {
        assert!(paste_command(Some("paste:"), || true));
        assert!(!paste_command(Some("paste:"), || false));
        assert!(!paste_command(Some("pasteAndMatchStyle:"), || true));
        assert!(!paste_command(Some("send:"), || true));
        assert!(!paste_command(None, || true));
    }

    #[test]
    fn hermes_readback_must_survive_a_draft_reset() {
        let ms = Duration::from_millis;
        let mut since = None;
        assert!(confirmed(false, &mut since, ms(20), true));
        assert!(!confirmed(true, &mut since, ms(20), true));
        assert!(!confirmed(true, &mut since, ms(400), true));
        assert!(!confirmed(true, &mut since, ms(520), false));
        assert!(!confirmed(true, &mut since, ms(530), true));
        assert!(confirmed(true, &mut since, ms(800), true));
    }

    #[test]
    fn readback_waits_for_changed_draft() {
        assert!(!matches_result("a", "a", "a\n"));
        assert!(matches_result("old", "Hello\u{a0}world\r\n", "Hello world"));
        assert!(!matches_result("old", "changed elsewhere", "Hello world"));
        assert!(matches_result("old", "one\r\ntwo", "one\ntwo"));
    }
}
