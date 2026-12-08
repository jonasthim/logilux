#!/usr/bin/env python3
"""Real private Wayland clipboard baseline, no physical user state or input."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def key(*keys):add('key',keys=keys)
add('assert_backend',backend='wayland')
add('route',query='profiles');add('click',x=560,y=183);key('Control_L','a');add('text',text='Wayland copy')
add('click_text',text='Export draft copy');add('click_text',text='Copy JSON')
add('assert_clipboard_profile',name='Wayland copy recovery');key('Escape')
add('route',query='settings diagnostics');add('click_text',text='Share diagnostics')
add('click_text',text='Copy report');add('assert_clipboard_report',absent=['Wayland copy','Desktop'])
add('capture',path='wayland-report-1280.png');add('resize',width=940,height=640);add('capture',path='wayland-report-940.png');key('Escape')
add('assert_ops',sequence=[],counts={'SaveProfile':0,'ApplyDevice':0,'RunMacro':0,'StartMicrophone':0,'RestartMicrophone':0})
add('quit')
out=Path('target/wayland-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
