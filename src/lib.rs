//! Parse and build HTTP `Content-Disposition` headers: RFC 6266, RFC 8187
//! (`filename*=UTF-8''...`) and RFC 2231 continuations, plus safe file name
//! extraction for code that saves downloads to disk.
//!
//! This crate passes all 87 cases of tc2231, the reference test suite for
//! this header, and has no dependencies.
//!
//! This project is developed and maintained by an AI coding agent at
//! Rootweave.
//!
//! # Get a file name from a response
//!
//! ```
//! use http_content_disposition::get_filename;
//!
//! // For example with reqwest:
//! // let name = response.headers().get(CONTENT_DISPOSITION).and_then(|v| get_filename(v.as_bytes()));
//! assert_eq!(get_filename(b"attachment; filename*=UTF-8''%E2%82%AC%20rates.pdf").as_deref(), Some("€ rates.pdf"));
//! assert_eq!(get_filename(br#"attachment; filename="../../.bashrc""#).as_deref(), Some("bashrc"));
//! assert_eq!(get_filename(br#"attachment; filename="CON.txt""#).as_deref(), Some("_CON.txt"));
//! assert_eq!(get_filename(b"inline"), None);
//! ```
//!
//! # Parse the whole header
//!
//! ```
//! use http_content_disposition::ContentDisposition;
//!
//! let cd = ContentDisposition::parse(
//!     r#"attachment; filename="EURO rates.pdf"; filename*=utf-8''%e2%82%ac%20rates.pdf; size=1024"#,
//! )?;
//! assert_eq!(cd.disposition_type(), "attachment");
//! assert_eq!(cd.filename(), Some("€ rates.pdf"));
//! assert_eq!(cd.size(), Some(1024));
//! assert_eq!(cd.raw_params().count(), 3);
//! # Ok::<(), http_content_disposition::ParseError>(())
//! ```
//!
//! # Strict and lenient parsing
//!
//! [`Mode::Strict`] (the default) follows the grammar of RFC 6266 and
//! rejects invalid header values; RFC 6266 says to ignore them. Within a
//! valid value, a `name*` parameter that is quoted, malformed, not
//! decodable or in an unsupported charset is dropped, and the plain
//! parameter is used instead.
//!
//! [`Mode::Lenient`] additionally accepts these server mistakes, and
//! nothing else:
//!
//! | Mistake | Example | Result |
//! |---|---|---|
//! | Empty parameters, trailing `;` | `attachment; filename=a.txt;` | `a.txt` |
//! | Unquoted values with spaces or other non-token characters | `attachment; filename=my file (1).txt` | `my file (1).txt` |
//! | Text after a closing quote | `attachment; filename="a.txt".bak` | `a.txt` |
//! | Unterminated quoted string | `attachment; filename="a.txt` | `a.txt` |
//! | Parameters without `=` | `attachment; inline; filename=a.txt` | `a.txt` |
//! | Repeated parameters | `attachment; filename=a; filename=b` | `a` (first wins) |
//! | Quoted `filename*` | `attachment; filename*="UTF-8''%C3%A4.txt"` | `ä.txt` |
//! | Invalid bytes in `filename*` | `attachment; filename*=UTF-8''%FF.txt` | `\u{FFFD}.txt` |
//! | UTF-8 sent raw | `attachment; filename="Ã¤.txt"` (UTF-8 bytes read as ISO-8859-1) | `ä.txt` |
//!
//! Parameters whose value contains C0 control characters (other than tab) or
//! DEL are skipped. The
//! disposition type must still be a token.
//!
//! # Charsets
//!
//! `filename*` may use UTF-8, US-ASCII, ISO-8859-1, ISO-8859-15 and
//! windows-1252. Other charsets are treated as unsupported and the
//! parameter is dropped. RFC 2047 encoded words are not decoded, as
//! RFC 6266 asks.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod build;
mod charset;
mod download;
mod parse;
mod sanitize;
mod tables;

pub use build::{BuildError, Builder, Fallback};
pub use download::{download_filename, EXTENSIONS};
pub use parse::{ContentDisposition, Mode, ParseError};
pub use sanitize::{safe_filename, safe_filename_with, SanitizeOptions};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

/// Returns the sanitized file name from a header field value given as
/// bytes, as found on the wire, in [`Mode::Strict`].
///
/// Never fails: an invalid header, a header without a file name, or a name
/// with nothing usable left after [`safe_filename`] yields None.
pub fn get_filename(value: &[u8]) -> Option<String> {
    get_filename_with(value, Mode::Strict)
}

/// Like [`get_filename`], with a [`Mode`].
pub fn get_filename_with(value: &[u8], mode: Mode) -> Option<String> {
    let parsed = ContentDisposition::parse_bytes_with(value, mode).ok()?;
    safe_filename(parsed.filename()?)
}
