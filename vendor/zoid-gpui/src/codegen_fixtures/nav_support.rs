//! Host side of the stack navigation fixture (todo-v10 10.3.13). A view owns
//! the `ZmlNavState`, implements `ZmlNavHost`, and wraps its root with
//! `on_zml_navigation`. Compiling this pins the contract generated
//! navigation relies on.

use gpui::{Context, IntoElement, ParentElement, Render, Window, div, prelude::*};

use super::zml_nav_stack::{
    ZmlNavHost, ZmlNavState, ZmlScreenId, on_zml_navigation, screen_settings, zml_layout,
};

/// A host view for the stack fixture.
#[derive(Default)]
pub struct NavHost {
    nav: ZmlNavState,
}

impl NavHost {
    /// The screen showing now.
    #[must_use]
    pub fn current(&self) -> ZmlScreenId {
        self.nav.current()
    }
}

impl ZmlNavHost for NavHost {
    fn nav_state(&mut self) -> &mut ZmlNavState {
        &mut self.nav
    }
}

impl Render for NavHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = zml_layout(&self.nav, window, cx);
        on_zml_navigation(div().size_full().child(layout), cx)
    }
}

/// A second view rendering one screen alone, as a host does for a screen it
/// opens in its own window.
pub struct SettingsWindow;

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(screen_settings(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{zml_nav_stack as stack, zml_nav_tabs as tabs};

    #[test]
    fn stack_pushes_and_pops() {
        let mut nav = stack::ZmlNavState::new();
        assert_eq!(nav.current(), stack::ZmlScreenId::Inbox);
        assert!(!nav.can_go_back());
        assert!(!nav.back(), "back at the root does nothing");

        nav.navigate(stack::ZmlScreenId::Message);
        nav.navigate(stack::ZmlScreenId::Message);
        assert_eq!(nav.current(), stack::ZmlScreenId::Message);
        assert!(nav.can_go_back());
        assert!(nav.back());
        assert_eq!(
            nav.current(),
            stack::ZmlScreenId::Inbox,
            "re-navigating did not push twice"
        );
    }

    #[test]
    fn tabs_replace_instead_of_pushing() {
        let mut nav = tabs::ZmlNavState::default();
        nav.navigate(tabs::ZmlScreenId::Message);
        assert_eq!(nav.current(), tabs::ZmlScreenId::Message);
        assert!(!nav.can_go_back(), "tabs have no history");
        assert_eq!(tabs::ZmlScreenId::NAVIGABLE.len(), 2);
        assert_eq!(tabs::ZmlScreenId::WINDOWS, &[tabs::ZmlScreenId::Settings]);
        assert_eq!(tabs::ZmlScreenId::Settings.title(), "Settings");
    }
}
