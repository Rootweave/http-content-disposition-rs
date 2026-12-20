//! Julian Reschke's test cases for Content-Disposition
//! (http://test.greenbytes.de/tech/tc2231/). See tests/data/tc2231.json.

#[path = "data/tc2231_cases.rs"]
mod tc2231_cases;

use http_content_disposition::{get_filename, ContentDisposition, Mode};
use tc2231_cases::CASES;

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|char| u8::try_from(u32::from(char)).expect("ISO-8859-1 text"))
        .collect()
}

#[test]
fn strict() {
    assert_eq!(CASES.len(), 87);
    for case in CASES {
        let result = ContentDisposition::parse(case.header);
        match case.expected {
            None => assert!(result.is_err(), "{}: expected an error, got {result:?}", case.id),
            Some((kind, filename)) => {
                let cd = result.unwrap_or_else(|error| panic!("{}: {error}", case.id));
                assert_eq!(cd.disposition_type(), kind, "{}", case.id);
                assert_eq!(cd.filename(), filename, "{}", case.id);
            }
        }
    }
}

#[test]
fn strict_bytes() {
    for case in CASES {
        let result = ContentDisposition::parse_bytes(&latin1(case.header));
        match case.expected {
            None => assert!(result.is_err(), "{}", case.id),
            Some((_, filename)) => assert_eq!(result.unwrap().filename(), filename, "{}", case.id),
        }
    }
}

/// Where lenient parsing differs from strict parsing.
const LENIENT: &[(&str, &str, Option<&str>)] = &[
    ("attwithutf8fnplain", "attachment", Some("foo-\u{e4}.html")),
    ("attwithfn2231quot", "attachment", Some("foo-\u{e4}.html")),
    ("attwithtokfncommanq", "attachment", Some("foo,bar.html")),
    ("attwithasciifilenamenq", "attachment", Some("foo.html")),
    ("attwithasciifilenamenqws", "attachment", Some("foo bar.html")),
    ("attfnbrokentoken", "attachment", Some("foo[1](2).html")),
    ("attfnbrokentokeniso", "attachment", Some("foo-\u{e4}.html")),
    ("attfnbrokentokenutf", "attachment", Some("foo-\u{e4}.html")),
    ("attmultinstances", "attachment", Some("foo.html, attachment")),
    ("attmissingdelim2", "attachment", Some("bar foo=foo")),
    ("attbrokenquotedfn3", "attachment", Some("foo\"bar")),
    ("attwithasciifilenamenqs", "attachment", Some("foo.html")),
    ("attemptyparam", "attachment", Some("foo")),
    ("attbrokenquotedfn", "attachment", Some("foo.html")),
    ("attbrokenquotedfn2", "attachment", Some("bar")),
    ("attandinline", "inline", Some("foo.html")),
    ("attandinline2", "attachment", Some("foo.html")),
    ("attmissingdelim", "attachment", None),
    ("attwith2filenames", "attachment", Some("foo.html")),
    ("attrfc2047token", "attachment", Some("=?ISO-8859-1?Q?foo-=E4.html?=")),
];

const LENIENT_INVALID: &[&str] = &[
    "inlonlyquoted",
    "attonlyquoted",
    "attmissingdisposition",
    "attmissingdisposition2",
    "attmissingdisposition3",
    "attmissingdisposition4",
    "emptydisposition",
    "doublecolon",
    "attmissingdelim3",
    "attreversed",
];

#[test]
fn lenient() {
    for id in LENIENT
        .iter()
        .map(|entry| entry.0)
        .chain(LENIENT_INVALID.iter().copied())
    {
        assert!(CASES.iter().any(|case| case.id == id), "unknown case {id}");
    }
    for case in CASES {
        let result = ContentDisposition::parse_with(case.header, Mode::Lenient);
        if LENIENT_INVALID.contains(&case.id) {
            assert!(result.is_err(), "{}", case.id);
            continue;
        }
        let cd = result.unwrap_or_else(|error| panic!("{}: {error}", case.id));
        let (kind, filename) = match LENIENT.iter().find(|entry| entry.0 == case.id) {
            Some(&(_, kind, filename)) => (kind, filename),
            None => case
                .expected
                .unwrap_or_else(|| panic!("{} needs a lenient expectation", case.id)),
        };
        assert_eq!((cd.disposition_type(), cd.filename()), (kind, filename), "{}", case.id);
    }
}

#[test]
fn sanitized_paths() {
    let header = |id: &str| latin1(CASES.iter().find(|case| case.id == id).unwrap().header);
    assert_eq!(get_filename(&header("attabspath")).as_deref(), Some("foo.html"));
    assert_eq!(get_filename(&header("attabspathwin")).as_deref(), Some("foo.html"));
    assert_eq!(
        get_filename(&header("attwithfn2231abspathdisguised")).as_deref(),
        Some("foo.html")
    );
}
