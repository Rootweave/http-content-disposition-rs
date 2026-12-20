use http_content_disposition::{download_filename, safe_filename, Mode, EXTENSIONS};

type Case<'a> = (Option<&'a str>, Option<&'a [u8]>, &'a str);

fn name(url: Option<&str>, header: Option<&[u8]>) -> String {
    download_filename(url, header, None, "download", Mode::Strict)
}

#[test]
fn candidates() {
    let cases: &[Case] = &[
        (Some("https://example.com/a/b/report.pdf"), None, "report.pdf"),
        (
            Some("https://example.com/a/b/report.pdf?x=1&y=2#frag"),
            None,
            "report.pdf",
        ),
        (Some("https://example.com/Q3%20report.pdf"), None, "Q3 report.pdf"),
        (Some("https://example.com/na%C3%AFve.txt"), None, "na\u{ef}ve.txt"),
        (Some("https://example.com/bad%FFbyte.txt"), None, "bad\u{fffd}byte.txt"),
        (Some("https://example.com/a%2Fb%5Cc.txt"), None, "a_b_c.txt"),
        (
            Some("https://example.com/..%2F..%2Fetc%2Fpasswd"),
            None,
            "_.._etc_passwd",
        ),
        (Some("https://example.com/50%"), None, "50%"),
        (Some("https://example.com/%zz"), None, "%zz"),
        (Some("https://example.com/dir/"), None, "download"),
        (Some("https://example.com"), None, "download"),
        (Some("https://example.com?q=/x.pdf"), None, "download"),
        (Some("https://example.com/.."), None, "download"),
        (Some("https://example.com/%2E%2E"), None, "download"),
        (Some("https://example.com/CON"), None, "_CON"),
        (Some("data:text/plain,hello"), None, "download"),
        (Some("DATA:text/plain,a/b.txt"), None, "download"),
        (Some("blob:https://example.com/550e8400"), None, "download"),
        (Some("urn:isbn:123"), None, "isbn_123"),
        (Some("relative/path/file.bin"), None, "file.bin"),
        (Some("http://[::1/bad"), None, "bad"),
        (Some("https:\\\\evil.com\\x.pdf"), None, "x.pdf"),
        (Some("https://evil.com\\x.pdf"), None, "x.pdf"),
        (Some("https:example.com"), None, "download"),
        (Some("https:/example.com"), None, "download"),
        (Some("https:example.com/a.pdf"), None, "a.pdf"),
        (Some("https:///example.com/a.pdf"), None, "a.pdf"),
        (Some(" \u{0}https://example.com/a.pdf\u{1f} "), None, "a.pdf"),
        (Some("https://example.com/re\tpo\nrt.pdf"), None, "report.pdf"),
        (Some("file:///C:/Users/x/a.pdf"), None, "a.pdf"),
        (Some("file:///a.pdf"), None, "a.pdf"),
        (Some("file:a.pdf"), None, "a.pdf"),
        (Some("urn:a\\b"), None, "a_b"),
        (Some("x-custom://host/a\\b.pdf"), None, "a_b.pdf"),
        (Some("dir\\sub\\a.pdf"), None, "a.pdf"),
        (Some("\\\\host"), None, "download"),
        (Some("//cdn.example.com/lib/file.bin"), None, "file.bin"),
        (Some("//cdn.example.com"), None, "download"),
        (Some("1http:/x"), None, "x"),
        (Some(""), None, "download"),
        (None, None, "download"),
        (
            Some("https://example.com/get?id=7"),
            Some(br#"attachment; filename="data.csv""#),
            "data.csv",
        ),
        (
            Some("https://example.com/x.pdf"),
            Some(br#"attachment; filename="../../.bashrc""#),
            "bashrc",
        ),
        (Some("https://example.com/x.pdf"), Some(b"attachment"), "x.pdf"),
        (Some("https://example.com/x.pdf"), Some(br#""invalid""#), "x.pdf"),
        (
            Some("https://example.com/x.pdf"),
            Some(br#"attachment; filename="..""#),
            "x.pdf",
        ),
        (
            Some("https://example.com/x.pdf"),
            Some(b"attachment; filename*=UTF-8''%E2%82%AC.pdf"),
            "\u{20ac}.pdf",
        ),
    ];
    for &(url, header, expected) in cases {
        assert_eq!(name(url, header), expected, "{url:?} {header:?}");
    }
}

#[test]
fn mode_is_passed_on() {
    let header: &[u8] = b"attachment; filename=my file.pdf";
    let url = Some("https://example.com/x");
    assert_eq!(
        download_filename(url, Some(header), None, "download", Mode::Strict),
        "x"
    );
    assert_eq!(
        download_filename(url, Some(header), None, "download", Mode::Lenient),
        "my file.pdf"
    );
}

#[test]
fn content_type() {
    let cases = [
        ("https://example.com/export", "application/pdf", "export.pdf"),
        (
            "https://example.com/export",
            "Application/PDF; charset=binary",
            "export.pdf",
        ),
        ("https://example.com/export.csv", "application/pdf", "export.csv"),
        ("https://example.com/v1.2", "application/json", "v1.2"),
        ("https://example.com/archive.tar", "application/gzip", "archive.tar"),
        ("https://example.com/export", "application/octet-stream", "export"),
        ("https://example.com/export", "application/x-msdownload", "export"),
        ("https://example.com/export", "text/javascript", "export"),
        ("https://example.com/export", "nonsense", "export"),
        ("https://example.com/name.", "text/plain", "name.txt"),
        ("https://example.com/", "text/html", "download.html"),
    ];
    for (url, content_type, expected) in cases {
        assert_eq!(
            download_filename(Some(url), None, Some(content_type), "download", Mode::Strict),
            expected
        );
    }
    let long = format!("https://example.com/{}", "a".repeat(300));
    let result = download_filename(Some(&long), None, Some("application/pdf"), "download", Mode::Strict);
    assert!(result.ends_with(".pdf") && result.len() <= 255);
}

#[test]
fn default_must_be_safe() {
    assert_eq!(
        download_filename(None, None, None, "index.html", Mode::Strict),
        "index.html"
    );
    for bad in ["", "../x", "a/b", "CON", ".hidden"] {
        let result = std::panic::catch_unwind(|| download_filename(None, None, None, bad, Mode::Strict));
        assert!(result.is_err(), "{bad:?}");
    }
}

#[test]
fn extension_table() {
    let dangerous = [
        ".exe", ".msi", ".bat", ".cmd", ".com", ".scr", ".js", ".jse", ".vbs", ".ps1", ".sh", ".jar", ".apk", ".doc",
        ".xls", ".ppt", ".docm", ".xlsm", ".pptm",
    ];
    assert!(
        EXTENSIONS.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "sorted for binary search"
    );
    for (media_type, extension) in EXTENSIONS {
        assert_eq!(*media_type, media_type.to_ascii_lowercase());
        assert!(!dangerous.contains(extension));
        let file = format!("x{extension}");
        assert_eq!(safe_filename(&file), Some(file.clone()));
    }
}
