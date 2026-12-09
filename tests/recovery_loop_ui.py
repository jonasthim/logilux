#!/usr/bin/env python3
"""Three-cycle native recovery/report acceptance; private fixture only."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def key(*keys):add('key',keys=keys)
add('route',query='profiles');add('click',x=560,y=183);key('Control_L','a');add('text',text='Recovery demo')
add('click_text',text='Export draft copy');add('assert_text',contains=['Export draft copy','Recovery demo recovery'])
key('Control_L','s');add('assert_ops',sequence=[],counts={'SaveProfile':0,'ExportProfile':0,'ApplyDevice':0})
add('click_text',text='Copy JSON');add('assert_clipboard_profile',name='Recovery demo recovery');add('capture',path='draft-export-1280.png')
add('resize',width=940,height=640);add('capture',path='draft-export-940.png');key('Escape');add('resize',width=1280,height=800)
add('fail',ops=['SaveProfile']);add('click_text',text='Save edited copy');add('assert_profiles',names=['Desktop'])
add('assert_text',contains=['Recovery demo','permission denied']);add('fail',ops=[]);add('click_text',text='Save edited copy')
add('assert_profiles',names=['Desktop','Recovery demo copy']);add('assert_text',contains=['Saved to Recovery demo copy'])
add('capture',path='saved-copy.png');add('assert_ops',sequence=['SaveProfile','SaveProfile'],counts={'SaveProfile':2,'SelectProfile':0,'ApplyDevice':0})
add('route',query='settings diagnostics');add('click_text',text='Share diagnostics')
add('assert_text',contains=['Share diagnostics','Logilux']);add('assert_text',region=[275,705,110,45],contains=['Copy report']);key('Control_L','s');key('Control_L','k')
add('assert_ops',sequence=[],counts={'SaveProfile':2,'ApplyDevice':0,'SelectProfile':0})
add('click_text',text='Copy report',region=[275,705,110,45]);add('assert_clipboard_report',absent=['Recovery demo','Desktop'])
add('capture',path='diagnostics-1280.png');add('resize',width=940,height=640);add('capture',path='diagnostics-940.png');key('Escape')
add('assert_text',contains=['Settings'],absent=['Copy report'])
add('assert_ops',sequence=[],counts={'SaveProfile':2,'ApplyDevice':0,'SelectProfile':0,'StartMicrophone':0})
add('quit')
out=Path('target/recovery-loop-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
