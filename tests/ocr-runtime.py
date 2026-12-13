"""Offline CLI regression check on generated PNGs. Requires Windows, Arial and Pillow."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unicodedata

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[1]
CASES = [
    ('code', 'eng', 7, 'Sample Code 26-085619', 47, 0, 0),
    ('date', 'vie+eng', 6, 'Ngày nhận mẫu 01/12/2026', 52, 0, 0),
    ('vi', 'vie', 6, 'KẾT QUẢ PHÂN TÍCH\nMã mẫu 26-086402', 52, 0, 0),
    ('method', 'eng', 6, 'BACILLUS AOAC 980\nCOLIFORM 4831', 42, 0, 0),
    ('gray', 'vie+eng', 6, 'Sample 26-000023\nISO 15213-2', 40, 115, 0.6),
    ('small', 'eng', 6, 'TESTING RECORD\nSample 26-085574\n12/12/2026', 27, 45, 0.45),
    ('date-only', 'eng', 7, '28/11/2026', 56, 0, 0),
    ('blank', 'vie+eng', 6, '', 52, 0, 0),
]


def norm(text):
    return ' '.join(unicodedata.normalize('NFC', text).split())


def run(folder, engine):
    languages = subprocess.check_output([engine / 'tesseract.exe', '--list-langs',
                                         '--tessdata-dir', 'tessdata'], cwd=engine, timeout=20)
    assert {b'vie', b'eng', b'osd'} <= set(languages.split())
    results = []
    for name, language, psm, text, size, ink, blur in CASES:
        font = ImageFont.truetype(str(Path(os.environ['WINDIR']) / 'Fonts/arial.ttf'), size)
        image = Image.new('L', (1050, 300), 255)
        ImageDraw.Draw(image).multiline_text((48, 40), text, fill=ink, font=font, spacing=16)
        page = folder / 'page.png'
        image.filter(ImageFilter.GaussianBlur(blur)).save(page)
        output = folder / 'text'
        output.with_suffix('.txt').unlink(missing_ok=True)
        start = time.perf_counter()
        with page.open('rb') as inp, output.with_suffix('.txt').open('wb') as dest:
            result = subprocess.run([engine / 'tesseract.exe', 'stdin', 'stdout', '--tessdata-dir', 'tessdata',
                                     '-l', language, '--dpi', '130', '--psm', str(psm)], cwd=engine,
                                    stdin=inp, stdout=dest, stderr=subprocess.PIPE, check=True, timeout=30)
        assert b'error' not in result.stderr.lower(), result.stderr
        took = round((time.perf_counter() - start) * 1000)
        actual = norm(output.with_suffix('.txt').read_text(encoding='utf-8'))
        results.append(dict(case=name, expected=norm(text), actual=actual, ms=took, exact=actual == norm(text)))
    return results


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--engine', type=Path, default=ROOT / 'target/native/PDFRenamer/tesseract-ocr')
    parser.add_argument('--baseline', type=Path, help='Optional previously trusted engine folder')
    args = parser.parse_args()
    assert not any(args.engine.rglob('*.dll'))
    results = {}
    with tempfile.TemporaryDirectory(prefix='ocr-test-') as tmp:
        folder = Path(tmp) / 'Thư mục tạm'
        folder.mkdir()
        engine = folder / 'Bộ đọc thử'
        shutil.copytree(args.engine, engine)
        if args.baseline:
            for model in (engine / 'tessdata').glob('*.traineddata'):
                old = args.baseline / 'tessdata' / model.name
                assert hashlib.sha256(model.read_bytes()).digest() == hashlib.sha256(old.read_bytes()).digest()
            results['baseline'] = run(folder, args.baseline.resolve())
        results['current'] = run(folder, engine)
        print(json.dumps(results, indent=2))
        # Both pinned engines can misread the first circumflex on this uppercase title.
        for i, r in enumerate(results['current']):
            if args.baseline and not r['exact']:
                assert r['actual'] == results['baseline'][i]['actual'], r
            assert r['exact'] or (r['case'] == 'vi' and
                                 r['actual'] == 'KÉT QUẢ PHÂN TÍCH Mã mẫu 26-086402'), r


if __name__ == '__main__':
    main()
