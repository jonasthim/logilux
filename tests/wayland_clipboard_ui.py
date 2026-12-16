#!/usr/bin/env python3
"""Real private Wayland clipboard baseline, no physical user state or input."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def key(*keys):add('key',keys=keys)
add('assert_backend',backend='wayland')
add('route',query='profiles');add('click_text',text='Export saved');add('click_text',text='Copy JSON')
add('assert_clipboard_saved');key('Escape')
add('route',query='profiles');add('click',x=560,y=183);key('Control_L','a')
add('clipboard_set',text='Åäö — voix');key('Control_L','v')
add('click_text',text='Export draft copy');add('click_text',text='Copy JSON')
add('assert_clipboard_profile',name='Åäö — voix recovery')
add('capture',path='wayland-draft-1280.png');add('resize',width=940,height=640);add('capture',path='wayland-draft-940.png');key('Escape');add('resize',width=1280,height=800)
add('route',query='settings diagnostics');add('click_text',text='Share diagnostics')
add('click_text',text='Copy report',region=[275,705,110,45]);add('assert_clipboard_report',absent=['Åäö — voix','Desktop'])
add('capture',path='wayland-report-1280.png');add('resize',width=940,height=640);add('capture',path='wayland-report-940.png');key('Escape')
add('resize',width=1280,height=800);add('route',query='profiles');add('click_text',text='Discard')
add('clipboard_profile',name='Åäö — imported',character='robot')
add('click_text',text='Import');add('click',x=450,y=350);key('Control_L','v')
add('capture',path='wayland-import-1280.png');add('resize',width=940,height=640);add('capture',path='wayland-import-940.png')
add('resize',width=1180,height=740);add('capture',path='wayland-import-restored.png')
add('assert_text',contains=['Existing IDs will not be overwritten'])
# Automatic device reads can keep the import button disabled briefly.
add('click_text',text='Import profile',accent=True,timeout_seconds=5)
add('assert_text',contains=['Profiles'],absent=['Existing IDs will not be overwritten'])
add('assert_profiles',names=['Desktop','Åäö — imported'])
add('assert_ops',sequence=['ExportProfile','ImportProfile'],counts={'ExportProfile':1,'ImportProfile':1,'SaveProfile':0,'ApplyDevice':0,'RunMacro':0,'StartMicrophone':0,'RestartMicrophone':0})
add('quit')
out=Path('target/wayland-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
