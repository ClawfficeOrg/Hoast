//! Per-target layout variants (todo-v10 10.3.1).
//!
//! One document describes the base layout. A `[[variants]]` entry says how it
//! differs on targets its `when` selector matches:
//!
//! ```toml
//! [[variants]]
//! id   = "phone"
//! when = { form = ["phone"] }
//!
//!   [[variants.overrides]]          # 1. props: set or replace props
//!   node = "content"
//!   [[variants.overrides.props]]
//!   name  = "direction"
//!   type  = "String"
//!   value = "column"
//!
//!   [[variants.overrides]]          # 2. hide: drop the node and its subtree
//!   node = "sidebar"
//!   hide = true
//!
//!   [[variants.overrides]]          # 3. swap: replace the subtree
//!   node         = "primary-nav"
//!   with_pattern = "bottom-tab-bar" # or an inline `[variants.overrides.with]` node
//!
//! [[variants]]
//! id   = "watch"
//! when = { form = ["watch"] }
//! root = "watch-root"               # 4. fork: a separate tree, from `patterns`
//! ```
//!
//! [`crate::resolve`] applies the matching variants. This module defines the
//! types and the checks that run when a document loads.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::targets::{FormFactor, Input, Platform};
use crate::zml::document::ZmlDocument;
use crate::zml::error::{ZmlError, ZmlErrorKind, ZmlResult};
use crate::zml::node::ZmlNode;
use crate::zml::node_id::is_valid_node_id;
use crate::zml::prop::ZmlProp;

/// Device orientation, for a `when` selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// Taller than wide.
    Portrait,
    /// Wider than tall.
    Landscape,
}

/// Which targets a variant applies to. Every field that is set must match.
/// A list matches when any of its entries does.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VariantWhen {
    /// Form factors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub form: Vec<FormFactor>,
    /// Platforms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platform: Vec<Platform>,
    /// Input methods; matches when the target supports any of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input: Vec<Input>,
    /// Minimum viewport width, inclusive, in logical units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f32>,
    /// Maximum viewport width, exclusive, in logical units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f32>,
    /// Viewport orientation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
}

/// How specific a selector is. Variants apply in ascending order, so a
/// more specific variant overrides a broader one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Specificity {
    /// Selects by form factor or input method.
    Form,
    /// Selects by platform.
    Platform,
    /// Selects by viewport: width or orientation.
    Device,
}

impl VariantWhen {
    /// Whether no field is set, which would make the variant apply everywhere.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.form.is_empty()
            && self.platform.is_empty()
            && self.input.is_empty()
            && self.min_width.is_none()
            && self.max_width.is_none()
            && self.orientation.is_none()
    }

    /// Whether any field needs the viewport to evaluate.
    #[must_use]
    pub fn needs_viewport(&self) -> bool {
        self.min_width.is_some() || self.max_width.is_some() || self.orientation.is_some()
    }

    /// Whether some viewport satisfies the viewport parts of both selectors
    /// at once: their width ranges intersect and their orientations do not
    /// contradict. Form, platform and input are not compared.
    #[must_use]
    pub fn can_overlap(&self, other: &Self) -> bool {
        let lo = self
            .min_width
            .unwrap_or(0.0)
            .max(other.min_width.unwrap_or(0.0));
        let hi = self
            .max_width
            .unwrap_or(f32::INFINITY)
            .min(other.max_width.unwrap_or(f32::INFINITY));
        let orientation_ok = match (self.orientation, other.orientation) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        lo < hi && orientation_ok
    }

    /// The most specific kind of field this selector uses.
    #[must_use]
    pub fn specificity(&self) -> Specificity {
        if self.needs_viewport() {
            Specificity::Device
        } else if !self.platform.is_empty() {
            Specificity::Platform
        } else {
            Specificity::Form
        }
    }
}

/// One change a variant makes to a node.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VariantOverride {
    /// The target node's id (`ZmlNode::id`).
    pub node: String,
    /// Props to set, replacing a prop of the same name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<ZmlProp>,
    /// Remove the node and its subtree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide: bool,
    /// Replace the node with this pattern's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_pattern: Option<String>,
    /// Replace the node with this subtree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<ZmlNode>,
}

/// What an override does, once validated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideKind {
    /// Sets props.
    Props,
    /// Removes the node.
    Hide,
    /// Replaces the node.
    Swap,
}

impl VariantOverride {
    /// The single operation this override performs, or `None` when it names
    /// zero or several.
    #[must_use]
    pub fn kind(&self) -> Option<OverrideKind> {
        let ops = [
            (!self.props.is_empty()).then_some(OverrideKind::Props),
            self.hide.then_some(OverrideKind::Hide),
            (self.with_pattern.is_some() || self.with.is_some()).then_some(OverrideKind::Swap),
        ];
        let mut set = ops.into_iter().flatten();
        let first = set.next()?;
        let both_swaps = self.with_pattern.is_some() && self.with.is_some();
        (set.next().is_none() && !both_swaps).then_some(first)
    }
}

/// A per-target variant of the document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ZmlVariant {
    /// Unique id, such as `phone`.
    pub id: String,
    /// Which targets it applies to. Must not be empty.
    pub when: VariantWhen,
    /// Fork: replace the whole root with this pattern's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Changes to individual nodes, applied after any fork.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<VariantOverride>,
}

/// Checks the `variants` table when a document loads.
///
/// # Errors
///
/// [`ZmlErrorKind::InvalidVariant`] when one of these holds:
/// - a variant id is malformed or duplicated;
/// - a `when` is empty, or has a width bound that is not finite and
///   positive, or `min_width >= max_width`;
/// - an override names a malformed node id, or performs zero or several
///   operations;
/// - a fork names no pattern, or a pattern the document does not define.
///
/// An override whose node exists nowhere (in the root or in any pattern a
/// fork or swap could bring in) is also rejected, so a typo fails at load
/// rather than silently doing nothing.
pub fn validate_variants(doc: &ZmlDocument) -> ZmlResult<()> {
    let Some(variants) = doc.variants.as_ref() else {
        return Ok(());
    };
    let err = |msg: String| Err(ZmlError::new(ZmlErrorKind::InvalidVariant, msg));
    let mut known_ids: HashSet<&str> = HashSet::new();
    collect_ids(&doc.root, &mut known_ids);
    for screen in doc.screens.iter().flatten() {
        collect_ids(&screen.root, &mut known_ids);
    }
    for pattern in doc.patterns.iter().flatten() {
        collect_ids(&pattern.root, &mut known_ids);
    }
    for variant in variants {
        for o in &variant.overrides {
            if let Some(with) = &o.with {
                collect_ids(with, &mut known_ids);
            }
        }
    }
    let mut seen = HashSet::new();
    for variant in variants {
        let id = variant.id.as_str();
        if !is_valid_node_id(id) {
            return err(format!(
                "variant id `{id}` must start with a letter and use letters, digits, `-` or `_`"
            ));
        }
        if !seen.insert(id) {
            return err(format!("variant `{id}` is declared twice"));
        }
        let when = &variant.when;
        if when.is_empty() {
            return err(format!(
                "variant `{id}` has an empty `when`, so it would apply everywhere; edit the base layout instead"
            ));
        }
        let bad_width = |w: Option<f32>| w.is_some_and(|w| !w.is_finite() || w <= 0.0);
        if bad_width(when.min_width) || bad_width(when.max_width) {
            return err(format!(
                "variant `{id}`: widths must be finite and positive"
            ));
        }
        if let (Some(min), Some(max)) = (when.min_width, when.max_width)
            && min >= max
        {
            return err(format!("variant `{id}`: min_width must be below max_width"));
        }
        if let Some(root) = &variant.root
            && doc.pattern(root).is_none()
        {
            return err(format!(
                "variant `{id}` forks to pattern `{root}`, which the document does not define"
            ));
        }
        if variant.root.is_none() && variant.overrides.is_empty() {
            return err(format!("variant `{id}` changes nothing"));
        }
        for o in &variant.overrides {
            if !is_valid_node_id(&o.node) {
                return err(format!(
                    "variant `{id}` targets malformed node id `{}`",
                    o.node
                ));
            }
            if o.kind().is_none() {
                return err(format!(
                    "variant `{id}`, node `{}`: an override does exactly one of props, hide, \
                     with_pattern or with",
                    o.node
                ));
            }
            if let Some(p) = &o.with_pattern
                && doc.pattern(p).is_none()
            {
                return err(format!(
                    "variant `{id}`, node `{}`: pattern `{p}` is not defined",
                    o.node
                ));
            }
            if !known_ids.contains(o.node.as_str()) {
                return err(format!(
                    "variant `{id}` targets node `{}`, which no tree in the document contains",
                    o.node
                ));
            }
        }
    }
    Ok(())
}

fn collect_ids<'a>(node: &'a ZmlNode, out: &mut HashSet<&'a str>) {
    if let Some(id) = node.id.as_deref() {
        out.insert(id);
    }
    for child in node.children.iter().flatten() {
        collect_ids(child, out);
    }
}
