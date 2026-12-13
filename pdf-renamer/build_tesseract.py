"""Optional maintenance build. Run in an x64 MSVC developer shell with CMake and Ninja."""
import argparse
import hashlib
import re
import subprocess
import tempfile
import zipfile
from pathlib import Path

# Archives from the upstream release tags. Verify bytes before unpacking or building.
PROJECTS = {
    'zlib': ('madler/zlib/v1.4', '4331355048e286908260fdbeaa0b8cf75ceaf2907c75855a093a6487c7032aaa'),
    'png': ('pnggroup/libpng/v1.6.59', '2540302a1844ad2b2b501977abecfa850f265f97b78f065a712ab4074a89f5b5'),
    'lept': ('DanBloomberg/leptonica/1.87.0', 'fa2b40c5caea96d1bb93a97486262aed8731b69ce25a84a6bf5d25323e33f631'),
    'tess': ('tesseract-ocr/tesseract/5.5.5', 'b02cf6f37cfc95be5bf7e4b2d39e51997b1ac41f7beb4e2bd16777bb67561c79'),
}
DATA = {
    'eng.traineddata': '7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2',
    'osd.traineddata': '9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff',
    'vie.traineddata': '79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1',
    'LICENSE': 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30',
}


def fetch(url, dest, expected, cache):
    if cache:
        dest.write_bytes((cache / dest.name).read_bytes())
    else:
        subprocess.run(['curl.exe', '-fsSL', '--proto', '=https', '--retry', '2',
                        '--max-time', '180', url, '-o', dest], check=True)
    if hashlib.sha256(dest.read_bytes()).hexdigest() != expected:
        raise ValueError('Unexpected source checksum for ' + dest.name)


def prepare(src, cache):
    for name, (project, digest) in PROJECTS.items():
        repo, tag = project.rsplit('/', 1)
        tgz = src / (name + '.tgz')
        fetch(f'https://codeload.github.com/{repo}/tar.gz/refs/tags/{tag}', tgz, digest, cache)
        (src / name).mkdir()
        subprocess.run(['tar.exe', 'xzf', tgz, '-C', src / name, '--strip-components', '1'], check=True)
    for name, digest in DATA.items():
        fetch('https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0/' + name,
              src / name, digest, cache)


def compile_ocr(src):
    install = src / 'prefix'
    flags = {
        'zlib': 'ZLIB_BUILD_SHARED=OFF ZLIB_BUILD_STATIC=ON ZLIB_BUILD_TESTING=OFF',
        'png': 'PNG_SHARED=OFF PNG_STATIC=ON PNG_TESTS=OFF PNG_TOOLS=OFF',
        'lept': ('SW_BUILD=OFF BUILD_PROG=OFF STRICT_CONF=ON ENABLE_ZLIB=ON ENABLE_PNG=ON '
                 'ENABLE_GIF=OFF ENABLE_JPEG=OFF ENABLE_TIFF=OFF ENABLE_WEBP=OFF ENABLE_OPENJPEG=OFF'),
        'tess': ('BUILD_TRAINING_TOOLS=OFF BUILD_TESTS=OFF GRAPHICS_DISABLED=ON ENABLE_NATIVE=OFF '
                 'DISABLE_TIFF=ON DISABLE_CURL=ON DISABLE_ARCHIVE=ON ENABLE_CCACHE=OFF '
                 'INSTALL_CONFIGS=OFF OPENMP_BUILD=OFF'),
    }
    common = [
        '-DCMAKE_BUILD_TYPE=Release', '-DBUILD_SHARED_LIBS=OFF', '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
        '-DCMAKE_POLICY_DEFAULT_CMP0091=NEW', '-DCMAKE_POLICY_VERSION_MINIMUM=3.10',
        '-DCMAKE_INSTALL_PREFIX=' + install.as_posix(), '-DCMAKE_PREFIX_PATH=' + install.as_posix(),
        '-DCMAKE_FIND_USE_PACKAGE_REGISTRY=OFF', '-DCMAKE_FIND_USE_SYSTEM_PACKAGE_REGISTRY=OFF',
        '-DCMAKE_DISABLE_FIND_PACKAGE_PkgConfig=TRUE',
    ]
    for name, options in flags.items():
        build = src / ('build-' + name)
        print('Configuring', name, flush=True)
        args = ['cmake', '-S', src / name, '-B', build, '-G', 'Ninja', *common]
        if name == 'tess':
            # DebugPixa's optional bitmap font is stored as a TIFF in Leptonica.
            args.append('-DCMAKE_CXX_FLAGS_RELEASE=/O2 /Ob2 /DNDEBUG /DTESSERACT_DISABLE_DEBUG_FONTS')
        if name != 'zlib':
            args.append('-DZLIB_LIBRARY=' + (install / 'lib/libzs.lib').as_posix())
        subprocess.run(args + ['-D' + option for option in options.split()], check=True)
        subprocess.run(['cmake', '--build', build, '--parallel', '4', '--target', 'install'], check=True)


def package(src, output):
    exe = src / 'prefix/bin/tesseract.exe'
    deps = subprocess.check_output(['dumpbin.exe', '/dependents', exe]).decode(errors='replace')
    imports = re.findall(r'(?im)^\s*(\S+\.dll)\s*$', deps.lower())
    if imports != ['kernel32.dll']:
        raise ValueError('Review unexpected Windows imports: ' + deps)
    version = subprocess.check_output([exe, '--version'], stderr=subprocess.STDOUT).decode()
    if not all(s in version for s in ('tesseract 5.5.5', 'leptonica-1.87.0', 'libpng 1.6.59', 'zlib 1.4')):
        raise ValueError(version)
    files = {
        'tesseract.exe': exe,
        'licenses/Tesseract-Apache-2.0.txt': src / 'tess/LICENSE',
        'licenses/tessdata_fast-Apache-2.0.txt': src / 'LICENSE',
        'licenses/Leptonica.txt': src / 'lept/leptonica-license.txt',
        'licenses/libpng.txt': src / 'png/LICENSE',
        'licenses/libpng-MIT.txt': src / 'png/LICENSES/MIT.txt',
        'licenses/libpng-MIT-0.txt': src / 'png/LICENSES/MIT-0.txt',
        'licenses/zlib.txt': src / 'zlib/LICENSE',
    }
    for name in DATA:
        if name.endswith('.traineddata'):
            files['tessdata/' + name] = src / name
    with zipfile.ZipFile(output, 'x') as archive:
        for name, path in sorted(files.items()):
            info = zipfile.ZipInfo('tesseract-ocr/' + name)
            archive.writestr(info, path.read_bytes(), zipfile.ZIP_DEFLATED, 9)
    print(version, hashlib.sha256(output.read_bytes()).hexdigest().upper(), output)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('--output', type=Path, required=True, help='A new ZIP file for review')
    cli.add_argument('--cache', type=Path, help='Use local source archives and data without downloads')
    args = cli.parse_args()
    with tempfile.TemporaryDirectory(prefix='ocr-') as folder:
        root = Path(folder)
        prepare(root, args.cache)
        compile_ocr(root)
        package(root, args.output)
