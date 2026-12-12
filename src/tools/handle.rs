//! Tab handles: `b<profile>t<tab>`, such as `b1t42`.
//!
//! Each browser profile runs its own extension instance, which numbers its own
//! tabs, so tab 42 names a different page in each profile. The handle carries
//! the profile, and no tool takes a profile argument. Handles are read out of
//! `tabs_context`, never composed by hand.

use std::fmt;

use serde_json::Value;

use super::args::InputError;

/// A profile-qualified tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabHandle {
    /// The number of the browser profile, as in its host handle `b1`.
    pub browser: u32,
    /// The tab id as that profile's browser knows it.
    pub tab: u64,
}

impl fmt::Display for TabHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b{}t{}", self.browser, self.tab)
    }
}

/// Digits `0`-`9` only: `parse` alone would also take a leading `+`.
fn ascii_digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The number in a profile handle such as `b1`.
pub fn parse_browser(text: &str) -> Option<u32> {
    ascii_digits(text.strip_prefix('b')?)
}

impl TabHandle {
    /// Parses the canonical form; `None` for anything else. Whether the
    /// profile is connected is the bridge's answer, not this one's.
    pub fn parse(text: &str) -> Option<Self> {
        let body = text.strip_prefix('b')?;
        let (browser, tab) = body.split_once('t')?;
        Some(Self {
            browser: ascii_digits(browser)?,
            tab: ascii_digits(tab)?,
        })
    }

    /// Reads a tool's `tabId` argument. `None` means the caller named no tab.
    ///
    /// # Errors
    ///
    /// When `tabId` is present and not a handle, including a bare number.
    pub fn resolve(value: Option<&Value>) -> Result<Option<Self>, InputError> {
        let Some(value) = value.filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        let Some(text) = value.as_str() else {
            return Err(InputError::new(
                "tabId must be a tab handle such as \"b1t42\", not a number. Call tabs_context \
                 for current handles. Each browser profile numbers its own tabs, so a bare \
                 number names a different tab in each one.",
            ));
        };
        Self::parse(text).map(Some).ok_or_else(|| {
            InputError(format!(
                "tabId \"{text}\" is not a tab handle. Handles look like b1t42, meaning tab 42 \
                 of browser profile b1, and come from tabs_context."
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_canonical_handles() {
        assert_eq!(
            TabHandle::parse("b1t42"),
            Some(TabHandle {
                browser: 1,
                tab: 42
            })
        );
        assert_eq!(TabHandle::parse("b12t7").unwrap().to_string(), "b12t7");
    }

    #[test]
    fn refuses_anything_else() {
        for bad in [
            "",
            "b",
            "bt",
            "b1t",
            "bt5",
            "p0t5",
            "b-1t5",
            "b+1t5",
            "b1t+5",
            "b1t5x",
            "b1 t5",
            "b1t٣",
            "42",
            "b1t99999999999999999999999",
        ] {
            assert_eq!(TabHandle::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn resolve_refuses_numbers_and_reads_null_as_absent() {
        assert_eq!(TabHandle::resolve(None), Ok(None));
        assert_eq!(TabHandle::resolve(Some(&Value::Null)), Ok(None));
        assert!(TabHandle::resolve(Some(&json!(42))).is_err());
        assert!(TabHandle::resolve(Some(&json!("t42"))).is_err());
    }

    #[test]
    fn parses_browser_handles() {
        assert_eq!(parse_browser("b3"), Some(3));
        assert_eq!(parse_browser("b"), None);
        assert_eq!(parse_browser("x3"), None);
    }
}
