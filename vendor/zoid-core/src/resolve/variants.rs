//! Applying `[[variants]]` for one target (todo-v10 10.3.1).
//!
//! Matching variants apply in cascade order:
//! 1. form factor or input selectors;
//! 2. platform selectors;
//! 3. viewport selectors (width, orientation);
//!
//! and in document order within a level. A more specific variant therefore
//! overrides a broader one. Two variants at the *same* level that disagree
//! about the same node are an error, because neither the author nor the
//! resolver can say which should win.

use std::collections::HashMap;

use crate::targets::TargetProfile;
use crate::zml::variant::{Orientation, OverrideKind, Specificity, VariantOverride, ZmlVariant};
use crate::zml::{ZmlDocument, ZmlError, ZmlErrorKind, ZmlNode, ZmlResult, ZmlValue};

/// The size a layout is being resolved for, in logical units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Viewport {
    /// `Landscape` when wider than tall, otherwise `Portrait`.
    #[must_use]
    pub fn orientation(self) -> Orientation {
        if self.width > self.height {
            Orientation::Landscape
        } else {
            Orientation::Portrait
        }
    }
}

/// What applying the variants did, besides changing the document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VariantReport {
    /// Variants applied, in application order.
    pub applied: Vec<String>,
    /// Variants that match the target but select on the viewport, which was
    /// not given. They are left for runtime breakpoints (task 10.3.11).
    pub deferred: Vec<String>,
    /// Overrides skipped because an earlier variant had already removed or
    /// replaced their node, as `(variant, node)`.
    pub skipped: Vec<(String, String)>,
}

enum Match {
    No,
    Yes,
    NeedsViewport,
}

fn matches(variant: &ZmlVariant, target: &TargetProfile, viewport: Option<Viewport>) -> Match {
    let w = &variant.when;
    let static_ok = (w.form.is_empty() || w.form.contains(&target.form))
        && (w.platform.is_empty() || w.platform.contains(&target.platform))
        && (w.input.is_empty() || w.input.iter().any(|i| target.input.contains(i)));
    if !static_ok {
        return Match::No;
    }
    if !w.needs_viewport() {
        return Match::Yes;
    }
    let Some(vp) = viewport else {
        return Match::NeedsViewport;
    };
    let width_ok = w.min_width.is_none_or(|min| vp.width >= min)
        && w.max_width.is_none_or(|max| vp.width < max);
    let orientation_ok = w.orientation.is_none_or(|o| o == vp.orientation());
    if width_ok && orientation_ok {
        Match::Yes
    } else {
        Match::No
    }
}

/// What a variant decided for one node, kept to detect same-level conflicts.
struct Claim<'a> {
    level: Specificity,
    variant: &'a str,
    /// `None` for a structural change (hide or swap), which conflicts with
    /// any other structural change at the same level.
    value: Option<&'a ZmlValue>,
}

fn conflict(node: &str, what: &str, a: &str, b: &str) -> ZmlError {
    ZmlError::new(
        ZmlErrorKind::ConflictingVariants,
        format!(
            "variants `{a}` and `{b}` both change {what} of node `{node}` at the same \
             specificity; make one more specific or merge them"
        ),
    )
}

/// Detects same-level disagreements among `active` (sorted by level) and
/// returns the winning fork, if any, as `(level, variant id, pattern id)`.
fn check_conflicts<'a>(
    active: &[&'a ZmlVariant],
) -> ZmlResult<Option<(Specificity, &'a str, &'a str)>> {
    let mut fork: Option<(Specificity, &str, &str)> = None;
    let mut claims: HashMap<(&str, Option<&str>), Claim<'_>> = HashMap::new();
    for variant in active {
        let level = variant.when.specificity();
        if let Some(root) = variant.root.as_deref() {
            if let Some((l, other, other_root)) = fork
                && l == level
                && other_root != root
            {
                return Err(conflict("root", "the fork", other, &variant.id));
            }
            fork = Some((level, &variant.id, root));
        }
        for o in &variant.overrides {
            match o.kind() {
                Some(OverrideKind::Props) => {
                    for p in &o.props {
                        let k = (o.node.as_str(), Some(p.name.as_str()));
                        if let Some(prev) = claims.get(&k)
                            && prev.level == level
                            && prev.variant != variant.id
                            && prev.value != Some(&p.value)
                        {
                            return Err(conflict(
                                &o.node,
                                &format!("prop `{}`", p.name),
                                prev.variant,
                                &variant.id,
                            ));
                        }
                        claims.insert(
                            k,
                            Claim {
                                level,
                                variant: &variant.id,
                                value: Some(&p.value),
                            },
                        );
                    }
                }
                Some(OverrideKind::Hide | OverrideKind::Swap) => {
                    let k = (o.node.as_str(), None);
                    if let Some(prev) = claims.get(&k)
                        && prev.level == level
                        && prev.variant != variant.id
                    {
                        return Err(conflict(
                            &o.node,
                            "the structure",
                            prev.variant,
                            &variant.id,
                        ));
                    }
                    claims.insert(
                        k,
                        Claim {
                            level,
                            variant: &variant.id,
                            value: None,
                        },
                    );
                }
                None => {
                    return Err(ZmlError::new(
                        ZmlErrorKind::InvalidVariant,
                        format!(
                            "variant `{}`, node `{}`: malformed override",
                            variant.id, o.node
                        ),
                    ));
                }
            }
        }
    }
    Ok(fork)
}

/// Applies the variants of `doc` that match `target` (and `viewport`, when
/// given).
///
/// Afterwards `doc.variants` holds only the *deferred* variants: those that
/// match the target but select on a viewport that was not given. Their
/// form/platform/input fields are cleared, since the target already
/// satisfies them, which leaves width and orientation for the backend to
/// test at runtime (task 10.3.11). With no deferred variants the table is
/// `None`.
///
/// # Errors
///
/// - [`ZmlErrorKind::ConflictingVariants`] when two variants at the same
///   level fork to different roots, or set one prop of one node to different
///   values, or both hide or swap one node. For deferred variants, "the same
///   level" means any two whose width ranges and orientations can hold at
///   once.
/// - [`ZmlErrorKind::DuplicateNodeId`] when a swap brings in a subtree whose
///   ids collide with nodes already in the tree.
/// - [`ZmlErrorKind::InvalidVariant`] when an override would remove or
///   replace the root node, or a referenced pattern is missing (only possible
///   for a document built in memory, since loading validates both).
pub fn apply_variants(
    doc: &mut ZmlDocument,
    target: &TargetProfile,
    viewport: Option<Viewport>,
) -> ZmlResult<VariantReport> {
    let Some(variants) = doc.variants.take() else {
        return Ok(VariantReport::default());
    };
    let mut report = VariantReport::default();
    let mut active: Vec<&ZmlVariant> = Vec::new();
    let mut deferred: Vec<&ZmlVariant> = Vec::new();
    for variant in &variants {
        match matches(variant, target, viewport) {
            Match::Yes => active.push(variant),
            Match::NeedsViewport => {
                report.deferred.push(variant.id.clone());
                deferred.push(variant);
            }
            Match::No => {}
        }
    }
    // Stable: equal levels keep document order.
    active.sort_by_key(|v| v.when.specificity());

    let fork = check_conflicts(&active)?;
    // Deferred variants become runtime breakpoints: any two that can be
    // active at the same viewport must agree, exactly as two applied ones at
    // the same level must.
    for (n, a) in deferred.iter().enumerate() {
        for b in &deferred[n + 1..] {
            if a.when.can_overlap(&b.when) {
                check_conflicts(&[*a, *b])?;
            }
        }
    }

    // ── apply ────────────────────────────────────────────────────────────────
    if let Some((_, _, root)) = fork {
        let pattern = doc.pattern(root).ok_or_else(|| {
            ZmlError::new(
                ZmlErrorKind::InvalidVariant,
                format!("fork pattern `{root}` is not defined"),
            )
        })?;
        doc.root = pattern.root.clone();
    }
    for variant in &active {
        for o in &variant.overrides {
            if !apply_override(doc, &variant.id, o)? {
                report.skipped.push((variant.id.clone(), o.node.clone()));
            }
        }
        report.applied.push(variant.id.clone());
    }
    crate::zml::node_id::validate_node_ids(doc).map_err(|e| {
        ZmlError::new(
            e.kind(),
            format!("after applying variants {:?}: {e}", report.applied),
        )
    })?;
    doc.variants = (!deferred.is_empty()).then(|| {
        deferred
            .iter()
            .map(|v| {
                let mut runtime = (*v).clone();
                runtime.when.form.clear();
                runtime.when.platform.clear();
                runtime.when.input.clear();
                runtime
            })
            .collect()
    });
    Ok(report)
}

/// Applies one override. Returns `false` when its node is not in the tree.
fn apply_override(doc: &mut ZmlDocument, variant: &str, o: &VariantOverride) -> ZmlResult<bool> {
    let replacement = match (&o.with_pattern, &o.with) {
        (Some(p), _) => Some(
            doc.pattern(p)
                .ok_or_else(|| {
                    ZmlError::new(
                        ZmlErrorKind::InvalidVariant,
                        format!("pattern `{p}` is not defined"),
                    )
                })?
                .root
                .clone(),
        ),
        (None, Some(with)) => Some(with.clone()),
        (None, None) => None,
    };
    // The document root and each screen root are tree roots: they take props
    // but cannot be removed or replaced, since nothing holds them as a child.
    let roots =
        std::iter::once(&mut doc.root).chain(doc.screens.iter_mut().flatten().map(|s| &mut s.root));
    for root in roots {
        if root.id.as_deref() == Some(o.node.as_str()) {
            return match o.kind() {
                Some(OverrideKind::Props) => {
                    set_props(root, o);
                    Ok(true)
                }
                _ => Err(ZmlError::new(
                    ZmlErrorKind::InvalidVariant,
                    format!(
                        "variant `{variant}` would remove or replace the root node `{}`; fork \
                         with `root` instead (or vary the screen's content)",
                        o.node
                    ),
                )),
            };
        }
        if edit_child(root, o, replacement.as_ref()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn set_props(node: &mut ZmlNode, o: &VariantOverride) {
    let props = node.props.get_or_insert_with(Vec::new);
    for p in &o.props {
        match props.iter_mut().find(|q| q.name == p.name) {
            Some(existing) => existing.value = p.value.clone(),
            None => props.push(p.clone()),
        }
    }
}

/// Finds `o.node` below `parent` and edits it. Returns whether it was found.
fn edit_child(parent: &mut ZmlNode, o: &VariantOverride, replacement: Option<&ZmlNode>) -> bool {
    let Some(children) = parent.children.as_mut() else {
        return false;
    };
    if let Some(i) = children
        .iter()
        .position(|c| c.id.as_deref() == Some(o.node.as_str()))
    {
        match o.kind() {
            Some(OverrideKind::Props) => set_props(&mut children[i], o),
            Some(OverrideKind::Hide) => {
                children.remove(i);
                if children.is_empty() {
                    parent.children = None;
                }
            }
            Some(OverrideKind::Swap) => {
                if let Some(new) = replacement {
                    let mut new = new.clone();
                    // Keep the swapped node addressable by the same id, so a
                    // more specific variant can still target it.
                    if new.id.is_none() {
                        new.id = Some(o.node.clone());
                    }
                    children[i] = new;
                }
            }
            None => {}
        }
        return true;
    }
    children.iter_mut().any(|c| edit_child(c, o, replacement))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::resolve::{Severity, resolve, resolve_with_viewport};
    use crate::targets::TargetCatalog;

    fn target(id: &str) -> TargetProfile {
        TargetCatalog::builtin()
            .target(id)
            .expect("built-in target")
            .clone()
    }

    /// A sidebar + content layout: the shape every per-platform demo starts from.
    const BASE: &str = r#"
zml_version = "1"

[root]
component_type = "HStack"
id = "shell"

[[root.children]]
component_type = "VStack"
id = "sidebar"

[[root.children]]
component_type = "VStack"
id = "content"

[[root.children.props]]
name = "gap"
type = "Number"
value = 16.0

[[root.children.children]]
component_type = "Label"
id = "title"

[[root.children.children.props]]
name = "text"
type = "String"
value = "Inbox"

[[patterns]]
id = "tab-bar"
name = "Tab bar"

[patterns.root]
component_type = "HStack"
id = "tabs"

[[patterns]]
id = "watch-root"
name = "Watch root"

[patterns.root]
component_type = "VStack"
id = "watch"

[[patterns.root.children]]
component_type = "Label"
id = "title"
"#;

    fn doc(variants: &str) -> ZmlDocument {
        ZmlDocument::from_toml(&format!("{BASE}\n{variants}")).expect("valid document")
    }

    fn ids(node: &ZmlNode) -> Vec<String> {
        let mut out = vec![node.id.clone().unwrap_or_default()];
        for c in node.children.iter().flatten() {
            out.extend(ids(c));
        }
        out
    }

    fn find<'a>(node: &'a ZmlNode, id: &str) -> Option<&'a ZmlNode> {
        if node.id.as_deref() == Some(id) {
            return Some(node);
        }
        node.children.iter().flatten().find_map(|c| find(c, id))
    }

    fn prop<'a>(node: &'a ZmlNode, name: &str) -> Option<&'a ZmlValue> {
        node.props
            .iter()
            .flatten()
            .find(|p| p.name == name)
            .map(|p| &p.value)
    }

    const PHONE: &str = r#"
[[variants]]
id = "phone"
when = { form = ["phone"] }

[[variants.overrides]]
node = "sidebar"
hide = true

[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 8.0
"#;

    #[test]
    fn no_variants_means_no_change() {
        let d = doc("");
        let r = resolve(&d, &target("iphone")).expect("resolves");
        assert_eq!(r.doc, d);
        assert!(r.variants.applied.is_empty());
    }

    #[test]
    fn props_and_hide_apply_only_where_matched() {
        let d = doc(PHONE);
        let phone = resolve(&d, &target("iphone")).expect("resolves").doc;
        assert_eq!(ids(&phone.root), ["shell", "content", "title"]);
        assert_eq!(
            prop(find(&phone.root, "content").unwrap(), "gap"),
            Some(&ZmlValue::Number(8.0))
        );
        assert!(phone.variants.is_none(), "applied variants are consumed");

        let desktop = resolve(&d, &target("macos")).expect("resolves").doc;
        assert_eq!(ids(&desktop.root), ["shell", "sidebar", "content", "title"]);
        assert_eq!(
            prop(find(&desktop.root, "content").unwrap(), "gap"),
            Some(&ZmlValue::Number(16.0))
        );
    }

    #[test]
    fn swap_with_pattern_keeps_the_node_addressable() {
        let d = doc(r#"
[[variants]]
id = "phone"
when = { form = ["phone"] }
[[variants.overrides]]
node = "sidebar"
with_pattern = "tab-bar"

[[variants]]
id = "ios-phone"
when = { form = ["phone"], platform = ["ios"] }
[[variants.overrides]]
node = "tabs"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 2.0
"#);
        let r = resolve(&d, &target("iphone")).expect("resolves");
        assert_eq!(ids(&r.doc.root), ["shell", "tabs", "content", "title"]);
        assert_eq!(r.variants.applied, ["phone", "ios-phone"]);
        assert_eq!(
            prop(find(&r.doc.root, "tabs").unwrap(), "gap"),
            Some(&ZmlValue::Number(2.0)),
            "a more specific variant can target what a broader one swapped in"
        );
    }

    #[test]
    fn inline_swap_without_id_inherits_the_replaced_id() {
        let d = doc(r#"
[[variants]]
id = "tv"
when = { form = ["tv"] }
[[variants.overrides]]
node = "title"
[variants.overrides.with]
component_type = "Text"
"#);
        let r = resolve(&d, &target("apple-tv")).expect("resolves");
        let title = find(&r.doc.root, "title").expect("still addressable");
        assert_eq!(title.component_type, "Text");
    }

    #[test]
    fn fork_replaces_the_root_and_overrides_target_the_fork() {
        let d = doc(r#"
[[variants]]
id = "watch"
when = { form = ["watch"] }
root = "watch-root"
[[variants.overrides]]
node = "title"
[[variants.overrides.props]]
name = "text"
type = "String"
value = "Mail"
"#);
        let r = resolve(&d, &target("apple-watch")).expect("resolves");
        assert_eq!(ids(&r.doc.root), ["watch", "title"]);
        assert_eq!(
            prop(find(&r.doc.root, "title").unwrap(), "text"),
            Some(&ZmlValue::String("Mail".into()))
        );
        assert_eq!(
            ids(&resolve(&d, &target("ipad")).unwrap().doc.root).len(),
            4
        );
    }

    #[test]
    fn cascade_more_specific_wins_regardless_of_document_order() {
        let d = doc(r#"
[[variants]]
id = "android-phone"
when = { form = ["phone"], platform = ["android"] }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 12.0

[[variants]]
id = "phone"
when = { form = ["phone"] }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 8.0
"#);
        let gap = |t: &str| {
            let r = resolve(&d, &target(t)).expect("resolves");
            prop(find(&r.doc.root, "content").unwrap(), "gap").cloned()
        };
        assert_eq!(gap("android-phone"), Some(ZmlValue::Number(12.0)));
        assert_eq!(gap("iphone"), Some(ZmlValue::Number(8.0)));
    }

    #[test]
    fn same_level_disagreement_is_an_error_naming_the_node() {
        let d = doc(r#"
[[variants]]
id = "touch"
when = { input = ["touch"] }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 20.0

[[variants]]
id = "phone"
when = { form = ["phone"] }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 8.0
"#);
        let err = resolve(&d, &target("iphone")).expect_err("conflict");
        assert_eq!(err.kind(), ZmlErrorKind::ConflictingVariants);
        let msg = err.to_string();
        assert!(
            msg.contains("`content`") && msg.contains("touch") && msg.contains("phone"),
            "{msg}"
        );
        // Only one of them matches a desktop with a touchscreen-less profile.
        assert!(resolve(&d, &target("macos")).is_ok());
    }

    #[test]
    fn disjoint_changes_at_the_same_level_merge() {
        let d = doc(r#"
[[variants]]
id = "a"
when = { form = ["phone"] }
[[variants.overrides]]
node = "sidebar"
hide = true

[[variants]]
id = "b"
when = { input = ["touch"] }
[[variants.overrides]]
node = "title"
[[variants.overrides.props]]
name = "text"
type = "String"
value = "Inbox"
"#);
        resolve(&d, &target("iphone")).expect("disjoint changes merge");
    }

    #[test]
    fn viewport_variants_defer_without_a_viewport_and_apply_with_one() {
        let d = doc(r#"
[[variants]]
id = "narrow"
when = { max_width = 600.0 }
[[variants.overrides]]
node = "sidebar"
hide = true
"#);
        let codegen = resolve(&d, &target("web")).expect("resolves");
        assert_eq!(codegen.variants.deferred, ["narrow"]);
        assert_eq!(ids(&codegen.doc.root).len(), 4);
        // Kept for the GPUI backend to switch at runtime, selectors intact.
        let kept = codegen
            .doc
            .variants
            .as_ref()
            .expect("deferred variant kept");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].when.max_width, Some(600.0));
        assert!(
            codegen.diagnostics.is_empty(),
            "GPUI switches it at runtime"
        );
        let native = resolve(&d, &target("android-phone")).expect("resolves");
        assert!(
            native
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Warning && d.message.contains("narrow")),
            "native backends cannot switch at runtime yet"
        );

        let small = Viewport {
            width: 390.0,
            height: 844.0,
        };
        let wide = Viewport {
            width: 1280.0,
            height: 800.0,
        };
        let at = |vp| resolve_with_viewport(&d, &target("web"), Some(vp)).expect("resolves");
        assert_eq!(ids(&at(small).doc.root), ["shell", "content", "title"]);
        assert_eq!(ids(&at(wide).doc.root).len(), 4);
    }

    #[test]
    fn deferred_variants_lose_their_static_selectors() {
        let d = doc(r#"
[[variants]]
id = "narrow-phone"
when = { form = ["phone"], max_width = 400.0 }
[[variants.overrides]]
node = "sidebar"
hide = true
"#);
        let r = resolve(&d, &target("iphone")).expect("resolves");
        let kept = &r.doc.variants.as_ref().expect("kept")[0];
        assert!(kept.when.form.is_empty(), "the target already satisfies it");
        assert_eq!(kept.when.max_width, Some(400.0));
        assert!(
            resolve(&d, &target("ipad")).unwrap().doc.variants.is_none(),
            "a variant whose static part fails is dropped, not deferred"
        );
    }

    #[test]
    fn overlapping_deferred_variants_must_agree() {
        let clash = doc(r#"
[[variants]]
id = "narrow"
when = { max_width = 700.0 }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 8.0

[[variants]]
id = "landscape"
when = { orientation = "landscape" }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 4.0
"#);
        assert_eq!(
            resolve(&clash, &target("web"))
                .expect_err("both hold at 600x400")
                .kind(),
            ZmlErrorKind::ConflictingVariants
        );
        let disjoint = doc(r#"
[[variants]]
id = "narrow"
when = { max_width = 700.0 }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 8.0

[[variants]]
id = "wide"
when = { min_width = 700.0 }
[[variants.overrides]]
node = "content"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 24.0
"#);
        resolve(&disjoint, &target("web")).expect("ranges never overlap");
    }

    #[test]
    fn orientation_selector() {
        let d = doc(r#"
[[variants]]
id = "landscape-phone"
when = { form = ["phone"], orientation = "landscape" }
[[variants.overrides]]
node = "sidebar"
hide = true
"#);
        let at = |w, h| {
            let vp = Viewport {
                width: w,
                height: h,
            };
            ids(&resolve_with_viewport(&d, &target("iphone"), Some(vp))
                .unwrap()
                .doc
                .root)
            .len()
        };
        assert_eq!(at(393.0, 852.0), 4, "portrait keeps the sidebar");
        assert_eq!(at(852.0, 393.0), 3, "landscape hides it");
    }

    #[test]
    fn override_on_a_removed_node_is_skipped_and_reported() {
        let d = doc(r#"
[[variants]]
id = "phone"
when = { form = ["phone"] }
[[variants.overrides]]
node = "sidebar"
hide = true

[[variants]]
id = "ios"
when = { platform = ["ios"] }
[[variants.overrides]]
node = "sidebar"
[[variants.overrides.props]]
name = "gap"
type = "Number"
value = 4.0
"#);
        let r = resolve(&d, &target("iphone")).expect("resolves");
        assert_eq!(
            r.variants.skipped,
            [("ios".to_owned(), "sidebar".to_owned())]
        );
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.node_id.as_deref() == Some("sidebar"))
        );
    }

    #[test]
    fn a_swap_that_collides_ids_is_an_error() {
        let d = doc(r#"
[[variants]]
id = "phone"
when = { form = ["phone"] }
[[variants.overrides]]
node = "sidebar"
[variants.overrides.with]
component_type = "Label"
id = "title"
"#);
        let err = resolve(&d, &target("iphone")).expect_err("two `title` nodes");
        assert_eq!(err.kind(), ZmlErrorKind::DuplicateNodeId);
    }

    #[test]
    fn hiding_the_root_is_rejected() {
        let d = doc(r#"
[[variants]]
id = "phone"
when = { form = ["phone"] }
[[variants.overrides]]
node = "shell"
hide = true
"#);
        assert_eq!(
            resolve(&d, &target("iphone")).expect_err("root").kind(),
            ZmlErrorKind::InvalidVariant
        );
    }

    #[test]
    fn load_time_validation() {
        let bad = |variants: &str| {
            ZmlDocument::from_toml(&format!("{BASE}\n{variants}"))
                .expect_err("invalid")
                .kind()
        };
        let cases = [
            // empty `when`
            "[[variants]]\nid = \"x\"\nwhen = {}\n[[variants.overrides]]\nnode = \"sidebar\"\nhide = true\n",
            // unknown node
            "[[variants]]\nid = \"x\"\nwhen = { form = [\"phone\"] }\n[[variants.overrides]]\nnode = \"nope\"\nhide = true\n",
            // two operations in one override
            "[[variants]]\nid = \"x\"\nwhen = { form = [\"phone\"] }\n[[variants.overrides]]\nnode = \"sidebar\"\nhide = true\nwith_pattern = \"tab-bar\"\n",
            // unknown fork pattern
            "[[variants]]\nid = \"x\"\nwhen = { form = [\"watch\"] }\nroot = \"ghost\"\n",
            // inverted width range
            "[[variants]]\nid = \"x\"\nwhen = { min_width = 800.0, max_width = 400.0 }\n[[variants.overrides]]\nnode = \"sidebar\"\nhide = true\n",
            // does nothing
            "[[variants]]\nid = \"x\"\nwhen = { form = [\"phone\"] }\n",
        ];
        for case in cases {
            assert_eq!(bad(case), ZmlErrorKind::InvalidVariant, "{case}");
        }
        assert_eq!(
            bad(&format!("{PHONE}{PHONE}")),
            ZmlErrorKind::InvalidVariant,
            "duplicate variant id"
        );
        // An unknown form factor is a parse error, not a silent no-match.
        assert_eq!(
            bad("[[variants]]\nid = \"x\"\nwhen = { form = [\"fridge\"] }\nroot = \"tab-bar\"\n"),
            ZmlErrorKind::TomlParse
        );
    }

    #[test]
    fn variants_round_trip_through_toml_and_json() {
        let d = doc(PHONE);
        assert_eq!(ZmlDocument::from_toml(&d.to_toml().unwrap()).unwrap(), d);
        assert_eq!(ZmlDocument::from_json(&d.to_json().unwrap()).unwrap(), d);
    }
}
