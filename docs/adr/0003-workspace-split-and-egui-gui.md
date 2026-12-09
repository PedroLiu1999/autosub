---
status: accepted
---

# Cargo workspace split with pure-Rust egui desktop GUI

We split the repository into three crates (`autosub-core`, `autosub-cli`, and `autosub-gui`) and build the cross-platform desktop app with `egui` (`eframe`). Keeping the core pipeline separate from both interfaces allows headless CLI builds without GUI dependencies, and `egui` delivers a lightweight native window on Linux, macOS, and Windows with a single Rust toolchain.

## Considered Options

- **Tauri**: richer HTML/CSS styling, but introduces a Node/WebView toolchain and heavier cross-platform build setup for a simple single-window utility.
- **Iced**: pure Rust with strong custom theming, but more architectural boilerplate than needed for a straightforward form-and-preview tool.
