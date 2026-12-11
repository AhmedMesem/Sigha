#!/usr/bin/env python3
"""The two files beside this script, and why each one exists.

    python3 fixtures/guard/make.py          # writes both, then prints what to run

`no-filter-bad-zlib.pdf`  A content stream with no /Filter that starts with a
zlib header and is not a valid deflate stream, with readable operators after the
header. `Pdf::decode_stream` tries to inflate a stream that looks like zlib and,
when that fails, keeps the raw bytes and returns them as the decoded content
(`crates/sigha-formats/src/pdf.rs:1415`). So the operators after the header are
parsed as page content: the file's compressed bytes are handed to the reader as
if they were text.

    sigha fixtures/guard/no-filter-bad-zlib.pdf /tmp/out.txt   -> LEAKED

`font-stream-past-the-cap.pdf`  A page whose font stream decodes to 65 MiB, past
`MAX_STREAM` (64 MiB), so `decode_stream` refuses it. The refusal is swallowed
(`crates/sigha-formats/src/pdf_text.rs:1765`), the font ends up with no mapping,
and the page still reads: the text comes out and nothing names the font.

    sigha fixtures/guard/font-stream-past-the-cap.pdf /tmp/out.txt -> REAL TEXT, no warning
"""
import zlib, os

HERE = os.path.dirname(os.path.abspath(__file__))

def write_pdf(path, objs):
    out = b"%PDF-1.4\n"; offs = {}
    for n in sorted(objs):
        offs[n] = len(out); out += b"%d 0 obj\n" % n + objs[n] + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for n in sorted(objs):
        out += b"%010d 00000 n \n" % offs[n]
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
    open(path, "wb").write(out)

def no_filter_bad_zlib():
    stream = bytes([0x78, 0x9C]) + b"BT /F1 12 Tf 20 100 Td (LEAKED) Tj ET"
    write_pdf(os.path.join(HERE, "no-filter-bad-zlib.pdf"), {
        1: b"<< /Type /Catalog /Pages 2 0 R >>",
        2: b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        3: b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
        4: b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        5: b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream",
    })

def font_stream_past_the_cap():
    font = zlib.compress(b"\x00" * (65 << 20))          # decodes to 65 MiB > MAX_STREAM
    content = zlib.compress(b"BT /F1 12 Tf 20 100 Td (REAL TEXT) Tj ET")
    write_pdf(os.path.join(HERE, "font-stream-past-the-cap.pdf"), {
        1: b"<< /Type /Catalog /Pages 2 0 R >>",
        2: b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        3: b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 6 0 R >>",
        4: b"<< /Type /Font /Subtype /TrueType /BaseFont /Fake /FirstChar 32 /LastChar 126 /Widths [%s] /FontDescriptor 5 0 R >>" % b" ".join([b"500"] * 95),
        5: b"<< /Type /FontDescriptor /FontName /Fake /Flags 4 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 /FontFile2 7 0 R >>",
        6: b"<< /Length %d /Filter /FlateDecode >>\nstream\n" % len(content) + content + b"\nendstream",
        7: b"<< /Length %d /Length1 68157440 /Filter /FlateDecode >>\nstream\n" % len(font) + font + b"\nendstream",
    })

if __name__ == "__main__":
    no_filter_bad_zlib()
    font_stream_past_the_cap()
    print("wrote no-filter-bad-zlib.pdf and font-stream-past-the-cap.pdf")
