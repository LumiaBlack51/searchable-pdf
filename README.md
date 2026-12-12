# Searchable PDF

Searchable PDF is a small Linux desktop app that turns scanned or image-only PDF files into searchable PDFs while keeping the original appearance as unchanged as possible.

It is intentionally narrow: choose PDF files, choose OCR language and output location, run OCRmyPDF, then open the generated searchable PDF.

## Features

- GTK4 + libadwaita interface for GNOME-style Linux desktops.
- Drag and drop one or more PDF files.
- Default output directory is `~/Downloads`.
- Output filename format: `original_name_searchable.pdf`. Existing files are never overwritten. If another queued or running task has the same destination, the conflicting input stays selected so you can retry in a different output directory.
- A single queue processes one PDF at a time across windows and batches. The jobs setting controls parallel page processing within that PDF.
- OCR languages include `eng`, `chi_sim`, `eng+chi_sim`, `chi_tra`, `chi_tra+eng`, `jpn+eng`, plus custom language codes on the conversion page.
- Run modes: Auto, PowerSaver, Balanced, Fast.
- Auto mode detects `/sys/class/power_supply` and adjusts OCR jobs for AC or battery power. Turning off automatic power selection makes Auto use the Balanced policy, including its load adjustment.
- Basic `/proc/loadavg` load detection reduces jobs when the machine is busy.
- Selection-friendly hOCR text layer is enabled by default for compatible languages to improve text selection behavior in common PDF viewers.
- PDFs that already contain text are handled with `--skip-text` by default, with advanced options for `--redo-ocr` and `--force-ocr`.
- Cancel waiting or running tasks and view their logs. Closing a window cancels its remaining tasks. If OCR already finished, the actual result is reported.
- Dependency checks for `ocrmypdf`, `tesseract`, and common Tesseract language packs.
- Settings saved to `~/.config/searchable-pdf/config.toml`.

## Non-goals

- Not a PDF reader.
- Not a PDF editor.
- No Electron, Chromium, Qt, Python GUI, WebView, cloud OCR, or embedded large model.
- No GPU/NPU/OpenVINO OCR in the MVP.
- No custom OCR pipeline or PDF text-layer writer; OCRmyPDF handles that work.

## System Dependencies

On Zorin OS, Ubuntu, or Debian-like systems:

```bash
sudo apt install \
  build-essential pkg-config \
  libgtk-4-dev libadwaita-1-dev \
  ocrmypdf \
  tesseract-ocr-eng tesseract-ocr-chi-sim tesseract-ocr-chi-tra tesseract-ocr-jpn
```

If Rust is not installed:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
. "$HOME/.cargo/env"
```

## Build

```bash
cargo build
```

For a release build:

```bash
cargo build --release
```

## Run

```bash
cargo run
```

The app calls OCRmyPDF like this:

```bash
ocrmypdf -l eng+chi_sim --output-type pdf --jobs 2 --optimize 0 --skip-text input.pdf staged.pdf
```

The app stages each PDF in a private directory beside the destination. After OCRmyPDF succeeds, the app checks the output and publishes it only if the destination is still free. Failure and cancellation discard the staged file.

Depending on the selected run mode, Searchable PDF may wrap the command with `nice` and `ionice` to reduce CPU and I/O priority.

## Development Checks

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Packaging

The `data/io.github.searchablepdf.SearchablePDF.desktop` file is included as a starting point for `.deb` packaging. Flatpak is not the primary target for this MVP because the goal is a lightweight install with minimal disk use.

## FAQ

### Why is mixed Chinese/English OCR slower?

Tesseract has to evaluate more language data and recognition possibilities. `eng+chi_sim` is convenient for mixed documents, but pure `eng` is usually faster for English-only PDFs.

### Why keep the original appearance by default?

The main purpose is to add an invisible searchable text layer while preserving the scanned document. Keeping the original appearance disables PDF optimization (`--optimize 0`). Turning it off enables lossless optimization (`--optimize 1`). Explicit rotation, deskew and forced OCR settings still apply and may change the page appearance.

### Why not use GPU, NPU, or OpenVINO?

The MVP delegates OCR to OCRmyPDF and Tesseract. That keeps the app simple, reliable, and easy to install on Ubuntu/Debian systems without hardware-specific acceleration stacks.

### Why not Electron?

This app is meant to be fast, light, and power-aware on Linux laptops. GTK4 + libadwaita gives a native desktop UI without bundling Chromium.
