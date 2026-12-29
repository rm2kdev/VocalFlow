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

// Native fields can replace the selection directly. A browser may expose
// writable AXSelectedText even though only editor actions update its undo
// stack and input events. Detect the field's environment, never the host.
fn web_field(field: &CFType) -> bool {
    attr(field, "AXDOMIdentifier").is_some()
        || attr(field, "AXDOMClassList").is_some()
        || has_ancestor(field, |node| {
            string(node, "AXRole").as_deref() == Some("AXWebArea")
        })
}

fn has_ancestor(field: &CFType, matches: impl Fn(&CFType) -> bool) -> bool {
    let mut node = field.clone();
    for _ in 0..32 {
        let Some(parent) = attr(&node, "AXParent") else {
            break;
        };
        if matches(&parent) {
            return true;
        }
        if parent == node {
            break;
        }
        node = parent;
    }
    false
}

fn use_paste(direct: bool, value_writable: bool, web: bool) -> Option<bool> {
    (direct || value_writable).then_some(!direct || web)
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

fn native_paste_item(app: &CFType) -> Option<CFType> {
    // Use the native selector, independent of menu language or keyboard layout.
    // Do not open menus, change focus or walk the conversation's web content.
    let deadline = Instant::now() + Duration::from_millis(150);
    let bar = attr(app, "AXMenuBar")?;
    for top in menu_children(&bar) {
        if Instant::now() >= deadline {
            return None;
        }
        for menu in menu_children(&top) {
            if string(&menu, "AXRole").as_deref() != Some("AXMenu") {
                continue;
            }
            for item in menu_children(&menu) {
                if Instant::now() >= deadline {
                    return None;
                }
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
    identity: Option<FieldIdentity>,
}
// A web editor can initially expose the whole document as the focused element.
// Give its accessibility tree time to populate without blocking the mic.
// Never search the page for an unfocused textbox or switch apps/windows.
pub struct PendingFocus {
    pid: i32,
    app: CFType,
    window: CFType,
    container: Option<CFType>,
    expires: Instant,
    next: Instant,
}

fn is_text(role: &str) -> bool {
    matches!(role, "AXTextField" | "AXTextArea" | "AXComboBox")
}
fn loading(role: Option<&str>) -> bool {
    matches!(role, None | Some("AXWebArea" | "AXGroup" | "AXWindow"))
}

// Web editors may recreate an accessibility object on redraw. Allow a new
// handle only for the same DOM control under the same retained parent. The
// focused window, value and selection are checked independently.
struct FieldIdentity {
    parent: CFType,
    dom_id: String,
    role: String,
}
impl FieldIdentity {
    fn capture(field: &CFType, role: String) -> Option<Self> {
        let dom_id = string(field, "AXDOMIdentifier").filter(|id| !id.trim().is_empty())?;
        Some(Self {
            parent: attr(field, "AXParent")?,
            dom_id,
            role,
        })
    }

    fn matches(&self, field: &CFType, role: &str) -> bool {
        role == self.role
            && attr(field, "AXParent").as_ref() == Some(&self.parent)
            && string(field, "AXDOMIdentifier").as_ref() == Some(&self.dom_id)
            && (writable(field, "AXSelectedText") || writable(field, "AXValue"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Issue {
    Busy,
    App,
    Window,
    Field,
    Secure,
    Draft,
    Selection,
    Access,
}

impl Issue {
    fn message(self) -> &'static str {
        match self {
            Self::Busy => "The editor didn’t return the focused field in time. Copy your result.",
            Self::App => "The active app changed. Copy your result.",
            Self::Window => "The active window changed. Copy your result.",
            Self::Field => "A different control has focus. Copy your result.",
            Self::Secure => "The field is protected. Copy your result.",
            Self::Draft => "The draft changed while recording. Copy your result.",
            Self::Selection => "The caret or selection moved. Copy your result.",
            Self::Access => "Accessibility access is unavailable. Copy your result.",
        }
    }
}

type Check = std::result::Result<(), Issue>;

fn replacement(role: Option<&str>, same_control: impl FnOnce(&str) -> bool) -> Check {
    if loading(role) {
        Err(Issue::Busy)
    } else if role.is_some_and(|role| is_text(role) && same_control(role)) {
        Ok(())
    } else {
        Err(Issue::Field)
    }
}

fn validate_before_write(mut read: impl FnMut() -> Check) -> Result<()> {
    let first = read();
    let checked = if first == Err(Issue::Busy) {
        read()
    } else {
        first
    };
    checked.map_err(|e| anyhow::anyhow!(e.message()))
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
        if let Some(container) = state.container
            && !has_ancestor(&field, |parent| parent == &container)
        {
            return None;
        }
        Target::from_field(state.pid, state.app, state.window, field)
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
        let app = unsafe {
            let raw = AXUIElementCreateApplication(pid);
            if raw.is_null() {
                return None;
            }
            AXUIElementSetMessagingTimeout(raw, 0.15);
            CFType::wrap_under_create_rule(raw.cast())
        };
        let window = attr(&app, "AXFocusedWindow");
        let field = attr(&app, "AXFocusedUIElement");
        let role = field.as_ref().and_then(|f| string(f, "AXRole"));
        if loading(role.as_deref()) {
            // Request accessibility detail only when the host has not exposed
            // the focused control yet. Keep the initial window as an anchor.
            unsafe {
                AXUIElementSetAttributeValue(
                    app.as_CFTypeRef() as _,
                    CFString::new("AXManualAccessibility").as_concrete_TypeRef(),
                    CFBoolean::true_value().as_CFTypeRef(),
                );
            }
            let now = Instant::now();
            let window = window.or_else(|| attr(&app, "AXFocusedWindow"))?;
            *pending = Some(PendingFocus {
                pid,
                app,
                window,
                container: field
                    .filter(|_| matches!(role.as_deref(), Some("AXWebArea" | "AXGroup"))),
                expires: now + Duration::from_millis(450),
                next: now,
            });
            return PendingFocus::poll(pending);
        }
        Self::from_field(pid, app, window?, field?)
    }
    fn from_field(pid: i32, app: CFType, window: CFType, field: CFType) -> Option<Self> {
        let role = string(&field, "AXRole")?;
        if !is_text(&role) || string(&field, "AXSubrole").as_deref() == Some("AXSecureTextField") {
            return None;
        }
        let direct = writable(&field, "AXSelectedText");
        let paste = use_paste(
            direct,
            !direct && writable(&field, "AXValue"),
            direct && web_field(&field),
        )?;
        let value = string(&field, "AXValue")?;
        let range = editor_range(&value, selection(&field), paste)?;
        Some(Self {
            pid,
            app,
            window,
            identity: FieldIdentity::capture(&field, role),
            field,
            value,
            range,
            paste,
        })
    }

    fn focused(&mut self) -> Check {
        if !accessibility() {
            return Err(Issue::Access);
        }
        let front = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .ok_or(Issue::Busy)?;
        if front.processIdentifier() != self.pid {
            return Err(Issue::App);
        }
        if attr(&self.app, "AXFocusedWindow").ok_or(Issue::Busy)? != self.window {
            return Err(Issue::Window);
        }
        let field = attr(&self.app, "AXFocusedUIElement").ok_or(Issue::Busy)?;
        if string(&field, "AXSubrole").as_deref() == Some("AXSecureTextField") {
            return Err(Issue::Secure);
        }
        if field != self.field {
            let role = string(&field, "AXRole");
            replacement(role.as_deref(), |role| {
                self.identity
                    .as_ref()
                    .is_some_and(|id| id.matches(&field, role))
            })?;
            self.field = field;
        }
        Ok(())
    }

    fn unchanged(&mut self) -> Check {
        self.focused()?;
        if string(&self.field, "AXValue").ok_or(Issue::Busy)? != self.value {
            return Err(Issue::Draft);
        }
        let reported = selection(&self.field);
        match editor_range(&self.value, reported, self.paste) {
            Some(current) if current == self.range => Ok(()),
            None if reported.is_none() => Err(Issue::Busy),
            _ => Err(Issue::Selection),
        }
    }

    pub fn change_reason(&mut self) -> Option<&'static str> {
        match self.unchanged() {
            Ok(()) | Err(Issue::Busy) => None,
            Err(reason) => Some(reason.message()),
        }
    }

    fn validate(&mut self) -> Result<()> {
        validate_before_write(|| self.unchanged())
    }

    pub fn prepare(self, text: &str) -> Result<Insertion> {
        let start = self.range.location as usize;
        let expected = replaced(&self.value, start, start + self.range.length as usize, text)
            .context("The original selection could not be read. Copy your result.")?;
        Ok(Insertion {
            target: self,
            expected,
            clipboard: None,
            started: Instant::now(),
            next: Duration::ZERO,
            dispatched: false,
            lost_focus: false,
            matched_since: None,
        })
    }

    fn dispatch(&mut self, text: &str) -> Result<Option<Clipboard>> {
        // Pick one delivery method before dispatch. A delayed update must never
        // result in a second write to the editor.
        let clipboard = if self.paste {
            let mut board =
                Clipboard::write(NSPasteboard::generalPasteboard(), text, || self.validate())?;
            let command = native_paste_item(&self.app);
            self.validate()?;
            ensure!(board.owned(), "{CHANGED}");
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
        Ok(clipboard)
    }
}

const CHANGED: &str = "The clipboard changed before insertion. Copy your result.";
const UNAVAILABLE: &str = "Paste is unavailable. Copy your result.";
const PROTECTED: &str = "The clipboard could not be preserved. Copy your result manually.";
const RESTORE: Duration = Duration::from_millis(420);
// Keep a slow editor from reading the previous clipboard before it has
// consumed the paste. A matching draft releases the clipboard earlier.
const PASTE_GRACE: Duration = Duration::from_millis(1200);
const DEADLINE: Duration = Duration::from_millis(1800);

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
        validate: impl FnOnce() -> Result<()>,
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
        validate()?;
        ensure!(board.changeCount() == before, "{CHANGED}");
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
    dispatched: bool,
    lost_focus: bool,
    matched_since: Option<Duration>,
}

fn restore_due(elapsed: Duration, matched: bool, lost_focus: bool) -> bool {
    elapsed >= PASTE_GRACE || (elapsed >= RESTORE && (matched || lost_focus))
}

// Web editors can briefly report a draft that is subsequently rolled back.
fn confirmed(paste: bool, since: &mut Option<Duration>, elapsed: Duration, matches: bool) -> bool {
    if !matches {
        *since = None;
        return false;
    }
    if !paste {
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
const FOCUS_GRACE: Duration = Duration::from_millis(500);

fn ready_to_dispatch(check: Check, elapsed: Duration) -> Result<bool> {
    match check {
        Ok(()) => Ok(true),
        Err(Issue::Busy) if elapsed < FOCUS_GRACE => Ok(false),
        Err(e) => anyhow::bail!(e.message()),
    }
}

impl Insertion {
    // Wait for accessibility to settle without blocking the panel, touching
    // the clipboard or repeating an edit that may already have reached the app.
    pub fn poll(&mut self, text: &str) -> Result<Option<bool>> {
        if !self.dispatched {
            let elapsed = self.started.elapsed();
            if elapsed < self.next {
                return Ok(None);
            }
            if !ready_to_dispatch(self.target.unchanged(), elapsed)? {
                self.next = elapsed + Duration::from_millis(40);
                return Ok(None);
            }
            if self.expected == self.target.value {
                return Ok(Some(true));
            }
            self.clipboard = self.target.dispatch(text)?;
            self.dispatched = true;
            self.started = Instant::now();
            self.next = Duration::ZERO;
        }
        Ok(self.verify())
    }

    fn verify(&mut self) -> Option<bool> {
        let elapsed = self.started.elapsed();
        if restore_due(elapsed, self.matched_since.is_some(), self.lost_focus) {
            self.clipboard = None;
        }
        if elapsed < self.next && elapsed < DEADLINE {
            return None;
        }
        self.next = elapsed + Duration::from_millis(if elapsed.as_millis() < 120 { 8 } else { 48 });
        if self.lost_focus {
            return self.clipboard.is_none().then_some(false);
        }
        match self.target.focused() {
            Err(Issue::Busy) => return (elapsed >= DEADLINE).then_some(false),
            Err(_) => {
                self.lost_focus = true;
                return self.clipboard.is_none().then_some(false);
            }
            Ok(()) => {}
        }
        let Some(actual) = string(&self.target.field, "AXValue") else {
            return (elapsed >= DEADLINE).then_some(false);
        };
        let matches = matches_result(&self.target.value, &actual, &self.expected);
        if confirmed(self.target.paste, &mut self.matched_since, elapsed, matches) {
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
            assert!(
                Clipboard::write(board.clone(), "unused", || anyhow::bail!("changed")).is_err()
            );
            assert_eq!(current(), "original");
            let guard = Clipboard::write(board.clone(), "dictation", || Ok(()))?;
            assert_eq!(current(), "dictation");
            drop(guard);
            assert_eq!(current(), "original");
            assert_eq!(
                board.stringForType(&html).unwrap().to_string(),
                "<b>original</b>"
            );
            let guard = Clipboard::write(board.clone(), "dictation", || Ok(()))?;
            board.clearContents();
            assert!(board.setString_forType(&NSString::from_str("newer"), &plain));
            drop(guard);
            assert_eq!(current(), "newer");
            board.clearContents();
            let concealed = NSString::from_str("org.nspasteboard.ConcealedType");
            assert!(board.setString_forType(&NSString::from_str("protected"), &concealed));
            let revision = board.changeCount();
            assert!(Clipboard::write(board.clone(), "unused", || Ok(())).is_err());
            assert_eq!(revision, board.changeCount());
            board.clearContents();
            Ok(())
        })
    }

    #[test]
    fn delivery_depends_only_on_the_editable_field() {
        assert_eq!(use_paste(true, true, false), Some(false));
        assert_eq!(use_paste(true, false, false), Some(false));
        assert_eq!(use_paste(true, true, true), Some(true));
        assert_eq!(use_paste(false, true, false), Some(true));
        assert_eq!(use_paste(false, false, true), None);
        assert_eq!(use_paste(false, false, false), None);
        assert!(loading(Some("AXWebArea")));
        assert!(!is_text("AXWebArea"));
        assert!(is_text("AXTextArea"));
        assert!(!loading(Some("AXButton")));
        assert!(!loading(Some("AXTextField")));
    }

    #[test]
    fn only_an_unanswered_preflight_read_can_be_rechecked() {
        let mut reads = [Err(Issue::Busy), Ok(())].into_iter();
        assert!(validate_before_write(|| reads.next().unwrap()).is_ok());
        let mut reads = [Err(Issue::Field), Ok(())].into_iter();
        assert!(validate_before_write(|| reads.next().unwrap()).is_err());
        assert_eq!(reads.len(), 1);
        let mut reads = [Err(Issue::Busy), Err(Issue::Busy), Ok(())].into_iter();
        assert!(validate_before_write(|| reads.next().unwrap()).is_err());
        assert_eq!(reads.len(), 1);
    }

    #[test]
    fn focus_wait_only_defers_an_unavailable_read() {
        let at = Duration::from_millis;
        assert!(!ready_to_dispatch(Err(Issue::Busy), at(0)).unwrap());
        assert!(!ready_to_dispatch(Err(Issue::Busy), at(400)).unwrap());
        assert!(ready_to_dispatch(Ok(()), at(440)).unwrap());
        assert!(ready_to_dispatch(Err(Issue::Busy), at(500)).is_err());
        for issue in [
            Issue::App,
            Issue::Window,
            Issue::Secure,
            Issue::Field,
            Issue::Selection,
            Issue::Draft,
            Issue::Access,
        ] {
            assert!(ready_to_dispatch(Err(issue), at(0)).is_err());
        }
    }

    #[test]
    fn temporary_web_focus_cannot_redirect_the_transcript() {
        assert_eq!(
            replacement(Some("AXWebArea"), |_| panic!()),
            Err(Issue::Busy)
        );
        for role in ["AXTextArea", "AXTextField", "AXComboBox"] {
            assert_eq!(replacement(Some(role), |r| r == role), Ok(()));
            assert_eq!(replacement(Some(role), |_| false), Err(Issue::Field));
        }
        assert_eq!(
            replacement(Some("AXButton"), |_| panic!()),
            Err(Issue::Field)
        );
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
    fn only_enabled_standard_paste_is_used() {
        assert!(paste_command(Some("paste:"), || true));
        assert!(!paste_command(Some("paste:"), || false));
        assert!(!paste_command(Some("pasteAndMatchStyle:"), || true));
        assert!(!paste_command(Some("send:"), || true));
        assert!(!paste_command(None, || true));
    }

    #[test]
    fn paste_readback_must_survive_a_draft_reset() {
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
    fn slow_editor_keeps_clipboard_until_consumed_or_timed_out() {
        let ms = Duration::from_millis;
        assert!(!restore_due(ms(500), false, false));
        assert!(restore_due(ms(500), true, false));
        assert!(restore_due(ms(500), false, true));
        assert!(restore_due(ms(1200), false, false));
        let mut since = None;
        assert!(!confirmed(true, &mut since, ms(1000), true));
        assert!(confirmed(true, &mut since, ms(1300), true));
    }

    #[test]
    fn readback_waits_for_changed_draft() {
        assert!(!matches_result("a", "a", "a\n"));
        assert!(matches_result("old", "Hello\u{a0}world\r\n", "Hello world"));
        assert!(!matches_result("old", "changed elsewhere", "Hello world"));
        assert!(matches_result("old", "one\r\ntwo", "one\ntwo"));
    }
}
