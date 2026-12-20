use http_content_disposition::{
    get_filename, get_filename_with, safe_filename, safe_filename_with, Builder, ContentDisposition, Fallback, Mode,
    SanitizeOptions,
};

fn parse(value: &str) -> ContentDisposition {
    ContentDisposition::parse(value).unwrap_or_else(|error| panic!("{value:?}: {error}"))
}

fn lenient(value: &str) -> ContentDisposition {
    ContentDisposition::parse_with(value, Mode::Lenient).unwrap_or_else(|error| panic!("{value:?}: {error}"))
}

#[test]
fn disposition_types() {
    assert_eq!(parse("ATTACHMENT").disposition_type(), "attachment");
    assert!(parse("Inline").is_inline());
    assert!(!parse("Inline").is_attachment());
    assert!(parse("form-data; name=field").is_attachment());
    assert!(parse("x-unknown").is_attachment());
}

#[test]
fn whitespace_everywhere() {
    assert_eq!(
        parse(" \tattachment \t; \tfilename \t= \t\"a b\" \t").filename(),
        Some("a b")
    );
}

#[test]
fn params_and_raw_params() {
    let cd = parse("form-data; Name=\"field\"; FILENAME*=UTF-8''%E2%82%AC.txt; filename=EUR.txt");
    assert_eq!(
        cd.params().collect::<Vec<_>>(),
        vec![("filename", "\u{20ac}.txt"), ("name", "field")]
    );
    assert_eq!(
        cd.raw_params().collect::<Vec<_>>(),
        vec![
            ("name", "field"),
            ("filename*", "UTF-8''%E2%82%AC.txt"),
            ("filename", "EUR.txt")
        ]
    );
    assert_eq!(cd.param("NAME"), Some("field"));
    assert_eq!(cd.param("missing"), None);
}

#[test]
fn ext_values() {
    assert_eq!(parse("attachment; filename*=UTF-8'en-US'a%20b").filename(), Some("a b"));
    assert_eq!(parse("attachment; filename*=utf-8''%C3%A4").filename(), Some("\u{e4}"));
    assert_eq!(
        parse("attachment; filename*=Iso-8859-1''%E4").filename(),
        Some("\u{e4}")
    );
    assert_eq!(parse("attachment; filename*=latin1''%E4").filename(), Some("\u{e4}"));
    assert_eq!(
        parse("attachment; filename*=ISO-8859-15''%A4").filename(),
        Some("\u{20ac}")
    );
    assert_eq!(
        parse("attachment; filename*=windows-1252''%80%41").filename(),
        Some("\u{20ac}A")
    );
    assert_eq!(parse("attachment; filename*=us-ascii''%41").filename(), Some("A"));
    for header in [
        "attachment; filename*=UTF-7''+AGEAYgBj-",
        "attachment; filename*=no-such-charset''a",
        "attachment; filename*=UTF-8''%FF",
        "attachment; filename*=UTF-8''a%2",
        "attachment; filename*=UTF-8''a%",
        "attachment; filename*=UTF-8''a%zz",
        "attachment; filename*=us-ascii''%80",
        "attachment; filename*=windows-1252''%81",
        "attachment; filename*=UTF-8'en US'a",
        "attachment; filename*=UTF-8",
        "attachment; filename*=''a",
    ] {
        if let Ok(cd) = ContentDisposition::parse(header) {
            assert_eq!(cd.filename(), None, "{header}");
        }
    }
    assert_eq!(
        parse("attachment; filename*=UTF-8''%FF; filename=plain.txt").filename(),
        Some("plain.txt")
    );
    assert_eq!(
        lenient("attachment; filename*=UTF-8''a%FFb").filename(),
        Some("a\u{fffd}b")
    );
    assert_eq!(
        lenient("attachment; filename*=us-ascii''a%FFb").filename(),
        Some("a\u{fffd}b")
    );
    // An invalid language tag (only reachable in lenient mode, where values may contain spaces).
    assert_eq!(lenient("attachment; filename*=UTF-8'en US'a").filename(), None);
}

#[test]
fn precedence() {
    assert_eq!(
        parse("attachment; filename=plain; filename*0=cont; filename*=UTF-8''ext").filename(),
        Some("ext")
    );
    assert_eq!(
        parse("attachment; filename=plain; filename*0=cont").filename(),
        Some("cont")
    );
}

#[test]
fn continuations() {
    assert_eq!(
        parse("a; filename*0*=UTF-8''%C3; filename*1*=%A4").filename(),
        Some("\u{e4}")
    );
    assert_eq!(parse("a; filename*0=x; filename*1*=%41").filename(), None);
    assert_eq!(parse("a; filename*0*=UTF-8''x; filename*1*=a%2").filename(), None);
    assert_eq!(parse("a; filename*0=x; filename*0*=UTF-8''y").filename(), None);
    assert_eq!(
        parse("a; filename*0*=ISO-8859-1''%E4; filename*1=\"\u{e4}\"").filename(),
        Some("\u{e4}\u{e4}")
    );
    assert_eq!(
        parse("a; filename*0*=US-ASCII''a; filename*1=\"\u{e4}\"").filename(),
        None
    );
    assert_eq!(parse("a; filename*0*=x-unknown''a; filename*1=b").filename(), None);
    assert_eq!(parse("a; filename*0*=UTF-8''%C3; filename*1=b").filename(), None);
    assert_eq!(
        lenient("a; filename*0*=UTF-8''%C3; filename*1=b").filename(),
        Some("\u{fffd}b")
    );
    assert_eq!(parse("a; filename*0*=\"UTF-8''%41\"").filename(), None);
    assert_eq!(lenient("a; filename*0*=\"UTF-8''%41\"").filename(), Some("A"));
    assert_eq!(
        parse("a; filename*0*=UTF-8''%41; filename*1*=%42").filename(),
        Some("AB")
    );
    assert_eq!(parse("a; x*1234567890=a").param("x*1234567890"), Some("a"));
    assert_eq!(parse("a; *0=a").param("*0"), Some("a"));
}

#[test]
fn lenient_utf8_recovery() {
    let header = "a; filename*0=\"\u{c3}\"; filename*1=\"\u{a4}\"";
    assert_eq!(parse(header).filename(), Some("\u{c3}\u{a4}"));
    assert_eq!(lenient(header).filename(), Some("\u{e4}"));
    assert_eq!(
        ContentDisposition::parse_bytes_with(b"attachment; filename=\"\xc3\xa4.txt\"", Mode::Lenient)
            .unwrap()
            .filename(),
        Some("\u{e4}.txt")
    );
    // Text that is not UTF-8 in disguise stays as it is.
    assert_eq!(
        lenient("attachment; filename=\"\u{e4}\u{20ac}\"").filename(),
        Some("\u{e4}\u{20ac}")
    );
    assert_eq!(
        lenient("attachment; filename=\"\u{e4}.txt\"").filename(),
        Some("\u{e4}.txt")
    );
}

#[test]
fn non_latin1_text_in_quoted_strings() {
    assert_eq!(
        parse("attachment; filename=\"\u{20ac}.txt\"").filename(),
        Some("\u{20ac}.txt")
    );
    assert_eq!(
        parse("attachment; filename=\"\\\u{20ac}.txt\"").filename(),
        Some("\u{20ac}.txt")
    );
}

#[test]
fn strict_rejects() {
    for header in [
        "",
        " ",
        ";",
        "attachment;",
        "attachment; ",
        "attachment; filename",
        "attachment; filename=",
        "attachment; filename=\"a\u{0}b\"",
        "attachment; filename=\"a\nb\"",
        "attachment; filename=\"a\\",
        "attachment; filename=\"a\\\u{1}\"",
        "attachment; filename=a; FILENAME=b",
        "attachment\u{0}",
        "attachment; filename* *=a",
    ] {
        let error = ContentDisposition::parse(header).expect_err(header);
        assert!(!error.message().is_empty());
        assert!(error.position() <= header.len());
        assert!(error.to_string().starts_with("invalid Content-Disposition: "));
    }
}

#[test]
fn error_positions_for_bytes() {
    let error = ContentDisposition::parse_bytes(b"attachment; filename=\xe4\xe4 x").unwrap_err();
    assert_eq!(error.position(), 21);
    let error = ContentDisposition::parse(r#"attachment; filename="abc"#).unwrap_err();
    assert_eq!(error.position(), 21);
}

#[test]
fn lenient_details() {
    let cd = lenient("attachment; filename=\"a\nb\"; name=x");
    assert_eq!(cd.filename(), None);
    assert_eq!(cd.param("name"), Some("x"));
    assert_eq!(lenient("attachment; filename=a\\b.txt").filename(), Some("a\\b.txt"));
    assert_eq!(
        get_filename_with(b"attachment; filename=a\\b.txt", Mode::Lenient).as_deref(),
        Some("b.txt")
    );
    assert_eq!(lenient("attachment; filename=\"a\\").filename(), Some("a\\"));
    assert_eq!(Mode::default(), Mode::Strict);
}

#[test]
fn size() {
    assert_eq!(parse("attachment; size=1234").size(), Some(1234));
    assert_eq!(parse("attachment; size=12a").size(), None);
    assert_eq!(parse("attachment; size=\"\"").size(), None);
    assert_eq!(parse("attachment; size=99999999999999999999999").size(), None);
    assert_eq!(parse("attachment").size(), None);
}

#[test]
fn get_filename_cases() {
    assert_eq!(get_filename(b"attachment"), None);
    assert_eq!(get_filename(b"\"attachment\""), None);
    assert_eq!(get_filename(b"attachment; filename=\"..\""), None);
    assert_eq!(get_filename(b"attachment; filename=x.txt").as_deref(), Some("x.txt"));
    assert_eq!(
        get_filename(b"attachment; filename=\"\xe4.txt\"").as_deref(),
        Some("\u{e4}.txt")
    );
}

#[test]
fn sanitize_examples() {
    let cases: &[(&str, Option<&str>)] = &[
        ("report.pdf", Some("report.pdf")),
        ("../../etc/passwd", Some("passwd")),
        ("..\\..\\windows\\system.ini", Some("system.ini")),
        ("C:\\Users\\x\\evil.exe", Some("evil.exe")),
        ("/abs/path/", None),
        ("..", None),
        (".", None),
        ("", None),
        ("   ", None),
        (".bashrc", Some("bashrc")),
        ("name. . .", Some("name")),
        ("a\u{0}b\u{1f}c\u{7f}d\u{85}e", Some("abcde")),
        ("invoice\u{202e}gpj.exe", Some("invoicegpj.exe")),
        ("a<b>c:d\"e|f?g*h", Some("a_b_c_d_e_f_g_h")),
        ("CON", Some("_CON")),
        ("con.txt", Some("_con.txt")),
        ("Nul.tar.gz", Some("_Nul.tar.gz")),
        ("COM1", Some("_COM1")),
        ("lpt\u{b9}.txt", Some("_lpt\u{b9}.txt")),
        ("CONIN$", Some("_CONIN$")),
        ("CON .txt", Some("_CON .txt")),
        ("CONSOLE.txt", Some("CONSOLE.txt")),
        ("COM10", Some("COM10")),
        ("COMA", Some("COMA")),
        ("\u{feff}bom.txt", Some("bom.txt")),
        ("line\u{2028}sep", Some("linesep")),
        ("\u{a0}nbsp\u{3000}", Some("nbsp")),
    ];
    for &(name, expected) in cases {
        assert_eq!(safe_filename(name).as_deref(), expected, "{name:?}");
    }
}

#[test]
fn sanitize_options() {
    let options = |replacement: &str, max_bytes| SanitizeOptions {
        replacement: replacement.to_owned(),
        max_bytes,
    };
    assert_eq!(safe_filename_with("a:b", &options("-", 255)).as_deref(), Some("a-b"));
    assert_eq!(safe_filename_with("a:b", &options("", 255)).as_deref(), Some("ab"));
    assert_eq!(safe_filename_with("CON", &options("", 255)).as_deref(), Some("_CON"));
    assert_eq!(safe_filename_with("CON", &options("_", 1)).as_deref(), Some("C"));
    assert_eq!(safe_filename_with("CON", &options("_", 3)).as_deref(), Some("_CO"));
    assert_eq!(SanitizeOptions::default(), options("_", 255));
}

#[test]
fn sanitize_rejects_bad_options() {
    for replacement in ["/", "\\", ":", "\u{0}", " ", "."] {
        let result = std::panic::catch_unwind(|| {
            safe_filename_with(
                "a",
                &SanitizeOptions {
                    replacement: replacement.to_owned(),
                    max_bytes: 255,
                },
            )
        });
        assert!(result.is_err(), "{replacement:?}");
    }
    let result = std::panic::catch_unwind(|| {
        safe_filename_with(
            "a",
            &SanitizeOptions {
                replacement: "_".into(),
                max_bytes: 0,
            },
        )
    });
    assert!(result.is_err());
}

#[test]
fn truncation() {
    let long = format!("{}.pdf", "a".repeat(300));
    assert_eq!(safe_filename(&long), Some(format!("{}.pdf", "a".repeat(251))));
    assert_eq!(safe_filename(&"a".repeat(300)), Some("a".repeat(255)));
    let options = SanitizeOptions {
        replacement: "_".into(),
        max_bytes: 20,
    };
    let name = format!("{}.{}", "b".repeat(10), "x".repeat(300));
    assert_eq!(
        safe_filename_with(&name, &options),
        Some(format!("{}.{}", "b".repeat(10), "x".repeat(9)))
    );
    let euros = format!("{}.txt", "\u{20ac}".repeat(100));
    let result = safe_filename(&euros).unwrap();
    assert!(result.len() <= 255 && result.ends_with(".txt"));
}

#[test]
fn build_plain() {
    assert_eq!(Builder::attachment().build().unwrap(), "attachment");
    assert_eq!(Builder::inline().build().unwrap(), "inline");
    assert_eq!(
        Builder::attachment().filename("a.txt").build().unwrap(),
        "attachment; filename=\"a.txt\""
    );
    assert_eq!(
        Builder::attachment().filename("say \"hi\"\\.txt").build().unwrap(),
        "attachment; filename=\"say \\\"hi\\\"\\\\.txt\""
    );
}

#[test]
fn build_non_ascii() {
    assert_eq!(
        Builder::attachment().filename("\u{20ac} rates.pdf").build().unwrap(),
        "attachment; filename=\"_ rates.pdf\"; filename*=UTF-8''%E2%82%AC%20rates.pdf"
    );
    assert_eq!(
        Builder::attachment()
            .filename("\u{e9}t\u{e9}.txt")
            .fallback(Fallback::Omit)
            .build()
            .unwrap(),
        "attachment; filename*=UTF-8''%C3%A9t%C3%A9.txt"
    );
    assert_eq!(
        Builder::attachment()
            .filename("\u{e9}t\u{e9}.txt")
            .fallback(Fallback::Custom("summer.txt".into()))
            .build()
            .unwrap(),
        "attachment; filename=\"summer.txt\"; filename*=UTF-8''%C3%A9t%C3%A9.txt"
    );
    let header = Builder::attachment()
        .filename("Stra\u{df}e \u{c6}\u{f8}\u{142}.txt")
        .build()
        .unwrap();
    assert!(
        header.starts_with("attachment; filename=\"Strasse AEol.txt\""),
        "{header}"
    );
    // Decomposed input: the combining mark is dropped from the fallback.
    let header = Builder::attachment().filename("e\u{301}.txt").build().unwrap();
    assert!(header.starts_with("attachment; filename=\"e.txt\""), "{header}");
}

#[test]
fn build_params() {
    assert_eq!(
        Builder::new("form-data").param("name", "upload").build().unwrap(),
        "form-data; name=\"upload\""
    );
    assert_eq!(
        Builder::attachment()
            .filename("a")
            .param("x", "\u{e4}")
            .build()
            .unwrap(),
        "attachment; filename=\"a\"; x*=UTF-8''%C3%A4"
    );
}

#[test]
fn build_rejects() {
    let cases = [
        Builder::attachment().filename("a\r\nSet-Cookie: x=y"),
        Builder::attachment().filename("a\u{0}"),
        Builder::attachment().filename("a\u{85}"),
        Builder::new("attach ment").filename("a"),
        Builder::new(""),
        Builder::attachment()
            .filename("\u{e4}")
            .fallback(Fallback::Custom("\u{e4}".into())),
        Builder::attachment().param("bad name", "x"),
        Builder::attachment().param("x*", "x"),
        Builder::attachment().param("filename", "x"),
        Builder::attachment().param("Filename*0", "x"),
        Builder::new("form-data")
            .param("name", "upload")
            .param("name*0", "evil"),
        Builder::new("form-data").param("a*b", "x"),
        Builder::new("form-data").param("x", "a").param("X", "b"),
        Builder::attachment().param("x", "a\nb"),
    ];
    for builder in cases {
        let error = builder.build().expect_err(&format!("{builder:?}"));
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn round_trip_examples() {
    for name in ["a.txt", "\u{e4}", "\u{20ac}", "a b;c=d\"e'f%41", "\u{1f600}.png", "\\"] {
        let header = Builder::attachment().filename(name).build().unwrap();
        assert_eq!(parse(&header).filename(), Some(name));
    }
}
