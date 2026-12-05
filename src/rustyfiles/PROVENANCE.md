# RustyFiles directory engine

Upstream: https://github.com/gelenmedya/rustyfiles
Commit: a1743d787f0b54d3b5958ac93910b7233410dba9 (local reference supplied in the user's workspace).
License: MIT, Copyright (c) 2026 Özer Güzel (gelenmedya). Full notice: LICENSE.

Ported rf-win sources: listing.rs, netprobe.rs, wide.rs; compact model and network
path classification from rf-core/entry.rs and rf-win/localized.rs.

Adaptations: windows-rs 0.58 compatibility; Vietnamese error strings; literal
folder names to preserve the existing interface; cancellation before opening and
between entries; smaller initial/time-bounded batches; RAII search-handle cleanup.
The application adds client-scoped jobs, incremental HTTP results, shortcut
patches, cancellation of synchronous I/O and PDF/OCR tasks, and safe recursion
without following directory reparse points. Both Arito browsing and v13 PDF
discovery use this directory engine. No RustyFiles desktop UI, unrelated file
operations or external processes are included.
