#!/usr/bin/env python3
"""Synthetic active-old-service explicit restart; no installed daemon or devices."""
import json
from pathlib import Path
root=Path(__file__).resolve().parents[1]
commands=[
 {'action':'assert_text','contains':['Service upgrade required','older service','microphone processing'],
  'absent':['camera preview','playback EQ','macro playback','device access']},
 {'action':'capture','path':'service-upgrade-active.png'},
 {'action':'click_text','text':'stops active work'},
 {'action':'assert_text','contains':['Your gear','PRO X 2','StreamCam']},
 {'action':'capture','path':'service-upgrade-complete.png'},
 {'action':'assert_ops','sequence':['ServiceInfo','ServiceInfo','Shutdown','ServiceInfo'],
  'counts':{'Shutdown':1,'ShutdownIfIdle':0,'SaveProfile':0,'ApplyDevice':0,'StartMicrophone':0,'RestartMicrophone':0,'CameraControls':0,'ProbeDevice':0}},
 {'action':'quit'},
]
out=root/'target/service-upgrade-ui';out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
