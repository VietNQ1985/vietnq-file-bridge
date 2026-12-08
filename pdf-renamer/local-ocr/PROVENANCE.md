# Local laboratory OCR

The native application uses rapidocr-core 0.3.1 (Apache-2.0) from https://github.com/White-NX/rapidocr-rs and PP-OCRv5 detection/English recognition models distributed by RapidAI/RapidOCR (Apache-2.0). Model URLs and SHA-256 values are pinned in prepare_local_ocr.ps1.

The English recognition dictionary was extracted from the ONNX model character metadata, SHA-256 8459e5659185f87d62195cb495f2677493bade134182bfb8c54bf21757b28cdf.

ONNX Runtime 1.24.4 is distributed under the MIT license. Its license and third-party notices are copied from the verified Microsoft archive.

Handwritten dates use the 1,154,524-byte CNN from tsilva/mnist-classifier-cnn, declared MIT in the model card. Pinned revision: bfe6018dd761ae5b16b485addb66f342ef466821. Model SHA-256: 6d08004733080e83d458f5a5cb61c61344d4d526ee7914b4110779b9debad5ef. The model was trained on MNIST; no lab PDF samples are used to train or modify its weights.

The application isolates pen ink, centers and normalizes digit images, evaluates splits for touching digits, and decodes calendar-valid dates with four-digit years 1900-2199. It does not derive dates from filenames, sample codes or the system date. Weak or ambiguous candidates are displayed for review. Model scores are heuristic, not calibrated accuracy estimates. The model and ONNX Runtime are bundled; local inference performs no downloads or network requests. When enabled, selective Gemini repair sends only the unresolved date crop or the header needed for missing printed fields. Confirmed local fields are not replaced. Failure preserves the local candidate. API keys are read from user settings, never bundled.

The Records & Results tab reuses the same RapidOCR runtime and weights, without additional models. Electronic PDFs keep their native text path. For scans and photos, printed OCR runs locally; low-confidence lines, numerical evidence and detected pen ink are cropped for Gemini verification. Regional and page caches are content-addressed, and completed regions are reused. If the local renderer cannot process a document, the existing full-document Gemini path remains available. Questions and comparisons still use Gemini after OCR. The digit-only date model is never used to infer analytical results.

Partial transcriptions carry explicit unresolved-region markers. Numerical evidence is never calculated from plate counts. Arito proposals with missing source codes, evidence, valid page numbers, dropped comparison signs or unresolved result pages require manual selection. These guards do not constitute an accuracy guarantee; ambiguous writing still needs review against the source.

## Sources

Auxiliary-region refinement reuses the English recognizer without the detector to read original-resolution line crops. Checkbox states are determined from a nearby printed rectangular frame and its interior ink, with two-scale agreement on the asset label; faint or ambiguous marks are left unresolved. Verified local states constrain the Gemini transcript. Small handwriting detail images are supplied only after local recognition remains uncertain. No additional model weights or user-document training are used.

- https://github.com/RapidAI/RapidOCR
- https://github.com/PaddlePaddle/PaddleOCR
- https://github.com/microsoft/onnxruntime
- https://huggingface.co/tsilva/mnist-classifier-cnn/tree/bfe6018dd761ae5b16b485addb66f342ef466821
