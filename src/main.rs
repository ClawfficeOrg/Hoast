mod hosts;
mod popover_view;
mod settings_window;
mod tray_icon;

use gpui::App;
use popover_view::open_popover_window;
use settings_window::{ThemeChoice, apply_theme};
use tray_icon::TrayIcon;

fn main() {
    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        // `gpui_kit::init` installs the light theme whatever the system
        // setting is. Follow the system so a tray app matches the menu bar it
        // lives in.
        apply_theme(ThemeChoice::System, cx);

        // Create the tray icon. On Linux this is a no-op and a fallback window
        // is opened instead (see below).
        let tray = TrayIcon::new("Hoast — hosts file manager");

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            // Linux: no tray support — open a normal window immediately.
            open_popover_window(cx, "Hoast", "Hosts file manager", None);
        }

        // Read the anchor before the icon moves into the global.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let icon_anchor = tray.anchor();

        // Store the tray icon so it is kept alive for the process lifetime.
        cx.set_global(tray);

        // Poll the tray icon for clicks on each event-loop iteration.
        // In a production app, use a dedicated channel + cx.spawn / cx.foreground_executor.
        cx.on_action(|_: &QuitAction, cx: &mut App| {
            cx.quit();
        });

        // Open the popover on first run so the user sees something immediately.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            open_popover_window(cx, "Hoast", "Hosts file manager", icon_anchor);
        }
    });
}

/// Application quit action.
#[derive(Debug)]
struct QuitAction;

impl gpui::Action for QuitAction {
    fn name(&self) -> &'static str {
        "quit"
    }

    fn name_for_type() -> &'static str
    where
        Self: Sized,
    {
        "quit"
    }

    fn partial_eq(&self, _other: &dyn gpui::Action) -> bool {
        true
    }

    fn boxed_clone(&self) -> Box<dyn gpui::Action> {
        Box::new(Self)
    }

    fn build(_value: gpui::private::serde_json::Value) -> gpui::Result<Box<dyn gpui::Action>>
    where
        Self: Sized,
    {
        Ok(Box::new(Self))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext};

    #[gpui::test]
    fn tray_app_entity_creates_without_panic(cx: &mut TestAppContext) {
        use super::popover_view::PopoverView;

        let entity = cx.update(|cx| cx.new(|_cx| PopoverView::new("Hoast", "Hosts file manager")));

        entity.read_with(cx, |view, _| {
            assert_eq!(view.project_name.as_ref(), "Hoast");
        });
    }
}
