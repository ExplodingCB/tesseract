# shellcheck shell=bash
# Shared helpers for install.sh and the steps. Sourced, never executed.
#
# Rule: every change to the system goes through run(), the file helpers below,
# or an explicit `if ((DRY))` check, so `--dry-run` can print instead of act.

DRY=${DRY:-0}
YES=${YES:-0}

if [[ -t 1 ]]; then
    C_B=$'\e[1m'; C_D=$'\e[2m'; C_R=$'\e[31m'; C_G=$'\e[32m'; C_Y=$'\e[33m'; C_0=$'\e[0m'
else
    C_B=''; C_D=''; C_R=''; C_G=''; C_Y=''; C_0=''
fi

say()  { printf '%s\n' "$*"; }
info() { printf '  %s\n' "$*"; }
ok()   { printf '  %s%s%s\n' "$C_G" "$*" "$C_0"; }
warn() { printf '  %swarning:%s %s\n' "$C_Y" "$C_0" "$*" >&2; }
die()  { printf '%serror:%s %s\n' "$C_R" "$C_0" "$*" >&2; exit 1; }

# run CMD...  Print the command; execute it unless --dry-run. Aborts on failure.
run() {
    printf '  %s+ %s%s\n' "$C_D" "$*" "$C_0"
    ((DRY)) && return 0
    "$@" || die "command failed: $*"
}

# run_in DIR CMD...  run CMD with DIR as the working directory.
run_in() {
    local dir=$1; shift
    printf '  %s+ (cd %s && %s)%s\n' "$C_D" "${dir/#$HOME/\~}" "$*" "$C_0"
    ((DRY)) && return 0
    (cd "$dir" && "$@") || die "command failed in $dir: $*"
}

# try CMD...  Like run, but a failure is only a warning.
try() {
    printf '  %s+ %s%s\n' "$C_D" "$*" "$C_0"
    ((DRY)) && return 0
    "$@" || { warn "command failed (continuing): $*"; return 0; }
}

# ask "question" [y|n]   Returns 0 for yes. With --yes (or no terminal) the
# default answer is used.
ask() {
    local q=$1 def=${2:-n} hint reply
    [[ $def == y ]] && hint='[Y/n]' || hint='[y/N]'
    if ((YES)) || [[ ! -t 0 ]]; then
        printf '  %s %s %s(auto: %s)%s\n' "$q" "$hint" "$C_D" "$def" "$C_0"
        [[ $def == y ]]
        return
    fi
    read -r -p "  $q $hint " reply || reply=''
    reply=${reply:-$def}
    [[ $reply =~ ^[Yy] ]]
}

have() { command -v "$1" >/dev/null 2>&1; }

# --------------------------------------------------------------- packages
pkg_installed() { pacman -Qq "$1" >/dev/null 2>&1; }

# pkg_list FILE  Print package names from packages/FILE (comments stripped).
pkg_list() { sed -e 's/#.*//' -e 's/[[:space:]]*$//' -e '/^$/d' "$ROOT/packages/$1"; }

# pkg_missing NAME...  Print the names that are not installed.
pkg_missing() {
    local p
    for p in "$@"; do pkg_installed "$p" || printf '%s\n' "$p"; done
}

pacman_flags() { ((YES)) && printf '%s\n' --noconfirm || true; }

# pkg_install_file FILE  Install every package in packages/FILE (official repos).
pkg_install_file() {
    local -a want missing flags
    mapfile -t want < <(pkg_list "$1")
    mapfile -t missing < <(pkg_missing "${want[@]}")
    if ((${#missing[@]} == 0)); then ok "all packages from $1 already installed"; return 0; fi
    info "installing: ${missing[*]}"
    mapfile -t flags < <(pacman_flags)
    run sudo pacman -S --needed "${flags[@]}" "${missing[@]}"
}

# pkg_remove NAME...  pacman -Rns the ones that are installed.
pkg_remove() {
    local -a present=() flags
    local p
    for p in "$@"; do pkg_installed "$p" && present+=("$p"); done
    if ((${#present[@]} == 0)); then ok "nothing to remove (already gone)"; return 0; fi
    info "removing: ${present[*]}"
    mapfile -t flags < <(pacman_flags)
    run sudo pacman -Rns "${flags[@]}" "${present[@]}"
}

# --------------------------------------------------------------- files
# All paths below $HOME are ordinary user files; /usr and /etc go through sudo.

# same_tree A B  true if directory B exists and matches A exactly.
same_tree() { [[ -d $2 ]] && diff -rq "$1" "$2" >/dev/null 2>&1; }

# put_file SRC DEST [MODE]   Copy a file for the current user if it differs.
put_file() {
    local src=$1 dest=$2 mode=${3:-644}
    if [[ -f $dest ]] && cmp -s "$src" "$dest"; then ok "up to date: ${dest/#$HOME/\~}"; return 0; fi
    run install -Dm"$mode" "$src" "$dest"
}

# put_tree SRC DEST   Replace DEST with a copy of directory SRC if it differs.
# A symlink at DEST (e.g. a development link) is replaced, its target is left alone.
put_tree() {
    local src=$1 dest=$2
    if [[ ! -L $dest ]] && same_tree "$src" "$dest"; then ok "up to date: ${dest/#$HOME/\~}"; return 0; fi
    if [[ -L $dest ]]; then run rm -f "$dest"; elif [[ -e $dest ]]; then run rm -rf "$dest"; fi
    run mkdir -p "$(dirname "$dest")"
    run cp -a "$src" "$dest"
}

# put_text DEST MODE  (content on stdin)  Write a user file if it differs.
put_text() {
    local dest=$1 mode=${2:-644} tmp
    tmp=$(mktemp)
    cat >"$tmp"
    if [[ -f $dest ]] && cmp -s "$tmp" "$dest"; then
        ok "up to date: ${dest/#$HOME/\~}"
    else
        run install -Dm"$mode" "$tmp" "$dest"
    fi
    rm -f "$tmp"
}

# --------------------------------------------------------------- user session
# Make `systemctl --user` and dconf work even from a plain TTY or ssh login.
session_bus() {
    if [[ -z ${DBUS_SESSION_BUS_ADDRESS:-} && -S /run/user/$UID/bus ]]; then
        export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$UID/bus
    fi
}

user_bus_ok() { session_bus; systemctl --user show-environment >/dev/null 2>&1; }

# user_unit_disable UNIT   Disable a user unit (takes effect at next login).
user_unit_disable() {
    local u=$1
    if user_bus_ok; then
        if systemctl --user is-enabled -q "$u" 2>/dev/null; then
            run systemctl --user disable "$u"
        else
            ok "$u is not enabled"
        fi
    else
        warn "no user systemd bus; removing the enable symlinks for $u by hand"
        local l
        while IFS= read -r l; do run rm -f "$l"; done < <(find "$HOME/.config/systemd/user" -path '*.wants/*' -name "$u" 2>/dev/null)
    fi
}

# user_unit_mask UNIT
user_unit_mask() {
    local u=$1 link=$HOME/.config/systemd/user/$1
    if [[ $(readlink "$link" 2>/dev/null) == /dev/null ]]; then ok "$u already masked"; return 0; fi
    if user_bus_ok; then
        run systemctl --user mask "$u"
    else
        run mkdir -p "$HOME/.config/systemd/user"
        run ln -sf /dev/null "$link"
    fi
}

# --------------------------------------------------------------- GNOME bits
EXT_USER_DIR=$HOME/.local/share/gnome-shell/extensions
EXT_SYS_DIR=/usr/share/gnome-shell/extensions

# Extensions Tesseract knows about; gnome-settings enables the ones present.
KNOWN_EXTENSIONS=(
    widgets@local
    panel-arrange@local
    slide-notifications@local
    dash-to-dock@micxgx.gmail.com
    appindicatorsupport@rgcjonas.gmail.com
    just-perfection-desktop@just-perfection
    compiz-alike-magic-lamp-effect@hermes83.github.com
    tilingshell@ferrarodomenico.com
    claude-usage@local
    claude-launcher@local
    claude-eyes@local
)
# Extensions installed (or that would be, in a dry run) during this invocation.
EXT_WANTED=()
ext_wanted() { EXT_WANTED+=("$1"); }

ext_present() {
    local u=$1 w
    [[ -f $EXT_USER_DIR/$u/metadata.json || -f $EXT_SYS_DIR/$u/metadata.json ]] && return 0
    for w in "${EXT_WANTED[@]:-}"; do [[ $w == "$u" ]] && return 0; done
    return 1
}

# compile_schemas SRC DEST  Recompile DEST's schemas if SRC ships any (the
# shipped gschemas.compiled is only a convenience; compiling here is portable).
compile_schemas() {
    if compgen -G "$1/schemas/*.gschema.xml" >/dev/null; then
        try glib-compile-schemas "$2/schemas"
    fi
}

dconf_cmd() {
    session_bus
    if [[ -z ${DBUS_SESSION_BUS_ADDRESS:-} ]] && have dbus-run-session; then
        dbus-run-session -- dconf "$@"
    else
        dconf "$@"
    fi
}

# user_unit_enable_now UNIT
user_unit_enable_now() {
    user_bus_ok || { warn "no user systemd bus; enable $1 after login: systemctl --user enable --now $1"; return 0; }
    run systemctl --user enable --now "$1"
}
