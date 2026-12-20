//! Property-based tests: invariants that must hold for every input.

use http_content_disposition::{
    get_filename_with, safe_filename, safe_filename_with, Builder, ContentDisposition, Fallback, Mode, SanitizeOptions,
};
use proptest::prelude::*;

/// Text with the characters that matter to the grammar.
fn grammar_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop::sample::select(vec![
            'a', 'Z', '0', '9', '*', '\'', '"', '\\', ';', '=', '%', ' ', '\t', ',', '.', '-', '_', '/', '\u{e4}',
            '\u{20ac}', '\u{0}', '\n',
        ]),
        0..40,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

/// Mostly well-formed headers built from parts.
fn headers() -> impl Strategy<Value = String> {
    let kind = prop::sample::select(vec!["attachment", "inline", "form-data", "ATTACHMENT"]);
    let name = prop::sample::select(vec![
        "filename",
        "filename*",
        "filename*0",
        "filename*0*",
        "filename*1",
        "filename*1*",
        "x",
    ]);
    let value = prop_oneof![
        "[A-Za-z0-9!#$&+.^_`|~%-]{1,10}",
        any::<String>().prop_map(|v| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))),
        "[A-Za-z0-9%]{0,12}".prop_map(|v| format!("UTF-8''{v}")),
    ];
    let separator = prop::sample::select(vec!["; ", ";", " ; "]);
    (kind, proptest::collection::vec((name, value), 0..5), separator).prop_map(|(kind, params, separator)| {
        let mut parts = vec![kind.to_owned()];
        parts.extend(params.into_iter().map(|(name, value)| format!("{name}={value}")));
        parts.join(separator)
    })
}

fn any_header() -> impl Strategy<Value = String> {
    prop_oneof![grammar_text(), any::<String>(), headers()]
}

fn no_controls() -> impl Strategy<Value = String> {
    any::<String>().prop_filter("no control characters", |text| !text.chars().any(char::is_control))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn parse_never_panics(value in any_header(), lenient in any::<bool>()) {
        let mode = if lenient { Mode::Lenient } else { Mode::Strict };
        if let Ok(cd) = ContentDisposition::parse_with(&value, mode) {
            prop_assert_eq!(cd.disposition_type(), cd.disposition_type().to_ascii_lowercase());
            for (name, _) in cd.params() {
                prop_assert_eq!(name, name.to_ascii_lowercase());
            }
        }
    }

    #[test]
    fn parse_bytes_never_panics(value in any::<Vec<u8>>(), lenient in any::<bool>()) {
        let mode = if lenient { Mode::Lenient } else { Mode::Strict };
        if let Err(error) = ContentDisposition::parse_bytes_with(&value, mode) {
            prop_assert!(error.position() <= value.len());
        }
    }

    #[test]
    fn strict_valid_is_lenient_valid(value in any_header()) {
        if let Ok(strict) = ContentDisposition::parse(&value) {
            let lenient = ContentDisposition::parse_with(&value, Mode::Lenient).unwrap();
            prop_assert_eq!(strict.disposition_type(), lenient.disposition_type());
            let names = |cd: &ContentDisposition| cd.raw_params().map(|(name, _)| name.to_owned()).collect::<Vec<_>>();
            prop_assert_eq!(names(&strict), names(&lenient));
        }
    }

    #[test]
    fn get_filename_is_safe(value in any_header(), lenient in any::<bool>()) {
        let mode = if lenient { Mode::Lenient } else { Mode::Strict };
        if let Some(name) = get_filename_with(value.as_bytes(), mode) {
            prop_assert_eq!(safe_filename(&name), Some(name.clone()));
        }
    }

    #[test]
    fn build_round_trips(name in no_controls(), fallback in 0..3u8, lenient in any::<bool>()) {
        let fallback = match fallback {
            0 => Fallback::Auto,
            1 => Fallback::Omit,
            _ => Fallback::Custom("fallback.bin".into()),
        };
        let header = Builder::attachment().filename(name.clone()).fallback(fallback).build().unwrap();
        prop_assert!(header.is_ascii());
        prop_assert!(!header.contains('\r') && !header.contains('\n'));
        let mode = if lenient { Mode::Lenient } else { Mode::Strict };
        let parsed = ContentDisposition::parse_with(&header, mode).unwrap();
        prop_assert_eq!(parsed.filename(), Some(name.as_str()));
    }

    #[test]
    fn build_params_round_trip(params in proptest::collection::btree_map("[a-eg-z][a-z0-9-]{0,8}", no_controls(), 0..4)) {
        let mut builder = Builder::new("form-data").filename("f");
        for (name, value) in &params {
            builder = builder.param(name.clone(), value.clone());
        }
        let parsed = ContentDisposition::parse(&builder.build().unwrap()).unwrap();
        let mut expected: Vec<(&str, &str)> = params.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        expected.push(("filename", "f"));
        expected.sort();
        prop_assert_eq!(parsed.params().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn safe_filename_invariants(name in prop_oneof![any::<String>(), grammar_text()], max_bytes in 1..300usize) {
        let options = SanitizeOptions { replacement: "_".into(), max_bytes };
        if let Some(result) = safe_filename_with(&name, &options) {
            prop_assert!(!result.is_empty());
            prop_assert!(result.len() <= max_bytes);
            prop_assert!(!result.contains(['/', '\\', '<', '>', ':', '"', '|', '?', '*']));
            prop_assert!(!result.chars().any(char::is_control));
            prop_assert!(!result.starts_with(['.', ' ']) && !result.ends_with(['.', ' ']));
            prop_assert_eq!(safe_filename_with(&result, &options), Some(result.clone()));
        }
    }
}
