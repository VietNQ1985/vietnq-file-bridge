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

Native dependencies are pinned by SHA256 in build.ps1 and check_tesseract.ps1. PDFium is the Windows x64
binary from bblanchon/pdfium-binaries, chromium/8193. Tesseract is built from pinned upstream sources with static MSVC, Leptonica,
libpng and zlib. PDFium renders PDF pages to PNG before OCR. This is not a
general TIFF or JPEG CLI. The three tessdata_fast 4.1.0 models match v13
byte for byte. See PDFRenamer/licenses and PDFRenamer/tesseract-ocr/licenses.

To refresh the committed archive only, run in an x64 VS 2022 developer shell
with CMake, Ninja and Python 3 (tested with MSVC 19.44 and CMake 4.4.4):

    python pdf-renamer/build_tesseract.py --output new-ocr.zip

For an offline rebuild, add --cache pointing to the four .tgz files named
zlib, png, lept and tess, the three .traineddata files and tessdata_fast LICENSE.
Check dumpbin imports, notices and OCR tests before replacing the archive
and updating the SHA-256 pin in check_tesseract.ps1. Compiler versions and embedded
build dates can change the output hash.

Build with Rust/Cargo and PowerShell only:
./pdf-renamer/build.ps1
cargo test --locked
cargo build --release --locked

Ship target/native/PDFRenamer beside Tentamus Lab Assistant.exe. The installer removes
legacy runtime artifacts and preserves rules.json. No Python is needed to build,
install, or run this version. OCR recognition can vary with page rasterization;
check the proposed names in the retained review table before renaming.
