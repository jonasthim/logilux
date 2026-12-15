#!/usr/bin/env python3
"""Synthetic source-only restarts retain explicit unavailable input identity."""
import json
from pathlib import Path
commands=[]
def add(action,**values):commands.append({'action':action,**values})
def source(name,description,serial):return {'name':name,'description':description,'monitor':False,'processed':False,'target':name,'serial':serial}
primary=source('qa_primary','Primary test mic',71);second=source('qa_second','Second test mic',72)
def counts(restarts,voice_input,stops=0):
    add('assert_ops',sequence=[],counts={'SaveProfile':0,'StartMicrophone':0,'RestartMicrophone':restarts,'StopMicrophone':stops,'ApplyDevice':0,'RunMacro':0},voice_input=voice_input)
add('fixture',values={'audio_sources':[primary,second],'voice':{'phase':'Processing','input':'qa_primary','output':'Logilux Microphone','frames':53248,'peak':.4,'error':None}})
add('route',query='pro x 2 microphone');add('click_text',text='Character')
add('click',x=600,y=179);add('click_text',text='Second test mic')
add('assert_text',contains=['Input changed','Restart microphone'])
add('capture',path='input-changed-1280.png');add('resize',width=940,height=640)
add('capture',path='input-changed-940.png');add('assert_text',contains=['Input changed','Restart microphone'])
add('resize',width=1280,height=800)
add('click_text',text='Restart microphone');counts(1,'qa_second')
add('assert_ops',sequence=['RestartMicrophone'],counts={},voice_restart_source={'selected_source':'qa_second','serial':72})
add('fixture',values={'audio_sources':[primary]},settle_seconds=0)
add('assert_text',contains=['Selected input unavailable'],timeout_seconds=7)
add('capture',path='input-unavailable.png')
counts(1,'qa_second')
add('fixture',values={'audio_sources':[primary,second]},settle_seconds=0)
add('assert_text',contains=['Second test mic'],absent=['Selected input unavailable'],timeout_seconds=7)
add('click',x=600,y=179);add('click_text',text='Primary test mic')
add('click_text',text='Restart microphone');counts(2,'qa_primary')
add('assert_ops',sequence=['RestartMicrophone','RestartMicrophone'],counts={},voice_restart_source={'selected_source':'qa_primary','serial':71})
add('click',x=900,y=25);counts(2,'qa_primary',1)
add('assert_text',contains=['Stopped','Microphone stopped'],absent=['Microphone restarted'])
add('capture',path='input-switch-stopped.png');add('quit')
out=Path('target/input-ui');out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
