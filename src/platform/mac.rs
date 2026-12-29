use super::replaced;
mod insertion;
mod shortcut;
use accessibility_sys::*;
use core_foundation::{
    base::{CFType, TCFType},
    string::CFString,
};
pub use insertion::{Insertion, insertion_access};
use objc2::{
    class, msg_send,
    runtime::{AnyObject, Bool},
};
pub use shortcut::Keyboard;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(kind: u32) -> u32;
    fn IOHIDRequestAccess(kind: u32) -> bool;
}
const LISTEN: u32 = 1;
pub fn input_granted() -> bool {
    unsafe { IOHIDCheckAccess(LISTEN) == 0 }
}
pub fn request_input() {
    if unsafe { IOHIDCheckAccess(LISTEN) } == 2 {
        unsafe {
            IOHIDRequestAccess(LISTEN);
        }
    } else {
        privacy("ListenEvent")
    }
}
pub fn request_accessibility() {
    if accessibility() {
        privacy("Accessibility");
        return;
    }
    use core_foundation::{boolean::CFBoolean, dictionary::CFDictionary};
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
    }
}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: *const AnyObject;
}

pub fn microphone() -> i64 {
    unsafe { msg_send![class!(AVCaptureDevice),authorizationStatusForMediaType:AVMediaTypeAudio] }
}
pub fn request_mic() {
    if microphone() == 0 {
        let block = block2::RcBlock::new(|_: Bool| {});
        unsafe {
            let _: () = msg_send![class!(AVCaptureDevice),requestAccessForMediaType:AVMediaTypeAudio,completionHandler:&*block];
        }
    } else {
        privacy("Microphone")
    }
}
pub fn privacy(pane: &str) {
    let _ = open::that(format!(
        "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_{pane}"
    ));
}
pub fn accessibility() -> bool {
    unsafe { AXIsProcessTrusted() }
}
fn attr(element: &CFType, key: &str) -> Option<CFType> {
    let mut raw = std::ptr::null();
    unsafe {
        if element.type_of() != AXUIElementGetTypeID()
            || AXUIElementCopyAttributeValue(
                element.as_CFTypeRef() as _,
                CFString::new(key).as_concrete_TypeRef(),
                &mut raw,
            ) != 0
            || raw.is_null()
        {
            return None;
        }
        Some(CFType::wrap_under_create_rule(raw))
    }
}
fn string(element: &CFType, key: &str) -> Option<String> {
    Some(attr(element, key)?.downcast::<CFString>()?.to_string())
}
pub use insertion::{PendingFocus, Target};
