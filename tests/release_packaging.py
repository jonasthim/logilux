#!/usr/bin/env python3
"""Exercise packaging contracts without installing anything on the host."""
import importlib.util
import hashlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import subprocess
import os
import shutil
import re
import runpy
import unittest
from unittest.mock import patch
from urllib.request import HTTPRedirectHandler
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
VERSION = re.search(r'^version = "([0-9.]+)"', (ROOT / 'Cargo.toml').read_text(), re.M)[1]
SPEC = importlib.util.spec_from_file_location('release', ROOT / 'scripts/package-release.py')
release = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(release)


AUR_STAGE_SPEC = importlib.util.spec_from_file_location('aur_stage', ROOT / 'scripts/stage-aur-release.py')
aur_stage = importlib.util.module_from_spec(AUR_STAGE_SPEC)
AUR_STAGE_SPEC.loader.exec_module(aur_stage)


BASELINE_SPEC = importlib.util.spec_from_file_location('release_baseline', ROOT / 'scripts/stage-release-baseline.py')
release_baseline = importlib.util.module_from_spec(BASELINE_SPEC)
BASELINE_SPEC.loader.exec_module(release_baseline)


class ReleaseRequest(unittest.TestCase):
    def test_requires_exact_source_version_and_release_notes(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            releases = root / 'docs/releases'
            releases.mkdir(parents=True)
            (root / 'Cargo.toml').write_text('[package]\nname = "logilux"\nversion = "0.70.0"\n[workspace]\n')
            notes = releases / 'v0.70.0.md'
            notes.write_text('Release notes')
            manifest = releases / 'publish.json'
            cases = [
                ({'version': '0.70.0', 'prerelease': False}, True, '0.70.0 false'),
                ({'version': '0.70.0', 'prerelease': True}, True, '0.70.0 true'),
                ({'version': '0.71.0', 'prerelease': False}, False, 'does not match'),
                ({'version': '0.070.0', 'prerelease': False}, False, 'X.Y.Z'),
                ({'version': '0.70.0', 'prerelease': 'false'}, False, 'JSON boolean'),
                ({'version': '0.70.0'}, False, 'version and prerelease'),
                ({'version': '0.70.0', 'prerelease': False, 'extra': 1}, False, 'version and prerelease'),
                ([], False, 'version and prerelease'),
            ]
            for request, valid, expected in cases:
                with self.subTest(request=request):
                    manifest.write_text(json.dumps(request))
                    result = subprocess.run(
                        ['python3', ROOT / 'scripts/release-request.py', '--root', root],
                        text=True, capture_output=True,
                    )
                    self.assertEqual(result.returncode == 0, valid, result.stderr)
                    self.assertIn(expected, result.stdout if valid else result.stderr)
            manifest.write_text('{"version":"0.70.0","prerelease":true,"prerelease":false}')
            duplicate = subprocess.run(
                ['python3', ROOT / 'scripts/release-request.py', '--root', root],
                text=True, capture_output=True,
            )
            self.assertNotEqual(duplicate.returncode, 0)
            self.assertIn('duplicate JSON keys', duplicate.stderr)
            manifest.write_text(json.dumps({'version': '0.70.0', 'prerelease': False}))
            notes.unlink()
            result = subprocess.run(
                ['python3', ROOT / 'scripts/release-request.py', '--root', root],
                text=True, capture_output=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('authored release notes', result.stderr)


class ReleaseBaseline(unittest.TestCase):
    def test_selects_greatest_earlier_stable_version(self):
        def stable(tag):
            return {'tag_name': tag, 'draft': False, 'prerelease': False}

        expected = stable('v0.10.0')
        releases = [stable('v0.15.0'), stable('v0.9.9'), dict(stable('v0.12.0'), draft=True),
                    dict(stable('v0.12.1'), prerelease=True), stable('v0.13.0-rc.1'), expected]
        self.assertEqual(release_baseline.previous_stable(releases, (0, 15, 0)), expected)
        self.assertIsNone(release_baseline.previous_stable(releases, (0, 9, 0)))

    def test_stages_only_verified_executables(self):
        tag = 'v0.46.0'
        prefix = 'logilux-0.46.0-linux-x86_64'
        name = f'{prefix}.tar.gz'
        binary = b'fixture executable'
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            archive_path = root / name
            for case, message in (('valid', None), ('digest', 'published digest'),
                                  ('link', 'regular executable'), ('duplicate', 'regular executable')):
                with self.subTest(case=case):
                    with tarfile.open(archive_path, 'w:gz') as archive:
                        members = [f'{prefix}/bin/logilux', f'{prefix}/bin/logilux-audio', '../outside']
                        if case == 'duplicate':
                            members.append(members[1])
                        for member in members:
                            entry = tarfile.TarInfo(member)
                            if case == 'link' and member.endswith('/logilux-audio'):
                                entry.type = tarfile.SYMTYPE
                                entry.linkname = '../outside'
                                archive.addfile(entry)
                            else:
                                entry.size = len(binary)
                                archive.addfile(entry, io.BytesIO(binary))
                    digest = '0' * 64 if case == 'digest' else hashlib.sha256(archive_path.read_bytes()).hexdigest()
                    release = dict(tag_name=tag, draft=False, prerelease=False,
                                   assets=[dict(name=name, state='uploaded', digest=f'sha256:{digest}')])
                    out = root / case

                    def download(arguments, *, check, timeout):
                        self.assertTrue(check)
                        self.assertLessEqual(timeout, 180)
                        self.assertEqual(arguments[:-1], [
                            'gh', 'release', 'download', tag, '--repo', 'fixture/logilux', '--pattern', name, '--dir',
                        ])
                        shutil.copyfile(archive_path, Path(arguments[-1]) / name)

                    with patch.object(release_baseline.subprocess, 'check_output', return_value=json.dumps([[release]])), \
                         patch.object(release_baseline.subprocess, 'run', side_effect=download):
                        if message is not None:
                            with self.assertRaisesRegex(ValueError, message):
                                release_baseline.stage('fixture/logilux', '0.47.0', out)
                            self.assertFalse(out.exists())
                            continue
                        release_baseline.stage('fixture/logilux', '0.47.0', out)
                    self.assertEqual({file.name for file in out.iterdir()}, {'logilux', 'logilux-audio', 'version'})
                    self.assertEqual((out / 'version').read_text(), '0.46.0\n')
                    self.assertEqual((out / 'logilux-audio').read_bytes(), binary)
                    self.assertTrue(os.access(out / 'logilux', os.X_OK))
                    self.assertFalse((root / 'outside').exists())

    def test_records_no_baseline_without_downloading(self):
        with tempfile.TemporaryDirectory() as work:
            out = Path(work) / 'baseline'
            with patch.object(release_baseline.subprocess, 'check_output', return_value='[[]]'), \
                 patch.object(release_baseline.subprocess, 'run') as download:
                release_baseline.stage('fixture/logilux', '0.47.0', out)
            download.assert_not_called()
            self.assertEqual({file.name for file in out.iterdir()}, {'unavailable'})


class AurRelease(unittest.TestCase):
    def test_stage_only_the_verified_stable_recipe_and_portable_source(self):
        repo = 'jonasthim/logilux'
        tag = f'v{VERSION}'
        archive_name = f'logilux-bin-{VERSION}-aur.tar.gz'
        portable_name = f'logilux-{VERSION}-linux-x86_64.tar.gz'
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            portable = root / portable_name
            portable.write_bytes(b'published portable package')
            portable_digest = hashlib.sha256(portable.read_bytes()).hexdigest()
            recipe = release.aur_recipe(root, VERSION, portable)
            recipe_files = {path.name: path.read_bytes() for path in recipe.iterdir()}
            for case, error in (
                ('valid', None),
                ('wrong bytes', 'does not match the published digest'),
                ('prerelease', 'must be public and stable'),
                ('draft', 'must be public and stable'),
                ('bad portable digest', 'metadata does not match'),
                ('bad PKGBUILD', 'PKGBUILD does not match'),
                ('symlink', 'small regular files'),
                ('unexpected file', 'Unexpected files'),
            ):
                with self.subTest(case=case):
                    archive_path = root / archive_name
                    with tarfile.open(archive_path, 'w:gz') as archive:
                        files = dict(recipe_files)
                        if case == 'bad PKGBUILD':
                            files['PKGBUILD'] = files['PKGBUILD'].replace(portable_digest.encode(), b'0' * 64)
                        if case == 'unexpected file':
                            files['../outside'] = b'not part of the recipe'
                        for name, contents in files.items():
                            entry = tarfile.TarInfo(name)
                            if case == 'symlink' and name == 'logilux.install':
                                entry.type = tarfile.SYMTYPE
                                entry.linkname = '../outside'
                                archive.addfile(entry)
                            else:
                                entry.size = len(contents)
                                archive.addfile(entry, io.BytesIO(contents))
                    archive_digest = hashlib.sha256(archive_path.read_bytes()).hexdigest()
                    metadata = {
                        'tag_name': tag,
                        'draft': case == 'draft',
                        'prerelease': case == 'prerelease',
                        'assets': [
                            {'name': archive_name, 'state': 'uploaded',
                             'digest': 'sha256:' + ('0' * 64 if case == 'wrong bytes' else archive_digest)},
                            {'name': portable_name, 'state': 'uploaded',
                             'digest': 'sha256:' + ('0' * 64 if case == 'bad portable digest' else portable_digest)},
                        ],
                    }
                    out = root / case

                    def download(arguments, *, check):
                        self.assertTrue(check)
                        self.assertEqual(arguments[:-1], [
                            'gh', 'release', 'download', tag, '--repo', repo, '--pattern', archive_name, '--dir',
                        ])
                        shutil.copyfile(archive_path, Path(arguments[-1]) / archive_name)

                    with patch.object(aur_stage.subprocess, 'check_output', return_value=json.dumps(metadata)), \
                         patch.object(aur_stage.subprocess, 'run', side_effect=download) as transfer:
                        if error is None:
                            aur_stage.stage(repo, tag, out)
                            self.assertEqual({p.name: p.read_bytes() for p in out.iterdir()}, recipe_files)
                        else:
                            with self.assertRaisesRegex(ValueError, error):
                                aur_stage.stage(repo, tag, out)
                            self.assertFalse(out.exists())
                        if case in ('prerelease', 'draft'):
                            transfer.assert_not_called()


    def test_publisher_preserves_aur_packaging_changes_when_retrying(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            remote = root / 'aur.git'
            subprocess.run(['git', 'init', '--bare', '--initial-branch=master', str(remote)],
                           check=True, capture_output=True)
            repo = 'ssh://aur@aur.archlinux.org/logilux-bin.git'
            env = dict(os.environ, GIT_CONFIG_COUNT='1',
                       GIT_CONFIG_KEY_0=f'url.{remote.as_uri()}.insteadOf', GIT_CONFIG_VALUE_0=repo,
                       AUR_USERNAME='fixture', AUR_SSH_PRIVATE_KEY='unused', AUR_KNOWN_HOSTS='unused')

            def publish(version):
                out = root / version
                out.mkdir(exist_ok=True)
                portable = out / f'logilux-{version}-linux-x86_64.tar.gz'
                portable.write_bytes(version.encode())
                recipe = release.aur_recipe(out, version, portable)
                return subprocess.run(['bash', str(ROOT / 'scripts/publish-aur.sh'), str(recipe)],
                                      env=dict(env, RELEASE_VERSION=version), capture_output=True, text=True)

            def head():
                return subprocess.check_output(['git', '-C', str(remote), 'rev-parse', 'master'], text=True)

            first = publish('0.9.0')
            self.assertEqual(first.returncode, 0, first.stderr)
            previous = head()
            update = publish('0.10.0')
            self.assertEqual(update.returncode, 0, update.stderr)
            current = head()
            self.assertNotEqual(previous, current)
            retry = publish('0.10.0')
            self.assertEqual(retry.returncode, 0, retry.stderr)
            stale = publish('0.9.0')
            self.assertNotEqual(stale.returncode, 0)
            self.assertIn('0.10.0, which is newer than 0.9.0', stale.stderr)
            self.assertEqual(head(), current)

            maintainer = root / 'maintainer'
            subprocess.run(['git', 'clone', str(remote), str(maintainer)], check=True, capture_output=True)

            def publish_maintainer_update(description):
                git = ['git', '-C', str(maintainer)]
                subprocess.run([*git, '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                                'commit', '-am', description], check=True, capture_output=True)
                subprocess.run([*git, 'push', 'origin', 'master'], check=True, capture_output=True)
                return head()

            pkgbuild = maintainer / 'PKGBUILD'
            srcinfo = maintainer / '.SRCINFO'
            pkgbuild.write_text(pkgbuild.read_text().replace('pkgrel=1', 'pkgrel=2'))
            srcinfo.write_text(srcinfo.read_text().replace('pkgrel = 1', 'pkgrel = 2'))
            revision = publish_maintainer_update('Use AUR package revision 2')
            same_version = publish('0.10.0')
            self.assertNotEqual(same_version.returncode, 0)
            self.assertIn('different recipe for 0.10.0', same_version.stderr)
            self.assertEqual(head(), revision)

            pkgbuild.write_text(pkgbuild.read_text().replace('pkgrel=2', 'pkgrel=2\nepoch=1'))
            srcinfo.write_text(srcinfo.read_text().replace('pkgrel = 2', 'pkgrel = 2\n\tepoch = 1'))
            with_epoch = publish_maintainer_update('Increase the AUR package epoch')
            lost_epoch = publish('0.11.0')
            self.assertNotEqual(lost_epoch.returncode, 0)
            self.assertIn('newer package epoch', lost_epoch.stderr)
            self.assertEqual(head(), with_epoch)


class Packaging(unittest.TestCase):
    def test_appimage_token_is_only_used_for_github_api_metadata(self):
        asset_url = 'https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage'
        tool = b'fixture AppImage tool'
        metadata = {'target_commitish': 'fixture', 'assets': [{
            'name': 'appimagetool-x86_64.AppImage',
            'digest': f'sha256:{hashlib.sha256(tool).hexdigest()}',
            'browser_download_url': asset_url,
            'id': 42,
            'updated_at': '2026-12-12T00:00:00Z',
        }]}
        for token in ('', 'fixture-token'):
            with self.subTest(authenticated=bool(token)), tempfile.TemporaryDirectory() as work:
                root = Path.cwd()
                try:
                    os.chdir(work)
                    checked = RuntimeError('tool was verified before starting the runtime build')
                    with patch.dict(os.environ, {'LOGILUX_APPIMAGE_GITHUB_TOKEN': token}), \
                         patch('urllib.request.urlopen', side_effect=[
                             io.BytesIO(json.dumps(metadata).encode()), io.BytesIO(tool),
                         ]) as fetch, patch('subprocess.run', side_effect=checked):
                        with self.assertRaisesRegex(RuntimeError, str(checked)):
                            runpy.run_path(str(ROOT / 'scripts/fetch-appimage-tools.py'))
                    api_request = fetch.call_args_list[0].args[0]
                    self.assertEqual(api_request.host, 'api.github.com')
                    self.assertEqual(api_request.get_header('Authorization'),
                                     f'Bearer {token}' if token else None)
                    redirected = HTTPRedirectHandler().redirect_request(
                        api_request, None, 302, 'Found', {}, asset_url,
                    )
                    self.assertFalse(redirected.has_header('Authorization'))
                    self.assertEqual(fetch.call_args_list[1].args[0], asset_url)
                    self.assertEqual(Path('target/appimage-tools/appimagetool').read_bytes(), tool)
                finally:
                    os.chdir(root)

    def test_publisher_matches_live_tag_and_artifacts_to_tested_commit(self):
        source = 'a' * 40
        unrelated = 'b' * 40
        tag_ref = f'refs/tags/v{VERSION}'
        draft_url = 'https://github.com/fixtures/logilux/releases/tag/untagged-fixture'
        published_url = f'https://github.com/fixtures/logilux/releases/tag/v{VERSION}'
        draft = f'123\ttrue\t{draft_url}\t{source}'
        published = f'456\tfalse\t{published_url}\t{source}'
        publish_reply = f'123\tfalse\tv{VERSION}\t{published_url}'
        current = f'{source}\t{tag_ref}\n'
        moved = f'{unrelated}\t{tag_ref}\n'
        annotated = f'{unrelated}\t{tag_ref}\n{source}\t{tag_ref}^{{}}\n'
        payloads = [
            'APPIMAGE_TOOLS.json', 'BUILD_INFO.txt', f'Logilux-{VERSION}-x86_64.AppImage',
            'RELEASE_NOTES.md', f'logilux-{VERSION}-1.x86_64.rpm',
            f'logilux-{VERSION}-linux-x86_64.tar.gz', f'logilux-bin-{VERSION}-aur.tar.gz',
            f'logilux_{VERSION}_amd64.deb',
        ]
        mock = """#!/usr/bin/env python3
import json
import os
from pathlib import Path
import sys

tool = Path(sys.argv[0]).name
arguments = sys.argv[1:]
trace = Path(os.environ['PUBLISH_FIXTURE_TRACE'])
calls = [json.loads(line) for line in trace.read_text().splitlines()]
with trace.open('a') as log:
    print(json.dumps([tool, *arguments]), file=log)
if tool == 'git':
    result = json.loads(os.environ['PUBLISH_FIXTURE_REFS'])[sum(call[0]=='git' for call in calls)]
    if result is None:
        sys.exit(128)
    print(result, end='')
elif tool == 'curl':
    assert arguments[0] == '-q'
    assert arguments[arguments.index('--proto-redir') + 1] == '=https'
    asset = Path(arguments[-1]).name
    expected_url = f"https://github.com/fixtures/logilux/releases/download/v{os.environ['VERSION']}/{asset}"
    assert arguments[-1] == expected_url
    if asset == os.environ['PUBLISH_FIXTURE_MISSING_DOWNLOAD']:
        sys.exit(22)
    contents = Path(asset).read_bytes()
    if asset == os.environ['PUBLISH_FIXTURE_WRONG_DOWNLOAD']:
        contents += b'changed'
    Path(arguments[arguments.index('--output') + 1]).write_bytes(contents)
elif arguments[:3] == ['api', '--paginate', 'repos/fixtures/logilux/releases/123/assets']:
    result = json.loads(os.environ['PUBLISH_FIXTURE_ASSETS'])
    if result is None:
        sys.exit(1)
    print(result)
elif arguments[:3] == ['api', '--paginate', 'repos/fixtures/logilux/releases']:
    index = sum(call[:4] == ['gh', 'api', '--paginate', 'repos/fixtures/logilux/releases'] for call in calls)
    result = json.loads(os.environ['PUBLISH_FIXTURE_RELEASES'])[index]
    if result is None:
        sys.exit(1)
    print(result)
elif arguments[:2] == ['release', 'create']:
    print(os.environ['PUBLISH_FIXTURE_DRAFT_URL'])
elif arguments[:3] == ['api', '--method', 'PATCH']:
    print(os.environ['PUBLISH_FIXTURE_PATCH_REPLY'])
else:
    sys.exit(2)
"""
        lookup = ['lookup']
        create = ['lookup', 'create', 'lookup']
        assets = [*create, 'assets']
        publish = [*assets, 'publish']
        for case, refs, releases, skip_published, expected_gh, error in (
            ('new tag', ['', '', current], ['', draft], False, publish, ''),
            ('existing annotated tag', [annotated] * 3, ['', draft], False, publish, ''),
            ('wrong tag', [moved], [], False, [], 'points to'),
            ('tag moved before publishing', [current, moved], ['', draft], False, assets, 'points to'),
            ('tag disappeared before publishing', [current, ''], ['', draft], False, assets, 'disappeared'),
            ('lookup failed before publishing', [current, None], ['', draft], False, assets, 'Could not read'),
            ('tag mismatch after publishing', ['', '', moved], ['', draft], False, publish, 'could not be verified'),
            ('public release exists', [current], [published], False, lookup, 'already has a release'),
            ('automatic run after stable publication', [current], [published], True, lookup, ''),
            ('only a draft exists', [current], [draft], True, lookup, 'already has a release'),
            ('release listing failed', [current], [None], False, lookup, 'Could not read the GitHub releases'),
            ('public release appears during draft upload', [current], ['', f'{draft}\n{published}'],
             False, create, 'Could not identify the unique draft'),
            ('created draft points elsewhere', [current], ['', draft.replace(source, unrelated)],
             False, create, 'Could not identify the unique draft'),
            ('created draft URL differs', [current], ['', draft.replace(draft_url, draft_url + '-other')],
             False, create, 'Could not identify the unique draft'),
            ('uploaded asset digest differs', [current], ['', draft], False, assets, 'do not match the tested artifact'),
            ('uploaded asset unexpectedly has no digest', [current], ['', draft], False, assets, 'do not match the tested artifact'),
            ('unexpected extra asset', [current], ['', draft], False, assets, 'do not match the tested artifact'),
            ('checksum manifest upload is missing', [current], ['', draft], False, assets, 'do not match the tested artifact'),
            ('asset is pending upload', [current], ['', draft], False, assets, 'do not match the tested artifact'),
            ('asset listing failed', [current], ['', draft], False, assets, 'Could not read the uploaded assets'),
            ('published a different API release', ['', ''], ['', draft], False, publish, 'Could not verify'),
            ('checksum missing entry', [], [], False, [], 'do not match SHA256SUMS'),
            ('wrong build receipt', [], [], False, [], 'built from a different source commit'),
            ('verifying public release', [current, current], [], False, [], ''),
            ('verifying public with missing tag', [''], [], False, [], 'does not point'),
            ('verifying public with moved tag', [current, moved], [], False, [], 'changed during download'),
            ('verifying public with missing asset', [current], [], False, [], 'Could not download public asset'),
            ('verifying public with wrong bytes', [current], [], False, [], 'differs from the tested artifact'),
        ):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as name:
                root = Path(name)
                for tool in ('git', 'gh', 'curl'):
                    (root / tool).write_text(mock)
                    (root / tool).chmod(0o755)
                artifact = root / 'artifact'
                artifact.mkdir()
                receipt_sha = unrelated if case == 'wrong build receipt' else source
                for filename in payloads:
                    contents = f'Commit: {receipt_sha}\n' if filename == 'BUILD_INFO.txt' else filename
                    (artifact / filename).write_text(contents)
                entries = payloads[:-1] if case == 'checksum missing entry' else payloads
                (artifact / 'SHA256SUMS').write_text(''.join(
                    f'{hashlib.sha256((artifact / filename).read_bytes()).hexdigest()}  {filename}\n'
                    for filename in entries
                ))
                uploaded = [
                    f'sha256:{hashlib.sha256((artifact / filename).read_bytes()).hexdigest()}  uploaded  {filename}'
                    for filename in [*payloads, 'SHA256SUMS']
                ]
                if case == 'uploaded asset digest differs':
                    uploaded[0] = f'sha256:{"0" * 64}  uploaded  {payloads[0]}'
                if case == 'uploaded asset unexpectedly has no digest':
                    uploaded[0] = f'  uploaded  {payloads[0]}'
                if case == 'unexpected extra asset':
                    uploaded.append(f'sha256:{"0" * 64}  uploaded  extra.zip')
                if case == 'checksum manifest upload is missing':
                    uploaded.pop()
                if case == 'asset is pending upload':
                    uploaded[0] = uploaded[0].replace('uploaded', 'starter')
                trace = root / 'trace.jsonl'
                trace.touch()
                env = dict(os.environ, PATH=f"{root}:{os.environ['PATH']}", GH_REPO='fixtures/logilux',
                           VERSION=VERSION, SOURCE_SHA=source, PRERELEASE=str(bool(refs and refs[0] == annotated)).lower(),
                           SKIP_PUBLISHED=str(skip_published).lower(), PUBLISH_FIXTURE_TRACE=str(trace),
                           PUBLISH_FIXTURE_REFS=json.dumps(refs), PUBLISH_FIXTURE_RELEASES=json.dumps(releases),
                           PUBLISH_FIXTURE_DRAFT_URL=draft_url,
                           PUBLISH_FIXTURE_MISSING_DOWNLOAD=(payloads[0] if case.endswith('missing asset') else ''),
                           PUBLISH_FIXTURE_WRONG_DOWNLOAD=(payloads[0] if case.endswith('wrong bytes') else ''),
                           PUBLISH_FIXTURE_ASSETS=json.dumps(
                               None if case == 'asset listing failed' else '\n'.join(reversed(uploaded))
                           ),
                           PUBLISH_FIXTURE_PATCH_REPLY=(publish_reply.replace('123', '789', 1)
                                                        if case == 'published a different API release' else publish_reply))
                verify_public = case.startswith('verifying public')
                mode = ['--verify-public'] if verify_public else []
                result = subprocess.run(['bash', ROOT / 'scripts/publish-release.sh', *mode, artifact],
                                        env=env, capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode == 0, not error, result.stderr)
                self.assertIn(error, result.stderr)
                calls = [json.loads(line) for line in trace.read_text().splitlines()]
                gh_calls = [line[1:] for line in calls if line[0] == 'gh']
                observed = [
                    'assets' if call[:3] == ['api', '--paginate', 'repos/fixtures/logilux/releases/123/assets'] else
                    'lookup' if call[:2] == ['api', '--paginate'] else
                    'publish' if call[:3] == ['api', '--method', 'PATCH'] else
                    call[1]
                    for call in gh_calls
                ]
                self.assertEqual(observed, expected_gh)
                downloads = [call[-1].rsplit('/', 1)[-1] for call in calls if call[0] == 'curl']
                if case in ('verifying public release', 'verifying public with moved tag'):
                    self.assertEqual(downloads, ['SHA256SUMS', *payloads])
                elif case in ('verifying public with missing asset', 'verifying public with wrong bytes'):
                    self.assertEqual(downloads, ['SHA256SUMS', payloads[0]])
                else:
                    self.assertEqual(downloads, [])
                if 'create' in expected_gh:
                    create_args = gh_calls[observed.index('create')][2:]
                    self.assertEqual(create_args[:10], [f'v{VERSION}', *payloads, 'SHA256SUMS'])
                    self.assertIn('--draft', create_args)
                    self.assertEqual('--verify-tag' in create_args, bool(refs[0]))
                    self.assertEqual('--prerelease' in create_args, case == 'existing annotated tag')
                    self.assertEqual(create_args[create_args.index('--target') + 1], source)
                if 'publish' in expected_gh:
                    self.assertEqual(gh_calls[-1][:6], [
                        'api', '--method', 'PATCH', 'repos/fixtures/logilux/releases/123', '-F', 'draft=false',
                    ])
                if skip_published and not error:
                    self.assertIn(f'Release v{VERSION} is already published', result.stdout)

    def test_ubuntu_apt_retries_acquisition_without_repeating_installation(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            apt = root / 'apt-get'
            apt.write_text("""#!/usr/bin/env python3
import os
from pathlib import Path
import sys

command = sys.argv[1:]
if os.environ.get('LOGILUX_QA_APT_HOSTED') == '1':
    assert command[:4] == ['-o', 'Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources',
                           '-o', 'Dir::Etc::sourceparts=-']
    command = command[4:]
assert command[:6] == ['-o', 'Acquire::http::Timeout=30', '-o', 'Acquire::https::Timeout=30',
                       '-o', 'Acquire::Retries=2']
command = command[6:]
if command == ['-o', 'APT::Update::Error-Mode=any',
               '-o', 'Acquire::http::No-Cache=true', 'update', '-qq']:
    stage = 'update'
else:
    stage = 'download' if command[0] == '--download-only' else 'install'
    install = command[1:] if stage == 'download' else command
    assert install == ['install', '-y', '--no-install-recommends', '/packages/logilux.deb', 'xvfb']
log = Path(os.environ['LOGILUX_QA_APT_LOG'])
attempt = len(log.read_text().splitlines())
with log.open('a') as report:
    print(stage, file=report)
sys.exit(int(os.environ['LOGILUX_QA_APT_CODES'].split(',')[attempt]))
""")
            delay = root / 'sleep'
            delay.write_text('#!/bin/sh\nexit 0\n')
            sudo = root / 'sudo'
            sudo.write_text('#!/bin/sh\nexec "$@"\n')
            for path in apt, delay, sudo:
                path.chmod(0o755)
            log = root / 'apt.log'
            refresh = ['refresh_ubuntu_package_index']
            install = ['install_ubuntu_packages', '/packages/logilux.deb', 'xvfb']
            for call, codes, expected in (
                (refresh, (0,), ['update']),
                (refresh, (100, 100, 0), ['update'] * 3),
                (refresh, (100, 100, 100), ['update'] * 3),
                (refresh, (127,), ['update']),
                (install, (0, 0), ['download', 'install']),
                (install, (100, 0, 0, 0), ['download', 'update', 'download', 'install']),
                (install, (100, 100, 0, 0, 0), ['download', 'update', 'update', 'download', 'install']),
                (install, (100, 0, 100, 0, 0, 0), ['download', 'update', 'download', 'update', 'download', 'install']),
                (install, (100, 0, 100, 0, 100), ['download', 'update', 'download', 'update', 'download']),
                (install, (100, 127), ['download', 'update']),
                (install, (100, 100, 100, 100), ['download', 'update', 'update', 'update']),
                (install, (127,), ['download']),
                (install, (0, 100), ['download', 'install']),
            ):
                with self.subTest(call=call, codes=codes):
                    log.write_text('')
                    env = dict(os.environ, PATH=f"{root}:{os.environ['PATH']}",
                               LOGILUX_QA_APT_LOG=str(log),
                               LOGILUX_QA_APT_CODES=','.join(map(str, codes)))
                    result = subprocess.run(['bash', '-ec', 'source "$1"; shift; "$@"', 'qa',
                                             ROOT / 'scripts/ubuntu-qa-packages.sh', *call],
                                            env=env, capture_output=True, timeout=10)
                    self.assertEqual(result.returncode, codes[-1], result.stderr)
                    self.assertEqual(log.read_text().splitlines(), expected)
            log.write_text('')
            env.update(LOGILUX_QA_APT_HOSTED='1', LOGILUX_QA_APT_CODES='0,100,0,0,0')
            result = subprocess.run([
                'bash', '-ec',
                'source "$1"; ubuntu_apt_command=(sudo apt-get '
                '-o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources '
                '-o Dir::Etc::sourceparts=-); '
                'refresh_ubuntu_package_index; shift; install_ubuntu_packages "$@"',
                'qa', ROOT / 'scripts/ubuntu-qa-packages.sh', *install[1:],
            ], env=env, capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(log.read_text().splitlines(), ['update', 'download', 'update', 'download', 'install'])

    def test_container_validation_retries_only_missing_image_downloads(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            engine = root / 'engine'
            engine.write_text("""#!/usr/bin/env python3
import os
from pathlib import Path
import sys

case = os.environ['LOGILUX_QA_PULL_CASE']
log = Path(os.environ['LOGILUX_QA_PULL_LOG'])
args = sys.argv[1:]
if args[:2] == ['image', 'inspect']:
    assert sys.stdin.read() == ''
    if args[-1] == 'ubuntu:22.04' and case != 'failed-test':
        attempts = log.read_text().splitlines().count('pull ubuntu:22.04')
        sys.exit(0 if case == 'recover' and attempts == 3 else 1)
elif args[0] == 'pull':
    assert sys.stdin.read() == ''
    with log.open('a') as report:
        print('pull ' + args[1], file=report)
    if case != 'recover' or len(log.read_text().splitlines()) < 3:
        sys.exit(38)
elif args[0] == 'run':
    assert '--pull=never' in args and args[-2:] == ['bash', '-exs']
    script = sys.stdin.read()
    assert '/source/tests/' in script
    extracts_reference = any(line.strip() == 'extract_appimage_reference' for line in script.splitlines())
    assert extracts_reference == (args[-3] != 'ubuntu:26.04'), args
    assert '/packages/Logilux.AppDir' not in script
    if args[-3] == 'ubuntu:26.04':
        assert '--installed-wireplumber-eq-leases' in script
        assert 'microphone_graph_recovery.py /usr/bin/logilux --expect-dsp-readback' in script
    with log.open('a') as report:
        print('run ' + args[-3], file=report)
    if case == 'failed-test':
        sys.exit(42)
else:
    sys.exit(99)
""")
            engine.chmod(0o755)
            delay = root / 'sleep'
            delay.write_text('#!/bin/sh\nexit 0\n')
            delay.chmod(0o755)
            log = root / 'engine.log'
            commands = ['run ubuntu:22.04', 'run ubuntu:24.04', 'run ubuntu:26.04',
                        'run fedora:latest', 'run archlinux:base', 'run ubuntu:24.04']
            pulls = ['pull ubuntu:22.04'] * 3
            for case, status, expected in (
                ('recover', 0, pulls + commands),
                ('failed-pull', 38, pulls),
                ('failed-test', 42, commands[:1]),
            ):
                with self.subTest(case=case):
                    log.write_text('')
                    env = dict(os.environ, CONTAINER_ENGINE=str(engine),
                               PATH=f"{root}:{os.environ['PATH']}",
                               LOGILUX_QA_PULL_CASE=case, LOGILUX_QA_PULL_LOG=str(log))
                    result = subprocess.run([ROOT / 'scripts/validate-packages.sh', root], env=env,
                                            capture_output=True, text=True, timeout=10)
                    self.assertEqual(result.returncode, status, result.stderr)
                    self.assertEqual(log.read_text().splitlines(), expected)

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
            for packaged in (stage, aur_stage):
                system_units = packaged / 'usr/lib/systemd/system'
                for name in release.HIDPP_UNITS:
                    self.assertEqual((system_units / name).read_bytes(), (ROOT / 'packaging' / name).read_bytes())
                self.assertEqual((system_units / 'sockets.target.wants/logilux-hidpp.socket').readlink(),
                                 Path('../logilux-hidpp.socket'))
                self.assertEqual((packaged / 'usr/libexec/logilux-hidpp-claim').readlink(),
                                 Path('../bin/logilux'))
                self.assertEqual((packaged / "usr/share/metainfo" / release.APPSTREAM_FILE).read_bytes(),
                                 (ROOT / "packaging" / release.APPSTREAM_FILE).read_bytes())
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
            self.assertEqual((deb_root / 'usr/libexec/logilux-hidpp-claim').readlink(), Path('../bin/logilux'))
            self.assertEqual((deb_root / 'usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket').readlink(),
                             Path('../logilux-hidpp.socket'))
            self.assertEqual((deb_root / 'usr/lib/ladspa' / release.DSP_MODULE).read_bytes(),
                             (tmp / release.DSP_MODULE).read_bytes())
            self.assertEqual((deb_root / 'usr/share/metainfo' / release.APPSTREAM_FILE).read_bytes(),
                             (ROOT / 'packaging' / release.APPSTREAM_FILE).read_bytes())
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
            self.assertIn('TimeoutStopSec=30', unit)
            appdir = tmp / 'Logilux.AppDir'
            release.stage_appimage(ROOT, stage, appdir)
            meta = appdir / 'usr/share/metainfo' / release.APPSTREAM_FILE
            self.assertEqual(meta.read_bytes(), (ROOT / 'packaging' / meta.name).read_bytes())
            component = ElementTree.parse(meta).getroot()
            self.assertEqual(component.findtext('id'), release.APPSTREAM_ID)
            launchable = component.findtext('launchable[@type="desktop-id"]')
            self.assertEqual(launchable, 'logilux.desktop')
            self.assertEqual((appdir / f'{release.APPSTREAM_ID}.desktop').resolve(),
                             appdir / 'usr/share/applications' / launchable)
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
                meta_source = prefix + 'packaging/' + release.APPSTREAM_FILE
                self.assertEqual(tar.extractfile(meta_source).read(), meta.read_bytes())
            aur = release.aur_recipe(tmp, VERSION, archive)
            self.assertIn(release.sha256(archive), (aur / 'PKGBUILD').read_text())
            self.assertIn(release.sha256(archive), (aur / '.SRCINFO').read_text())
            self.assertIn(f'pkgver = {VERSION}', (aur / '.SRCINFO').read_text())
            self.assertIn('libpulse', (aur / 'PKGBUILD').read_text())


if __name__ == '__main__':
    unittest.main()
