"""Small, offline fixtures for archive reuse and the transition executable."""
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import struct
import tempfile
import zipfile

spec = importlib.util.spec_from_file_location('patch_builder', Path(__file__).resolve().parents[1] / 'installer/build_patch.py')
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)

with tempfile.TemporaryDirectory(prefix='tentamus-patch-builder-test-') as temp:
    root = Path(temp)
    payload = root / 'payload'
    payload.mkdir()
    content = {builder.MAIN: b'core', builder.UPDATER: b'MZ-test-worker',
               'Tentamus Lab Assistant Launcher.exe': b'launcher',
               'PDFRenamer/local-ocr/model.onnx': b'model' * 2000,
               'PDFRenamer/tesseract-ocr/tesseract.exe': b'UNCHANGED NATIVE OCR',
               'PDFRenamer/rules.json': b'USER RULES', 'config.ini': b'NEVER PACKAGE KEY'}
    for name in ('manifest.json', 'update-state.json', 'arito_hook.js', 'm1a_dkkn.js'):
        content['Tentamus_Lab_Assistant_Extension/' + name] = b'extension'
    for name, raw in content.items():
        p = payload / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(raw)
    entries = [dict(path=name, bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest(), install=True) for name, raw in content.items()]
    package = dict(version='99.0.0', files=entries)
    (payload / 'package-manifest.json').write_text(json.dumps(package))
    first = builder.build(payload, root / 'first', 'test/repo')
    assert len(first['archives']) == 2
    assert not any(f['path'] in ('config.ini', 'PDFRenamer/rules.json') for f in first['files'])
    exe = (root / 'first/Tentamus_Lab_Assistant_v99.0.0_Patch.exe').read_bytes()
    assert exe.endswith(builder.MAGIC)
    size = struct.unpack('<Q', exe[-24:-16])[0]
    with zipfile.ZipFile(io.BytesIO(exe[-24-size:-24])) as z:
        assert json.loads(z.read('update.json')) == first
        assert len(z.namelist()) == 2 and any(name.endswith('_App_Files.zip') for name in z.namelist())
        assert not any(name.endswith('_Runtime_Files.zip') for name in z.namelist())
    package['version'] = '99.0.1'
    (payload / builder.MAIN).write_bytes(b'new core')
    for entry in package['files']:
        if entry['path'] == builder.MAIN:
            entry.update(bytes=8, sha256=hashlib.sha256(b'new core').hexdigest())
    (payload / 'package-manifest.json').write_text(json.dumps(package))
    second = builder.build(payload, root / 'second', 'test/repo', first)
    assert len(list((root / 'second').glob('*_Files.zip'))) == 1, 'Unchanged runtime must not be republished'
    model = next(f for f in second['files'] if f['path'].endswith('model.onnx'))
    assert 'v99.0.0_Runtime' in model['archive']
    app = root / 'second/Tentamus_Lab_Assistant_v99.0.1_App_Files.zip'
    with zipfile.ZipFile(app) as z:
        assert z.namelist() == [builder.MAIN], 'The next archive must contain only changed files'
    # Legacy installations may have acquired an unchanged model from an archive
    # also containing obsolete OCR DLLs. That archive must never be reused.
    from copy import deepcopy
    legacy = deepcopy(first)
    old_runtime = model['archive']
    retired = 'PDFRenamer/tesseract-ocr/libjbig-0.dll'
    legacy['files'].append(dict(path=retired, archive=old_runtime))
    docs = ('NOTICES/Rust-dependencies.txt', 'PDFRenamer/tesseract-ocr/licenses/Leptonica.txt')
    for path in docs:
        file = payload / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(b'notice')
        entries.append(dict(path=path, bytes=6, sha256=builder.digest(b'notice'), install=True))
    engine = 'PDFRenamer/tesseract-ocr/tesseract.exe'
    (payload / engine).write_bytes(b'static')
    next(e for e in entries if e['path'] == engine).update(bytes=6, sha256=builder.digest(b'static'))
    (payload / 'package-manifest.json').write_text(json.dumps(package))
    clean = builder.build(payload, root / 'clean', 'test/repo', legacy)
    assert old_runtime not in json.dumps(clean) and retired not in json.dumps(clean)
    assert all('v99.0.1' in a['name'] for a in clean['archives'])
    for a in clean['archives']:
        if 'v99.0.1' in a['name']:
            with zipfile.ZipFile(root / 'clean' / a['name']) as z:
                assert z.read(docs[1]) == b'notice'
                if '_App_' in a['name']:
                    assert z.read(docs[0]) == b'notice' and z.read(engine) == b'static'
                else:
                    assert z.read(model['path']) == content[model['path']]
    entries.append(dict(path=retired, install=True))
    (payload / 'package-manifest.json').write_text(json.dumps(package))
    try:
        builder.build(payload, root / 'invalid', 'test/repo')
    except ValueError as err:
        assert 'Unexpected DLL' in str(err)
    else:
        raise AssertionError('Retired DLL was accepted')
    entries.pop()
    (payload / 'package-manifest.json').write_text(json.dumps(package))
    (payload / builder.MAIN).write_bytes(b'tampered')
    try:
        builder.build(payload, root / 'tampered', 'test/repo', first)
    except ValueError:
        pass
    else:
        raise AssertionError('Package changes must fail verification')
print('PASS patch builder: separate runtime, reusable archives, changed files only, native transition overlay, settings excluded, corrupt source rejected')
