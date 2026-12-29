// GPUI's macOS window bounds are display-local and top-down. AppKit's
// visibleFrame uses global bottom-up coordinates and excludes the Dock.
use gpui::{App, Bounds, DisplayId, Pixels, Window, point, px, size};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSColor, NSEvent, NSPanel, NSScreen, NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Clone, Copy)]
pub(super) struct Screen {
    pub id: DisplayId,
    frame: NSRect,
    visible: NSRect,
}
fn contains(rect: NSRect, point: NSPoint) -> bool {
    (rect.origin.x..rect.origin.x + rect.size.width).contains(&point.x)
        && (rect.origin.y..rect.origin.y + rect.size.height).contains(&point.y)
}
fn panel_frame(area: NSRect, width: f64, height: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(
            (area.origin.x + (area.size.width - width) / 2.).round(),
            area.origin.y + 22.,
        ),
        NSSize::new(width, height),
    )
}
fn local_bounds(screen: NSRect, rect: NSRect) -> Bounds<Pixels> {
    Bounds::new(
        point(
            px((rect.origin.x - screen.origin.x) as f32),
            px((screen.origin.y + screen.size.height - rect.origin.y - rect.size.height) as f32),
        ),
        size(px(rect.size.width as f32), px(rect.size.height as f32)),
    )
}
impl Screen {
    pub fn under_pointer(cx: &App) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let pointer = NSEvent::mouseLocation();
        let screen = NSScreen::screens(mtm)
            .iter()
            .find(|s| contains(s.frame(), pointer))
            .or_else(|| NSScreen::mainScreen(mtm))?;
        let number = screen
            .deviceDescription()
            .objectForKey(&NSString::from_str("NSScreenNumber"))?;
        let id = number.downcast_ref::<NSNumber>()?.as_u32();
        let display = cx
            .displays()
            .into_iter()
            .find(|d| u32::from(d.id()) == id)?;
        Some(Self {
            id: display.id(),
            frame: screen.frame(),
            visible: screen.visibleFrame(),
        })
    }
    pub fn bounds(self, width: f64, height: f64) -> Bounds<Pixels> {
        local_bounds(self.frame, panel_frame(self.visible, width, height))
    }
}

pub fn configure(window: &Window, width: f64, height: f64, first: bool, cx: &App) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // The raw AppKit handle is GPUI's NSView. Retain the owning panel while
    // the resize runs outside GPUI's update, as AppKit can call back on resize.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(native) = view.window() else { return };
    let Ok(panel) = native.downcast::<NSPanel>() else {
        return;
    };
    if first {
        panel.setStyleMask(NSWindowStyleMask::NonactivatingPanel);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setFloatingPanel(true);
        panel.setHidesOnDeactivate(false);
        panel.setMovable(false);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
    }
    let Some(screen) = panel.screen() else { return };
    let rect = panel_frame(screen.visibleFrame(), width, height);
    if first {
        panel.setFrame_display(rect, false);
        panel.orderFrontRegardless();
    } else {
        cx.foreground_executor()
            .spawn(async move {
                panel.setFrame_display(rect, true);
            })
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_stays_above_dock_on_offset_screens() {
        for (x, y) in [(-1920., 150.), (1512., -324.), (0., 1080.), (0., -1080.)] {
            let screen = NSRect::new(NSPoint::new(x, y), NSSize::new(1920., 1080.));
            let area = NSRect::new(NSPoint::new(x + 60., y + 70.), NSSize::new(1860., 980.));
            assert!(contains(screen, NSPoint::new(x + 80., y + 350.)));
            assert!(!contains(screen, NSPoint::new(x + 1920., y)));
            for (width, height) in [(288., 42.), (288., 89.), (288., 248.), (356., 118.)] {
                let rect = panel_frame(area, width, height);
                assert_eq!(rect.origin.y, y + 92.);
                let bounds = local_bounds(screen, rect);
                assert_eq!(bounds.bottom(), px(988.));
                assert_eq!(bounds.center().x, px(990.));
            }
        }
    }
}
