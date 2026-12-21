from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
from hidpp_claim_listener import start_claim_listener
from macro_uinput_guest import APP, AS_USER, STATE, USER, prepare_user, request, until


def verify_receiver(product):
    fixture = subprocess.Popen(['/usr/bin/hidpp-assignment-fixture', product], stdout=subprocess.PIPE, text=True)
    service = None
    try:
        def device_node():
            return next((Path('/dev') / node.name for node in Path('/sys/class/hidraw').glob('hidraw*')
                         if f'HID_UNIQ=logilux-pairing-qa-{product}' in (node / 'device/uevent').read_text() and
                         (Path('/dev') / node.name).exists()), None)
        path = until(device_node, 'emulated USB receiver')
        os.chown(path, USER, USER)
        os.chmod(path, 0o600)
        def cli(*args):
            result = subprocess.run([APP, *args, '--state-dir', str(STATE)], **AS_USER,
                                    capture_output=True, text=True, timeout=12)
            assert result.returncode == 0, (args, result.stderr)
            return result.stdout
        receiver = next(row for row in json.loads(cli('devices')) if row['usb_id'] == f'046d:{product}')
        info = json.loads(cli('pairing-receiver', receiver['id']))
        assert info['pairing_slots'] == 3, info
        raw = json.loads(cli('pairing-slot', receiver['id'], '2'))
        assert (raw['wireless_pid'], raw['device_type'], raw['name']) == ('40ab', 2, 'Fixture Mouse'), raw
        unsupported = subprocess.run([APP, 'pairing-start', receiver['id'], '--confirm', '--state-dir', str(STATE)], **AS_USER, capture_output=True, text=True, timeout=12)
        assert unsupported.returncode != 0 and 'uses modern LIGHTSPEED pairing' in unsupported.stderr, unsupported
        service = subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: (STATE / 'service.sock').exists(), 'pairing inventory daemon socket')
        # A cold daemon must accept the live feature even before its first full read.
        report = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)
        expected = [{'slot': 2, 'wireless_pid': '40ab', 'device_type': 2, 'name': 'Fixture Mouse'},
                    {'slot': 5, 'wireless_pid': '4028', 'device_type': 1, 'name': 'Fixture Keys'},
                    {'slot': 7, 'wireless_pid': '4029', 'device_type': 1, 'name': 'Sleeping Keys' if product == 'c541' else 'Extended Keys'}]
        actual = report['Ok']['PairingInventory']
        assert actual['protocol'] == 'modern' and actual['slots'] == expected and actual['approval'] and actual['removable_slots'] == [2, 5, 7], report
        if product == 'c541':
            # This is still a cold daemon: the first explicit inventory was the positive evidence.
            failure = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)
            assert 'Err' in failure and 'HID++ feature 00' in str(failure['Err']), failure
        probe = request('ProbeDevice', {'device_id': receiver['id']}, timeout=12)
        entries = probe['Ok']['HidppStates']
        assert [entry['device']['hidpp']['index'] for entry in entries] == ([255, 2, 5] if product == 'c541' else [255, 2, 5, 7]), probe
        assert entries[0]['state']['pairing_inventory'] == expected, probe
        if product != 'c541':
            child = entries[-1]['device']
            assert child['id'] == f"{receiver['id']}:hidpp:7:01020307040506070809", child
            assert child['name'] == 'Extended Keys · receiver slot 7' and child['kind'] == 'KEYBOARD' and not child['model_id'], child
            assert any(row['id'] == child['id'] for row in request('Snapshot', timeout=12)['Ok']['Snapshot']['devices'])
            live_reply = request('ProbeDevice', {'device_id': child['id']}, timeout=12)
            assert 'Ok' in live_reply, live_reply
            live = live_reply['Ok']['HidppStates']
            assert len(live) == 1 and live[0]['device']['id'] == child['id'], live
            changed = request('ProbeDevice', {'device_id': child['id']}, timeout=12)
            assert 'Err' in changed and 'Receiver slot/device changed' in str(changed['Err']), changed
        failed = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)
        assert 'Err' in failed and 'requested slot' in str(failed['Err']), failed
        change = {'device_id': receiver['id'], 'connection_epoch': 1, 'approval': actual['approval'], 'slot': 2}
        rejected = request('PairingRemove', change, timeout=12)
        assert 'Err' in rejected, rejected
        fresh = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)['Ok']['PairingInventory']
        assert fresh['protocol'] == 'modern' and fresh['slots'] == expected and fresh['removable_slots'] == [2, 5, 7], fresh
        # A lost removal reply can outlive the daemon. A second attempt receives
        # only the first command's delayed matching-slot reply, and must fail too.
        for attempt in range(2):
            change['approval'] = fresh['approval']
            progress = request('PairingRemove', change, timeout=12)['Ok']['PairingProgress']
            def failed_removal():
                phase = request('PairingStatus', {'job_id': progress['job_id']}, timeout=12)['Ok']['PairingProgress']['phase']
                if isinstance(phase, dict):
                    assert 'removal_acknowledged' not in phase, ('stale removal acknowledged', phase)
                    return phase.get('failed')
            failure = until(failed_removal, 'unconfirmed removal', timeout=12)
            assert 'acknowledgement unavailable' in failure, failure
            if attempt == 0:
                cli('stop')
                assert service.wait(timeout=5) == 0
                service = subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
                until(lambda: (STATE / 'service.sock').exists(), 'replacement pairing daemon socket')
            fresh = request('PairingInventory', {'device_id': receiver['id'], 'connection_epoch': 1}, timeout=12)['Ok']['PairingInventory']
            assert fresh['slots'] == expected and fresh['removable_slots'] == [2, 5, 7], fresh
        change['approval'] = fresh['approval']
        progress = request('PairingRemove', change, timeout=12)['Ok']['PairingProgress']
        def acknowledgement():
            response = request('PairingStatus', {'job_id': progress['job_id']}, timeout=12)['Ok']['PairingProgress']
            return response['phase'].get('removal_acknowledged') if isinstance(response['phase'], dict) else None
        result = until(acknowledgement, 'removal acknowledgement', timeout=12)
        assert result == {'slot': 2, 'observed': expected[1:], 'status': 'The receiver rejected the follow-up slot read.'}, result
        denied = request('PairingRemove', change, timeout=12)
        assert 'Err' in denied, denied
        cli('stop')
        assert service.wait(timeout=5) == 0
        fixture.terminate()
        stdout, _ = fixture.communicate(timeout=3)
        summaries = [f'SLOT_READ {function} {slot}' for slot in (2, 5, 7) for function in (5, 6)]
        identities = [f'SLOT_READ {function} {slot}' for slot in (2, 5, 7) for function in (5, 6, 7)]
        removal_ids = [line.split()[-1] for line in stdout.splitlines() if line.startswith('REMOVE 2 ')]
        assert len(removal_ids) == 3 and len(set(removal_ids)) == 3, removal_ids
        assert stdout.splitlines() == [
            *identities[:3],
            'ARRIVAL_REQUEST', *summaries, *identities,
            *(['FEATURE_REJECT'] if product == 'c541' else []),
            'TYPE_READ 255', 'TYPE_READ 2', 'TYPE_READ 5',
            'ARRIVAL_REQUEST', *summaries,
            *(['TYPE_READ 7', 'TYPE_READ 7', 'IDENTITY_CHANGED 7'] if product != 'c541' else []),
            'ARRIVAL_REQUEST', *summaries[:4],
            'ARRIVAL_REQUEST', *summaries, *identities,
            *identities[:3], f'REMOVE 2 {removal_ids[0]}',
            'ARRIVAL_REQUEST', *summaries, *identities,
            *identities[:3], f'REMOVE 2 {removal_ids[1]}',
            'ARRIVAL_REQUEST', *summaries, *identities,
            *identities[:3], f'REMOVE 2 {removal_ids[2]}', 'SLOT_READ 6 2',
            'ARRIVAL_REQUEST', *summaries[2:],
        ], stdout
        print(f'Unprivileged modern receiver capacity, sparse slot CLI, announced slot read and one acknowledged removal with stale approval rejection through kernel hidraw verified for 046d:{product} on {os.uname().release}')
    finally:
        if service is not None and service.poll() is None:
            service.terminate()
            service.wait(timeout=4)
        if fixture.poll() is None:
            fixture.terminate()
            fixture.wait(timeout=3)
            print(fixture.stdout.read())

prepare_user()
with ExitStack() as cleanup:
    listener = start_claim_listener(cleanup)()
    for product in ('eeee', 'c541'):
        verify_receiver(product)
    assert listener.poll() is None, 'HID++ claim listener stopped unexpectedly'
