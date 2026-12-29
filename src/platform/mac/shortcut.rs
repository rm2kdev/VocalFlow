// The status indicator reflects an enabled, listen-only session tap with the
// full keyboard mask. macOS may grant modifier events but omit key down/up.
use crate::gesture::{Key, Keys};
use core_foundation::{
    base::TCFType,
    mach_port::{CFMachPortInvalidate, CFMachPortRef},
    runloop::{CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes},
};
use core_graphics::event::{
    CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, EventField,
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

const MASK: u64 = (1 << 10) | (1 << 11) | (1 << 12);
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TapInfo {
    id: u32,
    location: u32,
    options: u32,
    events: u64,
    owner: i32,
    target: i32,
    enabled: bool,
    latency: [f32; 3],
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGGetEventTapList(max: u32, list: *mut TapInfo, count: *mut u32) -> i32;
    fn CGEventTapIsEnabled(port: CFMachPortRef) -> bool;
}
impl TapInfo {
    fn complete(&self) -> bool {
        self.owner == std::process::id() as i32
            && self.enabled
            && self.location == CGEventTapLocation::Session as u32
            && self.options == CGEventTapOptions::ListenOnly as u32
            && self.events & MASK == MASK
    }
}
fn has_keyboard_mask() -> bool {
    let mut count = 0;
    unsafe {
        if CGGetEventTapList(0, std::ptr::null_mut(), &mut count) != 0 {
            return false;
        }
        let mut list = vec![TapInfo::default(); count as usize + 4];
        if CGGetEventTapList(list.len() as u32, list.as_mut_ptr(), &mut count) != 0 {
            return false;
        }
        list.iter().take(count as usize).any(TapInfo::complete)
    }
}

#[derive(Default)]
struct Input {
    current: Keys,
    pending: VecDeque<(Keys, Instant)>,
    interrupted: bool,
}
impl Input {
    fn receive(&mut self, key: Key, cycle: bool, kind: CGEventType, code: i64, flags: u64) {
        let (trigger, mask) = match key {
            Key::Control => (62, 0x2000),
            Key::Alt => (61, 0x40),
            Key::Meta => (54, 0x10),
            Key::F18 => (79, 0),
            Key::F19 => (80, 0),
        };
        let down = matches!(kind, CGEventType::KeyDown);
        let mut next = self.current;
        let option_mask = if cycle { 0x60 & !mask } else { 0 };
        next.other = flags & 0x207f & !(mask | option_mask) != 0;
        if code == trigger {
            next.trigger = if mask == 0 { down } else { flags & mask != 0 };
        } else if cycle && matches!(code, 58 | 61) {
            next.alt = flags & option_mask != 0;
        } else if code == 53 {
            next.esc = down;
        } else if down && (next.trigger || next.alt) {
            next.other = true;
        } else if !matches!(kind, CGEventType::FlagsChanged) || !(next.trigger || next.alt) {
            return;
        }
        // Never queue characters or unrelated keycodes. Preserve short taps
        // that both begin and end between two GPUI frames.
        self.current = next;
        if self.pending.len() >= 32 {
            self.interrupted = true;
            return;
        }
        self.pending.push_back((next, Instant::now()));
    }
}

struct Listener {
    tap: CGEventTap<'static>,
    source: CFRunLoopSource,
    input: Rc<RefCell<Input>>,
}
impl Listener {
    fn start(key: Key, cycle: bool) -> Option<Self> {
        use CGEventType::*;
        let input = Rc::new(RefCell::new(Input::default()));
        let queue = input.clone();
        let tap = CGEventTap::new(
            CGEventTapLocation::Session,
            CGEventTapPlacement::TailAppendEventTap,
            CGEventTapOptions::ListenOnly,
            vec![KeyDown, KeyUp, FlagsChanged],
            move |_, kind, event| {
                let mut input = queue.borrow_mut();
                if matches!(kind, TapDisabledByTimeout | TapDisabledByUserInput) {
                    input.interrupted = true;
                } else if !matches!(kind, KeyDown)
                    || event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) == 0
                {
                    input.receive(
                        key,
                        cycle,
                        kind,
                        event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE),
                        event.get_flags().bits(),
                    );
                }
                None
            },
        )
        .ok()?;
        let source = tap.mach_port.create_runloop_source(0).ok()?;
        CFRunLoop::get_main().add_source(&source, unsafe { kCFRunLoopCommonModes });
        tap.enable();
        let listener = Self { tap, source, input };
        (listener.enabled() && has_keyboard_mask()).then_some(listener)
    }
    fn enabled(&self) -> bool {
        !self.input.borrow().interrupted
            && unsafe { CGEventTapIsEnabled(self.tap.mach_port.as_concrete_TypeRef()) }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        // Detach from the main loop before the callback storage is released.
        unsafe {
            CFRunLoop::get_main().remove_source(&self.source, kCFRunLoopCommonModes);
            CFMachPortInvalidate(self.tap.mach_port.as_concrete_TypeRef());
        }
    }
}

#[derive(Default)]
pub struct Keyboard {
    listener: Option<Listener>,
    last_check: Option<Instant>,
    config: Option<(Key, bool)>,
    interrupted: bool,
}
impl Keyboard {
    pub fn available(&self) -> bool {
        self.listener.as_ref().is_some_and(Listener::enabled)
    }
    pub fn refresh(&mut self, key: Key, cycle: bool) {
        self.last_check = Some(Instant::now());
        let config = Some((key, cycle));
        let allowed = unsafe { CGPreflightListenEventAccess() }
            || super::input_granted()
            || super::accessibility();
        if self.config == config && allowed && self.available() && has_keyboard_mask() {
            return;
        }
        self.interrupted |= self.listener.take().is_some() && self.config == config;
        self.config = config;
        if allowed {
            self.listener = Listener::start(key, cycle);
        }
    }
    pub fn poll(&mut self, key: Key, cycle: bool) -> Option<(Keys, Instant)> {
        if self.config != Some((key, cycle))
            || self
                .last_check
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
            || (self.listener.is_some() && !self.available())
        {
            self.refresh(key, cycle)
        }
        self.listener
            .as_ref()?
            .input
            .borrow_mut()
            .pending
            .pop_front()
    }
    pub fn take_interruption(&mut self) -> bool {
        std::mem::take(&mut self.interrupted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_partial_or_foreign_listener() {
        let mut info = TapInfo {
            owner: std::process::id() as i32,
            location: 1,
            options: 1,
            enabled: true,
            events: MASK,
            ..Default::default()
        };
        assert!(info.complete());
        info.events = 1 << 12;
        assert!(!info.complete());
        info.events = MASK;
        info.owner += 1;
        assert!(!info.complete());
    }
    #[test]
    fn short_taps_escape_and_chords() {
        use CGEventType::*;
        let mut input = Input::default();
        for (kind, code, flags) in [
            (KeyDown, 0, 0),
            (FlagsChanged, 62, 0x2000),
            (FlagsChanged, 62, 0),
            (FlagsChanged, 58, 0x20),
            (FlagsChanged, 58, 0),
            (KeyDown, 53, 0),
            (KeyUp, 53, 0),
            (FlagsChanged, 62, 0x2002),
        ] {
            input.receive(Key::Control, true, kind, code, flags);
        }
        let q = input.pending;
        assert_eq!(q.len(), 7);
        assert!(q[0].0.trigger && !q[1].0.trigger);
        assert!(q[2].0.alt && !q[3].0.alt);
        assert!(q[4].0.esc && !q[5].0.esc);
        assert!(q[6].0.other);
    }
}
