//! 输入框本身：一个不抢前台的面板，里面是原生输入框、标签和 @ 名单。
use crate::mac::later;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use plane_core::auto::Auto;
use plane_core::{Op, Store};
use std::cell::{Cell, RefCell};

const W: f64 = 660.0;
const H: f64 = 60.0;
const ROW: f64 = 34.0;

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "PLFloatPanel"]
    struct Panel;

    impl Panel {
        /// 没有标题栏的面板默认拿不到键盘
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }
        /// 没有菜单栏，⌘A/C/V/X/Z 要自己转发
        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, e: &NSEvent) -> bool {
            forward(self, e)
        }
        /// 点到别处就收起，写到一半的话留着
        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            later(0, || ui(|u| if !u.panel.isKeyWindow() { u.hide() }))
        }
    }
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PLFloatDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSControlTextEditingDelegate for Delegate {
        #[unsafe(method(controlTextDidChange:))]
        fn changed(&self, _: &NSNotification) {
            ui(|u| u.typed())
        }
        /// 正在用输入法选字时要直接吞掉。交回系统的话，它会结束编辑，整句草稿就没了
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn command(&self, _: &NSControl, text: &NSTextView, s: Sel) -> bool {
            NSTextInputClient::hasMarkedText(text) || ui(|u| u.command(s))
        }
    }
    unsafe impl NSTextFieldDelegate for Delegate {}

    impl Delegate {
        #[unsafe(method(dropChip:))]
        fn drop_chip(&self, b: &NSButton) {
            let i = b.tag() as usize;
            ui(|u| u.drop_chip(i))
        }
        #[unsafe(method(pick:))]
        fn pick(&self, b: &NSButton) {
            let i = b.tag() as usize;
            ui(|u| u.take(i))
        }
    }
);

pub struct Ui {
    mtm: MainThreadMarker,
    panel: Retained<Panel>,
    back: Retained<NSBox>,
    field: Retained<NSTextField>,
    delegate: Retained<Delegate>,
    store: RefCell<Option<Store>>,
    auto: Auto,
    /// 画出来的标签、名单和提示，每次重画
    drawn: RefCell<Vec<Retained<NSBox>>>,
    /// 标签对应的键，点掉时用
    keys: RefCell<Vec<String>>,
    mute: RefCell<Vec<String>>,
    names: RefCell<Vec<String>>,
    hi: Cell<usize>,
    /// 没记上时的原因
    trouble: RefCell<String>,
    /// 每叫出一次加一，晚到的“收起”就不会收错
    turn: Cell<u64>,
}

thread_local! {
    static UI: Cell<Option<&'static Ui>> = const { Cell::new(None) };
}

pub fn ui<R>(f: impl FnOnce(&'static Ui) -> R) -> R {
    f(UI.get().expect("浮窗已经建好"))
}

fn text(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// 光标前正在打的 @…，返回 @ 后面那几个字
fn at_query(head: &str) -> Option<&str> {
    let (i, at) = head.char_indices().rev().find(|(_, c)| matches!(c, '@' | '＠'))?;
    let query = &head[i + at.len_utf8()..];
    let mail = head[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_');
    (!mail && !query.contains(|c: char| c.is_whitespace() || "，,。；;、".contains(c))).then_some(query)
}

pub fn build(mtm: MainThreadMarker, auto: Auto) {
    let size = rect(0.0, 0.0, W, H);
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel: Retained<Panel> =
        unsafe { msg_send![Panel::alloc(mtm), initWithContentRect: size, styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
    panel.setLevel(NSFloatingWindowLevel);
    panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    panel.setHidesOnDeactivate(false);
    unsafe { panel.setReleasedWhenClosed(false) };
    let back = plain_box(mtm, size, 16.0, &NSColor::windowBackgroundColor());
    panel.setContentView(Some(&back));

    let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(20.0, 16.0, W - 40.0, 28.0));
    field.setFont(Some(&NSFont::systemFontOfSize(20.0)));
    field.setBezeled(false);
    field.setDrawsBackground(false);
    field.setFocusRingType(NSFocusRingType::None);
    field.setPlaceholderString(Some(&text("想到什么，写下来")));
    if let Some(cell) = field.cell() {
        cell.setScrollable(true);
        cell.setWraps(false);
    }
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
    unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    back.addSubview(&field);

    let ui = Ui {
        mtm, panel, back, field, delegate, auto,
        store: None.into(), drawn: vec![].into(), keys: vec![].into(), mute: vec![].into(), names: vec![].into(),
        hi: Cell::new(0), trouble: String::new().into(), turn: Cell::new(0),
    };
    UI.set(Some(Box::leak(Box::new(ui))));
}

fn plain_box(mtm: MainThreadMarker, frame: NSRect, radius: f64, fill: &NSColor) -> Retained<NSBox> {
    let b = NSBox::initWithFrame(NSBox::alloc(mtm), frame);
    b.setBoxType(NSBoxType::Custom);
    b.setTitlePosition(NSTitlePosition::NoTitle);
    b.setContentViewMargins(NSSize::new(0.0, 0.0));
    b.setCornerRadius(radius);
    b.setBorderWidth(0.0);
    b.setFillColor(fill);
    b
}

impl Ui {
    pub fn toggle(&self) {
        if self.panel.isKeyWindow() { self.hide() } else { self.show() }
    }

    pub fn show(&self) {
        self.turn.set(self.turn.get() + 1);
        if !self.field.isEditable() {
            self.field.setEditable(true);
            self.write("");
        }
        if let Some(screen) = NSScreen::mainScreen(self.mtm) {
            let f = screen.visibleFrame();
            let top = f.origin.y + f.size.height * 0.72;
            self.panel.setFrame_display(rect(f.origin.x + (f.size.width - W) / 2.0, top - H, W, H), false);
        }
        self.draw();
        self.panel.orderFrontRegardless();
        self.panel.makeKeyWindow();
        self.panel.makeFirstResponder(Some(&self.field));
        self.caret_to(usize::MAX);
        self.auto.look();
    }

    pub fn hide(&self) {
        self.panel.orderOut(None)
    }

    fn read(&self) -> String {
        self.field.stringValue().to_string()
    }

    fn write(&self, s: &str) {
        self.field.setStringValue(&text(s))
    }

    /// 位置按 UTF-16 数，和系统一致
    fn caret(&self) -> usize {
        self.field.currentEditor().map(|e| e.selectedRange().location).unwrap_or(usize::MAX)
    }

    fn caret_to(&self, at: usize) {
        if let Some(e) = self.field.currentEditor() {
            e.setSelectedRange(NSRange::new(at.min(self.field.stringValue().length()), 0))
        }
    }

    /// 光标前后两半
    fn halves(&self) -> (String, String) {
        let all: Vec<u16> = self.read().encode_utf16().collect();
        let (a, b) = all.split_at(self.caret().min(all.len()));
        (String::from_utf16_lossy(a), String::from_utf16_lossy(b))
    }

    /// 打开过一次就留着；打不开时每次都重新试
    fn store<R>(&self, f: impl FnOnce(&mut Store) -> plane_core::Result<R>) -> Result<R, String> {
        let mut slot = self.store.borrow_mut();
        if slot.is_none() {
            *slot = Some(Store::open(Store::default_dir()).map_err(|e| e.to_string())?);
        }
        f(slot.as_mut().expect("刚打开")).map_err(|e| e.to_string())
    }

    fn typed(&self) {
        if self.read().is_empty() {
            self.mute.borrow_mut().clear();
        }
        self.hi.set(0);
        self.trouble.borrow_mut().clear();
        self.draw()
    }

    fn drop_chip(&self, i: usize) {
        if let Some(key) = self.keys.borrow().get(i) {
            self.mute.borrow_mut().push(key.clone());
        }
        self.draw()
    }

    fn take(&self, i: usize) {
        let Some(name) = self.names.borrow().get(i).cloned() else { return };
        let (head, tail) = self.halves();
        let at = head.rfind(['@', '＠']).unwrap_or(head.len());
        let head = format!("{}@{name} ", &head[..at]);
        self.write(&format!("{head}{}", tail.trim_start()));
        self.caret_to(head.encode_utf16().count());
        self.typed()
    }

    fn command(&self, s: Sel) -> bool {
        let n = self.names.borrow().len();
        if n > 0 && (s == sel!(moveDown:) || s == sel!(moveUp:)) {
            self.hi.set((self.hi.get() + if s == sel!(moveDown:) { 1 } else { n - 1 }) % n);
            self.draw();
        } else if n > 0 && (s == sel!(insertNewline:) || s == sel!(insertTab:)) {
            self.take(self.hi.get());
        } else if s == sel!(cancelOperation:) {
            self.hide();
        } else if s == sel!(insertNewline:) {
            self.send();
        } else {
            return false;
        }
        true
    }

    fn send(&self) {
        let said = self.read();
        if said.trim().is_empty() || !self.field.isEditable() {
            return;
        }
        let op = Op::Add { text: said.clone(), mute: self.mute.borrow().clone(), view: String::new(), project: None, due: None };
        match self.store(|s| s.run(op, "")) {
            Ok(reply) => {
                self.mute.borrow_mut().clear();
                self.field.setEditable(false);
                self.write(&format!("记下了：{}", reply.item.map(|t| t.title).unwrap_or(said)));
                self.draw();
                let turn = self.turn.get();
                later(1400, move || {
                    ui(|u| {
                        if u.turn.get() == turn {
                            u.hide();
                            u.field.setEditable(true);
                            u.write("");
                        }
                    })
                });
            }
            // 没记上时，原话留在框里
            Err(e) => {
                *self.trouble.borrow_mut() = format!("没记上：{e}");
                self.draw();
            }
        }
    }

    // ------------------------------------------------------------ 画

    fn draw(&self) {
        for b in self.drawn.borrow_mut().drain(..) {
            b.removeFromSuperview()
        }
        let editing = self.field.isEditable();
        let (all, (head, _)) = (self.read(), self.halves());
        let names = at_query(&head).filter(|_| editing).map(|q| self.matches(q)).unwrap_or_default();
        self.hi.set(self.hi.get().min(names.len().saturating_sub(1)));
        let trouble = self.trouble.borrow().clone();
        let rows = if trouble.is_empty() { names.len() } else { 1 };
        let below = if rows > 0 { rows as f64 * ROW + 8.0 } else { 0.0 };

        // 往下长，上边不动
        let mut f = self.panel.frame();
        f.origin.y += f.size.height - H - below;
        f.size.height = H + below;
        self.panel.setFrame_display(f, true);

        let row_y = |i: usize| below - (i as f64 + 1.0) * ROW;
        if !trouble.is_empty() {
            self.put(&trouble, rect(12.0, row_y(0), W - 24.0, ROW - 2.0), &NSColor::clearColor(), &NSColor::systemRedColor(), None);
        } else {
            for (i, name) in names.iter().enumerate() {
                let on = i == self.hi.get();
                let (fill, ink) = if on { (NSColor::controlAccentColor(), NSColor::whiteColor()) } else { (NSColor::clearColor(), NSColor::labelColor()) };
                self.put(name, rect(12.0, row_y(i), 220.0, ROW - 2.0), &fill, &ink, Some((sel!(pick:), i)));
            }
        }
        let chips = if editing && !all.trim().is_empty() { self.store(|s| s.chips(&all, &self.mute.borrow())).unwrap_or_default() } else { vec![] };
        let (fill, ink) = (NSColor::controlAccentColor().colorWithAlphaComponent(0.15), NSColor::linkColor());
        let mut x = W - 14.0;
        for (i, c) in chips.iter().enumerate().rev() {
            let w = c.text.chars().map(|c| if c.is_ascii() { 8.0 } else { 13.0 }).sum::<f64>() + 34.0;
            x -= w;
            self.put(&format!("{}  ×", c.text), rect(x, below + 16.0, w, 28.0), &fill, &ink, Some((sel!(dropChip:), i)));
            x -= 6.0;
        }
        self.field.setFrame(rect(20.0, below + 16.0, (x - 26.0).max(160.0), 28.0));
        *self.keys.borrow_mut() = chips.into_iter().map(|c| c.key).collect();
        *self.names.borrow_mut() = names;
        self.panel.invalidateShadow();
    }

    fn matches(&self, query: &str) -> Vec<String> {
        let all = self.store(|s| s.people()).unwrap_or_default();
        let hit: Vec<String> = all.into_iter().map(|p| p.name).filter(|n| n.starts_with(query)).take(6).collect();
        if hit.len() == 1 && hit[0] == query { vec![] } else { hit }
    }

    fn put(&self, title: &str, frame: NSRect, fill: &NSColor, ink: &NSColor, act: Option<(Sel, usize)>) {
        let b = plain_box(self.mtm, frame, 7.0, fill);
        let button = unsafe { NSButton::buttonWithTitle_target_action(&text(title), Some(&self.delegate as &AnyObject), act.map(|a| a.0), self.mtm) };
        let list = act.is_none_or(|a| a.0 == sel!(pick:));
        button.setFrame(rect(if list { 10.0 } else { 0.0 }, 0.0, frame.size.width - if list { 20.0 } else { 0.0 }, frame.size.height));
        button.setBordered(false);
        button.setRefusesFirstResponder(true);
        button.setAlignment(if list { NSTextAlignment::Left } else { NSTextAlignment::Center });
        button.setContentTintColor(Some(ink));
        button.setTag(act.map(|a| a.1).unwrap_or(0) as isize);
        b.addSubview(&button);
        self.back.addSubview(&b);
        self.drawn.borrow_mut().push(b);
    }
}

fn forward(panel: &Panel, e: &NSEvent) -> bool {
    let flags = e.modifierFlags();
    if !flags.contains(NSEventModifierFlags::Command) {
        return false;
    }
    let act = match e.charactersIgnoringModifiers().map(|c| c.to_string().to_lowercase()).as_deref() {
        Some("a") => sel!(selectAll:),
        Some("c") => sel!(copy:),
        Some("v") => sel!(paste:),
        Some("x") => sel!(cut:),
        Some("z") if flags.contains(NSEventModifierFlags::Shift) => sel!(redo:),
        Some("z") => sel!(undo:),
        _ => return false,
    };
    let to = panel.firstResponder();
    unsafe { NSApplication::sharedApplication(panel.mtm()).sendAction_to_from(act, to.as_deref().map(|r| r as &AnyObject), None) }
}

#[cfg(test)]
mod tests {
    use super::at_query;

    #[test]
    fn at() {
        assert_eq!(at_query("@"), Some(""));
        assert_eq!(at_query("让＠陈"), Some("陈"));
        assert_eq!(at_query("@陈工 明天"), None);
        assert_eq!(at_query("发到 a.b@qq"), None);
        assert_eq!(at_query("没有"), None);
    }
}
