import json
import os
from pathlib import Path
import shutil
import select
import signal
import time
import uuid
import subprocess
from contextlib import contextmanager

from macro_uinput_guest import APP, AS_USER, STATE, USER, prepare_user, request, until

@contextmanager
def receiver_session(product, mode=None, start_service=True):
    command = ['/usr/bin/hidpp-assignment-fixture'] + ([mode] if mode else [])
    fixture = subprocess.Popen(command, stdout=subprocess.PIPE, text=True)
    bound = False
    service = None
    try:
        def device_node():
            return next((node for node in Path('/sys/class/hidraw').glob('hidraw*')
                         if 'HID_UNIQ=logilux-pairing-qa' in (node / 'device/uevent').read_text()
                         and (Path('/dev') / node.name).exists()), None)

        physical = until(device_node, 'emulated USB receiver')
        node = Path('/dev') / physical.name
        os.chown(node, USER, USER)
        os.chmod(node, 0o600)

        mock = Path('/tmp/pairing-sysfs') / (mode or 'remove')
        usb = mock / 'devices/pci0000:00/usb1/1-2'
        interface = usb / '1-2:1.2'
        endpoint = interface / f'0003:046D:{product.upper()}.0001'
        endpoint.mkdir(parents=True)
        (usb / 'idVendor').write_text('046d\n')
        (usb / 'idProduct').write_text(product+'\n')
        number = interface / 'bInterfaceNumber'
        number.write_text('02\n')
        for name in ('uevent', 'report_descriptor'):
            shutil.copyfile(physical / 'device' / name, endpoint / name)
        raw = mock / 'class/hidraw' / physical.name
        raw.mkdir(parents=True)
        (raw / 'device').symlink_to('/sys/' + str(endpoint.relative_to(mock)))
        subprocess.run(['/usr/bin/mount', '--bind', mock, '/sys'], check=True)
        bound = True

        def cli(*args):
            return subprocess.run([APP, *args, '--state-dir', str(STATE)], **AS_USER,
                                  capture_output=True, text=True, timeout=24)

        devices = cli('devices')
        assert devices.returncode == 0, devices.stderr
        receiver = next(row for row in json.loads(devices.stdout) if row['usb_id'] == '046d:'+product)
        if start_service:
            service = subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
            until(lambda: (STATE / 'service.sock').exists(), 'pairing daemon socket')
        receiver_id = receiver['id']
        args = {'device_id':receiver_id,'connection_epoch':11}

        yield fixture, service, args
    finally:
        if service is not None and service.poll() is None:
            service.terminate()
            service.wait(timeout=4)
        elif not start_service and (STATE / 'service.sock').exists():
            request('Shutdown')
            until(lambda: not (STATE / 'service.sock').exists(), 'CLI-launched daemon stopped')
        if bound:
            subprocess.run(['/usr/bin/umount', '/sys'], check=True)
        if fixture.poll() is None:
            fixture.terminate()
            fixture.wait(timeout=3)

def verify_removal():
    with receiver_session('c539') as (fixture, service, args):
        receiver_id = args['device_id']
        def inventory():
            return request('PairingInventory', args)['Ok']['PairingInventory']

        def remove(approval, slot=2):
            return request('PairingRemove', {**args, 'approval':approval, 'slot':slot})

        def output(job):
            return request('PairingStatus', {'job_id':job['job_id']})['Ok']['PairingProgress']['phase']

        mouse = {'slot':2,'wireless_pid':'40ab','device_type':2,'name':'Mouse'}
        keyboard = {'slot':7,'wireless_pid':'4028','device_type':1,'name':'Keyboard'}
        initial = inventory()
        assert initial['protocol'] == 'legacy' and initial['slots'] == [mouse,keyboard] and initial['removable_slots'] == [2], initial
        assert 'Err' in remove(initial['approval'], slot=7)
        assert 'Err' in remove(str(uuid.uuid4()))
        started = remove(initial['approval'])['Ok']['PairingProgress']
        assert started['phase'] == 'removing'
        failed = until(lambda: result if isinstance(result := output(started), dict) else None,
                       'serial replacement rejected')
        assert 'selected pairing changed' in failed['failed'].lower(), failed
        assert fixture.poll() is None
        assert 'Err' in remove(initial['approval'])
        fresh = inventory()
        assert fresh['protocol'] == 'legacy' and fresh['approval'] != initial['approval'] and fresh['slots'] == [mouse,keyboard], fresh
        started = remove(fresh['approval'])['Ok']['PairingProgress']
        assert started['phase'] == 'removing'
        removed = until(lambda: result if isinstance(result := output(started), dict) else None,
                        'verified removal')
        assert removed == {'removed':{'slot':2,'remaining':[keyboard]}}, removed
        assert 'Err' in remove(fresh['approval'])
        assert inventory() == {'device_id':receiver_id,'protocol':'legacy','slots':[keyboard]}
        assert 'Ok' in request('Shutdown') and service.wait(timeout=5) == 0
        assert fixture.poll() is None
        fixture.terminate()
        stdout, _ = fixture.communicate(timeout=3)
        assert stdout.splitlines() == ['HIDPP2_REJECT', 'HIDPP2_REJECT', 'REMOVE 02', 'HIDPP2_REJECT'], stdout
        print(f'Daemon verified legacy fallback after HID++2 rejection, rejected stale identity, sent one removal, and read slot 7 on {os.uname().release}')

def verify_selected_pairing(mode):
    with receiver_session('c53f', mode, start_service=mode!='pair') as (fixture, service, args):
        def inventory():
            return request('PairingInventory', args)['Ok']['PairingInventory']

        def start(approval, target=None):
            payload = {**args, 'approval':approval}
            if target is not None:
                payload['target'] = target
            return request('PairingStart', payload)

        def pair_cli(*target):
            return [APP,'pairing-start',args['device_id'],*target,'--confirm','--state-dir',str(STATE)]

        if mode=='pair':
            assert not (STATE / 'service.sock').exists(), 'cold CLI case has a preexisting daemon'
        missing=subprocess.run(pair_cli(),**AS_USER,capture_output=True,text=True,timeout=12)
        assert missing.returncode != 0 and 'g305 (G305)' in missing.stderr and not missing.stdout,missing
        if mode=='pair':
            assert (STATE / 'service.sock').exists(), 'CLI did not launch its service'
        initial = inventory()
        assert initial['protocol']=='legacy' and initial['slots']==[],initial
        choice = {'model_id':'g305','name':'G305','activation':'power_cycle','method':'standard'}
        assert initial['pairing_choices']==[choice],initial
        assert 'Err' in start(initial['approval']), 'known target approval allowed an unspecified model'
        incompatible = dict(choice,model_id='g703',name='G703')
        assert 'Err' in start(initial['approval'], incompatible), 'incompatible receiver approval accepted'
        denied=subprocess.run(pair_cli('g703'),**AS_USER,capture_output=True,text=True,timeout=12)
        assert denied.returncode != 0 and 'g305 (G305)' in denied.stderr and not denied.stdout,denied
        process=subprocess.Popen(pair_cli('g305'),**AS_USER,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        try:
            readable,_,_=select.select([process.stderr],[],[],6)
            assert readable,'CLI did not report the open legacy window'
            prompt=process.stderr.readline()
            assert 'Pairing window open for G305. Turn the device off, then on.' in prompt,prompt
            process.send_signal(signal.SIGINT)
            stdout,stderr=process.communicate(timeout=10)
            assert process.returncode != 0 and 'Pairing cancelled' in stderr and not stdout,(stdout,stderr)
        finally:
            if process.poll() is None:
                process.terminate(); process.wait(timeout=20)
        fresh=inventory()
        assert fresh['slots']==[] and fresh['pairing_choices']==[choice] and fresh['approval']!=initial['approval'],fresh
        assert 'Err' in start(initial['approval'],choice)
        result=subprocess.run(pair_cli('g305'),**AS_USER,capture_output=True,text=True,timeout=20)
        expected={'slot':2,'wireless_pid':'4074' if mode=='pair' else '4070','device_type':2,'name':'G305' if mode=='pair' else 'G703'}
        if mode=='pair':
            assert result.returncode==0 and json.loads(result.stdout)==expected,result
        else:
            assert result.returncode!=0 and 'saved a different device' in result.stderr and not result.stdout,result
        final=inventory()
        assert final['slots']==[expected] and not final.get('pairing_choices'),final
        assert 'Err' in start(fresh['approval'],choice)
        repeated=subprocess.run(pair_cli('g305'),**AS_USER,capture_output=True,text=True,timeout=12)
        assert repeated.returncode!=0 and 'requires an empty receiver' in repeated.stderr and not repeated.stdout,repeated
        assert 'Ok' in request('Shutdown')
        if service is not None:
            assert service.wait(timeout=5)==0
        else:
            until(lambda: not (STATE / 'service.sock').exists(), 'CLI-launched daemon stopped')
        assert fixture.poll() is None
        fixture.terminate()
        stdout,_=fixture.communicate(timeout=3)
        writes=[line for line in stdout.splitlines() if line.startswith('PAIR_')]
        assert writes==['PAIR_OPEN 1','PAIR_CLOSE 1','PAIR_OPEN 2','PAIR_CLOSE 2'],stdout
        print(f'Legacy CLI selected pairing: SIGINT cancellation, exact target approval and {"matching device" if mode=="pair" else "wrong-device failure"} verified on {os.uname().release}')

prepare_user()
verify_removal()
verify_selected_pairing('pair')
verify_selected_pairing('wrong')
