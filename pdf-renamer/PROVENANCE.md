# v13 behavior, implemented in Rust

The reference supplied by the owner was the LocalPDFRenamer UI v13 build at
D:\CODEX\Codex\2026-08-30\ti\work\pyinstaller-local-pdf-renamer-ui-v13.
Reference package SHA256:
C6A1225450259EC77D266581DB98AD64A17606B33991A9E89E9A20E369DA7495.

Version 4.6.0 replaces the interpreter/worker with Rust modules:
- src/native_pdf.rs: PDFium C API bindings and native Tesseract OCR.
- src/rename_rules.rs: labels, field extraction, aliases, shortening, templates.
- src/pdf_renamer.rs: local copies/text cache, parallel scanning, progress, preview.
- src/pdf_tools.rs: no-overwrite renames and persistent undo journal.

The localhost UI retains the four-section v13 layout and workflows.
tests/v13-golden.json records results obtained directly from the trusted v13
reference for synthetic text. It includes 75 field/name cases plus helper cases.
No reference bytecode or interpreter is included in source or release packages.
Synthetic embedded/scanned PDFs also exercise native rendering and OCR.

Native dependencies are pinned by SHA256 in build.ps1. PDFium is the Windows x64
binary from bblanchon/pdfium-binaries, chromium/8193. Portable Tesseract and
vie/eng/osd data are retained from the owner's v13 archive. License notices
are packaged under PDFRenamer/licenses. See NATIVE_NOTICES.txt.

Build with Rust/Cargo and PowerShell only:
./pdf-renamer/build.ps1
cargo test --locked
cargo build --release --locked

Ship target/native/PDFRenamer beside Tentamus Lab Assistant.exe. The installer removes
legacy runtime artifacts and preserves rules.json. No Python is needed to build,
install, or run this version. OCR recognition can vary with page rasterization;
check the proposed names in the retained review table before renaming.
