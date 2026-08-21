//! Popover view rendered inside the tray popup window.
//!
//! The popover acts as the tray menu — it contains the menu items
//! (Show Window, Open Settings, Quit) as GPUI elements.

use gpui::{
    App, Bounds, Context, Hsla, IntoElement, Render, SharedString, Window, WindowBounds,
    WindowKind, WindowOptions, div, prelude::*, px, size,
};
use gpui_component::ActiveTheme;
use gpui_component::Root;

use crate::settings_window::open_settings_window;

/// The small window shown when the tray icon is clicked.
pub struct PopoverView {
    /// Human-readable project name, shown as the window title.
    pub project_name: SharedString,
    /// Tooltip text from the tray icon — shown in the popover header.
    pub icon_tooltip: SharedString,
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
        }
    }
}

/// Style shared by all tray-menu item rows.
///
/// `hover_bg` is the theme accent colour used for the hover highlight.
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

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(bg)
            .text_color(fg)
            // App header
            .child(
                div()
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
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(tooltip.to_string()),
                    ),
            )
            // Show Window
            .child(
                menu_item_row(accent)
                    .child("Show Window")
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, window, _| {
                        // Bring the popover window to front.
                        window.activate_window();
                    })),
            )
            // Separator
            .child(div().h(px(1.0)).bg(border).mx_2())
            // Open Settings
            .child(
                menu_item_row(accent)
                    .child("Open Settings")
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |_, _, _window, cx| {
                        open_settings_window(&mut *cx, name.clone());
                    })),
            )
            // Separator
            .child(div().h(px(1.0)).bg(border).mx_2())
            // Quit
            .child(
                menu_item_row(accent)
                    .child("Quit")
                    .text_color(danger)
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, _window, cx| {
                        cx.quit();
                    })),
            )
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
    let popup_w = 300.0_f32;
    let popup_h = 400.0_f32;

    let window_bounds = match icon_rect {
        Some((x, _y, _w, h)) => {
            // Anchor just below the icon.
            let bounds = Bounds {
                origin: gpui::point(px(x), px(_y + h + 4.0)),
                size: size(px(popup_w), px(popup_h)),
            };
            WindowBounds::Windowed(bounds)
        }
        None => WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(popup_w), px(popup_h)),
            cx,
        )),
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
        let view = cx.new(|_cx| PopoverView::new(pn.clone(), it.clone()));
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
        let entity = cx.update(|cx| {
            cx.new(|_cx| PopoverView::new("Hoast", "My Tray App"))
        });

        entity.read_with(cx, |view, _| {
            assert_eq!(view.project_name.as_ref(), "Hoast");
            assert_eq!(view.icon_tooltip.as_ref(), "My Tray App");
        });
    }
}
