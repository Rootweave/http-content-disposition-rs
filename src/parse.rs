//! Parsing of Content-Disposition header field values: RFC 6266 section 4.1,
//! RFC 8187 ext-values and RFC 2231 section 3 continuations.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use crate::charset::Charset;

/// How strictly [`ContentDisposition::parse_with`] follows the grammar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Follow RFC 6266. Invalid header values are rejected; within a valid
    /// value, `name*` parameters that are quoted, malformed, not decodable or
    /// in an unsupported charset are dropped, as RFC 6266 and RFC 8187 ask.
    #[default]
    Strict,
    /// Also accept common server mistakes; see the crate documentation for
    /// the complete list. The disposition type must still be a token.
    Lenient,
}

/// Error returned for a header field value that cannot be parsed.
///
/// RFC 6266 asks recipients to ignore such a header field, as if it had not
/// been sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    message: &'static str,
    position: usize,
}

impl ParseError {
    /// What was wrong.
    pub fn message(&self) -> &str {
        self.message
    }

    /// The byte offset in the input where the problem was found.
    pub fn position(&self) -> usize {
        self.position
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid Content-Disposition: {} at byte {}",
            self.message, self.position
        )
    }
}

impl std::error::Error for ParseError {}

/// A parsed Content-Disposition header field value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentDisposition {
    disposition_type: String,
    params: BTreeMap<String, String>,
    raw_params: Vec<(String, String)>,
}

impl ContentDisposition {
    /// Parses a header field value in [`Mode::Strict`].
    ///
    /// ```
    /// use http_content_disposition::ContentDisposition;
    ///
    /// let cd = ContentDisposition::parse("attachment; filename*=UTF-8''%E2%82%AC%20rates.pdf").unwrap();
    /// assert_eq!(cd.filename(), Some("€ rates.pdf"));
    /// assert!(cd.is_attachment());
    /// ```
    pub fn parse(value: &str) -> Result<Self, ParseError> {
        Self::parse_with(value, Mode::Strict)
    }

    /// Parses a header field value given as text.
    ///
    /// Characters above U+00FF inside quoted strings are accepted like
    /// `obs-text`, because header values are often decoded as UTF-8 before
    /// they reach this function.
    pub fn parse_with(value: &str, mode: Mode) -> Result<Self, ParseError> {
        let (disposition_type, raw) = Parser {
            text: value.as_bytes(),
            pos: 0,
            mode,
        }
        .run()?;
        let params = resolve(&raw, mode);
        Ok(ContentDisposition {
            disposition_type: disposition_type.to_ascii_lowercase(),
            params,
            raw_params: raw.into_iter().map(|param| (param.name, param.value)).collect(),
        })
    }

    /// Parses a header field value given as bytes, as found on the wire
    /// (for example `http::HeaderValue::as_bytes()`). The bytes are decoded
    /// as ISO-8859-1, as HTTP prescribes.
    pub fn parse_bytes(value: &[u8]) -> Result<Self, ParseError> {
        Self::parse_bytes_with(value, Mode::Strict)
    }

    /// Like [`parse_bytes`](Self::parse_bytes), with a [`Mode`].
    ///
    /// In [`Mode::Lenient`], UTF-8 sent raw in a plain parameter is
    /// recognized, so `filename="Grüße.txt"` sent as UTF-8 bytes yields
    /// `Grüße.txt`.
    pub fn parse_bytes_with(value: &[u8], mode: Mode) -> Result<Self, ParseError> {
        let text: String = value.iter().map(|&byte| char::from(byte)).collect();
        // Each input byte became one char: convert the error position from
        // an offset in `text` back to an offset in `value`.
        Self::parse_with(&text, mode).map_err(|error| ParseError {
            message: error.message,
            position: text
                .get(..error.position)
                .map_or(value.len(), |head| head.chars().count()),
        })
    }

    /// The disposition type in lower case, such as `"attachment"`,
    /// `"inline"` or `"form-data"`.
    pub fn disposition_type(&self) -> &str {
        &self.disposition_type
    }

    /// True for the disposition type `inline`.
    pub fn is_inline(&self) -> bool {
        self.disposition_type == "inline"
    }

    /// True unless the disposition type is `inline`: RFC 6266 section 4.2
    /// tells recipients to handle unknown types like `attachment`.
    pub fn is_attachment(&self) -> bool {
        !self.is_inline()
    }

    /// The file name the sender suggested, decoded but unsanitized.
    ///
    /// This value comes from the network: it may contain path separators,
    /// control characters or names that are dangerous on some file systems.
    /// Pass it through [`safe_filename`](crate::safe_filename) before using
    /// it as a path, or use [`get_filename`](crate::get_filename).
    pub fn filename(&self) -> Option<&str> {
        self.param("filename")
    }

    /// The decoded value of a parameter; `name` is case-insensitive.
    ///
    /// `name*` parameters and continuations (`name*0`, `name*1*`, ...) are
    /// decoded and stored under the base name, with precedence
    /// `name*` > `name*0...` > `name`.
    pub fn param(&self, name: &str) -> Option<&str> {
        if name.bytes().any(|byte| byte.is_ascii_uppercase()) {
            self.params.get(&name.to_ascii_lowercase()).map(String::as_str)
        } else {
            self.params.get(name).map(String::as_str)
        }
    }

    /// All decoded parameters as (lower-case name, value), sorted by name.
    pub fn params(&self) -> impl Iterator<Item = (&str, &str)> {
        self.params.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Every parameter as it appeared in the header, in order, with
    /// lower-case names and undecoded values (quoted strings are unquoted).
    pub fn raw_params(&self) -> impl Iterator<Item = (&str, &str)> {
        self.raw_params
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The `size` parameter (RFC 2183) in bytes, if present and valid.
    pub fn size(&self) -> Option<u64> {
        let value = self.param("size")?;
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        value.parse().ok()
    }
}

struct Param {
    name: String,
    value: String,
    quoted: bool,
}

fn is_tchar(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

fn is_qtext(byte: u8) -> bool {
    // qdtext and the characters allowed in quoted-pair, minus '"' and '\'.
    byte == b'\t' || (b' '..=b'~').contains(&byte) && byte != b'"' && byte != b'\\' || byte >= 0x80
}

fn is_control(char: char) -> bool {
    (char < ' ' && char != '\t') || char == '\x7f'
}

struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
    mode: Mode,
}

impl Parser<'_> {
    fn error(&self, message: &'static str) -> ParseError {
        ParseError {
            message,
            position: self.pos,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.pos).copied()
    }

    fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    fn skip_ows(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn token(&mut self) -> Option<String> {
        let start = self.pos;
        while self.peek().is_some_and(is_tchar) {
            self.pos += 1;
        }
        (self.pos > start).then(|| self.slice(start, self.pos))
    }

    /// The text between two byte offsets that lie on character boundaries.
    fn slice(&self, start: usize, end: usize) -> String {
        String::from_utf8_lossy(&self.text[start..end]).into_owned()
    }

    fn find_semicolon(&self, from: usize) -> usize {
        self.text[from..]
            .iter()
            .position(|&byte| byte == b';')
            .map_or(self.text.len(), |offset| from + offset)
    }

    fn run(mut self) -> Result<(String, Vec<Param>), ParseError> {
        self.skip_ows();
        let disposition_type = self.token().ok_or_else(|| self.error("expected a disposition type"))?;
        self.skip_ows();
        if !self.at_end() && self.peek() != Some(b';') {
            return Err(self.error("expected ';'"));
        }
        let mut params = Vec::new();
        let mut seen = HashSet::new();
        while !self.at_end() {
            // self.peek() == Some(b';')
            self.pos += 1;
            self.skip_ows();
            let param = match self.mode {
                Mode::Strict => self.strict_param()?,
                Mode::Lenient => self.lenient_param(),
            };
            let Some(param) = param else { continue };
            if !seen.insert(param.name.clone()) {
                if self.mode == Mode::Strict {
                    return Err(self.error("parameter appears more than once"));
                }
                continue;
            }
            params.push(param);
        }
        Ok((disposition_type, params))
    }

    fn strict_param(&mut self) -> Result<Option<Param>, ParseError> {
        let name = self.token().ok_or_else(|| self.error("expected a parameter name"))?;
        self.skip_ows();
        let mut drop = false;
        if self.peek() == Some(b'*') && !name.ends_with('*') {
            // "filename *=": whitespace inside the parameter name. The
            // parameter is invalid and dropped; the rest of the header stays.
            self.pos += 1;
            self.skip_ows();
            drop = true;
        }
        if self.peek() != Some(b'=') {
            return Err(self.error("expected '='"));
        }
        self.pos += 1;
        self.skip_ows();
        let quoted = self.peek() == Some(b'"');
        let value = if quoted {
            self.quoted_string()?
        } else {
            self.token()
                .ok_or_else(|| self.error("expected a token or quoted string"))?
        };
        self.skip_ows();
        if !self.at_end() && self.peek() != Some(b';') {
            return Err(self.error("expected ';'"));
        }
        if drop {
            return Ok(None);
        }
        Ok(Some(Param {
            name: name.to_ascii_lowercase(),
            value,
            quoted,
        }))
    }

    fn quoted_string(&mut self) -> Result<String, ParseError> {
        // RFC 9110 section 5.6.4. Bytes of non-ASCII characters are accepted
        // as obs-text, so multi-byte characters are copied whole.
        let start = self.pos;
        self.pos += 1;
        let mut out = Vec::new();
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.pos += 1;
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                b'\\' => {
                    let Some(next) = self.text.get(self.pos + 1).copied() else {
                        break;
                    };
                    if !is_qtext(next) && next != b'"' && next != b'\\' {
                        self.pos += 1;
                        return Err(self.error("invalid character in quoted-pair"));
                    }
                    out.push(next);
                    self.pos += 2;
                }
                _ if is_qtext(byte) => {
                    out.push(byte);
                    self.pos += 1;
                }
                _ => return Err(self.error("invalid character in quoted string")),
            }
        }
        self.pos = start;
        Err(self.error("unterminated quoted string"))
    }

    fn lenient_param(&mut self) -> Option<Param> {
        let end = self.find_semicolon(self.pos);
        let name = self.token();
        self.skip_ows();
        let name = match name {
            Some(name) if self.peek() == Some(b'=') => name,
            _ => {
                // Not a parameter: skip to the next ';'.
                self.pos = end;
                return None;
            }
        };
        self.pos += 1;
        self.skip_ows();
        let quoted = self.peek() == Some(b'"');
        let value = if quoted {
            let value = self.lenient_quoted_string();
            // Skip anything between the closing quote and the next ';'.
            self.pos = self.find_semicolon(self.pos);
            value
        } else {
            let value = self.slice(self.pos, end).trim_matches([' ', '\t']).to_owned();
            self.pos = end;
            value
        };
        if value.chars().any(is_control) {
            return None;
        }
        Some(Param {
            name: name.to_ascii_lowercase(),
            value,
            quoted,
        })
    }

    fn lenient_quoted_string(&mut self) -> String {
        self.pos += 1;
        let mut out = Vec::new();
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.pos += 1;
                    break;
                }
                b'\\' if self.pos + 1 < self.text.len() => {
                    out.push(self.text[self.pos + 1]);
                    self.pos += 2;
                }
                _ => {
                    out.push(byte);
                    self.pos += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

/// An RFC 8187 ext-value split into its parts.
struct ExtValue<'a> {
    charset: Charset,
    chars: &'a str,
}

fn is_attr_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte)
}

fn is_mime_charset_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&+-^_`{}~".contains(&byte)
}

/// True if `chars` matches `*( pct-encoded / attr-char )`.
fn valid_value_chars(chars: &str) -> bool {
    let bytes = chars.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if !(bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit))
            {
                return false;
            }
            i += 3;
        } else if is_attr_char(bytes[i]) {
            i += 1;
        } else {
            return false;
        }
    }
    true
}

/// Splits `charset "'" [ language ] "'" value-chars`, or returns None.
fn split_ext_value(value: &str) -> Option<ExtValue<'_>> {
    let (charset, rest) = value.split_once('\'')?;
    let (language, chars) = rest.split_once('\'')?;
    if charset.is_empty() || !charset.bytes().all(is_mime_charset_char) {
        return None;
    }
    if !language
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return None;
    }
    if !valid_value_chars(chars) {
        return None;
    }
    Some(ExtValue {
        charset: Charset::lookup(charset)?,
        chars,
    })
}

/// Percent-decodes value-chars that passed [`valid_value_chars`].
fn unquote_to_bytes(chars: &str) -> Vec<u8> {
    let bytes = chars.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(hex(bytes[i + 1]) << 4 | hex(bytes[i + 2]));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

fn hex(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        _ => digit - b'A' + 10,
    }
}

fn decode_ext_value(value: &str, quoted: bool, mode: Mode) -> Option<String> {
    if quoted && mode == Mode::Strict {
        return None;
    }
    let ext = split_ext_value(value)?;
    ext.charset.decode(&unquote_to_bytes(ext.chars), mode == Mode::Lenient)
}

/// Combines plain, encoded and continued parameters into decoded values.
fn resolve(raw: &[Param], mode: Mode) -> BTreeMap<String, String> {
    let mut plain = BTreeMap::new();
    let mut extended = BTreeMap::new();
    let mut segments: BTreeMap<&str, BTreeMap<u32, &Param>> = BTreeMap::new();
    let mut broken = HashSet::new();
    for param in raw {
        if let Some((base, index)) = continuation(&param.name) {
            let parts = segments.entry(base).or_default();
            if parts.insert(index, param).is_some() {
                // name*0 and name*0* both present: ambiguous.
                broken.insert(base);
            }
            continue;
        }
        if let Some(base) = param.name.strip_suffix('*').filter(|base| !base.is_empty()) {
            if let Some(decoded) = decode_ext_value(&param.value, param.quoted, mode) {
                extended.insert(base.to_owned(), decoded);
            }
            continue;
        }
        let value = match mode {
            Mode::Strict => param.value.clone(),
            Mode::Lenient => recover_utf8(&param.value),
        };
        plain.insert(param.name.clone(), value);
    }
    for (base, parts) in &segments {
        if broken.contains(base) {
            continue;
        }
        if let Some(decoded) = join_continuation(parts, mode) {
            plain.insert((*base).to_owned(), decoded);
        }
    }
    plain.extend(extended);
    plain
}

/// Splits `name*N` or `name*N*` (N without leading zeros) into (name, N).
fn continuation(name: &str) -> Option<(&str, u32)> {
    let name_without_ext = name.strip_suffix('*').unwrap_or(name);
    let star = name_without_ext.rfind('*')?;
    let (base, index) = (&name_without_ext[..star], &name_without_ext[star + 1..]);
    if base.is_empty() || index.is_empty() || index.len() > 9 || !index.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if index.len() > 1 && index.starts_with('0') {
        return None;
    }
    Some((base, index.parse().ok()?))
}

fn is_encoded_segment(param: &Param) -> bool {
    param.name.ends_with('*')
}

/// Joins RFC 2231 continuation segments, starting at 0 and stopping at a gap.
fn join_continuation(parts: &BTreeMap<u32, &Param>, mode: Mode) -> Option<String> {
    let mut ordered = Vec::new();
    let mut index = 0;
    while let Some(part) = parts.get(&index) {
        ordered.push(*part);
        index += 1;
    }
    let first = ordered.first()?;
    if !is_encoded_segment(first) {
        if ordered.iter().any(|part| is_encoded_segment(part)) {
            return None;
        }
        let joined: String = ordered.iter().map(|part| part.value.as_str()).collect();
        return Some(match mode {
            Mode::Strict => joined,
            Mode::Lenient => recover_utf8(&joined),
        });
    }
    if mode == Mode::Strict && ordered.iter().any(|part| part.quoted && is_encoded_segment(part)) {
        return None;
    }
    let ext = split_ext_value(&first.value)?;
    let mut data = unquote_to_bytes(ext.chars);
    for part in &ordered[1..] {
        if is_encoded_segment(part) {
            if !valid_value_chars(&part.value) {
                return None;
            }
            data.extend(unquote_to_bytes(&part.value));
        } else {
            data.extend(ext.charset.encode(&part.value)?);
        }
    }
    ext.charset.decode(&data, mode == Mode::Lenient)
}

/// Undoes UTF-8 text that was decoded as ISO-8859-1 ("Ã¤" becomes "ä").
pub(crate) fn recover_utf8(value: &str) -> String {
    if value.is_ascii() || value.chars().any(|char| char as u32 > 0xFF) {
        return value.to_owned();
    }
    let bytes: Vec<u8> = value.chars().map(|char| char as u8).collect();
    String::from_utf8(bytes).unwrap_or_else(|_| value.to_owned())
}
