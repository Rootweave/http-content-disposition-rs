//! Reads hex-encoded UTF-8 header values from stdin, one per line, and prints
//! the parse result for each in strict and lenient mode. Used by
//! scripts/differential.py to compare this crate with the Python package.

use std::io::{self, BufRead, Write};

use http_content_disposition::{ContentDisposition, Mode};

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(line: &str) -> String {
    let bytes: Vec<u8> = (0..line.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&line[i..i + 2], 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap()
}

fn main() {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in io::stdin().lock().lines() {
        let value = unhex(line.unwrap().trim());
        let mut fields = Vec::new();
        for mode in [Mode::Strict, Mode::Lenient] {
            match ContentDisposition::parse_with(&value, mode) {
                Err(_) => fields.push("ERR".to_owned()),
                Ok(cd) => {
                    let params: Vec<String> = cd
                        .params()
                        .map(|(name, value)| format!("{}={}", hex(name), hex(value)))
                        .collect();
                    fields.push(format!("{}:{}", hex(cd.disposition_type()), params.join(",")));
                }
            }
        }
        writeln!(out, "{}", fields.join(" ")).unwrap();
    }
}
