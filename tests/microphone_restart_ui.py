#!/usr/bin/env python3
"""Synthetic native restart error/retry and Stop during pending acknowledgement."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def counts(saves,restarts,stops=0,**state):
    add('assert_ops',sequence=[],counts={'SaveProfile':saves,'StartMicrophone':1,'RestartMicrophone':restarts,'StopMicrophone':stops,'ApplyDevice':0,'RunMacro':0},**state)
def choose(name):
    add('click_text',text=name);add('key',keys=['Control_L','s'])
add('route',query='pro x 2 microphone');add('click_text',text='Character')
choose('Giant');add('click',x=865,y=179);counts(1,0)
choose('Robot');add('fail',ops=['RestartMicrophone']);add('click_text',text='Restart');counts(2,1)
add('assert_text',contains=['permission denied','restart to hear changes'],absent=['Stopped'])
add('fail',ops=[]);add('restart_reply_input',input='qa_different_input')
add('click_text',text='Restart');counts(2,2,voice_input='qa_different_input')
add('assert_text',contains=['different microphone input','restart to hear changes'],absent=['Microphone restarted'])
add('capture',path='restart-input-mismatch.png')
add('click_text',text='Restart');counts(2,3,voice_input='qa_input')
add('assert_text',contains=['Processing','Microphone restarted'],absent=['restart to hear changes','different microphone input'])
choose('Radio');add('hold',ops=['RestartMicrophone']);add('click_text',text='Restart')
# Release before OCR so a slow CI reader cannot exceed the real client deadline.
add('click',x=900,y=25);add('release');counts(3,4,1)
add('assert_text',contains=['Stopped','Microphone stopped'],absent=['restart to hear changes','Microphone restarted','permission denied'])
add('capture',path='restart-stopped.png');add('quit')
out=Path('target/restart-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
