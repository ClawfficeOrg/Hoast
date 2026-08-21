//! Platform abstraction for the system tray icon.
//!
//! Each platform provides a `TrayIcon` with the same interface:
//! - `TrayIcon::new(tooltip)` — create and register the tray icon.
//! - `TrayIcon::poll_click()` — check for a pending click event.
//! - `TrayIcon::screen_rect()` — screen rectangle of the icon for window anchoring.
//!
//! On Linux (no libappindicator dependency) these are all no-ops and
//! `screen_rect` returns `None`.

// ── macOS implementation ───────────────────────────────────────────────────────

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::mpsc::{self, Receiver, Sender};

    use objc2::rc::Retained;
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

            let app = unsafe { NSApplication::sharedApplication(mtm) };
            unsafe {
                app.setActivationPolicy(
                    NSApplicationActivationPolicy::NSApplicationActivationPolicyAccessory,
                );
            }

            let status_bar = unsafe { NSStatusBar::systemStatusBar(mtm) };
            let status_item =
                unsafe { status_bar.statusItemWithLength(NSVariableStatusItemLength) };

            if let Some(button) = unsafe { status_item.button(mtm) } {
                let tip = NSString::from_str(tooltip);
                unsafe { button.setToolTip(Some(&tip)) };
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

        /// Returns the screen rectangle (in GPUI top-left coordinates) for the
        /// status item button, used to anchor the popover window.
        pub fn screen_rect(&self) -> Option<(f32, f32, f32, f32)> {
            let mtm = MainThreadMarker::new()?;
            let button = unsafe { self._status_item.button(mtm) }?;
            let frame = unsafe { button.frame() };

            let window = unsafe { button.window() }?;
            let screen = unsafe { window.screen() }?;
            let screen_frame = unsafe { screen.frame() };
            let screen_height = screen_frame.size.height as f32;

            let x = frame.origin.x as f32;
            let y = screen_height - frame.origin.y as f32 - frame.size.height as f32;
            let w = frame.size.width as f32;
            let h = frame.size.height as f32;

            Some((x, y, w, h))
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
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::OnceLock;

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{
        NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
        NOTIFYICONDATAW, NOTIFYICON_VERSION_4, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE,
        RegisterClassExW, RegisterWindowMessageW, WM_APP, WM_LBUTTONUP, WNDCLASSEXW,
        WS_EX_NOACTIVATE,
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
            GetWindowLongPtrW, GWLP_USERDATA, SetWindowLongPtrW, WM_CREATE, WM_NCDESTROY,
        };

        if msg == WM_CREATE {
            // SAFETY: lparam is a pointer to the CREATESTRUCT passed by the OS
            // in WM_CREATE, valid for the duration of the message.
            let cs = unsafe { &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW) };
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
    }
}

// ── Public API ─────────────────────────────────────────────────────────────────

use platform::TrayIconInner;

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
        self.inner
            .as_ref()
            .and_then(|i| i.poll_click())
            .is_some()
    }

    /// Returns `(x, y, width, height)` of the icon in screen coordinates
    /// (top-left origin, matching GPUI `Bounds<Pixels>`), or `None` if
    /// unavailable.
    pub fn screen_rect(&self) -> Option<(f32, f32, f32, f32)> {
        self.inner.as_ref().and_then(|i| i.screen_rect())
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
        // poll_click and screen_rect are always safe to call regardless.
        let _ = icon.poll_click();
        let _ = icon.screen_rect();
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn platform_inner_is_none_on_linux() {
        let icon = TrayIcon::new("tooltip");
        assert!(icon.inner.is_none(), "Linux inner must be None");
    }
}
