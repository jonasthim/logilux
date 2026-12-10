#!/usr/bin/env python3
"""Synthetic video-only BRIO desktop flow; no physical camera access or capture."""
import json
from pathlib import Path

root = Path(__file__).resolve().parents[1]
model = next(m for m in json.loads((root / 'data/device-catalog.json').read_text())['models'] if m['model_id'] == '4kpro')
camera = dict(id='qa-camera', model_id='4kpro', name='BRIO 4K STREAM', kind='CAMERA',
              usb_id='046d:086b', hid_path=None, capabilities=model['capabilities'],
              status='USB video camera detected; read controls to check access and supported settings', battery=None)
commands = [
    {'action': 'fixture', 'values': {'devices': [camera]}},
    {'action': 'route', 'query': 'brio image'},
    {'action': 'click_text', 'text': 'Refresh controls'},
    {'action': 'assert_text', 'contains': ['17 controls read', 'Hardware read verified', 'Brightness']},
    {'action': 'capture', 'path': 'brio-video-only-1280.png'},
    {'action': 'resize', 'width': 940, 'height': 640},
    {'action': 'click_text', 'text': 'Refresh controls'},
    {'action': 'assert_text', 'contains': ['17 controls read', 'Hardware read verified', 'Start preview']},
    # Scroll the independent controls pane to expose image rows while the
    # preview/header stay in place; Brightness scrolls above this compact view.
    {'action': 'move', 'x': 850, 'y': 490},
    {'action': 'scroll', 'count': 3},
    {'action': 'assert_text', 'contains': ['Contrast', 'Start preview', 'Refresh controls']},
    {'action': 'capture', 'path': 'brio-video-only-940.png'},
    {'action': 'assert_ops', 'sequence': ['CameraControls'] * 2,
     'counts': {'CameraControls': 2, 'SaveProfile': 0, 'ApplyDevice': 0, 'StartMicrophone': 0, 'RestartMicrophone': 0}},
    {'action': 'quit'},
]
out = root / 'target/brio-camera-ui'
out.mkdir(parents=True, exist_ok=True)
(out / 'commands.jsonl').write_text(''.join(json.dumps(c) + '\n' for c in commands))
print(len(commands), 'commands')
