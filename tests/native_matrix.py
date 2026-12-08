#!/usr/bin/env python3
"""Write the repeatable 1280x800 / 940x640 UI acceptance command sequence."""
import json
from pathlib import Path
commands=[]
def add(action,**kw):commands.append({'action':action,**kw})
def route(q):add('route',query=q)
def capture(name):add('capture',path='matrix/'+name+'.png')
def both(name):
 capture(name+'-1280');add('resize',width=940,height=640);capture(name+'-940');add('resize',width=1280,height=800)
Path('target/native-ui/matrix').mkdir(parents=True,exist_ok=True)
both('home-tile');add('click',x=1070,y=99);both('home-list')
route('pro x 2 overview');both('headset-overview')
route('pro x 2 headphones');both('headphones-unread');add('click',x=550,y=89);both('headphones')
route('pro x 2 software equalizer');both('software-eq')
route('pro x 2 microphone');both('microphone-eq');add('click_text',text='Start');both('microphone-live')
add('profile_name',name='Desktop profile '+('long name '*6));both('microphone-long-profile');add('profile_name',name='Desktop')
add('click_text',text='Bass');add('key',keys=['Control_L','s']);both('microphone-saved-live');add('click_text',text='Restart');both('microphone-restarted');add('resize',width=940,height=640);add('click',x=724,y=25);add('assert_text',contains=['Stopped']);add('resize',width=1280,height=800)
add('assert_ops',sequence=['StartMicrophone','SaveProfile','RestartMicrophone','StopMicrophone'],counts={'StartMicrophone':1,'RestartMicrophone':1,'StopMicrophone':1,'SaveProfile':1,'ApplyDevice':0})
add('click',x=601,y=89);both('microphone-cleanup');add('click',x=1205,y=321);both('microphone-advanced')
route('pro x 2 device');both('headset-identity')
route('streamcam image');both('camera-unread');add('click',x=459,y=89);both('camera-image');route('streamcam overview');both('camera-overview');route('streamcam device');both('camera-identity')
add('devices',ids=['qa-headset','qa-camera','qa-mouse','qa-keyboard','qa-wheel'])
for query,name in [('g502 overview','mouse-overview'),('g502 sensitivity','mouse-sensitivity'),('g502 assignments','mouse-assignments'),('g502 lighting','mouse-lighting'),('g502 device','mouse-identity'),('g513 overview','keyboard-overview'),('g513 assignments','keyboard-assignments'),('g513 lighting','keyboard-lighting'),('g513 device','keyboard-identity'),('g923 overview','recognised'),('profiles','profiles'),('push to mute','macro-editor'),('voice presets and equalizers','preset-library'),('catalogue','catalogue'),('settings diagnostics','settings')]:
 route(query);both(name)
add('key',keys=['Control_L','k']);add('text',text='g502');both('palette');add('key',keys=['Escape'])
route('profiles');add('click_text',text='Export saved');both('profile-export');add('key',keys=['Escape']);add('click',x=184,y=78);both('profile-import');add('key',keys=['Escape']);add('click_text',text='Delete');both('profile-delete');add('key',keys=['Escape']);add('assert_text',contains=['Desktop'],absent=['Delete profile?'])
# Finish with an actual device read error and disconnected page. No setters/capture.
route('pro x 2 headphones');add('fail',ops=['ProbeDevice']);add('click',x=545,y=89);both('read-error');add('assert_text',contains=['permission denied'],absent=['Delete profile?']);add('fail',ops=[])
add('devices',ids=['qa-camera','qa-mouse','qa-keyboard','qa-wheel']);both('disconnected');add('assert_text',contains=['Device disconnected'],absent=['Delete profile?'])
add('profile_name',name='Desktop profile '+('long name '*6));both('long-profile');add('assert_text',contains=['Device disconnected'],absent=['Delete profile?'])
add('quit')
Path('target/native-ui/matrix-commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
