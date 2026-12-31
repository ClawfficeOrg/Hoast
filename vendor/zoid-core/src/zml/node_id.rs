//! Stable, author-facing node ids (todo-v10 task 10.1.1).
//!
//! A node `id` names a node independently of its position in the tree, so a
//! per-platform variant, an override, or a design comment can say "this
//! node" and keep meaning it after siblings are inserted or the subtree
//! moves. It is distinct from the editor's numeric `_node_id` prop, which
//! tracks session identity for selection and undo and is never shown.
//!
//! Ids are unique within one tree *scope*: the document root, each pattern
//! root, each overlay's content, and each slot's default content. A pattern
//! is a template, so its ids live in the pattern's own namespace.

use std::collections::HashSet;

use crate::zml::document::ZmlDocument;
use crate::zml::error::{ZmlError, ZmlErrorKind, ZmlResult};
use crate::zml::node::ZmlNode;

/// Maximum length of a node id, in bytes.
pub const MAX_NODE_ID_LEN: usize = 64;

/// Returns `true` if `id` is a well-formed node id.
///
/// The rules are an ASCII letter first, then letters, digits, `-` or `_`, with
/// at most [`MAX_NODE_ID_LEN`] bytes in total. A leading letter keeps ids
/// mappable to identifiers in every backend's language.
#[must_use]
pub fn is_valid_node_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    id.len() <= MAX_NODE_ID_LEN
        && first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Suggests a fresh id for a node of `component_type`, unique against `taken`.
///
/// The form is `<kebab-type>-<n>`, using the smallest `n >= 1` that is free, for
/// example `button-1` or `text-input-2`. The result is deterministic for a
/// given `taken` set, so documents that gain ids in the same order get the
/// same ids.
#[must_use]
pub fn suggest_node_id(component_type: &str, taken: &HashSet<String>) -> String {
    let base = kebab_base(component_type);
    (1u64..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| base.clone())
}

/// Lower-kebab form of a component type, falling back to `node` when nothing
/// usable remains (for example a type made only of punctuation).
fn kebab_base(component_type: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in component_type.chars() {
        if c.is_ascii_uppercase() {
            // A word boundary is lower→upper (`TextInput`), not digit→upper
            // (`3D` stays one word).
            if prev_lower {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
            prev_lower = false;
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_lower = c.is_ascii_lowercase();
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
            prev_lower = false;
        }
    }
    let trimmed = out.trim_matches('-');
    let base = if trimmed.is_empty() { "node" } else { trimmed };
    // An id must start with a letter, and must leave room for `-<n>`.
    let mut base = if base.starts_with(|c: char| c.is_ascii_alphabetic()) {
        base.to_owned()
    } else {
        format!("node-{base}")
    };
    base.truncate(MAX_NODE_ID_LEN - 21);
    base.trim_end_matches('-').to_owned()
}

/// Calls `f` with every tree scope in `doc`, each as its top-level nodes.
///
/// The document root and every screen root (task 10.3.2) form one scope:
/// they are one app's live UI, and a variant targets nodes in any of them by
/// id, so an id must be unambiguous across all of them.
fn for_each_scope(
    doc: &ZmlDocument,
    mut f: impl FnMut(&str, Vec<&ZmlNode>) -> ZmlResult<()>,
) -> ZmlResult<()> {
    let live: Vec<&ZmlNode> = std::iter::once(&doc.root)
        .chain(doc.screens.iter().flatten().map(|s| &s.root))
        .collect();
    f("the root and screens", live)?;
    for pattern in doc.patterns.iter().flatten() {
        f(&format!("pattern `{}`", pattern.id), vec![&pattern.root])?;
    }
    for overlay in doc.overlays.iter().flatten() {
        f(&format!("overlay `{}`", overlay.id), vec![&overlay.content])?;
    }
    for slot in doc.slots.iter().flatten() {
        if let Some(content) = slot.default_content.as_deref() {
            f(&format!("slot `{}`", slot.name), content.iter().collect())?;
        }
    }
    Ok(())
}

/// Mutable counterpart of [`for_each_scope`].
fn for_each_scope_mut(doc: &mut ZmlDocument, mut f: impl FnMut(Vec<&mut ZmlNode>)) {
    f(std::iter::once(&mut doc.root)
        .chain(doc.screens.iter_mut().flatten().map(|s| &mut s.root))
        .collect());
    for pattern in doc.patterns.iter_mut().flatten() {
        f(vec![&mut pattern.root]);
    }
    for overlay in doc.overlays.iter_mut().flatten() {
        f(vec![&mut overlay.content]);
    }
    for slot in doc.slots.iter_mut().flatten() {
        if let Some(content) = slot.default_content.as_mut() {
            f(content.iter_mut().collect());
        }
    }
}

fn walk_scope<'a>(
    nodes: Vec<&'a ZmlNode>,
    f: &mut impl FnMut(&'a ZmlNode) -> ZmlResult<()>,
) -> ZmlResult<()> {
    for node in nodes {
        f(node)?;
        walk(node.children.as_deref().unwrap_or_default(), f)?;
    }
    Ok(())
}

fn walk_scope_mut(nodes: &mut [&mut ZmlNode], f: &mut impl FnMut(&mut ZmlNode)) {
    for node in nodes.iter_mut() {
        f(node);
        if let Some(children) = node.children.as_mut() {
            walk_mut(children, f);
        }
    }
}

fn walk<'a>(
    nodes: &'a [ZmlNode],
    f: &mut impl FnMut(&'a ZmlNode) -> ZmlResult<()>,
) -> ZmlResult<()> {
    for node in nodes {
        f(node)?;
        walk(node.children.as_deref().unwrap_or_default(), f)?;
    }
    Ok(())
}

fn walk_mut(nodes: &mut [ZmlNode], f: &mut impl FnMut(&mut ZmlNode)) {
    for node in nodes {
        f(node);
        if let Some(children) = node.children.as_mut() {
            walk_mut(children, f);
        }
    }
}

/// Checks that every node id is well formed and unique within its scope.
///
/// # Errors
///
/// - [`ZmlErrorKind::InvalidNodeId`] for an id that fails [`is_valid_node_id`].
/// - [`ZmlErrorKind::DuplicateNodeId`] for an id used twice in one scope.
///
/// Either message names the id and the scope.
pub fn validate_node_ids(doc: &ZmlDocument) -> ZmlResult<()> {
    for_each_scope(doc, |scope, nodes| {
        let mut seen: HashSet<&str> = HashSet::new();
        walk_scope(nodes, &mut |node| {
            let Some(id) = node.id.as_deref() else {
                return Ok(());
            };
            if !is_valid_node_id(id) {
                return Err(ZmlError::new(
                    ZmlErrorKind::InvalidNodeId,
                    format!(
                        "node id `{id}` in {scope} must start with a letter and use only \
                         letters, digits, `-` or `_` (at most {MAX_NODE_ID_LEN} bytes)"
                    ),
                ));
            }
            if !seen.insert(id) {
                return Err(ZmlError::new(
                    ZmlErrorKind::DuplicateNodeId,
                    format!("node id `{id}` is used more than once in {scope}"),
                ));
            }
            Ok(())
        })
    })
}

/// Gives every node in every scope an id, keeping the ids it already has.
///
/// Ids already present win. Missing ids are filled in tree order with
/// [`suggest_node_id`]. A malformed or duplicate id is replaced, the later
/// duplicate in tree order losing, so the result always passes
/// [`validate_node_ids`]. Returns the number of nodes whose id was set or
/// replaced.
pub fn assign_missing_node_ids(doc: &mut ZmlDocument) -> usize {
    let mut changed = 0;
    for_each_scope_mut(doc, |mut nodes| {
        // First pass: claim the ids that are already good, earliest first.
        let mut taken: HashSet<String> = HashSet::new();
        walk_scope_mut(&mut nodes, &mut |node| {
            if let Some(id) = node.id.as_deref()
                && (!is_valid_node_id(id) || !taken.insert(id.to_owned()))
            {
                node.id = None;
            }
        });
        // Second pass: name everything left over.
        walk_scope_mut(&mut nodes, &mut |node| {
            if node.id.is_none() {
                let id = suggest_node_id(&node.component_type, &taken);
                taken.insert(id.clone());
                node.id = Some(id);
                changed += 1;
            }
        });
    });
    changed
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::zml::pattern::ZmlPattern;

    fn node(component_type: &str, id: Option<&str>, children: Vec<ZmlNode>) -> ZmlNode {
        ZmlNode {
            component_type: component_type.to_owned(),
            id: id.map(str::to_owned),
            children: if children.is_empty() {
                None
            } else {
                Some(children)
            },
            ..ZmlNode::default()
        }
    }

    fn doc(root: ZmlNode) -> ZmlDocument {
        ZmlDocument {
            root,
            ..ZmlDocument::default()
        }
    }

    #[test]
    fn id_charset_rules() {
        for good in [
            "a",
            "sidebar",
            "nav-bar",
            "row_2",
            "B1",
            &"x".repeat(MAX_NODE_ID_LEN),
        ] {
            assert!(is_valid_node_id(good), "{good:?} should be valid");
        }
        for bad in [
            "",
            "1abc",
            "-a",
            "_a",
            "a b",
            "a.b",
            "é",
            &"x".repeat(MAX_NODE_ID_LEN + 1),
        ] {
            assert!(!is_valid_node_id(bad), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn suggestions_are_kebab_and_skip_taken() {
        let mut taken = HashSet::new();
        assert_eq!(suggest_node_id("Button", &taken), "button-1");
        taken.insert("button-1".to_owned());
        assert_eq!(suggest_node_id("Button", &taken), "button-2");
        assert_eq!(suggest_node_id("TextInput", &taken), "text-input-1");
        assert_eq!(suggest_node_id("VStack", &taken), "vstack-1");
        assert_eq!(suggest_node_id("HStack", &taken), "hstack-1");
        assert_eq!(
            suggest_node_id("my_crate::Widget", &taken),
            "my-crate-widget-1"
        );
        assert_eq!(suggest_node_id("3D", &taken), "node-3d-1");
        assert_eq!(suggest_node_id("::", &taken), "node-1");
        let long = suggest_node_id(&"A".repeat(200), &taken);
        assert!(is_valid_node_id(&long), "{long}");
    }

    #[test]
    fn validation_accepts_unique_and_absent_ids() {
        let d = doc(node(
            "Window",
            Some("main"),
            vec![
                node("Button", Some("ok"), vec![]),
                node("Button", None, vec![]),
            ],
        ));
        validate_node_ids(&d).expect("valid");
    }

    #[test]
    fn validation_rejects_duplicates_within_a_scope() {
        let d = doc(node(
            "Window",
            None,
            vec![
                node("Card", None, vec![node("Button", Some("ok"), vec![])]),
                node("Button", Some("ok"), vec![]),
            ],
        ));
        let err = validate_node_ids(&d).expect_err("duplicate");
        assert_eq!(err.kind(), ZmlErrorKind::DuplicateNodeId);
        assert!(err.to_string().contains("`ok`"), "{err}");
    }

    #[test]
    fn validation_rejects_malformed_ids() {
        let d = doc(node("Window", Some("9lives"), vec![]));
        assert_eq!(
            validate_node_ids(&d).expect_err("bad").kind(),
            ZmlErrorKind::InvalidNodeId
        );
    }

    #[test]
    fn scopes_are_separate_namespaces() {
        let mut d = doc(node(
            "Window",
            None,
            vec![node("HStack", Some("row"), vec![])],
        ));
        d.patterns = Some(vec![ZmlPattern {
            id: "p".to_owned(),
            name: "P".to_owned(),
            root: node("HStack", Some("row"), vec![]),
            ..ZmlPattern::default()
        }]);
        validate_node_ids(&d).expect("same id in root and pattern is fine");
    }

    #[test]
    fn assignment_fills_gaps_keeps_existing_and_fixes_duplicates() {
        let mut d = doc(node(
            "Window",
            None,
            vec![
                node("Button", Some("button-1"), vec![]),
                node("Button", None, vec![]),
                node("Button", Some("button-1"), vec![]),
                node("Text", Some("not valid"), vec![]),
            ],
        ));
        let changed = assign_missing_node_ids(&mut d);
        validate_node_ids(&d).expect("valid after assignment");
        let ids: Vec<_> = std::iter::once(&d.root)
            .chain(d.root.children.as_deref().unwrap())
            .map(|n| n.id.clone().unwrap())
            .collect();
        assert_eq!(
            ids,
            ["window-1", "button-1", "button-2", "button-3", "text-1"]
        );
        assert_eq!(
            changed, 4,
            "window, the unnamed button, the duplicate, the bad text id"
        );
        assert_eq!(assign_missing_node_ids(&mut d), 0, "idempotent");
    }
}
