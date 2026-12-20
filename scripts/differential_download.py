"""Compare download_filename() of this crate and of the Python package on random URLs.

Usage, from the repository root:
    cargo build --release --example download
    uv run --no-project --with http-content-disposition==0.2.0 python -I scripts/differential_download.py 20000

Known difference: Python's urlsplit() rejects some malformed URLs (such as
an unclosed IPv6 bracket) and removes tabs and newlines; inputs with those
are not generated.
"""

import random
import subprocess
import sys

from http_content_disposition import download_filename

ATOMS = [
    "https://", "http://", "data:", "blob:", "urn:", "example.com", "/", "//", "?", "#", "%", "%2F", "%5C", "%20",
    "%C3%A4", "%FF", "%2E", ".", "..", "a", "B", "1", "-", "_", ".pdf", ".tar.gz", "CON", ":", "@", "~", " ",
    "ä", "€", "=", "&", ";", "x" * 40,
]
TYPES = ["", "application/pdf", "TEXT/PLAIN; charset=utf-8", "application/octet-stream", "image/png", "x/y"]


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 10000
    rng = random.Random(6266)
    inputs = [("".join(rng.choice(ATOMS) for _ in range(rng.randint(1, 10))), rng.choice(TYPES)) for _ in range(count)]
    proc = subprocess.run(
        ["target/release/examples/download"],
        input="".join(f"{u.encode().hex()} {t.encode().hex()}\n" for u, t in inputs),
        capture_output=True, text=True, check=True,
    )
    mismatches = 0
    for (url, content_type), line in zip(inputs, proc.stdout.splitlines()):
        rust = bytes.fromhex(line).decode()
        python = download_filename(url, content_type=content_type or None)
        if rust != python:
            mismatches += 1
            if mismatches <= 10:
                print(f"{url!r} {content_type!r}\n  python: {python!r}\n  rust:   {rust!r}")
    print(f"{len(inputs)} URLs, {mismatches} mismatches")
    sys.exit(1 if mismatches else 0)


main()
