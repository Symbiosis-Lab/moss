//! moss's scripts, clicks and file drops in a page it fills, on the view alone, so a native
//! test (`tests/panel_input_native.rs`) runs what the app runs.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSDragOperation, NSDraggingDestination, NSDraggingFormation, NSDraggingInfo, NSDraggingItem, NSDraggingItemEnumerationOptions, NSImage,
    NSPasteboard, NSPasteboardReadingOptionKey, NSPasteboardWriting, NSSpringLoadingHighlight, NSView, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSDictionary, NSError, NSInteger, NSPoint, NSString, NSURL};
use objc2_web_kit::{WKContentWorld, WKWebView};
use std::ptr::NonNull;
use std::time::Duration;
use tauri::Manager;

/// moss's world in every page it fills, apart from the page's own scripts.
const WORLD: &str = "moss";

thread_local! {
    /// Held for the app's life (on the main thread): WebKit names a world only
    /// while someone holds it, and the next script under a released name runs
    /// in a new world that cannot see what the one before left in the page.
    static HELD: std::cell::OnceCell<Retained<WKContentWorld>> = const { std::cell::OnceCell::new() };
}

fn world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
    // SAFETY: a class method returning a retained world; `mtm` proves the main thread.
    HELD.with(|held| held.get_or_init(|| unsafe { WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm) }).clone())
}

/// Run `body` in the page with `job` as its argument; `done` gets the text it resolves to.
pub fn run(view: &WKWebView, mtm: MainThreadMarker, body: &str, job: &str, done: impl Fn(Result<String, String>) + 'static) {
    let value: Retained<AnyObject> = Retained::into_super(Retained::into_super(NSString::from_str(job)));
    let arguments = NSDictionary::from_retained_objects(&[&*NSString::from_str("job")], &[value]);
    let handler = block2::RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit passes a valid NSError or a result (possibly nil), read only here.
        if let Some(error) = unsafe { error.as_ref() } {
            done(Err(format!("{}: {}", crate::platform::SCRIPT_FAILED, error.localizedDescription())));
            return;
        }
        // SAFETY: a JS string comes back as NSString; anything else is refused below.
        let text = unsafe { result.as_ref() }.and_then(|r| r.downcast_ref::<NSString>()).map(|s| s.to_string());
        done(text.ok_or_else(|| "the script answered no text".to_string()));
    });
    // SAFETY: every argument is valid for this call; WebKit retains what it keeps.
    unsafe {
        view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(body),
            Some(&arguments),
            None,
            &world(mtm),
            Some(&handler),
        );
    }
}

/// `callAsyncJavaScript:arguments:inFrame:inContentWorld:completionHandler:`,
/// which awaits the function's promise and hands back what it resolves to:
/// `eval` answers nothing, and a remote page in the panel has no IPC.
pub(super) fn call(app: &tauri::AppHandle, label: &str, body: &str, job: &str, timeout: Duration) -> Result<String, String> {
    let webview = app.get_webview(label).ok_or_else(|| format!("{label} webview not found"))?;
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let body = body.to_string();
    let job = job.to_string();
    webview
        .with_webview(move |platform_webview| {
            // SAFETY: with_webview's closure runs on the main thread and the
            // pointer is the webview's own WKWebView, live for this closure.
            let Some(ptr) = NonNull::new(platform_webview.inner() as *mut AnyObject) else {
                let _ = tx.send(Err("webview has no native handle".to_string()));
                return;
            };
            let Some(mtm) = MainThreadMarker::new() else {
                let _ = tx.send(Err("not on main thread".to_string()));
                return;
            };
            // SAFETY: checked non-null above; a live WKWebView for this closure.
            let wkwebview: &WKWebView = unsafe { ptr.cast().as_ref() };
            run(wkwebview, mtm, &body, &job, move |answer| { let _ = tx.send(answer); });
        })
        .map_err(|e| format!("with_webview failed: {e}"))?;
    rx.recv_timeout(timeout).map_err(|_| "the editor did not answer in time".to_string())?
}

/// `click_webview`, on the view alone.
pub fn click(view: &NSView, x: f64, y: f64) {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    let Some(window) = view.window() else { return };
    // WKWebView is flipped, so view points are top-left.
    let at = view.convertPoint_toView(NSPoint::new(x, y), None);
    let uptime = objc2_foundation::NSProcessInfo::processInfo().systemUptime();
    for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        let Some(event) = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, at, NSEventModifierFlags::empty(), uptime, window.windowNumber(), None, 0, 1, 1.0,
        ) else { return };
        if kind == NSEventType::LeftMouseDown { view.mouseDown(&event) } else { view.mouseUp(&event) }
    }
    window.makeFirstResponder(None);
}

struct Dragged { window: Retained<NSWindow>, at: NSPoint, board: Retained<NSPasteboard> }

define_class!(
    /// The drag a view is told of, with a pasteboard of its own.
    ///
    /// # Safety
    /// - `NSObject` has no subclassing requirements.
    /// - Does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MossFileDrag"]
    #[ivars = Dragged]
    struct DragInfo;

    unsafe impl NSObjectProtocol for DragInfo {}

    unsafe impl NSDraggingInfo for DragInfo {
        #[unsafe(method_id(draggingDestinationWindow))]
        fn window(&self) -> Option<Retained<NSWindow>> { Some(self.ivars().window.clone()) }
        #[unsafe(method(draggingSourceOperationMask))]
        fn operations(&self) -> NSDragOperation { NSDragOperation::Copy }
        #[unsafe(method(draggingLocation))]
        fn location(&self) -> NSPoint { self.ivars().at }
        #[unsafe(method(draggedImageLocation))]
        fn image_location(&self) -> NSPoint { self.ivars().at }
        #[unsafe(method_id(draggedImage))]
        fn image(&self) -> Option<Retained<NSImage>> { None }
        #[unsafe(method_id(draggingPasteboard))]
        fn pasteboard(&self) -> Retained<NSPasteboard> { self.ivars().board.clone() }
        #[unsafe(method_id(draggingSource))]
        fn source(&self) -> Option<Retained<AnyObject>> { None }
        #[unsafe(method(draggingSequenceNumber))]
        fn sequence(&self) -> NSInteger { std::ptr::from_ref(self) as NSInteger }
        #[unsafe(method(slideDraggedImageTo:))]
        fn slide(&self, _to: NSPoint) {}
        #[unsafe(method_id(namesOfPromisedFilesDroppedAtDestination:))]
        fn promised(&self, _at: &NSURL) -> Option<Retained<NSArray<NSString>>> { None }
        #[unsafe(method(draggingFormation))]
        fn formation(&self) -> NSDraggingFormation { NSDraggingFormation::None }
        #[unsafe(method(setDraggingFormation:))]
        fn set_formation(&self, _formation: NSDraggingFormation) {}
        #[unsafe(method(animatesToDestination))]
        fn animates(&self) -> bool { false }
        #[unsafe(method(setAnimatesToDestination:))]
        fn set_animates(&self, _animates: bool) {}
        #[unsafe(method(numberOfValidItemsForDrop))]
        fn items(&self) -> NSInteger { 1 }
        #[unsafe(method(setNumberOfValidItemsForDrop:))]
        fn set_items(&self, _items: NSInteger) {}
        #[unsafe(method(enumerateDraggingItemsWithOptions:forView:classes:searchOptions:usingBlock:))]
        fn each_item(
            &self,
            _options: NSDraggingItemEnumerationOptions,
            _view: Option<&NSView>,
            _classes: &NSArray<AnyClass>,
            _search: &NSDictionary<NSPasteboardReadingOptionKey, AnyObject>,
            _block: &block2::DynBlock<dyn Fn(NonNull<NSDraggingItem>, NSInteger, NonNull<Bool>)>,
        ) {}
        #[unsafe(method(springLoadingHighlight))]
        fn highlight(&self) -> NSSpringLoadingHighlight { NSSpringLoadingHighlight::None }
        #[unsafe(method(resetSpringLoading))]
        fn reset_spring(&self) {}
    }
);

thread_local! {
    /// The drag under way, between its moves.
    static DRAG: std::cell::RefCell<Option<Retained<DragInfo>>> = const { std::cell::RefCell::new(None) };
}

/// `drag_webview`, on the view alone.
pub fn drag(view: &NSView, drag: crate::platform::FileDrag) {
    use crate::platform::FileDrag;
    let under_way = DRAG.take();
    match drag {
        FileDrag::Over { file, x, y } => {
            let (Some(window), Some(mtm)) = (view.window(), MainThreadMarker::new()) else { return };
            let board = NSPasteboard::pasteboardWithUniqueName();
            let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
            if !board.writeObjects(&NSArray::from_retained_slice(&[ProtocolObject::<dyn NSPasteboardWriting>::from_retained(url)])) { return }
            let at = view.convertPoint_toView(NSPoint::new(x, y), None);
            let info = DragInfo::alloc(mtm).set_ivars(Dragged { window, at, board });
            // SAFETY: NSObject's plain initializer.
            let info: Retained<DragInfo> = unsafe { msg_send![super(info), init] };
            view.draggingEntered(ProtocolObject::from_ref(&*info));
            DRAG.set(Some(info));
        }
        FileDrag::Drop => {
            let Some(info) = under_way else { return };
            let sender = ProtocolObject::from_ref(&*info);
            if view.draggingUpdated(sender) == NSDragOperation::None {
                view.draggingExited(Some(sender));
            } else if view.prepareForDragOperation(sender) && view.performDragOperation(sender) {
                view.concludeDragOperation(Some(sender));
            }
            DRAG.set(Some(info));
        }
        // SAFETY: the board is our own, under a name nobody else has.
        FileDrag::End => if let Some(info) = under_way { unsafe { let _: () = msg_send![&*info.ivars().board, releaseGlobally]; } },
    }
}
