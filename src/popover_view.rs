//! Popover view rendered inside the tray popup window.
//!
//! Hoast's popover lists the parsed hosts-file entries and lets the user
//! enable/disable each one by clicking. Changes are written back to the hosts
//! file (a backup is created first).

use gpui::{
    App, Bounds, Context, DisplayId, Hsla, IntoElement, Pixels, Render, SharedString, Size, Window,
    WindowBounds, WindowKind, WindowOptions, div, prelude::*, px, size,
};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Root;

use crate::hosts::{ParsedHostsFile, create_backup, load, save, toggle_entry};
use crate::settings_window::{follow_system_theme, open_settings_window};
use crate::tray_icon::IconAnchor;

/// Popover window size — a tray menu, not a full window.
const POPOVER_SIZE: (f32, f32) = (320.0, 440.0);

/// The small window shown when the tray icon is clicked.
pub struct PopoverView {
    /// Human-readable project name, shown as the window title.
    pub project_name: SharedString,
    /// Tooltip text from the tray icon — shown in the popover header.
    pub icon_tooltip: SharedString,
    /// Parsed hosts file (loaded from the system path on open).
    pub hosts: Option<ParsedHostsFile>,
    /// Last operation error, shown inline when present.
    pub error: Option<SharedString>,
}

impl PopoverView {
    /// Creates a new `PopoverView` with the given project name and tooltip.
    pub fn new(
        project_name: impl Into<SharedString>,
        icon_tooltip: impl Into<SharedString>,
    ) -> Self {
        Self {
            project_name: project_name.into(),
            icon_tooltip: icon_tooltip.into(),
            hosts: None,
            error: None,
        }
    }

    /// Loads the system hosts file into this view.
    pub fn load_hosts(&mut self, cx: &mut Context<Self>) {
        let path = crate::hosts::default_hosts_path();
        match load(&path) {
            Ok(parsed) => {
                self.hosts = Some(parsed);
                self.error = None;
            }
            Err(err) => {
                self.hosts = None;
                self.error = Some(format!("Could not read {path:?}: {err}").into());
            }
        }
        cx.notify();
    }

    /// Toggles the entry at `line_number` and writes the change back.
    pub(crate) fn toggle_entry(&mut self, line_number: usize, cx: &mut Context<Self>) {
        let Some(hosts) = self.hosts.clone() else {
            self.error = Some("No hosts file loaded.".into());
            return;
        };

        match toggle_entry(&hosts, line_number) {
            Ok(updated) => {
                // Backup first so a bad write can be reverted.
                if let Err(err) = create_backup(&updated.file_path) {
                    self.error = Some(format!("Backup failed: {err}").into());
                } else if let Err(err) = save(&updated) {
                    self.error = Some(format!("Save failed: {err}").into());
                } else {
                    self.hosts = Some(updated);
                    self.error = None;
                }
            }
            Err(err) => {
                self.error = Some(err.into());
            }
        }
        cx.notify();
    }

    /// Re-reads the hosts file from disk (external change detection).
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.load_hosts(cx);
    }
}

/// Style shared by all tray-menu item rows.
fn menu_item_row(hover_bg: Hsla) -> gpui::Div {
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .hover(move |el| el.bg(hover_bg))
        .cursor_pointer()
}

impl Render for PopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.project_name.clone();
        let tooltip = self.icon_tooltip.clone();

        let bg = cx.theme().background;
        let fg = cx.theme().foreground;
        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().accent;
        let danger = cx.theme().danger;
        let success = cx.theme().success;

        let error_text = self.error.clone();
        let entries = self
            .hosts
            .as_ref()
            .map(|h| h.entries.clone())
            .unwrap_or_default();

        let header = div()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(name.to_string()),
            )
            .child(div().text_xs().text_color(muted).child(tooltip.to_string()));

        let error_row = match error_text {
            Some(msg) => div()
                .px_3()
                .py_2()
                .text_xs()
                .text_color(danger)
                .child(msg.to_string())
                .into_any_element(),
            None => div().into_any_element(),
        };

        let entry_rows: Vec<gpui::AnyElement> = if entries.is_empty() {
            vec![
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(muted)
                    .child(if self.hosts.is_some() {
                        "No host entries found."
                    } else {
                        "Click to load hosts file."
                    })
                    .into_any_element(),
            ]
        } else {
            entries
                .iter()
                .map(|entry| {
                    let line = entry.line_number;
                    let dot_color = if entry.enabled { success } else { muted };
                    div()
                        .id(gpui::ElementId::Name(SharedString::from(format!(
                            "entry-{}",
                            entry.line_number
                        ))))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .hover(|el| el.bg(accent))
                        .cursor_pointer()
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, _, _window, cx| {
                                this.toggle_entry(line, cx);
                            }),
                        )
                        .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(dot_color))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(if entry.enabled { fg } else { muted })
                                        .child(entry.hostname.clone()),
                                )
                                .child(div().text_xs().text_color(muted).child(entry.ip.clone())),
                        )
                        .into_any_element()
                })
                .collect()
        };

        let footer = div()
            .flex()
            .flex_row()
            .justify_between()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(border)
            .child(menu_item_row(accent).child("Reload").on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.reload(cx)),
            ))
            .child(menu_item_row(accent).child("Settings").on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |_, _, window, cx| {
                    // Open the settings on the display this popover is on, so
                    // it does not jump to the primary display.
                    let display = window.display(cx).map(|d| d.id());
                    open_settings_window(cx, name.clone(), display);
                }),
            ))
            .child(menu_item_row(accent).child("Quit").on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.quit()),
            ));

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .child(header)
            .child(error_row)
            .child(
                div()
                    .id("hosts-scroll")
                    .flex_grow(1.0)
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(entry_rows),
            )
            .child(footer)
    }
}

/// The display containing the tray icon, as its id (when known) and bounds,
/// falling back to the primary display, then to a 1920×1080 placeholder.
///
/// The id matters on macOS: every display reports its bounds at origin
/// `(0, 0)` there, so the bounds alone cannot say which display to open on
/// (see [`IconAnchor::display_id`]).
fn display_for_anchor(
    cx: &mut App,
    anchor: Option<IconAnchor>,
) -> (Option<DisplayId>, Bounds<Pixels>) {
    let display = anchor
        .and_then(|anchor| anchor.display_id(cx))
        .and_then(|id| cx.find_display(id))
        .or_else(|| cx.primary_display());
    match display {
        Some(display) => (Some(display.id()), display.bounds()),
        None => (
            None,
            Bounds {
                origin: gpui::point(px(0.0), px(0.0)),
                size: size(px(1920.0), px(1080.0)),
            },
        ),
    }
}

/// Compute the popover bounds for a given screen and anchor rect.
///
/// Places the popover just below the anchor when it fits on screen; flips it
/// above when the anchor sits near the bottom edge. The horizontal origin is
/// clamped so the popover never extends past the screen edge. When no anchor
/// is given, the popover is placed in the bottom-right corner of the screen.
///
/// `anchor` is in the same space as `screen`: the caller has already resolved
/// it against the anchor's display, so the screen origin is the anchor origin.
fn popover_bounds(
    screen: &Bounds<Pixels>,
    anchor: Option<(f32, f32, f32, f32)>,
    size: Size<Pixels>,
) -> Bounds<Pixels> {
    let gap = px(4.0);
    match anchor {
        Some((x, y, _w, h)) => {
            let below = px(y) + px(h) + gap;
            let bottom_limit = screen.origin.y + screen.size.height;
            let right_limit = screen.origin.x + screen.size.width;
            let top = if below + size.height <= bottom_limit {
                below
            } else {
                px(y) - size.height - gap
            };
            let origin_x = px(x)
                .max(screen.origin.x)
                .min((right_limit - size.width).max(screen.origin.x));
            Bounds {
                origin: gpui::point(origin_x, top),
                size,
            }
        }
        None => Bounds {
            origin: gpui::point(
                screen.origin.x + screen.size.width - size.width,
                screen.origin.y + screen.size.height - size.height,
            ),
            size,
        },
    }
}

/// Opens the tray popover window anchored near the tray icon.
///
/// If `icon_rect` is `None` (no tray available) the window is placed in the
/// bottom-right corner of the primary display instead of centre-screen, which
/// put a topmost menu-sized window in the middle of the user's work area.
#[allow(dead_code)]
pub fn open_popover_window(
    cx: &mut App,
    project_name: impl Into<SharedString> + Clone,
    icon_tooltip: impl Into<SharedString> + Clone,
    icon_rect: Option<IconAnchor>,
) {
    let popover_size = size(px(POPOVER_SIZE.0), px(POPOVER_SIZE.1));

    let (display_id, screen) = display_for_anchor(cx, icon_rect);
    let anchor_rect = icon_rect.map(|anchor| anchor.rect);
    let window_bounds = WindowBounds::Windowed(popover_bounds(&screen, anchor_rect, popover_size));

    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        // Name the icon's display. On macOS the bounds above are relative to
        // it, and without an id GPUI opens on the primary display wherever
        // the icon is.
        display_id,
        kind: WindowKind::PopUp,
        focus: true,
        show: true,
        is_resizable: false,
        is_minimizable: false,
        titlebar: None,
        window_decorations: None,
        ..Default::default()
    };

    let pn: SharedString = project_name.into();
    let it: SharedString = icon_tooltip.into();
    let result = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| {
            let mut v = PopoverView::new(pn.clone(), it.clone());
            v.load_hosts(cx);
            v
        });
        follow_system_theme(window, cx);
        // No fixed `bg`: `Root` paints the theme's background itself, so the
        // popover repaints when the theme changes.
        cx.new(|cx| Root::new(view, window, cx))
    });

    if let Err(error) = result {
        eprintln!("failed to open popover window: {error}");
    }
    // A tray app is a background (accessory) app, so a popover opened from
    // the menu bar appears behind the frontmost window unless the app is
    // brought forward.
    cx.activate(true);
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    /// 1920×1080 screen at the origin, as the test platform reports.
    fn screen() -> Bounds<Pixels> {
        Bounds {
            origin: gpui::point(px(0.0), px(0.0)),
            size: size(px(1920.0), px(1080.0)),
        }
    }

    fn popover() -> Size<Pixels> {
        size(px(POPOVER_SIZE.0), px(POPOVER_SIZE.1))
    }

    #[gpui::test]
    fn popover_view_stores_fields(cx: &mut TestAppContext) {
        let entity = cx.update(|cx| cx.new(|_cx| PopoverView::new("Hoast", "Hosts file manager")));

        entity.read_with(cx, |view, _| {
            assert_eq!(view.project_name.as_ref(), "Hoast");
            assert_eq!(view.icon_tooltip.as_ref(), "Hosts file manager");
            assert!(view.hosts.is_none());
        });
    }

    #[gpui::test]
    fn popover_view_renders_without_panic(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let entity = cx.update(|cx| cx.new(|_cx| PopoverView::new("Hoast", "Hosts file manager")));
        cx.update(|cx| {
            cx.open_window(gpui::WindowOptions::default(), |_, _cx| entity.clone())
                .expect("open window for render test");
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn toggle_entry_updates_state(cx: &mut TestAppContext) {
        let entity = cx.update(|cx| {
            cx.new(|_cx| {
                let mut v = PopoverView::new("Hoast", "Hosts file manager");
                let tmp = std::env::temp_dir().join("hoast-popover-test-hosts");
                let _ = std::fs::remove_file(&tmp);
                std::fs::write(&tmp, b"127.0.0.1\tlocalhost\n127.0.0.1\tdev.local\n")
                    .expect("seed hosts");
                v.hosts = load(&tmp).ok();
                v
            })
        });

        let line = entity.read_with(cx, |v, _| v.hosts.as_ref().unwrap().entries[0].line_number);
        cx.update(|cx| {
            entity.update(cx, |v, cx| v.toggle_entry(line, cx));
        });

        entity.read_with(cx, |v, _| {
            let entry = &v.hosts.as_ref().unwrap().entries[0];
            assert!(!entry.enabled, "entry must be disabled after toggle");
        });

        let _ = std::fs::remove_file(std::env::temp_dir().join("hoast-popover-test-hosts"));
    }

    // ── Placement ─────────────────────────────────────────────────────────────

    #[test]
    fn popover_bounds_anchor_below_icon() {
        // Icon in the middle of the menu bar: the popover hangs below it.
        let bounds = popover_bounds(&screen(), Some((900.0, 0.0, 24.0, 24.0)), popover());

        assert_eq!(bounds.size.width, px(POPOVER_SIZE.0));
        assert_eq!(bounds.size.height, px(POPOVER_SIZE.1));
        assert_eq!(bounds.origin.x, px(900.0), "aligned with the icon");
        assert_eq!(bounds.origin.y, px(28.0), "icon height plus the 4px gap");
    }

    #[test]
    fn popover_bounds_flips_above_when_no_room_below() {
        // Anchor near the bottom edge: below would overflow, so it flips up.
        let anchor_h = 24.0;
        let y = 1080.0 - 40.0;
        let bounds = popover_bounds(&screen(), Some((900.0, y, 24.0, anchor_h)), popover());

        assert!(
            bounds.origin.y < px(y),
            "flipped popover must sit above the anchor, got {:?}",
            bounds.origin.y
        );
        assert_eq!(bounds.origin.y, px(y) - px(POPOVER_SIZE.1) - px(4.0));
    }

    #[test]
    fn popover_bounds_clamps_to_right_edge() {
        // Anchor at the far right: the popover is pulled back inside.
        let bounds = popover_bounds(&screen(), Some((1900.0, 0.0, 24.0, 24.0)), popover());

        assert_eq!(bounds.origin.x, px(1920.0 - POPOVER_SIZE.0));
        assert!(
            bounds.origin.x + bounds.size.width <= px(1920.0),
            "popover must not extend past the right edge"
        );
    }

    #[test]
    fn popover_bounds_clamps_to_left_edge() {
        let bounds = popover_bounds(&screen(), Some((-50.0, 0.0, 24.0, 24.0)), popover());

        assert_eq!(bounds.origin.x, px(0.0), "clamped to the screen origin");
    }

    #[test]
    fn popover_bounds_without_anchor_uses_bottom_right() {
        // No tray icon (Linux fallback): bottom-right, not centre-screen.
        let bounds = popover_bounds(&screen(), None, popover());

        assert_eq!(bounds.origin.x, px(1920.0 - POPOVER_SIZE.0));
        assert_eq!(bounds.origin.y, px(1080.0 - POPOVER_SIZE.1));
    }

    #[test]
    fn popover_bounds_stay_inside_the_given_screen() {
        // Placement is computed in the anchor's own display space, so the
        // result must never escape that display — whatever its origin. (On
        // macOS every display reports origin (0, 0), where the anchor rect is
        // honoured exactly; on Windows both rect and bounds are global.)
        for origin in [(0.0, 0.0), (1920.0, 0.0), (0.0, 1080.0)] {
            let display = Bounds {
                origin: gpui::point(px(origin.0), px(origin.1)),
                size: size(px(1920.0), px(1080.0)),
            };
            for anchor_x in [0.0, 900.0, 1900.0] {
                let bounds = popover_bounds(&display, Some((anchor_x, 0.0, 24.0, 24.0)), popover());
                assert!(
                    bounds.origin.x >= display.origin.x
                        && bounds.origin.x + bounds.size.width
                            <= display.origin.x + display.size.width,
                    "popover must stay within a display at {origin:?}, anchor {anchor_x}"
                );
            }
        }
    }

    #[test]
    fn popover_bounds_honours_the_anchor_on_an_origin_display() {
        // The macOS case: the display's bounds start at (0, 0), so the
        // display-relative anchor rect is used as-is.
        let bounds = popover_bounds(&screen(), Some((900.0, 0.0, 24.0, 24.0)), popover());
        assert_eq!(bounds.origin.x, px(900.0));
        assert_eq!(bounds.origin.y, px(28.0));
    }

    // ── Display resolution ────────────────────────────────────────────────────

    #[gpui::test]
    fn display_for_anchor_without_anchor_uses_primary(cx: &mut TestAppContext) {
        let (display_id, bounds) = cx.update(|cx| display_for_anchor(cx, None));

        let primary = cx.update(|cx| cx.primary_display().map(|d| (d.id(), d.bounds())));
        match primary {
            Some((expected_id, expected_bounds)) => {
                assert_eq!(display_id, Some(expected_id));
                assert_eq!(bounds, expected_bounds);
            }
            None => {
                // No display in the test environment: the documented
                // placeholder must be used.
                assert_eq!(display_id, None);
                assert_eq!(bounds.size, size(px(1920.0), px(1080.0)));
            }
        }
    }

    #[gpui::test]
    fn display_for_anchor_resolves_the_anchor_display(cx: &mut TestAppContext) {
        let Some((id, bounds)) = cx.update(|cx| cx.primary_display().map(|d| (d.id(), d.bounds())))
        else {
            // Nothing to resolve against on a display-less test host.
            return;
        };

        // An anchor inside the primary display resolves to it, whether or not
        // it names the display id.
        let inside = IconAnchor {
            rect: (
                f32::from(bounds.origin.x) + 10.0,
                f32::from(bounds.origin.y) + 10.0,
                24.0,
                24.0,
            ),
            display: None,
        };
        let resolved = cx.update(|cx| display_for_anchor(cx, Some(inside)));
        assert_eq!(resolved.0, Some(id));
        assert_eq!(resolved.1, bounds);

        // A named display id wins even when the rect points elsewhere.
        let named = IconAnchor {
            rect: (0.0, 0.0, 24.0, 24.0),
            display: Some(u64::from(id)),
        };
        let resolved = cx.update(|cx| display_for_anchor(cx, Some(named)));
        assert_eq!(resolved.0, Some(id), "named live display must be used");
    }
}
