//! Host side of the actions fixture (todo-v10 10.1.6): the row type its
//! bindings name, and a view that implements the generated `AppActions` and
//! routes actions with `on_app_actions`. Compiling this pins the contract a
//! generated project's host code relies on, not only the generated half.

use gpui::{Context, IntoElement, ParentElement, Render, Window, div, prelude::*};

use super::zml_actions::{AppActions, ZmlBindings, on_app_actions, zml_layout};

/// A row the `Repeat` in the fixture iterates.
#[derive(Clone, Debug)]
pub struct Row {
    /// Carried by the `OpenRow` action the row's button dispatches.
    pub id: u32,
}

/// A host view that owns the layout's bindings and handles its actions.
pub struct ActionsHost {
    bindings: ZmlBindings,
    /// The last row opened, recorded by [`AppActions::open_row`].
    pub opened: Option<u32>,
    /// How many times the document was saved.
    pub saves: usize,
}

impl ActionsHost {
    /// A host with the given rows.
    #[must_use]
    pub fn new(rows: Vec<Row>) -> Self {
        Self {
            bindings: ZmlBindings { rows },
            opened: None,
            saves: 0,
        }
    }
}

impl AppActions for ActionsHost {
    fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.saves += 1;
        cx.notify();
    }

    fn sign_out(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn open_row(&mut self, id: u32, _window: &mut Window, cx: &mut Context<Self>) {
        self.opened = Some(id);
        cx.notify();
    }
}

impl Render for ActionsHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = zml_layout(&self.bindings, window, cx);
        on_app_actions(div().size_full().child(layout), cx)
    }
}
