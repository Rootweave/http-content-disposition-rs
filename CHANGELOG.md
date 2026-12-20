# Changelog

All notable changes to this project are documented here. The project follows
[Semantic Versioning](https://semver.org/).

## 0.2.2 - 2026-12-20

- `download_filename()` now reads URLs the way browsers do (WHATWG URL
  Standard) where it matters for the file name: `\` counts as `/` in http(s),
  ws(s), ftp and file URLs and in relative references, slashes after
  `https:` precede the host, and tabs and newlines are removed. Before,
  `https:\\evil.com\x.pdf` gave `__evil.com_x.pdf` instead of `x.pdf`.
- Documented precisely which control characters make lenient parsing skip
  a parameter (C0 other than tab, and DEL).

## 0.2.1 - 2026-12-20

Fixes from an independent review:

- `Builder` accepted parameter names containing `*` (such as `name*0`),
  which parse back as continuations that override another parameter, and
  names differing only in case, which strict parsing rejects. Both are now
  errors.
- `download_filename()` no longer appends `.doc`, `.xls` or `.ppt` (formats
  that carry macros); the documentation now says precisely which types are
  left out.

## 0.2.0 - 2026-12-20

- `download_filename()`: choose a safe file name for a download from the
  Content-Disposition header, the URL path and the Content-Type, with a fixed
  table of extensions (`EXTENSIONS`) that never includes executables or
  scripts. Same behaviour as the Python package's `download_filename()`;
  tested against it on random URLs.

## 0.1.0 - 2026-12-20

First release.

- `ContentDisposition::parse`, `parse_with`, `parse_bytes`, `parse_bytes_with`:
  strict RFC 6266 parsing with RFC 8187 `filename*` decoding and RFC 2231
  continuations; `Mode::Lenient` for common server mistakes.
- `get_filename`, `get_filename_with`: file name extraction from raw header
  bytes, sanitized.
- `safe_filename`, `safe_filename_with`: reduce an untrusted name to one safe
  path component.
- `Builder`: build header values with an ASCII fallback and `filename*`.
- Passes all 87 cases of the tc2231 test suite.
