# Changelog

All notable changes to this project are documented here. The project follows
[Semantic Versioning](https://semver.org/).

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
