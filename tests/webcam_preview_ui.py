#!/usr/bin/env python3
"""Generate private native preview flows; all pixels, devices and profiles are synthetic."""
import argparse,json
from pathlib import Path
parser=argparse.ArgumentParser();parser.add_argument('--case',choices=['core','compact-controls','recovery','reconnect','late','late-navigation','late-close','no-profile','unread','visibility','redraw-timeout','appearance','resolution','frame-rate'],default='core');parser.add_argument('--out',type=Path);args=parser.parse_args()
commands=[{'action':'route','query':'streamcam image'},{'action':'assert_text','contains':['Camera preview','Start preview']}]
if args.case=='core':
 commands += [
  {'action':'click_text','text':'Use defaults'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1},'minimum':{'frames':3}},
  {'action':'assert_text','contains':['Stop preview','Live','unsaved']},
  {'action':'capture','path':'preview-wide-a.png'},
  {'action':'wait','seconds':.8},
  {'action':'capture','path':'preview-wide-b.png'},
  {'action':'assert_preview_pixels','paths':['preview-wide-a.png','preview-wide-b.png']},
  # Start keeps focus as the same control becomes Stop.
  {'action':'key','keys':['space']},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'assert_text','contains':['Start preview','unsaved']},
  {'action':'resize','width':940,'height':640},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':2},'minimum':{'frames':8}},
  {'action':'capture','path':'preview-small-a.png'},
  {'action':'wait','seconds':.8},
  {'action':'capture','path':'preview-small-b.png'},
  {'action':'assert_preview_pixels','paths':['preview-small-a.png','preview-small-b.png']},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'stopped':2,'active':0}},
  {'action':'click_text','text':'Refresh controls'},
  {'action':'assert_ops','sequence':['StartCameraPreview','StartCameraPreview','CameraControls'],'counts':{'StartCameraPreview':2,'CameraControls':1,'SaveProfile':0,'ApplyDevice':0,'StartMicrophone':0,'StopMicrophone':0}},
 ]
elif args.case=='compact-controls':
 commands += [
  {'action':'resize','width':940,'height':640},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1},'minimum':{'frames':3}},
  {'action':'move','x':850,'y':490},
  {'action':'scroll','count':35},
  {'action':'assert_text','contains':['Zoom, Absolute','Stop preview']},
  {'action':'capture','path':'preview-controls-a.png'},
  {'action':'wait','seconds':.8},
  {'action':'capture','path':'preview-controls-b.png'},
  {'action':'assert_preview_pixels','paths':['preview-controls-a.png','preview-controls-b.png']},
  {'action':'drag_from_text','text':'Zoom, Absolute','offset':[120,0],'drag_by':[130,0]},
  {'action':'assert_text','contains':['unsaved','Stop preview','Zoom, Absolute']},
  {'action':'capture','path':'preview-edit-a.png'},
  {'action':'wait','seconds':.8},
  {'action':'capture','path':'preview-edit-b.png'},
  {'action':'assert_preview_pixels','paths':['preview-edit-a.png','preview-edit-b.png']},
  {'action':'click_text','text':'Save profile'},
  {'action':'assert_camera_value','id':'10094861','minimum':250,'maximum':330},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'preview_fixture','mode':'error'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_text','contains':['Retry preview','Fixture camera unavailable']},
  {'action':'preview_fixture','mode':'normal'},
  {'action':'click_text','text':'Retry preview'},
  {'action':'assert_preview','counts':{'opens':3},'minimum':{'frames':8}},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':3,'cleanups':3,'stopped':2,'active':0}},
  {'action':'assert_ops','sequence':['StartCameraPreview','SaveProfile','StartCameraPreview','StartCameraPreview'],'counts':{'StartCameraPreview':3,'SaveProfile':1,'ApplyDevice':0}},
 ]
elif args.case=='recovery':
 commands += [
  {'action':'preview_fixture','mode':'busy'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_text','contains':['Retry preview','Camera is busy','Close other apps']},
  {'action':'capture','path':'preview-busy.png'},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'active':0}},
  {'action':'preview_fixture','mode':'replaced'},
  {'action':'key','keys':['Return']},
  {'action':'assert_text','contains':['Retry preview','Camera connection changed','Refresh devices']},
  {'action':'capture','path':'preview-connection-changed.png'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'active':0,'frames':0}},
  {'action':'preview_fixture','mode':'disconnected'},
  {'action':'click_text','text':'Retry preview'},
  {'action':'assert_preview','counts':{'opens':3,'cleanups':3,'active':0,'frames':3}},
  {'action':'assert_text','contains':['Retry preview','Camera disconnected','Reconnect it']},
  {'action':'capture','path':'preview-disconnected.png'},
  {'action':'preview_fixture','mode':'normal'},
  {'action':'click_text','text':'Retry preview'},
  {'action':'assert_preview','counts':{'opens':4},'minimum':{'frames':6}},
  {'action':'route','query':'gear'},
  {'action':'assert_preview','counts':{'opens':4,'cleanups':4,'stopped':1,'active':0}},
  {'action':'route','query':'streamcam image'},
  {'action':'preview_fixture','mode':'delay'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':5}},
  {'action':'capture','path':'preview-starting.png'},
  {'action':'click_last_text_target'},
  {'action':'assert_preview','counts':{'opens':5,'cleanups':5,'stopped':2,'active':0,'delayed_frames':0}},
  {'action':'assert_capture_text','path':'preview-starting.png','contains':['Starting','Stop preview']},
  {'action':'preview_fixture','mode':'normal'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':6}},
  {'action':'devices','ids':['qa-headset']},
  {'action':'assert_preview','counts':{'opens':6,'cleanups':6,'stopped':3,'active':0}},
  {'action':'assert_text','contains':['Device disconnected']},
  {'action':'assert_ops','sequence':[],'counts':{'SaveProfile':0,'ApplyDevice':0,'StartMicrophone':0,'StopMicrophone':0}},
 ]
elif args.case=='reconnect':
 commands += [
  {'action':'assert_text','contains':['Refresh controls']},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1,'active':1},'minimum':{'frames':3}},
  {'action':'click_text','text':'Refresh controls','expect_read':'CameraControls'},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':0,'active':1}},
  # Change the connection returned by the controls read while keeping the Gear ID
  # and the old synthetic capture stream alive until the desktop cancels it.
  {'action':'camera_reconnect'},
  {'action':'click_text','text':'Refresh controls','expect_read':'CameraControls'},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'assert_text','contains':['Camera reconnected','Retry preview'],'absent':['Stop preview']},
  {'action':'capture','path':'preview-reconnected.png'},
  {'action':'assert_ops','sequence':['StartCameraPreview','CameraControls','CameraControls'],'quiet_ops':['StartCameraPreview'],'counts':{'StartCameraPreview':1,'CameraControls':2}},
  {'action':'click_text','text':'Retry preview'},
  {'action':'assert_preview','counts':{'opens':2,'active':1},'minimum':{'frames':8}},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'stopped':2,'active':0}},
  {'action':'assert_ops','sequence':['StartCameraPreview','CameraControls','CameraControls','StartCameraPreview'],'counts':{'CameraControls':2,'StartCameraPreview':2,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='late':
 commands += [
  {'action':'hold','ops':['StartCameraPreview']},
  {'action':'click_text','text':'Start preview'},
  # Capture the pending UI, then reuse the observed header button immediately.
  # Whole-window OCR here can outlive the real five-second startup deadline.
  {'action':'capture','path':'preview-late-starting.png'},
  {'action':'click_last_text_target'},
  # Prove Stop reached Off before navigation could independently cancel it.
  {'action':'assert_text','contains':['Start preview'],'region':[650,138,124,44]},
  {'action':'route','query':'gear'},
  {'action':'release'},
  {'action':'assert_capture_text','path':'preview-late-starting.png','contains':['Starting','Stop preview']},
  {'action':'wait','seconds':3.5},
  {'action':'assert_preview','counts':{'leases':1,'opens':0,'expired':1,'active':0}},
  {'action':'assert_ops','sequence':['StartCameraPreview'],'counts':{'StartCameraPreview':1,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case in ('late-navigation','late-close'):
 if args.case=='late-close':commands += [{'action':'click_text','text':'Use defaults'}]
 commands += [
  {'action':'hold','ops':['StartCameraPreview']},
  {'action':'click_text','text':'Start preview'},
  # Neither path clicks Stop. Close preserves the dirty draft in its modal.
  {'action':'route','query':'gear'} if args.case=='late-navigation' else {'action':'chrome','button':'close'},
  {'action':'release'},
  {'action':'wait','seconds':3.5},
  {'action':'assert_preview','counts':{'leases':1,'opens':0,'expired':1,'active':0}},
  {'action':'assert_text','contains':['Your gear'] if args.case=='late-navigation' else ['Unsaved changes','Keep editing']},
  {'action':'assert_ops','sequence':['StartCameraPreview'],'counts':{'StartCameraPreview':1,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='no-profile':
 commands += [
  {'action':'resize','width':940,'height':640},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1},'minimum':{'frames':3}},
  {'action':'capture','path':'preview-no-profile.png'},
  # Read the label between the focus outline and the preview edge.
  {'action':'click_text','text':'Stop preview','region':[516,149,94,20]},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'assert_ops','sequence':['StartCameraPreview'],'counts':{'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='redraw-timeout':
 commands += [
  {'action':'assert_backend','backend':'wayland'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1,'active':1},'minimum':{'frames':3}},
  {'action':'assert_preview_stops_without_redraw'},
  {'action':'assert_text','contains':['Start preview'],'absent':['Retry preview']},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'assert_ops','sequence':['StartCameraPreview'],'counts':{'StartCameraPreview':1,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='visibility':
 commands += [
  {'action':'click_text','text':'Use defaults'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1}},
  {'action':'chrome','button':'close'},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'assert_text','contains':['Unsaved changes','Keep editing']},
  {'action':'click_text','text':'Keep editing','accent':True},
  {'action':'assert_text','contains':['Start preview','unsaved'],'absent':['Discard and close']},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':2}},
  {'action':'chrome','button':'minimize'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'stopped':2,'active':0}},
  {'action':'wait','seconds':.5},
  {'action':'assert_hidden'},
  {'action':'assert_ops','sequence':[],'counts':{'StartCameraPreview':2,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='unread':
 commands += [
  {'action':'resize','width':940,'height':640},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1}},
  # Exhaust the real bounded automatic retries before asserting a manual read.
  # Keep automatic reads failing, so clearing the manual fault cannot race one.
  {'action':'assert_auto_reads','counts':{'qa-camera':3,'qa-headset':3},'timeout':12},
  {'action':'assert_text','contains':['Camera controls unavailable','Stop preview']},
  {'action':'move','x':550,'y':490},
  {'action':'scroll','count':8},
  {'action':'assert_text','region':[342,449,300,31], 'fallback_regions':[[342,417,300,32]],
   'contains':['permission denied reading this device']},
  {'action':'capture','path':'preview-unread.png'},
  {'action':'fail','ops':['AutomaticReadDevice']},
  {'action':'click_text','text':'Retry camera read','region':[405,65,185,52]},
  {'action':'assert_ops','sequence':['StartCameraPreview','CameraControls'],'counts':{'CameraControls':1,'SaveProfile':0,'ApplyDevice':0}},
  {'action':'assert_text','contains':['17 controls read','Stop preview'],
   'absent':['Camera controls unavailable','permission denied reading this device']},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':0,'active':1}},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'camera_fixture','empty':True},
  {'action':'click_text','text':'Refresh controls'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':2}},
  {'action':'capture','path':'preview-empty-controls.png'},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'stopped':2,'active':0}},
 ]
elif args.case=='appearance':
 def appearance(path,mirror,grid):
  return {'action':'assert_preview_appearance','path':path,'mirror':mirror,'grid':grid}
 def preference(mirror,grid,device_id='qa-camera'):
  return {'action':'assert_preview_preference','mirror':mirror,'grid':grid,'device_id':device_id}
 commands += [
  {'action':'preview_fixture','mode':'appearance'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1,'active':1},'minimum':{'frames':3}},
  appearance('preview-unmodified.png',False,False),
  {'action':'click_text','text':'Mirror'},preference(True,False),
  appearance('preview-mirrored.png',True,False),
  {'action':'click_text','text':'Grid'},preference(True,True),
  appearance('preview-mirror-grid.png',True,True),
  {'action':'assert_preview','counts':{'opens':1,'active':1}},
  {'action':'route','query':'gear'},
  {'action':'assert_preview','counts':{'opens':1,'stopped':1,'active':0}},
  {'action':'connect_fixture_camera','id':'qa-other-camera'},
  {'action':'assert_auto_reads','minimum':{'qa-other-camera':1},'timeout':5},
  {'action':'route','query':'background fixture camera image'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':2,'active':1},'minimum':{'frames':8}},
  appearance('preview-second-camera-unmodified.png',False,False),
  {'action':'click_text','text':'Grid'},preference(False,True,'qa-other-camera'),
  appearance('preview-second-camera-grid.png',False,True),preference(True,True),
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':2,'stopped':2,'active':0}},
  {'action':'route','query':'streamcam image'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':3,'active':1},'minimum':{'frames':12}},
  appearance('preview-reopened-mirror-grid.png',True,True),
  {'action':'resize','width':940,'height':640},
  appearance('preview-compact-mirror-grid.png',True,True),
  {'action':'click_text','text':'Mirror','region':[657,285,52,32]},preference(False,True),
  appearance('preview-grid-only.png',False,True),
  {'action':'click_text','text':'Grid','region':[750,285,45,32]},preference(False,False),preference(False,True,'qa-other-camera'),
  appearance('preview-compact-unmodified.png',False,False),
  {'action':'assert_preview','counts':{'opens':3,'active':1}},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':3,'cleanups':3,'stopped':3,'active':0}},
  {'action':'assert_ops','sequence':['StartCameraPreview']*3,'counts':{'StartCameraPreview':3,'SetCameraControl':0,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='resolution':
 small={'width':320,'height':240};wide={'width':640,'height':360}
 def image(path,aspect):
  return {'action':'assert_preview_appearance','path':path,'mirror':False,'grid':False,'aspect':aspect}
 commands += [
  {'action':'preview_fixture','mode':'appearance'},
  {'action':'click_text','text':'Auto resolution'},
  {'action':'assert_text','contains':['320','240','640','360'],'timeout_seconds':5},
  {'action':'click_text','text':'320','region':[523,565,115,35]},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1,'active':1},'minimum':{'frames':3}},
  image('preview-320x240.png',4/3),
  {'action':'assert_preview_resolutions','resolutions':[small]},
  {'action':'click_text','text':'320x240','region':[516,485,135,33]},
  {'action':'click_text','text':'640','region':[523,606,115,35]},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':1,'stopped':1,'active':1},'minimum':{'frames':8}},
  image('preview-640x360.png',16/9),
  {'action':'assert_preview_resolutions','resolutions':[small,wide]},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'active':0}},
  {'action':'route','query':'gear'},
  {'action':'route','query':'streamcam image'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':3,'active':1},'minimum':{'frames':12}},
  {'action':'assert_preview_resolutions','resolutions':[small,wide,wide]},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':3,'cleanups':3,'stopped':3,'active':0}},
  {'action':'assert_ops','sequence':['CameraPreviewResolutions','StartCameraPreview','StartCameraPreview','StartCameraPreview'],'counts':{'StartCameraPreview':3,'SetCameraControl':0,'SaveProfile':0,'ApplyDevice':0}},
 ]
elif args.case=='frame-rate':
 small={'width':320,'height':240};wide={'width':640,'height':360}
 fast={'numerator':1,'denominator':60};slow={'numerator':1,'denominator':15};normal={'numerator':1,'denominator':30}
 commands += [
  {'action':'preview_fixture','mode':'appearance'},
  {'action':'click_text','text':'Auto resolution'},
  {'action':'click_text','text':'320','region':[523,565,115,35]},
  {'action':'click_text','text':'Auto fps'},
  {'action':'assert_text','contains':['15 fps','30 fps','60 fps'],'timeout_seconds':5},
  {'action':'click_text','text':'60 fps'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':1,'active':1},'minimum':{'frames':3}},
  {'action':'assert_preview_resolutions','resolutions':[small],'intervals':[fast]},
  {'action':'capture','path':'preview-60fps.png'},
  {'action':'click_text','text':'60 fps'},
  {'action':'click_text','text':'15 fps'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':1,'stopped':1,'active':1}},
  {'action':'assert_preview_resolutions','resolutions':[small,small],'intervals':[fast,slow]},
  {'action':'click_text','text':'320x240','region':[516,485,135,33]},
  {'action':'click_text','text':'640','region':[523,606,115,35]},
  {'action':'assert_preview','counts':{'opens':3,'cleanups':2,'stopped':2,'active':1}},
  {'action':'assert_preview_resolutions','resolutions':[small,small,wide],'intervals':[fast,slow,None]},
  {'action':'click_text','text':'Auto fps'},
  {'action':'assert_text','contains':['15 fps','30 fps'],'absent':['60 fps'],'timeout_seconds':5},
  {'action':'click_text','text':'30 fps'},
  {'action':'assert_preview','counts':{'opens':4,'cleanups':3,'stopped':3,'active':1}},
  {'action':'route','query':'gear'},
  {'action':'assert_preview','counts':{'opens':4,'cleanups':4,'stopped':4,'active':0}},
  {'action':'route','query':'streamcam image'},
  {'action':'click_text','text':'Start preview'},
  {'action':'assert_preview','counts':{'opens':5,'active':1}},
  {'action':'assert_preview_resolutions','resolutions':[small,small,wide,wide,wide],'intervals':[fast,slow,None,normal,normal]},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':5,'cleanups':5,'stopped':5,'active':0}},
  {'action':'assert_ops','sequence':['CameraPreviewResolutions','StartCameraPreview','StartCameraPreview','StartCameraPreview','StartCameraPreview','StartCameraPreview'],'counts':{'StartCameraPreview':5,'SetCameraControl':0,'SaveProfile':0,'ApplyDevice':0}},
 ]
commands.append({'action':'quit'})
out=args.out or Path(__file__).resolve().parents[1]/'target'/f'webcam-preview-ui-{args.case}';out.mkdir(parents=True,exist_ok=True)
(out/'commands.jsonl').write_text(''.join(json.dumps(command)+'\n' for command in commands))
print(args.case,len(commands),'commands')
