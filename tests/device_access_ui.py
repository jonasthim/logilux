#!/usr/bin/env python3
"""Administrator cancellation acceptance. Run ONLY as a user in the disposable
package-test container with its inert /usr/bin/pkexec fixture, never on a host."""
import json
import os
from pathlib import Path
assert os.geteuid() != 0, 'Run GUI QA as an ordinary user'
assert Path('/.dockerenv').exists() or Path('/run/.containerenv').exists(), 'Disposable container required'
assert b'LOGILUX_INERT_AUTH_CANCELLATION' in Path('/usr/bin/pkexec').read_bytes(), 'Inert authentication fixture required'
action='Repair device access' if os.environ.get('LOGILUX_DEVICE_POLICY_READY')=='1' else 'Set up device access'
commands=[
 {'action':'route','query':'pro x 2 microphone'},
 {'action':'click_text','text':'Character'},
 {'action':'click_text','text':'Giant'},
 {'action':'assert_text','contains':['unsaved']},
 {'action':'route','query':'settings'},
 {'action':'assert_text','contains':['Device access']},
 {'action':'assert_text','region':[110,215,165,40],'contains':[action]},
 ({'action':'click','x':190,'y':234} if action.startswith('Repair') else {'action':'click_text','text':action}),
 {'action':'assert_text','contains':['cancelled or failed','retry without','restarting Logilux']},
 {'action':'capture','path':'device-setup-cancelled.png'},
 {'action':'route','query':'pro x 2 microphone'},
 {'action':'click_text','text':'Character'},
 {'action':'assert_text','contains':['unsaved','Giant']},
 {'action':'assert_ops','sequence':[],'counts':{'SaveProfile':0,'ApplyDevice':0,'StartMicrophone':0,'RestartMicrophone':0,'Shutdown':0}},
 {'action':'quit'},
]
print(''.join(json.dumps(command)+'\n' for command in commands), end='')
