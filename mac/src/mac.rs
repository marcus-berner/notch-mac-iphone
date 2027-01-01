//! All the talk with macOS: the window, the keys, the menu, the clipboard, dragging files.
//! pretend.rs has the same names for a build on a PC. Places on the screen are in points
//! from the top left corner of the main screen, y goes down.
use crate::capture::{Held, Key};
use crate::drag::Drag;
use crate::glow::Notice;
use crate::live::song::Cover;
use crate::sys::{POINT, RECT, Result, no};
use crate::tray::{Line, Screen};
use crate::typing::{self, Typed};
use crate::window::{Event, How, push};
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_quartz_core::{CALayer, CATransaction};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("the window runs on the main thread")
}

// ---- the program -------------------------------------------------------------
thread_local! {
    // what has to live as long as the program
    static KEEP: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(vec![]) };
}

/// A program without a Dock icon that never comes to the front by itself.
pub fn start() {
    let app = NSApplication::sharedApplication(mtm());
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    // or macOS slows down the timers of a program without a normal window
    let busy = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("The notch follows the mouse"));
    // SAFETY: an object like any other, only kept.
    KEEP.with_borrow_mut(|k| k.push(unsafe { Retained::cast_unchecked(busy) }));
}

/// Hear about new screens and about another app coming to the front, and sleep.
pub fn watch() {
    let hear = |from: &NSNotificationCenter, name: &NSNotificationName, event: fn() -> Event| {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            push(event());
            wake();
        });
        // SAFETY: the block only notes an event, on the main thread, where these are posted.
        let token = unsafe { from.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
        // SAFETY: an object like any other, only kept.
        KEEP.with_borrow_mut(|k| k.push(unsafe { Retained::cast_unchecked(token) }));
    };
    // SAFETY: names that AppKit always has.
    unsafe {
        hear(&NSNotificationCenter::defaultCenter(), NSApplicationDidChangeScreenParametersNotification, || Event::Moved);
        let apps = NSWorkspace::sharedWorkspace().notificationCenter();
        hear(&apps, NSWorkspaceDidActivateApplicationNotification, || Event::Front);
        hear(&apps, NSWorkspaceWillSleepNotification, || Event::Power(Notice::Sleep));
        hear(&apps, NSWorkspaceDidWakeNotification, || Event::Power(Notice::Wake));
    }
}

/// Calls this again and again, also while a menu is open.
pub fn every(seconds: f64, f: Box<dyn FnMut()>) {
    let f = RefCell::new(f);
    let block = RcBlock::new(move |_: NonNull<NSTimer>| {
        if let Ok(mut f) = f.try_borrow_mut() {
            f();
        }
    });
    // SAFETY: the timer and the block stay on this thread.
    unsafe {
        let t = NSTimer::timerWithTimeInterval_repeats_block(seconds, true, &block);
        NSRunLoop::currentRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes);
    }
}

/// Ends the sleep of the window, from any thread.
pub fn wake() {
    autoreleasepool(|_| {
        let e = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined,
            NSPoint::ZERO,
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            0,
            0,
            0,
        );
        // SAFETY: postEvent is the one call Apple allows from other threads, the app is there since `start`.
        let app = NSApplication::sharedApplication(unsafe { MainThreadMarker::new_unchecked() });
        if let Some(e) = e {
            app.postEvent_atStart(&e, false);
        }
    });
}

/// Sleeps until something happens or the time is up, and gives it to the one it is for.
pub fn pump(seconds: f64) {
    autoreleasepool(|_| {
        let app = NSApplication::sharedApplication(mtm());
        let mut until = NSDate::dateWithTimeIntervalSinceNow(seconds);
        // SAFETY: a name that AppKit always has.
        let mode = unsafe { NSDefaultRunLoopMode };
        for _ in 0..200 {
            let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) else { break };
            app.sendEvent(&e);
            until = NSDate::distantPast();
        }
    });
}

// ---- places ------------------------------------------------------------------
/// The height of the main screen, macOS counts from its bottom.
fn floor() -> f64 {
    NSScreen::screens(mtm()).firstObject().map_or(0.0, |s| s.frame().size.height)
}

fn point(p: NSPoint) -> POINT {
    POINT { x: p.x.round() as i32, y: (floor() - p.y).round() as i32 }
}

pub fn cursor() -> POINT {
    point(NSEvent::mouseLocation())
}

fn place(s: &NSScreen) -> RECT {
    let (f, h) = (s.frame(), floor());
    let (left, top) = (f.origin.x.round() as i32, (h - f.origin.y - f.size.height).round() as i32);
    RECT { left, top, right: left + f.size.width.round() as i32, bottom: top + f.size.height.round() as i32 }
}

/// Every screen, the main one first.
pub fn screens() -> Vec<Screen> {
    autoreleasepool(|_| {
        let mut all: Vec<Screen> = vec![];
        for s in NSScreen::screens(mtm()).iter() {
            let (one, mut n) = (s.localizedName().to_string(), 1);
            let mut name = one.clone();
            while all.iter().any(|a| a.name == name) {
                n += 1;
                name = format!("{one} {n}"); // two of the same kind
            }
            all.push(Screen { name, at: place(&s), main: all.is_empty() });
        }
        all
    })
}

/// Pixels per point of the screen at this place, and how far down its camera reaches.
pub fn room(at: RECT) -> (f32, i32) {
    autoreleasepool(|_| {
        let all = NSScreen::screens(mtm());
        let it = all.iter().find(|s| place(s) == at);
        it.map_or((2.0, 0), |s| (s.backingScaleFactor() as f32, s.safeAreaInsets().top.ceil() as i32))
    })
}

// ---- windows -----------------------------------------------------------------
define_class!(
    // SAFETY: nothing here breaks a rule of NSPanel, and there is no Drop.
    #[unsafe(super = NSPanel)]
    #[thread_kind = MainThreadOnly]
    #[name = "NotchPane"]
    #[ivars = bool]
    struct Pane;

    impl Pane {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_type(&self) -> bool {
            *self.ivars()
        }
        /// Or macOS would push it down, below the menu bar.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn stay(&self, r: NSRect, _: Option<&NSScreen>) -> NSRect {
            r
        }
    }
);

#[derive(Default)]
struct Mine {
    pressed: RefCell<Option<Retained<NSEvent>>>, // dragging a file out starts from it
    over: Cell<bool>,                            // files are over the notch
    out: Cell<bool>,                             // a file of our own shelf is on its way out
}

define_class!(
    // SAFETY: nothing here breaks a rule of NSView, and there is no Drop.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "NotchFace"]
    #[ivars = Mine]
    struct Face;

    // SAFETY: nothing to promise.
    unsafe impl NSObjectProtocol for Face {}

    impl Face {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first(&self, _: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstResponder))]
        fn typed(&self) -> bool {
            true
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            let f = e.modifierFlags();
            let right = f.contains(NSEventModifierFlags::Control);
            push(Event::Down(self.spot(e), How { right, shift: f.contains(NSEventModifierFlags::Shift), twice: e.clickCount() == 2 }));
            self.ivars().pressed.replace(Some(e.retain()));
        }
        #[unsafe(method(rightMouseDown:))]
        fn right(&self, e: &NSEvent) {
            push(Event::Down(self.spot(e), How { right: true, ..How::default() }));
        }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, e: &NSEvent) {
            push(Event::Move(self.spot(e)));
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self, _: &NSEvent) {
            self.ivars().pressed.take();
            push(Event::Up);
        }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, e: &NSEvent) {
            let (x, y) = (e.scrollingDeltaX(), e.scrollingDeltaY());
            // 120 is one notch of a wheel, a trackpad gives points
            let by = if e.hasPreciseScrollingDeltas() { 3.0 } else { 120.0 };
            let side = x.abs() > y.abs();
            let d = if side { x } else { y } * by;
            if d.abs() >= 1.0 {
                push(Event::Wheel(d.clamp(-360.0, 360.0) as i32, side));
            }
        }
        #[unsafe(method(keyDown:))]
        fn key(&self, e: &NSEvent) {
            keyed(e);
        }
        /// Cmd with a letter comes here first.
        #[unsafe(method(performKeyEquivalent:))]
        fn command(&self, e: &NSEvent) -> bool {
            let ours = self.window().is_some_and(|w| w.isKeyWindow()) && e.modifierFlags().contains(NSEventModifierFlags::Command);
            if ours {
                keyed(e);
            }
            ours
        }
    }

    // SAFETY: the signatures are those of the protocol.
    unsafe impl NSDraggingDestination for Face {
        #[unsafe(method(draggingEntered:))]
        fn entered(&self, d: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            let how = self.best(d);
            self.ivars().over.set(how != NSDragOperation::None);
            if how != NSDragOperation::None {
                push(Event::Drag(Drag::In));
                wake();
            }
            how
        }
        #[unsafe(method(draggingUpdated:))]
        fn moved(&self, d: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if self.ivars().over.get() { self.best(d) } else { NSDragOperation::None }
        }
        #[unsafe(method(draggingExited:))]
        fn exited(&self, _: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            if self.ivars().over.take() {
                push(Event::Drag(Drag::Out));
                wake();
            }
        }
        #[unsafe(method(prepareForDragOperation:))]
        fn ready(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            true
        }
        #[unsafe(method(performDragOperation:))]
        fn dropped(&self, d: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let files = files(&d.draggingPasteboard());
            let ok = self.ivars().over.take() && !files.is_empty();
            push(Event::Drag(if ok { Drag::Drop(files) } else { Drag::Out }));
            wake();
            ok
        }
    }

    // SAFETY: the signatures are those of the protocol.
    unsafe impl NSDraggingSource for Face {
        /// Always a link or a copy, never a move, so a file stays where it is.
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn allowed(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy | NSDragOperation::Link
        }
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &NSDraggingSession, _: NSPoint, _: NSDragOperation) {
            self.ivars().out.set(false);
            push(Event::Up); // macOS keeps the real one
            wake();
        }
    }
);

impl Face {
    fn new(at: NSRect) -> Retained<Face> {
        let this = Face::alloc(mtm()).set_ivars(Mine::default());
        // SAFETY: the normal start of a view.
        unsafe { msg_send![super(this), initWithFrame: at] }
    }
    fn spot(&self, e: &NSEvent) -> POINT {
        let p = e.locationInWindow();
        point(self.window().map_or(p, |w| w.convertPointToScreen(p)))
    }
    /// Link, else copy, else nothing. Nothing for our own file on its way out.
    fn best(&self, d: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        if self.ivars().out.get() || files(&d.draggingPasteboard()).is_empty() {
            return NSDragOperation::None;
        }
        let may = d.draggingSourceOperationMask();
        let all = [NSDragOperation::Link, NSDragOperation::Copy, NSDragOperation::Generic];
        all.into_iter().find(|o| may.contains(*o)).unwrap_or(NSDragOperation::None)
    }
}

/// The file paths in a drag, none when it holds something else.
fn files(b: &NSPasteboard) -> Vec<String> {
    let Some(all) = b.pasteboardItems() else { return vec![] };
    // SAFETY: a name that AppKit always has.
    let kind = unsafe { NSPasteboardTypeFileURL };
    all.iter().filter_map(|i| NSURL::URLWithString(&*i.stringForType(kind)?)?.path()).map(|p| p.to_string()).collect()
}

/// A bare window that is not in the way of anything and that no other app loses the front to.
fn pane(at: NSRect, types: bool) -> Retained<Pane> {
    let this = Pane::alloc(mtm()).set_ivars(types);
    let how = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    // SAFETY: the normal start of a panel.
    let p: Retained<Pane> = unsafe { msg_send![super(this), initWithContentRect: at, styleMask: how, backing: NSBackingStoreType::Buffered, defer: false] };
    // SAFETY: we hold it ourselves.
    unsafe { p.setReleasedWhenClosed(false) };
    p.setOpaque(false);
    p.setBackgroundColor(Some(&NSColor::clearColor()));
    p.setHasShadow(false);
    p.setHidesOnDeactivate(false);
    p.setLevel(NSStatusWindowLevel); // above the menu bar
    p.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle,
    );
    if !shared() {
        p.setSharingType(NSWindowSharingType::None);
    }
    p
}

/// For a picture of the notch itself, in the checks.
fn shared() -> bool {
    std::env::var_os("NOTCH_IN_SCREENSHOTS").is_some()
}

/// Red green blue alpha, the alpha already in the colours, as macOS wants a picture.
fn image(rgba: &[u8], w: usize, h: usize) -> Option<CFRetained<CGImage>> {
    let data = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(rgba)))?;
    // SAFETY: the data holds w * h pixels, the name is always there.
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
        let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
        CGImage::new(w, h, 8, 32, w * 4, Some(&space), info, Some(&data), null(), false, CGColorRenderingIntent::RenderingIntentDefault)
    }
}

/// The window of the notch. It is as big as the notch can get and empty round it, a picture
/// of only what is drawn moves about in it.
pub struct Panel {
    win: Retained<Pane>,
    face: Retained<Face>,
    root: Retained<CALayer>,
    layer: Retained<CALayer>,
    through: Cell<Option<bool>>,
    size: Cell<(f64, f64)>,
}

impl Panel {
    pub fn new() -> Result<Panel> {
        let at = NSRect::new(NSPoint::ZERO, NSSize::new(1.0, 1.0));
        let (win, face) = (pane(at, false), Face::new(at));
        face.setWantsLayer(true);
        face.registerForDraggedTypes(&NSArray::from_slice(&[
            // SAFETY: a name that AppKit always has.
            unsafe { NSPasteboardTypeFileURL },
        ]));
        win.setContentView(Some(&face));
        let root = face.layer().ok_or_else(|| no("no layer to draw on"))?;
        let layer = CALayer::new();
        root.addSublayer(&layer);
        Ok(Panel { win, face, root, layer, through: Cell::new(None), size: Cell::new((1.0, 1.0)) })
    }

    /// Where it sits and how big it is, in points.
    pub fn place(&self, x: i32, y: i32, w: f32, h: f32) {
        let (w, h) = (w as f64, h as f64);
        self.size.set((w, h));
        self.win.setFrame_display(NSRect::new(NSPoint::new(x as f64, floor() - y as f64 - h), NSSize::new(w, h)), false);
    }

    /// A new picture, `x` and `y` from the top left of the window in points.
    pub fn draw(&self, rgba: &[u8], w: usize, h: usize, x: f32, y: f32, scale: f32) -> Result<()> {
        let pic = image(rgba, w, h).ok_or_else(|| no("macOS did not take the picture"))?;
        let (pw, ph) = (w as f64 / scale as f64, h as f64 / scale as f64);
        let at = CGRect { origin: CGPoint { x: x as f64, y: self.size.get().1 - y as f64 - ph }, size: CGSize { width: pw, height: ph } };
        CATransaction::begin();
        CATransaction::setDisableActions(true); // or it would fade and slide by itself
        self.layer.setContentsScale(scale as f64);
        self.layer.setFrame(at);
        // SAFETY: a layer takes a CGImage, the layer keeps it.
        unsafe { self.layer.setContents(Some(&*(CFRetained::as_ptr(&pic).as_ptr() as *const AnyObject))) };
        CATransaction::commit();
        Ok(())
    }

    /// On show or not. Also brings it back when it was lost.
    pub fn show(&self, on: bool) {
        if on && !self.win.isVisible() {
            self.win.orderFrontRegardless();
        } else if !on && self.win.isVisible() {
            self.win.orderOut(None);
        }
        debug_assert!(!self.root.isHidden());
    }

    /// Whether clicks go to what is under it.
    pub fn through(&self, on: bool) {
        // while a button is down the drag stays ours, also off the edge
        let on = on && self.face.ivars().pressed.borrow().is_none();
        if self.through.replace(Some(on)) != Some(on) {
            self.win.setIgnoresMouseEvents(on);
        }
    }

    /// Whether screen shares leave this window out. Since macOS 15 a share may take it anyway.
    pub fn hidden(&self) -> bool {
        self.win.sharingType() == NSWindowSharingType::None && NSProcessInfo::processInfo().operatingSystemVersion().majorVersion < 15
    }

    /// Drag a file out like Finder does.
    pub fn out(&self, path: &str) -> Result<()> {
        if !Path::new(path).exists() {
            return Err(no("the file is gone"));
        }
        let down = self.face.ivars().pressed.take().ok_or_else(|| no("no button is down"))?;
        let name = NSString::from_str(path);
        let url = NSURL::fileURLWithPath(&name);
        let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*url));
        let p = self.face.convertPoint_fromView(down.locationInWindow(), None);
        let at = NSRect::new(NSPoint::new(p.x - 16.0, p.y - 16.0), NSSize::new(32.0, 32.0));
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&name);
        // SAFETY: an image is one of the things it takes.
        unsafe { item.setDraggingFrame_contents(at, Some(&icon)) };
        self.face.ivars().out.set(true);
        self.face.beginDraggingSessionWithItems_event_source(&NSArray::from_retained_slice(&[item]), &down, ProtocolObject::from_ref(&*self.face));
        Ok(())
    }
}

// ---- typing ------------------------------------------------------------------
/// A tiny window that has the keyboard while the Alt+Space card is open. The app in front
/// stays in front and has the keyboard again after.
pub struct Keys(Retained<Pane>, Retained<Face>);

impl Keys {
    pub fn new() -> Result<Keys> {
        let at = NSRect::new(NSPoint::ZERO, NSSize::new(1.0, 1.0));
        let (win, face) = (pane(at, true), Face::new(at));
        win.setAlphaValue(0.01);
        win.setIgnoresMouseEvents(true);
        win.setContentView(Some(&face));
        Ok(Keys(win, face))
    }
    pub fn open(&self, x: i32, y: i32) {
        self.0.setFrameOrigin(NSPoint::new(x as f64, floor() - y as f64 - 1.0));
        self.0.makeKeyAndOrderFront(None);
        self.0.makeFirstResponder(Some(&self.1));
    }
    pub fn close(&self) {
        self.0.orderOut(None);
    }
    /// It has the keyboard.
    pub fn has(&self) -> bool {
        self.0.isKeyWindow()
    }
}

/// Cmd plays the part of Ctrl. Option with an arrow goes by words, Cmd with one to the end.
fn keyed(e: &NSEvent) {
    let f = e.modifierFlags();
    let (cmd, opt) = (f.contains(NSEventModifierFlags::Command), f.contains(NSEventModifierFlags::Option));
    let text = e.characters().map(|s| s.to_string()).unwrap_or_default();
    let low = e.charactersIgnoringModifiers().map(|s| s.to_string().to_lowercase()).unwrap_or_default();
    let key = match e.keyCode() {
        36 | 76 => Key::Enter,
        53 => Key::Esc,
        48 => Key::Tab,
        51 => Key::Back,
        117 => Key::Del,
        123 if cmd => Key::Home,
        124 if cmd => Key::End,
        123 => Key::Left,
        124 => Key::Right,
        115 => Key::Home,
        119 => Key::End,
        _ if cmd => match low.as_str() {
            "a" => Key::All,
            "c" => Key::Copy,
            "x" => Key::Cut,
            "v" => Key::Paste,
            "u" => Key::Clear,
            "w" | "q" => return typing::push(Typed::Shut),
            _ => return,
        },
        _ => {
            // the arrows and F keys come as letters from a private corner
            let typed = text.chars().filter(|c| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(c));
            return typed.for_each(|c| typing::push(Typed::Key(Key::Char(c), Held::default())));
        }
    };
    typing::push(Typed::Key(key, Held { shift: f.contains(NSEventModifierFlags::Shift), ctrl: cmd || opt }));
}

// ---- keys that work in every app -----------------------------------------------
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotId {
    sign: u32,
    id: u32,
}

#[repr(C)]
struct Kind {
    class: u32,
    kind: u32,
}

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(to: *mut c_void, f: Handler, n: usize, kinds: *const Kind, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, mods: u32, id: HotId, to: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(e: *mut c_void, name: u32, kind: u32, real: *mut u32, size: usize, got: *mut usize, to: *mut c_void) -> i32;
}

const KEYB: u32 = u32::from_be_bytes(*b"keyb");

extern "C" fn hot(_: *mut c_void, e: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = HotId::default();
    let (direct, kind) = (u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid"));
    // SAFETY: id is a valid place to write and its size is told.
    if unsafe { GetEventParameter(e, direct, kind, null_mut(), size_of::<HotId>(), null_mut(), (&raw mut id).cast()) } == 0 {
        push(Event::Key(id.id as i32));
        wake();
    }
    0
}

thread_local! {
    static HOT: RefCell<Vec<(i32, *mut c_void)>> = const { RefCell::new(vec![]) };
    static LISTENS: Cell<bool> = const { Cell::new(false) };
}

/// The key code of a Mac for the code of Windows, which is what keys.rs reads from the settings.
fn code(key: u32) -> Option<u32> {
    const LETTERS: [u8; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    const DIGITS: [u8; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    Some(match key {
        0x20 => 49,
        0x0D => 36,
        0x09 => 48,
        0x41..=0x5A => LETTERS[(key - 0x41) as usize] as u32,
        0x30..=0x39 => DIGITS[(key - 0x30) as usize] as u32,
        _ => return None,
    })
}

/// Take a key for the notch. False when another app has it.
pub fn take_key(id: i32, mods: u32, key: u32) -> bool {
    let Some(code) = code(key) else { return false };
    // alt, ctrl, shift and win are option, control, shift and command
    let mods = [(1, 0x800), (2, 0x1000), (4, 0x200), (8, 0x100)].iter().filter(|m| mods & m.0 != 0).map(|m| m.1).sum();
    let mut it = null_mut();
    // SAFETY: plain calls, every pointer outlives its call. The handler is there for good.
    let ok = unsafe {
        let to = GetApplicationEventTarget();
        if !LISTENS.replace(true) {
            InstallEventHandler(to, hot, 1, &Kind { class: KEYB, kind: 5 }, null_mut(), null_mut());
        }
        RegisterEventHotKey(code, mods, HotId { sign: u32::from_be_bytes(*b"ntch"), id: id as u32 }, to, 0, &mut it) == 0
    };
    if ok {
        HOT.with_borrow_mut(|h| h.push((id, it)));
    }
    ok
}

pub fn give_key(id: i32) -> bool {
    HOT.with_borrow_mut(|h| {
        let Some(i) = h.iter().position(|k| k.0 == id) else { return false };
        // SAFETY: registered above, given back once.
        unsafe { UnregisterEventHotKey(h.remove(i).1) == 0 }
    })
}

// ---- the menu ------------------------------------------------------------------
static CHOSEN: AtomicIsize = AtomicIsize::new(-1);

define_class!(
    // SAFETY: NSObject has no rules for this, and there is no Drop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "NotchChooser"]
    struct Chooser;

    impl Chooser {
        #[unsafe(method(pick:))]
        fn pick(&self, item: &NSMenuItem) {
            CHOSEN.store(item.tag(), Relaxed);
        }
        #[unsafe(method(open:))]
        fn open(&self, _: Option<&AnyObject>) {
            push(Event::Tray);
            wake();
        }
    }
);

/// The icon in the menu bar.
pub struct Status {
    item: Retained<NSStatusItem>,
    to: Retained<Chooser>,
}

impl Status {
    /// `rgba` is a square picture.
    pub fn new(tip: &str, rgba: &[u8], side: usize) -> Result<Status> {
        // SAFETY: the normal start of an object.
        let to: Retained<Chooser> = unsafe { msg_send![Chooser::alloc(mtm()), init] };
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        let button = item.button(mtm()).ok_or_else(|| no("no room in the menu bar"))?;
        let pic = image(rgba, side, side).ok_or_else(|| no("no picture for the menu bar"))?;
        button.setImage(Some(&NSImage::initWithCGImage_size(NSImage::alloc(), &pic, NSSize::new(18.0, 18.0))));
        button.setToolTip(Some(&NSString::from_str(tip)));
        // SAFETY: the target has this method and lives as long as the item.
        unsafe {
            button.setTarget(Some(&to));
            button.setAction(Some(sel!(open:)));
        }
        Ok(Status { item, to })
    }

    fn build(&self, lines: &[Line]) -> Retained<NSMenu> {
        let menu = NSMenu::new(mtm());
        for l in lines {
            let it = match l {
                Line::Rule => NSMenuItem::separatorItem(mtm()),
                Line::More(name, inside) => {
                    let it = NSMenuItem::new(mtm());
                    it.setTitle(&NSString::from_str(name));
                    it.setSubmenu(Some(&self.build(inside)));
                    it
                }
                Line::Pick(name, on, n) => {
                    let it = NSMenuItem::new(mtm());
                    it.setTitle(&NSString::from_str(name));
                    it.setTag(*n as isize);
                    it.setState(if *on { NSControlStateValueOn } else { NSControlStateValueOff });
                    // SAFETY: the target has this method and outlives the menu.
                    unsafe {
                        it.setTarget(Some(&self.to));
                        it.setAction(Some(sel!(pick:)));
                    }
                    it
                }
            };
            menu.addItem(&it);
        }
        menu
    }

    /// Opens the menu under the icon and comes back with the number he picked.
    pub fn menu(&self, lines: &[Line]) -> Option<usize> {
        let button = self.item.button(mtm())?;
        CHOSEN.store(-1, Relaxed);
        let below = NSPoint::new(0.0, if button.isFlipped() { button.bounds().size.height + 4.0 } else { -4.0 });
        self.build(lines).popUpMenuPositioningItem_atLocation_inView(None, below, Some(&button));
        usize::try_from(CHOSEN.load(Relaxed)).ok()
    }
}

impl Drop for Status {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

// ---- him and the app in front ----------------------------------------------------
/// Seconds since the last key or mouse move.
pub fn idle() -> f64 {
    // all ones means any kind of input
    CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(u32::MAX))
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> *mut c_void;
    fn AXUIElementSetMessagingTimeout(e: *mut c_void, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(e: *mut c_void, name: *const c_void, out: *mut *mut c_void) -> i32;
}

/// He gave it Accessibility in the System Settings.
fn trusted() -> bool {
    // SAFETY: no arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// One fact about a part of another app.
fn part(of: &AnyObject, name: &str) -> Option<Retained<AnyObject>> {
    let mut out = null_mut();
    let name = NSString::from_str(name);
    // SAFETY: an accessibility object, a name that lives through the call and a place to write.
    // What comes back is ours to let go.
    unsafe {
        let it = (of as *const AnyObject).cast_mut().cast();
        AXUIElementSetMessagingTimeout(it, 0.3); // an app that hangs does not hang us
        let ok = AXUIElementCopyAttributeValue(it, (&raw const *name).cast(), &mut out) == 0;
        if ok { Retained::from_raw(out.cast()) } else { None }
    }
}

/// The app in front and the title of its window, empty when not known or not allowed.
pub fn front() -> (String, String) {
    autoreleasepool(|_| {
        let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else { return Default::default() };
        let name = app.localizedName().map(|n| n.to_string()).unwrap_or_default();
        let title = || {
            // SAFETY: what it makes is ours to let go.
            let it: Retained<AnyObject> = unsafe { Retained::from_raw(AXUIElementCreateApplication(app.processIdentifier()).cast()) }?;
            let win = part(&it, "AXFocusedWindow")?;
            Some(part(&win, "AXTitle")?.downcast::<NSString>().ok()?.to_string())
        };
        (name, if trusted() { title().unwrap_or_default() } else { String::new() })
    })
}

/// Presses Cmd+V in the app in front. False without the Accessibility permission, and then
/// macOS asks him for it.
pub fn press_paste() -> bool {
    autoreleasepool(|_| {
        if !trusted() {
            let yes = NSNumber::new_bool(true);
            let ask = NSDictionary::from_slices(&[ns_string!("AXTrustedCheckOptionPrompt")], &[&*yes]);
            // SAFETY: a dictionary that lives through the call.
            return unsafe { AXIsProcessTrustedWithOptions((&raw const *ask).cast()) != 0 };
        }
        for down in [true, false] {
            let Some(e) = CGEvent::new_keyboard_event(None, 9, down) else { return false };
            CGEvent::set_flags(Some(&e), CGEventFlags::MaskCommand);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&e));
        }
        true
    })
}

// ---- the clipboard ---------------------------------------------------------------
/// Goes up every time something is copied.
pub fn clip_count() -> i64 {
    autoreleasepool(|_| NSPasteboard::generalPasteboard().changeCount() as i64)
}

/// The kinds on the clipboard, like "public.utf8-plain-text".
pub fn clip_types() -> Vec<String> {
    autoreleasepool(|_| NSPasteboard::generalPasteboard().types().map(|t| t.iter().map(|k| k.to_string()).collect()).unwrap_or_default())
}

pub fn clip_read(kind: &str) -> Option<Vec<u8>> {
    autoreleasepool(|_| NSPasteboard::generalPasteboard().dataForType(&NSString::from_str(kind)).map(|d| d.to_vec()))
}

/// Puts these on the clipboard in place of what is there.
pub fn clip_write(what: &[(String, Vec<u8>)]) -> bool {
    autoreleasepool(|_| {
        let b = NSPasteboard::generalPasteboard();
        b.clearContents();
        what.iter().all(|(kind, d)| b.setData_forType(Some(&NSData::with_bytes(d)), &NSString::from_str(kind)))
    })
}

/// This image in so many pixels.
fn flat(pic: &NSImage, w: usize, h: usize) -> Option<Cover> {
    // SAFETY: no planes means it makes its own room, w * h * 4 bytes, which lives as long as `rep`.
    unsafe {
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            null_mut(),
            w as isize,
            h as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (w * 4) as isize,
            32,
        )?;
        let cx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&cx));
        pic.drawInRect(NSRect::new(NSPoint::ZERO, NSSize::new(w as f64, h as f64)));
        cx.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        let p = rep.bitmapData();
        if p.is_null() {
            return None;
        }
        let mut bgra = std::slice::from_raw_parts(p, w * h * 4).to_vec();
        bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        Some(Cover { w, h, bgra })
    }
}

/// The copied picture (png or tiff), ready to draw.
pub fn clip_picture() -> Option<Cover> {
    autoreleasepool(|_| {
        let data = clip_read("public.png").or_else(|| clip_read("public.tiff"))?;
        let data = NSData::with_bytes(&data);
        let rep = NSBitmapImageRep::imageRepWithData(&data)?;
        let (w, h) = (usize::try_from(rep.pixelsWide()).ok()?, usize::try_from(rep.pixelsHigh()).ok()?);
        if w == 0 || h == 0 || w * h > 100_000_000 {
            return None;
        }
        flat(&*NSImage::initWithData(NSImage::alloc(), &data)?, w, h)
    })
}

/// The icon Finder shows for this file.
pub fn icon(path: &Path, side: u32) -> Option<Cover> {
    autoreleasepool(|_| flat(&NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?)), side as usize, side as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_the_settings_are_the_keys_of_a_mac() {
        let c = |s| code(crate::keys::parse(s).unwrap().1);
        assert_eq!(["alt+space", "ctrl+alt+y", "ctrl+alt+n", "ctrl+alt+m", "ctrl+1"].map(c), [Some(49), Some(16), Some(45), Some(46), Some(18)]);
    }

    #[test]
    fn a_folder_has_an_icon() {
        assert!(icon(Path::new("/"), 32).is_some_and(|c| c.bgra.len() == 32 * 32 * 4 && c.bgra.iter().any(|b| *b != 0)));
    }

    #[test]
    #[ignore = "takes the place of what is on the clipboard"]
    fn the_clipboard_gives_back_what_it_got() {
        let n = clip_count();
        assert!(clip_write(&[("public.utf8-plain-text".into(), b"notch test".to_vec())]));
        assert!(clip_count() > n && clip_types().iter().any(|t| t == "public.utf8-plain-text"));
        assert_eq!(clip_read("public.utf8-plain-text").as_deref(), Some(&b"notch test"[..]));
    }
}
