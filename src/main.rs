mod hosts;
mod popover_view;
mod settings_window;
mod tray_icon;

use gpui::App;
use popover_view::open_popover_window;
use tray_icon::TrayIcon;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        gpui_component::init(cx);
        // Create the tray icon. On Linux this is a no-op and a fallback window
        // is opened instead (see below).
        let tray = TrayIcon::new("Hoast — hosts file manager");

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            // Linux: no tray support — open a normal window immediately.
            open_popover_window(cx, "Hoast", "Hosts file manager", None);
        }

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
            let icon_rect = cx.try_global::<TrayIcon>().and_then(|t| t.screen_rect());
            open_popover_window(cx, "Hoast", "Hosts file manager", icon_rect);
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
