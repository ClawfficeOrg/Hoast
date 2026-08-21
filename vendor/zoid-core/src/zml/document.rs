//! ZML document root type and TOML round-trip helpers.

use serde::{Deserialize, Serialize};

use crate::zml::error::{ZmlError, ZmlResult};
use crate::zml::node::ZmlNode;
use crate::zml::slot::{ZmlBinding, ZmlSlot};
use crate::zml::theme_override::ThemeOverride;

/// The schema version written into every ZML document.
pub const ZML_VERSION: &str = "1";

fn default_zml_version() -> String {
    ZML_VERSION.to_owned()
}

/// Optional window geometry configuration within a ZML document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowBoundsConfig {
    /// Initial window width in logical pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Initial window height in logical pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// Whether the window should start maximized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximized: Option<bool>,
}

/// A complete ZML document describing a GPUI component tree.
///
/// ZML documents are stored as TOML with a `.zml` extension.  The
/// `zml_version` field enables forward-compatibility: parsers that encounter
/// an unknown version should emit a warning rather than fail hard.
///
/// # Example (TOML)
///
/// ```toml
/// zml_version = "1"
/// window_title = "My App"
///
/// [root]
/// component_type = "Window"
///
/// [[root.children]]
/// component_type = "Button"
///
/// [[root.children.props]]
/// name = "label"
/// type = "String"
/// value = "Click me"
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZmlDocument {
    /// ZML schema version for forward-compatibility.
    #[serde(default = "default_zml_version")]
    pub zml_version: String,

    /// Optional window title displayed in the OS title bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_title: Option<String>,

    /// Optional initial window geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_bounds: Option<WindowBoundsConfig>,

    /// The root component node of the UI tree.
    pub root: ZmlNode,

    /// Design-token overrides scoped to this document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_overrides: Option<Vec<ThemeOverride>>,

    /// Named slots declared for use by child components.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slots: Option<Vec<ZmlSlot>>,

    /// Data bindings wired from the host application into the component tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bindings: Option<Vec<ZmlBinding>>,
}

impl ZmlDocument {
    /// Deserializes a `ZmlDocument` from a TOML string.
    ///
    /// # Errors
    ///
    /// Returns [`ZmlError`] with kind `TomlParse` if the input is not valid
    /// TOML or does not match the `ZmlDocument` schema.
    pub fn from_toml(input: &str) -> ZmlResult<Self> {
        toml::from_str(input).map_err(ZmlError::from)
    }

    /// Serializes this document to a TOML string.
    ///
    /// # Errors
    ///
    /// Returns [`ZmlError`] with kind `TomlSerialize` if serialization fails.
    pub fn to_toml(&self) -> ZmlResult<String> {
        toml::to_string(self).map_err(ZmlError::from)
    }
}

impl Default for ZmlDocument {
    fn default() -> Self {
        Self {
            zml_version: ZML_VERSION.to_owned(),
            window_title: None,
            window_bounds: None,
            root: ZmlNode {
                component_type: "Window".to_owned(),
                ..ZmlNode::default()
            },
            theme_overrides: None,
            slots: None,
            bindings: None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::zml::event_handler::ZmlEventHandler;
    use crate::zml::node::ZmlNode;
    use crate::zml::prop::{ZmlProp, ZmlValue};
    use crate::zml::slot::{ZmlBinding, ZmlSlot};
    use crate::zml::theme_override::ThemeOverride;

    fn roundtrip(doc: &ZmlDocument) -> ZmlDocument {
        let toml = doc.to_toml().expect("serialize");
        ZmlDocument::from_toml(&toml).expect("deserialize")
    }

    #[test]
    fn minimal_document_roundtrips() {
        let doc = ZmlDocument::default();
        assert_eq!(roundtrip(&doc), doc);
    }

    #[test]
    fn full_document_roundtrips() {
        let button = ZmlNode {
            component_type: "Button".to_owned(),
            props: Some(vec![
                ZmlProp::new("label", ZmlValue::String("Submit".to_owned())).expect("valid"),
                ZmlProp::new("size", ZmlValue::Number(14.0)).expect("valid"),
            ]),
            children: Some(vec![ZmlNode {
                component_type: "Icon".to_owned(),
                props: Some(vec![
                    ZmlProp::new("name", ZmlValue::String("send".to_owned())).expect("valid"),
                ]),
                children: None,
                event_handlers: None,
                slot_name: Some("icon".to_owned()),
            }]),
            event_handlers: Some(vec![
                ZmlEventHandler::new("click", Some("handle_submit".to_owned()), None, None)
                    .expect("valid"),
            ]),
            slot_name: None,
        };

        let doc = ZmlDocument {
            zml_version: ZML_VERSION.to_owned(),
            window_title: Some("Demo App".to_owned()),
            window_bounds: Some(WindowBoundsConfig {
                width: Some(800.0),
                height: Some(600.0),
                maximized: None,
            }),
            root: ZmlNode {
                component_type: "Window".to_owned(),
                props: None,
                children: Some(vec![button]),
                event_handlers: None,
                slot_name: None,
            },
            theme_overrides: Some(vec![
                ThemeOverride::new(
                    vec!["color".to_owned(), "accent".to_owned()],
                    ZmlValue::String("#7c3aed".to_owned()),
                )
                .expect("valid"),
            ]),
            slots: Some(vec![
                ZmlSlot::new("footer", Some("Footer content area".to_owned()), None)
                    .expect("valid"),
            ]),
            bindings: Some(vec![
                ZmlBinding::new("counter", "u32", Some(ZmlValue::Number(0.0))).expect("valid"),
            ]),
        };

        assert_eq!(roundtrip(&doc), doc);
    }

    #[test]
    fn version_field_is_preserved() {
        let doc = ZmlDocument::default();
        let back = roundtrip(&doc);
        assert_eq!(back.zml_version, ZML_VERSION);
    }
}
