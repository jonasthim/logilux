#!/usr/bin/env python3
"""Native save-integrity checks; synthetic macro data, no input playback."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def key(*keys):add('key',keys=keys)
def name(value):
    add('click',x=600,y=183);key('Control_L','a');add('text',text=value)
def counts(n):
    add('assert_ops',sequence=[],counts={'SaveMacro':n,'SaveProfile':0,'ApplyDevice':0,'RunMacro':0,'StartMicrophone':0})
add('route',query='push to mute');key('Control_L','s');key('Control_L','s');counts(0)
add('click',x=185,y=78);name('Shortcut demo');add('click_text',text='+ Press and release')
add('hold',ops=['SaveMacro']);add('click',x=910,y=764);add('click',x=815,y=764);name('Newer work')
key('Control_L','s');key('Control_L','s');add('release')
add('assert_macros',names=['Push to mute','Shortcut demo'],saved={'name':'Shortcut demo','revision':1,'steps':[{'KeyDown':57},{'Delay':50},{'KeyUp':57}]})
add('assert_text',contains=['Newer work','Unsaved macro edits']);counts(1)
key('Control_L','s');key('Control_L','s');counts(2)
add('assert_macros',names=['Push to mute','Newer work'],saved={'name':'Newer work','revision':2})
name('Failed macro');add('fail',ops=['SaveMacro']);key('Control_L','s')
add('assert_text',contains=['Failed macro','Unsaved macro edits','permission denied']);counts(3)
add('assert_macros',names=['Push to mute','Newer work'])
key('Control_L','k');key('Control_L','s');key('Escape');counts(3)
add('click_text',text='Delete');key('Control_L','s');key('Escape');counts(3)
add('fail',ops=[]);add('click',x=910,y=764);counts(4)
add('assert_macros',names=['Push to mute','Failed macro'],saved={'name':'Failed macro','revision':3})
add('capture',path='macro-saved-1280.png');add('resize',width=940,height=640);key('Control_L','s');counts(4)
add('capture',path='macro-saved-940.png');add('resize',width=1280,height=800)
add('route',query='profiles');key('Control_L','s');key('Control_L','s');counts(4)
add('quit')
out=Path('target/save-integrity-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
