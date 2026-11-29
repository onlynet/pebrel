# Wallpaper resources

- `image_loader.rs` owns file/decode/output budgets and serialized preparation;
  runtime and draft preview callers reuse it rather than creating another decoder policy.
- No renderer callback reads a file, parses settings, decodes images, or waits on a mutex.
- Preview resources belong to their editor entity. Keep generation cancellation,
  latest-source coalescing, and owned-cache retirement on release; borrowed runtime
  images retain their original owner.
- Bounds, alpha, and channel order must remain consistent with the shared wallpaper layout.
- Resource/lifecycle rationale: [bounded draft preview](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-10-02-draft-background-preview.md).
- Tab-region alpha and the single native-backdrop boundary: [tab bar material](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-10-24-tab-bar-material.md).
- The settings surface paints its own `settings_content_bg` with the wallpaper layer above it (restored after #1085 moved it out of the terminal card): [settings surface background](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-11-28-settings-surface-background.md).
