//! Building Content-Disposition header field values.

use std::fmt;

use crate::tables::ASCII_FALLBACK;

/// What to send as the plain `filename` parameter next to `filename*`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Fallback {
    /// An ASCII approximation: accents removed, a few letters such as `ß`
    /// and `æ` transliterated, other characters replaced with `_`.
    #[default]
    Auto,
    /// This text, which must be printable ASCII.
    Custom(String),
    /// No plain `filename` parameter.
    Omit,
}

/// Error returned by [`Builder::build`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildError {
    message: String,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BuildError {}

fn error(message: String) -> BuildError {
    BuildError { message }
}

/// Builds a Content-Disposition header field value.
///
/// A file name that is printable ASCII is sent as a quoted `filename`. Any
/// other file name is sent as an RFC 8187 `filename*` in UTF-8, which all
/// current browsers and HTTP clients understand, preceded by a
/// [`Fallback`] for old clients.
///
/// The result is pure ASCII. Control characters in any value are an error,
/// so a header can never be split or injected. The file name is used as
/// given: it is not reduced to its last path component.
///
/// ```
/// use http_content_disposition::Builder;
///
/// assert_eq!(Builder::attachment().filename("report.pdf").build().unwrap(), r#"attachment; filename="report.pdf""#);
/// assert_eq!(
///     Builder::inline().filename("Grüße.pdf").build().unwrap(),
///     r#"inline; filename="Grusse.pdf"; filename*=UTF-8''Gr%C3%BC%C3%9Fe.pdf"#
/// );
/// assert_eq!(Builder::new("form-data").param("name", "upload").build().unwrap(), r#"form-data; name="upload""#);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Builder {
    disposition_type: String,
    filename: Option<String>,
    fallback: Fallback,
    params: Vec<(String, String)>,
}

impl Builder {
    /// A builder for the given disposition type, which must be a token.
    pub fn new(disposition_type: impl Into<String>) -> Self {
        Builder {
            disposition_type: disposition_type.into(),
            filename: None,
            fallback: Fallback::Auto,
            params: Vec::new(),
        }
    }

    /// A builder for `attachment`.
    pub fn attachment() -> Self {
        Self::new("attachment")
    }

    /// A builder for `inline`.
    pub fn inline() -> Self {
        Self::new("inline")
    }

    /// Sets the file name.
    pub fn filename(mut self, filename: impl Into<String>) -> Self {
        self.filename = Some(filename.into());
        self
    }

    /// Chooses the plain `filename` sent for a non-ASCII file name.
    pub fn fallback(mut self, fallback: Fallback) -> Self {
        self.fallback = fallback;
        self
    }

    /// Adds a parameter, such as `name` for `form-data`. Non-ASCII values
    /// are sent as `name*` in UTF-8.
    pub fn param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.push((name.into(), value.into()));
        self
    }

    /// Returns the header field value.
    pub fn build(&self) -> Result<String, BuildError> {
        if !is_token(&self.disposition_type) {
            return Err(error(format!(
                "disposition type must be a token, not {:?}",
                self.disposition_type
            )));
        }
        let mut parts = vec![self.disposition_type.clone()];
        if let Some(filename) = &self.filename {
            check_value("filename", filename)?;
            if is_printable_ascii(filename) {
                parts.push(format!("filename={}", quote(filename)));
            } else {
                match &self.fallback {
                    Fallback::Auto => parts.push(format!("filename={}", quote(&ascii_fallback(filename)))),
                    Fallback::Custom(text) => {
                        if !is_printable_ascii(text) {
                            return Err(error(format!("fallback must be printable ASCII, not {text:?}")));
                        }
                        parts.push(format!("filename={}", quote(text)));
                    }
                    Fallback::Omit => {}
                }
                parts.push(format!("filename*={}", ext_value(filename)));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for (name, value) in &self.params {
            // A '*' anywhere would make the name an ext-value or RFC 2231
            // continuation (name*0), which parses as a different parameter.
            if !is_token(name) || name.contains('*') {
                return Err(error(format!(
                    "parameter name must be a token without '*', not {name:?}"
                )));
            }
            let lower = name.to_ascii_lowercase();
            if lower == "filename" {
                return Err(error("pass the file name to Builder::filename".to_owned()));
            }
            if !seen.insert(lower) {
                return Err(error(format!(
                    "parameter {name:?} appears more than once (names are case-insensitive)"
                )));
            }
            check_value(name, value)?;
            if is_printable_ascii(value) {
                parts.push(format!("{name}={}", quote(value)));
            } else {
                parts.push(format!("{name}*={}", ext_value(value)));
            }
        }
        Ok(parts.join("; "))
    }
}

fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

fn check_value(name: &str, value: &str) -> Result<(), BuildError> {
    match value.chars().find(|char| char.is_control()) {
        Some(char) => Err(error(format!("{name} contains the control character {char:?}"))),
        None => Ok(()),
    }
}

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|byte| (b' '..=b'~').contains(&byte))
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn ext_value(text: &str) -> String {
    let mut out = String::from("UTF-8''");
    for &byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn ascii_fallback(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for char in text.chars() {
        if (' '..='~').contains(&char) {
            out.push(char);
        } else if let Ok(index) = ASCII_FALLBACK.binary_search_by_key(&char, |&(from, _)| from) {
            out.push_str(ASCII_FALLBACK[index].1);
        } else {
            out.push('_');
        }
    }
    out
}
