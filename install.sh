#!/usr/bin/env bash
# Tesseract installer: turns a fresh Omarchy install into a GNOME setup.
# Run ./install.sh --help for usage.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export ROOT
# shellcheck source=lib/common.sh
source "$ROOT/lib/common.sh"

usage() {
    cat <<USAGE
Usage: ./install.sh [options] [step ...]

  (no steps)     run every default step, asking before anything risky
  step ...       run only the named steps (see --list); optional steps run
                 when named

Options:
  --list         list the steps and exit
  --dry-run      print what would be done; change nothing
  --yes, -y      answer every prompt with its default (optional steps stay off
                 unless you name them)
  --skip a,b     skip these steps
  --force        continue even if the Omarchy checks fail
  --help         this text
USAGE
}

# ---------------------------------------------------------------- steps
step_files() { find "$ROOT/steps" -maxdepth 1 -name '[0-9][0-9]-*.sh' | sort; }
step_name()  { local b; b=$(basename "$1" .sh); printf '%s\n' "${b#*-}"; }

load_step() { # FILE -> sets STEP_DESC, STEP_DEFAULT, defines step_run
    unset -f step_run
    STEP_DESC=''; STEP_DEFAULT=on
    # shellcheck disable=SC1090
    source "$1"
}

list_steps() {
    local f
    printf '%-18s %-8s %s\n' STEP DEFAULT DESCRIPTION
    for f in $(step_files); do
        load_step "$f"
        printf '%-18s %-8s %s\n' "$(step_name "$f")" "$STEP_DEFAULT" "$STEP_DESC"
    done
}

# ---------------------------------------------------------------- checks
preflight() {
    local bad=0
    [[ $EUID -ne 0 ]] || die "run as your normal user, not root (sudo is used where needed)"
    [[ -f /etc/arch-release ]] || { warn "this is not Arch Linux"; bad=1; }
    have pacman || { warn "pacman not found"; bad=1; }
    [[ -d /usr/share/omarchy ]] || { warn "/usr/share/omarchy not found: this does not look like Omarchy"; bad=1; }
    have limine || [[ -f /usr/bin/limine ]] || { warn "limine not found: Tesseract assumes Omarchy's Limine bootloader"; bad=1; }
    have sudo || { warn "sudo not found"; bad=1; }
    if ((bad)) && ! ((FORCE)); then
        die "preflight failed (use --force to continue anyway)"
    fi
    ((bad)) || ok "Omarchy detected ($(pacman -Q omarchy 2>/dev/null || echo unknown))"
}

# ---------------------------------------------------------------- main
FORCE=0; DO_LIST=0; SKIP=','; WANT=()
while (($#)); do
    case $1 in
        --list) DO_LIST=1 ;;
        --dry-run|-n) DRY=1 ;;
        --yes|-y) YES=1 ;;
        --force) FORCE=1 ;;
        --skip) shift; SKIP=",${1:-},";;
        --skip=*) SKIP=",${1#*=}," ;;
        --help|-h) usage; exit 0 ;;
        -*) usage >&2; die "unknown option: $1" ;;
        *) WANT+=("$1") ;;
    esac
    shift
done
export DRY YES

if ((DO_LIST)); then list_steps; exit 0; fi

# Validate named steps before doing anything.
declare -A KNOWN=()
for f in $(step_files); do KNOWN[$(step_name "$f")]=1; done
for s in "${WANT[@]:-}"; do
    [[ -z $s || -n ${KNOWN[$s]:-} ]] || die "unknown step: $s (try --list)"
done

say "${C_B}Tesseract${C_0}: GNOME for Omarchy$( ((DRY)) && printf ' (dry run: nothing will be changed)')"
preflight
if ! ((DRY)); then
    info "sudo is needed for packages and system settings."
    sudo -v || die "sudo authentication failed"
fi

ran=()
for f in $(step_files); do
    name=$(step_name "$f")
    load_step "$f"
    if ((${#WANT[@]})); then
        [[ " ${WANT[*]} " == *" $name "* ]] || continue
    elif [[ $SKIP == *",$name,"* ]]; then
        continue
    elif [[ $STEP_DEFAULT == off ]]; then
        # Optional steps are only offered interactively.
        if ((YES)) || [[ ! -t 0 ]]; then say; say "${C_B}[$name]${C_0} optional, skipped (run: ./install.sh $name)"; continue; fi
        say; say "${C_B}[$name]${C_0} $STEP_DESC"
        ask "Run this optional step?" n || { info "skipped"; continue; }
        step_run; ran+=("$name"); continue
    fi
    say; say "${C_B}[$name]${C_0} $STEP_DESC"
    step_run
    ran+=("$name")
done

say
if ((DRY)); then
    say "Dry run finished. Steps that would run: ${ran[*]:-none}"
else
    say "Done. Steps run: ${ran[*]:-none}"
    say "Next: reboot (or log out), pick GNOME at the login screen if GDM asks."
    say "Extensions and the input-method change take effect at the next login."
fi
