//! Reads lines of "hex(url) hex(content-type)" from stdin and prints
//! hex(download_filename(url, None, content-type)) for each. Used by
//! scripts/differential_download.py to compare with the Python package.

use std::io::{self, BufRead, Write};

use http_content_disposition::{download_filename, Mode};

fn unhex(text: &str) -> String {
    let bytes: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap()
}

fn main() {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let (url, content_type) = line.split_once(' ').unwrap();
        let (url, content_type) = (unhex(url), unhex(content_type));
        let ct = (!content_type.is_empty()).then_some(content_type.as_str());
        let name = download_filename(Some(&url), None, ct, "download", Mode::Strict);
        let hex: String = name.bytes().map(|byte| format!("{byte:02x}")).collect();
        writeln!(out, "{hex}").unwrap();
    }
}
