#[path = "../src/tray_icon.rs"]
mod tray_icon;

#[path = "../src/popover_view.rs"]
mod popover_view;

#[path = "../src/settings_window.rs"]
mod settings_window;

#[path = "../src/hosts.rs"]
mod hosts;

use gpui::{AppContext, TestAppContext};
use popover_view::PopoverView;
use tray_icon::TrayIcon;

// ── TrayIcon smoke tests ───────────────────────────────────────────────────────

#[test]
fn tray_icon_new_does_not_panic() {
    // On macOS/Windows this may return None when not on the main thread,
    // which is correct. The important thing is no panic.
    let icon = TrayIcon::new("Hoast — hosts file manager");
    let _ = icon.poll_click();
    let _ = icon.screen_rect();
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
#[test]
fn platform_inner_is_correct_type_on_linux() {
    // On Linux the inner is always None (no libappindicator dependency).
    let icon = TrayIcon::new("tooltip");
    assert!(!icon.poll_click());
    assert!(icon.screen_rect().is_none());
}

// ── PopoverView tests ──────────────────────────────────────────────────────────

#[gpui::test]
fn popover_view_contains_project_name(cx: &mut TestAppContext) {
    let entity = cx.update(|cx| cx.new(|_cx| PopoverView::new("Hoast", "Hosts file manager")));

    entity.read_with(cx, |view, _| {
        assert_eq!(view.project_name.as_ref(), "Hoast");
        assert_eq!(view.icon_tooltip.as_ref(), "Hosts file manager");
    });
}

#[gpui::test]
fn popover_view_renders_without_panic(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);

    let entity = cx.update(|cx| cx.new(|_cx| PopoverView::new("Hoast", "Hosts file manager")));

    // Opening a window exercises the full render path.
    cx.update(|cx| {
        cx.open_window(gpui::WindowOptions::default(), |_, _cx| entity.clone())
            .expect("open window for render test");
    });

    cx.run_until_parked();
}
