# Vendored crates

## egui_glow 0.31.1

Patched `src/painter.rs` to upload font atlas coverage with gamma `0.85` instead of
egui's default `0.55`. The default gamma darkens antialiased glyph edges, which
makes Segoe UI text look bold and produces a dark halo around glyphs on Windows.
