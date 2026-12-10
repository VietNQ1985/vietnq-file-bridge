# oxidize-pdf 5.7.0

Upstream: https://github.com/bzsanti/oxidizePdf/tree/c6e2ba6358338506e8762cb3d840c2abbf18c7fb/oxidize-pdf-core

Source: crates.io `oxidize-pdf-5.7.0.crate`, SHA-256
`ead176fffef7a8b9f25bdf7f06b693b6065dc0658e8894fd6732dc321483d770`.
This is the same version previously resolved by the application's Cargo.lock.
License: MIT, copyright Santiago Fernández Muñoz. The upstream root LICENSE
is included here and in the application's installer notices.

The source tree and README are retained. Cargo's generated manifest omits
upstream test/example/benchmark targets and development dependencies because
their separate fixture trees are not vendored. Cargo.toml.orig is unchanged.

Local change: `src/parser/objects.rs`, `PdfObject::parse_for_reader`, routes
indirect stream lengths through the existing PdfReader resolver in lenient
mode as well as strict mode. Other lenient stream recovery remains unchanged.
Resolved/direct lengths are checked against remaining storage before allocation
in both modes; the existing missing-length recovery sentinel remains supported.
This avoids the endstream search limit and false endstream matches in image
bytes. It does not bypass DocMDP/FieldMDP checks, alter source PDF bytes or
rebuild an already signed document.

Application regression tests cover large indirect streams, binary marker
content, invalid/cyclic lengths, and certification restrictions.
