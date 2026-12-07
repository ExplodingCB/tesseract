STEP_DESC="Install Tesseract fastfetch branding (custom Tesseract icon, OS label, and neofetch wrapper)"

step_run() {
    put_file "$ROOT/config/branding/about.txt" "$HOME/.config/omarchy/branding/about.txt" 644
    put_file "$ROOT/config/fastfetch/config.jsonc" "$HOME/.config/fastfetch/config.jsonc" 644
    put_file "$ROOT/components/branding/neofetch" "$HOME/.local/bin/neofetch" 755
}
