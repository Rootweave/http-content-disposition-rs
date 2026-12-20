//! For each tc2231 case: which file name does a downloader end up with? An
//! invalid header must yield none. Accepted alternatives follow the suite:
//! dropping the path, and either value for attfnboth3.

use std::fs;

type Parser = fn(&str) -> Option<String>;

fn ours(header: &str) -> Option<String> {
    http_content_disposition::ContentDisposition::parse(header).ok()?.filename().map(str::to_owned)
}

fn content_disposition_crate(header: &str) -> Option<String> {
    content_disposition::parse_content_disposition(header).filename_full()
}

fn main() {
    let path = std::env::args().nth(1).expect("path to tc2231.json");
    let data: serde_json::Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let cases = data.as_array().unwrap();
    let parsers: [(&str, &str, Parser); 2] = [
        ("http-content-disposition", "0.2.1", ours),
        ("content_disposition", "0.4.0", content_disposition_crate),
    ];
    let verbose = std::env::args().any(|arg| arg == "-v");
    println!("| Crate | Version | Valid: correct file name | Invalid: rejected |");
    println!("|---|---|---:|---:|");
    for (name, version, parse) in parsers {
        let (mut valid_ok, mut valid_n, mut invalid_ok, mut invalid_n) = (0, 0, 0, 0);
        for case in cases {
            let id = case["id"].as_str().unwrap();
            let header = case["header"].as_str().unwrap();
            let valid = case["valid"].as_bool().unwrap();
            let expected = if valid { case["filename"].as_str().map(str::to_owned) } else { None };
            let got = std::panic::catch_unwind(|| parse(header)).unwrap_or(None);
            let also_ok = match id {
                "attabspath" | "attabspathwin" | "attwithfn2231abspathdisguised" => {
                    got.is_none() || got.as_deref() == Some("foo.html")
                }
                "attfnboth3" => got.is_none() || got.as_deref() == Some("euro-sign=\u{20ac}"),
                _ => false,
            };
            let pass = got == expected || also_ok;
            if valid {
                valid_n += 1;
                valid_ok += usize::from(pass);
            } else {
                invalid_n += 1;
                invalid_ok += usize::from(pass);
            }
            if verbose && !pass {
                println!("|   {id} | expected {expected:?} | got {got:?} | |");
            }
        }
        println!("| {name} | {version} | {valid_ok}/{valid_n} | {invalid_ok}/{invalid_n} |");
    }
}
