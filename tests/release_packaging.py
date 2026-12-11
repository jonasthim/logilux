#!/usr/bin/env python3
"""Exercise packaging contracts without installing anything on the host."""
import importlib.util
import hashlib
import json
from pathlib import Path
import tarfile
import tempfile
import subprocess
import os
import shutil
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
VERSION = re.search(r'^version = "([0-9.]+)"', (ROOT / 'Cargo.toml').read_text(), re.M)[1]
SPEC = importlib.util.spec_from_file_location('release', ROOT / 'scripts/package-release.py')
release = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(release)


class Packaging(unittest.TestCase):
    def test_missing_dsp_module_is_rejected(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            binary = root / 'logilux'
            helper = root / 'logilux-audio'
            for path in (binary, helper):
                path.touch(mode=0o755)
            stage = root / 'stage'
            with self.assertRaisesRegex(ValueError, 'liblogilux_pipewire_dsp'):
                release.stage_native(ROOT, binary, stage)
            self.assertFalse(stage.exists())

    def test_runtime_notices_preserve_every_declared_original_text(self):
        bundle=(ROOT/'packaging/appimage-runtime-dependency-licenses.txt').read_bytes()
        records=json.loads((ROOT/'packaging/appimage-runtime-license-sources.json').read_text())
        self.assertEqual(len(records),8)
        for record in records:
            with self.subTest(source=record['name'],file=record['file']):
                marker=('Notice SHA256: '+record['notice_sha256']+'\n'+'='*72+'\n\n').encode()
                self.assertEqual(bundle.count(marker),1)
                start=bundle.index(marker)+len(marker)
                text=bundle[start:start+record['notice_bytes']]
                self.assertEqual(hashlib.sha256(text).hexdigest(),record['notice_sha256'])

    def test_version_cannot_escape_paths_or_disagree_with_cargo(self):
        for version in ('../bad', '0.6.0;echo bad', 'v0.6.0', '9999.0.0', VERSION + '\n'):
            with self.subTest(version=version), self.assertRaises(ValueError):
                release.validate_version(ROOT, version)
        self.assertEqual(release.validate_version(ROOT, VERSION), VERSION)

    @unittest.skipUnless(shutil.which('makepkg'), 'Arch makepkg not installed; container validation covers it')
    def test_generated_aur_metadata_matches_makepkg_with_install_hook(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            archive = root / 'fixture.tar.gz'
            archive.write_bytes(b'fixture')
            recipe = release.aur_recipe(root, VERSION, archive)
            actual = subprocess.check_output(['makepkg', '--printsrcinfo'], cwd=recipe, text=True)
            self.assertEqual((recipe / '.SRCINFO').read_text(), actual)

    def test_native_and_aur_install_own_device_policy_and_activation_hook(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            binary = tmp / 'logilux'
            binary.write_text('#!/bin/sh\necho test\n')
            binary.chmod(0o755)
            helper = tmp / 'logilux-audio'
            helper.write_text('#!/bin/sh\necho helper\n')
            helper.chmod(0o755)
            dsp = tmp / release.DSP_MODULE
            dsp.write_bytes(b'Logilux DSP fixture')
            stage = tmp / 'stage'
            release.stage_native(ROOT, binary, stage)
            self.assertEqual((stage / 'usr/bin/logilux-audio').read_bytes(), helper.read_bytes())
            policy = stage / 'usr/lib/udev/rules.d/60-logilux.rules'
            self.assertTrue(policy.is_file(), 'native package omits its device policy')
            self.assertEqual((stage / 'usr/lib/modules-load.d/logilux.conf').read_text().splitlines()[-1], 'uinput')
            archive = tmp / f'logilux-{VERSION}-linux-x86_64.tar.gz'
            archive.write_bytes(b'fixture')
            aur = release.aur_recipe(tmp, VERSION, archive)
            self.assertTrue((aur / 'logilux.install').is_file(), 'AUR activation hook missing')
            source = tmp / f'logilux-{VERSION}-linux-x86_64'
            source.mkdir()
            (source / 'bin').mkdir()
            (source / 'bin/logilux').symlink_to(binary)
            (source / 'bin/logilux-audio').symlink_to(helper)
            (source / 'lib/ladspa').mkdir(parents=True)
            (source / 'lib/ladspa' / dsp.name).symlink_to(dsp)
            for path in ('packaging', 'assets', 'LICENSE', 'THIRD_PARTY_NOTICES.md'):
                (source / path).symlink_to(ROOT / path, target_is_directory=(ROOT / path).is_dir())
            aur_stage = tmp / 'aur-stage'
            environment = dict(os.environ, pkgdir=str(aur_stage))
            subprocess.run(['bash', '-ec', 'source "$1"; package', 'qa', str(aur / 'PKGBUILD')], cwd=tmp, env=environment, check=True, capture_output=True)
            self.assertEqual((aur_stage / 'usr/lib/udev/rules.d/60-logilux.rules').read_bytes(), policy.read_bytes())
            self.assertTrue((aur_stage / 'usr/lib/modules-load.d/logilux.conf').is_file())
            for packaged in [stage,aur_stage]:
                self.assertEqual((packaged / 'usr/lib/ladspa' / dsp.name).read_bytes(), dsp.read_bytes())
                for name, directory in release.WIREPLUMBER_POLICY:
                    self.assertEqual((packaged / directory / name).read_bytes(),
                                     (ROOT / 'packaging/wireplumber' / name).read_bytes())
                docs=packaged/'usr/share/doc/logilux'
                for name in ['upstream/LICENSE','upstream/src/runtime/runtime.c',
                             'runtime.patch','Containerfile','build-runtime.sh','upstream.json']:
                    self.assertTrue((docs/'appimage-runtime'/name).is_file(),
                                    'runtime source/license/build recipe omitted: '+name)
                    self.assertEqual((docs/'appimage-runtime'/name).read_bytes(),
                                     (ROOT/'packaging/appimage-runtime'/name).read_bytes())
                self.assertTrue((docs/'AppImage-runtime-dependency-licenses.txt').is_file(),
                                'statically linked runtime dependency notices omitted')
                library=docs/'appimage-runtime-library-sources/fuse-3.15.0.tar.xz'
                self.assertTrue(library.is_file(),'complete static libfuse source archive omitted')
                self.assertEqual(hashlib.sha256(library.read_bytes()).hexdigest(),
                                 '70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0')


            self.assertEqual((aur_stage / 'usr/bin/logilux-audio').read_bytes(), helper.read_bytes())

    @unittest.skipUnless(all(shutil.which(tool) for tool in ('rpmbuild','rpm','dpkg-deb')),
                         'native package tools unavailable; release CI installs them')
    def test_native_rpm_owns_the_complete_staged_payload(self):
        with tempfile.TemporaryDirectory(prefix='logilux-rpm-payload-') as name:
            tmp=Path(name)
            binary=tmp/'logilux';helper=tmp/'logilux-audio'
            for path in (binary,helper):
                path.write_text('#!/bin/sh\nprintf "fixture\\n"\n');path.chmod(0o755)
            (tmp / release.DSP_MODULE).write_bytes(b'Logilux DSP fixture')
            stage=tmp/'stage';out=tmp/'out';out.mkdir()
            release.stage_native(ROOT,binary,stage)
            release.native_packages(stage,out,VERSION,tmp)
            packages=list(out.glob('*.rpm'));self.assertEqual(len(packages),1)
            actual=set(subprocess.check_output(['rpm','-qpl',str(packages[0])],text=True).splitlines())
            expected={'/'+str(path.relative_to(stage)) for path in stage.rglob('*') if path.is_file()}
            expected.remove(f'/usr/lib/ladspa/{release.DSP_MODULE}')
            expected.add(f'/usr/lib64/ladspa/{release.DSP_MODULE}')
            self.assertFalse(expected-actual,'staged files absent from actual RPM: '+str(sorted(expected-actual)))
            deb_root = tmp / 'extracted-deb'
            subprocess.run(['dpkg-deb', '--extract', str(next(out.glob('*.deb'))), str(deb_root)], check=True)
            self.assertEqual((deb_root / 'usr/lib/ladspa' / release.DSP_MODULE).read_bytes(),
                             (tmp / release.DSP_MODULE).read_bytes())
            for name, directory in release.WIREPLUMBER_POLICY:
                self.assertEqual((deb_root / directory / name).read_bytes(),
                                 (ROOT / 'packaging/wireplumber' / name).read_bytes())

    def test_layout_and_archive_include_licenses_and_matching_source(self):
        with tempfile.TemporaryDirectory(prefix='logilux package ') as tmp:
            tmp = Path(tmp)
            binary = tmp / 'logilux'
            binary.write_text('#!/bin/sh\necho test\n')
            binary.chmod(0o755)
            helper = tmp / 'logilux-audio'
            helper.write_text('#!/bin/sh\necho helper\n')
            helper.chmod(0o755)
            dsp = tmp / release.DSP_MODULE
            dsp.write_bytes(b'Logilux DSP fixture')
            stage = tmp / 'stage'
            release.stage_native(ROOT, binary, stage)
            self.assertEqual((stage / 'usr/bin/logilux-audio').read_bytes(), helper.read_bytes())
            self.assertTrue((stage / 'usr/bin/logilux').stat().st_mode & 0o111)
            for name in ('LICENSE', 'THIRD_PARTY_NOTICES.md', 'dependency-licenses.txt',
                         'Fira-Sans-OFL.txt', 'Inter-OFL.txt', 'JetBrainsMono-OFL.txt'):
                self.assertGreater((stage / 'usr/share/doc/logilux' / name).stat().st_size, 0)
            unit = (stage / 'usr/lib/systemd/user/logilux.service').read_text()
            self.assertIn('ExecStart=/usr/bin/logilux daemon', unit)
            appdir = tmp / 'Logilux.AppDir'
            release.stage_appimage(ROOT, stage, appdir)
            audio_setup = 'usr/libexec/logilux/install-user-audio.sh'
            self.assertFalse((stage / audio_setup).exists())
            self.assertEqual((appdir / audio_setup).read_bytes(),
                             (ROOT / 'scripts/install-user-audio.sh').read_bytes())
            archive = release.portable_archive(ROOT, binary, tmp, VERSION)
            with tarfile.open(archive) as tar:
                names = tar.getnames()
                prefix = f'logilux-{VERSION}-linux-x86_64/'
                self.assertIn(prefix + 'bin/logilux', names)
                self.assertEqual(tar.extractfile(prefix + 'bin/logilux-audio').read(), helper.read_bytes())
                self.assertEqual(tar.extractfile(prefix + 'lib/ladspa/' + dsp.name).read(), dsp.read_bytes())
                for name, _ in release.WIREPLUMBER_POLICY:
                    source = 'packaging/wireplumber/' + name
                    self.assertEqual(tar.extractfile(prefix + source).read(), (ROOT / source).read_bytes())
                self.assertIn(prefix + 'Cargo.lock', names)
                self.assertIn(prefix + 'src/main.rs', names)
                self.assertFalse(any('/.analysis/' in name for name in names))
                self.assertIn(prefix + 'scripts/install-user.sh', names)
            aur = release.aur_recipe(tmp, VERSION, archive)
            self.assertIn(release.sha256(archive), (aur / 'PKGBUILD').read_text())
            self.assertIn(release.sha256(archive), (aur / '.SRCINFO').read_text())
            self.assertIn(f'pkgver = {VERSION}', (aur / '.SRCINFO').read_text())
            self.assertIn('libpulse', (aur / 'PKGBUILD').read_text())


if __name__ == '__main__':
    unittest.main()
