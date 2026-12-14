#!/usr/bin/env python3
"""Exercise the normal installer with fwupd's test plugin and a private remote."""

from contextlib import ExitStack
import hashlib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import signal
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from xml.etree import ElementTree as XML


TEST_GUID = 'b585990a-003e-5270-89d5-3705a17f9a43'
WORK = Path('/fixture')
APP = Path('/app/logilux')
ROOT_LINKS = ('bin', 'lib', 'lib64')


def run_command(*args, **kwargs):
    try:
        return subprocess.run(args, check=True, capture_output=True, timeout=15, **kwargs)
    except subprocess.CalledProcessError as error:
        detail = error.stderr if isinstance(error.stderr, str) else error.stderr.decode(errors='replace')
        raise AssertionError(f'{args[0]} failed: {detail.strip()}') from error


def until(check, label, timeout=8):
    deadline = time.monotonic() + timeout
    while True:
        value = check()
        if value:
            return value
        if time.monotonic() >= deadline:
            raise AssertionError(f'Timed out waiting for {label}')
        time.sleep(.025)


def start(stack, name, *command):
    output = stack.enter_context((WORK / f'{name}.log').open('w'))
    process = subprocess.Popen(command, stdout=output, stderr=output)

    def stop():
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=8)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()

    stack.callback(stop)
    return process


def stage_certificates():
    keys = WORK / 'temporary-keys'
    keys.mkdir(mode=0o700)
    os.environ['OPENSSL_CONF'] = '/dev/null'
    run_command('openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                '-subj', '/CN=Isolated Logilux Test CA', '-addext', 'basicConstraints=critical,CA:TRUE',
                '-addext', 'keyUsage=critical,keyCertSign,cRLSign', '-keyout', 'ca.key', '-out', 'ca.pem', cwd=keys)
    for name, usage in (('signer', 'codeSigning'), ('server', 'serverAuth')):
        run_command('openssl', 'req', '-new', '-newkey', 'rsa:2048', '-nodes', '-subj', '/CN=localhost',
                    '-keyout', f'{name}.key', '-out', f'{name}.csr', cwd=keys)
        extensions = keys / f'{name}.cnf'
        extensions.write_text('basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n'
                              f'extendedKeyUsage={usage}\nsubjectAltName=DNS:localhost\n')
        run_command('openssl', 'x509', '-req', '-in', f'{name}.csr', '-CA', 'ca.pem', '-CAkey', 'ca.key',
                    '-CAcreateserial', '-days', '1', '-extfile', str(extensions), '-out', f'{name}.pem', cwd=keys)
    for store in ('fwupd', 'fwupd-metadata'):
        destination = WORK / 'etc/pki' / store
        destination.mkdir(parents=True)
        (destination / 'fixture-ca.pem').write_bytes((keys / 'ca.pem').read_bytes())
    os.environ['SSL_CERT_FILE'] = str(keys / 'ca.pem')
    return keys


def stage_remote(stack, keys):
    remote = WORK / 'remote'
    remote.mkdir()
    payload = remote / 'fixture.bin'
    # The test plugin reads the hexadecimal synthetic version as a uint32.
    payload.write_bytes(f'{(1 << 24) | (2 << 16) | 4:#x}\0'.encode())
    payload_hash = hashlib.sha256(payload.read_bytes()).hexdigest()
    metadata = remote / 'fixture.metainfo.xml'
    metadata.write_text(f'''<component type="firmware">
  <id>org.logilux.test.webcam.firmware</id>
  <name>Logilux Test Camera</name>
  <summary>Synthetic firmware fixture</summary>
  <description><p>Tests the local firmware installation workflow.</p></description>
  <provides><firmware type="flashed">{TEST_GUID}</firmware></provides>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>CC0-1.0</project_license>
  <developer_name>Logilux tests</developer_name>
  <custom>
    <value key="LVFS::VersionFormat">triplet</value>
    <value key="LVFS::UpdateProtocol">com.acme.test</value>
  </custom>
  <releases><release version="1.2.4" date="2024-01-21" urgency="medium">
    <checksum type="sha256" filename="fixture.bin" target="content">{payload_hash}</checksum>
    <description><p>A version increment for the synthetic camera.</p></description>
  </release></releases>
</component>''')
    for member in (payload.name, metadata.name):
        run_command('fwupdtool', 'jcat-sign', 'fixture.jcat', member, str(keys / 'signer.pem'),
                    str(keys / 'signer.key'), cwd=remote)
        run_command('fwupdtool', 'jcat-self-sign', 'fixture.jcat', member, 'sha256', cwd=remote)
    cabinet = remote / 'fixture.cab'
    run_command('fwupdtool', 'build-cabinet', cabinet.name, payload.name, metadata.name, 'fixture.jcat', cwd=remote)

    class CabinetHandler(SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=remote, **kwargs)

    server = ThreadingHTTPServer(('127.0.0.1', 0), CabinetHandler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(keys / 'server.pem', keys / 'server.key')
    server.socket = context.wrap_socket(server.socket, server_side=True)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    stack.callback(server.server_close)
    stack.callback(server.shutdown)
    base = f'https://localhost:{server.server_port}'
    component = XML.parse(metadata).getroot()
    release = component.find('releases/release')
    XML.SubElement(release, 'location').text = f'{base}/{cabinet.name}'
    XML.SubElement(release, 'checksum', {'type': 'sha256', 'target': 'container', 'filename': cabinet.name}).text = (
        hashlib.sha256(cabinet.read_bytes()).hexdigest()
    )
    components = XML.Element('components')
    components.append(component)
    offers = remote / 'remote.xml'
    XML.ElementTree(components).write(offers, encoding='utf-8', xml_declaration=True)
    (WORK / 'etc/fwupd/remotes.d/zz-logilux-test.conf').write_text(
        f'[fwupd Remote]\nEnabled=true\nTitle=Isolated test\nMetadataURI=file://{offers}\nFirmwareBaseURI={base}\n'
    )


def stage_usb():
    root = Path('/sys')
    usb = root / 'devices/usb5/5-2'
    interface = usb / '5-2:1.0'
    video = root / 'class/video4linux/video0'
    bus = root / 'bus/usb/devices'
    for path in (interface, video, bus):
        path.mkdir(parents=True)
    for attr, value in {'idVendor': '046d', 'idProduct': '086b', 'busnum': 5, 'devnum': 14}.items():
        (usb / attr).write_text(f'{value}\n')
    (bus / '5-2').symlink_to(usb)
    (video / 'device').symlink_to(interface)


def new_request(state):
    version = run_command(APP, '--version', text=True).stdout.split()[1]
    protocol = 1

    def request(name, data=None):
        operation = {'op': name}
        if data is not None:
            operation['data'] = data
        wire = {'request': operation, 'version': protocol, 'id': 42, 'client_version': version}
        with socket.socket(socket.AF_UNIX) as peer:
            peer.settimeout(8)
            peer.connect(str(state / 'service.sock'))
            peer.sendall(json.dumps(wire).encode() + b'\n')
            return json.loads(peer.makefile().readline())['result']

    protocol = request('ServiceInfo')['Ok']['ServiceInfo']['protocol_version']
    return request


def fwupd_devices():
    result = subprocess.run(['fwupdmgr', 'get-devices', '--json'], capture_output=True, timeout=5)
    if result.returncode == 0:
        return json.loads(result.stdout)['Devices']
    return None


def verify_inner(daemon_path, polkit_path, drop_reply):
    assert os.environ.get('LOGILUX_PRIVATE_FWUPD_TEST') == '1'
    assert not Path('/dev/bus/usb').exists() and not Path('/run/dbus/system_bus_socket').exists()
    assert not Path('/sys/firmware').exists() and not Path('/sys/devices').exists()
    address = 'unix:path=/run/logilux-test-bus'
    os.environ['DBUS_SYSTEM_BUS_ADDRESS'] = address
    os.environ['DBUS_SESSION_BUS_ADDRESS'] = address
    stage_usb()
    with ExitStack() as stack:
        bus = start(stack, 'bus', 'dbus-daemon', '--session', '--nofork', '--address', address)
        until(Path('/run/logilux-test-bus').is_socket, 'isolated message bus')
        stage_remote(stack, stage_certificates())
        start(stack, 'polkit', polkit_path, '--replace', '--no-debug')
        until(lambda: 'true' in run_command('gdbus', 'call', '--session', '--dest', 'org.freedesktop.DBus',
                                           '--object-path', '/org/freedesktop/DBus', '--method',
                                           'org.freedesktop.DBus.NameHasOwner', 'org.freedesktop.PolicyKit1',
                                           text=True).stdout, 'isolated PolicyKit')
        firmware = start(stack, 'fwupd', daemon_path, '--verbose')
        devices = until(fwupd_devices, 'isolated fwupd inventory')
        assert len(devices) == 1 and devices[0]['Plugin'] == 'test', devices
        assert devices[0]['Version'] == '1.2.2', devices
        assert TEST_GUID in devices[0]['Guid']

        state = Path('/tmp/logilux-fwupd-state')
        process = start(stack, 'logilux', APP, 'daemon', '--state-dir', str(state))
        until((state / 'service.sock').is_socket, 'Logilux service socket')
        request = new_request(state)
        connected = json.loads(run_command(APP, 'devices', text=True).stdout)
        assert [row['usb_id'] for row in connected] == ['046d:086b'], connected
        target = connected[0]['id']
        query = {'device_id': target, 'connection_epoch': 1}
        checked = request('FirmwareUpdates', query)['Ok']['FirmwareUpdates']
        assert checked['updates'] == {'state': 'available', 'installed': '1.2.2', 'versions': ['1.2.4']}, checked
        assert checked['approval']['versions'] == ['1.2.4'], checked
        approval = {'device_id': target, 'approval': checked['approval']['token'], 'version': '1.2.4'}
        assert 'Err' in request('InstallFirmware', {**approval, 'approval': str(uuid.uuid4())})
        assert request('InstallFirmware', approval)['Ok']['FirmwareInstall']['phase'] == 'running'
        assert request('ServiceInfo')['Ok']['ServiceInfo']['firmware_install_active'], request('Snapshot')
        assert 'Err' in request('ShutdownIfIdle')
        assert 'Err' in request('Shutdown')
        assert 'Err' in request('InstallFirmware', approval)

        def progress():
            return request('Snapshot')['Ok']['Snapshot']['firmware_install']['phase']

        if drop_reply:
            # Keep the actual simulated update in progress while its client
            # loses the reply. Both processes are inside the private namespace.
            until(lambda: 'install phase now install' in (WORK / 'fwupd.log').read_text(), 'simulated flash')
            firmware.send_signal(signal.SIGSTOP)
            try:
                bus.terminate()
                bus.wait(timeout=5)
                until(lambda: progress() == 'waiting_for_daemon', 'lost-reply progress')
                assert firmware.poll() is None
                assert request('ServiceInfo')['Ok']['ServiceInfo']['firmware_install_active']
                assert 'Err' in request('ShutdownIfIdle')
                assert 'Err' in request('Shutdown')
                assert 'Err' in request('InstallFirmware', approval)
            finally:
                firmware.kill()
                firmware.wait(timeout=5)

            def failure_progress():
                phase = progress()
                return phase if isinstance(phase, dict) else None

            failure = until(failure_progress, 'daemon exit')
            assert 'check the installed version' in failure['failed'].lower(), failure
            assert not request('ServiceInfo')['Ok']['ServiceInfo']['firmware_install_active']
            assert 'Ok' in request('Shutdown') and process.wait(timeout=5) == 0
            print('Logilux retained the install reservation after the reply was lost until the original fwupd daemon exited.')
            return

        def terminal():
            phase = progress()
            return phase if phase != 'running' else None

        assert (phase := until(terminal, 'firmware result', timeout=18)) == 'verified', phase
        assert fwupd_devices()[0]['Version'] == '1.2.4'
        receipt = request('FirmwareUpdates', query)['Ok']['FirmwareUpdates']
        assert receipt['updates'] == {'state': 'no_upgrades', 'installed': '1.2.4'}, receipt
        assert 'Err' in request('InstallFirmware', approval)
        assert 'Ok' in request('Shutdown') and process.wait(timeout=5) == 0
        print('Logilux installed the checked upgrade on the isolated fwupd test device and verified 1.2.4.')


def verify_outer(binary, drop_reply):
    app = binary.parent
    assert binary.name == 'logilux' and (app / 'logilux-audio').is_file(), app
    daemon = next(path for path in ('/usr/lib/fwupd/fwupd', '/usr/libexec/fwupd/fwupd') if Path(path).is_file())
    polkit = next(path for path in ('/usr/lib/polkit-1/polkitd', '/usr/libexec/polkitd', '/usr/libexec/polkit-1/polkitd')
                  if Path(path).is_file())
    with tempfile.TemporaryDirectory(prefix='logilux-real-fwupd-') as name:
        work = Path(name)
        for path in ('etc/fwupd/remotes.d', 'var/lib/fwupd/quirks.d', 'sys'):
            (work / path).mkdir(parents=True)
        private_etc = work / 'etc'
        (private_etc / 'machine-id').write_text(uuid.uuid4().hex + '\n')
        (private_etc / 'os-release').symlink_to('/usr/lib/os-release')
        (private_etc / 'hosts').write_text('127.0.0.1 localhost\n')
        (private_etc / 'passwd').write_text('root:x:0:0:Namespace root:/tmp:/bin/sh\npolkitd:x:0:0:Test polkit:/tmp:/bin/false\n')
        (private_etc / 'group').write_text('root:x:0:\n')
        (private_etc / 'nsswitch.conf').write_text('passwd: files\ngroup: files\nhosts: files\n')
        (private_etc / 'fwupd/fwupd.conf').write_text('[fwupd]\nTestDevices=true\nOnlyTrusted=true\nUpdateMotd=false\n'
                                                   'DisabledPlugins=cpu\n[test]\nWriteDelay=3500\n')
        (work / 'var/lib/fwupd/quirks.d/logilux-test.quirk').write_text(
            f'[{TEST_GUID}]\nGuid = USB\\VID_046D&PID_086B\n'
        )
        command = ['bwrap', '--unshare-all', '--uid', '0', '--gid', '0', '--die-with-parent', '--clearenv',
                   '--setenv', 'PATH', '/usr/bin', '--setenv', 'HOME', '/tmp',
                   '--setenv', 'LOGILUX_PRIVATE_FWUPD_TEST', '1', '--ro-bind', '/usr', '/usr',
                   '--bind', str(work), str(WORK), '--ro-bind', str(private_etc), '/etc',
                   '--bind', str(work / 'sys'), '/sys', '--bind', str(work / 'var'), '/var',
                   '--ro-bind', str(app), str(APP.parent), '--tmpfs', '/tmp', '--tmpfs', '/run',
                   '--dev', '/dev', '--proc', '/proc', '--ro-bind', str(Path(__file__).resolve()), '/verify.py']
        for directory in ROOT_LINKS:
            original = Path('/') / directory
            if original.is_symlink():
                command += ['--symlink', os.readlink(original), str(original)]
            elif original.is_dir():
                command += ['--ro-bind', str(original), str(original)]
        command += ['python3', '/verify.py', '--inside', daemon, polkit]
        if drop_reply:
            command.append('--drop-reply')
        if result := subprocess.run(command, timeout=50).returncode:
            for log in sorted(work.glob('*.log')):
                print(f'Last lines of {log.name}', file=sys.stderr)
                print('\n'.join(log.read_text().splitlines()[-25:]), file=sys.stderr)
            raise SystemExit(result)


if __name__ == '__main__':
    args = sys.argv[1:]
    drop_reply = bool(args and args[-1] == '--drop-reply')
    if drop_reply:
        args.pop()
    if len(args) == 3 and args[0] == '--inside':
        verify_inner(args[1], args[2], drop_reply)
    elif len(args) == 1:
        verify_outer(Path(args[0]).resolve(strict=True), drop_reply)
    else:
        raise SystemExit(f'Usage: {sys.argv[0]} path/to/logilux [--drop-reply]')
