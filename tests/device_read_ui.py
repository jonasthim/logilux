#!/usr/bin/env python3
"""Synthetic camera empty/failure/reconnect recovery; no hardware writes/capture."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def both(name):
 add('capture',path=name+'-1280.png');add('resize',width=940,height=640)
 add('capture',path=name+'-940.png');add('resize',width=1280,height=800)
def read(retry=False):add('click_text',text='Retry camera read' if retry else 'Refresh controls',expect_read='CameraControls')
add('route',query='streamcam image');read()
add('assert_text',contains=['17 controls read','Hardware read verified','Brightness'])
camera_metadata=json.loads(Path(__file__).with_name('fixtures').joinpath('ui-camera.json').read_text())
unreadable=dict(camera_metadata[0],current=None)
readable=dict(camera_metadata[1],current=110,default=128)
unreadable_focus=dict(next(c for c in camera_metadata if c['id']==10094858),current=None,flags=0)
focus_mode=dict(next(c for c in camera_metadata if c['id']==10094860),current=0,default=1,flags=0)
add('camera_fixture',controls=[unreadable]);read()
add('assert_text',contains=['0 of 1 current values read','Brightness','Value unreadable'],
    absent=['Hardware read verified'])
add('camera_fixture',controls=[unreadable,readable,unreadable_focus,focus_mode]);read()
add('assert_text',contains=['2 of 4 current values read','Hardware read verified',
                           'Brightness','Value unreadable','Contrast','Read Focus'])
both('camera-unreadable')
add('click_text',text='Use defaults')
add('assert_camera_hardware',id=readable['id'],value=128)
add('assert_camera_writes',count=1)
add('assert_text',contains=['Previewing changes','Discard'])
add('click_text',text='Discard',region=[300,700,980,100])
add('assert_camera_hardware',id=readable['id'],value=110)
add('assert_camera_hardware',id=focus_mode['id'],value=0)
add('assert_camera_writes',count=2)
add('camera_fixture',empty=True);read()
add('assert_text',contains=['Camera returned no controls','0 controls read'],absent=['Brightness','Hardware read verified'])
both('camera-empty')
add('camera_fixture',empty=False);read()
add('assert_text',contains=['17 controls read','Hardware read verified','Brightness'])
add('click_text',text='Use defaults');add('fail',ops=['CameraControls']);read()
add('assert_text',contains=['permission denied reading this device','Camera controls unavailable','unsaved'],absent=['Brightness','Hardware read verified'])
both('camera-read-failed')
add('fail',ops=[]);read(retry=True)
add('assert_text',contains=['17 controls read','Hardware read verified','unsaved'],absent=['permission denied reading this device'])
add('devices',ids=['qa-headset']);add('assert_text',contains=['Device disconnected','unsaved profile edits'])
add('devices',ids=['qa-headset','qa-camera'])
# Inventory polling and the subsequent read are separate worker requests.
# Keep the reconnect assertion tied to verified controls, with a bounded wait.
add('assert_text',contains=['17 controls read','Hardware read verified','unsaved'],
    absent=['Connection interrupted','permission denied reading this device'],timeout_seconds=7)
both('camera-reconnected-automatic');read()
add('assert_text',contains=['17 controls read','Hardware read verified','unsaved'],absent=['Connection interrupted','permission denied reading this device'])
both('camera-recovered')
add('assert_profiles',names=['Desktop'])
add('assert_ops',sequence=['CameraControls']*8,counts={'CameraControls':8,'SaveProfile':0,'ApplyDevice':0,'RunMacro':0,'StartMicrophone':0,'RestartMicrophone':0})
add('quit')
out=Path('target/device-read-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
