//! Target profiles and device presets (todo-v10 task 10.1.7).
//!
//! A [`TargetProfile`] says what one build of an app is for:
//! - the platform it ships on;
//! - the form factor and input methods its layout is designed for;
//! - the codegen backend that produces it;
//! - the device presets the editor previews it on.
//!
//! Per-platform layout variants select on these fields, and the resolver
//! and backends read them.
//!
//! The built-in catalog is compiled into the crate. A project may provide its
//! own `targets.toml` with the same shape. [`TargetCatalog::with_overrides`]
//! merges it over the built-ins by `id`.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

const BUILTIN_TARGETS_TOML: &str = include_str!("builtin_targets.toml");

/// The operating system or runtime a target ships on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    /// macOS.
    Macos,
    /// Windows.
    Windows,
    /// Linux.
    Linux,
    /// A browser, through wasm.
    Web,
    /// iOS (iPhone).
    Ios,
    /// iPadOS.
    Ipados,
    /// Android phones and tablets.
    Android,
    /// watchOS.
    Watchos,
    /// Wear OS.
    Wearos,
    /// tvOS.
    Tvos,
    /// Android TV / Google TV.
    Androidtv,
}

impl Platform {
    /// Whether this is an Apple platform (SwiftUI can target it).
    #[must_use]
    pub fn is_apple(self) -> bool {
        matches!(
            self,
            Self::Macos | Self::Ios | Self::Ipados | Self::Watchos | Self::Tvos
        )
    }

    /// Whether this is an Android platform (Compose can target it).
    #[must_use]
    pub fn is_android(self) -> bool {
        matches!(self, Self::Android | Self::Wearos | Self::Androidtv)
    }
}

/// The device class a layout is designed for. Variants select on this first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormFactor {
    /// A resizable desktop or browser window.
    Desktop,
    /// A tablet.
    Tablet,
    /// A phone.
    Phone,
    /// A watch.
    Watch,
    /// A television, viewed from across the room.
    Tv,
}

/// An input method the target supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Input {
    /// Mouse or trackpad.
    Pointer,
    /// Touchscreen.
    Touch,
    /// A rotary input (Digital Crown, Wear OS bezel or crown).
    Crown,
    /// A directional pad (Android TV remote, game controller).
    Dpad,
    /// The Siri Remote (focus engine, swipe surface).
    Remote,
}

/// The codegen backend that produces a target's app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// GPUI (desktop, web, iOS/iPadOS).
    Gpui,
    /// SwiftUI (Apple platforms).
    Swiftui,
    /// Jetpack Compose (Android platforms).
    Compose,
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Gpui => "GPUI",
            Self::Swiftui => "SwiftUI",
            Self::Compose => "Compose",
        })
    }
}

impl Backend {
    /// Whether this backend can produce an app for `platform`.
    ///
    /// GPUI has no watchOS, Wear OS, tvOS or Android TV path. The Android
    /// GPUI backend is a stretch goal, so plain Android is not accepted here
    /// yet. SwiftUI covers Apple platforms and Compose covers Android ones.
    #[must_use]
    pub fn supports(self, platform: Platform) -> bool {
        match self {
            Self::Gpui => matches!(
                platform,
                Platform::Macos
                    | Platform::Windows
                    | Platform::Linux
                    | Platform::Web
                    | Platform::Ios
                    | Platform::Ipados
            ),
            Self::Swiftui => platform.is_apple(),
            Self::Compose => platform.is_android(),
        }
    }
}

/// Insets as `[top, right, bottom, left]` in the preset's logical units.
pub type Edges = [f32; 4];

/// A device the editor can preview a target on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DevicePreset {
    /// Unique id, referenced from [`TargetProfile::presets`].
    pub id: String,
    /// Display name.
    pub name: String,
    /// Portrait width in logical units.
    pub width: f32,
    /// Portrait height in logical units.
    pub height: f32,
    /// Physical pixels per logical unit.
    pub scale: f32,
    /// Regions covered by system UI or hardware, `[top, right, bottom, left]`.
    #[serde(default, skip_serializing_if = "is_zero_edges")]
    pub safe_area: Edges,
    /// Display corner radius, for the frame mask.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub corner_radius: f32,
    /// A round display (most Wear OS watches).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    /// Fraction of each edge a TV may crop, drawn as a guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overscan: Option<f32>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if signature
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_edges(e: &Edges) -> bool {
    e.iter().all(|v| *v == 0.0)
}

/// One build target of an app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TargetProfile {
    /// Unique id, such as `"iphone"` or `"apple-watch"`.
    pub id: String,
    /// The platform it ships on.
    pub platform: Platform,
    /// The device class its layout is designed for.
    pub form: FormFactor,
    /// Input methods available. Never empty.
    pub input: Vec<Input>,
    /// The codegen backend.
    pub backend: Backend,
    /// Minimum OS version or API level, as the platform writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_os: Option<String>,
    /// Preview devices, by [`DevicePreset::id`]. The first is the default.
    #[serde(default)]
    pub presets: Vec<String>,
}

/// A validated set of targets and the device presets they reference.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TargetCatalog {
    /// Target profiles, in display order.
    #[serde(default)]
    pub targets: Vec<TargetProfile>,
    /// Device presets, in display order.
    #[serde(default)]
    pub presets: Vec<DevicePreset>,
}

/// Why a target catalog was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetError {
    /// The TOML did not parse or did not match the schema.
    Parse(String),
    /// A target or preset id was empty or used an invalid charset.
    InvalidId(String),
    /// Two targets, or two presets, shared an id.
    DuplicateId(String),
    /// A target referenced a preset that does not exist.
    UnknownPreset {
        /// The target.
        target: String,
        /// The missing preset id.
        preset: String,
    },
    /// A target's backend cannot produce an app for its platform.
    UnsupportedBackend {
        /// The target.
        target: String,
        /// Its backend.
        backend: Backend,
        /// Its platform.
        platform: Platform,
    },
    /// A target listed no input methods.
    NoInput(String),
    /// A preset had a non-positive or non-finite size or scale, or a
    /// negative or non-finite inset, radius or overscan.
    BadGeometry(String),
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(e) => write!(f, "invalid targets file: {e}"),
            Self::InvalidId(id) => write!(
                f,
                "target/preset id `{id}` must start with a letter and use only letters, digits, `-` or `_`"
            ),
            Self::DuplicateId(id) => write!(f, "id `{id}` is defined more than once"),
            Self::UnknownPreset { target, preset } => {
                write!(f, "target `{target}` uses unknown preset `{preset}`")
            }
            Self::UnsupportedBackend {
                target,
                backend,
                platform,
            } => write!(
                f,
                "target `{target}`: backend {backend:?} cannot build for {platform:?}"
            ),
            Self::NoInput(target) => write!(f, "target `{target}` lists no input methods"),
            Self::BadGeometry(preset) => write!(f, "preset `{preset}` has invalid geometry"),
        }
    }
}

impl std::error::Error for TargetError {}

impl TargetCatalog {
    /// The catalog compiled into Zoid.
    ///
    /// # Panics
    ///
    /// Never in a released build: the embedded file is checked by this
    /// module's tests. A broken file would make every target-aware feature
    /// unusable, so failing loudly here is preferable to an empty catalog.
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn builtin() -> Self {
        Self::from_toml(BUILTIN_TARGETS_TOML).expect("built-in targets.toml is valid")
    }

    /// Parses and validates a catalog.
    ///
    /// # Errors
    ///
    /// See [`TargetError`].
    pub fn from_toml(input: &str) -> Result<Self, TargetError> {
        let catalog: Self = toml::from_str(input).map_err(|e| TargetError::Parse(e.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// Returns this catalog with `overrides` merged in by id.
    ///
    /// An override with an existing id replaces that entry in place. A new id
    /// is appended. The merged catalog is validated as a whole, so a project
    /// target may use a built-in preset.
    ///
    /// # Errors
    ///
    /// See [`TargetError`].
    pub fn with_overrides(mut self, overrides: Self) -> Result<Self, TargetError> {
        for target in overrides.targets {
            match self.targets.iter_mut().find(|t| t.id == target.id) {
                Some(existing) => *existing = target,
                None => self.targets.push(target),
            }
        }
        for preset in overrides.presets {
            match self.presets.iter_mut().find(|p| p.id == preset.id) {
                Some(existing) => *existing = preset,
                None => self.presets.push(preset),
            }
        }
        self.validate()?;
        Ok(self)
    }

    /// Looks up a target by id.
    #[must_use]
    pub fn target(&self, id: &str) -> Option<&TargetProfile> {
        self.targets.iter().find(|t| t.id == id)
    }

    /// The desktop target for the machine Zoid is running on: `macos`,
    /// `windows`, or `linux` for anything else. Used where a project names no
    /// target yet, such as `zoid export`. `None` only for a catalog without
    /// that id; the built-in one always has all three.
    #[must_use]
    pub fn host_desktop(&self) -> Option<&TargetProfile> {
        let id = if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "linux"
        };
        self.target(id)
    }

    /// Looks up a preset by id.
    #[must_use]
    pub fn preset(&self, id: &str) -> Option<&DevicePreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// The presets a target lists, in order. Unknown ids cannot occur in a
    /// validated catalog.
    pub fn presets_for<'a>(
        &'a self,
        target: &'a TargetProfile,
    ) -> impl Iterator<Item = &'a DevicePreset> {
        target.presets.iter().filter_map(|id| self.preset(id))
    }

    /// Checks ids, references, backend support, inputs and geometry.
    ///
    /// # Errors
    ///
    /// The first problem found, as a [`TargetError`].
    pub fn validate(&self) -> Result<(), TargetError> {
        let mut preset_ids = HashSet::new();
        for preset in &self.presets {
            check_id(&preset.id)?;
            if !preset_ids.insert(preset.id.as_str()) {
                return Err(TargetError::DuplicateId(preset.id.clone()));
            }
            let positive = |v: f32| v.is_finite() && v > 0.0;
            let non_negative = |v: f32| v.is_finite() && v >= 0.0;
            if !positive(preset.width)
                || !positive(preset.height)
                || !positive(preset.scale)
                || !preset.safe_area.iter().all(|v| non_negative(*v))
                || !non_negative(preset.corner_radius)
                || !preset.overscan.is_none_or(|o| non_negative(o) && o < 0.5)
            {
                return Err(TargetError::BadGeometry(preset.id.clone()));
            }
        }
        let mut target_ids = HashSet::new();
        for target in &self.targets {
            check_id(&target.id)?;
            if !target_ids.insert(target.id.as_str()) {
                return Err(TargetError::DuplicateId(target.id.clone()));
            }
            if target.input.is_empty() {
                return Err(TargetError::NoInput(target.id.clone()));
            }
            if !target.backend.supports(target.platform) {
                return Err(TargetError::UnsupportedBackend {
                    target: target.id.clone(),
                    backend: target.backend,
                    platform: target.platform,
                });
            }
            if let Some(preset) = target
                .presets
                .iter()
                .find(|p| !preset_ids.contains(p.as_str()))
            {
                return Err(TargetError::UnknownPreset {
                    target: target.id.clone(),
                    preset: preset.clone(),
                });
            }
        }
        Ok(())
    }
}

/// Target and preset ids follow the node-id rules.
fn check_id(id: &str) -> Result<(), TargetError> {
    if crate::zml::is_valid_node_id(id) {
        Ok(())
    } else {
        Err(TargetError::InvalidId(id.to_owned()))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_valid_and_covers_every_form_factor() {
        let catalog = TargetCatalog::builtin();
        for form in [
            FormFactor::Desktop,
            FormFactor::Tablet,
            FormFactor::Phone,
            FormFactor::Watch,
            FormFactor::Tv,
        ] {
            assert!(
                catalog.targets.iter().any(|t| t.form == form),
                "no built-in target for {form:?}"
            );
        }
        for target in &catalog.targets {
            assert!(
                catalog.presets_for(target).next().is_some(),
                "target `{}` has no preview preset",
                target.id
            );
        }
    }

    #[test]
    fn builtin_catalog_covers_every_platform() {
        let catalog = TargetCatalog::builtin();
        for platform in [
            Platform::Macos,
            Platform::Windows,
            Platform::Linux,
            Platform::Web,
            Platform::Ios,
            Platform::Ipados,
            Platform::Android,
            Platform::Watchos,
            Platform::Wearos,
            Platform::Tvos,
            Platform::Androidtv,
        ] {
            assert!(
                catalog.targets.iter().any(|t| t.platform == platform),
                "no built-in target for {platform:?}"
            );
        }
    }

    #[test]
    fn builtin_has_a_host_desktop_target() {
        let catalog = TargetCatalog::builtin();
        let host = catalog.host_desktop().expect("host desktop target");
        assert_eq!(host.form, FormFactor::Desktop);
        assert_eq!(host.backend, Backend::Gpui);
    }

    #[test]
    fn backend_platform_matrix() {
        assert!(Backend::Gpui.supports(Platform::Ios));
        assert!(Backend::Gpui.supports(Platform::Web));
        assert!(!Backend::Gpui.supports(Platform::Watchos));
        assert!(!Backend::Gpui.supports(Platform::Androidtv));
        assert!(Backend::Swiftui.supports(Platform::Tvos));
        assert!(!Backend::Swiftui.supports(Platform::Android));
        assert!(Backend::Compose.supports(Platform::Wearos));
        assert!(!Backend::Compose.supports(Platform::Ios));
    }

    #[test]
    fn rejects_gpui_on_watch() {
        let err = TargetCatalog::from_toml(
            r#"
            [[targets]]
            id = "w"
            platform = "watchos"
            form = "watch"
            input = ["crown"]
            backend = "gpui"
            "#,
        )
        .expect_err("gpui cannot build for watchOS");
        assert!(
            matches!(err, TargetError::UnsupportedBackend { .. }),
            "{err}"
        );
    }

    #[test]
    fn rejects_unknown_preset_duplicate_ids_and_bad_geometry() {
        let unknown = TargetCatalog::from_toml(
            r#"
            [[targets]]
            id = "t"
            platform = "ios"
            form = "phone"
            input = ["touch"]
            backend = "gpui"
            presets = ["nope"]
            "#,
        );
        assert!(matches!(unknown, Err(TargetError::UnknownPreset { .. })));

        let dup = TargetCatalog::from_toml(
            r#"
            [[presets]]
            id = "p"
            name = "P"
            width = 1.0
            height = 1.0
            scale = 1.0
            [[presets]]
            id = "p"
            name = "P again"
            width = 1.0
            height = 1.0
            scale = 1.0
            "#,
        );
        assert_eq!(dup, Err(TargetError::DuplicateId("p".to_owned())));

        let bad = TargetCatalog::from_toml(
            r#"
            [[presets]]
            id = "p"
            name = "P"
            width = 0.0
            height = 1.0
            scale = 1.0
            "#,
        );
        assert_eq!(bad, Err(TargetError::BadGeometry("p".to_owned())));
    }

    #[test]
    fn rejects_unknown_enum_values() {
        let err = TargetCatalog::from_toml(
            r#"
            [[targets]]
            id = "t"
            platform = "symbian"
            form = "phone"
            input = ["touch"]
            backend = "gpui"
            "#,
        );
        assert!(matches!(err, Err(TargetError::Parse(_))));
    }

    #[test]
    fn project_overrides_replace_by_id_and_append_new() {
        let project = TargetCatalog::from_toml(
            r#"
            [[targets]]
            id = "iphone"
            platform = "ios"
            form = "phone"
            input = ["touch"]
            backend = "swiftui"
            presets = ["kiosk"]

            [[targets]]
            id = "kiosk"
            platform = "ipados"
            form = "tablet"
            input = ["touch"]
            backend = "gpui"
            presets = ["kiosk", "ipad-11"]

            [[presets]]
            id = "kiosk"
            name = "Kiosk"
            width = 1024.0
            height = 768.0
            scale = 2.0
            "#,
        );
        // The project file alone references a built-in preset, so it is only
        // valid once merged.
        assert!(matches!(project, Err(TargetError::UnknownPreset { .. })));

        let project: TargetCatalog = toml::from_str(
            r#"
            [[targets]]
            id = "iphone"
            platform = "ios"
            form = "phone"
            input = ["touch"]
            backend = "swiftui"
            presets = ["kiosk"]

            [[targets]]
            id = "kiosk"
            platform = "ipados"
            form = "tablet"
            input = ["touch"]
            backend = "gpui"
            presets = ["kiosk", "ipad-11"]

            [[presets]]
            id = "kiosk"
            name = "Kiosk"
            width = 1024.0
            height = 768.0
            scale = 2.0
            "#,
        )
        .expect("parses");
        let builtin = TargetCatalog::builtin();
        let builtin_len = builtin.targets.len();
        let merged = builtin.with_overrides(project).expect("valid after merge");
        assert_eq!(merged.targets.len(), builtin_len + 1);
        assert_eq!(merged.target("iphone").unwrap().backend, Backend::Swiftui);
        assert_eq!(
            merged.targets.iter().position(|t| t.id == "iphone"),
            TargetCatalog::builtin()
                .targets
                .iter()
                .position(|t| t.id == "iphone"),
            "a replaced target keeps its position"
        );
        let kiosk = merged.target("kiosk").unwrap();
        let names: Vec<_> = merged.presets_for(kiosk).map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Kiosk", "iPad (11\")"]);
    }

    #[test]
    fn catalog_roundtrips_through_toml() {
        let catalog = TargetCatalog::builtin();
        let text = toml::to_string(&catalog).expect("serializes");
        assert_eq!(TargetCatalog::from_toml(&text).expect("reparses"), catalog);
    }
}
