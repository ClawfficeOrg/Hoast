//! Declared actions: the portable event contract (todo-v10 10.1.6).
//!
//! An `[[actions]]` entry names something the app does: save, select a row,
//! sign out. It also names the typed values the action carries. Event handlers
//! reference it with `action_id`.
//!
//! Together with `[[bindings]]` (state flowing in), actions (intent flowing
//! out) form the boundary between a ZML UI and the app's Rust core:
//! - The GPUI backend emits the action types and an `AppActions` trait the
//!   host view implements.
//! - Native backends will call the same trait through FFI.
//!
//! Inline `handler_code` closures stay GPUI-only.
//!
//! ```toml
//! [[actions]]
//! name = "SelectRow"
//! description = "The user picked a row."
//!
//! [[actions.params]]
//! name = "id"
//! value_type = "u32"
//! ```
//!
//! The table is optional. A document without one keeps its old meaning: an
//! `action_id` names an action type the host defines itself. Once a document
//! declares actions, every `action_id` it uses must be declared.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::zml::document::ZmlDocument;
use crate::zml::error::{ZmlError, ZmlErrorKind, ZmlResult};
use crate::zml::node::ZmlNode;

/// Maximum length of an action or parameter name, in bytes.
pub const MAX_ACTION_NAME_LEN: usize = 64;

/// A typed value an action carries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZmlActionParam {
    /// Field name, a Rust identifier such as `id`.
    pub name: String,
    /// Rust type, such as `u32` or `SharedString`.
    pub value_type: String,
}

/// One declared action.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZmlAction {
    /// Type name, such as `SelectRow`. Event handlers name it in `action_id`.
    pub name: String,
    /// What the action means, copied into the generated docs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Values the action carries. Handlers fill them through
    /// `handler_params`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ZmlActionParam>,
}

impl ZmlAction {
    /// The `AppActions` method this action calls: `SelectRow` → `select_row`.
    #[must_use]
    pub fn method_name(&self) -> String {
        to_snake_case(&self.name)
    }
}

/// `SelectRow` → `select_row`, `HTTPGet` → `http_get`, `Save2` → `save2`.
#[must_use]
pub fn to_snake_case(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let prev = i.checked_sub(1).map(|j| chars[j]);
            let next = chars.get(i + 1).copied();
            let boundary = prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(|p| p.is_ascii_uppercase())
                    && next.is_some_and(|n| n.is_ascii_lowercase()));
            if boundary && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A Rust identifier usable as a type or field name: letter or `_` first,
/// then letters, digits or `_`, and not a lone `_`.
fn is_rust_ident(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && s != "_"
        && s.len() <= MAX_ACTION_NAME_LEN
}

/// Validates the `actions` table and every `action_id` that refers to it.
///
/// # Errors
///
/// - [`ZmlErrorKind::InvalidActionName`]: an action or parameter name is not
///   an identifier, a parameter type is empty, or two actions map to the same
///   `AppActions` method.
/// - [`ZmlErrorKind::DuplicateActionName`]: two actions, or two parameters of
///   one action, share a name.
/// - [`ZmlErrorKind::UnknownActionId`]: the table exists and a handler names
///   an action it does not declare.
pub fn validate_actions(doc: &ZmlDocument) -> ZmlResult<()> {
    let Some(actions) = doc.actions.as_ref() else {
        return Ok(());
    };
    let invalid = |msg: String| ZmlError::new(ZmlErrorKind::InvalidActionName, msg);
    let duplicate = |msg: String| ZmlError::new(ZmlErrorKind::DuplicateActionName, msg);
    let mut names = HashSet::new();
    let mut methods = HashSet::new();
    for action in actions {
        if !is_rust_ident(&action.name) {
            return Err(invalid(format!(
                "action name `{}` must be a Rust identifier (at most {MAX_ACTION_NAME_LEN} bytes)",
                action.name
            )));
        }
        if !names.insert(action.name.as_str()) {
            return Err(duplicate(format!(
                "action `{}` is declared twice",
                action.name
            )));
        }
        if !methods.insert(action.method_name()) {
            return Err(invalid(format!(
                "action `{}` maps to method `{}`, which another action already uses",
                action.name,
                action.method_name()
            )));
        }
        let mut params = HashSet::new();
        for param in &action.params {
            if !is_rust_ident(&param.name) {
                return Err(invalid(format!(
                    "parameter `{}` of action `{}` must be a Rust identifier",
                    param.name, action.name
                )));
            }
            if param.value_type.trim().is_empty() {
                return Err(invalid(format!(
                    "parameter `{}` of action `{}` has no value_type",
                    param.name, action.name
                )));
            }
            if !params.insert(param.name.as_str()) {
                return Err(duplicate(format!(
                    "action `{}` declares parameter `{}` twice",
                    action.name, param.name
                )));
            }
        }
    }
    let check = |node: &ZmlNode| -> ZmlResult<()> { check_references(node, &names) };
    check(&doc.root)?;
    for pattern in doc.patterns.iter().flatten() {
        check(&pattern.root)?;
    }
    for overlay in doc.overlays.iter().flatten() {
        check(&overlay.content)?;
    }
    for slot in doc.slots.iter().flatten() {
        for node in slot.default_content.iter().flatten() {
            check(node)?;
        }
    }
    Ok(())
}

fn check_references(node: &ZmlNode, declared: &HashSet<&str>) -> ZmlResult<()> {
    for handler in node.event_handlers.iter().flatten() {
        if let Some(action) = handler.action_id.as_deref()
            && !declared.contains(action)
        {
            return Err(ZmlError::new(
                ZmlErrorKind::UnknownActionId,
                format!(
                    "the `{}` handler on `{}` dispatches `{action}`, which `[[actions]]` does not declare",
                    handler.event_type, node.component_type
                ),
            ));
        }
    }
    node.children
        .iter()
        .flatten()
        .try_for_each(|c| check_references(c, declared))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::zml::ZmlEventHandler;

    fn action(name: &str, params: &[(&str, &str)]) -> ZmlAction {
        ZmlAction {
            name: name.into(),
            description: None,
            params: params
                .iter()
                .map(|(n, t)| ZmlActionParam {
                    name: (*n).into(),
                    value_type: (*t).into(),
                })
                .collect(),
        }
    }

    fn doc_with(actions: Vec<ZmlAction>, dispatches: &[&str]) -> ZmlDocument {
        let children = dispatches
            .iter()
            .map(|a| ZmlNode {
                component_type: "Button".into(),
                event_handlers: Some(vec![ZmlEventHandler {
                    event_type: "click".into(),
                    action_id: Some((*a).into()),
                    handler_code: None,
                    handler_params: None,
                    open_overlay: None,
                    close_overlay: None,
                    navigate: None,
                }]),
                ..ZmlNode::default()
            })
            .collect();
        ZmlDocument {
            root: ZmlNode {
                component_type: "Window".into(),
                children: Some(children),
                ..ZmlNode::default()
            },
            actions: Some(actions),
            ..ZmlDocument::default()
        }
    }

    #[test]
    fn snake_case_names() {
        for (input, want) in [
            ("Save", "save"),
            ("SelectRow", "select_row"),
            ("HTTPGet", "http_get"),
            ("Save2", "save2"),
            ("OpenV2Dialog", "open_v2_dialog"),
            ("already_snake", "already_snake"),
        ] {
            assert_eq!(to_snake_case(input), want, "{input}");
        }
    }

    #[test]
    fn declared_actions_validate() {
        validate_actions(&doc_with(
            vec![action("Save", &[]), action("SelectRow", &[("id", "u32")])],
            &["Save", "SelectRow"],
        ))
        .expect("valid");
    }

    #[test]
    fn undeclared_dispatch_is_rejected_once_a_table_exists() {
        let err = validate_actions(&doc_with(vec![action("Save", &[])], &["Delete"]))
            .expect_err("Delete is undeclared");
        assert_eq!(err.kind(), ZmlErrorKind::UnknownActionId);
        let mut legacy = doc_with(vec![], &["Delete"]);
        legacy.actions = None;
        validate_actions(&legacy).expect("no table: old meaning, host-defined action");
    }

    #[test]
    fn bad_names_duplicates_and_method_clashes() {
        let kind = |actions| {
            validate_actions(&doc_with(actions, &[]))
                .expect_err("invalid")
                .kind()
        };
        assert_eq!(
            kind(vec![action("1Bad", &[])]),
            ZmlErrorKind::InvalidActionName
        );
        assert_eq!(
            kind(vec![action("Save", &[]), action("Save", &[])]),
            ZmlErrorKind::DuplicateActionName
        );
        assert_eq!(
            kind(vec![action("SaveAs", &[]), action("Save_As", &[])]),
            ZmlErrorKind::InvalidActionName
        );
        assert_eq!(
            kind(vec![action("A", &[("x", "u8"), ("x", "u8")])]),
            ZmlErrorKind::DuplicateActionName
        );
        assert_eq!(
            kind(vec![action("A", &[("x", " ")])]),
            ZmlErrorKind::InvalidActionName
        );
    }

    #[test]
    fn toml_round_trip() {
        let d = doc_with(vec![action("SelectRow", &[("id", "u32")])], &["SelectRow"]);
        let text = d.to_toml().expect("serializes");
        assert!(text.contains("[[actions]]"), "{text}");
        assert_eq!(ZmlDocument::from_toml(&text).expect("parses"), d);
    }
}
