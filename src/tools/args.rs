//! Reading optional arguments without losing a wrong one.
//!
//! `args.get("x").and_then(Value::as_str)` cannot tell a missing key from one
//! of the wrong type: both are `None`. So `select_tab {bringToFront: "false"}`
//! would bring the tab to the front. These return `None` only when the key is
//! absent or an explicit null, and fail when it is there with the wrong type,
//! so a typo is reported before anything acts on it.

use std::fmt;

use serde_json::{Map, Value};

/// A tool call's arguments: a JSON object (a `Dictionary<string, JsonNode>`).
pub type Args = Map<String, Value>;

/// Arguments the tool cannot run with. Reported as `invalid_input` with
/// recovery `fix_input`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputError(pub String);

impl InputError {
    /// An error with this message.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The value of `key`, unless it is absent or null.
pub fn present<'a>(key: &str, args: &'a Args) -> Option<&'a Value> {
    args.get(key).filter(|v| !v.is_null())
}

/// An optional string.
///
/// # Errors
///
/// When `key` is present and not a string.
pub fn optional_string<'a>(key: &str, args: &'a Args) -> Result<Option<&'a str>, InputError> {
    present(key, args)
        .map(|v| {
            v.as_str()
                .ok_or_else(|| InputError(format!("{key} must be a string")))
        })
        .transpose()
}

/// An optional boolean.
///
/// # Errors
///
/// When `key` is present and not a boolean; `"false"` is not one.
pub fn optional_bool(key: &str, args: &Args) -> Result<Option<bool>, InputError> {
    present(key, args)
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| InputError(format!("{key} must be a boolean")))
        })
        .transpose()
}

/// A whole number, also from a whole-valued float such as `800.0`, which is
/// how some clients send every number. `800.5` is refused, not rounded.
pub fn as_integer(value: &Value) -> Option<i64> {
    if let Some(i) = value.as_i64() {
        return Some(i);
    }
    let f = value.as_f64()?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "only the bound is rounded, to just above it"
    )]
    let fits = f.is_finite() && f.fract() == 0.0 && f.abs() <= i64::MAX as f64;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "checked whole and in range above"
    )]
    fits.then_some(f as i64)
}

/// A finite number.
pub fn as_number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|f| f.is_finite())
}

/// An optional integer.
///
/// # Errors
///
/// When `key` is present and not a whole number.
pub fn optional_int(key: &str, args: &Args) -> Result<Option<i64>, InputError> {
    present(key, args)
        .map(|v| as_integer(v).ok_or_else(|| InputError(format!("{key} must be an integer"))))
        .transpose()
}

/// An optional finite number.
///
/// # Errors
///
/// When `key` is present and not a finite number.
pub fn optional_number(key: &str, args: &Args) -> Result<Option<f64>, InputError> {
    present(key, args)
        .map(|v| as_number(v).ok_or_else(|| InputError(format!("{key} must be a number"))))
        .transpose()
}

/// A positive integer, for counts and caps that mean nothing at zero. A value
/// above `maximum` is brought down to it rather than refused: the caller
/// asked for as much as it can get.
///
/// # Errors
///
/// When `key` is present and not a positive integer.
pub fn optional_positive_int(
    key: &str,
    args: &Args,
    maximum: i64,
) -> Result<Option<i64>, InputError> {
    let Some(int) = optional_int(key, args)? else {
        return Ok(None);
    };
    if int <= 0 {
        return Err(InputError(format!(
            "Invalid {key}: {int}. Use a positive integer."
        )));
    }
    Ok(Some(int.min(maximum)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(v: &Value) -> Args {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn absent_and_null_read_as_none() {
        let a = args(&json!({"x": null}));
        assert_eq!(optional_string("x", &a), Ok(None));
        assert_eq!(optional_bool("y", &a), Ok(None));
    }

    #[test]
    fn wrong_types_are_refused_not_ignored() {
        let a = args(&json!({"b": "false", "s": 5, "i": 1.5, "n": "1"}));
        assert!(optional_bool("b", &a).is_err());
        assert!(optional_string("s", &a).is_err());
        assert!(optional_int("i", &a).is_err());
        assert!(optional_number("n", &a).is_err());
    }

    #[test]
    fn whole_floats_are_integers() {
        let a = args(&json!({"i": 800.0}));
        assert_eq!(optional_int("i", &a), Ok(Some(800)));
    }

    #[test]
    fn positive_ints_clamp_and_refuse_zero() {
        let a = args(&json!({"big": 5_000_000, "zero": 0}));
        assert_eq!(optional_positive_int("big", &a, 1000), Ok(Some(1000)));
        assert!(optional_positive_int("zero", &a, 1000).is_err());
    }
}
