from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import select
import signal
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
        assert all(row.get('hidpp',{}).get('index') != 4 for row in request('Snapshot',timeout=12)['Ok']['Snapshot']['devices'] if row.get('hidpp')), 'removed slot leaked into Gear'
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
            'TYPE_READ 255', 'TYPE_READ 2', 'TYPE_READ 4', 'TYPE_READ 5',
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
        print(f'Unprivileged modern receiver capacity, sparse slot CLI, sleeping-slot retention, removal-notice retirement and one acknowledged removal with stale approval rejection through kernel hidraw verified for 046d:{product} on {os.uname().release}')
    finally:
        if service is not None and service.poll() is None:
            service.terminate()
            service.wait(timeout=4)
        if fixture.poll() is None:
            fixture.terminate()
            fixture.wait(timeout=3)
            print(fixture.stdout.read())

def verify_window(product, wrong=False):
    mode = 'wrong' if wrong else 'window'
    fixture = subprocess.Popen(['/usr/bin/hidpp-assignment-fixture', product, mode], stdout=subprocess.PIPE, text=True)
    service = None
    try:
        def device_node():
            return next((Path('/dev') / node.name for node in Path('/sys/class/hidraw').glob('hidraw*')
                         if f'HID_UNIQ=logilux-pairing-qa-{product}-{mode}' in (node / 'device/uevent').read_text() and
                         (Path('/dev') / node.name).exists()), None)
        path = until(device_node, 'emulated pairing-window receiver')
        os.chown(path,USER,USER); os.chmod(path,0o600)
        def cli(*args):
            response = subprocess.run([APP,*args,'--state-dir',str(STATE)], **AS_USER,capture_output=True,text=True,timeout=12)
            assert response.returncode == 0, response.stderr
            return response.stdout
        receiver = next(row for row in json.loads(cli('devices')) if row['usb_id'] == f'046d:{product}')
        service = subprocess.Popen([APP,'daemon','--state-dir',str(STATE)], **AS_USER)
        until(lambda: (STATE/'service.sock').exists(),'pairing-window daemon socket')
        def inventory():
            return request('PairingInventory', {'device_id':receiver['id'],'connection_epoch':1},timeout=12)['Ok']['PairingInventory']
        dual = product == 'c541'
        original = [{'slot':5,'wireless_pid':'4028','device_type':1,'name':'Fixture Keys'}] if dual else []
        model_id, expected_pid, activation = {
            'c541': ('g502x_lightspeed','409f','power_cycle'),
            'c54d': ('g305_x','40bb','hold_connectivity'),
            'c54f': ('pro_x_3_superstrike_wireless_mouse','40be','power_cycle'),
            'c53a': ('g703','4070','power_cycle'),
            'c53f': ('g305','4074','power_cycle'),
        }[product]
        current = inventory()
        assert current['slots'] == original and current['protocol'] == 'modern', current
        models = {choice['model_id'] for choice in current['pairing_choices']}
        expected_models = {
            'c541': {'g303_wireless','g304x','g305_x','g309','g502x_lightspeed','g502x_plus','g502x_wl',
                     'g705','pro_2_wireless_mouse','pro_x_1_superstrike_wireless_mouse','pro_x_2_compact_wireless_mouse',
                     'pro_x_2_superstrike_wireless_mouse','pro_x_2_wireless_mouse','pro_x_r_wireless_mouse','pro_x_wireless_mouse'},
            'c54d': {'g305_x','pro_2_wireless_mouse','pro_x_2_compact_wireless_mouse','pro_x_2_superstrike_wireless_mouse',
                     'pro_x_2_wireless_mouse','pro_x_r_wireless_mouse'},
            'c54f': {'pro_x_3_superstrike_wireless_mouse'},
            'c53a': {'g309','g502_wireless','g502x_lightspeed','g502x_plus','g502x_wl','g703','g703_hero','g903',
                     'g903_hero','pro_2_wireless_mouse','pro_wireless_mouse','pro_x_1_superstrike_wireless_mouse',
                     'pro_x_2_compact_wireless_mouse','pro_x_2_superstrike_wireless_mouse','pro_x_2_wireless_mouse',
                     'pro_x_r_wireless_mouse','pro_x_wireless_mouse'},
            'c53f': {'g305'},
        }
        assert models==expected_models[product],(product,models)
        choice = next(choice for choice in current['pairing_choices'] if choice['model_id'] == model_id)
        assert choice['method'] == ('dual' if dual else 'standard'), choice
        assert choice['activation'] == activation, choice
        def start(inv, selected=choice):
            return request('PairingStart',{'device_id':receiver['id'],'connection_epoch':1,'approval':inv['approval'],'target':selected},timeout=12)
        def phase(progress):
            return request('PairingStatus',{'job_id':progress['job_id']},timeout=12)['Ok']['PairingProgress']['phase']
        denied = start(current,dict(choice,model_id='unapproved'))
        assert 'Err' in denied,denied
        incompatible = {
            'c54d': ('g502x_lightspeed','G502 X LIGHTSPEED','power_cycle'),
            'c53a': ('g305_x','G305 X SUPERLIGHT','hold_connectivity'),
            'c53f': ('g703','G703','power_cycle'),
        }.get(product)
        if incompatible:
            model, name, action = incompatible
            denied = start(current,dict(choice,model_id=model,name=name,activation=action))
            assert 'Err' in denied,denied
        def pair_command(*target):
            return [APP,'pairing-start',receiver['id'],*target,'--confirm','--state-dir',str(STATE)]

        if product == 'c54d':
            process=subprocess.Popen(pair_command(model_id),**AS_USER,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
            try:
                readable,_,_=select.select([process.stderr],[],[],6)
                assert readable,'CLI did not report the open modern window'
                prompt=process.stderr.readline()
                assert 'Pairing window open for G305 X SUPERLIGHT. Hold the connectivity button.' in prompt,prompt
                assert 'Err' in request('PairingInventory',{'device_id':receiver['id'],'connection_epoch':1}), 'inventory read escaped active window'
                process.send_signal(signal.SIGTERM)
                stdout,stderr=process.communicate(timeout=10)
                assert process.returncode != 0 and 'Pairing cancelled' in stderr and not stdout,(stdout,stderr)
            finally:
                if process.poll() is None:
                    process.terminate(); process.wait(timeout=25)
        else:
            job = start(current)['Ok']['PairingProgress']
            until(lambda:phase(job)=='open','pairing window open',timeout=6)
            assert 'Err' in request('PairingInventory',{'device_id':receiver['id'],'connection_epoch':1}), 'inventory read escaped active window'
            assert 'Ok' in request('PairingCancel',{'job_id':job['job_id']})
            until(lambda:phase(job)=='cancelled','explicit pairing cancellation',timeout=10)
        fresh=inventory(); assert fresh['slots']==original,fresh
        failed=start(fresh)['Ok']['PairingProgress']
        def failure(job):
            state=phase(job)
            return state.get('failed') if isinstance(state,dict) else None
        issue=until(lambda:failure(failed),'lost open acknowledgement cleanup',timeout=10)
        assert 'closing' in issue.lower() and 'acknowledgement unavailable' in issue, issue
        fresh=inventory(); assert fresh['slots']==original,fresh
        def pair_cli(*target):
            return subprocess.run(pair_command(*target), **AS_USER,capture_output=True,text=True,timeout=25)
        if product == 'c54f' and not wrong:
            unspecified=pair_cli()
            assert unspecified.returncode != 0 and model_id in unspecified.stderr and not unspecified.stdout, unspecified
            incompatible=pair_cli('g305')
            assert incompatible.returncode != 0 and model_id in incompatible.stderr and not incompatible.stdout, incompatible
        result=pair_cli(model_id)
        if wrong:
            assert result.returncode != 0 and 'selected device was not verified' in result.stderr and not result.stdout,result
        else:
            assert result.returncode == 0 and 'Selected device observed after pairing' in result.stderr,result
            paired=json.loads(result.stdout)
            assert paired['slot']==2 and paired['wireless_pid']==expected_pid,paired
        final=inventory()
        expected_pid='40ab' if wrong else expected_pid
        assert final['slots']==[{'slot':2,'wireless_pid':expected_pid,'device_type':2,'name':'Fixture Mouse'}]+original,final
        assert 'Err' in start(fresh), 'consumed approval reused'
        if product == 'c54f' and not wrong:
            repeated=pair_cli(model_id)
            assert repeated.returncode!=0 and 'No pairing target is available' in repeated.stderr and not repeated.stdout,repeated
        cli('stop'); assert service.wait(timeout=5)==0
        fixture.terminate(); stdout,_=fixture.communicate(timeout=3)
        lines=stdout.splitlines()
        opens=[line.split() for line in lines if line.startswith('WINDOW_OPEN ')]
        closes=[line.split() for line in lines if line.startswith('WINDOW_CLOSE ')]
        assert len(opens)==3 and [entry[1] for entry in opens]==['1','2','3'],stdout
        assert all(entry[2]==('7' if dual else '1') for entry in opens),stdout
        assert [entry[1] for entry in closes]==['1','2','3'],stdout
        assert 'WINDOW_OPEN_NOTIFICATION 3' in lines,stdout
        if product == 'c53f':
            assert 'PAIRED_SLEEP_NOTICE' in lines, 'newly paired G305 did not exercise the sleep notification'
        assert opens[1][-1]!=closes[1][-1] and opens[1][-1]!=opens[2][-1],stdout
        print(f'Modern {choice["method"]} pairing window: cancellation, lost acknowledgement cleanup, target {"rejection" if wrong else "observation"} and separate command IDs verified on {os.uname().release}')
    finally:
        if service is not None and service.poll() is None:
            service.terminate(); service.wait(timeout=4)
        if fixture.poll() is None:
            fixture.terminate(); fixture.wait(timeout=3); print(fixture.stdout.read())


prepare_user()
with ExitStack() as cleanup:
    listener = start_claim_listener(cleanup)()
    for product in ('eeee', 'c541'):
        verify_receiver(product)
    for product in ('c541','c54d','c54f','c53a','c53f'):
        verify_window(product)
    verify_window('c54f',wrong=True)
    assert listener.poll() is None, 'HID++ claim listener stopped unexpectedly'
