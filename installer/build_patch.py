"""Build native patch + verified update archives; Python is build-time only."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import struct
import urllib.request
import zipfile

MAGIC = b'TENTAMUSPATCH001'
MAIN = 'Tentamus Lab Assistant.exe'
UPDATER = 'Tentamus Lab Assistant Updater.exe'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def owned(name):
    return (name in (MAIN, UPDATER, 'Tentamus Lab Assistant Launcher.exe', 'PDFRenamer/pdfium.dll')
            or name.startswith(('NOTICES/', 'Tentamus_Lab_Assistant_Extension/',
                                    'PDFRenamer/licenses/', 'PDFRenamer/local-ocr/', 'PDFRenamer/tesseract-ocr/')))


def legacy_ocr_dll(name):
    name = name.casefold().replace(chr(92), '/')
    return name.startswith('pdfrenamer/tesseract-ocr/') and name.endswith('.dll')


def is_notice(name):
    return name.startswith(('NOTICES/', 'PDFRenamer/licenses/', 'PDFRenamer/local-ocr/licenses/',
                            'PDFRenamer/tesseract-ocr/licenses/'))


def get(url, api=False):
    headers = {'User-Agent': 'Tentamus-Patch-Builder'}
    if api and os.environ.get('GH_TOKEN'):
        headers['Authorization'] = 'Bearer ' + os.environ['GH_TOKEN']
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=30) as response:
        data = response.read(2_000_001)
    if len(data) > 2_000_000:
        raise ValueError('Release metadata too large')
    return data


def version(s):
    if not re.fullmatch(r'\d+\.\d+\.\d+', s):
        raise ValueError('Invalid version')
    return tuple(map(int, s.split('.')))


def previous(repo, target):
    releases = json.loads(get(f'https://api.github.com/repos/{repo}/releases?per_page=10', True))
    for release in releases:
        tag = release['tag_name']
        try:
            older = version(tag.removeprefix('v')) < version(target)
        except ValueError:
            continue
        if release['draft'] or release['prerelease'] or not older:
            continue
        name = f'Tentamus_Lab_Assistant_{tag}_Update.json'
        for asset in release['assets']:
            if asset['name'] != name:
                continue
            expected = f'https://github.com/{repo}/releases/download/{tag}/{name}'
            if asset['browser_download_url'] != expected:
                raise ValueError('Unexpected manifest URL')
            raw = get(expected)
            if len(raw) != asset['size'] or 'sha256:' + digest(raw) != asset.get('digest'):
                raise ValueError('Previous manifest SHA-256 mismatch')
            return json.loads(raw)
        # A legacy release has no manifest; create the initial runtime archive.
        return None
    return None


def zip_files(files, read, compression=zipfile.ZIP_DEFLATED):
    out = io.BytesIO()
    with zipfile.ZipFile(out, 'w', compression=compression, compresslevel=9) as archive:
        for name in sorted(files):
            item = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            item.compress_type = compression
            item.external_attr = 0o100644 << 16
            archive.writestr(item, read(name))
    return out.getvalue()


def build(payload, output, repo, prior=None):
    source = json.loads((payload / 'package-manifest.json').read_text(encoding='utf-8-sig'))
    target = source['version']
    version(target)
    if not re.fullmatch(r'[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+', repo):
        raise ValueError('Invalid repository')
    if prior and (prior['format'] != 1 or prior['repo'] != repo or version(prior['version']) >= version(target)):
        raise ValueError('Invalid previous manifest')
    files = []
    for entry in source['files']:
        name = entry['path']
        if legacy_ocr_dll(name):
            raise ValueError('Unexpected DLL in static OCR package: ' + name)
        if not entry['install'] or not owned(name):
            continue
        if '\\' in name or any(part in ('', '.', '..') for part in name.split('/')):
            raise ValueError('Unsafe package path')
        raw = (payload / name).read_bytes()
        sha = digest(raw)
        if len(raw) != entry['bytes'] or sha != entry['sha256'].lower():
            raise ValueError('Package content changed: ' + name)
        files.append(dict(path=name, bytes=len(raw), sha256=sha, install=True))
    required = {MAIN, UPDATER, 'Tentamus Lab Assistant Launcher.exe',
                'Tentamus_Lab_Assistant_Extension/manifest.json', 'Tentamus_Lab_Assistant_Extension/update-state.json',
                'Tentamus_Lab_Assistant_Extension/arito_hook.js', 'Tentamus_Lab_Assistant_Extension/m1a_dkkn.js'}
    paths = {f['path'] for f in files}
    if 'PDFRenamer/pdfium.dll' in paths:
        required.update({'NOTICES/Rust-dependencies.txt', 'NOTICES/RustyFiles-LICENSE.txt',
                         'PDFRenamer/licenses/NATIVE_NOTICES.txt', 'PDFRenamer/licenses/PDFium-LICENSE.txt',
                         'PDFRenamer/local-ocr/licenses/Apache-2.0.txt',
                         'PDFRenamer/tesseract-ocr/tesseract.exe'})
        required.update('PDFRenamer/tesseract-ocr/licenses/' + name + '.txt'
                        for name in ('Tesseract-Apache-2.0', 'tessdata_fast-Apache-2.0', 'Leptonica',
                                     'libpng', 'libpng-MIT', 'libpng-MIT-0', 'zlib'))
    if not required.issubset(paths):
        raise ValueError('Incomplete patch package: ' + ', '.join(sorted(required - paths)))
    output.mkdir(parents=True, exist_ok=True)
    previous_files = {f['path']: f for f in prior['files']} if prior else {}
    archives = {a['name']: a for a in prior['archives']} if prior else {}
    # Rebase once: a previously unchanged model can share a ZIP with legacy
    # DLLs. Normal installs still skip the new runtime when local hashes match.
    rebase = any(legacy_ocr_dll(path) for path in previous_files)
    notices = {f['path'] for f in files if is_notice(f['path'])}
    groups = {}
    for f in files:
        old = previous_files.get(f['path'])
        if (old and not rebase and f['path'] not in notices
                and old['sha256'] == f['sha256'] and old['bytes'] == f['bytes']):
            f['archive'] = old['archive']
        else:
            # Include the changed static executable in the offline patch. Retain
            # large traineddata and ONNX files in the on-demand repair archive.
            app = (f['path'] in (MAIN, UPDATER, 'Tentamus Lab Assistant Launcher.exe',
                                 'PDFRenamer/tesseract-ocr/tesseract.exe')
                   or f['path'] in notices or f['path'].startswith('Tentamus_Lab_Assistant_Extension/'))
            role = 'App' if app else 'Runtime'
            name = f'Tentamus_Lab_Assistant_v{target}_{role}_Files.zip'
            groups.setdefault(name, []).append(f['path'])
            f['archive'] = name
    for name, paths in groups.items():
        # Keep independent ZIP downloads self-contained as well.
        extra = {p for p in notices if p.startswith('PDFRenamer/')} if name.endswith('_Runtime_Files.zip') else set()
        raw = zip_files(set(paths) | extra, lambda p: (payload / p).read_bytes())
        (output / name).write_bytes(raw)
        archives[name] = dict(name=name, url=f'https://github.com/{repo}/releases/download/v{target}/{name}',
                              bytes=len(raw), sha256=digest(raw))
    used = {f['archive'] for f in files}
    manifest = dict(format=1, version=target, repo=repo, files=sorted(files, key=lambda f: f['path']),
                    archives=[archives[name] for name in sorted(used)])
    raw = json.dumps(manifest, ensure_ascii=False, separators=(',', ':')).encode()
    (output / f'Tentamus_Lab_Assistant_v{target}_Update.json').write_bytes(raw)
    # App files are available offline inside the transition patch. Runtime archives
    # are fetched only when the installed OCR/runtime actually differs or is missing.
    embedded = {'update.json': raw}
    for name in groups:
        if name.endswith('_App_Files.zip'):
            embedded['archives/' + name] = (output / name).read_bytes()
    bundle = zip_files(embedded, embedded.__getitem__, zipfile.ZIP_STORED)
    exe = (payload / UPDATER).read_bytes() + bundle + struct.pack('<Q', len(bundle)) + MAGIC
    patch = output / f'Tentamus_Lab_Assistant_v{target}_Patch.exe'
    patch.write_bytes(exe)
    receipts = []
    for p in sorted(output.iterdir()):
        if p.is_file() and p.suffix in ('.exe', '.zip', '.json'):
            receipts.append(f'{digest(p.read_bytes())}  {p.name}\n')
    (output / 'SHA256SUMS.txt').write_text(''.join(receipts), encoding='utf-8')
    print(json.dumps(dict(version=target, patchBytes=len(exe), files=len(files),
                         newArchives={n: archives[n]['bytes'] for n in groups}, reusedArchives=len(used-set(groups))), ensure_ascii=False))
    return manifest


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--payload', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--repo', default='VietNQ1985/vietnq-file-bridge')
    p.add_argument('--previous', type=Path)
    p.add_argument('--offline', action='store_true')
    args = p.parse_args()
    target = json.loads((args.payload / 'package-manifest.json').read_text(encoding='utf-8-sig'))['version']
    prior = json.loads(args.previous.read_text(encoding='utf-8-sig')) if args.previous else None if args.offline else previous(args.repo, target)
    build(args.payload, args.output, args.repo, prior)


if __name__ == '__main__':
    main()
