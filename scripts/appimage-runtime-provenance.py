#!/usr/bin/env python3
"""Verify custom runtime inputs and its packed ELF prefix without executing it."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct

UPSTREAM = 'fedfad51acc2860b2916a1eef32ba4a500ff31ef'
KIND = 'logilux-built-runtime'
SOURCE = Path(__file__).resolve().parents[1] / 'packaging/appimage-runtime'
BUILD_KEYS = {'kind', 'upstream', 'version', 'source_inputs', 'builder_image',
              'compiler', 'packages', 'sha256'}
RECORD_KEYS = {'schema_version', 'repository', 'asset', 'kind', 'target', 'digest',
               'runtime_bytes', 'packing_mutations', 'build'}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_build(metadata, source_root):
    require(isinstance(metadata, dict) and set(metadata) == BUILD_KEYS,
            'Unexpected build metadata fields; a custom build has no official asset identity')
    require(metadata['kind'] == KIND, 'Runtime must be labelled as a custom build')
    manifest = json.loads((source_root / 'upstream.json').read_text())
    require(manifest.get('commit') == UPSTREAM and metadata['upstream'] == manifest,
            'Upstream source identity differs from the pinned input')
    for name, entry in manifest['files'].items():
        relative = Path(name)
        require(not relative.is_absolute() and '..' not in relative.parts, 'Invalid source path')
        data = (source_root / 'upstream' / relative).read_bytes()
        require(hashlib.sha256(data).hexdigest() == entry['sha256'], 'Original source hash mismatch: ' + name)
        blob = hashlib.sha1(b'blob ' + str(len(data)).encode() + b'\0' + data).hexdigest()
        require(blob == entry['git_blob_sha'], 'Original Git blob mismatch: ' + name)
    inputs = {}
    for path in sorted(source_root.rglob('*')):
        require(not path.is_symlink(), 'Build inputs must not contain symlinks')
        if path.is_file():
            inputs[str(path.relative_to(source_root))] = hashlib.sha256(path.read_bytes()).hexdigest()
    require(metadata['source_inputs'] == inputs, 'Source, patch or build recipe hash mismatch')
    require(isinstance(metadata['sha256'], str) and re.fullmatch('[0-9a-f]{64}', metadata['sha256']),
            'Invalid runtime build digest')
    require(isinstance(metadata['builder_image'], str)
            and re.fullmatch('sha256:[0-9a-f]{64}', metadata['builder_image']), 'Invalid builder identity')
    require(isinstance(metadata['version'], str) and metadata['version'].startswith(UPSTREAM[:7] + '-logilux'),
            'Invalid custom runtime version')
    require(isinstance(metadata['compiler'], str) and bool(metadata['compiler']), 'Missing compiler identity')
    packages = metadata['packages']
    require(isinstance(packages, dict) and packages
            and all(isinstance(k, str) and isinstance(v, str) and k and v for k, v in packages.items()),
            'Missing dependency versions')


def digest_section(data):
    require(len(data) >= 64 and data[:6] == b'\x7fELF\x02\x01', 'Expected little-endian ELF64 runtime')
    header = struct.unpack_from('<16sHHIQQQIHHHHHH', data)
    require(header[1] == 3 and header[2] == 62, 'Expected x86_64 static PIE runtime')
    offset, entry_size, count, names_index = header[6], header[11], header[12], header[13]
    require(entry_size == 64 and count > 0 and names_index < count
            and offset + count * entry_size <= len(data), 'Invalid runtime section table')
    sections = [struct.unpack_from('<IIQQQQIIQQ', data, offset + index * entry_size)
                for index in range(count)]
    strings = sections[names_index]
    require(strings[4] + strings[5] <= len(data), 'Invalid section-name table')
    names = data[strings[4]:strings[4] + strings[5]]
    found = []
    for section in sections:
        require(section[0] < len(names), 'Invalid section name')
        end = names.find(b'\0', section[0])
        require(end >= 0, 'Unterminated section name')
        if names[section[0]:end] == b'.digest_md5':
            require(section[5] == 16 and section[4] + 16 <= len(data), 'Invalid packing digest section')
            found.append({'section': '.digest_md5', 'offset': section[4], 'size': 16})
    require(len(found) == 1, 'Expected exactly one packing digest section')
    return found


def build_record(runtime, metadata, source_root=SOURCE):
    source_root = Path(source_root)
    validate_build(metadata, source_root)
    data = Path(runtime).read_bytes()
    require(hashlib.sha256(data).hexdigest() == metadata['sha256'], 'Actual runtime differs from its build digest')
    mutations = digest_section(data)
    region = mutations[0]
    require(data[region['offset']:region['offset'] + 16] == bytes(16), 'Raw runtime has a filled packing digest')
    return {'schema_version': 1, 'repository': 'AppImage/type2-runtime',
            'asset': 'logilux-runtime-x86_64', 'kind': KIND, 'target': UPSTREAM,
            'digest': 'sha256:' + metadata['sha256'], 'runtime_bytes': len(data),
            'packing_mutations': mutations, 'build': metadata}


def verify_image(image, record, source_root=SOURCE):
    require(isinstance(record, dict) and set(record) == RECORD_KEYS,
            'Unexpected custom runtime record fields or official asset identity')
    require(record['schema_version'] == 1 and record['kind'] == KIND
            and record['repository'] == 'AppImage/type2-runtime'
            and record['asset'] == 'logilux-runtime-x86_64' and record['target'] == UPSTREAM,
            'Invalid custom runtime record identity')
    validate_build(record['build'], Path(source_root))
    require(record['digest'] == 'sha256:' + record['build']['sha256'], 'Runtime record digest mismatch')
    count = record['runtime_bytes']
    require(type(count) is int and 64 <= count <= Path(image).stat().st_size, 'Invalid embedded runtime length')
    with Path(image).open('rb') as stream:
        prefix = bytearray(stream.read(count))
    mutations = digest_section(prefix)
    require(record['packing_mutations'] == mutations, 'Unexpected packing mutation ranges')
    for region in mutations:
        prefix[region['offset']:region['offset'] + region['size']] = bytes(region['size'])
    require(hashlib.sha256(prefix).hexdigest() == record['build']['sha256'],
            'Embedded runtime differs outside the permitted packing digest field')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runtime', type=Path, required=True)
    parser.add_argument('--metadata', type=Path, required=True)
    parser.add_argument('--source', type=Path, default=SOURCE)
    parser.add_argument('--image', type=Path)
    parser.add_argument('--out', type=Path)
    args = parser.parse_args()
    try:
        record = build_record(args.runtime, json.loads(args.metadata.read_text()), args.source)
        if args.image:
            verify_image(args.image, record, args.source)
    except ValueError as error:
        parser.error(str(error))
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(record, indent=2) + '\n')
    print(json.dumps({'verified': True, 'runtime_sha256': record['build']['sha256'],
                      'embedded_runtime_verified': bool(args.image)}))


if __name__ == '__main__':
    main()
