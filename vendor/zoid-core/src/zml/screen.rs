//! Screens and navigation (todo-v10 10.3.2).
//!
//! Desktop apps are made of windows. Phone, watch and TV apps are made of
//! screens connected by navigation. A document can declare its screens and
//! how they connect, once, and each target presents them in its own idiom:
//!
//! ```toml
//! [navigation]
//! kind    = "tabs"                  # single | stack | tabs | split
//! screens = ["inbox", "search"]     # order; defaults to declaration order
//! initial = "inbox"                 # defaults to the first
//!
//! [[screens]]
//! id    = "inbox"
//! title = "Inbox"
//! icon  = "icons/mail.svg"
//!
//! [screens.root]
//! component_type = "VStack"
//!
//! [[screens]]
//! id      = "settings"
//! title   = "Settings"
//! desktop = "window"                # on desktop: its own window, not a tab
//!
//! [screens.root]
//! component_type = "VStack"
//! ```
//!
//! The document `root` remains the app's shell, the chrome around whatever
//! screen is current. Screen roots share the root's node-id namespace, so a
//! variant can target a node inside any screen.
//! [`presentation_for`] maps the authored kind onto a form factor, following
//! `docs/multi-platform-plan.md` §5.2.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::targets::FormFactor;
use crate::zml::document::ZmlDocument;
use crate::zml::error::{ZmlError, ZmlErrorKind, ZmlResult};
use crate::zml::node::ZmlNode;
use crate::zml::node_id::is_valid_node_id;
use crate::zml::prop::ZmlValue;

/// How a screen appears on desktop targets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopPresentation {
    /// Inside the navigation container, like on every other target.
    #[default]
    Inline,
    /// Promoted to its own window. Elsewhere it stays in the container.
    Window,
}

impl DesktopPresentation {
    fn is_inline(&self) -> bool {
        *self == Self::Inline
    }
}

/// One screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ZmlScreen {
    /// Unique id, referenced by `navigation.screens` and `initial`.
    pub id: String,
    /// Title for tab labels, sidebars and navigation bars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Icon for tab bars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Desktop treatment.
    #[serde(default, skip_serializing_if = "DesktopPresentation::is_inline")]
    pub desktop: DesktopPresentation,
    /// The screen's tree.
    pub root: ZmlNode,
}

/// How screens connect, as authored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavigationKind {
    /// One screen at a time; the initial one is all there is.
    #[default]
    Single,
    /// A push/pop stack starting at the initial screen.
    Stack,
    /// Peer screens, one visible, switched by tabs.
    Tabs,
    /// A list (the first screen) beside a detail (the current one).
    Split,
}

/// The `[navigation]` table.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZmlNavigation {
    /// How the screens connect.
    #[serde(default)]
    pub kind: NavigationKind,
    /// Screen order. Empty means every screen in declaration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
    /// The screen shown first. Defaults to the first in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
}

/// How a target presents navigation: the authored kind in the target's idiom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Presentation {
    /// Only the initial screen.
    Single,
    /// A push/pop stack with a back affordance (Android back, edge swipe).
    Stack,
    /// Tabs along the top: desktop and TV.
    TopTabs,
    /// A tab bar along the bottom: phones and tablets.
    BottomTabs,
    /// A sidebar beside the content: desktop and tablet.
    SidebarSplit,
    /// Vertically paged screens: watches.
    Pages,
}

/// The presentation of `kind` on `form`.
///
/// | kind \ form | desktop | tablet | phone | watch | tv |
/// |---|---|---|---|---|---|
/// | single | Single | Single | Single | Single | Single |
/// | stack | Stack | Stack | Stack | Stack | Stack |
/// | tabs | TopTabs | BottomTabs | BottomTabs | Pages | TopTabs |
/// | split | SidebarSplit | SidebarSplit | Stack | Stack | TopTabs |
///
/// A split collapses to a stack where there is no room for two panes (the
/// list pushes the detail). On TV it becomes a top tab row, which suits a
/// D-pad.
#[must_use]
pub fn presentation_for(kind: NavigationKind, form: FormFactor) -> Presentation {
    use FormFactor as F;
    use NavigationKind as K;
    use Presentation as P;
    match (kind, form) {
        (K::Single, _) => P::Single,
        (K::Stack, _) => P::Stack,
        (K::Tabs, F::Desktop | F::Tv) => P::TopTabs,
        (K::Tabs, F::Tablet | F::Phone) => P::BottomTabs,
        (K::Tabs, F::Watch) => P::Pages,
        (K::Split, F::Desktop | F::Tablet) => P::SidebarSplit,
        (K::Split, F::Phone | F::Watch) => P::Stack,
        (K::Split, F::Tv) => P::TopTabs,
    }
}

impl ZmlDocument {
    /// The screen order navigation uses: `navigation.screens`, or every
    /// screen in declaration order when that list is empty.
    #[must_use]
    pub fn screen_order(&self) -> Vec<&str> {
        match self.navigation.as_ref().filter(|n| !n.screens.is_empty()) {
            Some(nav) => nav.screens.iter().map(String::as_str).collect(),
            None => self
                .screens
                .iter()
                .flatten()
                .map(|s| s.id.as_str())
                .collect(),
        }
    }

    /// Looks up a screen by id.
    #[must_use]
    pub fn screen(&self, id: &str) -> Option<&ZmlScreen> {
        self.screens.iter().flatten().find(|s| s.id == id)
    }
}

/// Checks `screens` and `navigation` when a document loads.
///
/// # Errors
///
/// [`ZmlErrorKind::InvalidScreen`] when one of these holds:
/// - a screen id is malformed or duplicated;
/// - `navigation` exists but there are no screens;
/// - the order names an unknown screen or lists one twice;
/// - `initial` is not in the order;
/// - a `split` has fewer than two screens.
pub fn validate_screens(doc: &ZmlDocument) -> ZmlResult<()> {
    validate_navigate_targets(doc)?;
    let err = |msg: String| Err(ZmlError::new(ZmlErrorKind::InvalidScreen, msg));
    let screens = doc.screens.as_deref().unwrap_or_default();
    let mut ids = HashSet::new();
    for screen in screens {
        if !is_valid_node_id(&screen.id) {
            return err(format!(
                "screen id `{}` must start with a letter and use letters, digits, `-` or `_`",
                screen.id
            ));
        }
        if !ids.insert(screen.id.as_str()) {
            return err(format!("screen `{}` is declared twice", screen.id));
        }
    }
    let Some(nav) = doc.navigation.as_ref() else {
        return Ok(());
    };
    if screens.is_empty() {
        return err("`navigation` needs at least one `[[screens]]` entry".to_owned());
    }
    let order = doc.screen_order();
    let mut seen = HashSet::new();
    for id in &order {
        if !ids.contains(id) {
            return err(format!(
                "navigation lists screen `{id}`, which is not declared"
            ));
        }
        if !seen.insert(*id) {
            return err(format!("navigation lists screen `{id}` twice"));
        }
    }
    if let Some(initial) = nav.initial.as_deref()
        && !order.contains(&initial)
    {
        return err(format!(
            "navigation starts at `{initial}`, which is not in its screen list"
        ));
    }
    if nav.kind == NavigationKind::Split && order.len() < 2 {
        return err(
            "a `split` navigation needs a list screen and at least one detail screen".to_owned(),
        );
    }
    Ok(())
}

/// Every `navigate` in an event handler must name a declared screen.
fn validate_navigate_targets(doc: &ZmlDocument) -> ZmlResult<()> {
    fn walk(node: &ZmlNode, doc: &ZmlDocument) -> ZmlResult<()> {
        for h in node.event_handlers.iter().flatten() {
            if let Some(screen) = h.navigate.as_deref()
                && doc.screen(screen).is_none()
            {
                return Err(ZmlError::new(
                    ZmlErrorKind::InvalidScreen,
                    format!(
                        "the `{}` handler on `{}` navigates to `{screen}`, which is not a declared screen",
                        h.event_type, node.component_type
                    ),
                ));
            }
        }
        node.children
            .iter()
            .flatten()
            .try_for_each(|c| walk(c, doc))
    }
    walk(&doc.root, doc)?;
    for screen in doc.screens.iter().flatten() {
        walk(&screen.root, doc)?;
    }
    for pattern in doc.patterns.iter().flatten() {
        walk(&pattern.root, doc)?;
    }
    for overlay in doc.overlays.iter().flatten() {
        walk(&overlay.content, doc)?;
    }
    Ok(())
}

/// Converts an editor multi-window document into screens, losing nothing.
///
/// The editor stores extra windows as `Window` children of the root (named
/// by a `name` or legacy `_window_name` prop, or flagged `_is_window`). This
/// returns a copy where:
/// - the root keeps its own props and its non-window children, becoming the
///   `main` screen's content;
/// - each extra window becomes a screen whose root *is* that `Window` node,
///   with every prop and child kept, presented as its own window on desktop;
/// - navigation is `single`, starting at `main`, which is today's behavior:
///   the main window first, the others opened by the app.
///
/// The shell root left behind is an empty `Window` that keeps the original
/// root's id and props. Returns `None` when the document has no extra
/// windows or already declares screens.
#[must_use]
pub fn windows_to_screens(doc: &ZmlDocument) -> Option<ZmlDocument> {
    if doc.screens.as_ref().is_some_and(|s| !s.is_empty()) {
        return None;
    }
    let children = doc.root.children.as_deref().unwrap_or_default();
    let is_window = |n: &ZmlNode| {
        n.component_type == "Window"
            || n.props
                .iter()
                .flatten()
                .any(|p| p.name == "_is_window" && p.value == ZmlValue::Bool(true))
    };
    if !children.iter().any(is_window) {
        return None;
    }
    let mut out = doc.clone();
    let mut main_content = doc.root.clone();
    main_content.children = Some(children.iter().filter(|c| !is_window(c)).cloned().collect());
    if main_content.children.as_ref().is_some_and(Vec::is_empty) {
        main_content.children = None;
    }
    // The shell keeps the root's identity; the main screen gets the content.
    // Its root is a copy of the old root, so the copy loses the id to keep
    // ids unique across the root and screens.
    main_content.id = None;
    let mut used: HashSet<String> = HashSet::new();
    let mut screen_id = |wanted: &str| {
        let base = slug(wanted);
        let id = (1u32..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|c| !used.contains(c))
            .unwrap_or(base);
        used.insert(id.clone());
        id
    };
    let mut screens = vec![ZmlScreen {
        id: screen_id("main"),
        title: doc.window_title.clone(),
        icon: None,
        desktop: DesktopPresentation::Inline,
        root: main_content,
    }];
    for (n, window) in children.iter().filter(|c| is_window(c)).enumerate() {
        let name = window
            .props
            .iter()
            .flatten()
            .find_map(|p| match (&*p.name, &p.value) {
                ("name" | "_window_name", ZmlValue::String(s)) => Some(s.clone()),
                _ => None,
            });
        let fallback = format!("window-{}", n + 1);
        screens.push(ZmlScreen {
            id: screen_id(name.as_deref().unwrap_or(&fallback)),
            title: name,
            icon: None,
            desktop: DesktopPresentation::Window,
            root: window.clone(),
        });
    }
    out.root.children = None;
    out.screens = Some(screens);
    out.navigation = Some(ZmlNavigation {
        kind: NavigationKind::Single,
        screens: Vec::new(),
        initial: Some("main".to_owned()),
    });
    Some(out)
}

/// A screen id from a window name: lowercase, letters and digits, `-`
/// between words, letter first.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    match out.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => out.chars().take(48).collect(),
        Some(_) => format!("screen-{}", out.chars().take(40).collect::<String>()),
        None => "screen".to_owned(),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::resolve::resolve;
    use crate::targets::TargetCatalog;
    use crate::zml::{ZmlErrorKind, ZmlProp};

    const APP: &str = r#"
zml_version = "1"

[root]
component_type = "Window"
id = "shell"

[navigation]
kind = "tabs"
screens = ["inbox", "search", "settings"]
initial = "inbox"

[[screens]]
id = "inbox"
title = "Inbox"
icon = "icons/mail.svg"

[screens.root]
component_type = "VStack"
id = "inbox-root"

[[screens.root.children]]
component_type = "Label"
id = "inbox-title"

[[screens.root.children.props]]
name = "text"
type = "String"
value = "Inbox"

[[screens]]
id = "search"
title = "Search"

[screens.root]
component_type = "VStack"
id = "search-root"

[[screens]]
id = "settings"
title = "Settings"
desktop = "window"

[screens.root]
component_type = "VStack"
id = "settings-root"
"#;

    fn app() -> ZmlDocument {
        ZmlDocument::from_toml(APP).expect("valid app")
    }

    fn target(id: &str) -> crate::targets::TargetProfile {
        TargetCatalog::builtin().target(id).expect("target").clone()
    }

    fn rejects(edit: impl Fn(&str) -> String) -> ZmlErrorKind {
        ZmlDocument::from_toml(&edit(APP))
            .expect_err("invalid")
            .kind()
    }

    #[test]
    fn presentation_table() {
        use FormFactor as F;
        use NavigationKind as K;
        use Presentation as P;
        let rows = [
            (
                K::Tabs,
                [
                    P::TopTabs,
                    P::BottomTabs,
                    P::BottomTabs,
                    P::Pages,
                    P::TopTabs,
                ],
            ),
            (
                K::Split,
                [
                    P::SidebarSplit,
                    P::SidebarSplit,
                    P::Stack,
                    P::Stack,
                    P::TopTabs,
                ],
            ),
            (K::Stack, [P::Stack; 5]),
            (K::Single, [P::Single; 5]),
        ];
        let forms = [F::Desktop, F::Tablet, F::Phone, F::Watch, F::Tv];
        for (kind, want) in rows {
            for (form, p) in forms.iter().zip(want) {
                assert_eq!(presentation_for(kind, *form), p, "{kind:?} on {form:?}");
            }
        }
    }

    #[test]
    fn each_target_gets_its_idiom() {
        let d = app();
        let nav = |t: &str| {
            resolve(&d, &target(t))
                .expect("resolves")
                .navigation
                .expect("nav")
        };

        let mac = nav("macos");
        assert_eq!(mac.presentation, Presentation::TopTabs);
        assert_eq!(mac.screens, ["inbox", "search"]);
        assert_eq!(mac.windows, ["settings"], "promoted to a window on desktop");

        let phone = nav("iphone");
        assert_eq!(phone.presentation, Presentation::BottomTabs);
        assert_eq!(phone.screens, ["inbox", "search", "settings"]);
        assert!(phone.windows.is_empty());

        assert_eq!(nav("apple-watch").presentation, Presentation::Pages);
        assert_eq!(nav("android-tv").presentation, Presentation::TopTabs);
        assert_eq!(nav("ipad").initial, "inbox");
    }

    #[test]
    fn the_initial_screen_is_never_promoted_to_a_window() {
        let d =
            ZmlDocument::from_toml(&APP.replace("initial = \"inbox\"", "initial = \"settings\""))
                .expect("valid");
        let mac = resolve(&d, &target("macos")).unwrap().navigation.unwrap();
        assert!(mac.screens.contains(&"settings".to_owned()));
        assert!(mac.windows.is_empty());
    }

    #[test]
    fn navigation_resolves_cleanly_for_gpui_and_native_targets() {
        // GPUI generates navigation (todo-v10 10.3.13), so there is nothing
        // to warn about; native backends will read `Resolved::navigation`.
        for t in ["macos", "iphone", "apple-watch"] {
            let r = resolve(&app(), &target(t)).unwrap();
            assert!(r.diagnostics.is_empty(), "{t}: {:?}", r.diagnostics);
            assert!(r.navigation.is_some());
        }
    }

    #[test]
    fn load_time_validation() {
        assert_eq!(
            rejects(|s| s.replace(
                "screens = [\"inbox\", \"search\", \"settings\"]",
                "screens = [\"inbox\", \"nope\"]"
            )),
            ZmlErrorKind::InvalidScreen
        );
        assert_eq!(
            rejects(|s| s.replace(
                "screens = [\"inbox\", \"search\", \"settings\"]",
                "screens = [\"inbox\", \"inbox\"]"
            )),
            ZmlErrorKind::InvalidScreen
        );
        assert_eq!(
            rejects(|s| s.replace("initial = \"inbox\"", "initial = \"ghost\"")),
            ZmlErrorKind::InvalidScreen
        );
        assert_eq!(
            rejects(|s| s.replace("id = \"search\"\n", "id = \"inbox\"\n")),
            ZmlErrorKind::InvalidScreen
        );
        assert_eq!(
            rejects(|s| s.replace("id = \"search\"\n", "id = \"9search\"\n")),
            ZmlErrorKind::InvalidScreen
        );
        assert_eq!(
            rejects(|s| s.replace(
                "kind = \"tabs\"\nscreens = [\"inbox\", \"search\", \"settings\"]",
                "kind = \"split\"\nscreens = [\"inbox\"]"
            )),
            ZmlErrorKind::InvalidScreen,
            "a split needs two panes"
        );
        let no_screens = "zml_version = \"1\"\n[root]\ncomponent_type = \"Window\"\n[navigation]\nkind = \"tabs\"\n";
        assert_eq!(
            ZmlDocument::from_toml(no_screens)
                .expect_err("no screens")
                .kind(),
            ZmlErrorKind::InvalidScreen
        );
    }

    #[test]
    fn root_and_screens_share_one_id_namespace() {
        assert_eq!(
            rejects(|s| s.replace("id = \"search-root\"", "id = \"inbox-title\"")),
            ZmlErrorKind::DuplicateNodeId
        );
    }

    #[test]
    fn variants_reach_nodes_inside_screens() {
        let d = ZmlDocument::from_toml(&format!(
            "{APP}\n[[variants]]\nid = \"watch\"\nwhen = {{ form = [\"watch\"] }}\n[[variants.overrides]]\nnode = \"inbox-title\"\n[[variants.overrides.props]]\nname = \"text\"\ntype = \"String\"\nvalue = \"Mail\"\n"
        ))
        .expect("valid");
        let r = resolve(&d, &target("apple-watch")).unwrap();
        let title = r
            .doc
            .screen("inbox")
            .unwrap()
            .root
            .children
            .as_ref()
            .unwrap()[0]
            .clone();
        assert_eq!(
            title.props.unwrap()[0],
            ZmlProp::new("text", ZmlValue::String("Mail".into())).unwrap()
        );
        let screen = &r.ir.screens[0];
        assert_eq!(screen.id, "inbox");
        assert_eq!(screen.root.children.len(), 1);
    }

    #[test]
    fn capability_checks_walk_screens() {
        let d = ZmlDocument::from_toml(&APP.replace(
            "[screens.root]\ncomponent_type = \"VStack\"\nid = \"search-root\"",
            "[screens.root]\ncomponent_type = \"HexViewer\"\nid = \"search-root\"",
        ))
        .expect("valid");
        let r = resolve(&d, &target("apple-watch")).unwrap();
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.component_type == "HexViewer")
        );
    }

    #[test]
    fn round_trips() {
        let d = app();
        assert_eq!(ZmlDocument::from_toml(&d.to_toml().unwrap()).unwrap(), d);
        assert_eq!(ZmlDocument::from_json(&d.to_json().unwrap()).unwrap(), d);
    }

    /// An editor multi-window document, the shape `canvas_model_to_zml` writes.
    const MULTI_WINDOW: &str = r#"
zml_version = "1"
window_title = "Main"

[root]
component_type = "Window"
id = "window-1"

[[root.props]]
name = "gap"
type = "Number"
value = 8.0

[[root.children]]
component_type = "Button"
id = "button-1"

[[root.children.props]]
name = "label"
type = "String"
value = "Open settings"

[[root.children]]
component_type = "Window"
id = "window-2"

[[root.children.props]]
name = "name"
type = "String"
value = "Settings"

[[root.children.props]]
name = "width"
type = "Number"
value = 480.0

[[root.children.children]]
component_type = "Toggle"
id = "toggle-1"

[[root.children]]
component_type = "Window"
id = "window-3"

[[root.children.props]]
name = "name"
type = "String"
value = "Settings"
"#;

    #[test]
    fn multi_window_documents_migrate_without_loss() {
        let before = ZmlDocument::from_toml(MULTI_WINDOW).expect("valid");
        let after = windows_to_screens(&before).expect("has extra windows");

        // Still a valid document, and stable through a save.
        let reloaded = ZmlDocument::from_toml(&after.to_toml().unwrap()).expect("loads");
        assert_eq!(reloaded, after);

        // The shell keeps the root's identity and props; content moved out.
        assert_eq!(after.root.id.as_deref(), Some("window-1"));
        assert_eq!(after.root.props, before.root.props);
        assert!(after.root.children.is_none());

        let screens = after.screens.as_ref().unwrap();
        let ids: Vec<_> = screens.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            ["main", "settings", "settings-2"],
            "same names stay distinct"
        );

        // The main screen holds exactly the non-window content.
        let main = &screens[0];
        assert_eq!(main.title.as_deref(), Some("Main"));
        assert_eq!(main.desktop, DesktopPresentation::Inline);
        let kids = before.root.children.as_ref().unwrap();
        assert_eq!(main.root.children.as_deref().unwrap(), &kids[..1]);
        assert_eq!(main.root.props, before.root.props);

        // Each window becomes a screen whose root is that Window, untouched.
        assert_eq!(screens[1].root, kids[1]);
        assert_eq!(screens[2].root, kids[2]);
        assert_eq!(screens[1].title.as_deref(), Some("Settings"));
        assert!(
            screens[1..]
                .iter()
                .all(|s| s.desktop == DesktopPresentation::Window)
        );

        // Today's behavior: the main window first, the others opened by the app.
        let nav = after.navigation.as_ref().unwrap();
        assert_eq!(nav.kind, NavigationKind::Single);
        assert_eq!(nav.initial.as_deref(), Some("main"));
        let mac = resolve(&after, &target("macos"))
            .unwrap()
            .navigation
            .unwrap();
        assert_eq!(mac.screens, ["main"]);
        assert_eq!(mac.windows, ["settings", "settings-2"]);
    }

    #[test]
    fn migration_is_a_no_op_where_it_does_not_apply() {
        assert!(windows_to_screens(&app()).is_none(), "already has screens");
        let single = ZmlDocument::from_toml("zml_version = \"1\"\n[root]\ncomponent_type = \"Window\"\n[[root.children]]\ncomponent_type = \"Button\"\n").unwrap();
        assert!(windows_to_screens(&single).is_none(), "no extra windows");
    }
}
