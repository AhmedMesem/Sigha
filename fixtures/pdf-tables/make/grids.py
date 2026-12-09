#!/usr/bin/env python3
"""Write the table fixtures this tree generates itself, and nothing else.

Run from the repository root:

    python3 fixtures/pdf-tables/make/grids.py

Each function below writes one PDF with a standard-library PDF writer (no
third-party module, so the file can be regenerated on a machine with nothing
installed) and prints the cells it put on the page. The printed cells are the
generator's intent, not the truth: truth is read off the rendered page at the
dpi the truth file's header names, and where the two disagree the page wins.

Every page is built from the fourteen standard fonts, so no font is embedded and
nothing in these files is someone else's.
"""
import os
import sys

PAGE_W, PAGE_H = 595, 842  # A4 in points


class Pdf:
    """A one-page PDF with a text and a line primitive, and nothing else."""

    def __init__(self):
        self.ops = []

    def line(self, x0, y0, x1, y1, w=0.6):
        self.ops.append(f"{w} w {x0:.2f} {y0:.2f} m {x1:.2f} {y1:.2f} l S")

    def text(self, x, y, s, size=10, font="F1"):
        esc = s.replace("\\", r"\\").replace("(", r"\(").replace(")", r"\)")
        self.ops.append(f"BT /{font} {size} Tf {x:.2f} {y:.2f} Td ({esc}) Tj ET")

    def bytes(self):
        content = "\n".join(self.ops).encode("latin-1")
        objs = []
        objs.append(b"<< /Type /Catalog /Pages 2 0 R >>")
        objs.append(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        objs.append(
            (
                f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] "
                f"/Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>"
            ).encode()
        )
        objs.append(
            b"<< /Length " + str(len(content)).encode() + b" >>\nstream\n" + content + b"\nendstream"
        )
        objs.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
        objs.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>")
        out = bytearray(b"%PDF-1.4\n")
        offsets = []
        for i, body in enumerate(objs, start=1):
            offsets.append(len(out))
            out += f"{i} 0 obj\n".encode() + body + b"\nendobj\n"
        xref = len(out)
        out += f"xref\n0 {len(objs)+1}\n".encode()
        out += b"0000000000 65535 f \n"
        for off in offsets:
            out += f"{off:010d} 00000 n \n".encode()
        out += (
            f"trailer\n<< /Size {len(objs)+1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        ).encode()
        return bytes(out)


def grid_2x4_one_empty_cell():
    """A 2 by 4 ruled grid: a header row of four cells, and a body row whose
    second cell is drawn and empty. The property is that the empty cell is
    neither invented nor dropped: four cells in the header, four ruled cells in
    the body, one of them holding nothing."""
    p = Pdf()
    x0, y0 = 72.0, 640.0
    cw, ch = 108.0, 26.0
    cols, rows = 4, 2
    cells = [
        (0, 0, "HEAD 1"), (0, 1, "HEAD 2"), (0, 2, "HEAD 3"), (0, 3, "HEAD 4"),
        (1, 0, "BODY 1"), (1, 2, "BODY 3"), (1, 3, "BODY 4"),
    ]
    for c in range(cols + 1):
        p.line(x0 + c * cw, y0, x0 + c * cw, y0 + rows * ch)
    for r in range(rows + 1):
        p.line(x0, y0 + r * ch, x0 + cols * cw, y0 + r * ch)
    for (r, c, s) in cells:
        p.text(x0 + c * cw + 4, y0 + (rows - 1 - r) * ch + 9, s, 10)
    for i in range(1, 5):
        p.text(x0, y0 - 40 - (i - 1) * 16, f"{i}. list item {i}", 10)
    return p, cells


DOCS = {
    "grid-2x4-one-empty-cell.pdf": grid_2x4_one_empty_cell,
}


def main(argv):
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
    want = argv[1:] or sorted(DOCS)
    for name in want:
        p, cells = DOCS[name]()
        path = os.path.join(out, name)
        with open(path, "wb") as f:
            f.write(p.bytes())
        print(f"{name}: {len(cells)} cells with text")
        for (r, c, s) in cells:
            print(f"C\t{r}\t{c}\t{s}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
