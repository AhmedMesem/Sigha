#!/bin/sh
# The squashfs fixture, and the exact command that makes it.
#
#   v4-gzip-128k.sqfs  an image of the tree below: gzip blocks of 128 KiB, the
#                      tails of the small files in one fragment, no xattrs, every
#                      file owned by root, one timestamp everywhere
#
# The image is here because the reader in crates/sigha-squashfs has to be checked
# against the reference implementation's output and not only against this
# repository's own writer: a reader and a writer written by the same hand agree
# about a format they both got wrong.
#
# mksquashfs is not run by any test and is not installed by any workflow. This
# script is the record of how the bytes were made, and running it again on a
# machine with squashfs-tools 4.6.1 has to give the same bytes: the timestamp is
# pinned, every owner is root, and nothing in the tree is generated.
#
#   cd squashfs-tools-4.6.1/squashfs-tools
#   make GZIP_SUPPORT=1 XZ_SUPPORT=0 LZO_SUPPORT=0 LZ4_SUPPORT=0 ZSTD_SUPPORT=0 \
#        LZMA_XZ_SUPPORT=0
#
# The tree it images:
#
#   NOTICE                      6 bytes, "hello\n" - in the fragment
#   EMPTY                       0 bytes
#   assets/fonts/big.bin        143360 bytes, two blocks of a repeating line
#   assets/fonts/small.bin      100 bytes, 0x00 to 0x63 - in the fragment
#   assets/fonts/عربي.txt       16 bytes, a name that is not ASCII - in the fragment
#   usr/bin/sigha               18 bytes, mode 755 - in the fragment
#
# The point of that shape: one file longer than a block, four files whose tails
# share one fragment block, one empty file, a nested directory, and a name that
# is not ASCII.

set -eu
here=$(cd "$(dirname "$0")" && pwd)
work="${TMPDIR:-/tmp}/sigha-squashfs-fixture"
tree="$work/tree"

rm -rf "$work"
mkdir -p "$tree/assets/fonts" "$tree/usr/bin"

printf 'hello\n' > "$tree/NOTICE"
: > "$tree/EMPTY"
python3 - "$tree" <<'PY'
import sys
root = sys.argv[1]
line = b'0123456789abcdef' * 64
open(root + '/assets/fonts/big.bin', 'wb').write(line * 140)
open(root + '/assets/fonts/small.bin', 'wb').write(bytes(range(100)))
PY
printf '#!/bin/sh\necho hi\n' > "$tree/usr/bin/sigha"
chmod 755 "$tree/usr/bin/sigha"
printf 'ملف عربي\n' > "$tree/assets/fonts/عربي.txt"

# SOURCE_DATE_EPOCH and -mkfs-time cannot be given together: the tool refuses
# both at once, and the flags here are the ones that pin every timestamp.
env -u SOURCE_DATE_EPOCH mksquashfs "$tree" "$here/v4-gzip-128k.sqfs" \
    -comp gzip -b 131072 -noappend -no-xattrs -no-progress \
    -all-root -mkfs-time 0 -all-time 0

rm -rf "$work"
