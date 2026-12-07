# Bootable Tesseract ISO

Build or download a standalone bootable `x86_64` `.iso` that installs **Tesseract** directly onto a laptop or desktop:

- Debloated **GNOME 51** on **GDM** (with `fcitx5` replaced by IBus and Hyprland-only services disabled)
- **Frosted-glass desktop widgets** (`widgets@local` + Rust `widgets-host`), **Panel Arrange**, **Slide Notifications**, **Dash to Dock**, **Just Perfection**, **Magic Lamp**, **Tiling Shell**, and **AppIndicator**
- **PC Clean**, **Yaru-tiles12** rounded icon theme, **Tesseract Plymouth** boot splash, and **Tesseract `fastfetch`/`neofetch`** branding
- **Full AI desktop control** pre-installed and wired out of the box: `claude-cu` + `desktop` MCP server (for Antigravity, Claude Code, Codex, and Pi), `desk-input` isolated virtual seat inside nested `sway`, signed **Agent Desktop Bridge** Firefox extension + native host, `desktop-control` skill, `claude-eyes`, `claude-term`, `claude-browser`, and `claude-sudo`

## Option A: Download from GitHub Releases

GitHub Releases limits individual files to 2 GiB, so the release ISO is split into `<1.9 GB` parts:

```bash
# Download all tesseract-*.iso.part-*, SHA256SUMS, and reassemble.sh into one folder, then:
chmod +x reassemble.sh
./reassemble.sh
```

Then flash the reassembled `tesseract-*.iso` to a USB drive using [caligula](https://github.com/ifd3f/caligula), [balenaEtcher](https://etcher.balena.io/), or `dd` (`sudo dd if=tesseract-*.iso of=/dev/sdX bs=4M status=progress oflag=sync`). Turn off Secure Boot in BIOS before booting from USB (TPM 2.0 stays on for automatic LUKS unlock).

## Option B: Build the ISO yourself

Requires Arch/Omarchy with `docker`, `git`, `cargo`, `curl`, `unzip`, and ~25 GB of free disk space:

```bash
./iso/build.sh
```

Options:
- `--fast`: lower zstd compression for faster test builds
- `--no-cache`: pull fresh builder image & ignore local package cache
- `--clean`: wipe `iso/.cache` and re-clone `omacom/omarchy-iso`

The finished image lands in `iso/release/tesseract-<date>-x86_64.iso` with a `.sha256` file.
