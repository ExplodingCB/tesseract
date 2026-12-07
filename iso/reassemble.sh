#!/usr/bin/env bash
# Reassemble and verify a split Tesseract ISO downloaded from GitHub Releases.
set -euo pipefail

parts=(tesseract-*.iso.part-*)
if [[ ! -e ${parts[0]} ]]; then
    echo "error: no tesseract-*.iso.part-* files found in $(pwd)" >&2
    exit 1
fi

iso=${parts[0]%.part-*}
if [[ -f SHA256SUMS ]]; then
    echo "Verifying split part checksums..."
    grep -E '\.part-[0-9]+$' SHA256SUMS | sha256sum -c -
fi

echo "Reassembling $iso..."
cat "${parts[@]}" > "$iso"

if [[ -f SHA256SUMS ]]; then
    echo "Verifying final ISO checksum..."
    grep -F "  $iso" SHA256SUMS | sha256sum -c -
fi

echo "Done: $iso is ready to flash."
