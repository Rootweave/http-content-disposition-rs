//! Turning an untrusted file name into one that is safe to save under.

/// Characters that Windows does not allow in file names, plus the path
/// separators of all common systems.
const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Bidirectional formatting characters can disguise an extension, as in
/// "invoice\u{202e}gpj.exe", which displays as "invoiceexe.jpg".
const BIDI: &[char] = &[
    '\u{061c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}',
    '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Characters stripped from both ends of a name.
const STRIP: &[char] = &[' ', '.', '\t', '\n', '\r', '\u{b}', '\u{c}', '\u{a0}', '\u{3000}'];

fn is_removed(char: char) -> bool {
    char.is_control() || BIDI.contains(&char) || matches!(char, '\u{2028}' | '\u{2029}' | '\u{feff}')
}

/// Options for [`safe_filename_with`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SanitizeOptions {
    /// Replaces each character that Windows forbids (`< > : " | ? *`).
    /// Must not itself contain a character that sanitizing removes or
    /// replaces, nor start or end with a dot or whitespace.
    pub replacement: String,
    /// The maximum length of the result in bytes of UTF-8.
    pub max_bytes: usize,
}

impl Default for SanitizeOptions {
    fn default() -> Self {
        SanitizeOptions {
            replacement: "_".to_owned(),
            max_bytes: 255,
        }
    }
}

/// Returns a version of `name` that is safe to use as a file name, or None
/// if nothing usable is left.
///
/// The result is a single path component that is valid on Windows, macOS
/// and Linux:
///
/// - Any directory part is removed: everything up to the last `/` or `\`
///   is dropped, so `"../../etc/passwd"` becomes `"passwd"`.
/// - Control characters (C0 and C1), bidirectional formatting characters,
///   U+2028, U+2029 and U+FEFF are removed.
/// - The characters `< > : " | ? *` are replaced with `_`.
/// - Leading and trailing dots and whitespace are removed, so the result is
///   never `.`, `..` or a hidden dot file.
/// - Windows device names such as `CON`, `NUL.txt` or `com1.tar.gz` get
///   `_` prepended.
/// - The name is shortened to at most 255 bytes of UTF-8, keeping the
///   extension where possible and never splitting a character.
///
/// Unlike the Python package of the same name, this crate does not
/// normalize to Unicode NFC, because the Rust standard library has no
/// normalization tables.
///
/// ```
/// use http_content_disposition::safe_filename;
///
/// assert_eq!(safe_filename("../../.bashrc").as_deref(), Some("bashrc"));
/// assert_eq!(safe_filename("CON.txt").as_deref(), Some("_CON.txt"));
/// assert_eq!(safe_filename(".."), None);
/// ```
pub fn safe_filename(name: &str) -> Option<String> {
    sanitize(name, "_", 255)
}

/// Like [`safe_filename`], with a custom replacement and length limit.
///
/// # Panics
///
/// If `options.replacement` is unsafe (see [`SanitizeOptions`]) or
/// `options.max_bytes` is zero.
pub fn safe_filename_with(name: &str, options: &SanitizeOptions) -> Option<String> {
    let replacement = options.replacement.as_str();
    assert!(
        !replacement
            .chars()
            .any(|char| is_removed(char) || FORBIDDEN.contains(&char))
            && replacement.trim_matches(STRIP) == replacement,
        "unsafe replacement {replacement:?}"
    );
    assert!(options.max_bytes > 0, "max_bytes must be positive");
    sanitize(name, replacement, options.max_bytes)
}

fn sanitize(name: &str, replacement: &str, max_bytes: usize) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut cleaned = String::with_capacity(last.len());
    for char in last.chars() {
        if is_removed(char) {
            continue;
        }
        if FORBIDDEN.contains(&char) {
            cleaned.push_str(replacement);
        } else {
            cleaned.push(char);
        }
    }
    let truncated = truncate(cleaned.trim_matches(STRIP), max_bytes);
    let name = truncated.trim_matches(STRIP);
    if name.is_empty() {
        return None;
    }
    if is_reserved(name) {
        // Device names are at least three bytes long, so max_bytes >= 3 here.
        let rest = truncate(name, max_bytes - 1);
        return Some(format!("_{}", rest.trim_end_matches(STRIP)));
    }
    Some(name.to_owned())
}

fn is_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        _ => {
            let mut chars = stem.chars();
            let prefix: String = chars.by_ref().take(3).collect();
            let rest: Vec<char> = chars.collect();
            (prefix == "COM" || prefix == "LPT")
                && rest.len() == 1
                && (rest[0].is_ascii_digit() || matches!(rest[0], '\u{b9}' | '\u{b2}' | '\u{b3}'))
        }
    }
}

/// Shortens to at most max_bytes of UTF-8, keeping a short extension.
fn truncate(name: &str, max_bytes: usize) -> String {
    if name.len() <= max_bytes {
        return name.to_owned();
    }
    if let Some(dot) = name.rfind('.') {
        let extension = &name[dot..]; // including the dot
        if dot > 0 && extension.len() < max_bytes / 2 {
            let stem = cut(&name[..dot], max_bytes - extension.len()).trim_end_matches(STRIP);
            return format!("{stem}{extension}");
        }
    }
    cut(name, max_bytes).to_owned()
}

/// The longest prefix of at most max_bytes that ends on a character boundary.
fn cut(text: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
