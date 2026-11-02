STEP_DESC="Install panel-arrange (drag to reorder the top bar) and slide-notifications"
step_run() {
    local u
    for u in panel-arrange@local slide-notifications@local; do
        put_tree "$ROOT/components/extensions/$u" "$EXT_USER_DIR/$u"
        compile_schemas "$ROOT/components/extensions/$u" "$EXT_USER_DIR/$u"
        ext_wanted "$u"
    done
}
