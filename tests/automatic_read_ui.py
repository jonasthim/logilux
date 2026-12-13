#!/usr/bin/env python3
"""Synthetic camera/headset/HID++ auto-read + reconnect; no writes/capture."""
import json
from pathlib import Path
root=Path(__file__).resolve().parents[1]
commands=[
 {'action':'assert_auto_reads','counts':{'qa-headset':1,'qa-camera':1,'qa-mouse':1,'qa-wheel':0}},
 {'action':'route','query':'streamcam image'},
 {'action':'assert_text','contains':['17 controls read','Hardware read verified','Brightness']},
 {'action':'capture','path':'camera-automatic.png'},
 {'action':'click_text','text':'Use defaults'},
 {'action':'devices','ids':['qa-headset','qa-mouse','qa-wheel']},
 {'action':'assert_text','timeout_seconds':7,'contains':['Device disconnected','unsaved profile edits']},
 {'action':'devices','ids':['qa-headset','qa-camera','qa-mouse','qa-wheel']},
 {'action':'assert_text','timeout_seconds':7,'contains':['17 controls read','Hardware read verified','unsaved'],'absent':['Connection interrupted','Camera controls unavailable']},
 {'action':'assert_auto_reads','minimum':{'qa-camera':2,'qa-headset':1,'qa-mouse':1},'counts':{'qa-wheel':0}},
 {'action':'resize','width':940,'height':640},
 {'action':'assert_text','contains':['17 controls read','Hardware read verified','unsaved']},
 {'action':'capture','path':'camera-automatic-reconnected-940.png'},
 {'action':'assert_ops','sequence':[],'counts':{'CameraControls':0,'ProbeDevice':0,'SaveProfile':0,'ApplyDevice':0,'StartMicrophone':0,'RestartMicrophone':0}},
 {'action':'quit'},
]
out=root/'target/automatic-read-ui';out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
print(len(commands),'commands')
