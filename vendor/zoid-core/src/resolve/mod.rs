//! Resolving a ZML document for one target (todo-v10 10.1.3).
//!
//! [`resolve`] is the single step between authoring and codegen:
//!
//! ```text
//! ZmlDocument ──resolve(target)──▶ Resolved { doc, ir, diagnostics }
//!                                   │      │
//!                     GPUI backend ◀┘      └▶ SwiftUI / Compose backends
//! ```
//!
//! - `doc` is the document as it applies to the target, with its matching
//!   `[[variants]]` applied and the table removed ([`variants`]). A
//!   document without variants passes through unchanged, so its GPUI output
//!   cannot drift.
//! - `ir` is the semantic tree native backends emit from.
//! - `diagnostics` list what the target's backend cannot express (the
//!   capability check), for the editor's lint panel and for codegen to refuse.
//!
//! The function is pure. It reads one document and one profile, and does no
//! file or network I/O.

use crate::ir::{IrNode, UiIr};
use crate::targets::{Backend, TargetProfile};
use crate::zml::{ZmlDocument, ZmlResult};

pub mod variants;

pub use crate::capabilities::{Support, support};
pub use variants::{VariantReport, Viewport};

/// Severity of a [`Diagnostic`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Emitted, but not as authored.
    Warning,
    /// Cannot be emitted for this target.
    Error,
}

/// One capability problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Severity.
    pub severity: Severity,
    /// The node's stable id, when it has one, for the editor to select.
    pub node_id: Option<String>,
    /// The node's ZML type. Empty for a diagnostic about a variant.
    pub component_type: String,
    /// The inline-handler event this is about (e.g. `click`), when it is about
    /// one. Lets an editor offer a fix for that binding without parsing text.
    pub event: Option<String>,
    /// Human-readable explanation.
    pub message: String,
}

/// A document resolved for one target.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// The target it was resolved for.
    pub target: TargetProfile,
    /// The document as it applies to this target.
    pub doc: ZmlDocument,
    /// The semantic tree.
    pub ir: UiIr,
    /// Variant notes first (deferred and skipped), then capability problems
    /// in tree order.
    pub diagnostics: Vec<Diagnostic>,
    /// Which variants were applied, deferred or partly skipped.
    pub variants: VariantReport,
    /// How this target presents the document's screens, when it has any.
    pub navigation: Option<ResolvedNavigation>,
}

/// Navigation as one target presents it (task 10.3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedNavigation {
    /// The authored kind in this target's idiom.
    pub presentation: crate::zml::Presentation,
    /// Screens inside the navigation container, in order.
    pub screens: Vec<String>,
    /// Screens this desktop target opens as their own windows instead.
    /// Always empty off the desktop.
    pub windows: Vec<String>,
    /// The screen shown first. Always in `screens`.
    pub initial: String,
}

/// Maps the document's screens and navigation onto `target`, or `None` when
/// the document declares no screens.
#[must_use]
pub fn navigation_for(doc: &ZmlDocument, target: &TargetProfile) -> Option<ResolvedNavigation> {
    use crate::targets::FormFactor;
    use crate::zml::{DesktopPresentation, presentation_for};
    let order = doc.screen_order();
    if order.is_empty() {
        return None;
    }
    let nav = doc.navigation.clone().unwrap_or_default();
    let initial = nav.initial.unwrap_or_else(|| order[0].to_owned());
    let desktop = target.form == FormFactor::Desktop;
    let (windows, screens): (Vec<&str>, Vec<&str>) = order.iter().partition(|id| {
        desktop
            && **id != initial
            && doc
                .screen(id)
                .is_some_and(|s| s.desktop == DesktopPresentation::Window)
    });
    Some(ResolvedNavigation {
        presentation: presentation_for(nav.kind, target.form),
        screens: screens.into_iter().map(str::to_owned).collect(),
        windows: windows.into_iter().map(str::to_owned).collect(),
        initial,
    })
}

impl Resolved {
    /// Whether any diagnostic is an error, meaning codegen for this target
    /// would produce something the author did not ask for.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }
}

/// Resolves `doc` for `target` with no viewport: what codegen does.
///
/// Variants that select on width or orientation are deferred (reported, not
/// applied); see [`resolve_with_viewport`].
///
/// # Errors
///
/// See [`resolve_with_viewport`].
pub fn resolve(doc: &ZmlDocument, target: &TargetProfile) -> ZmlResult<Resolved> {
    resolve_with_viewport(doc, target, None)
}

/// Resolves `doc` for `target` at `viewport`. This is what the editor's
/// device preview does: width and orientation variants apply too.
///
/// # Errors
///
/// - The variant errors of [`variants::apply_variants`]: conflicting
///   variants, colliding ids after a swap, and invalid overrides.
/// - The lowering errors of [`UiIr::lower`].
///
/// Capability problems are not errors here; they are returned in
/// [`Resolved::diagnostics`].
pub fn resolve_with_viewport(
    doc: &ZmlDocument,
    target: &TargetProfile,
    viewport: Option<Viewport>,
) -> ZmlResult<Resolved> {
    let mut doc = doc.clone();
    let report = variants::apply_variants(&mut doc, target, viewport)?;
    let ir = UiIr::lower(&doc)?;
    let navigation = navigation_for(&doc, target);
    let mut diagnostics = Vec::new();
    // The GPUI backend turns deferred variants into runtime breakpoints
    // (task 10.3.11). Native backends cannot yet, so there they are lost.
    if target.backend != Backend::Gpui {
        for id in &report.deferred {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                node_id: None,
                component_type: String::new(),
                event: None,
                message: format!(
                    "variant `{id}` selects on viewport width or orientation, which the {} \
                     backend does not switch at runtime yet",
                    target.backend
                ),
            });
        }
    }
    for (variant, node) in &report.skipped {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            node_id: Some(node.clone()),
            component_type: String::new(),
            event: None,
            message: format!(
                "variant `{variant}` targets node `{node}`, which an earlier variant removed \
                 or replaced on {}",
                target.id
            ),
        });
    }
    let trees = std::iter::once(&ir.root)
        .chain(ir.overlays.iter().map(|o| &o.content))
        .chain(ir.screens.iter().map(|s| &s.root));
    for tree in trees {
        for node in tree.walk() {
            check_node(node, target, &mut diagnostics);
        }
    }
    Ok(Resolved {
        target: target.clone(),
        doc,
        ir,
        diagnostics,
        variants: report,
        navigation,
    })
}

fn check_node(node: &IrNode, target: &TargetProfile, out: &mut Vec<Diagnostic>) {
    let mut push = |severity, message: String| {
        out.push(Diagnostic {
            severity,
            node_id: node.id.clone(),
            component_type: node.component_type.clone(),
            event: None,
            message,
        });
    };
    match support(&node.kind, target) {
        Support::Native => {}
        Support::Fallback(core) => push(
            Severity::Warning,
            format!(
                "`{}` is shown as {core:?} on {} ({})",
                node.component_type, target.id, target.backend
            ),
        ),
        Support::Unsupported { reason } => push(
            Severity::Error,
            format!(
                "`{}` cannot be built for {} ({}): {reason}",
                node.component_type, target.id, target.backend
            ),
        ),
    }
    if target.backend != Backend::Gpui {
        for event in node.events.iter().filter(|e| e.handler_code.is_some()) {
            let severity = if event.action.is_some() {
                Severity::Warning
            } else {
                Severity::Error
            };
            out.push(Diagnostic {
                severity,
                node_id: node.id.clone(),
                component_type: node.component_type.clone(),
                event: Some(event.event.clone()),
                message: format!(
                    "the `{}` handler on `{}` is inline Rust, which only the GPUI backend can \
                     emit; use an action instead",
                    event.event, node.component_type
                ),
            });
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::targets::TargetCatalog;
    use crate::zml::{ZmlEventHandler, ZmlNode};

    fn target(id: &str) -> TargetProfile {
        TargetCatalog::builtin()
            .target(id)
            .expect("built-in target")
            .clone()
    }

    fn doc(children: Vec<ZmlNode>) -> ZmlDocument {
        ZmlDocument {
            root: ZmlNode {
                component_type: "Window".into(),
                children: Some(children),
                ..ZmlNode::default()
            },
            ..ZmlDocument::default()
        }
    }

    fn n(t: &str) -> ZmlNode {
        ZmlNode {
            component_type: t.into(),
            ..ZmlNode::default()
        }
    }

    #[test]
    fn resolve_keeps_the_document_unchanged() {
        let d = doc(vec![n("Button"), n("HexViewer")]);
        let r = resolve(&d, &target("macos")).expect("resolves");
        assert_eq!(r.doc, d, "GPUI codegen reads this; it must not drift");
        assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    }

    #[test]
    fn native_backends_flag_kit_and_custom_components() {
        let mut gauge = n("my_app::Gauge");
        gauge.id = Some("gauge".into());
        let d = doc(vec![n("Button"), n("HexViewer"), n("Badge"), gauge]);
        let r = resolve(&d, &target("apple-watch")).expect("resolves");
        let summary: Vec<_> = r
            .diagnostics
            .iter()
            .map(|d| (d.severity, d.component_type.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                (Severity::Error, "HexViewer"),
                (Severity::Warning, "Badge"),
                (Severity::Error, "my_app::Gauge"),
            ]
        );
        assert_eq!(r.diagnostics[2].node_id.as_deref(), Some("gauge"));
        assert!(r.has_errors());
    }

    #[test]
    fn gpui_mobile_targets_reject_desktop_only_surfaces() {
        let d = doc(vec![n("Terminal"), n("Tray")]);
        let r = resolve(&d, &target("iphone")).expect("resolves");
        assert_eq!(r.diagnostics.len(), 2, "{:?}", r.diagnostics);
        assert!(
            resolve(&d, &target("linux"))
                .unwrap()
                .diagnostics
                .is_empty()
        );
    }

    #[test]
    fn inline_handlers_are_flagged_off_gpui() {
        let mut button = n("Button");
        button.event_handlers = Some(vec![ZmlEventHandler {
            event_type: "click".into(),
            action_id: None,
            handler_code: Some("|_, _, _| {}".into()),
            handler_params: None,
            open_overlay: None,
            close_overlay: None,
            navigate: None,
        }]);
        let d = doc(vec![button]);
        assert!(
            resolve(&d, &target("macos"))
                .unwrap()
                .diagnostics
                .is_empty()
        );
        let r = resolve(&d, &target("android-phone")).unwrap();
        assert_eq!(r.diagnostics.len(), 1);
        assert_eq!(r.diagnostics[0].severity, Severity::Error);
        assert_eq!(r.diagnostics[0].event.as_deref(), Some("click"));
    }
}
