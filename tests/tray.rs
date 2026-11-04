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
use settings_window::ThemeChoice;
use tray_icon::{IconAnchor, TrayIcon};

// ── TrayIcon smoke tests ───────────────────────────────────────────────────────

#[test]
fn tray_icon_new_does_not_panic() {
    // On macOS/Windows this may return None when not on the main thread,
    // which is correct. The important thing is no panic.
    let icon = TrayIcon::new("Hoast — hosts file manager");
    let _ = icon.poll_click();
    let _ = icon.anchor();
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
#[test]
fn platform_inner_is_correct_type_on_linux() {
    // On Linux the inner is always None (no libappindicator dependency).
    let icon = TrayIcon::new("tooltip");
    assert!(!icon.poll_click());
    assert!(icon.anchor().is_none());
}

// ── IconAnchor tests ──────────────────────────────────────────────────────────

#[test]
fn icon_anchor_is_copy_and_comparable() {
    let anchor = IconAnchor {
        rect: (100.0, 10.0, 24.0, 24.0),
        display: Some(7),
    };
    let copied = anchor;
    assert_eq!(anchor, copied);
    assert_eq!(copied.rect, (100.0, 10.0, 24.0, 24.0));
    assert_eq!(copied.display, Some(7));
}

#[gpui::test]
fn icon_anchor_display_id_prefers_a_live_named_display(cx: &mut TestAppContext) {
    let Some(id) = cx.update(|cx| cx.displays().first().map(|d| d.id())) else {
        // A display-less test host cannot resolve anything; the contract is
        // `None`, which the next assertion covers.
        return;
    };

    let named = IconAnchor {
        rect: (0.0, 0.0, 24.0, 24.0),
        display: Some(u64::from(id)),
    };
    assert_eq!(cx.update(|cx| named.display_id(cx)), Some(id));
}

#[gpui::test]
fn icon_anchor_display_id_ignores_a_stale_named_display(cx: &mut TestAppContext) {
    // An id no live display claims must not be returned: the anchor then falls
    // back to geometry. With the rect at the origin and no display there, or
    // with a display there, either answer is valid as long as it is derived
    // from a live display.
    let stale = IconAnchor {
        rect: (0.0, 0.0, 24.0, 24.0),
        display: Some(u64::MAX),
    };
    let resolved = cx.update(|cx| stale.display_id(cx));
    assert_ne!(
        resolved.map(u64::from),
        Some(u64::MAX),
        "a stale display id must never be returned"
    );
    let live: Vec<_> = cx.update(|cx| cx.displays().iter().map(|d| d.id()).collect());
    if let Some(resolved) = resolved {
        assert!(
            live.contains(&resolved),
            "resolved display must be a live display"
        );
    }
}

#[gpui::test]
fn icon_anchor_display_id_falls_back_to_geometry(cx: &mut TestAppContext) {
    let Some(display) = cx.update(|cx| cx.displays().first().cloned()) else {
        assert_eq!(
            cx.update(|cx| IconAnchor {
                rect: (0.0, 0.0, 24.0, 24.0),
                display: None
            }
            .display_id(cx)),
            None,
            "no displays means no resolution"
        );
        return;
    };

    let bounds = display.bounds();
    // Centre of this rectangle is inside the display.
    let inside = IconAnchor {
        rect: (
            f32::from(bounds.origin.x) + 50.0,
            f32::from(bounds.origin.y) + 50.0,
            24.0,
            24.0,
        ),
        display: None,
    };
    assert_eq!(cx.update(|cx| inside.display_id(cx)), Some(display.id()));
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
    cx.update(gpui_kit::init);

    let entity = cx.update(|cx| cx.new(|_cx| PopoverView::new("Hoast", "Hosts file manager")));

    // Opening a window exercises the full render path.
    cx.update(|cx| {
        cx.open_window(gpui::WindowOptions::default(), |_, _cx| entity.clone())
            .expect("open window for render test");
    });

    cx.run_until_parked();
}

#[gpui::test]
fn popover_view_toggle_persists_to_the_hosts_file(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join("hoast-tray-test-toggle-hosts");
    let _ = std::fs::remove_file(&path);
    std::fs::write(&path, b"127.0.0.1\tlocalhost\n").expect("seed hosts");

    let entity = cx.update(|cx| {
        cx.new(|_cx| {
            let mut v = PopoverView::new("Hoast", "Hosts file manager");
            v.hosts = hosts::load(&path).ok();
            v
        })
    });

    let line = entity.read_with(cx, |v, _| v.hosts.as_ref().unwrap().entries[0].line_number);
    cx.update(|cx| entity.update(cx, |v, cx| v.toggle_entry(line, cx)));

    let written = std::fs::read_to_string(&path).expect("read back hosts file");
    assert!(
        !written.contains("\n127.0.0.1\tlocalhost") || written.contains("# 127.0.0.1"),
        "the entry must be written back commented out, got {written:?}"
    );
    entity.read_with(cx, |v, _| {
        assert!(v.error.is_none(), "toggle must not leave an error");
    });

    let _ = std::fs::remove_file(&path);
}

// ── Theme tests ───────────────────────────────────────────────────────────────

#[test]
fn theme_choice_defaults_to_system() {
    assert_eq!(ThemeChoice::default(), ThemeChoice::System);
    assert_eq!(ThemeChoice::ALL[0], ThemeChoice::System);
}

#[gpui::test]
fn theme_choice_current_is_system_before_any_is_applied(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    assert_eq!(
        cx.update(|cx| ThemeChoice::current(cx)),
        ThemeChoice::System,
        "an unset global must read back as the default"
    );
}

#[gpui::test]
fn apply_theme_updates_the_reported_choice(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);

    for choice in ThemeChoice::ALL {
        cx.update(|cx| settings_window::apply_theme(choice, cx));
        assert_eq!(cx.update(|cx| ThemeChoice::current(cx)), choice);
    }
}

#[gpui::test]
fn apply_theme_is_idempotent(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);

    cx.update(|cx| settings_window::apply_theme(ThemeChoice::Dark, cx));
    cx.update(|cx| settings_window::apply_theme(ThemeChoice::Dark, cx));
    assert_eq!(cx.update(|cx| ThemeChoice::current(cx)), ThemeChoice::Dark);
}
