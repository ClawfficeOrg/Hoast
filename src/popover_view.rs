//! Popover view rendered inside the tray popup window.
//!
//! Hoast's popover lists the parsed hosts-file entries and lets the user
//! enable/disable each one by clicking. Changes are written back to the hosts
//! file (a backup is created first).

use gpui::{
    App, Bounds, Context, Hsla, IntoElement, Render, SharedString, Window, WindowBounds,
    WindowKind, WindowOptions, div, prelude::*, px, size,
};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Root;

use crate::hosts::{ParsedHostsFile, create_backup, load, save, toggle_entry};
use crate::settings_window::open_settings_window;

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
    fn toggle_entry(&mut self, line_number: usize, cx: &mut Context<Self>) {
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
                cx.listener(move |_, _, _, cx| {
                    open_settings_window(cx, name.clone());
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

/// Opens the tray popover window anchored near the tray icon.
///
/// If `icon_rect` is `None` the window is centred on screen.
#[allow(dead_code)]
pub fn open_popover_window(
    cx: &mut App,
    project_name: impl Into<SharedString> + Clone,
    icon_tooltip: impl Into<SharedString> + Clone,
    icon_rect: Option<(f32, f32, f32, f32)>,
) {
    let popup_w = 320.0_f32;
    let popup_h = 440.0_f32;

    let window_bounds = match icon_rect {
        Some((x, _y, _w, h)) => {
            // Anchor just below the icon.
            let bounds = Bounds {
                origin: gpui::point(px(x), px(_y + h + 4.0)),
                size: size(px(popup_w), px(popup_h)),
            };
            WindowBounds::Windowed(bounds)
        }
        None => WindowBounds::Windowed(Bounds::centered(None, size(px(popup_w), px(popup_h)), cx)),
    };

    let options = WindowOptions {
        window_bounds: Some(window_bounds),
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
        cx.new(|cx| Root::new(view, window, cx).bg(cx.theme().background))
    });

    if let Err(error) = result {
        eprintln!("failed to open popover window: {error}");
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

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
}
