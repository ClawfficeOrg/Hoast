//! ZML — Zoid Markup Language.
//!
//! ZML is a TOML-based document format for describing GPUI component trees.
//! A ZML document captures:
//!
//! - Window root configuration (title, bounds).
//! - A recursive tree of component [`ZmlNode`]s with typed [`ZmlProp`]s and
//!   [`ZmlEventHandler`]s.
//! - Design-token [`ThemeOverride`]s scoped to the document.
//! - Named [`ZmlSlot`]s for content injection.
//! - Reactive data [`ZmlBinding`]s wired from the host application.
//!
//! # Quick start
//!
//! ```
//! use zoid_core::zml::ZmlDocument;
//!
//! let toml = r#"
//! zml_version = "1"
//! window_title = "Hello"
//!
//! [root]
//! component_type = "Window"
//! "#;
//!
//! let doc = ZmlDocument::from_toml(toml).unwrap();
//! assert_eq!(doc.root.component_type, "Window");
//! ```

pub mod document;
pub mod error;
pub mod event_handler;
pub mod node;
pub mod prop;
pub mod slot;
pub mod theme_override;

pub use document::{WindowBoundsConfig, ZML_VERSION, ZmlDocument};
pub use error::{ZmlError, ZmlErrorKind, ZmlResult};
pub use event_handler::ZmlEventHandler;
pub use node::ZmlNode;
pub use prop::{ZmlProp, ZmlValue};
pub use slot::{ZmlBinding, ZmlSlot};
pub use theme_override::{MAX_THEME_PATH_DEPTH, ThemeOverride};
