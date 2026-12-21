#!/usr/bin/env python3
"""Generate private camera preview/restore acceptance; never access hardware."""
import argparse,json
from pathlib import Path
CASES=['core','discard-inflight','rejected','uncertain','save','navigation','disconnect','compact','modes','late','mode-baseline','missed-reconnect','close','footer','processing','stabilization','mode-uncertain','hdr','brio-hdr','mx-brio-image','show-mode','show-mode-sync']
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--out',type=Path,required=True)
parser.add_argument('--case',choices=CASES,default='core')
args=parser.parse_args();args.out.mkdir(parents=True,exist_ok=True)
query={'processing':'camera fixture image','mode-uncertain':'camera fixture image',
       'brio-hdr':'brio image','mx-brio-image':'mx brio image','show-mode':'mx brio image','show-mode-sync':'mx brio image'}.get(args.case,'streamcam image')
start=[{'action':'route','query':query},{'action':'click_text','text':'Start preview'},{'action':'assert_preview','minimum':{'frames':3}}]
drag={'action':'drag_from_text','text':'Brightness','offset':[120,0],'drag_by':[100,0]}
hardware={'action':'assert_camera_hardware','id':9963776,'minimum':150}
original={'action':'assert_camera_hardware','id':9963776,'value':128}
discard={'action':'click_text','text':'Discard','region':[300,700,980,100]}
stop=[{'action':'click_text','text':'Stop preview'},{'action':'assert_preview','counts':{'active':0,'stopped':1}}]
commands=start.copy()
if args.case=='core':
 commands += [
  {'action':'assert_text','contains':['Camera preview'],'absent':['IMAGE PROCESSING','HDR and stabilization']},
  {'action':'assert_camera_pixels','path':'camera-live-before.png'},drag,hardware,
  {'action':'wait','seconds':.4},{'action':'assert_camera_pixels','path':'camera-live-after.png'},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}},
  discard,original,{'action':'wait','seconds':.4},
  {'action':'assert_camera_pixels','path':'camera-live-restored.png'},
  {'action':'assert_text','contains':['Stop preview','Changes preview immediately']},*stop]
elif args.case=='discard-inflight':
 commands += [
  {'action':'click_text','text':'Brightness','offset':[219,0],'hold_before_release':.15},
  hardware,
  {'action':'locate_text','text':'Contrast','offset':[226,0],'remember_as':'contrast'},
  {**discard,'action':'locate_text','remember_as':'discard'},
  {'action':'hold','ops':['SetCameraControl']},
  {'action':'click_last_text_target','target':'contrast','hold_before_release':.08},
  {'action':'assert_ops','sequence':[],'counts':{'SetCameraControl':2}},
  {'action':'assert_camera_writes','count':1},
  {'action':'click_last_text_target','target':'discard','hold_before_release':.08},
  {'action':'capture','path':'camera-discard-during-write.png'},
  {'action':'release'},
  {'action':'assert_capture_text','path':'camera-discard-during-write.png','contains':['Restore camera before discarding']},
  original,{'action':'assert_camera_hardware','id':9963777,'value':128},
  {'action':'assert_camera_writes','count':4},
  {'action':'assert_ops','sequence':[],'counts':{'SetCameraControl':4,'SaveProfile':0,'ApplyDevice':0}},
  *stop,
 ]
elif args.case in ('rejected','uncertain'):
 mode='reject' if args.case=='rejected' else 'uncertain'
 commands += [{'action':'camera_live_fixture','mode':mode},drag,
  original if mode=='reject' else {'action':'assert_camera_hardware','id':9963776,'different_from':128},
  {'action':'assert_text','contains':['Camera change could not be confirmed','Retry camera read','Stop preview']},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}},
  {'action':'camera_live_fixture','mode':'normal'},
  {'action':'click_text','text':'Retry camera read','accent':True},
  {'action':'assert_ops','sequence':['SetCameraControl','CameraControls'],'counts':{'CameraControls':1}},
  {'action':'assert_text','contains':['Brightness','Stop preview']},
  discard,original,*stop]
elif args.case=='save':
 commands += [drag,hardware,{'action':'click_text','text':'Save profile','region':[300,700,980,100]},
  {'action':'assert_camera_value','id':'9963776','minimum':150},
  {'action':'assert_text','contains':['Saved to Desktop'],'absent':['Not yet applied']},
  {'action':'drag_from_text','text':'Brightness','offset':[120,0],'drag_by':[50,0]},
  {'action':'assert_camera_hardware','id':9963776,'minimum':110,'maximum':140},
  discard,hardware,{'action':'assert_camera_pixels','path':'camera-live-saved-baseline.png'},*stop]
elif args.case=='footer':
 commands += [{'action':'hold','ops':['SetCameraControl']},dict(drag,keep_down=True),
  {'action':'capture','path':'camera-footer-queued.png'},
  {'action':'release'},hardware,{'action':'wait','seconds':.3},
  {'action':'capture','path':'camera-footer-held.png'},
  {'action':'assert_same_crop','paths':['camera-footer-queued.png','camera-footer-held.png'],'region':[780,735,160,40]},
  {'action':'key','keys':['Control_L','s']},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}},
  {'action':'pointer_release'},
  {'action':'capture','path':'camera-footer-released.png'},
  {'action':'click_text','text':'Save profile','region':[300,700,980,100]},
  {'action':'assert_camera_value','id':'9963776','minimum':150},
  {'action':'assert_ops','sequence':['SetCameraControl','SaveProfile'],'counts':{'SaveProfile':1,'ApplyDevice':0}},
  {'action':'drag_from_text','text':'Brightness','offset':[120,0],'drag_by':[50,0]},
  discard,hardware,*stop]
elif args.case=='navigation':
 commands += [drag,hardware,{'action':'route','query':'gear'},
  {'action':'assert_preview','counts':{'active':0,'stopped':1}},
  {'action':'route','query':'streamcam image'},discard,original,
  {'action':'assert_text','contains':['Start preview']},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}}]
elif args.case=='disconnect':
 commands += [drag,hardware,{'action':'devices','ids':['qa-headset']},
  {'action':'assert_text','contains':['Device disconnected']},discard,
  {'action':'assert_text','contains':['Restore camera before discarding','connection changed']},
  {'action':'click_text','text':'Keep editing'},
  {'action':'devices','ids':['qa-headset','qa-camera']},discard,
  {'action':'assert_text','contains':['Restore camera before discarding','connection changed']},
  {'action':'click_text','text':'Leave camera changes and discard'},hardware,
  {'action':'assert_preview','counts':{'active':0}},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}}]
elif args.case=='compact':
 commands += [{'action':'resize','width':940,'height':640},
  {'action':'move','x':850,'y':490},{'action':'scroll','count':35},
  {'action':'assert_text','contains':['Zoom, Absolute','Stop preview']},
  {'action':'drag_from_text','text':'Zoom, Absolute','offset':[120,0],'drag_by':[130,0]},
  {'action':'assert_camera_hardware','id':10094861,'minimum':250,'maximum':330},
  {'action':'capture','path':'camera-live-compact.png'},
  {'action':'click_text','text':'Discard','region':[300,540,640,100]},
  {'action':'assert_camera_hardware','id':10094861,'value':100},*stop]
elif args.case=='modes':
 commands += [{'action':'move','x':1140,'y':570},{'action':'scroll','count':6},
  {'action':'assert_text','contains':['Framerate']},
  {'action':'click_text','text':'Aperture Priority Mode'},
  {'action':'click_text','text':'Manual Mode'},
  {'action':'assert_camera_hardware','id':10094849,'value':1},
  {'action':'drag_from_text','text':'Exposure Time, Absolute','offset':[150,0],'drag_by':[50,0]},
  {'action':'assert_camera_hardware','id':10094850,'different_from':250},
  discard,{'action':'assert_camera_hardware','id':10094850,'value':250},
  {'action':'assert_camera_hardware','id':10094849,'value':3},*stop]
elif args.case=='late':
 commands += [{'action':'hold','ops':['SetCameraControl']},dict(drag,hold_before_drag=.3),
  {'action':'release'},hardware,
  {'action':'click_text','text':'Save profile','region':[300,700,980,100]},
  {'action':'assert_camera_value','id':'9963776','minimum':150},
  {'action':'assert_ops','sequence':['SetCameraControl','SetCameraControl','SaveProfile'],'counts':{'SaveProfile':1,'ApplyDevice':0}},*stop]
elif args.case=='mode-baseline':
 commands += [{'action':'move','x':1140,'y':570},{'action':'scroll','count':6},
  {'action':'assert_camera_hardware','id':10094850,'value':10},
  {'action':'click_text','text':'Manual Mode'},{'action':'click_text','text':'Aperture Priority Mode'},
  {'action':'assert_camera_hardware','id':10094849,'value':3},
  {'action':'assert_camera_hardware','id':10094850,'value':25},discard,
  {'action':'assert_camera_hardware','id':10094849,'value':1},
  {'action':'assert_camera_hardware','id':10094850,'value':10},
  {'action':'assert_camera_writes','count':3},*stop]
elif args.case=='missed-reconnect':
 commands += [{'action':'hold','ops':['SetCameraControl']},dict(drag,hold_before_drag=.3),
  {'action':'camera_reconnect'},{'action':'release'},original,
  {'action':'assert_camera_writes','count':0},
  {'action':'assert_text','contains':['connection changed','Retry camera read']},
  {'action':'click_text','text':'Retry camera read','accent':True},
  {'action':'assert_preview','counts':{'opens':1,'cleanups':1,'stopped':1,'active':0}},
  {'action':'assert_text','contains':['Camera reconnected','Retry preview'],'absent':['Stop preview']},
  drag,hardware,discard,original,
  {'action':'assert_ops','sequence':['SetCameraControl','CameraControls','SetCameraControl'],
   'counts':{'CameraControls':1,'StartCameraPreview':1}},
  {'action':'click_text','text':'Retry preview'},
  {'action':'assert_preview','counts':{'opens':2,'active':1}},
  {'action':'click_text','text':'Stop preview'},
  {'action':'assert_preview','counts':{'opens':2,'cleanups':2,'stopped':2,'active':0}}]
elif args.case=='close':
 commands += [{'action':'click_text','text':'Brightness','offset':[219,0],'hold_before_release':0.15},
  hardware,{'action':'chrome','button':'close'},
  {'action':'assert_text','contains':['Unsaved changes','Discard and close']},
  {'action':'locate_text','text':'Discard and close'},
  {'action':'hold','ops':['AutomaticReadDevice'],'device_id':'qa-close-camera'},
  {'action':'connect_fixture_camera','id':'qa-close-camera'},
  {'action':'assert_auto_reads','minimum':{'qa-close-camera':1},'timeout':5},
  {'action':'click_last_text_target','hold_before_release':0.08},
  {'action':'capture','path':'camera-restore-before-close.png'},
  {'action':'release'},
  {'action':'assert_closed'},original,{'action':'assert_preview','counts':{'active':0}},
  {'action':'assert_ops','sequence':['SetCameraControl','AutomaticReadDevice','SetCameraControl'],
   'counts':{'SetCameraControl':2,'SaveProfile':0,'ApplyDevice':0}}]
elif args.case=='processing':
 def switch_labels(wide_range, stabilization):
  return [
   {'action':'assert_text','contains':[wide_range],'region':[1018,438,75,27]},
   {'action':'assert_text','contains':[stabilization],'region':[1018,494,75,27]},
  ]
 commands += [
  {'action':'assert_text','contains':['IMAGE PROCESSING','Wide dynamic range','Image stabilization','HDR sensor mode','Stop preview'],
   'absent':['HDR and stabilization']},
  *switch_labels('Off','Off'),
  {'action':'click_text','text':'Sensor default'},
  {'action':'click_text','text':'Multi-exposure'},
  {'action':'assert_camera_hardware','id':0x009a0924,'value':3},
  {'action':'click_text','text':'Wide dynamic range','offset':[108,0]},
  {'action':'assert_camera_hardware','id':0x009a0915,'value':1},
  *switch_labels('On','Off'),
  {'action':'capture','path':'camera-processing.png'},
  {'action':'click_text','text':'Image stabilization','offset':[108,0]},
  {'action':'assert_camera_hardware','id':0x009a0916,'value':1},
  *switch_labels('On','On'),
  discard,{'action':'assert_camera_hardware','id':0x009a0924,'value':0},
  {'action':'assert_camera_hardware','id':0x009a0915,'value':0},
  {'action':'assert_camera_hardware','id':0x009a0916,'value':0},
  *switch_labels('Off','Off'),
  {'action':'assert_camera_writes','count':6},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}},*stop]
elif args.case=='mode-uncertain':
 commands += [
  {'action':'camera_live_fixture','mode':'uncertain'},
  {'action':'click_text','text':'Wide dynamic range','offset':[108,0]},
  {'action':'assert_camera_hardware','id':0x009a0915,'value':1},
  {'action':'assert_text','contains':['Camera change could not be confirmed','Retry camera read','Stop preview']},
  {'action':'camera_live_fixture','mode':'normal'},
  {'action':'click_text','text':'Retry camera read','accent':True},
  {'action':'assert_text','contains':['Wide dynamic range','Stop preview']},
  discard,{'action':'assert_camera_hardware','id':0x009a0915,'value':0},
  {'action':'assert_text','contains':['Changes preview immediately','Stop preview'],
   'absent':['A dependent camera baseline could not be verified']},
  {'action':'capture','path':'camera-mode-discard-recovered.png'},
  {'action':'assert_camera_writes','count':2},
  {'action':'assert_preview','counts':{'active':1}},
  {'action':'assert_ops','sequence':['SetCameraControl','CameraControls','SetCameraControl'],
   'counts':{'CameraControls':1,'SetCameraControl':2,'SaveProfile':0,'ApplyDevice':0}},*stop]
elif args.case=='stabilization':
 commands += [
  {'action':'assert_text','contains':['IMAGE PROCESSING','Image stabilization','Zoom, Absolute','Stop preview']},
  {'action':'assert_camera_hardware','id':0x009a090d,'value':350},
  {'action':'click_text','text':'Image stabilization','offset':[108,0]},
  {'action':'assert_camera_hardware','id':0x009a0916,'value':1},
  {'action':'assert_camera_hardware','id':0x009a090d,'value':180},
  {'action':'assert_preview','counts':{'active':1}},
  {'action':'capture','path':'streamcam-stabilization.png'},
  discard,{'action':'assert_camera_hardware','id':0x009a0916,'value':0},
  {'action':'assert_camera_hardware','id':0x009a090d,'value':350},
  {'action':'assert_camera_writes','count':3},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}},*stop]
elif args.case in ('hdr','brio-hdr'):
 hdr_id=0x0098091c
 toggle={'action':'click_text','text':'HDR','offset':[108,0]}
 commands += [
  {'action':'assert_text','contains':['IMAGE PROCESSING','HDR','Stop preview'],'absent':['Backlight Compensation']},
  {'action':'assert_camera_hardware','id':hdr_id,'value':0},
  toggle,{'action':'assert_camera_hardware','id':hdr_id,'value':1},
  {'action':'capture','path':'brio-hdr.png' if args.case=='brio-hdr' else 'streamcam-hdr.png'},
  discard,{'action':'assert_camera_hardware','id':hdr_id,'value':0},
  toggle,{'action':'assert_camera_hardware','id':hdr_id,'value':1},
  {'action':'click_text','text':'Save profile','region':[300,700,980,100]},
  {'action':'assert_camera_value','id':str(hdr_id),'minimum':1,'maximum':1},
  toggle,{'action':'assert_camera_hardware','id':hdr_id,'value':0},
  discard,{'action':'assert_camera_hardware','id':hdr_id,'value':1},
  {'action':'assert_camera_writes','count':5},
  {'action':'assert_preview','counts':{'active':1}},
  {'action':'assert_ops','sequence':['SetCameraControl','SetCameraControl','SetCameraControl','SaveProfile','SetCameraControl','SetCameraControl'],
   'counts':{'SetCameraControl':5,'SaveProfile':1,'ApplyDevice':0}},*stop]
elif args.case=='mx-brio-image':
 controls=[('Tint',0x10000002,50),('Vibrance',0x10000004,128),
           ('Exposure compensation',0x10000003,128),('White balance warmth',0x10000005,62)]
 commands += [{'action':'assert_text','contains':['Tint','Vibrance','Exposure compensation','White balance warmth','Stop preview']}]
 for label,control_id,baseline in controls:
  commands += [{'action':'assert_camera_hardware','id':control_id,'value':baseline},
   {'action':'drag_from_text','text':label,'offset':[120,0],'drag_by':[100,0]},
   {'action':'assert_camera_hardware','id':control_id,'minimum':baseline+1}]
 commands += [{'action':'capture','path':'mx-brio-image-controls.png'},discard]
 for _,control_id,baseline in controls:
  commands += [{'action':'assert_camera_hardware','id':control_id,'value':baseline}]
 commands += [
  {'action':'drag_from_text','text':'Tint','offset':[120,0],'drag_by':[100,0]},
  {'action':'assert_camera_hardware','id':0x10000002,'minimum':51},
  {'action':'click_text','text':'Save profile','region':[300,700,980,100]},
  {'action':'assert_camera_value','id':str(0x10000002),'minimum':51,'maximum':100},
  {'action':'drag_from_text','text':'Tint','offset':[200,0],'drag_by':[-100,0]},
  {'action':'assert_camera_hardware','id':0x10000002,'maximum':50},discard,
  {'action':'assert_camera_hardware','id':0x10000002,'minimum':51},
  {'action':'assert_preview','counts':{'active':1}},
  {'action':'assert_ops','sequence':['SetCameraControl','SaveProfile','SetCameraControl'],'counts':{'SaveProfile':1,'ApplyDevice':0}},*stop]
elif args.case=='show-mode':
 show_mode, fov, zoom = 0x10000006, 0x10000001, 0x009a090d
 commands += [
  {'action':'assert_text','contains':['Show mode','Field of view','Zoom, Absolute','Stop preview']},
  {'action':'assert_camera_hardware','id':show_mode,'value':0},
  {'action':'assert_camera_hardware','id':fov,'value':78},
  {'action':'assert_camera_hardware','id':zoom,'value':350},
  {'action':'click_text','text':'Show mode','offset':[108,0]},
  {'action':'assert_camera_hardware','id':show_mode,'value':1},
  {'action':'assert_camera_hardware','id':fov,'value':65},
  {'action':'assert_camera_hardware','id':zoom,'value':100},
  {'action':'assert_preview','counts':{'active':1}},
  {'action':'capture','path':'mx-brio-show-mode.png'},
  discard,
  {'action':'assert_camera_hardware','id':show_mode,'value':0},
  {'action':'assert_camera_hardware','id':fov,'value':78},
  {'action':'assert_camera_hardware','id':zoom,'value':350},
  {'action':'assert_camera_writes','count':4},
  {'action':'assert_preview','counts':{'active':1}},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SaveProfile':0,'ApplyDevice':0}},*stop]
elif args.case=='show-mode-sync':
 fov, zoom = 0x10000001, 0x009a090d
 commands += [
  {'action':'assert_auto_reads','minimum':{'qa-camera':2},'timeout':5},
  {'action':'camera_external_framing','fov':65,'zoom':175},
  {'action':'assert_text','contains':['65','175','Stop preview'],'timeout_seconds':10},
  {'action':'assert_ops','sequence':[],'counts':{'SetCameraControl':0,'SaveProfile':0,'ApplyDevice':0}},
  {'action':'click_text','text':'65°'},
  {'action':'click_text','text':'90°'},
  {'action':'assert_camera_hardware','id':fov,'value':90},
  {'action':'camera_external_framing','fov':78,'zoom':205,'after_verified_write':1},
  {'action':'assert_text','contains':['Camera currently 78','205','Stop preview'],'timeout_seconds':10},
  {'action':'capture','path':'mx-brio-show-mode-current.png'},
  discard,
  {'action':'assert_text','contains':['Restore camera before discarding','changed externally'],'timeout_seconds':5},
  {'action':'assert_camera_hardware','id':fov,'value':78},
  {'action':'assert_camera_hardware','id':zoom,'value':205},
  {'action':'assert_camera_writes','count':1},
  {'action':'click_text','text':'Leave camera changes and discard'},
  {'action':'assert_preview','counts':{'active':1}},
  *stop,
  {'action':'route','query':'gear'},
  {'action':'assert_auto_reads_quiet','device_id':'qa-camera','seconds':2.5},
  {'action':'assert_ops','sequence':['SetCameraControl'],'counts':{'SetCameraControl':2,'SaveProfile':0,'ApplyDevice':0}}]
commands += [{'action':'quit'}]
(args.out/'commands.jsonl').write_text(''.join(json.dumps(c)+'\n' for c in commands))
