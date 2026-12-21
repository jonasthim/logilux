import json
import os
from pathlib import Path
import subprocess
from macro_uinput_guest import APP, AS_USER, STATE, USER, prepare_user, request, until

prepare_user()
fixture = subprocess.Popen(['/usr/bin/hidpp-assignment-fixture'], stdout=subprocess.PIPE, text=True)
service = None
try:
    def device_node():
        return next((Path('/dev') / node.name for node in Path('/sys/class/hidraw').glob('hidraw*')
                     if 'HID_UNIQ=logilux-pairing-qa' in (node / 'device/uevent').read_text() and
                     (Path('/dev') / node.name).exists()), None)
    path = until(device_node, 'emulated USB receiver')
    os.chown(path, USER, USER)
    os.chmod(path, 0o600)
    def cli(*args):
        result = subprocess.run([APP, *args, '--state-dir', str(STATE)], **AS_USER,
                                capture_output=True, text=True, timeout=12)
        assert result.returncode == 0, (args, result.stderr)
        return result.stdout
    receiver = next(row for row in json.loads(cli('devices')) if row['usb_id'] == '046d:eeee')
    info = json.loads(cli('pairing-receiver', receiver['id']))
    assert info['pairing_slots'] == 3, info
    raw = json.loads(cli('pairing-slot', receiver['id'], '2'))
    assert (raw['wireless_pid'], raw['device_type'], raw['name']) == ('40ab', 2, 'Fixture Mouse'), raw
    service = subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
    until(lambda: (STATE / 'service.sock').exists(), 'pairing inventory daemon socket')
    # A cold daemon must accept the live feature even before its first full read.
    report = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)
    expected = [{'slot': 2, 'wireless_pid': '40ab', 'device_type': 2, 'name': 'Fixture Mouse'},
                {'slot': 5, 'wireless_pid': '4028', 'device_type': 1, 'name': 'Fixture Keys'},
                {'slot': 7, 'wireless_pid': '4029', 'device_type': 1, 'name': 'Sleeping Keys'}]
    actual = report['Ok']['PairingInventory']
    assert actual['slots'] == expected and not actual.get('approval') and not actual.get('removable_slots'), report
    probe = request('ProbeDevice', {'device_id': receiver['id']}, timeout=12)
    entries = probe['Ok']['HidppStates']
    assert [entry['device']['hidpp']['index'] for entry in entries] == [255, 2, 5], probe
    assert entries[0]['state']['pairing_inventory'] == expected, probe
    failed = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)
    assert 'Err' in failed and 'requested slot' in str(failed['Err']), failed
    cli('stop')
    assert service.wait(timeout=5) == 0
    fixture.terminate()
    stdout, _ = fixture.communicate(timeout=3)
    assert stdout.splitlines() == ['SLOT_READ 5 2', 'SLOT_READ 6 2', 'SLOT_READ 7 2',
        'ARRIVAL_REQUEST', 'SLOT_READ 5 2', 'SLOT_READ 6 2', 'SLOT_READ 5 5', 'SLOT_READ 6 5',
        'SLOT_READ 5 7', 'SLOT_READ 6 7',
        'TYPE_READ 255', 'TYPE_READ 2', 'TYPE_READ 5',
        'ARRIVAL_REQUEST', 'SLOT_READ 5 2', 'SLOT_READ 6 2', 'SLOT_READ 5 5', 'SLOT_READ 6 5',
        'SLOT_READ 5 7', 'SLOT_READ 6 7',
        'ARRIVAL_REQUEST', 'SLOT_READ 5 2', 'SLOT_READ 6 2', 'SLOT_READ 5 5', 'SLOT_READ 6 5'], stdout
    print(f'Unprivileged modern receiver capacity, sparse slot CLI, sleeping slot notifications and daemon inventory through kernel hidraw verified on {os.uname().release}')
finally:
    if service is not None and service.poll() is None:
        service.terminate()
        service.wait(timeout=4)
    if fixture.poll() is None:
        fixture.terminate()
        fixture.wait(timeout=3)
