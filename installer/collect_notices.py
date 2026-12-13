"""Rebuild third-party notice book for the Windows package using cached Cargo sources."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BOOK = ROOT / 'assets/Rust-licenses.txt'
TARGET = 'x86_64-pc-windows-msvc'
# These crates declare both alternatives but omit license files from their archives.
APACHE = {('cms', '0.2.3'), ('profiling', '1.0.18'), ('profiling-procmacros', '1.0.18'),
          ('zune-inflate', '0.2.54')}
WEBVIEW = {
    ('webview2-com', '0.33.0'): 'd3999204be85efe4c73c0406668b863b25b3946d',
    ('webview2-com-sys', '0.33.0'): 'd3999204be85efe4c73c0406668b863b25b3946d',
    ('webview2-com-macros', '0.8.1'): 'dffa41a8a46d3f5565eefbff2de57d38d399f158',
}


def notices(pkg):
    root = Path(pkg['manifest_path']).parent
    key = pkg['name'], pkg['version']
    if key in APACHE and 'Apache-2.0' in pkg['license'].split(' OR '):
        return [('Apache-2.0 option', ROOT / 'pdf-renamer/local-ocr/Apache-2.0.txt')]
    if key in WEBVIEW:
        sha = json.loads((root / '.cargo_vcs_info.json').read_text())['git']['sha1']
        if sha != WEBVIEW[key] or pkg['license'] != 'MIT':
            raise ValueError(key)
        return [('https://github.com/wravery/webview2-rs/blob/' + sha + '/LICENSE',
                 ROOT / 'installer/WebView2-rs-MIT.txt')]
    result = []
    for p in sorted(root.rglob('*'), key=lambda p: p.as_posix()):
        if re.search(r'(^|[-_])(UN)?LICEN[CS]E([._-]|$)|^(COPYING|NOTICE|COPYRIGHT)', p.name, re.I) and p.is_file():
            result.append((p.relative_to(root).as_posix(), p))
    if not result or not pkg['license']:
        raise ValueError('Review license for ' + str(key))
    return result


def generate():
    meta = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--offline', '--filter-platform', TARGET,
         '--format-version', '1'], cwd=ROOT))
    lock = (ROOT / 'Cargo.lock').read_text(encoding='utf-8')
    lock = re.sub(r'(name = "vietnq-file-bridge"\nversion = )"[^"]+"', r'\1"APP"', lock)
    fingerprint = hashlib.sha256(lock.encode()).hexdigest()
    entries = []
    texts = {}
    for pkg in sorted(meta['packages'], key=lambda p: (p['name'], p['version'])):
        if pkg['id'] == meta['resolve']['root']:
            continue
        refs = []
        for label, path in notices(pkg):
            text = path.read_text(encoding='utf-8-sig').strip()
            if not text:
                raise ValueError(path)
            index = texts.setdefault(text, len(texts) + 1)
            refs.append(f'[{index}] {label}')
        entries.append(f"{pkg['name']} {pkg['version']} ({pkg['license']})  " + ', '.join(refs))
    header = [
        'Third-party Rust dependency notices for Windows x64',
        'Cargo.lock SHA-256 (application version normalized) ' + fingerprint,
        'Includes build dependencies and optional components. References point to full texts below.',
        'Alternatives are as declared by upstream. No license for the application is granted here.',
        'For the locally modified oxidize-pdf component see also vendor/oxidize-pdf in the source tree.',
        'For native libraries and model data see PDFRenamer and the other notices in this installation.',
        '',
    ]
    print(f'{len(entries)} dependencies, {len(texts)} distinct texts')
    return '\n'.join(header + entries + [f'\n===== [{i}] =====\n{text}' for text, i in texts.items()]) + '\n'


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('--check', action='store_true')
    args = cli.parse_args()
    book = generate()
    if args.check:
        if BOOK.read_text(encoding='utf-8') != book:
            raise SystemExit('Stale Rust notices. Run python installer/collect_notices.py')
    else:
        BOOK.write_bytes(book.encode())
