//! ZML event handler declarations.

use serde::{Deserialize, Serialize};

use crate::zml::error::{ZmlError, ZmlErrorKind, ZmlResult};

/// An event handler attached to a ZML component node.
///
/// Either `action_id` or `handler_code` must be present; both may be present
/// simultaneously (the code generator will prefer `handler_code`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ZmlEventHandler {
    /// The event name that triggers this handler (e.g. `"click"`, `"change"`).
    pub event_type: String,

    /// An opaque action identifier that the host application dispatches.
    ///
    /// Mutually supplementary with `handler_code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,

    /// Inline closure source used by the code generator.
    ///
    /// Stored as an opaque string; never compiled or evaluated during parsing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler_code: Option<String>,

    /// Parameter names for the handler closure, in declaration order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler_params: Option<Vec<String>>,
}

impl ZmlEventHandler {
    /// Creates a new `ZmlEventHandler`, returning an error if neither
    /// `action_id` nor `handler_code` is provided.
    pub fn new(
        event_type: impl Into<String>,
        action_id: Option<String>,
        handler_code: Option<String>,
        handler_params: Option<Vec<String>>,
    ) -> ZmlResult<Self> {
        if action_id.is_none() && handler_code.is_none() {
            return Err(ZmlError::new(
                ZmlErrorKind::MissingEventHandler,
                "event handler must have either action_id or handler_code",
            ));
        }
        Ok(Self {
            event_type: event_type.into(),
            action_id,
            handler_code,
            handler_params,
        })
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn roundtrip(h: &ZmlEventHandler) -> ZmlEventHandler {
        let s = toml::to_string(h).expect("serialize");
        toml::from_str(&s).expect("deserialize")
    }

    #[test]
    fn action_id_handler_roundtrips() {
        let h =
            ZmlEventHandler::new("click", Some("do_submit".to_owned()), None, None).expect("valid");
        assert_eq!(roundtrip(&h), h);
    }

    #[test]
    fn handler_code_roundtrips() {
        let h = ZmlEventHandler::new(
            "change",
            None,
            Some("|cx, val| cx.emit(CounterEvent::Set(val))".to_owned()),
            Some(vec!["cx".to_owned(), "val".to_owned()]),
        )
        .expect("valid");
        assert_eq!(roundtrip(&h), h);
    }

    #[test]
    fn both_fields_roundtrips() {
        let h = ZmlEventHandler::new(
            "click",
            Some("fallback".to_owned()),
            Some("|cx| cx.emit(Ping)".to_owned()),
            None,
        )
        .expect("valid");
        assert_eq!(roundtrip(&h), h);
    }

    #[test]
    fn missing_both_fields_is_rejected() {
        let err =
            ZmlEventHandler::new("click", None, None, None).expect_err("should fail without body");
        assert_eq!(err.kind(), ZmlErrorKind::MissingEventHandler);
    }
}
