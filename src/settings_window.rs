//! Settings window for the tray application.
//!
//! A GPUI view shown when the user selects "Open Settings" from the tray menu.

use gpui::{
    App, Bounds, Context, Focusable, Render, SharedString, Window, WindowBounds, WindowKind,
    WindowOptions, div, prelude::*, px, size,
};
use gpui_component::ActiveTheme;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::Root;

/// Opens a settings window.
pub fn open_settings_window(
    cx: &mut App,
    project_name: impl Into<SharedString>,
) {
    let pn: SharedString = project_name.into();
    let bounds = Bounds::centered(None, size(px(420.0), px(320.0)), cx);

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(format!("{pn} Settings").into()),
            ..Default::default()
        }),
        kind: WindowKind::Normal,
        focus: true,
        show: true,
        is_resizable: false,
        ..Default::default()
    };

    let _ = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| SettingsWindow::new(pn.clone(), cx));
        window.focus(&view.focus_handle(cx), cx);
        cx.new(|cx| Root::new(view, window, cx).bg(cx.theme().background))
    });
}

/// Settings window state.
pub struct SettingsWindow {
    focus_handle: gpui::FocusHandle,
    project_name: SharedString,
}

impl SettingsWindow {
    pub fn new(project_name: SharedString, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            project_name,
        }
    }

    pub fn toggle_dark_mode(&mut self, _cx: &mut Context<Self>) {
        // In a real app, this would toggle the theme.
    }
}

impl gpui::Focusable for SettingsWindow {
    fn focus_handle(&self, _cx: &App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.project_name.clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .p_6()
            .gap_4()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child("Settings"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().child("Project Name:"))
                    .child(div().text_sm().child(name.to_string())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().child("Theme:"))
                    .child(
                        Button::new("toggle-theme").primary()
                            .child("Toggle Dark/Light")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.toggle_dark_mode(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .mt_4()
                    .child(
                        Button::new("close").secondary()
                            .child("Close")
                            .on_click(cx.listener(|_, _, window, _| {
                                window.remove_window();
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn settings_window_creates_without_panic(cx: &mut TestAppContext) {
        let entity = cx.update(|cx| {
            cx.new(|cx| SettingsWindow::new("Hoast".into(), cx))
        });

        entity.read_with(cx, |view, _| {
            assert_eq!(view.project_name.as_ref(), "Hoast");
        });
    }
}
