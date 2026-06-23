# Debian Packaging Notes

This directory is reserved for `.deb` packaging files.

Runtime dependencies should include:

- `ocrmypdf`
- `tesseract-ocr-eng`
- language packs such as `tesseract-ocr-chi-sim`, `tesseract-ocr-chi-tra`, and `tesseract-ocr-jpn`
- GTK4 and libadwaita runtime libraries

Build dependencies should include:

- `cargo` / Rust toolchain
- `pkg-config`
- `libgtk-4-dev`
- `libadwaita-1-dev`
