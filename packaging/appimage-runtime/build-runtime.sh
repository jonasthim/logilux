#!/bin/sh
# Runs only in the private builder, with exact inputs read-only and output writable.
set -eu
test -f /.dockerenv || test -f /run/.containerenv
build_root=$(mktemp -d /tmp/logilux-runtime-build.XXXXXXXXXX)
trap 'rm -rf -- "$build_root"' EXIT HUP INT TERM
cp -R /source/. "$build_root/inputs"
inputs=$build_root/inputs
python3 - "$inputs" <<'PY'
import hashlib,json,sys
from pathlib import Path
root=Path(sys.argv[1]); manifest=json.loads((root/'upstream.json').read_text())
assert manifest['commit']=='fedfad51acc2860b2916a1eef32ba4a500ff31ef'
for name,entry in manifest['files'].items():
    data=(root/'upstream'/name).read_bytes()
    assert hashlib.sha256(data).hexdigest()==entry['sha256'],name
    assert hashlib.sha1(b'blob '+str(len(data)).encode()+b'\0'+data).hexdigest()==entry['git_blob_sha'],name
PY
cp -R "$inputs/upstream/src/runtime" "$build_root/runtime"
cd "$build_root/runtime"
patch --batch -p1 < "$inputs/runtime.patch"
make -j2 GIT_COMMIT=fedfad5-logilux1 runtime
strip --strip-debug --strip-unneeded runtime
printf 'AI\002' | dd of=runtime bs=1 count=3 seek=8 conv=notrunc 2>/dev/null
chmod 755 runtime
./runtime --appimage-version
cp runtime /out/runtime
python3 - "$inputs" <<'PY'
import hashlib,json,os,subprocess,sys
from pathlib import Path
inputs=Path(sys.argv[1]);manifest=json.loads((inputs/'upstream.json').read_text())
hashes={str(p.relative_to(inputs)):hashlib.sha256(p.read_bytes()).hexdigest()
        for p in sorted(inputs.rglob('*')) if p.is_file()}
packages={}
for paragraph in Path('/lib/apk/db/installed').read_text().split('\n\n'):
    fields=dict(line.split(':',1) for line in paragraph.splitlines() if ':' in line)
    if 'P' in fields and 'V' in fields:packages[fields['P']]=fields['V']
data={'kind':'logilux-built-runtime','upstream':manifest,'version':'fedfad5-logilux1',
      'source_inputs':hashes,'builder_image':os.environ['LOGILUX_RUNTIME_BUILDER_IMAGE_ID'],
      'compiler':subprocess.check_output(['clang','--version'],text=True).splitlines()[0],
      'packages':dict(sorted(packages.items())),
      'sha256':hashlib.sha256(Path('/out/runtime').read_bytes()).hexdigest()}
Path('/out/runtime-build.json').write_text(json.dumps(data,indent=2)+'\n')
PY
