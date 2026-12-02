//! The semantic UI tree that native codegen backends read (todo-v10 10.1.2).
//!
//! ZML is authored in GPUI's vocabulary. The GPUI backend emits from the ZML
//! document itself, because its props map one-to-one onto GPUI builders. The
//! SwiftUI and Compose backends need something else: what each node *is* (a
//! vertical stack, a text field, a toggle), with editor bookkeeping removed
//! and pattern references already expanded. [`UiIr`] is that tree.
//!
//! Lowering ([`UiIr::lower`]) is total. Every node becomes an [`IrNode`]:
//! - A known palette type maps to a [`CoreKind`], a kit type, or a platform
//!   type.
//! - Anything else becomes [`ComponentKind::Custom`].
//!
//! Whether a backend can *emit* a kind is a separate question, answered by
//! [`crate::resolve::support`].

use crate::zml::{
    PROP_PATTERN_ID, ZmlBinding, ZmlDocument, ZmlError, ZmlErrorKind, ZmlEventHandler, ZmlNode,
    ZmlResult, ZmlValue,
};

/// Editor-only grid placement props, the one `_`-prefixed pair with layout
/// meaning.
const GRID_ROW_PROP: &str = "_grid_row";
const GRID_COL_PROP: &str = "_grid_col";

/// Axis of a [`CoreKind::Stack`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    /// Children top to bottom.
    Vertical,
    /// Children leading to trailing.
    Horizontal,
}

/// A portable component every backend has a natural equivalent for: tier 0
/// in `docs/multi-platform-plan.md` §4.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoreKind {
    /// A linear stack (`VStack`, `HStack`).
    Stack(Axis),
    /// A generic box whose direction is set by props (`Div`, `Flex`,
    /// `Panel`, `Card`, `Sidebar`).
    Container,
    /// A two-dimensional grid.
    Grid,
    /// Children layered on top of each other at explicit points (`Absolute`).
    Layered,
    /// Flexible empty space.
    Spacer,
    /// A thin separator line.
    Divider,
    /// Static text (`Label`, `Text`).
    Text,
    /// An image or icon (`Image`, `SvgIcon`, `Icon`).
    Image,
    /// A pressable control (`Button`, `IconButton`, `FavoriteButton`).
    Button,
    /// An on/off control (`Toggle`, `Checkbox`, `Switch`).
    Toggle,
    /// Single-line text entry (`TextInput`, `TextField`, `Password`,
    /// `NumberInput`).
    TextField,
    /// A continuous value control.
    Slider,
    /// A choice among options (`Select`, `RadioGroup`, `SegmentedControl`).
    Picker,
    /// A progress indicator (`ProgressBar`, `Spinner`).
    Progress,
    /// A row in a list.
    ListItem,
    /// One subtree rendered per item of a collection.
    Repeat,
    /// A scrolling region.
    Scroll,
}

/// What an [`IrNode`] is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    /// Portable (tier 0).
    Core(CoreKind),
    /// A GPUI Kit or `zoid_gpui` component with no portable equivalent
    /// (tier 1), named by its ZML type.
    Kit(String),
    /// A platform-specific surface (tier 2) such as `Window`, `Tray`,
    /// `MenuBar` or `Terminal`.
    Platform(String),
    /// A type the palette does not know, usually the user's own component.
    Custom(String),
}

impl ComponentKind {
    /// Classifies a ZML `component_type` from the capability table
    /// ([`crate::capabilities`]).
    #[must_use]
    pub fn classify(component_type: &str) -> Self {
        crate::capabilities::classify(component_type)
    }

    /// The tier number from the plan: 0 core, 1 kit, 2 platform. Custom
    /// components are user code and report `None`.
    #[must_use]
    pub fn tier(&self) -> Option<u8> {
        match self {
            Self::Core(_) => Some(0),
            Self::Kit(_) => Some(1),
            Self::Platform(_) => Some(2),
            Self::Custom(_) => None,
        }
    }
}

/// A prop that survives lowering. Editor-only (`_`-prefixed) props do not.
#[derive(Clone, Debug, PartialEq)]
pub struct IrProp {
    /// Prop name.
    pub name: String,
    /// Typed value, unchanged from ZML.
    pub value: ZmlValue,
}

/// An event a node reacts to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IrEvent {
    /// Event name, such as `click` or `change`.
    pub event: String,
    /// Portable action dispatched to the app's Rust core.
    pub action: Option<String>,
    /// Inline GPUI closure source. Only the GPUI backend can use it; the
    /// resolver reports it on any other backend.
    pub handler_code: Option<String>,
    /// Overlay to open.
    pub open_overlay: Option<String>,
    /// Overlay to close.
    pub close_overlay: Option<String>,
    /// Screen to navigate to.
    pub navigate: Option<String>,
}

impl From<&ZmlEventHandler> for IrEvent {
    fn from(h: &ZmlEventHandler) -> Self {
        Self {
            event: h.event_type.clone(),
            action: h.action_id.clone(),
            handler_code: h.handler_code.clone(),
            open_overlay: h.open_overlay.clone(),
            close_overlay: h.close_overlay.clone(),
            navigate: h.navigate.clone(),
        }
    }
}

/// One node of the semantic tree.
#[derive(Clone, Debug, PartialEq)]
pub struct IrNode {
    /// The stable ZML id, when the document has one.
    pub id: Option<String>,
    /// The original ZML type name, kept for diagnostics and for backends
    /// that special-case a kit type.
    pub component_type: String,
    /// What the node is.
    pub kind: ComponentKind,
    /// Props, editor-only ones removed (and, on a `Repeat`, `pattern_id`).
    pub props: Vec<IrProp>,
    /// Event handlers.
    pub events: Vec<IrEvent>,
    /// Grid cell `(row, col)` when the parent is a grid.
    pub grid_cell: Option<(u32, u32)>,
    /// Slot this node fills, if any.
    pub slot_name: Option<String>,
    /// Children. For a `Repeat`, exactly one: the per-item template, whether
    /// it was written inline or referenced by `pattern_id`.
    pub children: Vec<IrNode>,
}

impl IrNode {
    /// Looks up a prop by name.
    #[must_use]
    pub fn prop(&self, name: &str) -> Option<&ZmlValue> {
        self.props.iter().find(|p| p.name == name).map(|p| &p.value)
    }

    /// Depth-first iterator over this node and its descendants.
    pub fn walk(&self) -> impl Iterator<Item = &IrNode> {
        let mut stack = vec![self];
        std::iter::from_fn(move || {
            let node = stack.pop()?;
            stack.extend(node.children.iter().rev());
            Some(node)
        })
    }
}

/// A modal or drawer, lowered.
#[derive(Clone, Debug, PartialEq)]
pub struct IrOverlay {
    /// Overlay id, referenced by `open_overlay` / `close_overlay`.
    pub id: String,
    /// `Modal` or `Drawer`.
    pub kind: String,
    /// Overlay props.
    pub props: Vec<IrProp>,
    /// Content.
    pub content: IrNode,
}

/// A screen, lowered (task 10.3.2).
#[derive(Clone, Debug, PartialEq)]
pub struct IrScreen {
    /// Screen id.
    pub id: String,
    /// Title for tabs, sidebars and navigation bars.
    pub title: Option<String>,
    /// Tab icon.
    pub icon: Option<String>,
    /// Content.
    pub root: IrNode,
}

/// The lowered document.
#[derive(Clone, Debug, PartialEq)]
pub struct UiIr {
    /// The window or screen title, if the document sets one.
    pub title: Option<String>,
    /// Root of the main tree.
    pub root: IrNode,
    /// Overlays.
    pub overlays: Vec<IrOverlay>,
    /// Screens, in declaration order.
    pub screens: Vec<IrScreen>,
    /// Data bindings, unchanged from ZML: they already are the typed
    /// contract with the app's Rust core.
    pub bindings: Vec<ZmlBinding>,
}

impl UiIr {
    /// Lowers a validated ZML document.
    ///
    /// # Errors
    ///
    /// [`ZmlErrorKind::UnknownPatternId`] if a `Repeat` references a pattern
    /// the document does not define. Load-time validation already rejects
    /// that, so this only fires for a document built in memory.
    /// [`ZmlErrorKind::PatternTooDeep`] past [`crate::zml::MAX_PATTERN_DEPTH`].
    pub fn lower(doc: &ZmlDocument) -> ZmlResult<Self> {
        let overlays = doc
            .overlays
            .iter()
            .flatten()
            .map(|o| {
                Ok(IrOverlay {
                    id: o.id.clone(),
                    kind: o.kind.clone(),
                    props: lower_props(o.props.as_deref(), false),
                    content: lower_node(doc, &o.content, 0)?,
                })
            })
            .collect::<ZmlResult<_>>()?;
        let screens = doc
            .screens
            .iter()
            .flatten()
            .map(|s| {
                Ok(IrScreen {
                    id: s.id.clone(),
                    title: s.title.clone(),
                    icon: s.icon.clone(),
                    root: lower_node(doc, &s.root, 0)?,
                })
            })
            .collect::<ZmlResult<_>>()?;
        Ok(Self {
            title: doc.window_title.clone(),
            root: lower_node(doc, &doc.root, 0)?,
            overlays,
            screens,
            bindings: doc.bindings.clone().unwrap_or_default(),
        })
    }
}

fn lower_props(props: Option<&[crate::zml::ZmlProp]>, is_repeat: bool) -> Vec<IrProp> {
    props
        .unwrap_or_default()
        .iter()
        .filter(|p| !(p.name.starts_with('_') || is_repeat && p.name == PROP_PATTERN_ID))
        .map(|p| IrProp {
            name: p.name.clone(),
            value: p.value.clone(),
        })
        .collect()
}

fn grid_cell(node: &ZmlNode) -> Option<(u32, u32)> {
    let coord = |name: &str| {
        node.props
            .iter()
            .flatten()
            .find(|p| p.name == name)
            .and_then(|p| match p.value {
                ZmlValue::Number(v)
                    if v.is_finite()
                        && v >= 0.0
                        && v.fract() == 0.0
                        && v <= f64::from(u32::MAX) =>
                {
                    // Checked integral and in range just above.
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    Some(v as u32)
                }
                _ => None,
            })
    };
    Some((coord(GRID_ROW_PROP)?, coord(GRID_COL_PROP)?))
}

fn lower_node(doc: &ZmlDocument, node: &ZmlNode, depth: usize) -> ZmlResult<IrNode> {
    if depth > crate::zml::MAX_PATTERN_DEPTH {
        return Err(ZmlError::new(
            ZmlErrorKind::PatternTooDeep,
            format!(
                "node tree deeper than {} levels",
                crate::zml::MAX_PATTERN_DEPTH
            ),
        ));
    }
    let is_repeat = crate::zml::is_repeat(node);
    let mut children = node
        .children
        .iter()
        .flatten()
        .map(|c| lower_node(doc, c, depth + 1))
        .collect::<ZmlResult<Vec<_>>>()?;
    if is_repeat
        && children.is_empty()
        && let Some(pattern_id) = crate::zml::string_prop(node, PROP_PATTERN_ID)
    {
        let pattern = doc.pattern(pattern_id).ok_or_else(|| {
            ZmlError::new(
                ZmlErrorKind::UnknownPatternId,
                format!("Repeat references undefined pattern `{pattern_id}`"),
            )
        })?;
        children.push(lower_node(doc, &pattern.root, depth + 1)?);
    }
    Ok(IrNode {
        id: node.id.clone(),
        component_type: node.component_type.clone(),
        kind: ComponentKind::classify(&node.component_type),
        props: lower_props(node.props.as_deref(), is_repeat),
        events: node
            .event_handlers
            .iter()
            .flatten()
            .map(IrEvent::from)
            .collect(),
        grid_cell: grid_cell(node),
        slot_name: node.slot_name.clone(),
        children,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::zml::{ZmlPattern, ZmlProp};

    fn prop(name: &str, value: ZmlValue) -> ZmlProp {
        ZmlProp::new(name, value).expect("valid prop")
    }

    fn node(t: &str, props: Vec<ZmlProp>, children: Vec<ZmlNode>) -> ZmlNode {
        ZmlNode {
            component_type: t.to_owned(),
            props: (!props.is_empty()).then_some(props),
            children: (!children.is_empty()).then_some(children),
            ..ZmlNode::default()
        }
    }

    #[test]
    fn classification_covers_the_tiers() {
        assert_eq!(
            ComponentKind::classify("VStack"),
            ComponentKind::Core(CoreKind::Stack(Axis::Vertical))
        );
        assert_eq!(
            ComponentKind::classify("Password"),
            ComponentKind::Core(CoreKind::TextField)
        );
        assert_eq!(ComponentKind::classify("HexViewer").tier(), Some(1));
        assert_eq!(ComponentKind::classify("Terminal").tier(), Some(2));
        assert_eq!(
            ComponentKind::classify("my_app::Gauge"),
            ComponentKind::Custom("my_app::Gauge".to_owned())
        );
    }

    #[test]
    fn editor_props_are_dropped_and_grid_cells_typed() {
        let doc = ZmlDocument {
            root: node(
                "Grid",
                vec![],
                vec![node(
                    "Button",
                    vec![
                        prop("label", ZmlValue::String("Go".into())),
                        prop("_node_id", ZmlValue::Number(7.0)),
                        prop("_display_name", ZmlValue::String("x".into())),
                        prop("_grid_row", ZmlValue::Number(1.0)),
                        prop("_grid_col", ZmlValue::Number(2.0)),
                    ],
                    vec![],
                )],
            ),
            ..ZmlDocument::default()
        };
        let ir = UiIr::lower(&doc).expect("lowers");
        let button = &ir.root.children[0];
        assert_eq!(button.kind, ComponentKind::Core(CoreKind::Button));
        assert_eq!(button.props.len(), 1);
        assert_eq!(button.prop("label"), Some(&ZmlValue::String("Go".into())));
        assert_eq!(button.grid_cell, Some((1, 2)));
    }

    #[test]
    fn pattern_repeat_is_expanded_inline() {
        let doc = ZmlDocument {
            root: node(
                "VStack",
                vec![],
                vec![node(
                    "Repeat",
                    vec![
                        prop("item_binding", ZmlValue::String("rows".into())),
                        prop("pattern_id", ZmlValue::String("row".into())),
                    ],
                    vec![],
                )],
            ),
            patterns: Some(vec![ZmlPattern {
                id: "row".into(),
                name: "Row".into(),
                root: node(
                    "Label",
                    vec![prop("text", ZmlValue::String("hi".into()))],
                    vec![],
                ),
                ..ZmlPattern::default()
            }]),
            ..ZmlDocument::default()
        };
        let ir = UiIr::lower(&doc).expect("lowers");
        let repeat = &ir.root.children[0];
        assert_eq!(repeat.kind, ComponentKind::Core(CoreKind::Repeat));
        assert!(repeat.prop("pattern_id").is_none());
        assert_eq!(
            repeat.prop("item_binding"),
            Some(&ZmlValue::String("rows".into()))
        );
        assert_eq!(repeat.children.len(), 1);
        assert_eq!(repeat.children[0].kind, ComponentKind::Core(CoreKind::Text));
    }

    #[test]
    fn unknown_pattern_in_memory_doc_is_an_error() {
        let doc = ZmlDocument {
            root: node(
                "Repeat",
                vec![prop("pattern_id", ZmlValue::String("ghost".into()))],
                vec![],
            ),
            ..ZmlDocument::default()
        };
        assert_eq!(
            UiIr::lower(&doc).expect_err("unknown").kind(),
            ZmlErrorKind::UnknownPatternId
        );
    }

    #[test]
    fn ids_events_and_walk_order() {
        let mut button = node("Button", vec![], vec![]);
        button.id = Some("ok".into());
        button.event_handlers = Some(vec![ZmlEventHandler {
            event_type: "click".into(),
            action_id: Some("submit".into()),
            handler_code: None,
            handler_params: None,
            open_overlay: None,
            close_overlay: None,
            navigate: None,
        }]);
        let doc = ZmlDocument {
            root: node(
                "VStack",
                vec![],
                vec![node("Label", vec![], vec![]), button],
            ),
            ..ZmlDocument::default()
        };
        let ir = UiIr::lower(&doc).expect("lowers");
        let order: Vec<_> = ir.root.walk().map(|n| n.component_type.as_str()).collect();
        assert_eq!(order, ["VStack", "Label", "Button"]);
        let ok = ir
            .root
            .walk()
            .find(|n| n.id.as_deref() == Some("ok"))
            .unwrap();
        assert_eq!(ok.events[0].action.as_deref(), Some("submit"));
    }
}
