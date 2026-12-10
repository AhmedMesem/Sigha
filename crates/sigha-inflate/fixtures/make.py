#!/usr/bin/env python3
"""Freeze the fixture corpus for sigha-inflate.

Run once, then check in the output. The blobs are the fixtures; this script is
the record of where they came from and how to make them again if the corpus has
to be widened. It is not a build step and not a dependency of the crate: the
crate has no dependencies at all, and the tests read the frozen bytes.

The compressor used here is the system zlib through Python's stdlib. Its exact
output bytes are frozen, so nothing at test time depends on its version.

    python3 make.py
"""

import hashlib
import os
import struct
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))


def xorshift(n, seed=0x9E3779B9):
    """Deterministic bytes with no structure a compressor can exploit."""
    out = bytearray()
    x = seed & 0xFFFFFFFF
    while len(out) < n:
        x ^= (x << 13) & 0xFFFFFFFF
        x ^= x >> 17
        x ^= (x << 5) & 0xFFFFFFFF
        out += struct.pack("<I", x)
    return bytes(out[:n])


def text(n):
    seed = (
        b"The quick brown fox jumps over the lazy dog. "
        b"Pack my box with five dozen liquor jugs. "
        b"Sixteen zips of zephyrs zigzagged. "
    )
    out = bytearray()
    i = 0
    while len(out) < n:
        out += seed
        out += str(i).encode()
        i += 1
    return bytes(out[:n])


def arabic(n):
    line = "بسم الله الرحمن الرحيم، هذا نص عربي للتجربة. المكاتب تقرأ الملفات. ".encode()
    out = bytearray()
    while len(out) < n:
        out += line
    return bytes(out[:n])


def mixed(n):
    """Compressible and incompressible runs, so several blocks get emitted."""
    out = bytearray()
    while len(out) < n:
        out += text(4096)
        out += xorshift(4096, seed=len(out) + 1)
    return bytes(out[:n])


def deflate(data, level=6, wbits=15, strategy=zlib.Z_DEFAULT_STRATEGY):
    c = zlib.compressobj(level, zlib.DEFLATED, wbits, 8, strategy)
    return c.compress(data) + c.flush()


class BitW:
    """Least-significant-bit-first writer, for hand-crafted bad streams."""

    def __init__(self):
        self.out = bytearray()
        self.buf = 0
        self.held = 0

    def bits(self, value, n):
        self.buf |= (value & ((1 << n) - 1)) << self.held
        self.held += n
        while self.held >= 8:
            self.out.append(self.buf & 0xFF)
            self.buf >>= 8
            self.held -= 8

    def code(self, value, n):
        """Huffman codes go out most-significant bit first."""
        r = 0
        for i in range(n):
            r |= ((value >> i) & 1) << (n - 1 - i)
        self.bits(r, n)

    def align(self):
        pad = (8 - self.held % 8) % 8
        if pad:
            self.bits(0, pad)

    def done(self):
        self.align()
        return bytes(self.out)


def crafted_btype3():
    w = BitW()
    w.bits(1, 1)   # BFINAL
    w.bits(3, 2)   # BTYPE 3, undefined
    return w.done()


def crafted_distance_too_far():
    w = BitW()
    w.bits(1, 1)      # BFINAL
    w.bits(1, 2)      # BTYPE 01, fixed Huffman
    w.code(0b0000001, 7)  # literal/length symbol 257: length 3
    w.code(0, 5)          # distance code 0: distance 1, with nothing produced
    return w.done()


def crafted_stored_len_mismatch():
    w = BitW()
    w.bits(1, 1)
    w.bits(0, 2)
    w.align()
    w.bits(5, 16)      # LEN 5
    w.bits(0, 16)      # NLEN 0, where 5's complement would be 0xFFFA
    return w.done()


def crafted_over_subscribed():
    """Four code-length codes, each one bit long: no bit sequence can be read."""
    w = BitW()
    w.bits(1, 1)
    w.bits(2, 2)      # BTYPE 10, dynamic
    w.bits(0, 5)      # HLIT 257
    w.bits(0, 5)      # HDIST 1
    w.bits(0, 4)      # HCLEN 4
    for _ in range(4):  # order 16, 17, 18, 0 all get length 1
        w.bits(1, 3)
    return w.done()


def crafted_repeat_with_no_previous():
    """A code-length table whose first symbol is 'repeat the previous length'."""
    w = BitW()
    w.bits(1, 1)
    w.bits(2, 2)
    w.bits(0, 5)      # HLIT 257
    w.bits(0, 5)      # HDIST 1
    w.bits(0, 4)      # HCLEN 4, order 16, 17, 18, 0
    w.bits(1, 3)      # symbol 16 gets length 1
    w.bits(0, 3)      # 17 zero
    w.bits(0, 3)      # 18 zero
    w.bits(1, 3)      # symbol 0 gets length 1
    w.code(1, 1)      # symbol 16, with nothing before it to repeat
    return w.done()


def crafted_no_end_of_block():
    """A valid code table that never defines symbol 256."""
    order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]
    w = BitW()
    w.bits(1, 1)
    w.bits(2, 2)
    w.bits(0, 5)      # HLIT 257
    w.bits(0, 5)      # HDIST 1
    w.bits(14, 4)     # HCLEN 18
    for slot in order[:18]:
        w.bits(1 if slot in (1, 18) else 0, 3)
    # canonical: symbol 1 -> code 0, symbol 18 -> code 1
    w.code(0, 1)      # length 1 for literal 0
    w.code(0, 1)      # length 1 for literal 1
    w.code(1, 1)      # symbol 18
    w.bits(138 - 11, 7)  # 138 zero lengths
    w.code(1, 1)      # symbol 18
    w.bits(118 - 11, 7)  # 118 zero lengths, the last of them the distance code
    return w.done()


def zlib_header(cmf, flg_extra):
    flg = flg_extra
    while ((cmf << 8) | flg) % 31 != 0:
        flg = (flg + 1) & 0xFF
        if flg & 0x20 != flg_extra & 0x20:
            break
    return bytes([cmf, flg])


def main():
    ok = []
    bad = []

    def add_ok(name, kind, plain, blob):
        ok.append((name, kind, plain, blob))

    add_ok("empty", "zlib", b"", deflate(b""))
    add_ok("one-byte", "zlib", b"A", deflate(b"A"))
    add_ok("text", "zlib", text(4096), deflate(text(4096)))
    add_ok("arabic", "zlib", arabic(2048), deflate(arabic(2048), level=9))
    add_ok("zeros-1m", "zlib", bytes(1 << 20), deflate(bytes(1 << 20)))
    add_ok("ab-repeat", "zlib", b"ab" * 50000, deflate(b"ab" * 50000, level=9))
    long_dist = xorshift(32768)
    add_ok("long-dist", "zlib", long_dist + long_dist, deflate(long_dist + long_dist, level=9))
    add_ok("random-32k", "zlib", xorshift(32768), deflate(xorshift(32768)))
    add_ok("level-0", "zlib", mixed(8192), deflate(mixed(8192), level=0))
    add_ok("level-1", "zlib", mixed(32768), deflate(mixed(32768), level=1))
    add_ok("level-9", "zlib", mixed(32768), deflate(mixed(32768), level=9))
    add_ok("mixed-200k", "zlib", mixed(200000), deflate(mixed(200000)))
    add_ok("fixed-strategy", "zlib", text(8192),
           deflate(text(8192), strategy=zlib.Z_FIXED))
    add_ok("raw-text", "raw", text(4096), deflate(text(4096), wbits=-15))
    add_ok("raw-level-0", "raw", mixed(4096), deflate(mixed(4096), wbits=-15, level=0))

    text_blob = deflate(text(4096))
    mixed_blob = deflate(mixed(200000))

    bad.append(("trunc-last", "zlib", "err:UnexpectedEnd", text_blob[:-1]))
    bad.append(("trunc-half", "zlib", "err:UnexpectedEnd", mixed_blob[: len(mixed_blob) // 2]))
    flipped = bytearray(text_blob)
    flipped[-1] ^= 0xFF
    bad.append(("bad-adler", "zlib", "err:BadAdler", bytes(flipped)))
    fcheck = bytearray(text_blob)
    fcheck[1] ^= 0x01
    bad.append(("bad-fcheck", "zlib", "err:BadZlibCheck", bytes(fcheck)))
    bad.append(("bad-cm", "zlib", "err:NotDeflate", b"\x79\x00" + text_blob[2:]))
    bad.append(("window-too-big", "zlib", "err:BadWindowSize",
                zlib_header(0x88, 0) + text_blob[2:]))
    bad.append(("need-dictionary", "zlib", "err:PresetDictionary",
                zlib_header(0x78, 0x20) + text_blob[2:]))
    bad.append(("btype3", "raw", "err:BadBlockType", crafted_btype3()))
    bad.append(("distance-too-far", "raw", "err:DistanceTooFar", crafted_distance_too_far()))
    bad.append(("stored-len-mismatch", "raw", "err:StoredLengthMismatch",
                crafted_stored_len_mismatch()))
    bad.append(("over-subscribed", "raw", "err:OverSubscribedCode", crafted_over_subscribed()))
    bad.append(("repeat-no-previous", "raw", "err:RepeatWithNoPrevious",
                crafted_repeat_with_no_previous()))
    bad.append(("no-end-of-block", "raw", "err:NoEndOfBlockCode", crafted_no_end_of_block()))

    lines = [
        "# name kind expect sha256-of-output bytes-of-output",
        "# generated by make.py; do not edit by hand",
    ]
    for name, kind, plain, blob in ok:
        with open(os.path.join(HERE, name + ".bin"), "wb") as f:
            f.write(blob)
        lines.append("%s %s ok %s %d" % (
            name, kind, hashlib.sha256(plain).hexdigest(), len(plain)))
    for name, kind, expect, blob in bad:
        with open(os.path.join(HERE, name + ".bin"), "wb") as f:
            f.write(blob)
        lines.append("%s %s %s - -" % (name, kind, expect))

    with open(os.path.join(HERE, "MANIFEST"), "w") as f:
        f.write("\n".join(lines) + "\n")

    total = sum(os.path.getsize(os.path.join(HERE, n + ".bin")) for n in
                [x[0] for x in ok] + [x[0] for x in bad])
    print("wrote %d fixtures, %d bytes, zlib %s" % (len(ok) + len(bad), total, zlib.ZLIB_VERSION))


if __name__ == "__main__":
    main()
