#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Makes the test archives with independent tools (plan 0089): Info-ZIP
# zip, Python's zipfile, GNU tar, gzip, xz, bzip2 and zstd. Run from this
# folder; the outputs are checked in, so tests need none of the tools.
set -eu
here=$(pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

mkdir -p tree/docs/deep tree/photos "tree/a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive"
printf 'Hello from the archive.\n' > tree/readme.txt
i=0
while [ $i -lt 200 ]; do printf 'Line %d of the notes, repeated so that it compresses.\n' $i; i=$((i + 1)); done > tree/docs/notes.md
python3 -c "import random,sys; r=random.Random(89); sys.stdout.buffer.write(bytes(r.randrange(256) for _ in range(3000)))" > tree/docs/deep/data.bin
printf 'Grüße\n' > "tree/Grüße.txt"
printf 'deep\n' > "tree/a-folder-whose-name-is-long-enough/to-need-a-gnu-or-pax-long-name/in-a-tar-archive/file.txt"
ln -s readme.txt tree/link
find tree -exec touch -h -d '2026-12-19 12:00:00 UTC' {} +

# ZIP: Info-ZIP (deflate, folders, a stored symlink) and a password one;
# Python's with ZIP64 records forced, and one with a bzip2-method entry.
(cd tree && zip -q -X -r -y "$here/info.zip" .)
(cd tree && zip -q -X -P secret "$here/protected.zip" readme.txt docs/notes.md)
python3 - "$here/zip64.zip" "$here/bzip2-method.zip" <<'EOF'
import sys, zipfile
with zipfile.ZipFile(sys.argv[2], "w") as z:
    z.writestr(zipfile.ZipInfo("readme.txt", date_time=(2026, 12, 19, 12, 0, 0)),
               open("tree/readme.txt", "rb").read(), compress_type=zipfile.ZIP_BZIP2)
    z.writestr(zipfile.ZipInfo("stored.txt", date_time=(2026, 12, 19, 12, 0, 0)), b"stored\n")
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    for name in ["readme.txt", "docs/notes.md", "docs/deep/data.bin"]:
        info = zipfile.ZipInfo(name, date_time=(2026, 12, 19, 12, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        with z.open(info, "w", force_zip64=True) as out:
            out.write(open("tree/" + name, "rb").read())
EOF

# TAR: GNU, PAX and ustar formats; compressed with each tool.
tar_opts="--sort=name --owner=0 --group=0 --numeric-owner --mtime=2026-12-19T12:00:00Z"
tar $tar_opts --format=gnu -cf "$here/gnu.tar" tree
tar $tar_opts --format=pax --pax-option=delete=atime,delete=ctime -cf "$here/pax.tar" tree
tar $tar_opts --format=ustar -cf "$here/ustar.tar" tree/readme.txt tree/docs
gzip -n -9 -c "$here/pax.tar" > "$here/pax.tar.gz"
xz -9 -c "$here/pax.tar" > "$here/pax.tar.xz"
bzip2 -9 -c "$here/pax.tar" > "$here/pax.tar.bz2"
zstd -q -19 -c "$here/pax.tar" > "$here/pax.tar.zst"

# Single compressed files; gzip keeps the name.
cp tree/docs/notes.md notes.md
touch -d '2026-12-19 12:00:00 UTC' notes.md
gzip -9 -c -N notes.md > "$here/notes.md.gz"
xz -9 -c notes.md > "$here/notes.md.xz"
bzip2 -9 -c notes.md > "$here/notes.md.bz2"
zstd -q -19 -c notes.md > "$here/notes.md.zst"
