//! The component capability table (todo-v10 10.1.5).
//!
//! One row per ZML component type. A row records:
//! - its tier: portable core, GPUI Kit, or platform surface;
//! - the portable component it degrades to where its own backend support is
//!   missing;
//! - the platforms where even GPUI cannot build it.
//!
//! [`crate::ir::ComponentKind::classify`] and [`crate::resolve::support`] read
//! this table. Nothing else decides either question. The editor's palette
//! test asserts every palette entry has a row.

use crate::ir::{Axis, ComponentKind, CoreKind};
use crate::targets::{Backend, FormFactor, Platform, TargetProfile};

/// What a component is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Portable: every backend has an equivalent (tier 0).
    Core(CoreKind),
    /// A GPUI Kit or `zoid_gpui` component (tier 1). On a native backend it
    /// becomes `fallback` when one is given, otherwise it is unsupported.
    Kit {
        /// Portable stand-in on SwiftUI and Compose.
        fallback: Option<CoreKind>,
    },
    /// A platform surface (tier 2).
    Platform {
        /// Whether SwiftUI and Compose have an equivalent (`Window`, as a
        /// scene or activity root).
        native: bool,
        /// Only meaningful on desktop form factors (tray icons, menu bars).
        desktop_only: bool,
    },
}

/// One row of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentSpec {
    /// The ZML `component_type`.
    pub name: &'static str,
    /// Its tier.
    pub tier: Tier,
    /// Platforms where the GPUI backend cannot build it either.
    pub gpui_excluded: &'static [Platform],
    /// Why it is excluded there, for the lint panel.
    pub excluded_reason: &'static str,
}

const fn core(name: &'static str, kind: CoreKind) -> ComponentSpec {
    ComponentSpec {
        name,
        tier: Tier::Core(kind),
        gpui_excluded: &[],
        excluded_reason: "",
    }
}

const fn kit(name: &'static str, fallback: Option<CoreKind>) -> ComponentSpec {
    ComponentSpec {
        name,
        tier: Tier::Kit { fallback },
        gpui_excluded: &[],
        excluded_reason: "",
    }
}

const fn platform(name: &'static str, native: bool, desktop_only: bool) -> ComponentSpec {
    ComponentSpec {
        name,
        tier: Tier::Platform {
            native,
            desktop_only,
        },
        gpui_excluded: &[],
        excluded_reason: "",
    }
}

use CoreKind as C;
const V: CoreKind = C::Stack(Axis::Vertical);
const H: CoreKind = C::Stack(Axis::Horizontal);

/// Every known component type, alphabetical within tier.
pub const COMPONENTS: &[ComponentSpec] = &[
    // ── tier 0: portable ─────────────────────────────────────────────────────
    core("Absolute", C::Layered),
    core("Button", C::Button),
    core("Card", C::Container),
    core("Checkbox", C::Toggle),
    core("Div", C::Container),
    core("Divider", C::Divider),
    core("FavoriteButton", C::Button),
    core("Flex", C::Container),
    core("Grid", C::Grid),
    core("HStack", H),
    core("Icon", C::Image),
    core("IconButton", C::Button),
    core("Image", C::Image),
    core("Label", C::Text),
    core("ListItem", C::ListItem),
    core("NumberInput", C::TextField),
    core("Panel", C::Container),
    core("Password", C::TextField),
    core("ProgressBar", C::Progress),
    core("RadioGroup", C::Picker),
    core("Repeat", C::Repeat),
    core("Scroll", C::Scroll),
    core("ScrollView", C::Scroll),
    core("SegmentedControl", C::Picker),
    core("Select", C::Picker),
    core("Sidebar", C::Container),
    core("Slider", C::Slider),
    core("Spacer", C::Spacer),
    core("Spinner", C::Progress),
    core("SvgIcon", C::Image),
    core("Switch", C::Toggle),
    core("Text", C::Text),
    core("TextField", C::TextField),
    core("TextInput", C::TextField),
    core("Toggle", C::Toggle),
    core("VStack", V),
    // ── tier 1: GPUI Kit ─────────────────────────────────────────────────────
    kit("Accordion", Some(V)),
    kit("Badge", Some(C::Text)),
    kit("BarChart", None),
    kit("BulletList", Some(V)),
    kit("Carousel", None),
    kit("CodeEditor", None),
    kit("Collapsible", Some(C::Container)),
    kit("ColorPicker", None),
    kit("DateInput", Some(C::TextField)),
    kit("DebugOverlay", None),
    kit("Drawer", None),
    kit("FileUpload", None),
    kit("FormField", Some(C::Container)),
    kit("HexViewer", None),
    kit("IpEntry", Some(C::TextField)),
    kit("KeybindField", None),
    kit("LineChart", None),
    kit("Modal", None),
    kit("NumberedList", Some(V)),
    kit("PieChart", None),
    kit("Ribbon", None),
    kit("RichTextEditor", Some(C::TextField)),
    kit("Table", None),
    kit("Tag", Some(C::Text)),
    kit("Timeline", None),
    kit("Toast", None),
    kit("Toolbar", Some(H)),
    kit("Tooltip", Some(C::Text)),
    kit("Transition", Some(C::Container)),
    kit("Tree", None),
    // ── tier 2: platform surfaces ────────────────────────────────────────────
    platform("MenuBar", false, true),
    ComponentSpec {
        gpui_excluded: &[Platform::Ios, Platform::Ipados, Platform::Web],
        excluded_reason: "the terminal needs a PTY, which iOS and the browser do not provide",
        ..platform("Terminal", false, false)
    },
    platform("Tray", false, true),
    platform("Window", true, false),
];

/// The row for `component_type`, if it is a known type.
#[must_use]
pub fn spec(component_type: &str) -> Option<&'static ComponentSpec> {
    COMPONENTS.iter().find(|s| s.name == component_type)
}

/// Classifies a ZML type into the IR's [`ComponentKind`].
#[must_use]
pub fn classify(component_type: &str) -> ComponentKind {
    match spec(component_type).map(|s| s.tier) {
        Some(Tier::Core(kind)) => ComponentKind::Core(kind),
        Some(Tier::Kit { .. }) => ComponentKind::Kit(component_type.to_owned()),
        Some(Tier::Platform { .. }) => ComponentKind::Platform(component_type.to_owned()),
        None => ComponentKind::Custom(component_type.to_owned()),
    }
}

/// How well the target's backend can emit a component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    /// Emitted as itself.
    Native,
    /// Not available as-is. Emitted as the given portable kind instead,
    /// losing what the original adds.
    Fallback(CoreKind),
    /// Cannot be emitted.
    Unsupported {
        /// Why, in a sentence for the lint panel.
        reason: &'static str,
    },
}

/// The capability check for one component on one target.
#[must_use]
pub fn support(kind: &ComponentKind, target: &TargetProfile) -> Support {
    let name = match kind {
        ComponentKind::Core(_) => return Support::Native,
        ComponentKind::Kit(name) | ComponentKind::Platform(name) => name.as_str(),
        ComponentKind::Custom(_) if target.backend == Backend::Gpui => return Support::Native,
        ComponentKind::Custom(_) => {
            return Support::Unsupported {
                reason: "a custom component needs a native implementation for this backend",
            };
        }
    };
    let Some(spec) = spec(name) else {
        // A Kit/Platform kind built by hand with an unknown name: treat it
        // like a custom component.
        return support(&ComponentKind::Custom(name.to_owned()), target);
    };
    if let Tier::Platform {
        desktop_only: true, ..
    } = spec.tier
        && target.form != FormFactor::Desktop
    {
        return Support::Unsupported {
            reason: "tray icons and menu bars exist only on desktop platforms",
        };
    }
    if target.backend == Backend::Gpui {
        return if spec.gpui_excluded.contains(&target.platform) {
            Support::Unsupported {
                reason: spec.excluded_reason,
            }
        } else {
            Support::Native
        };
    }
    match spec.tier {
        Tier::Core(_) => Support::Native,
        Tier::Kit {
            fallback: Some(core),
        } => Support::Fallback(core),
        Tier::Kit { fallback: None } => Support::Unsupported {
            reason: "a GPUI Kit component with no portable equivalent",
        },
        Tier::Platform { native: true, .. } => Support::Native,
        Tier::Platform { native: false, .. } => Support::Unsupported {
            reason: "this platform surface has no equivalent in the target's native toolkit",
        },
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::targets::TargetCatalog;
    use std::collections::HashSet;

    #[test]
    fn names_are_unique() {
        let mut seen = HashSet::new();
        for spec in COMPONENTS {
            assert!(seen.insert(spec.name), "duplicate row for {}", spec.name);
        }
    }

    #[test]
    fn excluded_rows_explain_themselves() {
        for spec in COMPONENTS {
            assert_eq!(
                spec.gpui_excluded.is_empty(),
                spec.excluded_reason.is_empty(),
                "{}: an exclusion needs a reason and a reason needs an exclusion",
                spec.name
            );
        }
    }

    #[test]
    fn every_core_kind_has_a_component() {
        let kinds: HashSet<_> = COMPONENTS
            .iter()
            .filter_map(|s| match s.tier {
                Tier::Core(k) => Some(k),
                _ => None,
            })
            .collect();
        for kind in [
            C::Stack(Axis::Vertical),
            C::Stack(Axis::Horizontal),
            C::Container,
            C::Grid,
            C::Layered,
            C::Spacer,
            C::Divider,
            C::Text,
            C::Image,
            C::Button,
            C::Toggle,
            C::TextField,
            C::Slider,
            C::Picker,
            C::Progress,
            C::ListItem,
            C::Repeat,
            C::Scroll,
        ] {
            assert!(kinds.contains(&kind), "no component maps to {kind:?}");
        }
    }

    #[test]
    fn support_matrix_samples() {
        let catalog = TargetCatalog::builtin();
        let t = |id: &str| catalog.target(id).expect("target").clone();
        let s = |name: &str, target: &str| support(&classify(name), &t(target));
        assert_eq!(s("HexViewer", "macos"), Support::Native);
        assert!(matches!(
            s("HexViewer", "apple-watch"),
            Support::Unsupported { .. }
        ));
        assert_eq!(s("Badge", "wear-os"), Support::Fallback(C::Text));
        assert!(matches!(
            s("Terminal", "iphone"),
            Support::Unsupported { .. }
        ));
        assert_eq!(s("Terminal", "linux"), Support::Native);
        assert!(matches!(s("Tray", "ipad"), Support::Unsupported { .. }));
        assert_eq!(s("Window", "android-tv"), Support::Native);
        assert_eq!(s("my::Widget", "windows"), Support::Native);
        assert!(matches!(
            s("my::Widget", "apple-tv"),
            Support::Unsupported { .. }
        ));
    }
}
