#!/usr/bin/env python3
"""Package the tested x86_64 binary; never installs on the build host."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
URL = 'https://github.com/jonasthim/logilux'
DSP_MODULE = 'liblogilux_pipewire_dsp.so'
APPSTREAM_ID = 'io.github.jonasthim.logilux'
APPSTREAM_FILE = f'{APPSTREAM_ID}.appdata.xml'
WIREPLUMBER_POLICY = (
    ('51-logilux-eq.conf', 'usr/share/wireplumber/wireplumber.conf.d'),
    ('eq-leases.lua', 'usr/share/wireplumber/scripts/logilux'),
)


def run(*args, **kwargs):
    return subprocess.run([str(a) for a in args], check=True, **kwargs)


def sha256(path):
    with Path(path).open('rb') as stream:
        digest = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(chunk)
        return digest.hexdigest()


def validate_version(root, version):
    expected = re.search(r'^version = "([0-9.]+)"', (root / 'Cargo.toml').read_text(), re.M)[1]
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version) or version != expected:
        raise ValueError(f'version must match Cargo.toml ({expected})')
    return version


def copy(source, target, mode=0o644):
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)
    target.chmod(mode)


HIDPP_UNITS = ('logilux-hidpp.service', 'logilux-hidpp.socket')


def stage_native(root, binary, stage):
    helper = binary.with_name('logilux-audio')
    if not helper.is_file() or not os.access(helper, os.X_OK):
        raise ValueError('matching executable logilux-audio must be beside the app')
    dsp = binary.with_name(DSP_MODULE)
    if not dsp.is_file() or dsp.stat().st_size == 0:
        raise ValueError(f'matching {DSP_MODULE} must be beside the app')
    copy(binary, stage / 'usr/bin/logilux', 0o755)
    copy(helper, stage / 'usr/bin/logilux-audio', 0o755)
    copy(dsp, stage / 'usr/lib/ladspa' / DSP_MODULE)
    for name, directory in WIREPLUMBER_POLICY:
        copy(root / 'packaging/wireplumber' / name, stage / directory / name)
    copy(root / 'packaging/60-logilux.rules', stage / 'usr/lib/udev/rules.d/60-logilux.rules')
    copy(root / 'packaging/logilux.conf', stage / 'usr/lib/modules-load.d/logilux.conf')
    system_units = stage / 'usr/lib/systemd/system'
    for name in HIDPP_UNITS:
        copy(root / 'packaging' / name, system_units / name)
    wants = system_units / 'sockets.target.wants'
    wants.mkdir()
    (wants / 'logilux-hidpp.socket').symlink_to('../logilux-hidpp.socket')
    libexec = stage / 'usr/libexec'
    libexec.mkdir()
    (libexec / 'logilux-hidpp-claim').symlink_to('../bin/logilux')
    docs = stage / 'usr/share/doc/logilux'
    for source, name in (
        ('LICENSE', 'LICENSE'), ('THIRD_PARTY_NOTICES.md', 'THIRD_PARTY_NOTICES.md'),
        ('packaging/dependency-licenses.txt', 'dependency-licenses.txt'),
        ('packaging/appimage-runtime-dependency-licenses.txt', 'AppImage-runtime-dependency-licenses.txt'),
        ('packaging/appimage-runtime-license-sources.json', 'AppImage-runtime-license-sources.json'),
        ('assets/fonts/OFL.txt', 'Fira-Sans-OFL.txt'),
        ('assets/fonts/inter-OFL.txt', 'Inter-OFL.txt'),
        ('assets/fonts/jetbrainsmono-OFL.txt', 'JetBrainsMono-OFL.txt'),
    ):
        copy(root / source, docs / name)
    for folder in ('appimage-runtime', 'appimage-runtime-library-sources'):
        runtime_sources = root / 'packaging' / folder
        for source in sorted(runtime_sources.rglob('*')):
            if source.is_file():
                copy(source, docs / folder / source.relative_to(runtime_sources))
    copy(root / 'packaging/logilux.desktop', stage / 'usr/share/applications/logilux.desktop')
    copy(root / 'packaging' / APPSTREAM_FILE, stage / 'usr/share/metainfo' / APPSTREAM_FILE)
    copy(root / 'packaging/logilux.svg', stage / 'usr/share/icons/hicolor/scalable/apps/logilux.svg')
    unit = stage / 'usr/lib/systemd/user/logilux.service'
    unit.parent.mkdir(parents=True, exist_ok=True)
    unit.write_text((root / 'packaging/logilux.service').read_text().replace(
        'ExecStart=%h/.local/bin/logilux daemon', 'ExecStart=/usr/bin/logilux daemon'))


def portable_archive(root, binary, out, version):
    prefix = f'logilux-{version}-linux-x86_64'
    path = out / f'{prefix}.tar.gz'
    with tempfile.TemporaryDirectory() as temp:
        source = Path(temp) / 'source.tar'
        run('git', '-C', root, 'archive', '--format=tar', f'--prefix={prefix}/',
            '-o', source, 'HEAD')
        with tarfile.open(source) as source_tar, tarfile.open(path, 'w:gz') as archive:
            for member in source_tar:
                archive.addfile(member, source_tar.extractfile(member) if member.isfile() else None)
            archive.add(binary, arcname=f'{prefix}/bin/logilux')
            archive.add(binary.with_name('logilux-audio'), arcname=f'{prefix}/bin/logilux-audio')
            archive.add(binary.with_name(DSP_MODULE), arcname=f'{prefix}/lib/ladspa/{DSP_MODULE}')
            data = (f'Logilux {version}\nSource: {URL}\nCommit: ' + subprocess.check_output(
                ['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True).strip() +
                '\nBuild baseline: Ubuntu 22.04 / glibc 2.35 (CI builds)\n').encode()
            import io
            info = tarfile.TarInfo(f'{prefix}/BUILD_INFO.txt')
            info.size = len(data)
            archive.addfile(info, io.BytesIO(data))
    return path


def stage_appimage(root, native, appdir):
    shutil.copytree(native, appdir, symlinks=True)
    copy(root / 'packaging/AppRun', appdir / 'AppRun', 0o755)
    copy(root / 'scripts/install-user-audio.sh',
         appdir / 'usr/libexec/logilux/install-user-audio.sh')
    (appdir / f'{APPSTREAM_ID}.desktop').symlink_to('usr/share/applications/logilux.desktop')
    (appdir / 'logilux.svg').symlink_to('usr/share/icons/hicolor/scalable/apps/logilux.svg')
    (appdir / '.DirIcon').symlink_to('logilux.png')


def aur_recipe(out, version, archive):
    aur = out / 'aur'
    aur.mkdir(exist_ok=True)
    dependencies = 'glibc gcc-libs libx11 libxcursor libxi libxrandr libxcb libxkbcommon libxkbcommon-x11 wayland libglvnd systemd-libs systemd kmod libpipewire'.split()
    optional = ['libpulse: audio inventory and volume', 'pipewire: live microphone and playback EQ processing',
                'wireplumber: run stereo EQ directly on compatible outputs',
                'pipewire-pulse: virtual microphone and headphone routing', 'polkit: administrator authentication for device setup repair']
    copy(ROOT / 'packaging/logilux.install', aur / 'logilux.install')
    source = f'{URL}/releases/download/v{version}/{archive.name}'
    checksum = sha256(archive)
    policy_install = ''.join(
        f'    install -Dm644 packaging/wireplumber/{name} "$pkgdir/{directory}/{name}"\n'
        for name, directory in WIREPLUMBER_POLICY
    )
    pkg = f'''# Maintainer: Logilux contributors <https://github.com/jonasthim/logilux>
pkgname=logilux-bin
pkgver={version}
pkgrel=1
pkgdesc='Native Rust Logitech device configuration for Linux'
arch=('x86_64')
url='{URL}'
license=('GPL-3.0-or-later')
depends=({' '.join(repr(d) for d in dependencies)})
optdepends=({' '.join(repr(d) for d in optional)})
provides=('logilux')
conflicts=('logilux')
options=('!strip')
install=logilux.install
source=("{source}")
sha256sums=('{checksum}')

package() {{
    cd "logilux-$pkgver-linux-x86_64"
    install -Dm755 bin/logilux "$pkgdir/usr/bin/logilux"
    install -Dm755 bin/logilux-audio "$pkgdir/usr/bin/logilux-audio"
    install -Dm644 lib/ladspa/{DSP_MODULE} "$pkgdir/usr/lib/ladspa/{DSP_MODULE}"
{policy_install}    install -Dm644 packaging/60-logilux.rules "$pkgdir/usr/lib/udev/rules.d/60-logilux.rules"
    install -Dm644 packaging/logilux.conf "$pkgdir/usr/lib/modules-load.d/logilux.conf"
    install -Dm644 packaging/logilux-hidpp.socket "$pkgdir/usr/lib/systemd/system/logilux-hidpp.socket"
    install -Dm644 packaging/logilux-hidpp.service "$pkgdir/usr/lib/systemd/system/logilux-hidpp.service"
    install -d "$pkgdir/usr/lib/systemd/system/sockets.target.wants" "$pkgdir/usr/libexec"
    ln -s ../logilux-hidpp.socket "$pkgdir/usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket"
    ln -s ../bin/logilux "$pkgdir/usr/libexec/logilux-hidpp-claim"
    install -Dm644 packaging/logilux.desktop "$pkgdir/usr/share/applications/logilux.desktop"
    install -Dm644 packaging/{APPSTREAM_FILE} "$pkgdir/usr/share/metainfo/{APPSTREAM_FILE}"
    install -Dm644 packaging/logilux.svg "$pkgdir/usr/share/icons/hicolor/scalable/apps/logilux.svg"
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/logilux-bin/LICENSE"
    install -Dm644 THIRD_PARTY_NOTICES.md "$pkgdir/usr/share/doc/logilux/THIRD_PARTY_NOTICES.md"
    install -Dm644 packaging/dependency-licenses.txt "$pkgdir/usr/share/doc/logilux/dependency-licenses.txt"
    install -Dm644 packaging/appimage-runtime-dependency-licenses.txt "$pkgdir/usr/share/doc/logilux/AppImage-runtime-dependency-licenses.txt"
    install -Dm644 packaging/appimage-runtime-license-sources.json "$pkgdir/usr/share/doc/logilux/AppImage-runtime-license-sources.json"
    while IFS= read -r -d '' notice; do
        install -Dm644 "$notice" "$pkgdir/usr/share/doc/logilux/${{notice#packaging/}}"
    done < <(find packaging/appimage-runtime packaging/appimage-runtime-library-sources -type f -print0)
    install -Dm644 assets/fonts/OFL.txt "$pkgdir/usr/share/doc/logilux/Fira-Sans-OFL.txt"
    install -Dm644 assets/fonts/inter-OFL.txt "$pkgdir/usr/share/doc/logilux/Inter-OFL.txt"
    install -Dm644 assets/fonts/jetbrainsmono-OFL.txt "$pkgdir/usr/share/doc/logilux/JetBrainsMono-OFL.txt"
    install -Dm644 packaging/logilux.service "$pkgdir/usr/lib/systemd/user/logilux.service"
    sed -i 's|%h/.local/bin/logilux|/usr/bin/logilux|' "$pkgdir/usr/lib/systemd/user/logilux.service"
}}
'''
    (aur / 'PKGBUILD').write_text(pkg)
    srcinfo = f'pkgbase = logilux-bin\n\tpkgdesc = Native Rust Logitech device configuration for Linux\n\tpkgver = {version}\n\tpkgrel = 1\n\turl = {URL}\n\tinstall = logilux.install\n\tarch = x86_64\n\tlicense = GPL-3.0-or-later\n'
    for key, values in [('depends', dependencies), ('optdepends', optional),
                        ('provides', ['logilux']), ('conflicts', ['logilux']),
                        ('options', ['!strip']), ('source', [source]), ('sha256sums', [checksum])]:
        srcinfo += ''.join(f'\t{key} = {value}\n' for value in values)
    (aur / '.SRCINFO').write_text(srcinfo + '\npkgname = logilux-bin\n')
    return aur


def native_packages(stage, out, version, temp):
    deb = temp / 'deb'
    shutil.copytree(stage, deb, symlinks=True)
    (deb / 'DEBIAN').mkdir()
    (deb / 'DEBIAN/control').write_text(f'''Package: logilux
Version: {version}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Logilux contributors <logilux@users.noreply.github.com>
Homepage: {URL}
Installed-Size: {sum(p.stat().st_size for p in stage.rglob('*') if p.is_file()) // 1024}
Depends: libc6 (>= 2.35), libgcc-s1, libx11-6, libxcursor1, libxi6, libxrandr2, libxcb1, libx11-xcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libegl1, libgl1, libudev1, udev, kmod, libpipewire-0.3-0
Recommends: pulseaudio-utils, pipewire-bin
Description: Native Rust Logitech device configuration for Linux
 Independent device manager with profiles, lighting and microphone processing.
 Full hardware and Blue VO!CE parity remains in development.
''')
    (deb / 'DEBIAN/postinst').write_text("#!/bin/sh\nset -e\nif [ \"$1\" = configure ]; then\n  /usr/bin/logilux device-access activate-system || printf '%s\\n' 'Logilux: device policy activation deferred; retry setup in Settings.' >&2\nfi\n")
    (deb / 'DEBIAN/postinst').chmod(0o755)
    (deb / 'DEBIAN/postrm').write_text("#!/bin/sh\nif command -v udevadm >/dev/null 2>&1; then udevadm control --reload-rules || true; fi\n")
    (deb / 'DEBIAN/postrm').chmod(0o755)
    (deb / 'DEBIAN/prerm').write_text("""#!/bin/sh
if [ "$1" = remove ] && [ -d /run/systemd/system ]; then
    systemctl stop logilux-hidpp.service logilux-hidpp.socket || true
fi
""")
    (deb / 'DEBIAN/prerm').chmod(0o755)
    run('dpkg-deb', '--root-owner-group', '--build', deb, out / f'logilux_{version}_amd64.deb')
    for directory in ('BUILD', 'BUILDROOT', 'RPMS', 'SOURCES', 'SPECS', 'SRPMS'):
        (temp / 'rpm' / directory).mkdir(parents=True)
    source = temp / 'rpm/SOURCES/native.tar.gz'
    with tarfile.open(source, 'w:gz') as tar:
        tar.add(stage / 'usr', arcname='usr')
    spec = temp / 'rpm/SPECS/logilux.spec'
    policy_files = ''.join(f'/{directory}/{name}\n' for name, directory in WIREPLUMBER_POLICY)
    spec.write_text(f'''Name: logilux
Version: {version}
Release: 1
Summary: Native Rust Logitech device configuration for Linux
License: GPL-3.0-or-later
URL: {URL}
Source0: native.tar.gz
BuildArch: x86_64
AutoReqProv: no
Requires: glibc >= 2.35, libgcc, libX11, libXcursor, libXi, libXrandr, libxcb, libX11-xcb, libxkbcommon, libxkbcommon-x11, libwayland-client.so.0()(64bit), mesa-libEGL, mesa-libGL, systemd-libs, systemd-udev, kmod, pipewire-libs
Recommends: pulseaudio-utils, pipewire-utils
%description
Independent Logitech device manager. Full device and DSP parity is in development.
%install
mkdir -p "%{{buildroot}}"
tar -xf "%{{SOURCE0}}" -C "%{{buildroot}}"
mkdir -p "%{{buildroot}}/usr/lib64/ladspa"
mv "%{{buildroot}}/usr/lib/ladspa/{DSP_MODULE}" "%{{buildroot}}/usr/lib64/ladspa/"
rmdir "%{{buildroot}}/usr/lib/ladspa"
%post
/usr/bin/logilux device-access activate-system || :
%preun
if [ "$1" = 0 ] && [ -d /run/systemd/system ]; then
    systemctl stop logilux-hidpp.service logilux-hidpp.socket || :
fi
%postun
if command -v udevadm >/dev/null 2>&1; then udevadm control --reload-rules || :; fi
%files
/usr/lib/udev/rules.d/60-logilux.rules
/usr/lib/modules-load.d/logilux.conf
/usr/lib/systemd/system/logilux-hidpp.socket
/usr/lib/systemd/system/logilux-hidpp.service
/usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket
/usr/libexec/logilux-hidpp-claim
/usr/bin/logilux
/usr/bin/logilux-audio
/usr/lib64/ladspa/{DSP_MODULE}
{policy_files}/usr/share/applications/logilux.desktop
/usr/share/metainfo/{APPSTREAM_FILE}
/usr/share/icons/hicolor/scalable/apps/logilux.svg
%license /usr/share/doc/logilux/LICENSE
%doc /usr/share/doc/logilux/THIRD_PARTY_NOTICES.md
%doc /usr/share/doc/logilux/dependency-licenses.txt
%doc /usr/share/doc/logilux/AppImage-runtime-dependency-licenses.txt
%doc /usr/share/doc/logilux/AppImage-runtime-license-sources.json
%doc /usr/share/doc/logilux/appimage-runtime
%doc /usr/share/doc/logilux/appimage-runtime-library-sources
%license /usr/share/doc/logilux/*OFL.txt
/usr/lib/systemd/user/logilux.service
''')
    run('rpmbuild', '-bb', '--define', f'_topdir {temp / "rpm"}', '--define',
        '__os_install_post %{nil}', spec)
    for rpm in (temp / 'rpm/RPMS').rglob('*.rpm'):
        copy(rpm, out / rpm.name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--version', required=True)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/release/logilux')
    parser.add_argument('--out', type=Path, default=ROOT / 'dist/release')
    args = parser.parse_args()
    version = validate_version(ROOT, args.version)
    if not args.binary.is_file() or not os.access(args.binary, os.X_OK):
        parser.error('binary must be an executable file')
    out = args.out.resolve()
    if out.exists() and any(out.iterdir()):
        parser.error('output directory must be empty; previous assets are never overwritten')
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='logilux-package-') as tmp:
        temp = Path(tmp)
        stage = temp / 'stage'
        try:
            stage_native(ROOT, args.binary, stage)
        except ValueError as error:
            parser.error(str(error))
        native_packages(stage, out, version, temp)
        stage_appimage(ROOT, stage, out / 'Logilux.AppDir')
        archive = portable_archive(ROOT, args.binary, out, version)
        aur_recipe(out, version, archive)
    print(json.dumps({'version': version, 'archive': str(archive)}))


if __name__ == '__main__':
    main()
