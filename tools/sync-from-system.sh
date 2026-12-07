#!/usr/bin/env bash
# Pull the current versions of the shipped files from this machine back into
# the repo, so Tesseract can follow your live setup.
#
#   tools/sync-from-system.sh            sync everything
#   tools/sync-from-system.sh --dry-run  show what rsync would change
#
# What it does NOT copy (kept out on purpose):
#   * ~/.config/widgets/layout.json  (your personal layout; config/widgets/layout.json
#     is a hand-written neutral default and is never touched here)
#   * build output (target/), *.bak*, __pycache__
#   * ~/.XCompose, credentials, anything under ~/.config except what is listed below
# After copying, the redactions in tools/patches/ are re-applied (they make
# claude-launcher/claude-term free of personal paths), and tools/scan.sh runs; the
# script exits non-zero if the scan finds personal data.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
DRY=''
[[ ${1:-} == --dry-run || ${1:-} == -n ]] && DRY=--dry-run

# Where things live on this machine. Override from the environment if yours differ.
WIDGETS_SRC=${WIDGETS_SRC:-$HOME/Work/desktop-widgets}
EXT_DIR=${EXT_DIR:-$HOME/.local/share/gnome-shell/extensions}
BIN_DIR=${BIN_DIR:-$HOME/.local/bin}
ICON_DIR=${ICON_DIR:-$HOME/.local/share/icons}
SPLASH_SRC=${SPLASH_SRC:-/usr/share/plymouth/themes/explodingcb}
CLAUDE_CU_SRC=${CLAUDE_CU_SRC:-$HOME/Work/claude-cu}

EXCLUDES=(--exclude=target/ --exclude=.git/ --exclude='*.bak*' --exclude=__pycache__/ --exclude='*.pyc')
sync() { # src dst
    [[ -e $1 ]] || { echo "skip (missing): $1" >&2; return 0; }
    echo "sync: ${1/#$HOME/\~}"
    rsync -a --delete $DRY "${EXCLUDES[@]}" "$1" "$2"
}

echo "== widgets (source only)"
sync "$WIDGETS_SRC/" "$ROOT/components/widgets/"

echo "== extensions (panel-arrange, slide-notifications: xml + compiled schema included)"
for u in panel-arrange@local slide-notifications@local; do
    sync "$EXT_DIR/$u/" "$ROOT/components/extensions/$u/"
done

echo "== PC Clean"
for f in pc-clean pc-clean-app; do
    [[ -n $DRY ]] || install -m755 "$BIN_DIR/$f" "$ROOT/components/pc-clean/$f"
done
if [[ -z $DRY ]]; then
    # Launcher: absolute home path becomes @HOME@ (the installer substitutes it back).
    sed "s#$HOME#@HOME@#g" "${XDG_DATA_HOME:-$HOME/.local/share}/applications/pc-clean.desktop" \
        > "$ROOT/components/pc-clean/pc-clean.desktop"
    cp "$ICON_DIR/Yaru-tiles12/256x256/apps/pc-clean.png" "$ROOT/components/pc-clean/pc-clean.png"
fi

echo "== icon theme"
sync "$ICON_DIR/Yaru-tiles12/" "$ROOT/components/icons/Yaru-tiles12/"

echo "== boot splash (renamed explodingcb -> tesseract)"
if [[ -d $SPLASH_SRC ]]; then
    dst=$ROOT/components/plymouth/tesseract
    if [[ -z $DRY ]]; then
        # Keep tesseract.plymouth/.script (renamed, edited by hand); refresh the images.
        find "$SPLASH_SRC" -maxdepth 1 -name '*.png' -exec cp {} "$dst/" \;
        # Script: same body, our header comment.
        sed 's/^# Omarchy Plymouth Theme Script/# Tesseract Plymouth theme script (derived from the Omarchy theme script)/' \
            "$SPLASH_SRC/$(basename "$SPLASH_SRC").script" > "$dst/tesseract.script"
    else
        echo "  (would refresh images and script)"
    fi
fi

echo "== input method environment"
[[ -z $DRY ]] && cp "$HOME/.config/environment.d/90-gnome-ibus.conf" "$ROOT/config/environment.d/90-gnome-ibus.conf"

echo "== Claude extras (read-only copy, then redaction patches)"
for u in claude-usage@local claude-launcher@local claude-eyes@local; do
    sync "$EXT_DIR/$u/" "$ROOT/components/claude-extras/extensions/$u/"
done
if [[ -z $DRY ]]; then
    for b in claude-eyes claude-term claude-browser claude-sudo claude-sudo-askpass; do
        install -m755 "$BIN_DIR/$b" "$ROOT/components/claude-extras/bin/$b"
    done
    P=$ROOT/tools/patches
    apply() { # patch target
        if patch -s --no-backup-if-mismatch "$2" <"$P/$1.patch"; then echo "  patched: ${2#"$ROOT"/}"
        else echo "  PATCH FAILED: $1 (the source changed; refresh tools/patches/$1.patch)" >&2; FAILED=1; fi
    }
    FAILED=0
    apply claude-launcher-js   "$ROOT/components/claude-extras/extensions/claude-launcher@local/extension.js"
    apply claude-launcher-meta "$ROOT/components/claude-extras/extensions/claude-launcher@local/metadata.json"
    apply claude-term          "$ROOT/components/claude-extras/bin/claude-term"
    find "$ROOT/components" -name '*.orig' -o -name '*.rej' | xargs -r rm -f
    ((FAILED)) && exit 1
fi

echo "== claude-cu (agent desktop control)"
if [[ -d $CLAUDE_CU_SRC ]]; then
    sync "$CLAUDE_CU_SRC/cu/" "$ROOT/components/agent-desktop/cu/"
    if [[ -z $DRY ]]; then
        cp "$CLAUDE_CU_SRC/helper/desk-input.c" \
           "$CLAUDE_CU_SRC"/helper/*-v1.{c,h,xml} \
           "$ROOT/components/agent-desktop/helper/"
        cp "$CLAUDE_CU_SRC"/firefox-dist/agent-desktop-bridge-*.xpi \
           "$ROOT/components/agent-desktop/firefox-dist/"
    else
        echo "  (would refresh helper sources and Firefox xpi)"
    fi
fi

[[ -n $DRY ]] && exit 0
echo "== strip image metadata"
# Renders (e.g. Blender) embed text chunks such as the source .blend path.
find "$ROOT/components" -name '*.png' -print0 | while IFS= read -r -d '' f; do
    magick "$f" -strip "PNG32:$f"
done
echo "== scan"
"$ROOT/tools/scan.sh"
echo "Synced. Review with: git -C $ROOT status && git -C $ROOT diff --stat"
