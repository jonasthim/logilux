#!/usr/bin/env python3
"""Run generated-video GUI acceptance on owned private displays, never hardware."""
import argparse,json,os,subprocess,sys
from pathlib import Path

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--backend',choices=['x11','wayland'],required=True)
parser.add_argument('--out-root',type=Path,help='Separate artifact root for packaged/downloaded binary checks')
cases=['core','compact-controls','recovery','reconnect','late','late-navigation','late-close','no-profile','unread','visibility','appearance','resolution','frame-rate']
parser.add_argument('--cases',nargs='+',choices=[*cases,'redraw-timeout'])
args=parser.parse_args()
if args.cases is None:
 args.cases=cases+(['redraw-timeout'] if args.backend=='wayland' else [])
elif args.backend=='x11' and 'redraw-timeout' in args.cases:
 parser.error('redraw-timeout requires Wayland')
root=Path(__file__).resolve().parents[1]
output_root=(args.out_root or root/'target').resolve();output_root.mkdir(parents=True,exist_ok=True)
for case in args.cases:
 output=output_root/f'webcam-preview-ui-{case}-{args.backend}';output.mkdir(parents=True,exist_ok=True)
 subprocess.run([sys.executable,str(root/'tests/webcam_preview_ui.py'),'--case',case,'--out',str(output)],check=True,cwd=root)
 commands_path=output/'commands.jsonl';expected_commands=len(commands_path.read_text().splitlines())
 assert expected_commands>0,('Empty preview flow',case)
 env=os.environ.copy();env.update(LOGILUX_UI_BACKEND=args.backend,LOGILUX_UI_OUT=str(output))
 env.pop('QA_MODE',None);env.pop('LOGILUX_UI_DESKTOP',None)
 if case=='unread':env['QA_MODE']='preview_unread'
 if case=='no-profile':env['QA_MODE']='preview_no_profile'
 if case=='visibility':env['LOGILUX_UI_DESKTOP']='1'
 print(f'Running {case} on {args.backend}',flush=True)
 with commands_path.open() as commands,(output/'run.log').open('w') as log:
  result=subprocess.run([sys.executable,str(root/'tests/native_ui.py')],stdin=commands,stdout=log,stderr=log,env=env,cwd=root)
 if result.returncode:
  print((output/'run.log').read_text()[-5000:]);result.check_returncode()
 report=json.loads((output/'ui-fixture-result.json').read_text())
 assert report['completed'] and not report['errors'] and report['state_removed'] and report['physical_writes'] is False,output
 assert report['commands_processed']==expected_commands,(report['commands_processed'],expected_commands)
 assert report['preview']['active']==0,report['preview']
 print(json.dumps({'case':case,'backend':args.backend,'preview':report['preview'],'completed':True}),flush=True)
