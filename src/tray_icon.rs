//! Platform abstraction for the system tray icon.
//!
//! Each platform provides a `TrayIcon` with the same interface:
//! - `TrayIcon::new(tooltip)` — create and register the tray icon.
//! - `TrayIcon::poll_click()` — check for a pending click event.
//! - `TrayIcon::anchor()` — where the icon is, for window anchoring.
//!
//! On Linux (no libappindicator dependency) these are all no-ops and
//! `anchor` returns `None`.

// ── macOS implementation ───────────────────────────────────────────────────────

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::mpsc::{self, Receiver, Sender};

    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSStatusBar, NSStatusItem,
        NSVariableStatusItemLength,
    };
    use objc2_foundation::{MainThreadMarker, NSString};

    /// A click event dispatched from the status item.
    #[derive(Debug)]
    pub struct ClickEvent;

    /// macOS-specific tray icon using `NSStatusBar`.
    ///
    /// Must be created on the main thread.
    pub struct TrayIconInner {
        _status_item: Retained<NSStatusItem>,
        receiver: Receiver<ClickEvent>,
    }

    impl TrayIconInner {
        /// Creates a new tray icon in the macOS menu bar.
        ///
        /// # Panics (in tests only)
        /// Panics if called off the main thread when `MainThreadMarker::new()` fails.
        pub fn new(tooltip: &str) -> Option<Self> {
            let mtm = MainThreadMarker::new()?;

            let app = NSApplication::sharedApplication(mtm);
            app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

            let status_bar = NSStatusBar::systemStatusBar();
            let status_item = status_bar.statusItemWithLength(NSVariableStatusItemLength);

            if let Some(button) = status_item.button(mtm) {
                let tip = NSString::from_str(tooltip);
                button.setToolTip(Some(&tip));
            }

            let (sender, receiver) = mpsc::channel::<ClickEvent>();
            install_click_handler(&status_item, sender, mtm);

            Some(Self {
                _status_item: status_item,
                receiver,
            })
        }

        /// Returns the next pending click event, if any.
        pub fn poll_click(&self) -> Option<ClickEvent> {
            self.receiver.try_recv().ok()
        }

        /// Returns the status item button's rectangle relative to the top-left
        /// of the screen it is on (see [`Self::display_id`]), used to anchor
        /// the popover window.
        ///
        /// Display-relative, not global: that is the space GPUI's macOS
        /// window bounds are in.
        pub fn screen_rect(&self) -> Option<(f32, f32, f32, f32)> {
            let mtm = MainThreadMarker::new()?;
            let button = self._status_item.button(mtm)?;
            let frame = button.frame();

            let window = button.window()?;
            let screen = window.screen()?;
            let screen_frame = screen.frame();

            // button.frame() is in the status-item window's coordinates, and
            // the window's frame is in global AppKit coordinates (bottom-left
            // origin, y up). Take both relative to the screen, then flip y
            // against the screen's own top edge.
            let window_frame = window.frame();
            let x = (window_frame.origin.x + frame.origin.x - screen_frame.origin.x) as f32;
            let button_top = window_frame.origin.y + frame.origin.y + frame.size.height;
            let screen_top = screen_frame.origin.y + screen_frame.size.height;
            let y = (screen_top - button_top) as f32;
            let w = frame.size.width as f32;
            let h = frame.size.height as f32;

            Some((x, y, w, h))
        }

        /// Returns the id of the display the status item is on (its
        /// `CGDirectDisplayID`, which is what GPUI's `DisplayId` wraps).
        ///
        /// Each display has its own menu bar, so this is the display whose
        /// icon was clicked.
        pub fn display_id(&self) -> Option<u64> {
            let mtm = MainThreadMarker::new()?;
            let button = self._status_item.button(mtm)?;
            let window = button.window()?;
            let screen = window.screen()?;

            let key = NSString::from_str("NSScreenNumber");
            // SAFETY: `deviceDescription` is an `NSDictionary`; the value at
            // `NSScreenNumber` is an `NSNumber` whose `unsignedIntValue` is the
            // display's `CGDirectDisplayID`.
            let description: Retained<AnyObject> =
                unsafe { msg_send![&*screen, deviceDescription] };
            let number: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*description, objectForKey: &*key] };
            let id: u32 = unsafe { msg_send![&*number?, unsignedIntValue] };
            Some(u64::from(id))
        }
    }

    fn install_click_handler(
        status_item: &Retained<NSStatusItem>,
        _sender: Sender<ClickEvent>,
        _mtm: MainThreadMarker,
    ) {
        // The tray menu is rendered as a GPUI popover window (popover_view.rs).
        // Clicking the status item opens the popover. To attach a native NSMenu
        // instead, call `status_item.setMenu(menu)` here.
        let _ = status_item;
    }
}

// ── Windows implementation ─────────────────────────────────────────────────────

#[cfg(target_os = "windows")]
mod platform {
    use std::sync::OnceLock;
    use std::sync::mpsc::{self, Receiver, Sender};

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{
        NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NOTIFYICON_VERSION_4,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, RegisterClassExW,
        RegisterWindowMessageW, WM_APP, WM_LBUTTONUP, WNDCLASSEXW, WS_EX_NOACTIVATE,
    };
    use windows::core::{PCWSTR, w};

    const TRAY_UID: u32 = 1;
    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;

    /// A click event dispatched from the tray icon callback window.
    #[derive(Debug)]
    pub struct ClickEvent;

    static TASKBAR_CREATED_MSG: OnceLock<u32> = OnceLock::new();

    /// Windows-specific tray icon using `Shell_NotifyIconW`.
    pub struct TrayIconInner {
        hwnd: HWND,
        receiver: Receiver<ClickEvent>,
    }

    impl TrayIconInner {
        /// Creates a hidden message-only HWND and registers the tray icon.
        ///
        /// Returns `None` if window creation or icon registration fails.
        pub fn new(tooltip: &str) -> Option<Self> {
            let (sender, receiver) = mpsc::channel::<ClickEvent>();

            let taskbar_msg = TASKBAR_CREATED_MSG
                .get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });

            let hwnd = create_message_window(sender, *taskbar_msg)?;

            let mut nid = build_notify_icon_data(hwnd, tooltip)?;
            let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
            if !ok {
                unsafe { DestroyWindow(hwnd).ok() };
                return None;
            }

            // Enable VERSION_4 behavior (GUID support, NIN_* notifications).
            nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &nid) };

            Some(Self { hwnd, receiver })
        }

        /// Returns the next pending click event, if any.
        pub fn poll_click(&self) -> Option<ClickEvent> {
            self.receiver.try_recv().ok()
        }

        /// Returns the screen rectangle for the tray icon (top-left origin,
        /// matching GPUI's `Bounds<Pixels>` convention).
        ///
        /// Returns `None` if the icon is hidden in the overflow area.
        pub fn screen_rect(&self) -> Option<(f32, f32, f32, f32)> {
            use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
            use windows::core::GUID;

            let identifier = NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                guidItem: GUID::zeroed(),
            };
            let rect = match unsafe { Shell_NotifyIconGetRect(&identifier) } {
                Ok(rect) => rect,
                Err(_) => return None,
            };
            Some((
                rect.left as f32,
                rect.top as f32,
                (rect.right - rect.left) as f32,
                (rect.bottom - rect.top) as f32,
            ))
        }

        /// Returns `None` — the rectangle is global on Windows, so the
        /// display is found from it by geometry.
        pub fn display_id(&self) -> Option<u64> {
            None
        }
    }

    impl Drop for TrayIconInner {
        fn drop(&mut self) {
            // Remove tray icon before destroying the window.
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                ..Default::default()
            };
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
            unsafe { DestroyWindow(self.hwnd).ok() };
        }
    }

    fn build_notify_icon_data(hwnd: HWND, tooltip: &str) -> Option<NOTIFYICONDATAW> {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_CALLBACK,
            ..Default::default()
        };

        // Encode tooltip as UTF-16; truncate to fit szTip (128 u16 code units).
        let utf16: Vec<u16> = tooltip.encode_utf16().take(127).collect();
        for (dst, src) in nid.szTip.iter_mut().zip(utf16.iter()) {
            *dst = *src;
        }

        Some(nid)
    }

    fn create_message_window(sender: Sender<ClickEvent>, taskbar_msg: u32) -> Option<HWND> {
        // Box the state so we can pass a raw pointer through CREATESTRUCT.
        // SAFETY: the box is reconstructed and re-leaked in WM_CREATE, then
        // dropped on WM_NCDESTROY.
        let state = Box::new(WindowState {
            sender,
            taskbar_msg,
        });

        let class_name = w!("ZoidTrayWindowClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wnd_proc),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        // Ignore error — class may already be registered in the same process.
        unsafe { RegisterClassExW(&wc) };

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                w!(""),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                Some(Box::into_raw(state).cast()),
            )
        };

        hwnd.ok()
    }

    struct WindowState {
        sender: Sender<ClickEvent>,
        taskbar_msg: u32,
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        use windows::Win32::UI::Shell::NIN_SELECT;
        use windows::Win32::UI::WindowsAndMessaging::{
            GWLP_USERDATA, GetWindowLongPtrW, SetWindowLongPtrW, WM_CREATE, WM_NCDESTROY,
        };

        if msg == WM_CREATE {
            // SAFETY: lparam is a pointer to the CREATESTRUCT passed by the OS
            // in WM_CREATE, valid for the duration of the message.
            let cs = unsafe {
                &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
            };
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize) };
            return LRESULT(0);
        }

        // SAFETY: GWLP_USERDATA holds the pointer set in WM_CREATE.
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;

        if msg == WM_NCDESTROY {
            if !ptr.is_null() {
                // SAFETY: ptr was created via Box::into_raw in create_message_window
                // and has not been dropped before WM_NCDESTROY.
                unsafe {
                    drop(Box::from_raw(ptr));
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
            }
            return LRESULT(0);
        }

        if ptr.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }

        // SAFETY: ptr is non-null and valid between WM_CREATE and WM_NCDESTROY.
        let state = unsafe { &*ptr };

        if msg == WM_TRAY_CALLBACK {
            let notification = lparam.0 as u32 & 0xFFFF;
            if notification == NIN_SELECT || notification == WM_LBUTTONUP {
                let _ = state.sender.send(ClickEvent);
            }
        } else if msg == state.taskbar_msg {
            // Explorer restarted — re-add the tray icon.
            // The caller owns NOTIFYICONDATAW, so we only signal via a
            // synthetic ClickEvent here. In a real app, use a dedicated
            // "re-register" channel message type.
            let _ = state.sender.send(ClickEvent);
        }

        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

// ── Linux / other platforms ────────────────────────────────────────────────────

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    /// Click event — unused on unsupported platforms.
    #[derive(Debug)]
    pub struct ClickEvent;

    /// Stub tray icon for platforms without system-tray support.
    pub struct TrayIconInner;

    impl TrayIconInner {
        /// Always returns `None` on unsupported platforms and emits a warning.
        pub fn new(_tooltip: &str) -> Option<Self> {
            eprintln!(
                "warning: tray icon not supported on this platform — opening a normal window"
            );
            None
        }

        /// Returns `None` — no tray icon exists.
        pub fn poll_click(&self) -> Option<ClickEvent> {
            None
        }

        /// Returns `None` — no screen rectangle available.
        pub fn screen_rect(&self) -> Option<(f32, f32, f32, f32)> {
            None
        }

        /// Returns `None` — no tray icon exists.
        pub fn display_id(&self) -> Option<u64> {
            None
        }
    }
}

// ── Public API ─────────────────────────────────────────────────────────────────

use platform::TrayIconInner;

/// Where the tray icon is on screen, for anchoring a window to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconAnchor {
    /// `(x, y, width, height)` of the icon, top-left origin. Relative to
    /// `display` when that is set (macOS), otherwise in global screen
    /// coordinates (Windows). Either way it is the space GPUI reports that
    /// platform's display bounds in.
    pub rect: (f32, f32, f32, f32),
    /// Raw id of the display the icon is on, when the platform has to name
    /// it. macOS reports every display's bounds at origin `(0, 0)`, so the
    /// display cannot be found from the rectangle there.
    pub display: Option<u64>,
}

impl IconAnchor {
    /// The display the icon is on: the one it names, else the one whose
    /// bounds contain the icon's centre. `None` when neither matches a live
    /// display.
    ///
    /// Pass this to `WindowOptions::display_id` (and `Bounds::centered`) so
    /// a window opened from the tray appears on the display the user
    /// clicked. Without it GPUI opens on the primary display.
    pub fn display_id(&self, cx: &gpui::App) -> Option<gpui::DisplayId> {
        let displays = cx.displays();
        if let Some(id) = self.display.map(gpui::DisplayId::new)
            && displays.iter().any(|display| display.id() == id)
        {
            return Some(id);
        }
        let (x, y, w, h) = self.rect;
        let center = gpui::point(gpui::px(x + w / 2.0), gpui::px(y + h / 2.0));
        displays
            .iter()
            .find(|display| display.bounds().contains(&center))
            .map(|display| display.id())
    }
}

/// Cross-platform system tray icon.
///
/// Create with [`TrayIcon::new`] on the main thread.
pub struct TrayIcon {
    inner: Option<TrayIconInner>,
}

impl TrayIcon {
    /// Creates a new tray icon with the given tooltip.
    ///
    /// Returns a `TrayIcon` whose `inner` is `None` on unsupported platforms.
    pub fn new(tooltip: &str) -> Self {
        Self {
            inner: TrayIconInner::new(tooltip),
        }
    }

    /// Returns the next pending left-click event, if any.
    #[allow(dead_code)]
    pub fn poll_click(&self) -> bool {
        self.inner.as_ref().and_then(|i| i.poll_click()).is_some()
    }

    /// Returns where the icon is on screen, or `None` if unavailable.
    pub fn anchor(&self) -> Option<IconAnchor> {
        let inner = self.inner.as_ref()?;
        Some(IconAnchor {
            rect: inner.screen_rect()?,
            display: inner.display_id(),
        })
    }
}

impl gpui::Global for TrayIcon {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_new_does_not_panic() {
        // On macOS/Windows this may return None if not on the main thread;
        // that is expected and correct — the important thing is no panic.
        let icon = TrayIcon::new("Test Tooltip");
        // poll_click and anchor are always safe to call regardless.
        let _ = icon.poll_click();
        let _ = icon.anchor();
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn platform_inner_is_none_on_linux() {
        let icon = TrayIcon::new("tooltip");
        assert!(icon.inner.is_none(), "Linux inner must be None");
        assert!(icon.anchor().is_none(), "Linux has no anchor");
    }
}
