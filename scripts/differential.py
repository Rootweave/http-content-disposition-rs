"""Compare this crate with the Python package http-content-disposition on random headers.

Usage, from the repository root:
    cargo build --release --example dump
    uv run --with http-content-disposition==0.1.0 --with hypothesis python -I scripts/differential.py 20000

Known, documented differences are filtered out: the Python package supports
more charsets for ext-values.
"""

import random
import subprocess
import sys

from http_content_disposition import ContentDispositionError, parse

ATOMS = [
    "attachment", "inline", "form-data", "x", ";", " ", "\t", "=", '"', "\\", "*", "'", "%", "%2", "%41", "%C3%A4",
    "%FF", "filename", "filename*", "filename*0", "filename*0*", "filename*1", "filename*1*", "filename*01",
    "UTF-8''", "utf-8'en'", "ISO-8859-1''", "iso-8859-15''", "windows-1252''", "us-ascii''", "x-bad''", "a", "b.txt",
    "ä", "Ã¤", "€", "\x00", "\n", ",", "/", "..", "name", "size", "1",
]
SUPPORTED = ("utf-8", "utf8", "us-ascii", "iso-8859-1", "iso-8859-15", "windows-1252", "latin1")


def random_header(rng: random.Random) -> str:
    return "".join(rng.choice(ATOMS) for _ in range(rng.randint(1, 14)))


def python_result(value: str, strict: bool) -> str:
    try:
        cd = parse(value, strict=strict)
    except ContentDispositionError:
        return "ERR"
    params = ",".join(f"{k.encode().hex()}={v.encode().hex()}" for k, v in sorted(cd.params.items()))
    return f"{cd.type.encode().hex()}:{params}"


def main() -> None:
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 10000
    rng = random.Random(2231)
    headers = [random_header(rng) for _ in range(count)]
    # Charsets outside the crate's list are a documented difference.
    headers = [h for h in headers if not any(c in h.lower() for c in ("x-bad",))]
    proc = subprocess.run(
        ["target/release/examples/dump"],
        input="".join(h.encode().hex() + "\n" for h in headers),
        capture_output=True, text=True, check=True,
    )
    rust_lines = proc.stdout.splitlines()
    assert len(rust_lines) == len(headers)
    mismatches = 0
    for header, rust_line in zip(headers, rust_lines):
        rust_strict, rust_lenient = rust_line.split(" ")
        for label, py, rs in (("strict", python_result(header, True), rust_strict),
                              ("lenient", python_result(header, False), rust_lenient)):
            if py != rs:
                mismatches += 1
                if mismatches <= 15:
                    print(f"{label} {header!r}\n  python: {py}\n  rust:   {rs}")
    print(f"{len(headers)} headers, {mismatches} mismatches")
    sys.exit(1 if mismatches else 0)


if __name__ == "__main__":
    main()
