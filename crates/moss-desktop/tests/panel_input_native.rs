//! Who a filled page listens to, in a real WKWebView with the app's own scripts,
//! clicks and drops: moss while it is out of sight, the person once it is handed over.
//! The render gate runs every script in one page world and cannot see this.
#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use moss::platform::page;
    use moss::plugins::runtime::browser::{pictures, EditorFill};
    use objc2::rc::Retained;
    use objc2::MainThreadOnly;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSPasteboard, NSView, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSPoint, NSProcessInfo, NSRect, NSRunLoop, NSSize, NSString};
    use objc2_web_kit::WKWebView;

    const FILL: &str = include_str!("../src/plugins/runtime/browser/fill/fill_editor.js");
    const PAGE: &str = r#"<!doctype html><body style="margin:0">
        <div id="ed" contenteditable="true" style="height:80px">text</div>
        <button id="cover" style="position:absolute;left:0;top:200px;width:100px;height:40px">Add a cover</button>
        <script>
          const heard = [], note = (e) => { if (e.isTrusted) heard.push(e.type + " " + e.target.id); };
          for (const el of [ed, cover]) for (const type of ["click", "keydown"]) el.addEventListener(type, note);
          document.title = "ready";
        </script>"#;
    /// An editor that takes pasted text and no picture file from a script; `takes`
    /// says what it does with a person's drop.
    const EDITOR: &str = r#"<!doctype html><meta charset="utf-8"><body style="margin:0">
        <div id="ed" contenteditable="true" style="font:16px/24px sans-serif"></div>
        <script>
          const takes = "TAKES", heard = [];
          ed.addEventListener("paste", (e) => {
            e.preventDefault();
            if (e.clipboardData.files.length) return;
            const range = getSelection().getRangeAt(0);
            range.deleteContents();
            range.insertNode(range.createContextualFragment(e.clipboardData.getData("text/html")));
          });
          ed.addEventListener("dragover", (e) => e.preventDefault());
          if (takes !== "a drag but not its drop") {
            ed.addEventListener("drop", (e) => {
              e.preventDefault();
              const late = takes === "one file, late";
              if (!(takes === "dropped files" || late && !ed.querySelector("img")) || !e.isTrusted) return;
              const file = e.dataTransfer.files[0], img = document.createElement("img");
              img.src = URL.createObjectURL(file);
              img.alt = file.name + " " + file.size;
              document.caretRangeFromPoint(e.clientX, e.clientY).insertNode(img);
              setTimeout(() => { img.src = "https://media.invalid/" + file.name; }, late ? 17000 : 1000);
            });
          }
          document.title = "ready";
        </script>"#;
    const IN_TEXT: (f64, f64) = (50.0, 20.0);

    struct Panel { mtm: MainThreadMarker, window: Retained<NSWindow>, view: Retained<WKWebView> }

    impl Panel {
        fn open(mtm: MainThreadMarker, page: &str) -> Self {
            let frame = NSRect::new(NSPoint::new(60.0, 60.0), NSSize::new(400.0, 300.0));
            // SAFETY: plain initializers on the main thread; the window is kept by `Panel`.
            let (window, view) = unsafe {
                let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm), frame, NSWindowStyleMask::Titled, NSBackingStoreType::Buffered, false);
                window.setReleasedWhenClosed(false);
                let view = WKWebView::initWithFrame(WKWebView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
                view.loadHTMLString_baseURL(&NSString::from_str(page), None);
                (window, view)
            };
            window.setContentView(Some(&view));
            // On screen, so WebKit lays the page out, and seen by nobody.
            window.setAlphaValue(0.0);
            window.orderFront(None);
            let panel = Self { mtm, window, view };
            let deadline = Instant::now() + Duration::from_secs(30);
            while unsafe { panel.view.title() }.map(|t| t.to_string()).as_deref() != Some("ready") {
                assert!(Instant::now() < deadline, "the page did not load");
                spin(Duration::from_millis(50));
            }
            spin(Duration::from_millis(500));
            panel
        }

        /// One script of the fill, each its own call as in the app.
        fn step(&self, job: serde_json::Value) -> serde_json::Value {
            let answer = Rc::new(RefCell::new(None));
            let slot = answer.clone();
            // The app drains a pool per event, which is what lets go of a world nobody holds.
            objc2::rc::autoreleasepool(|_| page::run(&self.view, self.mtm, FILL, &job.to_string(), move |a| { slot.replace(Some(a)); }));
            let deadline = Instant::now() + Duration::from_secs(20);
            while answer.borrow().is_none() {
                assert!(Instant::now() < deadline, "no answer to {job}");
                spin(Duration::from_millis(10));
            }
            let text = answer.take().unwrap().unwrap();
            serde_json::from_str(&text).unwrap()
        }

        fn click(&self, (x, y): (f64, f64)) {
            let view: &NSView = &self.view;
            page::click(view, x, y);
            spin(Duration::from_millis(400));
        }

        fn press_a(&self) {
            self.window.makeFirstResponder(Some(&self.view));
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let a = NSString::from_str("a");
                let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind, NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), NSProcessInfo::processInfo().systemUptime(),
                    self.window.windowNumber(), None, &a, &a, false, 0,
                ).unwrap();
                if kind == NSEventType::KeyDown { self.view.keyDown(&event) } else { self.view.keyUp(&event) }
            }
            spin(Duration::from_millis(400));
        }

        /// What the page has heard since the last call, and its text. The page's own
        /// world is out of reach of moss's, so it is read through the title.
        fn heard(&self) -> String {
            let script = NSString::from_str("document.title = heard.splice(0).join(', ') + ' | ' + ed.textContent");
            unsafe { self.view.evaluateJavaScript_completionHandler(&script, None) };
            spin(Duration::from_millis(300));
            unsafe { self.view.title() }.map(|t| t.to_string()).unwrap_or_default()
        }
    }

    /// An article of two pictures put into an editor that `takes` drops so, as the
    /// app does it out of sight: the answer, and what the editor then holds.
    fn filled(mtm: MainThreadMarker, takes: &str) -> (serde_json::Value, String) {
        let panel = Panel::open(mtm, &EDITOR.replace("TAKES", takes));
        panel.step(serde_json::json!({ "step": "guard", "on": true }));
        let picture = |name: &str| serde_json::json!({ "picture": { "url": name, "name": name, "type": "image/png", "base64": "iVBORw0KGgo=" } });
        let job = serde_json::json!({
            "editor": { "body": "#ed" }, "drops": true,
            "parts": [{ "html": "<p>one</p>" }, picture("a.png"), { "html": "<p>two</p>" }, picture("b.png"), { "html": "<p>three</p>" }],
        });
        let fill: EditorFill = serde_json::from_value(job.clone()).unwrap();
        let answer = panel.step(job);
        let answer = tauri::async_runtime::block_on(pictures::drop_left(
            &fill,
            answer,
            |job, _| std::future::ready(Ok(panel.step(job))),
            |drag| {
                // Around moss's own call only: the person may copy something while this runs.
                let clipboard = NSPasteboard::generalPasteboard().changeCount();
                page::drag(&panel.view, drag);
                assert_eq!(NSPasteboard::generalPasteboard().changeCount(), clipboard, "the person's clipboard is theirs");
                spin(Duration::from_millis(300));
                std::future::ready(())
            },
            |_, _| std::future::ready(Ok(false)),
            |number, result| println!("{takes}: {number} {result}"),
            |_, _, _, _| (),
        ));
        // The fill may end before an editor swaps a picture's own address in: that is the editor's, so wait it out.
        let script = NSString::from_str("document.title = ed.innerHTML.replace(/<br>/g, '').replace(/<p><.p>/g, '').replace(/ style=\"[^\"]*\"/g, '')");
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            unsafe { panel.view.evaluateJavaScript_completionHandler(&script, None) };
            spin(Duration::from_millis(300));
            let held = unsafe { panel.view.title() }.map(|t| t.to_string()).unwrap_or_default();
            if !held.contains("blob:") || Instant::now() > until {
                return (answer, held);
            }
        }
    }

    fn spin(time: Duration) {
        let until = Instant::now() + time;
        while Instant::now() < until {
            // SAFETY: AppKit's constant mode name, on the main thread.
            NSRunLoop::currentRunLoop().runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &NSDate::dateWithTimeIntervalSinceNow(0.01));
        }
    }

    pub fn run() {
        let mtm = MainThreadMarker::new().unwrap();
        NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let panel = Panel::open(mtm, PAGE);

        assert_eq!(panel.step(serde_json::json!({ "step": "guard", "on": true }))["on"], true);
        panel.click(IN_TEXT);
        panel.press_a();
        assert_eq!(panel.heard(), "| text", "a page out of sight hears nothing from the person");

        let at = panel.step(serde_json::json!({ "step": "locate", "target": "#cover", "ms": 500 }));
        panel.click((at["x"].as_f64().unwrap(), at["y"].as_f64().unwrap()));
        assert_eq!(panel.heard(), "click cover | text", "moss's own click lands while the page is guarded");

        assert_eq!(panel.step(serde_json::json!({ "step": "guard", "on": false }))["on"], false);
        panel.click(IN_TEXT);
        panel.press_a();
        let heard = panel.heard();
        assert!(heard.starts_with("click ed, keydown ed | "), "a page handed over hears the person: {heard}");
        assert!(heard.contains('a'), "the key is typed into the text: {heard}");

        let (answer, held) = filled(mtm, "dropped files");
        assert_eq!((&answer["placed"], &answer["missing"]), (&serde_json::json!(2), &serde_json::json!([])), "{answer} {held}");
        let img = |name: &str| format!(r#"<p><img src="https://media.invalid/{name}" alt="{name} 8"></p>"#);
        assert_eq!(held, format!("<p>one</p>{}<p>two</p>{}<p>three</p>", img("a.png"), img("b.png")));

        for takes in ["no file", "a drag but not its drop"] {
            let (answer, held) = filled(mtm, takes);
            assert_eq!((&answer["placed"], &answer["missing"]), (&serde_json::json!(0), &serde_json::json!(["a.png", "b.png"])), "{takes}: {answer}");
            assert_eq!(held, "<p>one</p><p>two</p><p>three</p>", "{takes}");
        }

        let (answer, held) = filled(mtm, "one file, late");
        assert_eq!(answer["placed"], 0, "a first picture that gets its address late is not the second: {answer}");
        assert_eq!(held, format!("<p>one</p>{}<p>two</p><p>three</p>", img("a.png")));
        println!("panel_input_native ok: {heard}");
    }
}
