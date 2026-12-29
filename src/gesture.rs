use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Key {
    Control,
    Alt,
    Meta,
    F18,
    F19,
}
impl Key {
    pub const ALL: [Self; 5] = [Self::Control, Self::Alt, Self::Meta, Self::F18, Self::F19];
    pub fn name(self) -> &'static str {
        match self {
            Self::Control => "Right Control",
            Self::Alt => {
                if cfg!(target_os = "macos") {
                    "Right Option"
                } else {
                    "Right Alt"
                }
            }
            Self::Meta => {
                if cfg!(target_os = "macos") {
                    "Right Command"
                } else {
                    "Right Super"
                }
            }
            Self::F18 => "F18",
            Self::F19 => "F19",
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Keys {
    pub trigger: bool,
    pub alt: bool,
    pub esc: bool,
    pub other: bool,
}
#[derive(PartialEq, Debug)]
pub enum Action {
    Start,
    Lock,
    Cancel,
    Finish(bool),
    Cycle,
}
#[derive(Default)]
pub struct Gesture {
    prev: Keys,
    down: Option<Instant>,
    alt: Option<Instant>,
    pub locked: bool,
}
impl Gesture {
    pub fn reset(&mut self) {
        self.down = None;
        self.locked = false;
        self.alt = None
    }
    pub fn update(&mut self, k: Keys, now: Instant) -> Option<Action> {
        let prev = std::mem::replace(&mut self.prev, k);
        if k.esc && !prev.esc {
            self.reset();
            return Some(Action::Cancel);
        }
        if k.other || k.esc {
            self.alt = None;
            if self.down.take().is_some() && !self.locked {
                return Some(Action::Cancel);
            }
            return None;
        }
        if k.trigger && !prev.trigger && !prev.alt {
            self.down = Some(now);
            if k.alt {
                self.alt = Some(now)
            }
            if !self.locked {
                return Some(Action::Start);
            }
        }
        if k.alt && !prev.alt && (self.down.is_some() || self.locked) {
            self.alt = Some(now)
        }
        let tap = self
            .alt
            .is_some_and(|start| now.duration_since(start) < Duration::from_millis(500));
        if !k.trigger
            && let Some(start) = self.down.take()
        {
            if self.locked || now.duration_since(start) >= Duration::from_millis(320) {
                self.reset();
                return Some(Action::Finish(tap));
            }
            self.locked = true;
            if !k.alt && tap {
                self.alt = None;
                return Some(Action::Cycle);
            }
            return Some(Action::Lock);
        }
        if !k.alt && self.alt.take().is_some() && tap {
            return Some(Action::Cycle);
        }
        None
    }
}
#[test]
fn tap_hold_chord() {
    let mut g = Gesture::default();
    let now = Instant::now();
    let mut step = |ms, trigger, alt, other| {
        g.update(
            Keys {
                trigger,
                alt,
                other,
                esc: false,
            },
            now + Duration::from_millis(ms),
        )
    };
    assert_eq!(step(0, true, false, false), Some(Action::Start));
    assert_eq!(step(319, false, false, false), Some(Action::Lock));
    step(400, false, true, false);
    assert_eq!(step(450, false, false, false), Some(Action::Cycle));
    assert_eq!(step(500, true, false, false), None);
    assert_eq!(step(505, false, false, false), Some(Action::Finish(false)));
    step(600, true, false, false);
    step(850, true, true, false);
    assert_eq!(step(920, false, true, false), Some(Action::Finish(true)));
    step(940, false, false, false);
    step(970, true, false, false);
    assert_eq!(step(985, true, false, true), Some(Action::Cancel));
}
