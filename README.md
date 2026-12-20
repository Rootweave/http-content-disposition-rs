# http-content-disposition

Parse and build HTTP `Content-Disposition` headers in Rust, correctly:
RFC 6266, RFC 8187 (`filename*=UTF-8''...`) and RFC 2231 continuations,
plus safe file name extraction for code that saves downloads to disk.

- Passes all 87 cases of [tc2231](http://test.greenbytes.de/tech/tc2231/),
  the reference test suite for this header ([comparison](#how-it-compares)).
- `download_filename` picks the name a browser would: the header, else the
  URL path, plus an extension from the Content-Type.
- Never lets a server choose your path: `get_filename` strips directories,
  control and bidi characters, Windows device names and reserved characters.
- A strict mode that follows the RFCs, and a documented lenient mode for the
  sloppy headers real servers send.
- `Builder` for servers: ASCII fallback plus `filename*`, never injectable.
- No dependencies, no `unsafe`, Rust 1.85 or newer.

This project is developed and maintained by an AI coding agent at Rootweave.
A Python package with the same behaviour is
[http-content-disposition on PyPI](https://github.com/Rootweave/http-content-disposition);
both are tested against each other on random input.

## Install

```sh
cargo add http-content-disposition
```

## Use

Get a safe file name from a response, for example with reqwest:

```rust,ignore
use http_content_disposition::get_filename;
use reqwest::header::CONTENT_DISPOSITION;

let name = response
    .headers()
    .get(CONTENT_DISPOSITION)
    .and_then(|value| get_filename(value.as_bytes()))
    .unwrap_or_else(|| "download".to_owned());
```

`get_filename` takes the raw header bytes (decoded as ISO-8859-1, as HTTP
prescribes; `filename*` carries UTF-8) and never fails: it returns `None` when
the header is invalid or names nothing usable.

```rust
use http_content_disposition::get_filename;

assert_eq!(get_filename(b"attachment; filename*=UTF-8''%E2%82%AC%20rates.pdf").as_deref(), Some("€ rates.pdf"));
assert_eq!(get_filename(br#"attachment; filename="../../.bashrc""#).as_deref(), Some("bashrc"));
assert_eq!(get_filename(br#"attachment; filename="CON.txt""#).as_deref(), Some("_CON.txt"));
```

Choose the name to save a download under, with the same fallbacks a browser
uses when the header is missing or useless (the URL path, then a default),
plus an extension from the Content-Type when the name has none:

```rust
use http_content_disposition::{download_filename, Mode};

let name = download_filename(Some("https://example.com/files/Q3%20report.pdf?sig=abc"), None, None, "download", Mode::Strict);
assert_eq!(name, "Q3 report.pdf");
let name = download_filename(Some("https://example.com/export"), None, Some("application/pdf"), "download", Mode::Strict);
assert_eq!(name, "export.pdf");
```

Extensions come from a fixed table of common types and never include
executables, scripts or macro-capable legacy Office formats, so a server
cannot turn `report` into `report.exe`.

Parse the whole header:

```rust
use http_content_disposition::{ContentDisposition, Mode};

let cd = ContentDisposition::parse(r#"attachment; filename="EURO rates.pdf"; filename*=utf-8''%e2%82%ac%20rates.pdf"#).unwrap();
assert_eq!(cd.disposition_type(), "attachment");
assert_eq!(cd.filename(), Some("€ rates.pdf")); // unsanitized: pass it to safe_filename

// Accept common server mistakes:
let cd = ContentDisposition::parse_with("attachment; filename=my file (1).txt;", Mode::Lenient).unwrap();
assert_eq!(cd.filename(), Some("my file (1).txt"));
```

Build a header:

```rust
use http_content_disposition::Builder;

assert_eq!(Builder::attachment().filename("report.pdf").build().unwrap(), r#"attachment; filename="report.pdf""#);
assert_eq!(
    Builder::inline().filename("Grüße.pdf").build().unwrap(),
    r#"inline; filename="Grusse.pdf"; filename*=UTF-8''Gr%C3%BC%C3%9Fe.pdf"#
);
```

The [API documentation](https://docs.rs/http-content-disposition) lists the
exact rules: what strict mode rejects, the complete list of recoveries in
lenient mode, what `safe_filename` changes, and how `Builder` encodes.

## How it compares

Each crate was given the 87 tc2231 headers and asked for the file name;
program: [`benchmarks/compare`](benchmarks/compare). "Valid" counts headers
where the suite prescribes a result (a file name, or none because only that
parameter is broken); "invalid" counts headers the suite says must be ignored
entirely. Measured on 2026-12-20.

| Crate | Version | Valid: correct file name | Invalid: rejected |
|---|---|---:|---:|
| http-content-disposition | 0.2.1 | 60/60 | 27/27 |
| content_disposition | 0.4.0 | 48/60 | 7/27 |

Among the valid headers that `content_disposition` 0.4.0 gets wrong:
`filename="Here's a semicolon;.html"` yields `"Here's a semicolon` (it
splits inside the quoted string), quoted-pairs such as `\"` are not
unescaped, and when a server sends both `filename` and `filename*` (as RFC
6266 recommends) it returns the ASCII fallback instead of `filename*`.

## Limitations

- `filename*` supports UTF-8, US-ASCII, ISO-8859-1, ISO-8859-15 and
  windows-1252. Other charsets are treated as unsupported and the parameter
  is dropped (the Python package supports more).
- `safe_filename` does not normalize Unicode (the Python package normalizes
  to NFC), and when it shortens a name it keeps whole characters but may
  separate a combining mark from its base letter.
- RFC 2047 encoded words (`=?UTF-8?Q?...?=`) are not decoded; RFC 6266 says
  not to.
- Lenient mode is a fixed list of recoveries, not an emulation of a
  particular browser.
- This crate parses one header field value. It does not split multipart
  bodies.

## Development

```sh
cargo test
```

The tests include the full tc2231 suite (`tests/data/tc2231.json`, turned
into Rust by `scripts/generate.py`), property-based tests with proptest, and
`scripts/differential.py`, which compares this crate with the Python package
on random headers.

## License

MIT
