#!/usr/bin/env python3
"""Exercise reversible camera controls on private native displays and generated frames."""
import argparse,json,os,subprocess,sys
from pathlib import Path
CASES=['core','discard-inflight','rejected','uncertain','save','navigation','disconnect','compact','modes','late','mode-baseline','missed-reconnect','close','footer','processing','stabilization','mode-uncertain','hdr','brio-hdr','mx-brio-image','show-mode','show-mode-sync']
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--backend',choices=['x11','wayland'],required=True)
p.add_argument('--out-root',type=Path)
p.add_argument('--cases',nargs='+',choices=CASES,default=CASES)
a=p.parse_args();root=Path(__file__).resolve().parents[1];out=(a.out_root or root/'target').resolve();out.mkdir(parents=True,exist_ok=True)
for case in a.cases:
 folder=out/f'camera-live-{case}-{a.backend}';folder.mkdir(parents=True,exist_ok=True)
 subprocess.run([sys.executable,str(root/'tests/camera_live_ui.py'),'--case',case,'--out',str(folder)],check=True,cwd=root)
 env=os.environ.copy();env.update(QA_MODE='camera_live',LOGILUX_UI_OUT=str(folder),LOGILUX_UI_BACKEND=a.backend,QA_CAMERA_MANUAL='1' if case=='mode-baseline' else '0')
 env['QA_CAMERA_PROCESSING']='1' if case in ('processing','mode-uncertain') else '0'
 env['QA_CAMERA_STABILIZATION']='1' if case=='stabilization' else '0'
 env['QA_CAMERA_HDR']='1' if case in ('hdr','brio-hdr') else '0'
 env['QA_CAMERA_BRIO_HDR']='1' if case=='brio-hdr' else '0'
 env['QA_CAMERA_MX_IMAGE']='1' if case=='mx-brio-image' else '0'
 env['QA_CAMERA_SHOW_MODE']='1' if case in ('show-mode','show-mode-sync') else '0'
 env['QA_CAMERA_SHOW_MODE_ACTIVE']='1' if case=='show-mode-sync' else '0'
 print(f'Running camera live {case} on {a.backend}',flush=True)
 with (folder/'commands.jsonl').open() as commands,(folder/'run.log').open('w') as log:
  result=subprocess.run([sys.executable,str(root/'tests/native_ui.py')],stdin=commands,stdout=log,stderr=log,env=env,cwd=root)
 if result.returncode:print((folder/'run.log').read_text()[-4000:]);result.check_returncode()
 report=json.loads((folder/'ui-fixture-result.json').read_text());count=len((folder/'commands.jsonl').read_text().splitlines())
 assert report['completed'] and not report['errors'] and report['physical_writes'] is False and report['state_removed'],folder
 assert report['commands_processed']==count and report['preview']['active']==0,folder
 print(json.dumps(dict(case=case,backend=a.backend,commands=count,completed=True,physical_writes=False,state_removed=True,preview_active=0)),flush=True)
