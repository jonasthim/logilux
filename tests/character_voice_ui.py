#!/usr/bin/env python3
"""Character controls use synthetic IPC; actual audio route is checked separately."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def key(*keys):add('key',keys=keys)
def counts(saves,starts=0,restarts=0,stops=0):
    add('assert_ops',sequence=[],counts={'SaveProfile':saves,'StartMicrophone':starts,'RestartMicrophone':restarts,'StopMicrophone':stops,'ApplyDevice':0,'RunMacro':0})
def choose(name,value,saves,starts=0,restarts=0,stops=0):
    add('click_text',text=name,ignore_case=name=='Off');counts(saves-1,starts,restarts,stops)
    key('Control_L','s');add('assert_character',value=value);counts(saves,starts,restarts,stops)
add('route',query='pro x 2 microphone');add('click_text',text='Character')
add('assert_text',contains=['Character voice','Giant','Chipmunk','Robot','Radio','34 ms']);counts(0)
choose('Giant','giant',1)
add('capture',path='character-giant-1280.png');add('resize',width=940,height=640)
add('capture',path='character-giant-940.png');add('assert_text',contains=['Character voice','Giant','Radio']);add('resize',width=1280,height=800)
choose('Off','off',2);choose('Robot','robot',3)
add('click',x=865,y=179);counts(3,1)
choose('Chipmunk','chipmunk',4,1)
add('assert_text',contains=['restart to hear changes']);add('capture',path='character-restart.png')
add('click_text',text='Restart');counts(4,1,1)
choose('Radio','radio',5,1,1);add('click_text',text='Restart');counts(5,1,2)
add('click',x=900,y=25);counts(5,1,2,1);add('assert_text',contains=['Stopped'])
add('route',query='Broadcaster 1')
add('assert_text',contains=['Broadcaster 1','High-pass'],absent=['Character voice'])
counts(5,1,2,1)
add('quit')
out=Path('target/character-voice-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
