#!/usr/bin/env bash
# Secret / personal-data scan of the repo. Exit 1 if anything suspicious is found.
# Run by sync-from-system.sh after every sync; run it yourself before committing.
set -uo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

PATTERN='culbertson|explodingcommandblock|@gmail|token|secret|password|api[_-]?key|/home/[a-z]|chase'
# IPv4 addresses (version-like 0.x and 127.0.0.1 are ignored), tailnet names.
IP='\b([0-9]{1,3}\.){3}[0-9]{1,3}\b'
TAILNET='\.ts\.net|tailscale\.net|[a-z0-9-]+\.beta\.tailscale'

hits=0
scan() { # label regex
    local out
    out=$(grep -rIiEn --exclude-dir=.git --exclude-dir=target --exclude-dir=.cache --exclude-dir=release --exclude=scan.sh \
        --exclude=Cargo.lock --exclude='*.svg' -e "$2" . 2>/dev/null | grep -v -E "$ALLOW" || true)
    if [[ -n $out ]]; then printf '== %s\n%s\n' "$1" "$out"; hits=1; fi
}

# Justified matches. One line per reason.
ALLOW=$(cat <<'A' | paste -sd'|'
claude-extras/bin/claude-sudo
steps/18-claude-extras\.sh:[0-9]+:.*password in a dialog
plymouth/tesseract/tesseract\.script:.*password
widgets/src/data\.rs:[0-9]+:.*password prompt
widgets/src/data\.rs:[0-9]+:.*without a password by polkit
widgets/src/widgets/cpucap\.rs:[0-9]+:.*no password: see org\.local\.cpucap\.policy
agent-desktop/cu/a11y\.py:[0-9]+:.*password text
agent-desktop/cu/tools\.py:[0-9]+:.*~40k tokens
agent-desktop/cu/tools\.py:[0-9]+:.*token by token
agent-desktop/skills/desktop-control/SKILL\.md:[0-9]+:.*password
claude-browser:[0-9]+:.*Chrome/
Co-Authored-By
README\.md:[0-9]+:.*(password|secrets)
127\.0\.0\.1
A
)

scan "personal data / secrets" "$PATTERN"
scan "IP addresses" "$IP"
scan "tailnet names" "$TAILNET"

# Images can carry text metadata (a render's source path, author, camera).
img=$(find . \( -path ./.git -o -path ./iso/.cache -o -path ./iso/release \) -prune -o \( -name '*.png' -o -name '*.jpg' \) -print0 \
    | xargs -0 -r grep -a -l -iE "$PATTERN|tEXtAuthor|tEXtFile" 2>/dev/null || true)
if [[ -n $img ]]; then printf '== image metadata (run: magick FILE -strip PNG32:FILE)\n%s\n' "$img"; hits=1; fi

if ((hits)); then
    echo; echo "scan: review the matches above (fix them, or add a justified entry to ALLOW in tools/scan.sh)"; exit 1
fi
echo "scan: clean"
