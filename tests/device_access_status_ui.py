#!/usr/bin/env python3
"""Read-only missing-policy onboarding; never opens authentication."""
import json
from pathlib import Path
commands=[
 {'action':'assert_text','contains':['Device access','Connect your gear','Gear updates automatically'],'absent':['then refresh']},
 {'action':'assert_text','region':[470,165,170,45],'contains':['Set up device access']},
 {'action':'capture','path':'device-access-gear.png'},
 {'action':'route','query':'settings'},
 {'action':'assert_text','contains':['Device access','Set up device access','administrator']},
 {'action':'click_text','text':'Check setup'},
 {'action':'resize','width':940,'height':640},
 {'action':'assert_text','contains':['Device access','Set up device access']},
 {'action':'capture','path':'device-access-settings-940.png'},
 {'action':'assert_ops','sequence':[],'counts':{'SaveProfile':0,'ApplyDevice':0,'StartMicrophone':0,'Shutdown':0}},
 {'action':'quit'},
]
out=Path('target/device-access-status-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(command)+'\n' for command in commands))
print(len(commands),'commands')
