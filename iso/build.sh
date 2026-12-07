#!/usr/bin/env bash
# Build a bootable Tesseract x86_64 ISO on top of omacom/omarchy-iso.
# Usage: ./iso/build.sh [--fast] [--no-cache] [--clean]
set -euo pipefail

ISO_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO_ROOT=$(cd "$ISO_DIR/.." && pwd)
CACHE_DIR=$ISO_DIR/.cache
OMARCHY_ISO_DIR=$CACHE_DIR/omarchy-iso
EXT_CACHE=$CACHE_DIR/extensions
CARGO_CACHE=$CACHE_DIR/cargo
OEM_STAGE=$CACHE_DIR/oem
RELEASE_DIR=$ISO_DIR/release

FAST=''
NO_CACHE=''
CLEAN=0
while (($#)); do
    case $1 in
        --fast) FAST=--fast ;;
        --no-cache) NO_CACHE=--no-cache ;;
        --clean) CLEAN=1 ;;
        -h|--help)
            echo "Usage: ./iso/build.sh [--fast] [--no-cache] [--clean]"
            exit 0
            ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
    shift
done

for cmd in git docker cargo curl unzip python3 sha256sum; do
    command -v "$cmd" >/dev/null 2>&1 || { echo "error: missing required tool: $cmd" >&2; exit 1; }
done

if ((CLEAN)); then
    rm -rf "$EXT_CACHE" "$CARGO_CACHE" "$OEM_STAGE" "$OMARCHY_ISO_DIR"
fi

mkdir -p "$CACHE_DIR" "$EXT_CACHE" "$CARGO_CACHE" "$OEM_STAGE/scripts" "$RELEASE_DIR"

echo "== 1. Syncing omacom/omarchy-iso"
if [[ ! -d $OMARCHY_ISO_DIR/.git ]]; then
    git clone --depth 1 https://github.com/omacom/omarchy-iso.git "$OMARCHY_ISO_DIR"
else
    git -C "$OMARCHY_ISO_DIR" reset --hard HEAD >/dev/null
    git -C "$OMARCHY_ISO_DIR" clean -fd >/dev/null
fi

echo "== 2. Pre-fetching Rust crates for widgets-host"
CARGO_HOME="$CARGO_CACHE" cargo fetch --locked --manifest-path "$REPO_ROOT/components/widgets/Cargo.toml"

echo "== 3. Pre-fetching GNOME Shell 51 extensions"
fetch_ext() {
    local uuid=$1 dest=$EXT_CACHE/$1
    if [[ -f $dest/metadata.json ]]; then
        echo "  cached: $uuid"
        return 0
    fi
    local tmp meta url zip
    tmp=$(mktemp -d)
    meta=$(curl -fsSL "https://extensions.gnome.org/extension-info/?uuid=$uuid&shell_version=51")
    url=$(printf '%s' "$meta" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("download_url",""))')
    if [[ -z $url ]]; then
        echo "error: no GNOME 51 build found on extensions.gnome.org for $uuid" >&2
        rm -rf "$tmp"
        exit 1
    fi
    zip=$tmp/ext.zip
    curl -fsSL -o "$zip" "https://extensions.gnome.org$url"
    mkdir -p "$dest"
    unzip -qo "$zip" -d "$dest"
    rm -rf "$tmp"
    echo "  fetched: $uuid"
}
for uuid in \
    dash-to-dock@micxgx.gmail.com \
    just-perfection-desktop@just-perfection \
    compiz-alike-magic-lamp-effect@hermes83.github.com \
    tilingshell@ferrarodomenico.com; do
    fetch_ext "$uuid"
done

echo "== 4. Staging Tesseract install-time hook and patching omarchy-iso"
install -m0755 "$ISO_DIR/hooks/10-tesseract.sh" "$OEM_STAGE/scripts/10-tesseract.sh"
chmod +x "$ISO_DIR/hooks/rootfs-customize.sh" "$ISO_DIR/hooks/dconf-defaults.sh"

# Append Tesseract packages (GNOME + AI desktop control) to builder/image.packages
python3 - "$REPO_ROOT/packages/gnome.txt" "$REPO_ROOT/packages/claude-extras.txt" "$OMARCHY_ISO_DIR/builder/image.packages" <<'PY'
import pathlib, sys

extra = []
for p in sys.argv[1:3]:
    for line in pathlib.Path(p).read_text(encoding="utf-8").splitlines():
        pkg = line.split("#", 1)[0].strip()
        if pkg:
            extra.append(pkg)

img_pkgs = pathlib.Path(sys.argv[3])
existing = set()
for line in img_pkgs.read_text(encoding="utf-8").splitlines():
    pkg = line.split("#", 1)[0].strip()
    if pkg:
        existing.add(pkg)

add = [p for p in dict.fromkeys(extra) if p not in existing]
if add:
    txt = img_pkgs.read_text(encoding="utf-8").rstrip() + "\n\n# Tesseract GNOME + AI desktop control packages\n" + "\n".join(add) + "\n"
    img_pkgs.write_text(txt, encoding="utf-8")
PY

# Inject two-stage pacstrap (ensuring grep & systemctl exist before package scriptlets)
# and rootfs customization hook into builder/build-root-image.sh before machine-id reset.
python3 - "$OMARCHY_ISO_DIR/builder/build-root-image.sh" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")

pac_anchor = 'pacstrap -C "$effective_pacman_conf" -c -G -M "$root" "${packages[@]}"'
pac_hook = (
    'pacstrap -C "$effective_pacman_conf" -c -G -M "$root" bash coreutils grep\n'
    'pacstrap -C "$effective_pacman_conf" -c -G -M "$root" systemd\n'
    + pac_anchor
)
assert txt.count(pac_anchor) == 1, f"unexpected pacstrap anchor count in {p}"
txt = txt.replace(pac_anchor, pac_hook, 1)

anchor = ': >"$root/etc/machine-id"'
hook = 'if [[ -x /tesseract/iso/hooks/rootfs-customize.sh ]]; then\n  bash /tesseract/iso/hooks/rootfs-customize.sh "$root"\nfi\n\n' + anchor
assert txt.count(anchor) == 1, f"unexpected anchor count in {p}"
p.write_text(txt.replace(anchor, hook), encoding="utf-8")
PY

# Adjust package count & ISO size gates for GNOME + AI tools in builder/build-iso.sh,
# and exclude conflicting/heavy stock packages (e.g. folio vs nautilus).
python3 - "$ISO_DIR/hooks/exclude.packages" "$OMARCHY_ISO_DIR/builder/aarch64-only.packages" "$OMARCHY_ISO_DIR/builder/build-iso.sh" <<'PY'
import pathlib, sys

excl_src, aarch64_only_p, build_iso_p = [pathlib.Path(x) for x in sys.argv[1:4]]
excl = [l.split("#", 1)[0].strip() for l in excl_src.read_text(encoding="utf-8").splitlines()]
excl = [x for x in excl if x]

existing = {
    l.split("#", 1)[0].strip()
    for l in aarch64_only_p.read_text(encoding="utf-8").splitlines()
    if l.split("#", 1)[0].strip()
}
add = [x for x in excl if x not in existing]
if add:
    aarch64_only_p.write_text(
        aarch64_only_p.read_text(encoding="utf-8").rstrip() + "\n\n# Tesseract x86_64 exclusions\n" + "\n".join(add) + "\n",
        encoding="utf-8",
    )

txt = build_iso_p.read_text(encoding="utf-8")
assert "expected_packages > 2000" in txt
assert "iso_fail_bytes=7700000000" in txt
txt = txt.replace("expected_packages > 2000", "expected_packages > 2800", 1)
txt = txt.replace("iso_fail_bytes=7700000000", "iso_fail_bytes=9500000000", 1)

img_anchor = '  fi | sort -u\n}'
img_repl = (
    '  fi | { grep -Fxv -f <(grep -hv \'^#\\|^$\' /builder/aarch64-only.packages) || true; } | sort -u\n}'
)
assert txt.count(img_anchor) == 1, "image_package_list sort -u anchor not found in build-iso.sh"
txt = txt.replace(img_anchor, img_repl, 1)
build_iso_p.write_text(txt, encoding="utf-8")
PY

# Allow oem/scripts/10-tesseract.sh to run on normal interactive installs too
python3 - "$OMARCHY_ISO_DIR/configs/airootfs/usr/share/omarchy-iso/orchestrator/context.py" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
old = 'oem_dir=_optional_path(os.environ.get("OMARCHY_INSTALL_OEM_DIR")) if defer_provisioning else None,'
new = 'oem_dir=_optional_path(os.environ.get("OMARCHY_INSTALL_OEM_DIR")),'
assert old in txt, "oem_dir line not found in context.py"
p.write_text(txt.replace(old, new, 1), encoding="utf-8")
PY

# Brand the live installer console with the Tesseract logo
install -Dm0644 "$ISO_DIR/hooks/installer-logo.txt" \
    "$OMARCHY_ISO_DIR/configs/airootfs/usr/share/omarchy-iso/tesseract-logo.txt"
python3 - "$OMARCHY_ISO_DIR/configs/airootfs/root/configurator" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
old = 'LOGO_PATH="$OMARCHY_PATH/logo.txt"'
new = 'LOGO_PATH="/usr/share/omarchy-iso/tesseract-logo.txt"\n[[ -r $LOGO_PATH ]] || LOGO_PATH="$OMARCHY_PATH/logo.txt"'
assert old in txt, "LOGO_PATH not found in configurator"
p.write_text(txt.replace(old, new, 1), encoding="utf-8")
PY

# Mount Tesseract repo, caches, and OEM hook into the Docker build container
python3 - "$OMARCHY_ISO_DIR/bin/omarchy-iso-make" "$REPO_ROOT" "$EXT_CACHE" "$CARGO_CACHE" "$OEM_STAGE" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
repo, ext_c, cargo_c, oem_s = sys.argv[2:6]
txt = p.read_text(encoding="utf-8")
anchor = '  -v "$BUILD_ROOT/configs:/configs:ro"\n)'
mounts = (
    '  -v "$BUILD_ROOT/configs:/configs:ro"\n'
    f'  -v "{repo}:/tesseract:ro"\n'
    f'  -v "{ext_c}:/tesseract-ext:ro"\n'
    f'  -v "{cargo_c}:/cargo-cache:ro"\n'
    f'  -v "{oem_s}:/oem:ro"\n'
    ')'
)
assert txt.count(anchor) == 1, "DOCKER_ARGS anchor not found in omarchy-iso-make"
p.write_text(txt.replace(anchor, mounts), encoding="utf-8")
PY

echo "== 5. Building bootable Tesseract ISO via Docker (this takes ~10-25 minutes)"
(cd "$OMARCHY_ISO_DIR" && ./bin/omarchy-iso-make --no-boot-offer $FAST $NO_CACHE)

built=$(ls -t "$OMARCHY_ISO_DIR/release/"*.iso | head -n1)
[[ -f $built ]] || { echo "error: no ISO produced in $OMARCHY_ISO_DIR/release" >&2; exit 1; }
date_tag=$(date +%Y.%m.%d)
out_iso="$RELEASE_DIR/tesseract-${date_tag}-x86_64.iso"
mv -f "$built" "$out_iso"
(
    cd "$RELEASE_DIR"
    sha256sum "$(basename "$out_iso")" > "$(basename "$out_iso").sha256"
)

echo
echo "Built bootable ISO: $out_iso"
ls -lh "$out_iso" "$out_iso.sha256"
