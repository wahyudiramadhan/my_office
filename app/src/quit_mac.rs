//! macOS: Cmd+Q, the Dock's Quit and log-out ask the app before quitting.
//! They all go through `-[NSApplication terminate:]`, which asks the app delegate's
//! `applicationShouldTerminate:`. winit's delegate has none, so we add one at runtime.

use std::cell::RefCell;

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, ffi, msg_send, sel};

type MayQuit = Box<dyn Fn() -> bool>;

thread_local! {
    static MAY_QUIT: RefCell<Option<MayQuit>> = const { RefCell::new(None) };
}

const TERMINATE_CANCEL: usize = 0;
const TERMINATE_NOW: usize = 1;

extern "C-unwind" fn should_terminate(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
    let ok = MAY_QUIT.with(|m| m.borrow().as_ref().is_none_or(|f| f()));
    if ok { TERMINATE_NOW } else { TERMINATE_CANCEL }
}

/// `may_quit` runs on the main thread when the OS asks to quit: true quits now; false cancels
/// (it should start the app's own exit flow, which quits later). Call after the window exists.
pub fn install(may_quit: impl Fn() -> bool + 'static) {
    MAY_QUIT.with(|m| *m.borrow_mut() = Some(Box::new(may_quit)));
    // SAFETY: plain AppKit messages on the main thread; the added method's signature matches
    // its type encoding (NSApplicationTerminateReply is NSUInteger = 'Q').
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![app, delegate];
        if delegate.is_null() {
            eprintln!("quit hook: no app delegate; Cmd+Q will not ask about unsaved changes");
            return;
        }
        let cls = ffi::object_getClass(delegate) as *mut AnyClass;
        let imp: Imp = std::mem::transmute(should_terminate as extern "C-unwind" fn(_, _, _) -> _);
        if !ffi::class_addMethod(cls, sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr()).as_bool() {
            eprintln!("quit hook: delegate already has applicationShouldTerminate:; left as is");
        }
    }
}
