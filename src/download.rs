//! Choosing the file name for a download, as browsers and download tools do.

use crate::{safe_filename, ContentDisposition, Mode};

/// Extensions for common media types, sorted by media type. Types the
/// operating system runs as programs (executables, scripts, installers) and
/// the legacy Office formats that carry macros (.doc, .xls, .ppt) are left out
/// on purpose; .html and .svg are included, as browsers name downloads the
/// same way. The same table as the Python package.
pub static EXTENSIONS: &[(&str, &str)] = &[
    ("application/epub+zip", ".epub"),
    ("application/geo+json", ".geojson"),
    ("application/gzip", ".gz"),
    ("application/json", ".json"),
    ("application/ld+json", ".jsonld"),
    ("application/pdf", ".pdf"),
    ("application/rtf", ".rtf"),
    ("application/sql", ".sql"),
    ("application/toml", ".toml"),
    ("application/vnd.apache.parquet", ".parquet"),
    ("application/vnd.oasis.opendocument.presentation", ".odp"),
    ("application/vnd.oasis.opendocument.spreadsheet", ".ods"),
    ("application/vnd.oasis.opendocument.text", ".odt"),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ".pptx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ".xlsx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ".docx",
    ),
    ("application/vnd.rar", ".rar"),
    ("application/wasm", ".wasm"),
    ("application/x-7z-compressed", ".7z"),
    ("application/x-bzip2", ".bz2"),
    ("application/x-gzip", ".gz"),
    ("application/x-tar", ".tar"),
    ("application/x-xz", ".xz"),
    ("application/xml", ".xml"),
    ("application/yaml", ".yaml"),
    ("application/zip", ".zip"),
    ("application/zstd", ".zst"),
    ("audio/aac", ".aac"),
    ("audio/flac", ".flac"),
    ("audio/mp4", ".m4a"),
    ("audio/mpeg", ".mp3"),
    ("audio/ogg", ".ogg"),
    ("audio/opus", ".opus"),
    ("audio/wav", ".wav"),
    ("audio/webm", ".weba"),
    ("audio/x-wav", ".wav"),
    ("font/otf", ".otf"),
    ("font/ttf", ".ttf"),
    ("font/woff", ".woff"),
    ("font/woff2", ".woff2"),
    ("image/avif", ".avif"),
    ("image/bmp", ".bmp"),
    ("image/gif", ".gif"),
    ("image/heic", ".heic"),
    ("image/jpeg", ".jpg"),
    ("image/png", ".png"),
    ("image/svg+xml", ".svg"),
    ("image/tiff", ".tiff"),
    ("image/vnd.microsoft.icon", ".ico"),
    ("image/webp", ".webp"),
    ("image/x-icon", ".ico"),
    ("text/calendar", ".ics"),
    ("text/css", ".css"),
    ("text/csv", ".csv"),
    ("text/html", ".html"),
    ("text/markdown", ".md"),
    ("text/plain", ".txt"),
    ("text/tab-separated-values", ".tsv"),
    ("text/vcard", ".vcf"),
    ("text/xml", ".xml"),
    ("video/mp4", ".mp4"),
    ("video/ogg", ".ogv"),
    ("video/quicktime", ".mov"),
    ("video/webm", ".webm"),
    ("video/x-matroska", ".mkv"),
    ("video/x-msvideo", ".avi"),
];

/// URL schemes whose "path" is not a file name.
const NO_PATH_SCHEMES: &[&str] = &["data", "blob", "javascript", "about", "mailto"];

/// Chooses a safe file name for a download, the way browsers do.
///
/// The candidates, in order:
///
/// 1. the file name in `content_disposition` (raw header bytes, parsed in
///    `mode`);
/// 2. the last segment of the URL path, percent-decoded as UTF-8 (`/` and
///    `\` inside it become `_`); the query and fragment are ignored, and so
///    are `data:`, `blob:` and similar URLs. As in browsers (WHATWG URL
///    Standard), `\` counts as `/` in http(s), ws(s), ftp and file URLs and
///    in relative references, any slashes after `https:` precede the host,
///    and tabs and newlines are removed;
/// 3. `default`.
///
/// The first candidate that [`safe_filename`] leaves non-empty wins and is
/// returned sanitized. If it has no extension and `content_type` is one of
/// the common types in [`EXTENSIONS`], that extension is appended.
/// Extensions for executables, scripts and macro-capable legacy Office
/// formats are never added.
///
/// ```
/// use http_content_disposition::{download_filename, Mode};
///
/// let name = |url, cd: Option<&[u8]>, ct| download_filename(Some(url), cd, ct, "download", Mode::Strict);
/// assert_eq!(name("https://example.com/files/Q3%20report.pdf?sig=abc", None, None), "Q3 report.pdf");
/// assert_eq!(name("https://example.com/get?id=7", Some(br#"attachment; filename="data.csv""#), None), "data.csv");
/// assert_eq!(name("https://example.com/export", None, Some("application/pdf")), "export.pdf");
/// assert_eq!(name("https://example.com/", None, None), "download");
/// ```
///
/// # Panics
///
/// If `default` is not a safe file name, that is, if [`safe_filename`] would
/// change it.
pub fn download_filename(
    url: Option<&str>,
    content_disposition: Option<&[u8]>,
    content_type: Option<&str>,
    default: &str,
    mode: Mode,
) -> String {
    assert!(
        safe_filename(default).as_deref() == Some(default),
        "default must be a safe file name, not {default:?}"
    );
    let from_header = content_disposition
        .and_then(|value| ContentDisposition::parse_bytes_with(value, mode).ok())
        .and_then(|cd| cd.filename().and_then(safe_filename));
    let name = from_header
        .or_else(|| url.and_then(name_from_url))
        .unwrap_or_else(|| default.to_owned());
    add_extension(name, content_type)
}

/// WHATWG URL "special" schemes other than file: '\\' counts as '/', and any
/// run of slashes after "scheme:" is followed by the host.
const SPECIAL_SCHEMES: &[&str] = &["http", "https", "ftp", "ws", "wss"];

/// The last path segment of a URL or relative reference, following the
/// WHATWG URL Standard where it matters for that segment.
fn name_from_url(url: &str) -> Option<String> {
    let url: String = url
        .trim_matches(|char: char| char <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let url = url.split(['?', '#']).next().unwrap_or("");
    let path = match scheme_end(url) {
        None => {
            // A relative reference; browsers resolve it against an http(s) page.
            after_authority(&url.replace('\\', "/")).to_owned()
        }
        Some(colon) => {
            let scheme = url[..colon].to_ascii_lowercase();
            let rest = &url[colon + 1..];
            if NO_PATH_SCHEMES.contains(&scheme.as_str()) {
                return None;
            }
            if SPECIAL_SCHEMES.contains(&scheme.as_str()) {
                let rest = rest.replace('\\', "/");
                let rest = rest.trim_start_matches('/');
                rest.find('/').map_or(String::new(), |slash| rest[slash..].to_owned())
            } else if scheme == "file" {
                after_authority(&rest.replace('\\', "/")).to_owned()
            } else {
                after_authority(rest).to_owned()
            }
        }
    };
    let segment = path.rsplit('/').next().unwrap_or("");
    if segment.is_empty() {
        return None;
    }
    let decoded = String::from_utf8_lossy(&percent_decode(segment)).replace(['/', '\\'], "_");
    safe_filename(&decoded)
}

/// Drops a leading "//authority" from a reference.
fn after_authority(reference: &str) -> &str {
    match reference.strip_prefix("//") {
        Some(after) => after.find('/').map_or("", |slash| &after[slash..]),
        None => reference,
    }
}

/// The position of the ':' ending a URL scheme, if the URL has one.
fn scheme_end(url: &str) -> Option<usize> {
    let colon = url.find(':')?;
    let scheme = &url[..colon];
    let mut chars = scheme.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic() && chars.all(|char| char.is_ascii_alphanumeric() || "+-.".contains(char)))
        .then_some(colon)
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(high << 4 | low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex(digit: u8) -> Option<u8> {
    (digit as char).to_digit(16).map(|value| value as u8)
}

fn add_extension(name: String, content_type: Option<&str>) -> String {
    let Some(content_type) = content_type else { return name };
    let media_type = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let Ok(index) = EXTENSIONS.binary_search_by_key(&media_type.as_str(), |&(media_type, _)| media_type) else {
        return name;
    };
    if let Some((stem, suffix)) = name.rsplit_once('.') {
        if !stem.is_empty() && (1..=10).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return name;
        }
    }
    let with_extension = format!("{name}{}", EXTENSIONS[index].1);
    safe_filename(&with_extension).unwrap_or(name)
}
