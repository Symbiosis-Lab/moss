//! What a non-opaque window shows where no webview draws: the action panel's
//! slot while its page is hidden for a navigation. It must be the shell's colour,
//! never the desktop, and the window must stay non-opaque for its rounded corners.
#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;

    use objc2::encode::{Encoding, RefEncode};
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2::MainThreadOnly;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
    use objc2_web_kit::WKWebView;

    #[repr(C)]
    struct CGContext {
        _opaque: [u8; 0],
    }
    // SAFETY: CGContextRef is a pointer to the opaque struct CGContext.
    unsafe impl RefEncode for CGContext {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGContext", &[]));
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits: usize, row: usize, space: *mut c_void, info: u32) -> *mut CGContext;
        fn CGContextRelease(context: *mut CGContext);
    }
    const PREMULTIPLIED_LAST: u32 = 1;

    const W: usize = 400;
    const H: usize = 300;

    /// The content view's layer tree drawn into RGBA, as the window composites it.
    fn render(window: &NSWindow) -> Vec<u8> {
        let mut pixels = vec![0u8; W * H * 4];
        let content = window.contentView().expect("a content view");
        unsafe {
            let space = CGColorSpaceCreateDeviceRGB();
            let context = CGBitmapContextCreate(pixels.as_mut_ptr().cast(), W, H, 8, W * 4, space, PREMULTIPLIED_LAST);
            let layer: *mut AnyObject = msg_send![&*content, layer];
            assert!(!layer.is_null(), "the content view is layer-backed");
            let _: () = msg_send![layer, renderInContext: context];
            CGContextRelease(context);
            CGColorSpaceRelease(space);
        }
        pixels
    }

    pub fn run() {
        let mtm = MainThreadMarker::new().expect("the test runs on the main thread");
        NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(W as f64, H as f64));
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm), frame, NSWindowStyleMask::Titled, NSBackingStoreType::Buffered, false)
        };
        let content = window.contentView().expect("a content view");
        // The action panel's webview in its slot on the left, hidden while its next page loads.
        let slot = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, H as f64));
        let panel = unsafe { WKWebView::initWithFrame(WKWebView::alloc(mtm), slot) };
        content.addSubview(&panel);
        panel.setHidden(true);

        moss::system::utils::chrome::set_opacity(&window, false);
        moss::system::utils::chrome::fill_backing(&window, tauri::window::Color(0x1a, 0x18, 0x16, 0xff));

        assert!(!window.isOpaque(), "windowed mode stays non-opaque, for the rounded shadow");
        assert_eq!(window.backgroundColor().alphaComponent(), 0.0, "the corners outside the mask stay clear");
        let pixels = render(&window);
        let at = ((H / 2) * W + 100) * 4;
        let pixel = &pixels[at..at + 4];
        assert_eq!(pixel[3], 0xff, "the hidden panel's slot shows through to the desktop: {pixel:?}");
        for (got, want) in pixel[..3].iter().zip([0x1a, 0x18, 0x16]) {
            assert!(got.abs_diff(want) <= 3, "the hidden panel's slot is the shell's colour: {pixel:?}");
        }
        println!("window_paint_native: ok");
    }
}
