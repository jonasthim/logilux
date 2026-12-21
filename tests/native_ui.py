#!/usr/bin/env python3
"""Isolated native UI fixture. No real device, microphone or user-state access.

Requires Xvfb, ImageMagick, python3-xlib, libXtst and Tesseract English data.
JSON-lines commands arrive on stdin; capture paths are relative to target/native-ui.
"""
import ctypes,json,os,subprocess,time,uuid,sys,socket,threading,copy,tempfile,csv,io,shutil
from Xlib import display as xd,X,XK
from Xlib.ext import xtest
from native_text import contains_text, find_text, find_sparse_text
from native_session import NativeSession, managed_x11_window
from preview_fixture import PreviewFixture
for command in ["Xvfb","import","tesseract"]:assert shutil.which(command),f"Install {command} before running native QA"
assert "eng" in subprocess.check_output(["tesseract","--list-langs"],text=True).splitlines(),"Install tesseract English data or set TESSDATA_PREFIX"
ctypes.CDLL("libXtst.so.6");ctypes.CDLL("libX11.so.6")
from pathlib import Path
root=Path(__file__).resolve().parents[1]
import re
build_version=re.search(r'^version = "([0-9.]+)"', (root/'Cargo.toml').read_text(), re.M)[1]
protocol_version=int(re.search(r"^pub const VERSION: u32 = ([0-9]+);", (root/'src/protocol.rs').read_text(), re.M)[1])
profile_schema=int(re.search(r"^pub const PROFILE_SCHEMA: u32 = ([0-9]+);", (root/'src/model.rs').read_text(), re.M)[1])
# Explicit reference overrides belong only to this private QA server.
build_version=os.environ.get('LOGILUX_UI_FIXTURE_VERSION',build_version)
protocol_version=int(os.environ.get('LOGILUX_UI_FIXTURE_IPC',protocol_version))
qa=root/os.environ.get('LOGILUX_UI_OUT','target/native-ui');qa.mkdir(parents=True,exist_ok=True);state=Path(tempfile.mkdtemp(prefix='logilux-ui-',dir='/tmp'));state.chmod(0o700)
# All values in this private IPC fixture are synthetic, never user inventory.
snapshot={'audio':[{'name':'qa_output','description':'Headset output (fixture)','volume':65,'muted':False,'device_id':'qa-headset','volume_target':{'index':7,'serial':91}}],'macro_status':None}
profile={'schema_version':profile_schema,'id':str(uuid.uuid4()),'name':'Desktop','application':None,'persistent':False,'revision':1,'devices':{},'bindings':{}}
settings={'dpi':[400,800,1600,3200],'active_dpi':1,'report_rate':1000,'lighting':{'effect':'Static','color':[210,246,90],'brightness':100,'period_ms':3000},'headset':{'sidetone':40,'sleep_minutes':15,'volume':70,'microphone_gain':70,'microphone_muted':False},'eq':[0.]*10,'onboard_eq':[0]*5,'camera':{},'voice':{'blue_voice':next(p['settings'] for p in json.loads((root/'assets/bluevoice/pro-x2-presets.json').read_text()) if p['name']=='Broadcaster 1'),'high_pass':{'enabled':False,'cutoff_hz':60.},'eq':[0.]*10,'gate_db':-48.,'threshold_db':-18.,'ratio':3.,'bypass':False}}
models=json.loads((root/'data/device-catalog.json').read_text())['models']
def device(usb,kind,name):
 m=next((m for m in models if usb in m['usb_ids']),None)
 return {'id':'qa-'+kind.lower(),'model_id':m['model_id'] if m else 'fixture','name':name,'kind':kind,'usb_id':usb,'hid_path':'/dev/fixture-only','capabilities':m['capabilities'] if m else [],'status':'Receiver detected' if kind=='HEADSET' else 'Detected','battery':None}
headset=device('046d:0af7','HEADSET','PRO X 2 LIGHTSPEED');camera=device('046d:0893','CAMERA','StreamCam')
if os.environ.get('QA_MODE')=='firmware_versions':
 camera.update(id='046d:0893:usb-path::devices/fixture-streamcam',hid_path=None)
if os.environ.get('QA_MODE')=='mx_brio_firmware':
 camera=device('046d:0944','CAMERA','MX Brio')
 camera.update(id='046d:0944:usb-path::devices/fixture-mx-brio',hid_path=None)
if os.environ.get('QA_MODE')=='firmware_updates':
 headset.update(id='046d:0af7:usb-path::devices/fixture',name='Fixture USB Headset')
 camera=device('046d:086b','CAMERA','Fixture BRIO 4K Stream')
 camera.update(id='046d:086b:usb-path::devices/fixture-camera',hid_path=None)
mouse=device('046d:409f','MOUSE','G502 X LIGHTSPEED');keyboard=device('046d:c33c','KEYBOARD','G513');wheel=device('046d:c266','WHEEL','G923')
firmware_update_state={'state':'available','installed':'1.42','versions':['1.43','1.44']}
firmware_approval=None
headset_state={'battery':74,'charging':False,'sidetone':40,'sleep_minutes':15,'diagnostics':[],'onboard_eq':[{'frequency':f,'gain':g,'q':2} for f,g in zip([80,240,750,2200,6600],[7,4,0,3,6])]}
if os.environ.get('QA_MODE') in ('g522_battery','g522_battery_saver','g522_firmware','g522_mic_mute','g522_mic_led','g522_audio_prompts','g522_sidetone','g522_sleep','g522_sleep_only','g522_parametric','g522_presets','g522_lighting','g522_animated_lighting','g522_signature_lighting','g522_signature_states','g522_stored_custom'):
 headset.update(device('046d:0b19' if os.environ.get('QA_G522_WIRED')=='1' else '046d:0b18','HEADSET','G522 LIGHTSPEED'))
 if headset['usb_id']=='046d:0b19':headset['status']='Wired headset detected'
 headset_state.update(battery=73,charging=True,sidetone=44 if os.environ.get('QA_MODE') in ('g522_sidetone','g522_sleep','g522_parametric','g522_presets') else None,sleep_minutes=35 if os.environ.get('QA_MODE') in ('g522_sleep','g522_sleep_only','g522_parametric','g522_presets') else None,onboard_eq=None)
if os.environ.get('QA_MODE')=='g522_battery_saver' and os.environ.get('QA_G522_BATTERY_SAVER_MISSING')!='1':
 headset_state['battery_saver']=False
if os.environ.get('QA_MODE')=='g522_mic_mute':
 headset_state.update(mic_led=True,hardware_mic_muted=True)
if os.environ.get('QA_MODE')=='g522_mic_led':
 headset_state['mic_led']=False
if os.environ.get('QA_MODE')=='g522_audio_prompts':
 headset_state.update(prompt_frequency='Enabled',prompt_sound={'current':'Tones','available':['Tones','EnglishVoice1','EnglishVoice2']})
if os.environ.get('QA_MODE') in ('g522_parametric','g522_presets'):
 headset_state['onboard_parametric_slots']={'active':0,'factory_per_context':int(os.environ.get('QA_MODE')=='g522_presets'),'custom_per_context':1,'contexts':1}
 headset_state['onboard_parametric_eq']={'slot':0,'bands':[{'frequency_hz':f,'gain_steps':20 if i==1 else 0,'q_steps':22} for i,f in enumerate((20,50,125,250,500,1000,2500,5000,10000,20000))]}
 if os.environ.get('QA_MODE')=='g522_presets':
  headset_state['onboard_parametric_names']={'0':'Reference','1':'Custom Mix'}

if os.environ.get('QA_MODE')=='g522_lighting':
 headset_state['lighting']={'location':4660,'effects':{'0':1,'4':7},'current':[0,0,0,35,100,150,0,0,0,0]}
if os.environ.get('QA_MODE')=='g522_animated_lighting':
 headset_state['lighting']={'location':4660,'effects':{'0':1,'1':14,'2':127,'3':7,'4':7,'5':0},'current':[0,0,1,80,11,184,100,0,0,0]}

if os.environ.get('QA_MODE')=='g522_signature_lighting':
 headset_state['lighting']={'location':4660,'effects':{'0':1,'4':7},'current':[0,0,4,0,184,252,255,0,171,100]}
 if os.environ.get('QA_G522_LIGHTING_MISSING')=='1':
  headset_state.pop('lighting')

if os.environ.get('QA_MODE')=='g522_stored_custom':
 headset_state['lighting']={'location':4660,'effects':{'0':1,'5':0},'current':[0,0,0,35,100,150,0,0,0,0],'custom_name':'My RGB'}

if os.environ.get('QA_MODE')=='g522_signature_states':
 headset_state['signature_lighting']={kind:{'flags':flags,'settings':{'enabled':True,'color':[0,184,252],'secondary_color':[255,0,171],'brightness':brightness}} for kind,flags,brightness in [('Startup',7,100),('Shutdown',7,100),('Passive',3,50)]}

def mixer_reading(numid,count,maximum,raw):
 return {'numid':numid,'count':count,'min':0,'max':maximum,'step':1,'raw':raw}
receiver_mic={'connection':[7,42,29710],'gain_raw':mixer_reading(6,1,74,[74,0]),'switch_raw':mixer_reading(5,1,1,[1,0]),'gain':100,'muted':False,'partly_muted':False}
usb_mic_levels={headset['id']:receiver_mic}

controls=json.loads((root/'tests/fixtures/ui-camera.json').read_text())
if os.environ.get('QA_CAMERA_PROCESSING')=='1':
 camera['name']='Camera fixture'
 brightness=next(c for c in controls if c['id']==9963776)
 controls=[
  brightness,
  dict(id=0x009a0915,name='Wide dynamic range',kind=2,minimum=0,maximum=1,step=1,default=0,current=0,flags=0,menu={}),
  dict(id=0x009a0916,name='Image stabilization',kind=2,minimum=0,maximum=1,step=1,default=0,current=0,flags=0,menu={}),
  dict(id=0x009a0924,name='HDR sensor mode',kind=3,minimum=0,maximum=3,step=1,default=0,current=0,flags=0,
       menu={0:'Sensor default',3:'Multi-exposure'}),
 ]
if os.environ.get('QA_CAMERA_HDR')=='1':
 if os.environ.get('QA_CAMERA_BRIO_HDR')=='1':
  camera.update(device('046d:086b','CAMERA','BRIO 4K STREAM'),hid_path=None)
 brightness=next(c for c in controls if c['id']==9963776)
 hdr=next(c for c in controls if c['id']==0x0098091c)
 hdr.update(name='HDR',kind=2)
 controls=[brightness,hdr]
if os.environ.get('QA_CAMERA_MX_IMAGE')=='1':
 camera.update(device('046d:0944','CAMERA','MX Brio'),hid_path=None)
 brightness=next(c for c in controls if c['id']==9963776)
 controls=[brightness,*[dict(id=control_id,name=name,kind=1,minimum=0,maximum=maximum,step=1,default=default,current=current,flags=0,menu={})
  for control_id,name,maximum,default,current in [
   (0x10000002,'Tint',100,50,50),(0x10000003,'Exposure compensation',255,128,128),
   (0x10000004,'Vibrance',255,128,128),(0x10000005,'White balance warmth',100,50,62)]]]
if os.environ.get('QA_CAMERA_SHOW_MODE')=='1':
 camera.update(device('046d:0944','CAMERA','MX Brio'),hid_path=None)
 brightness=next(c for c in controls if c['id']==9963776)
 zoom=next(c for c in controls if c['id']==0x009a090d)
 zoom['current']=350
 controls=[brightness,zoom,
  dict(id=0x10000001,name='Field of view',kind=3,minimum=65,maximum=90,step=1,default=90,current=78,flags=0,menu={65:'65°',78:'78°',90:'90°'}),
  dict(id=0x10000006,name='Show mode',kind=2,minimum=0,maximum=1,step=1,default=0,current=int(os.environ.get('QA_CAMERA_SHOW_MODE_ACTIVE','0')),flags=0,menu={})]
if os.environ.get('QA_CAMERA_STABILIZATION')=='1':
 zoom=next(c for c in controls if c['id']==0x009a090d)
 brightness=next(c for c in controls if c['id']==9963776)
 zoom['current']=350
 controls=[brightness,zoom,dict(id=0x009a0916,name='Image stabilization',kind=2,minimum=0,maximum=1,step=1,default=0,current=0,flags=0,menu={})]
if os.environ.get('QA_CAMERA_MANUAL')=='1':
 next(c for c in controls if c['id']==10094849)['current']=1
 exposure=next(c for c in controls if c['id']==10094850);exposure['current']=10;exposure['flags']&=~0x10
profile['devices']={headset['id']:copy.deepcopy(settings),camera['id']:copy.deepcopy(settings)}
if os.environ.get('QA_MODE')=='g522_battery_saver' and os.environ.get('QA_G522_BATTERY_SAVER_MISSING')=='1':
 profile['devices'][headset['id']]['headset']['battery_saver']=True
if os.environ.get('QA_MODE')=='g522_signature_lighting' and os.environ.get('QA_G522_LIGHTING_MISSING')=='1':
 profile['devices'][headset['id']]=dict(settings,lighting_zones={'0':{'location':4660,'lighting':dict(settings['lighting'],effect='Signature',color=[0,184,252],secondary_color=[255,0,171])}})
if os.environ.get('QA_MODE')=='g522_presets':
 profile['devices'][headset['id']]['onboard_eq']=None
 profile['devices'][headset['id']]['onboard_parametric_eq']=copy.deepcopy(headset_state['onboard_parametric_eq'])
 profile['devices'][headset['id']]['onboard_parametric_eq']['slot']=1
 if os.environ.get('QA_G522_FACTORY_BANDS_MISSING')=='1':
  headset_state['onboard_parametric_eq']=None
demo_macro={'id':str(uuid.uuid4()),'revision':1,'name':'Push to mute','mode':'Once','steps':[{'KeyDown':57},{'Delay':50},{'KeyUp':57}]}
snapshot['macros']=[demo_macro]
snapshot.update(profiles=[profile],selected=profile['id'],persistent_profile=None,devices=[headset,camera],hidpp_states={},audio_sources=[{'name':'qa_input','description':("G522 LIGHTSPEED input (fixture)" if os.environ.get('QA_MODE')=='g522_mic_mute' else "PRO X 2 LIGHTSPEED input (fixture)"),'monitor':False,'processed':False,'target':'qa-node','serial':31,'association':{'device_id':'qa-headset','serial':31}}],diagnostics=[],voice={'phase':'','input':'','output':'','frames':0,'peak':0.,'error':None})
snapshot['playback']={'phase':'Stopped','owner':None,'output':'','target':None,'gains':[0.]*10,'frames':0,'peak':0.,'error':None}
microphone_poll_peak=None
receiver=dict(device('046d:c539','RECEIVER','Fixture LIGHTSPEED Receiver'),model_id='fixture')
pairing_session=os.environ.get('QA_MODE')=='pairing_session'
legacy_powerplay=pairing_session and os.environ.get('QA_LEGACY_POWERPLAY')=='1'
legacy_target=pairing_session and (os.environ.get('QA_LEGACY_TARGET')=='1' or legacy_powerplay)
legacy_choice={'model_id':'g305','name':'G305','activation':'power_cycle','method':'standard'}
legacy_paired_mouse={'slot':2,'wireless_pid':'4074','device_type':2,'name':'G305'}
if legacy_target:
 receiver.update(usb_id='046d:c53f',model_id='receiver_c53f')
if legacy_powerplay:
 receiver.update(usb_id='046d:c53a',model_id='receiver_c53a')
 legacy_choice={'model_id':'g703','name':'G703','activation':'power_cycle','method':'standard'}
 legacy_paired_mouse={'slot':2,'wireless_pid':'4070','device_type':2,'name':'G703'}
unpair_session=os.environ.get('QA_MODE')=='unpair_session'
modern_unpair=os.environ.get('QA_MODE')=='modern_receiver' and os.environ.get('QA_MODERN_REMOVE')=='1'
modern_pair=os.environ.get('QA_MODE')=='modern_receiver' and os.environ.get('QA_MODERN_PAIR')=='1'
modern_choice={'model_id':'g502x_lightspeed','name':'G502 X LIGHTSPEED','activation':'power_cycle','method':'dual'}
modern_paired_mouse={'slot':2,'wireless_pid':'409f','device_type':2,'name':'G502 X LIGHTSPEED'}
modern_high_rate=modern_pair and os.environ.get('QA_MODERN_PAIR_HIGH_RATE')=='1'
modern_powerplay=modern_pair and os.environ.get('QA_MODERN_PAIR_POWERPLAY')=='1'
modern_standard=modern_pair and (os.environ.get('QA_MODERN_PAIR_STANDARD')=='1' or modern_high_rate or modern_powerplay)
if modern_standard:
 modern_choice={'model_id':'pro_x_3_superstrike_wireless_mouse','name':'PRO X3 SUPERSTRIKE','activation':'power_cycle','method':'standard'}
 modern_paired_mouse={'slot':2,'wireless_pid':'40be','device_type':2,'name':'PRO X3 SUPERSTRIKE'}
if modern_high_rate:
 modern_choice={'model_id':'g305_x','name':'G305 X SUPERLIGHT','activation':'hold_connectivity','method':'standard'}
 modern_paired_mouse={'slot':2,'wireless_pid':'40bb','device_type':2,'name':'G305 X SUPERLIGHT'}
if modern_powerplay:
 modern_choice={'model_id':'g703','name':'G703','activation':'power_cycle','method':'standard'}
 modern_paired_mouse={'slot':2,'wireless_pid':'4070','device_type':2,'name':'G703'}
modern_choices=[modern_choice]
if modern_high_rate:
 modern_choices.extend({'model_id':model,'name':name,'activation':'power_cycle','method':'standard'} for model,name in [
  ('pro_2_wireless_mouse','PRO 2 LIGHTSPEED'),
  ('pro_x_2_compact_wireless_mouse','PRO X SUPERLIGHT 2c'),
  ('pro_x_2_superstrike_wireless_mouse','PRO X2 SUPERSTRIKE'),
  ('pro_x_2_wireless_mouse','PRO X SUPERLIGHT 2'),
  ('pro_x_r_wireless_mouse','PRO X SUPERLIGHT 2 DEX')])
if modern_powerplay or legacy_powerplay:
 modern_choices=[{'model_id':model,'name':name,'activation':'hold_connectivity' if model=='g309' else 'power_cycle','method':'standard'} for model,name in [
  ('g309','G309 LIGHTSPEED'),('g502_wireless','G502 LIGHTSPEED'),('g502x_lightspeed','G502 X LIGHTSPEED'),
  ('g502x_plus','G502 X PLUS'),('g502x_wl','G502 X PLUS MILLENNIUM FALCON™'),('g703','G703'),
  ('g703_hero','G703 LIGHTSPEED'),('g903','G903'),('g903_hero','G903 LIGHTSPEED'),('pro_2_wireless_mouse','PRO 2 LIGHTSPEED'),
  ('pro_wireless_mouse','PRO WIRELESS'),('pro_x_1_superstrike_wireless_mouse','PRO X1 SUPERSTRIKE'),
  ('pro_x_2_compact_wireless_mouse','PRO X SUPERLIGHT 2c'),('pro_x_2_superstrike_wireless_mouse','PRO X2 SUPERSTRIKE'),
  ('pro_x_2_wireless_mouse','PRO X SUPERLIGHT 2'),('pro_x_r_wireless_mouse','PRO X SUPERLIGHT 2 DEX'),('pro_x_wireless_mouse','PRO X SUPERLIGHT')]]
legacy_choices=modern_choices if legacy_powerplay else [legacy_choice]
pairing_approval=None
paired_fixture_mouse={'slot':2,'wireless_pid':'40ab','device_type':2,'name':'Fixture Mouse'}
paired_fixture_other={'slot':7,'wireless_pid':'4028','device_type':1,'name':'Fixture Keyboard'}
pairing_slots=[paired_fixture_mouse,paired_fixture_other] if unpair_session else []
if os.environ.get('QA_MODE')=='pairing_inventory' or pairing_session or unpair_session:
 snapshot.update(devices=[headset,receiver])
modern_extended=os.environ.get('QA_MODE')=='modern_receiver' and os.environ.get('QA_MODERN_EXTENDED')=='1'
if os.environ.get('QA_MODE')=='modern_receiver':
 receiver.update(usb_id='046d:0000',name='Fixture Modern Receiver',hidpp={'index':255,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None})
 if os.environ.get('QA_MODERN_OVERLAP')=='1':
  receiver.update(usb_id='046d:c541',model_id='receiver_c541')
 if os.environ.get('QA_RECEIVER_CATALOGUE')=='1':
  receiver.update(usb_id='046d:c54f',model_id='receiver_c54f',name='PRO LIGHTSPEED receiver')
 snapshot.update(devices=[headset,receiver])
 modern_pairing={'kind':'RECEIVER','pairing':{'feature_version':2,'capability_byte':160,'information_bytes':[18,52,2,0,0,0,1],'pairing_slots':2},'pairing_inventory':[paired_fixture_mouse,{'slot':7,'wireless_pid':'4029','device_type':1,'name':'Extended Keys' if modern_extended else 'Sleeping Keys'}]}
 if modern_pair:
  receiver.update(usb_id='046d:c541',model_id='receiver_c541')
  modern_pairing['pairing_inventory']=[paired_fixture_other]
  if modern_standard:
   product='c53a' if modern_powerplay else 'c54d' if modern_high_rate else 'c54f'
   receiver.update(usb_id='046d:'+product,model_id='receiver_'+product)
   modern_pairing['pairing']['pairing_slots']=1
   modern_pairing['pairing']['information_bytes'][2]=1
   modern_pairing['pairing_inventory']=[]
 if modern_extended:
  extended_identity='01020307040506070809'
  extended_child=dict(receiver,id=f"{receiver['id']}:hidpp:7:{extended_identity}",model_id='',name='Extended Keys · receiver slot 7',kind='KEYBOARD',capabilities=[])
  extended_child['hidpp']=dict(receiver['hidpp'],index=7,parent_id=receiver['id'],identity=extended_identity)
  extended_state={'kind':'KEYBOARD','name':'Extended Keys','identity':extended_identity,'battery':{'percent':73,'charging':False,'level':None}}
  def extended_probe(target):
   if target['id']==extended_child['id']:
    return [{'device':extended_child,'state':extended_state}]
   assert target['id']==receiver['id'], target
   if not any(row['id']==extended_child['id'] for row in snapshot['devices']):
    snapshot['devices']=[*snapshot['devices'],extended_child]
   return [{'device':receiver,'state':modern_pairing},{'device':extended_child,'state':extended_state}]
if os.environ.get('QA_MODE')=='dpi_steps':
 mouse['hidpp']={'index':255,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 profile['devices'][mouse['id']]=dict(settings,dpi=[777,400,1200,3000],active_dpi=0)
 dpi_state={'dpi':{'current':400,'default':400,'values':[400,750,1200,3000],'sensor_count':1,'extended':False,'y_values':[]}}
 if os.environ.get('QA_DPI_DUAL_AXIS')=='1':
  dpi_state['dpi'].update(current=750,values=[400,750,1200,3000,4200],extended=True,y_current=400,y_values=[400,1200,4200])
 snapshot.update(devices=[mouse])
if os.environ.get('QA_MODE') in ('profile_gaming_keys','profile_mouse_buttons'):
 keyboard=device('046d:c33e','KEYBOARD','G915')
 keyboard['hidpp']={'index':255,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 snapshot['devices'].append(keyboard)
if os.environ.get('QA_MODE')=='profile_mouse_buttons':
 mouse=device('046d:c08b','MOUSE','G502 HERO')
 mouse['hidpp']={'index':255,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 snapshot['devices'].append(mouse)
if os.environ.get('QA_MODE')=='litra_light':
 light=device('046d:c900','ILLUMINATION_LIGHT','LITRA GLOW')
 light['hidpp']={'index':255,'reports':{'short':False,'long':True,'very_long':False},'parent_id':None,'identity':None}
 light_state={'illumination':{'current':{'enabled':False,'brightness_lm':45,'temperature_kelvin':3500},'brightness':{'minimum':20,'maximum':250,'step':1},'temperature':{'minimum':2700,'maximum':6500,'step':100}}}
 if os.environ.get('QA_LITRA_LIMITED')=='1':light_state['illumination']['brightness']['maximum']=30
 profile['devices'][light['id']]=copy.deepcopy(settings)
 snapshot.update(devices=[light,camera])
if os.environ.get('QA_MODE') in ('lighting_effects','lighting_zones'):
 mouse['hidpp']={'index':255,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 profile['devices'][mouse['id']]=copy.deepcopy(settings)
 wave_available=os.environ.get('QA_LIGHTING_WAVE')=='1'
 mixed_cycle=os.environ.get('QA_LIGHTING_MIXED_CYCLE')=='1'
 profile['devices'][mouse['id']]['lighting'].update(effect='Static' if wave_available or os.environ.get('QA_MODE')=='lighting_zones' else 'Wave',brightness=50,period_ms=20000)
 if mixed_cycle:
  profile['devices'][mouse['id']]['lighting'].update(effect='Cycle',saturation=60)
 second_zone_effects=[0,1,10]
 if wave_available:
  second_zone_effects.extend([0x16,0x15])
 else:
  second_zone_effects.append(0x04)
 lighting_state={'lighting':{'feature_id':0x8070,'readable':True,'zones':[
  {'index':index,'location':index+1 if os.environ.get('QA_MODE')=='lighting_zones' else index,'effects':[{'id':effect,'index':i} for i,effect in enumerate(effects)]}
  for index,effects in enumerate([[0,1,3,0x16]+([0x15] if wave_available and not mixed_cycle else []),second_zone_effects])]}}
 lighting_applies=[]
 snapshot.update(devices=[mouse])
if os.environ.get('QA_MODE') in ('wheel_readback','wheel_range','wheel_range_profile','wheel_pedals','wheel_inputs','wheel_centering','wheel_tuning','wheel_filter','wheel_profiles','wheel_profile_rename','wheel_brake_force','wheel_onboard_tuning','wheel_calibration','wheel_combined_pedals','wheel_lighting','wheel_rgb_slot','wheel_pedal_curve','wheel_accessory','wheel_firmware'):
 g29=device('046d:c24f','STEERING_WHEEL','G29')
 if os.environ.get('QA_MODE') in ('wheel_tuning','wheel_filter','wheel_profiles','wheel_profile_rename','wheel_brake_force','wheel_onboard_tuning','wheel_calibration','wheel_combined_pedals','wheel_lighting','wheel_rgb_slot','wheel_pedal_curve','wheel_accessory','wheel_firmware'):
  g29=dict(device('046d:c276','STEERING_WHEEL','RS50 DRIVE'),model_id='rs50_base_drive',capabilities=[])
 g920=dict(device('046d:c262','STEERING_WHEEL','G920'),id='qa-g920')
 if os.environ.get('QA_MODE') in ('wheel_filter','wheel_lighting','wheel_rgb_slot','wheel_pedal_curve','wheel_accessory','wheel_firmware'):
  g920=dict(device('046d:c272','STEERING_WHEEL','PRO Racing Wheel'),id='qa-g920',model_id='pro_racing_wheel',capabilities=[])
 if os.environ.get('QA_MODE')=='wheel_brake_force':
  g920=dict(device('046d:c272','STEERING_WHEEL','RS50 compatibility'),id='qa-g920',model_id='rs50_base_drive',capabilities=[])
 snapshot.update(devices=[g29,g920],wheels={
  g29['id']:{'range_degrees':540,'pedal_mode':'accelerator_brake'},
  g920['id']:{'range_degrees':900,'pedal_mode':None},
 })
 if os.environ.get('QA_MODE') in ('wheel_range','wheel_range_profile','wheel_pedals'):
  snapshot['wheels'][g29['id']]['range_control']={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':900}
 if os.environ.get('QA_MODE')=='wheel_pedals':
  snapshot['wheels'][g29['id']]['pedal_control']={'connection':[1,2,3,4,5,7],'accelerator_clutch':True}
 if os.environ.get('QA_MODE') in ('wheel_lighting','wheel_rgb_slot'):
  desktop_lighting={'effect':3,'active_slot':2,'profile_slot':None,'effect_connection':[1,2,3,4,5,61],'slot_connection':[1,2,3,4,5,62]}
  onboard_lighting={'effect':1,'active_slot':2,'profile_slot':3,'effect_connection':[1,2,3,4,5,61],'slot_connection':None}
  desktop_brightness={'led_brightness':{'connection':[1,2,3,4,5,60],'value':70,'maximum':100}}
  onboard_brightness={'led_brightness':{'connection':[1,2,3,4,5,60],'value':60,'maximum':100,'profile_slot':3}}
  snapshot['wheels'][g29['id']].update(pedal_mode=None,profile={'slot':0,'connection':[1,2,3,4,5,20]},range_control={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':1080},tuning=desktop_brightness,lighting_effect=desktop_lighting)
  snapshot['wheels'][g920['id']]['tuning']={'led_brightness':{'connection':[1,2,3,4,6,60],'value':55,'maximum':100}}
  wheel_profile_names={'names':[{'slot':1,'name':'Road'},{'slot':3,'name':'Race'},{'slot':4,'name':'Rally'}],'control':None}
 if os.environ.get('QA_MODE')=='wheel_rgb_slot':
  desktop_lighting['effect']=7
  def rgb_slot(effect, name, direction, colors):
   return {'effect':dict(effect),'slot_identity':[1,2,3,4,5,62],'name':{'name':list(name.encode())+[0]*(8-len(name)),'connection':[1,2,3,4,5,63]},'pattern':{'direction':direction,'colors':colors,'direction_connection':[1,2,3,4,5,64],'colors_connection':[1,2,3,4,5,65]}}
  original_colors=[[17*i,17*(i+1),17*(i+2)] for i in range(1,11)]
  slot_three=rgb_slot(desktop_lighting,'Race 003',0,original_colors)
  slot_five=rgb_slot(dict(desktop_lighting,effect=9,active_slot=4),'Road 005',1,[[32,64,96]]*10)
  desktop_slots={7:slot_three,9:slot_five}
  snapshot['wheels'][g29['id']]['lighting_slot']=slot_three
 if os.environ.get('QA_MODE')=='wheel_pedal_curve':
  curve_access=[[1,2,3,4,5,71],[1,2,3,4,5,72],[1,2,3,4,5,73]]
  snapshot['wheels'][g29['id']].update(pedal_mode=None,pedal_curve_access=curve_access)
  pedal_curves={'throttle':{'connection':curve_access[0],'loaded_points':0,'maximum_points':64,'sensitivity':{'value':50,'connection':[1,2,3,4,5,74]},'deadzone':{'lower':0,'upper':0,'connection':[1,2,3,4,5,75]}},'brake':{'connection':curve_access[1],'loaded_points':0,'maximum_points':64,'sensitivity':{'value':50,'connection':None},'deadzone':{'lower':0,'upper':0,'connection':[1,2,3,4,5,76]}},'clutch':None}
  pedal_curve_edits=[]
  pedal_curve_busy=['brake']
 if os.environ.get('QA_MODE')=='wheel_firmware':
  snapshot['wheels'][g29['id']].update(pedal_mode=None,firmware_access=[1,2,3,4,5,91])
  snapshot['wheels'][g920['id']].update(pedal_mode=None,firmware_access=[1,2,3,4,6,91])
 if os.environ.get('QA_MODE')=='wheel_accessory':
  accessory_access=[1,2,3,4,5,81]
  snapshot['wheels'][g29['id']].update(pedal_mode=None,accessory_access=accessory_access,range_control={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':1080})
  def accessory_state(mode,value,proof,curve=None):
   return {'connection':accessory_access,'connected':'RS Shifter & Handbrake, RS H-Shifter','mode':{'mode':mode,'connection':[1,2,3,4,5,82]},'desktop':True,'control':{'value':value,'connection':proof,'curve':curve}}
  accessory_modes={'shifter':accessory_state('shifter',40,[1,2,3,4,5,83]),'digital-handbrake':accessory_state('digital-handbrake',45,[1,2,3,4,5,84]),'analog-handbrake':accessory_state('analog-handbrake',50,[1,2,3,4,5,85],{'connection':[1,2,3,4,5,86],'loaded_points':0,'maximum_points':64}),'none':{'connection':accessory_access,'connected':None,'mode':None,'desktop':True,'control':None}}
  snapshot['wheel_accessory_fixture']=accessory_modes['shifter']
  accessory_edits=[]
  accessory_busy=[True]
 if os.environ.get('QA_MODE')=='wheel_combined_pedals':
  snapshot['wheels'][g29['id']].update(pedal_mode=None,combined_pedal_access=[1,2,3,4,5,51])
  snapshot['combined_pedal_fixture']={'mode':'separate'}
  snapshot['wheel_input_fixture']={g29['id']:{'pedals':'UnknownMode','axes':[{'axis':'Steering','percent':50}],'buttons':[]}}
 if os.environ.get('QA_MODE')=='wheel_calibration':
  snapshot['wheels'][g29['id']].update(pedal_mode=None,calibration=[1,2,3,4,5,50])
  snapshot['wheel_input_fixture']={g29['id']:{'pedals':'UnknownMode','axes':[{'axis':'Steering','percent':50}],'buttons':[]}}
 if os.environ.get('QA_MODE')=='wheel_centering':
  snapshot['wheels'][g29['id']]['centering_spring']={'connection':[1,2,3,4,5,8],'strength':16384}
 if os.environ.get('QA_MODE')=='wheel_tuning':
  wheel=snapshot['wheels'][g29['id']]
  wheel['pedal_mode']=None
  wheel['tuning']={kind:{'connection':[1,2,3,4,5,10+i] if kind!='sensitivity' else None,'value':value,'maximum':100} for i,(kind,value) in enumerate([('force_feedback',60),('damping',20),('true_force',30),('sensitivity',50)])}
 if os.environ.get('QA_MODE')=='wheel_filter':
  snapshot['wheels'][g29['id']]['pedal_mode']=None
  snapshot['wheels'][g29['id']]['tuning']={'filter_automatic':{'connection':[1,2,3,4,5,21],'value':0,'maximum':1},'filter_level':{'connection':[1,2,3,4,5,22],'value':7,'maximum':15}}
  snapshot['wheels'][g920['id']]['tuning']={'filter_level':{'connection':[1,2,3,4,6,22],'value':11,'maximum':15}}
 if os.environ.get('QA_MODE') in ('wheel_profiles','wheel_profile_rename','wheel_brake_force','wheel_onboard_tuning'):
  wheel=snapshot['wheels'][g29['id']]
  wheel.update(pedal_mode=None,profile={'slot':0,'connection':[1,2,3,4,5,20]},range_control={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':1080},tuning={'force_feedback':{'connection':[1,2,3,4,5,10],'value':60,'maximum':100}})
  wheel_profile_names={'names':[{'slot':1,'name':'ROAD'},{'slot':3,'name':'RACE'},{'slot':4,'name':'RALLY'}],'control':{'connection':[1,2,3,4,5,30],'max_bytes':9,'uppercase':True}}
  if os.environ.get('QA_MODE') in ('wheel_profiles','wheel_brake_force','wheel_onboard_tuning'):wheel_profile_names.update(names=[{'slot':1,'name':'Road'},{'slot':3,'name':'Race'},{'slot':4,'name':'Rally'}],control=None)
  if os.environ.get('QA_MODE')=='wheel_brake_force':
   wheel['tuning']['brake_force']={'connection':None,'value':60,'maximum':100}
  if os.environ.get('QA_MODE')=='wheel_onboard_tuning':
   wheel['tuning'].update({kind:{'connection':[1,2,3,4,5,11+i],'value':value,'maximum':maximum} for i,(kind,value,maximum) in enumerate([('damping',20,100),('true_force',30,100),('sensitivity',50,100),('filter_automatic',0,1),('filter_level',7,15)])})
   desktop_tuning=copy.deepcopy(wheel['tuning'])
   onboard_tuning=copy.deepcopy(wheel['tuning'])
   onboard_filter={'slot':3,'level_connection':onboard_tuning['filter_level']['connection'],'auto_connection':onboard_tuning['filter_automatic']['connection'],'level':7,'automatic':False}
   for kind,control in onboard_tuning.items():
    if kind=='sensitivity':control['connection']=None
    else:
     control['profile_slot']=3
     if kind in ('filter_automatic','filter_level'):control['connection']=None
   onboard_tuning['onboard_filter']=onboard_filter
 if os.environ.get('QA_MODE')=='wheel_inputs':
  snapshot['wheels'][g29['id']]['pedal_mode']='separate'
  snapshot['wheel_input_fixture']={
   g29['id']:{'pedals':'Separate','buttons':[],'axes':[
    {'axis':'Steering','percent':50},{'axis':'Accelerator','percent':0},
    {'axis':'Brake','percent':56},{'axis':'Clutch','percent':0},
   ]},
   g920['id']:{'pedals':'Separate','axes':[{'axis':'Steering','percent':47}]},
  }
if os.environ.get('QA_MODE')=='wheel_driver_coverage':
 g923=device('046d:c266','STEERING_WHEEL','G923 PlayStation')
 rs50=dict(device('046d:c272','STEERING_WHEEL','RS50 DRIVE'),id='qa-rs50',
  model_id='rs50_base_drive',capabilities=[])
 snapshot.update(devices=[g923,rs50],wheels={
  g923['id']:{'range_degrees':540,'pedal_mode':'accelerator_clutch'},
  rs50['id']:{'range_degrees':2700,'pedal_mode':None},
 })
if os.environ.get('QA_MODE')=='shared_usb_identity':
 confirmed=device('046d:c24f','STEERING_WHEEL','G29')
 uncertain=dict(device('046d:c272','UNKNOWN','Test Controller'),
  model_id='',capabilities=[],status='Shared USB ID; exact model unconfirmed')
 snapshot.update(devices=[uncertain,confirmed])
if os.environ.get('QA_MODE') in ('usb_audio_discovery', 'microphone_device_scope', 'audio_overview', 'usb_mic_levels'):
 yeti=dict(device('b58e:9e84','MICROPHONE','Yeti'),hid_path=None,status='USB audio device detected through ALSA')
 profile['devices'][yeti['id']]=copy.deepcopy(settings)
 usb_sources=[
  {'name':'qa_camera','description':'Camera microphone','monitor':False,'processed':False,'target':'qa_camera','serial':51},
  {'name':'qa_yeti','description':'Yeti USB input','monitor':False,'processed':False,'target':'qa_yeti','serial':52,
   'association':{'device_id':yeti['id'],'serial':52}},
 ]
 if os.environ.get('QA_MODE')=='microphone_device_scope':
  snapshot['devices']=[headset,yeti]
  snapshot['audio_sources'].extend(usb_sources)
 else:
  snapshot.update(devices=[yeti,camera],audio_sources=usb_sources)
if os.environ.get('QA_MODE')=='usb_mic_levels':
 fits=dict(device('046d:0a7b','EARBUDS','G FITS'),hid_path=None,status='USB audio device detected through ALSA')
 profile['devices'][fits['id']]=copy.deepcopy(settings)
 snapshot['devices'].append(fits)
 snapshot['audio_sources'].append({'name':'qa_fits_input','description':'G FITS input','monitor':False,'processed':False,'target':'qa_fits_input','serial':53,'association':{'device_id':fits['id'],'serial':53}})
if os.environ.get('QA_MODE')=='audio_overview':
 speaker=dict(device('046d:0a78','SPEAKER','G560'),hid_path=None,status='USB audio device detected through ALSA')
 profile['devices'][speaker['id']]=copy.deepcopy(settings)
 snapshot['devices'].append(speaker)
 snapshot['audio'].append({'name':'qa_g560_output','description':'G560 playback','volume':65,'muted':False,'device_id':speaker['id'],'volume_target':{'index':8,'serial':92}})
if os.environ.get('QA_MODE')=='earbuds_audio':
 fits=dict(device('046d:0a7b','EARBUDS','G FITS'),hid_path=None,status='USB audio device detected through ALSA')
 profile['devices'][fits['id']]=copy.deepcopy(settings)
 snapshot['devices']=[headset,fits]
 snapshot['audio'].append({'name':'qa_fits_output','description':'G FITS playback','volume':65,'muted':False,'device_id':fits['id'],'volume_target':{'index':8,'serial':92}})
 snapshot['audio_sources'].append({'name':'qa_fits_input','description':'G FITS input','monitor':False,'processed':False,'target':'qa_fits_input','serial':53,'association':{'device_id':fits['id'],'serial':53}})
if os.environ.get('QA_MODE')=='gnome_setup':
 snapshot.update(application_detection='unavailable')
if os.environ.get('QA_MODE')=='camera_profile':
 linked=copy.deepcopy(profile)
 linked.update(id=str(uuid.uuid4()), name='Example Call', application='/usr/bin/example-call', follow_camera=True)
 linked['devices'][camera['id']]['camera']={'9963776':175}
 snapshot.update(profiles=[profile,linked],foreground_profile=linked['id'],application_detection='ready')
if os.environ.get('QA_MODE')=='camera_apply_connection':
 profile['devices'][camera['id']]['camera']={'9963776':175}
if os.environ.get('QA_MODE')=='empty':snapshot.update(devices=[],profiles=[],selected=None,macros=[])
if os.environ.get('QA_MODE')=='application_focus':
 mouse['hidpp']={'index':255,'bluetooth':False,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 profile['devices'][mouse['id']]=copy.deepcopy(settings)
 linked=copy.deepcopy(profile)
 linked.update(id=str(uuid.uuid4()),name='Example Game',application='/usr/bin/example-game')
 linked['devices']={mouse['id']:copy.deepcopy(settings),headset['id']:copy.deepcopy(settings)}
 snapshot.update(profiles=[profile,linked],devices=[headset,camera,mouse],foreground_profile=linked['id'],application_detection='ready')
service_build='0.8.4' if os.environ.get('QA_MODE')=='service_upgrade' else build_version
if os.environ.get('QA_MODE')=='service_upgrade':snapshot['voice']['phase']='Processing'
listener=thread=None;stop=threading.Event();requests=[];errors=[];fail_ops=set();held_reply=(frozenset(),None);release_reply=threading.Event();release_reply.set()
restart_reply_input=None
voice_baseline=None
preview=PreviewFixture(stop,errors)
camera_live_mode="normal";camera_generation=1;camera_writes=0;camera_editing=[]
verified_camera_replies=[];automatic_framing_replies=[]
def camera_connection():return f'fixture-connection-{camera_generation}'
if os.environ.get("QA_MODE")=="camera_live":preview.control_value=lambda: next(c["current"] for c in controls if c["id"]==9963776)
if os.environ.get("QA_MODE")=="preview_unread":fail_ops.update(["AutomaticReadDevice","CameraControls"])
if os.environ.get("QA_MODE")=="preview_no_profile":snapshot.update(profiles=[],selected=None)
expected_imports=[]
request_details=[]
if os.environ.get('QA_MODE')=='automatic':
 mouse['hidpp']={'index':255,'bluetooth':False,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 snapshot['devices']=[headset,camera,mouse,wheel]
assignment_mapping={'observation':None,'target':None,'writes':[],'flags':0}
if os.environ.get('QA_MODE')=='saved_button_mappings':
 assignment_mapping['target']=0xc5
 profile['devices'].clear()
if os.environ.get('QA_MODE') in ('onboard_profiles','assignment_controls','assignment_remap','saved_button_mappings','assignment_capture','button_macro'):
 mouse['hidpp']={'index':255,'bluetooth':False,'reports':{'short':True,'long':True,'very_long':False},'parent_id':None,'identity':None}
 snapshot['devices']=[mouse,camera] if os.environ.get('QA_MODE')=='assignment_capture' else [mouse]
 onboard_backup={
  'schema_version':1,'model_id':mouse['model_id'],'usb_id':mouse['usb_id'],
  'memory_model':1,'profile_format':7,'macro_format':1,'sector_size':255,'selected_slot':1,
  'directory_hex':'000400ff00010100ffff0000'+'ff'*241+'3668',
  'profiles':[
   {'slot':1,'address':4,'flag':0,'data_hex':bytes(range(253)).hex()+'1d69'},
   {'slot':2,'address':1,'flag':1,'data_hex':bytes(reversed(range(253))).hex()+'91c1'},
  ],
 }
 if os.environ.get('QA_ONBOARD_SELECT')=='1':
  from binascii import crc_hqx
  raw=bytearray.fromhex(onboard_backup['directory_hex']);raw[2]=1
  raw[-2:]=crc_hqx(raw[:-2],0xffff).to_bytes(2,'big')
  onboard_backup['directory_hex']=raw.hex();onboard_backup['profiles'][0]['flag']=1
  fixture_selection_approval=None
 if os.environ.get('QA_SHIFT_WRITE')=='1':
  mouse.update(name='PRO X SUPERLIGHT 2',model_id='pro_x_2_wireless_mouse',usb_id='046d:c09b')
  onboard_backup.update(model_id=mouse['model_id'],usb_id=mouse['usb_id'],selected_slot=2)
  fixture_onboard_approval=None
  fixture_onboard_write_pending=False
 onboard_target=os.environ.get('QA_ONBOARD_ACTIVE_TARGET')
 if onboard_target:
  from binascii import crc_hqx
  assert onboard_target in ('active','enabled') and os.environ.get('QA_SHIFT_WRITE')=='1'
  onboard_backup['onboard_mode']=1
  onboard_backup['selected_slot']=1 if onboard_target=='active' else 2
  raw=bytearray.fromhex(onboard_backup['directory_hex']);raw[2]=1
  raw[-2:]=crc_hqx(raw[:-2],0xffff).to_bytes(2,'big')
  onboard_backup['directory_hex']=raw.hex();onboard_backup['profiles'][0]['flag']=1
 g502_legacy=os.environ.get('QA_ONBOARD_G502')
 if g502_legacy:
  from binascii import crc_hqx
  assert g502_legacy in ('core','spectrum','hero','lightspeed') and os.environ.get('QA_SHIFT_WRITE')=='1'
  model,product,name,profile_format,sector_size={
   'core':('g502_core','046d:c07d','G502',2,256),
   'spectrum':('g502_spectrum','046d:c332','G502',2,256),
   'hero':('g502_hero','046d:c08b','G502 HERO',2,256),
   'lightspeed':('g502_wireless','046d:c08d','G502 LIGHTSPEED',3,255),
  }[g502_legacy]
  mouse.update(name=name,model_id=model,usb_id=product)
  onboard_backup.update(model_id=model,usb_id=product,sector_size=sector_size,profile_format=profile_format)
  if os.environ.get('QA_ONBOARD_SCALAR')=='1':
   onboard_backup['scalar_limits']={'dpi':list(range(100,25601 if g502_legacy in ('hero','lightspeed') else 12001,50)),'rates':[1000,500,250,125]}
  raw=bytearray(b'\xff'*sector_size);raw[:12]=bytes([0,4,0,0,0,1,1,0,0xff,0xff,0,0])
  raw[-2:]=crc_hqx(raw[:-2],0xffff).to_bytes(2,'big');onboard_backup['directory_hex']=raw.hex()
  for profile in onboard_backup['profiles']:
   data=bytearray(range(sector_size-2))+bytearray(2)
   data[-2:]=crc_hqx(data[:-2],0xffff).to_bytes(2,'big');profile['data_hex']=data.hex()
 if os.environ.get('QA_ONBOARD_SUPERLIGHT')=='1':
  from binascii import crc_hqx
  assert os.environ.get('QA_SHIFT_WRITE')=='1'
  mouse.update(name='PRO X SUPERLIGHT',model_id='pro_x_wireless_mouse',usb_id='046d:c094')
  onboard_backup.update(model_id=mouse['model_id'],usb_id=mouse['usb_id'],profile_format=4)
  if os.environ.get('QA_ONBOARD_SCALAR')=='1':
   onboard_backup['scalar_limits']={'dpi':list(range(100,25601,50)),'rates':[1000,500,250,125]}
 if os.environ.get('QA_ONBOARD_LIGHTSYNC')=='1':
  from binascii import crc_hqx
  assert os.environ.get('QA_SHIFT_WRITE')=='1' and os.environ.get('QA_ONBOARD_SCALAR')=='1'
  mouse.update(name='G203 LIGHTSYNC',model_id='g203_lightsync',usb_id='046d:c092')
  onboard_backup.update(model_id=mouse['model_id'],usb_id=mouse['usb_id'],profile_format=4,selected_slot=1,onboard_mode=1,
                        scalar_limits={'dpi':list(range(50,8001,50)),'rates':[1000,500,250,125]})
  raw=bytearray(b'\xff'*255);raw[:8]=bytes([0,1,1,0,0xff,0xff,0,0]);raw[-2:]=crc_hqx(raw[:-2],0xffff).to_bytes(2,'big')
  onboard_backup['directory_hex']=raw.hex();onboard_backup['profiles']=onboard_backup['profiles'][:1]
  onboard_backup['profiles'][0].update(address=1,flag=1)
 if os.environ.get('QA_SHIFT_LAYOUT')=='1':
  from binascii import crc_hqx
  profile_format=int(os.environ.get('QA_SHIFT_FORMAT','5'));assert profile_format in (2,3,4,5,7)
  onboard_backup['profile_format']=profile_format
  normal,alternate=(0x20,0x60) if profile_format<=5 else (0x30,0x70)
  for profile in onboard_backup['profiles']:
   data=bytearray.fromhex(profile['data_hex'])
   triggers=[2] if profile['slot']==1 else []
   actions=[[0x80,2,1,4],[0x80,3,0,0xcd],[0x92,0xee,0xaa,0xbb]] if triggers else [[0x80,1,0,1],[0x80,0,0xff,0xff],[0x91,7,0xff,0]]
   data[normal:normal+12]=bytes([0xff]*12)
   if triggers:data[normal:normal+12]=bytes([0x80,1,0,8,0x90,0x0b,0,0,0x80,1,0,4])
   if profile_format in (2,3):
    actions.extend([[0x80,1,0,1] for _ in range(8)])
    data[normal+12:normal+44]=b'\xff'*32
    data[0xa0:0xd0]=('Practice'.encode('utf-16le').ljust(48,b'\0') if profile['slot']==1 else b'\xff'*48)
    if os.environ.get('QA_ONBOARD_SCALAR')=='1':data[:13]=bytes([1,0,0,0xa4,0x06]+[0]*8)
   if profile_format==4:
    button_count=5 if os.environ.get('QA_ONBOARD_SUPERLIGHT')=='1' else 6
    actions.extend([[0x80,1,0,1] for _ in range(button_count-3)])
    data[normal+12:normal+4*button_count]=b'\xff'*(4*(button_count-3))
    data[0xa0:0xd0]='Practice'.encode('utf-16le').ljust(48,b'\0')
    data[:13]=bytes([1,0,0,0xa4,0x06]+[0]*8)
   data[alternate:alternate+4*len(actions)]=bytes(byte for action in actions for byte in action)
   if os.environ.get('QA_ONBOARD_SENSITIVITY')=='1':
    assert profile_format==7
    data[:0x1d]=bytes([3,2,0,1,0x20,0x03,0x20,0x03,1,0xb0,0x04,0xb0,0x04,2]+[0]*15)
    data[0x25]=0xff if os.environ.get('QA_ONBOARD_BUNNY_HOPPING')=='1' else 0xfe
   if os.environ.get('QA_ONBOARD_NAME')=='1':
    assert profile_format==7
    data[0xa0:0xd0]=('Practice'.encode('utf-16le').ljust(48,b'\0') if profile['slot']==1 else b'\xff'*48)
   data[-2:]=crc_hqx(data[:-2],0xffff).to_bytes(2,'big')
   profile.update(data_hex=data.hex(),g_shift={'trigger_slots':triggers,'alternate_actions':actions})
   if os.environ.get('QA_ONBOARD_SENSITIVITY_NO_SHIFT')=='1':profile.pop('g_shift')

VOICE_STAGE_FLAGS=(('high_pass_filter','enabled'),('multi_band_eq','enabled'),('noise_reduction','enabled'),
                   ('gating_compressor','noise_gate_enabled'),('gating_compressor','compressor_enabled'),
                   ('de_popper','enabled'),('de_esser','enabled'),('hard_limiter','enabled'))

def serve():
 global pairing_approval,firmware_approval,fixture_onboard_approval,fixture_onboard_write_pending,fixture_selection_approval
 global service_build,camera_writes,camera_editing,restart_reply_input,voice_baseline
 global microphone_poll_peak
 while not stop.is_set():
  try:c,_=listener.accept()
  except socket.timeout:continue
  with c:
   op='read request'
   try:
    line=c.makefile('r').readline()
    if not line:continue
    req=json.loads(line);op=req['request']['op'];requests.append(op);request_details.append(copy.deepcopy(req['request']))
    # The fixture can delay a completed camera read across a reconnect.
    observed_camera_connection=camera_connection() if op=='AutomaticReadDevice' else None
    held_ops,held_device=held_reply
    if op in held_ops and (held_device is None or req['request']['data']['device_id']==held_device):
     if not release_reply.wait(15):raise TimeoutError('Held fixture response was not released')
    if op in fail_ops:
     if op=='CancelMacro' and os.environ.get('QA_MODE')=='button_macro':
      snapshot['button_macros']=[]
      snapshot['button_restore_pending']=True
      message='The device did not confirm the reporting change. Read it again before restoring.'
     else:
      message='Fixture: playback operation failed' if op in ('StartPlaybackEq','UpdatePlaybackEq','StopPlaybackEq') else 'Fixture: permission denied reading this device'
     c.sendall(json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':{'kind':'Unavailable','message':message}}}).encode()+b'\n');continue
    if op=='ExportProfile':result={'ProfileExport':json.dumps(next(p for p in snapshot['profiles'] if p['id']==req['request']['data']['id']))}
    elif op=='ServiceInfo':
     info={'build_version':service_build,'protocol_version':(8 if service_build=='0.8.4' else protocol_version),'voice_active':snapshot['voice']['phase'] not in ('','Stopped'),'macro_active':False}
     if service_build!='0.8.4':info.update(playback_active=snapshot.get('playback',{}).get('phase','') in ('Running','Stopping'),preview_active=preview.snapshot()['active']>0)
     result={'ServiceInfo':info}
    elif op=='Shutdown' and os.environ.get('QA_MODE')=='service_upgrade':
     # Simulate another matching session winning the post-shutdown launch race.
     # Keep the entire fixture synthetic; the spawned candidate sees this valid
     # current peer and never binds or inventories physical devices.
     service_build=build_version;snapshot['voice']['phase']='Stopped';result={'Message':'Fixture service restarted'}
    elif op=='CameraPreviewResolutions':
     target=req['request']['data']['device_id']
     assert any(d['id']==target and d['kind']=='CAMERA' for d in snapshot['devices']),target
     size=req['request']['data'].get('rate_resolution')
     modes=[{'width':320,'height':240},{'width':640,'height':360}]
     intervals=[{'numerator':1,'denominator':fps} for fps in ([15,30,60] if size==modes[0] else [15,30] if size==modes[1] else [])]
     result={'CameraPreviewResolutions':{'device_id':target,'connection':camera_connection(),'rate_resolution':size,'inventory':{'resolutions':modes,'intervals':intervals}}}
    elif op=='StartCameraPreview':result={'CameraPreviewSession':preview.start(req['request']['data'],snapshot['devices'])}
    elif op=='Snapshot':result={'Snapshot':snapshot}
    elif op=='MicrophoneStatus':
     if microphone_poll_peak is not None and snapshot['voice']['phase']=='Processing':
      # Only a meter poll advances the sample. Later snapshots must report
      # the same sample, as both endpoints read the same live meter.
      snapshot['voice'].update(in_place_meter=True,peak=microphone_poll_peak,frames=49152)
      microphone_poll_peak=None
     result={'MicrophoneStatus':snapshot['voice']}
    elif op=='SetAudioVolume':
     data=req['request']['data']
     sink=next(row for row in snapshot['audio'] if row['name']==data['sink'])
     assert data['target']==sink['volume_target'], data
     sink['volume']=data['percent']
     result={'Snapshot':snapshot}
    elif op=='AutomaticReadDevice':
     device_id=req['request']['data']['device_id']
     target=next((d for d in snapshot['devices'] if d['id']==device_id),None)
     if target is None:
      error={'kind':'Unavailable','message':'Device is disconnected or its receiver identity changed'}
      reply={'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':error}}
      c.sendall(json.dumps(reply).encode()+b'\n');continue
     if target['kind']=='CAMERA':result={'CameraControls':{'device_id':target['id'],'connection':observed_camera_connection,'controls':controls}}
     elif target['usb_id'] in ('046d:0af7','046d:0b18','046d:0b19'):result={'HeadsetState':{'device_id':target['id'],'state':headset_state}}
     elif target.get('hidpp'):
      refresh_result=os.environ.get('QA_ONBOARD_ACTIVE_REFRESH') if os.environ.get('QA_ONBOARD_ACTIVE_REFRESH') and fixture_onboard_write_pending else None
      if refresh_result=='error':
       error={'kind':'Unavailable','message':'Fixture automatic device read failed'}
       reply={'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':error}}
       c.sendall(json.dumps(reply).encode()+b'\n');continue
      state={'onboard_mode':1 if os.environ.get('QA_ONBOARD_SELECT')=='1' or os.environ.get('QA_ONBOARD_ENABLE')=='1' or os.environ.get('QA_ONBOARD_ACTIVE_TARGET') else 2} if os.environ.get('QA_MODE')=='onboard_profiles' else (
       lighting_state if os.environ.get('QA_MODE') in ('lighting_effects','lighting_zones') else {})
      if refresh_result=='missing-mode':state={}
      if os.environ.get('QA_MODE')=='dpi_steps':state=dpi_state
      if os.environ.get('QA_MODE')=='litra_light':state=light_state
      if os.environ.get('QA_MODE')=='modern_receiver':
       # The overlapping ID starts without a full HID++ read. Its explicit inventory must identify the protocol.
       if os.environ.get('QA_MODERN_OVERLAP')!='1' or 'ProbeDevice' in requests:state=modern_pairing
      result={'HidppStates':extended_probe(target) if modern_extended else [{'device':target,'state':state}]}
     else:raise RuntimeError('Automatic request to unsupported fixture '+target['id'])
    elif op=='ProbeDevice':
     if os.environ.get('QA_ONBOARD_SELECT')=='1' or os.environ.get('QA_ONBOARD_ENABLE')=='1' or os.environ.get('QA_ONBOARD_ACTIVE_TARGET'):
      assert req['request']['data']['device_id']==mouse['id']
      result={'HidppStates':[{'device':mouse,'state':{'onboard_mode':1}}]}
     elif os.environ.get('QA_MODE')=='modern_receiver':
      if modern_extended:
       target=next(row for row in snapshot['devices'] if row['id']==req['request']['data']['device_id'])
       result={'HidppStates':extended_probe(target)}
      else:
       assert req['request']['data']['device_id']==receiver['id']
       result={'HidppStates':[{'device':receiver,'state':modern_pairing}]}
     elif os.environ.get('QA_MODE')=='lighting_zones':
      assert req['request']['data']['device_id']==mouse['id']
      result={'HidppStates':[{'device':mouse,'state':lighting_state}]}
     elif os.environ.get('QA_MODE')=='litra_light':
      assert req['request']['data']['device_id']==light['id']
      result={'HidppStates':[{'device':light,'state':light_state}]}
     else:
      state=headset_state
      if os.environ.get('QA_MODE')=='g522_mic_mute':
       assert req['request']['data']['device_id']==headset['id']
       count=requests.count('ProbeDevice')
       if count==2:
        headset_state.pop('hardware_mic_muted',None)
       else:
        headset_state['hardware_mic_muted']=count!=1
      if os.environ.get('QA_MODE')=='headset_partial_read':
       assert req['request']['data']['device_id']==headset['id']
       state={**state,'battery':None,'diagnostics':['Battery: Invalid headset battery reply']}
      result={'HeadsetState':{'device_id':req['request']['data']['device_id'],'state':state}}
    elif op=='FirmwareVersions':
     target=req['request']['data'];assert target['connection_epoch']>0
     if target['device_id']==camera['id']:
      assert camera['usb_id'] in ('046d:0893','046d:0944')
      version='1.1.394' if camera['usb_id']=='046d:0944' else '2.7.605'
      result={'FirmwareVersions':{'device_id':camera['id'],'versions':[
       {'component':'Device','entities':[{'kind':0,'name':'','version':version}],'issue':None}]}}
     elif os.environ.get('QA_MODE')=='wheel_firmware':
      assert target['device_id'] in (g29['id'],g920['id'])
      base='U1 65.03.B0038' if target['device_id']==g29['id'] else 'U2 10.02.B0009'
      motor=({'component':'WheelMotor','entities':[{'kind':0,'name':'','version':'SC 02.01.B0042'}],'issue':None} if target['device_id']==g29['id'] else {'component':'WheelMotor','entities':[],'issue':'The driver did not report this version.'})
      result={'FirmwareVersions':{'device_id':target['device_id'],'versions':[{'component':'WheelBase','entities':[{'kind':0,'name':'','version':base}],'issue':None},motor]}}
     elif os.environ.get('QA_MODE')=='modern_receiver' and (target['device_id']==receiver['id'] or (modern_extended and target['device_id']==extended_child['id'])):
      result={'FirmwareVersions':{'device_id':target['device_id'],'versions':[]}}
     elif os.environ.get('QA_MODE')=='onboard_profiles':
      assert target['device_id']==mouse['id']
      result={'FirmwareVersions':{'device_id':mouse['id'],'versions':[]}}
     elif target['device_id']==headset['id'] and headset['usb_id'] in ('046d:0b18','046d:0b19'):
      headset_versions={'component':'Headset','entities':[{'kind':0,'name':'Fixture HS','version':'3.21'},{'kind':2,'name':'Device code','version':'0x12'}],'issue':None}
      components=[headset_versions]
      if headset['usb_id']=='046d:0b18':
       components.insert(0,{'component':'Receiver','entities':[{'kind':1,'name':'Fixture RX','version':'1.42'}],'issue':None})
      result={'FirmwareVersions':{'device_id':headset['id'],'versions':components}}
     else:
      assert target['device_id']==headset['id']
      result={'FirmwareVersions':{'device_id':headset['id'],'versions':[
       {'component':'Receiver','entities':[{'kind':1,'name':'Fixture RX','version':'1.42'},
        {'kind':2,'name':'Device code','version':'0xFF'}],'issue':None},
       {'component':'Headset','entities':[],'issue':'Headset is powered off or not connected'}]}}
    elif op=='PairingInventory':
     target=req['request']['data'];assert target['device_id']==receiver['id'] and target['connection_epoch']>0
     if os.environ.get('QA_MODE')=='modern_receiver':
      slots=modern_pairing['pairing_inventory']
      removable=[2] if modern_unpair and paired_fixture_mouse in slots else []
      choices=modern_choices if modern_pair and modern_paired_mouse not in slots else []
      pairing_approval=str(uuid.uuid4()) if removable or choices else None
      result={'PairingInventory':{'device_id':receiver['id'],'protocol':'modern','slots':slots,'approval':pairing_approval,'removable_slots':removable,'pairing_choices':choices}}
     elif unpair_session:
      removable=[2] if paired_fixture_mouse in pairing_slots else []
      pairing_approval=str(uuid.uuid4()) if removable else None
      result={'PairingInventory':{'device_id':receiver['id'],'protocol':'legacy','slots':pairing_slots,'approval':pairing_approval,'removable_slots':removable}}
     elif pairing_session:
      pairing_approval=str(uuid.uuid4()) if not pairing_slots else None
      result={'PairingInventory':{'device_id':receiver['id'],'protocol':'legacy','slots':pairing_slots,'approval':pairing_approval,'pairing_choices':legacy_choices if legacy_target and not pairing_slots else []}}
     else:
      result={'PairingInventory':{'device_id':receiver['id'],'protocol':'legacy','slots':[
       {'slot':2,'wireless_pid':'40ab','device_type':2,'name':'Fixture Mouse'},
       {'slot':7,'wireless_pid':'4028','device_type':1,'name':None}]}}
    elif op=='PairingStart':
     target=req['request']['data']
     assert (pairing_session or modern_pair) and target['device_id']==receiver['id'] and target['connection_epoch']>0
     assert pairing_approval and target['approval']==pairing_approval
     if modern_pair:assert target['target']==modern_choice
     elif legacy_target:assert not pairing_slots and target['target']==legacy_choice
     else:assert not pairing_slots and target.get('target') is None
     pairing_approval=None
     snapshot['pairing']={'job_id':str(uuid.uuid4()),'device_id':receiver['id'],'phase':'preparing'}
     if modern_pair:snapshot['pairing']['target']=modern_choice
     elif legacy_target:snapshot['pairing']['target']=legacy_choice
     result={'PairingProgress':snapshot['pairing']}
    elif op=='PairingRemove':
     target=req['request']['data']
     assert (unpair_session or modern_unpair) and target['device_id']==receiver['id'] and target['connection_epoch']>0
     assert pairing_approval and target['approval']==pairing_approval and target['slot']==2
     pairing_approval=None
     snapshot['pairing']={'job_id':str(uuid.uuid4()),'device_id':receiver['id'],'phase':'removing'}
     result={'PairingProgress':snapshot['pairing']}
    elif op=='PairingCancel':
     target=req['request']['data']
     assert (pairing_session or modern_pair) and target['job_id']==snapshot['pairing']['job_id']
     snapshot['pairing']['phase']='cancelling'
     result={'PairingProgress':snapshot['pairing']}
    elif op=='PairingStatus':
     target=req['request']['data']
     assert (pairing_session or unpair_session or modern_unpair or modern_pair) and target['job_id']==snapshot['pairing']['job_id']
     result={'PairingProgress':snapshot['pairing']}
    elif op=='FirmwareUpdates':
     target=req['request']['data'];assert target['device_id'] in (headset['id'],camera['id']) and target['connection_epoch']>0
     if target['device_id']==camera['id'] and firmware_update_state['state']=='available':
      firmware_approval=str(uuid.uuid4())
     else:firmware_approval=None
     snapshot.pop('firmware_install',None)
     result={'FirmwareUpdates':{'device_id':target['device_id'],'updates':firmware_update_state,'approval':({'token':firmware_approval,'versions':firmware_update_state['versions']} if firmware_approval else None)}}
    elif op=='InstallFirmware':
     target=req['request']['data']
     assert os.environ.get('QA_MODE')=='firmware_updates' and target['device_id']==camera['id']
     assert firmware_approval and target['approval']==firmware_approval and target['version'] in firmware_update_state['versions']
     firmware_approval=None
     snapshot['firmware_install']={'device_id':target['device_id'],'requested_version':target['version'],'phase':'running'}
     result={'FirmwareInstall':snapshot['firmware_install']}
    elif op=='OnboardProfiles':
     target=req['request']['data'];assert target['device_id']==mouse['id'] and target['connection_epoch']>0
     if os.environ.get('QA_ONBOARD_ENABLE')=='1':
      fixture_onboard_approval=str(uuid.uuid4())
      slots=[p['slot'] for p in onboard_backup['profiles'] if p['slot']!=onboard_backup['selected_slot'] and p['flag']==1]
      fixture_selection_approval=str(uuid.uuid4()) if slots else None
      result={'OnboardProfiles':{'device_id':mouse['id'],'backup':onboard_backup,'approval':fixture_onboard_approval}}
      if slots:result['OnboardProfiles']['selection']={'approval':fixture_selection_approval,'slots':slots}
     elif os.environ.get('QA_ONBOARD_SELECT')=='1':
      fixture_selection_approval=str(uuid.uuid4())
      slots=[p['slot'] for p in onboard_backup['profiles'] if p['slot']!=onboard_backup['selected_slot'] and p['flag']==1]
      result={'OnboardProfiles':{'device_id':mouse['id'],'backup':onboard_backup,'selection':{'approval':fixture_selection_approval,'slots':slots}}}
     elif os.environ.get('QA_SHIFT_WRITE')=='1':
      fixture_onboard_approval=None if fixture_onboard_write_pending else str(uuid.uuid4())
      result={'OnboardProfiles':{'device_id':mouse['id'],'backup':onboard_backup,'approval':fixture_onboard_approval,'write_pending':fixture_onboard_write_pending}}
     else:
      result={'OnboardProfiles':{'device_id':mouse['id'],'backup':onboard_backup}}
    elif op=='SelectOnboardProfile':
     target=req['request']['data']
     assert (os.environ.get('QA_ONBOARD_SELECT')=='1' or os.environ.get('QA_ONBOARD_ENABLE')=='1') and target['device_id']==mouse['id']
     assert fixture_selection_approval==target['approval'] and target['connection_epoch']>0
     assert target['slot']!=onboard_backup['selected_slot'] and any(p['slot']==target['slot'] and p['flag']==1 for p in onboard_backup['profiles'])
     fixture_selection_approval=None
     if os.environ.get('QA_ONBOARD_ENABLE')=='1':fixture_onboard_approval=None
     onboard_backup['selected_slot']=target['slot']
     result={'OnboardProfileSelected':{'device_id':mouse['id'],'slot':target['slot']}}
    elif op=='SetOnboardProfileEnabled':
     from binascii import crc_hqx
     target=req['request']['data']
     assert os.environ.get('QA_ONBOARD_ENABLE')=='1' and target['device_id']==mouse['id']
     assert target['connection_epoch']>0 and fixture_onboard_approval==target['approval']
     slot=target['slot'];assert slot==1 and onboard_backup['selected_slot']==2
     profile=next(p for p in onboard_backup['profiles'] if p['slot']==slot)
     assert profile['flag']==int(not target['enabled'])
     raw=bytearray.fromhex(onboard_backup['directory_hex']);raw[(slot-1)*4+2]=int(target['enabled'])
     raw[-2:]=crc_hqx(raw[:-2],0xffff).to_bytes(2,'big')
     profile['flag']=int(target['enabled']);onboard_backup['directory_hex']=raw.hex()
     fixture_selection_approval=None;fixture_onboard_approval=None
     result={'OnboardProfileEnabled':{'device_id':mouse['id'],'slot':slot,'enabled':target['enabled']}}
    elif op=='ApplyOnboardProfile':
     target=req['request']['data']
     assert os.environ.get('QA_SHIFT_WRITE')=='1' and target['device_id']==mouse['id']
     assert target['connection_epoch']>0 and fixture_onboard_approval and target['approval']==fixture_onboard_approval
     assert target['slot']==1
     if os.environ.get('QA_ONBOARD_SCALAR')=='1':
      assert target['edits']==[] and target.get('name') is None and target['sensitivity']=={'rate_hz':250,'default_stage':0,'shift_stage':0,'stages':[1200,None,None,None,None]},target
     elif os.environ.get('QA_ONBOARD_SUPERLIGHT')=='1':
      assert target['edits']==[{'layer':'alternate','button':5,'action':[0x80,1,0,2]}] and target.get('sensitivity') is None and target['name']=='Ranked',target
     elif os.environ.get('QA_ONBOARD_G502'):
      assert target['edits']==[{'layer':'alternate','button':11,'action':[0x80,1,0,2]}] and target.get('sensitivity') is None and target['name']=='Ranked',target
     elif os.environ.get('QA_ONBOARD_SENSITIVITY')=='1':
      assert target['edits']==[{'layer':'alternate','button':1,'action':[0x80,1,0,2]}]
      expected_bunny={'bunny_hopping':{'timeout_ms':100}} if os.environ.get('QA_ONBOARD_BUNNY_HOPPING')=='1' else {}
      assert target['sensitivity']=={**expected_bunny,'wireless_hz':8000,'wired_hz':250,'default_stage':1,'shift_stage':1,'stages':[{'x':1600,'y':800,'lift_off':1},{'x':1200,'y':1200,'lift_off':2},None,None,None]},target
     elif os.environ.get('QA_ONBOARD_NAME')=='1':
      assert target['edits']==[] and target.get('sensitivity') is None and target['name']=='Ranked',target
     else:
      assert target['edits']==[{'layer':'alternate','button':1,'action':[0x80,1,0,2]}] and target.get('sensitivity') is None and target.get('name') is None
     fixture_onboard_approval=None
     if os.environ.get('QA_SHIFT_WRITE_FAIL')=='1':
      fixture_onboard_write_pending=True
      error={'kind':'Unavailable','message':'Onboard profile write outcome is unconfirmed. Reconnect the mouse before writing again.'}
      reply={'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':error}}
      c.sendall(json.dumps(reply).encode()+b'\n');continue
     result={'OnboardProfileApplied':{'device_id':mouse['id'],'slot':1,'outcome':'verified'}}
    elif op=='AssignmentControls':
     target=req['request']['data'];assert target['device_id']==mouse['id'] and target['connection_epoch']>0
     result={'AssignmentControls':{'device_id':mouse['id'],'inventory':{'feature_version':2,'controls':[
      {'id':0x50,'default_task':0x38,'flags':0x01,'position':1,'group':1,'remap_group_mask':0},
      {'id':0xc3,'default_task':0x48,'flags':0x31,'position':0,'group':2,'remap_group_mask':3},
      {'id':0xc4,'default_task':0x4a,'flags':0x80,'position':0,'group':2,'remap_group_mask':0},
     ]}}}
    elif op=='AssignmentReporting':
     target=req['request']['data'];assert target['device_id']==mouse['id'] and target['connection_epoch']>0 and target['control_id']==0xc3
     change=target.get('change')
     remap=os.environ.get('QA_MODE') in ('assignment_remap','saved_button_mappings')
     trigger=os.environ.get('QA_MODE')=='button_macro'
     if change:
      assert remap and not assignment_mapping['flags'] and change['observation']==assignment_mapping['observation']
      assert change['target_id'] in (0x50,0xc3)
      assignment_mapping['target']=None if change['target_id']==0xc3 else change['target_id']
      assignment_mapping['writes'].append(change['target_id'])
     assignment_mapping['observation']=str(uuid.uuid4())
     state={'control_id':0xc3,'flags':assignment_mapping['flags'] if remap or trigger else 1,'mapped_to':assignment_mapping['target'] if remap or trigger else 0x50}
     result={'AssignmentReporting':{'device_id':mouse['id'],'mapping':{'observation':assignment_mapping['observation'],'reporting':state}}}
    elif op=='ArmButtonMacro' and os.environ.get('QA_MODE')=='button_macro':
     target=req['request']['data']
     saved=next(m for m in snapshot['macros'] if m['id']==demo_macro['id'])
     assert saved['mode']=='WhileHeld'
     assert target=={'id':saved['id'],'device_id':mouse['id'],'control_id':0xc3,
                     'proof':{'observation':assignment_mapping['observation'],'macro_revision':saved['revision']}}
     assert not snapshot.get('button_macros') and not snapshot.get('button_restore_pending')
     assignment_mapping['observation']=None
     assignment_mapping['flags']=1
     snapshot['button_macros']=[{'device_id':mouse['id'],'macro_id':demo_macro['id'],'control_id':0xc3}]
     result={'Message':'Fixture button macro armed'}
    elif op=='CancelMacro' and os.environ.get('QA_MODE')=='button_macro':
     assert snapshot.get('button_macros') or snapshot.get('button_restore_pending')
     snapshot['button_macros']=[]
     snapshot['button_restore_pending']=False
     assignment_mapping['flags']=0
     result={'Message':'Fixture button restored'}
    elif op=='WheelAxes':
     assert os.environ.get('QA_MODE') in ('wheel_inputs','wheel_calibration','wheel_combined_pedals')
     target=req['request']['data'];assert target['connection_epoch']>0
     sample=snapshot['wheel_input_fixture'][target['device_id']]
     result={'WheelAxes':{'device_id':target['device_id'],'sample':sample}}
    elif op=='WheelCombinedPedals':
     assert os.environ.get('QA_MODE')=='wheel_combined_pedals'
     target=req['request']['data'];assert target['device_id']==g29['id'] and target['connection_epoch']>0
     proof=snapshot['wheels'][g29['id']]['combined_pedal_access'];assert target['connection']==proof
     state=snapshot['combined_pedal_fixture'];change=target['change']
     if change is None and state.pop('fail_read_once',False):
      snapshot['wheel_input_fixture'][g29['id']]={'pedals':'UnknownMode','axes':[{'axis':'Steering','percent':50}],'buttons':[]}
      c.sendall(json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':{'kind':'Unavailable','message':'Fixture: transient pedal mode read failed'}}}).encode()+b'\n');continue
     if change is not None:
      assert change['connection']==proof and change['expected_mode']==state['mode'] and change['mode'] in ('separate','accelerator_brake')
      state['mode']=change['mode']
     separate=state['mode']=='separate'
     axes=[{'axis':'Steering','percent':50}]
     if separate:axes.extend([{'axis':'Accelerator','percent':0},{'axis':'Brake','percent':56},{'axis':'Clutch','percent':0}])
     snapshot['wheel_input_fixture'][g29['id']]={'pedals':'Separate' if separate else 'Combined','axes':axes,'buttons':[]}
     result={'WheelCombinedPedals':{'device_id':g29['id'],'state':{'connection':proof,'mode':state['mode'],'writable':True}}}
    elif op=='WheelAccessory':
     assert os.environ.get('QA_MODE')=='wheel_accessory'
     target=req['request']['data'];assert target['device_id']==g29['id'] and target['connection_epoch']>0 and target['connection']==accessory_access
     state=snapshot['wheel_accessory_fixture'];change=target['change']
     if change is None and accessory_busy:
      accessory_busy.pop()
      c.sendall(json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Ok':{'WheelAccessoryBusy':{'device_id':target['device_id'],'connection':target['connection']}}}}).encode()+b'\n');continue
     if change is not None:
      assert change['expected']==state
      edit=[state['mode']['mode'],change['value']];assert edit==[['shifter',55],['digital-handbrake',75],['analog-handbrake',70],['analog-handbrake',50]][len(accessory_edits)]
      accessory_edits.append(edit);state['control']['value']=change['value']
      if state['control']['curve'] is not None:state['control']['curve']['loaded_points']=0 if change['value']==50 else 64
     result={'WheelAccessory':{'device_id':target['device_id'],'state':state}}
    elif op=='WheelPedalCurve':
     assert os.environ.get('QA_MODE')=='wheel_pedal_curve'
     target=req['request']['data'];assert target['device_id']==g29['id'] and target['connection_epoch']>0
     axis=target['axis'];assert target['connection']==curve_access[['throttle','brake','clutch'].index(axis)]
     state=pedal_curves[axis];change=target['change']
     if change is None and axis in pedal_curve_busy:
      pedal_curve_busy.remove(axis)
      c.sendall(json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Ok':{'WheelPedalCurveBusy':{'device_id':target['device_id'],'axis':axis,'connection':target['connection']}}}}).encode()+b'\n');continue
     if change is not None:
      assert axis=='throttle' and change['expected']==state
      edit=change['edit'];assert edit==[{'Sensitivity':65},{'Deadzone':{'lower':5,'upper':10}},{'Sensitivity':65}][len(pedal_curve_edits)]
      pedal_curve_edits.append(edit)
      if 'Sensitivity' in edit:state['sensitivity']['value']=edit['Sensitivity']
      else:state['deadzone'].update(edit['Deadzone'])
      state['loaded_points']=64
     result={'WheelPedalCurve':{'device_id':target['device_id'],'axis':axis,'state':state}}
    elif op=='WheelProfileNames':
     assert os.environ.get('QA_MODE') in ('wheel_profiles','wheel_profile_rename','wheel_brake_force','wheel_onboard_tuning','wheel_lighting','wheel_rgb_slot')
     target=req['request']['data'];assert target['device_id']==g29['id'] and target['connection_epoch']>0
     change=target['change']
     if change is not None:
      assert os.environ.get('QA_MODE')=='wheel_profile_rename'
      assert change['connection']==wheel_profile_names['control']['connection'] and change['slot']==3
      entry=next(name for name in wheel_profile_names['names'] if name['slot']==3)
      assert change['expected_name']==entry['name'] and change['name']=='racing'
      entry['name']=change['name'].upper()
     result={'WheelProfileNames':{'device_id':target['device_id'],'names':wheel_profile_names}}
    elif op=='CalibrateWheel':
     target=req['request']['data'];assert os.environ.get('QA_MODE')=='wheel_calibration' and target['device_id']==g29['id'] and target['connection_epoch']>0
     assert target['connection']==snapshot['wheels'][g29['id']]['calibration']
     result={'WheelCalibrated':{'device_id':target['device_id'],'connection':target['connection']}}
    elif op=='AdjustWheel':
     target=req['request']['data'];[(kind,change)]=target['change'].items()
     assert target['device_id']==g29['id']
     wheel=snapshot['wheels'][g29['id']]
     if kind=='Range':
      assert change['connection']==wheel['range_control']['connection']
      assert change['expected_degrees']==wheel['range_degrees'] and change['degrees']==720
      if os.environ.get('QA_MODE')=='wheel_onboard_tuning':assert change['expected_slot']==wheel['profile']['slot']==3
      wheel['range_degrees']=change['degrees']
     elif kind=='CenteringSpring':
      assert os.environ.get('QA_MODE')=='wheel_centering'
      spring=wheel['centering_spring']
      assert change['connection']==spring['connection']
      assert change['expected_strength']==spring['strength']
      assert change['strength']=={16384:32768,32768:0}[spring['strength']]
      spring['strength']=change['strength']
     elif kind=='Profile':
      assert os.environ.get('QA_MODE') in ('wheel_profiles','wheel_brake_force','wheel_onboard_tuning','wheel_lighting','wheel_rgb_slot')
      profile=wheel['profile'];assert change['connection']==profile['connection'] and change['expected_slot']==profile['slot']
      assert change['slot']=={0:3,3:0}[profile['slot']]
      profile['slot']=change['slot'];desktop=profile['slot']==0
      wheel['range_degrees']=540 if desktop else 900
      wheel['range_control']={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':1080} if desktop else None
      if os.environ.get('QA_MODE') in ('wheel_lighting','wheel_rgb_slot'):
       wheel['tuning']=desktop_brightness if desktop else onboard_brightness
       wheel['lighting_effect']=desktop_lighting if desktop else onboard_lighting
       wheel['range_control']={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':1080}
       if not desktop:wheel['range_control']['profile_slot']=3
       if os.environ.get('QA_MODE')=='wheel_rgb_slot':
        wheel['lighting_slot']=desktop_slots[desktop_lighting['effect']] if desktop else None
      else:wheel['tuning']['force_feedback']['connection']=[1,2,3,4,5,10] if desktop else None
      if os.environ.get('QA_MODE')=='wheel_onboard_tuning':
       wheel['range_control']={'connection':[1,2,3,4,5,6],'min_degrees':40,'max_degrees':1080}
       if not desktop:wheel['range_control']['profile_slot']=3
       wheel['tuning']=desktop_tuning if desktop else onboard_tuning
       wheel['tuning']['force_feedback']['connection']=[1,2,3,4,5,10]
      if os.environ.get('QA_MODE')=='wheel_brake_force':
       brake=wheel['tuning']['brake_force'];brake['connection']=None if desktop else [1,2,3,4,5,40]
       brake['profile_slot']=None if desktop else profile['slot']
     elif kind=='LightingEffect':
      assert os.environ.get('QA_MODE') in ('wheel_lighting','wheel_rgb_slot')
      effect=wheel['lighting_effect'];assert change['expected']==effect
      if wheel['profile']['slot']==0:
       expected_changes=((7,9),) if os.environ.get('QA_MODE')=='wheel_rgb_slot' else ((3,5),(5,9))
       assert (effect['effect'],change['effect']) in expected_changes and effect['slot_connection'] is not None
       effect['active_slot']=change['effect']-5
      else:assert change['effect']==3 and effect['profile_slot']==wheel['profile']['slot']==3
      effect['effect']=change['effect']
      if os.environ.get('QA_MODE')=='wheel_rgb_slot':
       wheel['lighting_slot']=desktop_slots[effect['effect']]
     elif kind=='LightingSlot':
      assert os.environ.get('QA_MODE')=='wheel_rgb_slot'
      slot=wheel['lighting_slot'];assert slot==change['expected'] and slot['effect']['effect']==7 and wheel['profile']['slot']==0
      edit=change['edit']
      if 'Name' in edit:
       assert edit['Name']==list(b'Sprint')+[0,0];slot['name']['name']=edit['Name']
      else:
       pattern=edit['Pattern'];assert pattern['direction']==3
       assert pattern['colors']==[[241,35,69]]+original_colors[1:]
       assert slot['name']['name']==list(b'Sprint')+[0,0]
       slot['pattern'].update(pattern)
     elif kind=='FilterPair':
      assert os.environ.get('QA_MODE')=='wheel_onboard_tuning'
      pair=wheel['tuning']['onboard_filter'];assert change['expected']==pair and pair['slot']==wheel['profile']['slot']==3
      assert change['level']==11 and change['automatic'] is True
      pair.update(level=change['level'],automatic=change['automatic'])
      wheel['tuning']['filter_level']['value']=change['level'];wheel['tuning']['filter_automatic']['value']=int(change['automatic'])
     elif kind=='Tuning':
      mode=os.environ.get('QA_MODE');assert mode in ('wheel_tuning','wheel_filter','wheel_brake_force','wheel_onboard_tuning','wheel_lighting')
      control=wheel['tuning'][change['kind']]
      assert change['connection']==control['connection'] and change['expected_value']==control['value']
      if mode=='wheel_tuning':
       assert change['value']=={'force_feedback':75,'damping':35,'true_force':45,'sensitivity':65}[change['kind']]
      elif mode=='wheel_brake_force':
       assert change['kind']=='brake_force' and change['expected_slot']==wheel['profile']['slot']==3 and change['value']==75
      elif mode=='wheel_lighting':
       assert change['kind']=='led_brightness'
       if wheel['profile']['slot']==0:assert change.get('expected_slot') is None and change['value']==45
       else:assert change['expected_slot']==wheel['profile']['slot']==3 and change['value']==25
      elif mode=='wheel_onboard_tuning':
       assert change['expected_slot']==wheel['profile']['slot']==3 and change['value']=={'force_feedback':75,'damping':35,'true_force':45,'filter_level':11,'filter_automatic':1}[change['kind']]
      else:
       assert change['value']==({'filter_automatic':{0:1,1:0},'filter_level':{7:11,11:15}}[change['kind']][control['value']])
      control['value']=change['value']
     else:
      assert kind=='Pedals' and change['connection']==wheel['pedal_control']['connection']
      assert change['expected_mode']==wheel['pedal_mode']
      next_mode={'accelerator_brake':'accelerator_clutch','accelerator_clutch':'separate'}
      assert change['mode']==next_mode[wheel['pedal_mode']]
      wheel['pedal_mode']=change['mode']
     result={'WheelSettings':{'device_id':target['device_id'],'settings':wheel}}
    elif op=='HeadsetMic':
     target=req['request']['data'];assert target['connection_epoch']>0
     owner=next(device for device in snapshot['devices'] if device['id']==target['device_id'])
     assert owner['kind'] in ('MICROPHONE','HEADSET','EARBUDS')
     state=usb_mic_levels.get(owner['id'])
     if state is None:
      if owner['kind']=='EARBUDS':
       state={'connection':[7,44,29712],'gain_raw':mixer_reading(6,1,74,[37,0]),'switch_raw':None,'gain':50,'muted':None,'partly_muted':False}
      else:
       state={'connection':[7,43,29711],'gain_raw':mixer_reading(6,2,74,[37,74]),'switch_raw':mixer_reading(5,2,1,[0,1]),'gain':75,'muted':False,'partly_muted':True}
       if os.environ.get('QA_MODE')=='usb_mic_levels':state.update(gain_raw=mixer_reading(6,2,74,[0,74]),gain=50)
      usb_mic_levels[owner['id']]=state
     if target['change'] is not None:
      expected, change=target['change'];assert expected==state
      if 'Mute' in change:
       switch=state['switch_raw'];assert switch is not None
       muted=change['Mute'];switch['raw']=[int(not muted)]*switch['count']+[0]*(2-switch['count'])
       state.update(muted=muted,partly_muted=False)
      elif 'Gain' in change:
       gain=change['Gain'];assert 0<=gain<=100
       control=state['gain_raw'];assert control is not None
       raw=(gain*74+50)//100
       control['raw']=[raw]*control['count']+[0]*(2-control['count'])
       state.update(gain=(raw*100+37)//74)
      else:raise RuntimeError('Unknown USB microphone change')
     result={'HeadsetMic':{'device_id':owner['id'],'state':state}}
    elif op=='CameraEditing':
     edit=req['request']['data'];assert uuid.UUID(edit['session'])
     camera_editing=edit['devices'];assert set(camera_editing)<={camera['id']}
     result={'CameraEditing':{'session':edit['session'],'ready':camera_editing}}
    elif op=='SetCameraControl':
     command=req['request']['data'];assert command['device_id']==camera['id'];uuid.UUID(command['intent'])
     if os.environ.get('QA_MODE')=='camera_profile':assert camera_editing==[camera['id']]
     control=next(c for c in controls if c['id']==command['id']);previous=control['current'];value=command['value'];before=copy.deepcopy(controls)
     if command['connection']!=camera_connection():outcome={'status':'rejected','message':'Fixture: camera connection changed'}
     elif camera_live_mode=='reject':outcome={'status':'rejected','message':'Fixture: camera rejected the value'}
     elif previous!=value and previous!=command['expected_current']:outcome={'status':'rejected','message':'Fixture: camera changed externally'}
     elif previous!=value and (control['flags']&0x17 or value<control['minimum'] or value>control['maximum']):outcome={'status':'rejected','message':'Fixture: unavailable camera control'}
     else:
      if previous!=value:camera_writes+=1
      control['current']=value
      if os.environ.get('QA_CAMERA_STABILIZATION')=='1' and control['id']==0x009a0916 and value==1:
       next(c for c in controls if c['id']==0x009a090d)['current']=180
      if os.environ.get('QA_CAMERA_SHOW_MODE')=='1' and control['id']==0x10000006 and value==1:
       next(c for c in controls if c['id']==0x10000001)['current']=65
       next(c for c in controls if c['id']==0x009a090d)['current']=100
      dependencies={9963788:(9963802,value!=0),10094849:(10094850,value!=1),10094860:(10094858,value!=0)}
      if control['id'] in dependencies:
       target,automatic=dependencies[control['id']];dependent=next(c for c in controls if c['id']==target);dependent['flags']=(dependent['flags']|0x10) if automatic else (dependent['flags']&~0x10)
       if os.environ.get('QA_CAMERA_MANUAL')=='1' and control['id']==10094849 and automatic:dependent['current']=25
      outcome={'status':'uncertain','message':'Fixture: reply lost after write','before':before} if camera_live_mode=='uncertain' else {'status':'verified','previous':previous,'before':before,'controls':copy.deepcopy(controls)}
     result={'CameraControl':{'command':command,'outcome':outcome}}
    elif op=='CameraControls':result={'CameraControls':{'device_id':camera['id'],'connection':camera_connection(),'controls':controls}}
    elif op=='SelectProfile':snapshot['selected']=req['request']['data']['id'];result={'Snapshot':snapshot}
    elif op=='SaveMacro':
     m=copy.deepcopy(req['request']['data']['definition']);old=next((x for x in snapshot['macros'] if x['id']==m['id']),None)
     if (old is not None and old['revision']!=m['revision']) or (old is None and m['revision']!=0):
      c.sendall(json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':{'kind':'Conflict','message':'Fixture: macro revision conflict'}}}).encode()+b'\n');continue
     m['revision']+=1;snapshot['macros']=[m if x['id']==m['id'] else x for x in snapshot['macros']]+([] if old else [m]);result={'Snapshot':snapshot}
    elif op=='SaveProfile':
     profile=copy.deepcopy(req['request']['data']['profile']);profile['revision']+=1
     if os.environ.get('QA_G522_FACTORY_BANDS_MISSING')=='1':
      assert profile['devices'][headset['id']].get('onboard_parametric_eq') is None
     if os.environ.get('QA_G522_BATTERY_SAVER_MISSING')=='1':
      assert 'battery_saver' not in profile['devices'][headset['id']]['headset']
     exists=any(p['id']==profile['id'] for p in snapshot['profiles'])
     snapshot['profiles']=[profile if p['id']==profile['id'] else p for p in snapshot['profiles']]+([] if exists else [profile])
     if os.environ.get('QA_MODE') in ('profile_script','profile_gaming_keys','profile_mouse_buttons'):
      script=profile.get('script')
      snapshot['script_status']={'profile_id':profile['id'],'phase':'active','log':'Profile active\n','error':None,'gaming_keys_active':bool(script.get('gaming_keyboard')),'mouse_buttons_active':bool(script.get('gaming_mouse'))} if script and script.get('enabled') else None
     voice_settings=snapshot['voice'].get('settings')
     if voice_settings is not None and voice_settings['profile_id']==profile['id']:
      saved_voice=profile['devices'].get(voice_settings['device_id'],{}).get('voice')
      voice_settings['update_pending']=saved_voice is not None and saved_voice!=voice_baseline
     result={'Snapshot':snapshot}
    elif op=='ApplyButtonMappings':
     assert os.environ.get('QA_MODE')=='saved_button_mappings'
     data=req['request']['data'];saved=next(p for p in snapshot['profiles'] if p['id']==data['profile_id'])
     assert data['device_id']==mouse['id'] and data['expected_revision']==saved['revision']
     assert saved['button_mappings'][mouse['id']]=={'195':80}
     assert not assignment_mapping['flags']
     assignment_mapping['observation']=None
     assignment_mapping['target']=0x50
     assignment_mapping['writes'].append(0x50)
     result={'Applied':{'profile_id':saved['id'],'revision':saved['revision'],'report':{'device_id':mouse['id'],'applied':['Button 0x00C3 mapped to 0x0050 (readback verified)'],'unavailable':[],'errors':[]}}}
    elif op=='ApplyDevice':
     data=req['request']['data'];saved=next(p for p in snapshot['profiles'] if p['id']==data['profile_id'])
     assert saved['revision']==data['expected_revision'],('Unsaved/stale hardware revision',data,saved['revision'])
     assert data['device_id'] in saved['devices']
     applied='Synthetic hardware revision confirmed';apply_errors=[];additional_applied=[]
     if os.environ.get('QA_MODE')=='g522_lighting':
      assert data['device_id']==headset['id']
      zones=saved['devices'][headset['id']]['lighting_zones']
      assert len(zones)==1 and zones['0']['location']==4660,zones
      lighting=zones['0']['lighting']
      if lighting['effect']=='Static':
       assert lighting['color']==[35,100,150] and lighting['brightness']==50,lighting
       headset_state['lighting']['current']=[0,0,0,18,50,75,0,0,0,0]
      else:
       assert lighting['effect']=='Off',zones
       headset_state['lighting']['current']=[0]*10
      applied='Lighting (effect readback verified)'
     if os.environ.get('QA_MODE')=='g522_animated_lighting':
      assert data['device_id']==headset['id']
      zones=saved['devices'][headset['id']]['lighting_zones']
      assert len(zones)==1 and zones['0']['location']==4660,zones
      lighting=zones['0']['lighting']
      assert lighting['brightness']==80 and lighting['period_ms']==5000,lighting
      if lighting['effect']=='Cycle':
       assert lighting['saturation']==60,lighting
       current=[0,0,1,80,19,136,60,0,0,0]
      elif lighting['effect']=='Wave':
       assert lighting['saturation']==60 and lighting['wave_direction']=='ReverseHorizontal',lighting
       current=[0,0,2,80,19,136,60,2,0,0]
      else:
       assert lighting['effect']=='Breathing' and lighting['color']==[0,190,224],lighting
       current=[0,0,3,0,190,224,80,19,136,0]
      headset_state['lighting']['current']=current
      applied='Lighting (effect readback verified)'
     if os.environ.get('QA_MODE')=='g522_signature_lighting':
      assert data['device_id']==headset['id']
      zones=saved['devices'][headset['id']]['lighting_zones']
      assert len(zones)==1 and zones['0']['location']==4660,zones
      lighting=zones['0']['lighting']
      assert lighting['effect']=='Signature' and lighting['brightness']==60,lighting
      assert lighting['color']==[0,184,252] and lighting['secondary_color']==[255,0,171],lighting
      headset_state['lighting']['current']=[0,0,4,0,184,252,255,0,171,60]
      applied='Lighting (effect readback verified)'
     if os.environ.get('QA_MODE')=='g522_stored_custom':
      assert data['device_id']==headset['id']
      zones=saved['devices'][headset['id']]['lighting_zones']
      assert len(zones)==1 and zones['0']['location']==4660,zones
      assert zones['0']['lighting']['effect']=='Custom',zones
      headset_state['lighting']['current']=[0,0,5,9,8,7,6,5,4,3]
      applied='Lighting (effect readback verified)'
     if os.environ.get('QA_MODE')=='g522_signature_states':
      assert data['device_id']==headset['id']
      effects=saved['devices'][headset['id']]['signature_lighting']
      assert effects=={'Startup':{'enabled':False,'color':[0,184,252],'secondary_color':[255,0,171],'brightness':60},'Passive':{'enabled':False,'color':[0,184,252],'secondary_color':[255,0,171],'brightness':50}},effects
      for kind,settings in effects.items():headset_state['signature_lighting'][kind]['settings']=settings
      applied='Signature lighting (readback verified)'
     if os.environ.get('QA_MODE')=='g522_mic_led':
      assert data['device_id']==headset['id']
      assert saved['devices'][headset['id']]['headset']['mic_led'] is True
      headset_state['mic_led']=True
      applied='Microphone LED (readback verified)'
     if os.environ.get('QA_MODE')=='g522_audio_prompts':
      assert data['device_id']==headset['id']
      saved_headset=saved['devices'][headset['id']]['headset']
      assert saved_headset['prompt_frequency']=='Partial' and saved_headset['prompt_sound']=='EnglishVoice2',saved_headset
      headset_state['prompt_frequency']='Partial'
      headset_state['prompt_sound']['current']='EnglishVoice2'
      applied='Prompt frequency (readback verified)'
      additional_applied.append('Prompt sound (readback verified)')
     if os.environ.get('QA_MODE')=='g522_battery_saver':
      assert data['device_id']==headset['id']
      assert saved['devices'][headset['id']]['headset']['battery_saver'] is True
      headset_state['battery_saver']=True
      applied='Battery saver (readback verified)'
     if os.environ.get('QA_MODE')=='g522_sidetone':
      assert data['device_id']==headset['id']
      saved_sidetone=saved['devices'][headset['id']]['headset']['sidetone']
      assert saved_sidetone==67, saved_sidetone
      headset_state['sidetone']=67
      applied='Sidetone (readback verified)'
     if os.environ.get('QA_MODE') in ('g522_sleep','g522_sleep_only'):
      assert data['device_id']==headset['id']
      saved_headset=saved['devices'][headset['id']]['headset']
      assert saved_headset['sleep_minutes']==75, saved_headset
      headset_state['sleep_minutes']=75
      applied='Sleep timer (readback verified)'
      if os.environ.get('QA_MODE')=='g522_sleep_only':
       assert headset_state['sidetone'] is None
      else:
       headset_state['sidetone']=saved_headset['sidetone']
       additional_applied.append('Sidetone (readback verified)')
     if os.environ.get('QA_MODE')=='g522_parametric':
      assert data['device_id']==headset['id']
      saved_eq=saved['devices'][headset['id']]['onboard_parametric_eq']
      assert saved['devices'][headset['id']].get('onboard_eq') is None
      assert saved_eq['slot']==0 and len(saved_eq['bands'])==10, saved_eq
      assert saved_eq['bands'][1]=={'frequency_hz':65,'gain_steps':23,'q_steps':33}, saved_eq
      headset_state['onboard_parametric_eq']=copy.deepcopy(saved_eq)
      applied='Onboard parametric EQ (parameter readback verified)'
     if os.environ.get('QA_MODE')=='g522_presets':
      assert data['device_id']==headset['id']
      saved_settings=saved['devices'][headset['id']]
      slot=saved_settings['onboard_parametric_slot']
      assert slot==1 and saved_settings.get('onboard_parametric_eq') is None, saved_settings
      assert saved_settings.get('onboard_eq') is None
      headset_state['onboard_parametric_slots']['active']=slot
      headset_state['onboard_parametric_eq']['slot']=slot
      applied='Onboard EQ slot (readback verified)'
     if os.environ.get('QA_MODE')=='camera_apply_connection':
      assert data['device_id']==camera['id']
      if data.get('camera_connection')!=camera_connection():
       c.sendall(json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Err':{'kind':'Unavailable','message':'Camera connection changed before the profile could be applied'}}}).encode()+b'\n')
       continue
      next(control for control in controls if control['id']==9963776)['current']=saved['devices'][camera['id']]['camera']['9963776']
      camera_writes+=1
      applied='Brightness (readback verified)'
     if os.environ.get('QA_MODE')=='litra_light':
      assert data['device_id']==light['id']
      light_state['illumination']['current']=copy.deepcopy(saved['devices'][light['id']]['illumination'])
      applied='Illumination (readback verified)'
     if os.environ.get('QA_MODE')=='lighting_zones':
      assert data['device_id']==mouse['id']
      device_settings=saved['devices'][mouse['id']]
      lighting_applies.append(copy.deepcopy(device_settings.get('lighting_zones',{})))
      applied='Lighting (RAM only, readback verified)'
     if os.environ.get('QA_MODE')=='wheel_range_profile':
      assert data['device_id']==g29['id']
      degrees=saved['devices'][g29['id']]['wheel_range']
      assert degrees==720
      snapshot['wheels'][g29['id']]['range_degrees']=degrees
      applied=f'Steering range {degrees}° (readback verified)'
     result={'Applied':{'profile_id':saved['id'],'revision':saved['revision'],'report':{'device_id':data['device_id'],'applied':[applied,*additional_applied],'unavailable':[],'errors':apply_errors}}}
    elif op=='ImportProfile':
     imported=json.loads(req['request']['data']['json'])
     assert expected_imports and imported==expected_imports[0],('Unexpected imported body',imported)
     assert imported['id'] not in [p['id'] for p in snapshot['profiles']]
     expected_imports.pop(0);snapshot['profiles'].append(imported);result={'Snapshot':snapshot}
    elif op=='RunMacro' and os.environ.get('QA_MODE')=='macro_playback':
     assert req['request']['data']=={'id':demo_macro['id'],'expected_revision':demo_macro['revision']}
     snapshot['macro_status']='Macro running';result={'Snapshot':snapshot}
    elif op=='StopMicrophone':
     snapshot['voice'].update(phase='',settings=None,applied_character=None,in_place_meter=False,frames=0,peak=0.)
     voice_baseline=None
     result={'MicrophoneStatus':snapshot['voice']} if protocol_version>=35 else {'Snapshot':snapshot}
    elif op in ('StartMicrophone','RestartMicrophone'):
     data=req['request']['data'];source=data['source']
     automatic_source_serial=None
     selected_source_serial=None
     if isinstance(source,dict) and 'selected_source' in source:
      matches=[row for row in snapshot['audio_sources'] if row['name']==source['selected_source'] and not row['monitor'] and not row['processed']]
      assert len(matches)==1 and matches[0]['serial']==source['serial'],('Stale selected source',source,matches)
      selected_source_serial=source['serial']
      source=source['selected_source']
     elif isinstance(source,dict):
      matches=[row for row in snapshot['audio_sources'] if row.get('association',{}).get('device_id')==data['device_id'] and not row['monitor'] and not row['processed']]
      assert len(matches)==1 and (matches[0]['name'],matches[0]['association']['serial'])==(source['device_source'],source['serial']),('Stale attached source',source,matches)
      automatic_source_serial=source['serial']
      source=source['device_source']
     mode=os.environ.get('QA_MODE')
     in_place=mode in ('in_place_microphone', 'microphone_device_scope')
     saved=next(p for p in snapshot['profiles'] if p['id']==data['profile_id'])
     if protocol_version>=27:
      assert saved['revision']==data['expected_revision'],('Unsaved/stale microphone revision',data,saved['revision'])
     if op=='RestartMicrophone' and restart_reply_input is not None:
      snapshot['voice']['input']=restart_reply_input
      restart_reply_input=None
     else:
      voice_baseline=copy.deepcopy(saved['devices'][data['device_id']]['voice'])
      blue_voice=voice_baseline.get('blue_voice')
      empty_effects=(blue_voice is not None and voice_baseline.get('character','off')=='off'
                     and not any(blue_voice[stage][flag] for stage,flag in VOICE_STAGE_FLAGS))
      phase='Processing'
      if in_place:
       if op=='RestartMicrophone' and snapshot['voice']['input']==source:
        phase=snapshot['voice']['phase']
       else:
        phase='Waiting for audio'
      snapshot['voice'].update(phase=phase,input=source,output=source if in_place else 'Logilux Microphone',
                               effects_bypassed=voice_baseline['bypass'] or empty_effects,
                               applied_character='off' if voice_baseline['bypass'] else voice_baseline.get('character','off'),
                               frames=0 if in_place else 53248,peak=0. if in_place else .63,in_place=in_place,in_place_meter=False,
                               started_without_direct_policy=mode in ('missing_microphone_policy', 'appimage_audio'),
                               settings=dict(profile_id=saved['id'],device_id=data['device_id'],
                                             revision=saved['revision'],update_pending=False,
                                             automatic_source_serial=automatic_source_serial,
                                             selected_source_serial=selected_source_serial))
     result={'MicrophoneRestarted':snapshot['voice']} if op=='RestartMicrophone' and protocol_version>=25 else {'Snapshot':snapshot}
    elif op in ('StartPlaybackEq','UpdatePlaybackEq'):
     data=req['request']['data'];saved=next(p for p in snapshot['profiles'] if p['id']==data['profile_id'])
     assert saved['revision']==data['expected_revision'],('Unsaved/stale playback revision',data,saved['revision'])
     owner={'profile_id':saved['id'],'device_id':data['device_id'],'revision':saved['revision']}
     device_settings=saved['devices'].get(data['device_id'],{})
     gains=device_settings.get('eq',[0.]*10)
     layout=device_settings.get('playback_layout','Stereo')
     levels=device_settings.get('surround_levels',[10]*8)
     room=device_settings.get('surround_room','Gaming')
     stereo_presentation=device_settings.get('stereo_presentation','Off')
     if op=='StartPlaybackEq':
      assert snapshot['playback']['phase']!='Running','Duplicate Start while running'
      matches=[sink for sink in snapshot['audio'] if sink['name']==data['sink'] and sink.get('device_id')==data['device_id'] and not sink.get('playback_error') and not sink['name'].startswith('logilux_headphones_')]
      assert len(matches)==1 and matches[0]['volume_target']==data['expected_output'],('Wrong or stale EQ output',data,matches)
      mode=os.environ.get('QA_MODE')
      opens_export=data.get('surround_output')=='LogiluxHeadphones'
      direct_surround=mode=='in_place_surround' and layout!='Stereo' and not opens_export
      in_place=(mode=='in_place_playback' and layout=='Stereo') or direct_surround
      activity='WaitingForStream' if direct_surround else None
      snapshot['playback'].update(in_place=in_place,surround_activity=activity,output=data['sink'] if in_place else 'logilux_headphones_fixture',target={'name':data['sink'],**data['expected_output'],'layout':'Stereo'},
                                  started_without_direct_policy=mode in ('missing_playback_policy','appimage_audio') and layout=='Stereo')
     else:
      current=snapshot['playback']['owner'];assert snapshot['playback']['phase']=='Running' and current['profile_id']==owner['profile_id'] and current['device_id']==owner['device_id']
      assert snapshot['playback'].get('layout','Stereo')==layout,'A format change must restart playback'
     snapshot['playback'].update(phase='Running',owner=owner,gains=copy.deepcopy(gains),levels=copy.deepcopy(levels),room=room,stereo_presentation=stereo_presentation,layout=layout,error=None)
     result={'Playback':snapshot['playback']}
    elif op=='StopPlaybackEq':snapshot['playback'].update(phase='Stopped',peak=0.,error=None,surround_activity=None);result={'Playback':snapshot['playback']}
    else:raise RuntimeError('Disallowed fixture operation: '+op)
    reply_bytes=json.dumps({'version':req['version'],'service_version':service_build,'id':req['id'],'result':{'Ok':result}}).encode()+b'\n'
    c.sendall(reply_bytes)
    if os.environ.get('QA_CAMERA_SHOW_MODE')=='1':
     sent=json.loads(reply_bytes)['result']['Ok']
     if op=='SetCameraControl' and sent['CameraControl']['outcome']['status']=='verified':
      verified_camera_replies.append(sent['CameraControl']['command']['intent'])
     if op=='AutomaticReadDevice' and 'CameraControls' in sent:
      observed={c['id']:c['current'] for c in sent['CameraControls']['controls']}
      automatic_framing_replies.append((observed.get(0x10000001),observed.get(0x009a090d)))
   except (BrokenPipeError,ConnectionResetError) as e:
    if op=='StartCameraPreview':preview.increment('cancelled_replies')
    else:errors.append(str(e))
   except Exception as e:errors.append(f'{op}: {e!r}')
session=app=log=None;completed=False;commands_processed=0
backend=os.environ.get('LOGILUX_UI_BACKEND','x11')
def cleanup():
 release_reply.set()
 if app is not None:NativeSession.stop_process(app)
 stop.set()
 if thread is not None and thread.ident is not None:thread.join(timeout=2)
 preview.close()
 if listener is not None:listener.close()
 if session is not None:session.close()
 if log is not None:log.close()
 shutil.rmtree(state)
 (qa/'ui-fixture-result.json').write_text(json.dumps({'requests':requests,'request_details':request_details,'request_count':len(requests),'errors':errors,'physical_writes':False,'state':str(state),'state_removed':not state.exists(),'backend':backend,'completed':completed and not errors,'commands_processed':commands_processed,'preview':preview.snapshot(),'camera_writes':camera_writes},indent=2))
 if completed:assert not errors,errors
try:
 listener=socket.socket(socket.AF_UNIX);listener.bind(str(state/'service.sock'));(state/'service.sock').chmod(0o600);listener.listen();listener.settimeout(.2)
 thread=threading.Thread(target=serve,daemon=True);thread.start()
 session=NativeSession(qa,state,backend,desktop=os.environ.get("LOGILUX_UI_DESKTOP")=="1");session.start();env=session.app_env
 if os.environ.get('QA_MODE')=='gnome_setup':
  env['XDG_CURRENT_DESKTOP']='GNOME'
 if os.environ.get('QA_MODE')=='appimage_audio':
  fixture_home=state/'audio-fixture-home';fixture_home.mkdir(mode=0o700)
  env['HOME']=str(fixture_home)
  binary=os.environ['LOGILUX_UI_BINARY']
  subprocess.run([binary,'audio-setup','install'],env=env,check=True,capture_output=True,timeout=12)
  staged=fixture_home/'.local/share/logilux/audio/current/share/wireplumber/scripts/logilux/eq-leases.lua'
  staged.write_text('-- Older portable policy fixture\n')
 if os.environ.get('QA_MODE')=='steam_library':
  fixture_home=state/'steam-fixture-home';fixture_home.mkdir()
  env.update(HOME=str(fixture_home),SNAP_USER_DATA=str(fixture_home/'snap'))
  steamapps=Path(env['XDG_DATA_HOME'])/'Steam'/'steamapps';steamapps.mkdir(parents=True)
  for app_id,name in [(971234,'Example Space Game'),(971235,'Example Racing Game')]:
   (steamapps/f'appmanifest_{app_id}.acf').write_text(f'"AppState" {{ "appid" "{app_id}" "name" "{name}" "installdir" "{name}" "StateFlags" "4" }}\n')
 log=(qa/'ui-fixture.log').open('w')
 app=subprocess.Popen([os.environ.get('LOGILUX_UI_BINARY',str(root/'target/release/logilux')),'gui','--state-dir',str(state)],env=env,stdout=log,stderr=log,start_new_session=True)
 from Xlib import display as xd,X,XK
 from Xlib.ext import xtest
 xc=xd.Display(session.display);xtst=ctypes.CDLL('libXtst.so.6');x11=ctypes.CDLL('libX11.so.6');x11.XOpenDisplay.argtypes=[ctypes.c_char_p];x11.XOpenDisplay.restype=ctypes.c_void_p;x11.XFlush.argtypes=[ctypes.c_void_p]
 display=x11.XOpenDisplay(session.display.encode());xtst.XTestFakeMotionEvent.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_ulong];xtst.XTestFakeButtonEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint,ctypes.c_int,ctypes.c_ulong]
 def key(names):
  codes=[xc.keysym_to_keycode(XK.string_to_keysym(n)) for n in names]
  assert all(codes),names
  for c in codes:xtest.fake_input(xc,X.KeyPress,c)
  for c in reversed(codes):xtest.fake_input(xc,X.KeyRelease,c)
  xc.sync()
 def type_text(value):
  for char in value:
   sym=ord(char);code=xc.keysym_to_keycode(sym);assert code,char
   shift=xc.keycode_to_keysym(code,0)!=sym
   if shift:xtest.fake_input(xc,X.KeyPress,xc.keysym_to_keycode(XK.string_to_keysym('Shift_L')))
   xtest.fake_input(xc,X.KeyPress,code);xtest.fake_input(xc,X.KeyRelease,code)
   if shift:xtest.fake_input(xc,X.KeyRelease,xc.keysym_to_keycode(XK.string_to_keysym('Shift_L')))
  xc.sync()
 def motion(x,y):
  origin=xc.screen().root.translate_coords(w,0,0)
  xtst.XTestFakeMotionEvent(display,0,origin.x+int(x),origin.y+int(y),0)
 def read_text(path,region=None):
  # Tesseract 4 misreads light text on dark pills; normalize contrast and scale.
  normalized=qa/'ocr-input.png'
  crop=[]
  if region is not None:
   x,y,width,height=map(int,region);assert x>=0 and y>=0 and width>0 and height>0
   crop=['-crop',f'{width}x{height}+{x}+{y}','+repage']
  subprocess.run([shutil.which('magick') or 'convert',str(path),*crop,'-colorspace','Gray','-negate','-resize','200%',str(normalized)],check=True)
  return subprocess.check_output(['tesseract',str(normalized),'stdout',*(['--psm','7'] if region is not None else [])],stderr=subprocess.DEVNULL,text=True).casefold()
 def accent_regions(path,logo=False):
  # Whole-page OCR merges dark text into lime button borders. Locate the actual
  # painted buttons, then read the same pixels as individual lines; never invent
  # text or click a coordinate without an exact OCR match.
  result=subprocess.check_output([shutil.which('magick') or 'convert',str(path),'-alpha','off','-fuzz','2%','-fill','white','-opaque','#D2F65A','-fill','black','+opaque','white','-threshold','99%','-depth','8','-define','connected-components:verbose=true','-connected-components','8','null:'],text=True)
  regions=[]
  for line in result.splitlines():
   match=re.match(r'\s*\d+:\s+(\d+)x(\d+)\+(\d+)\+(\d+) ',line)
   if match and any(color in line for color in ('srgb(255,255,255)','gray(255)','gray(100%)')):
    width,height,x,y=map(int,match.groups())
    if ((19<=width<=24 and 19<=height<=24) if logo else (width>=60 and 18<=height<=64)):
     regions.append([max(0,x-4),max(0,y-4),width+8,height+8])
     # Rounded borders can make PSM7 discard the whole line (Retry preview).
     # Read the actual interior too, retaining exact text and coordinate offsets.
     if not logo and height>=26:regions.append([x+4,y+4,width-8,height-8])
     # Exclude the second border when a dark button has a lime focus ring.
     if not logo and height>=36:regions.append([x+9,y+10,width-18,height-20])
  return regions
 def clipboard_text():
  if backend=='wayland':return session.clipboard_text()
  import select
  receiver=xc.screen().root.create_window(0,0,1,1,0,X.CopyFromParent,X.InputOnly,X.CopyFromParent)
  prop=xc.intern_atom('LOGILUX_QA_CLIPBOARD');selection=xc.intern_atom('CLIPBOARD')
  try:
   receiver.convert_selection(selection,xc.intern_atom('UTF8_STRING'),prop,X.CurrentTime);xc.flush();deadline=time.monotonic()+3
   while time.monotonic()<deadline:
    while xc.pending_events():
     event=xc.next_event()
     if event.type==X.SelectionNotify and event.selection==selection:
      assert event.property!=X.NONE,'Clipboard owner rejected UTF8 text'
      value=receiver.get_full_property(prop,X.AnyPropertyType)
      assert value is not None,'Clipboard did not return text'
      return bytes(value.value).decode('utf-8')
    select.select([xc.fileno()],[],[],.1)
   raise AssertionError('Clipboard reply timed out')
  finally:receiver.destroy();xc.flush()
 def capture(name):
  # Hide Weston's software pointer for OCR only when no drag/button is held.
  # Moving a held pointer would edit the very control this capture observes.
  held=bool(xc.screen().root.query_pointer().mask & (X.Button1Mask|X.Button2Mask|X.Button3Mask|X.Button4Mask|X.Button5Mask))
  if backend=='wayland' and not held:
   xtst.XTestFakeMotionEvent(display,0,2,2,0);x11.XFlush(display);time.sleep(.1)
  subprocess.run(['import','-display',session.display,'-window',str(w.id),str(qa/name)],check=True);print(json.dumps({'capture':str(qa/name),'pointer_held':held,'requests':requests[-8:],'request_count':len(requests),'errors':errors}),flush=True)
 def find_app_window(parent):
  for window in parent.query_tree().children:
   try:
    if window.get_wm_name()=='Logilux':return window
    found=find_app_window(window)
    if found:return found
   except Exception:continue
  return None
 session.wait_client(app,qa/'ui-fixture.log')
 deadline=time.monotonic()+15;w=None;observed={}
 while time.monotonic()<deadline:
  assert app.poll() is None,('Application exited',app.returncode,(qa/'ui-fixture.log').read_text()[-4000:])
  session.ensure_alive(app)
  screen_root=xc.screen().root
  if backend=='wayland':
   visible=[window for window in screen_root.query_tree().children if window.get_attributes().map_state==X.IsViewable]
   w=max(visible,key=lambda window:window.get_geometry().width*window.get_geometry().height,default=None)
  else:
   if session.desktop:w,observed=managed_x11_window(xc,screen_root,app.pid,'Logilux')
   if w is None:w=find_app_window(screen_root)
  if w is not None and w.get_attributes().map_state==X.IsViewable:break
  w=None;time.sleep(.1)
 assert w is not None,('Window did not appear within 15 seconds',observed,(qa/'ui-fixture.log').read_text()[-4000:])
 # In desktop Wayland mode this X window is the compositor, not the client.
 # Keep its 1600x1000 output so a normally positioned 1280x800 app fits inside it.
 if not (backend=='wayland' and session.desktop):w.configure(x=0,y=0,width=1280,height=800)
 w.set_input_focus(X.RevertToParent,X.CurrentTime);xc.sync();time.sleep(.4);capture('native-home.png')
 initial=read_text(qa/'native-home.png')
 initial_expected={'empty':'connect your gear','service_upgrade':'service upgrade required','automatic':'4 devices detected','application_focus':'3 devices detected','profile_gaming_keys':'3 devices detected','profile_mouse_buttons':'4 devices detected','audio_overview':'3 devices detected','usb_mic_levels':'3 devices detected','onboard_profiles':'1 device detected','assignment_controls':'1 device detected','assignment_remap':'1 device detected','saved_button_mappings':'1 device detected','button_macro':'1 device detected','lighting_effects':'1 device detected','lighting_zones':'1 device detected','dpi_steps':'1 device detected'}.get(os.environ.get('QA_MODE'),'2 devices detected')
 assert initial_expected in initial or (modern_extended and '3 devices detected' in initial),initial
 last_text_target=None;closed_expected=False
 saved_text_targets={}
 for line in sys.stdin:
  command=json.loads(line);action=command['action']
  commands_processed+=1
  if action=='quit':break
  if action=='assert_closed':
   assert app.wait(timeout=5)==0,'Application did not close cleanly'
   closed_expected=True;continue
  if closed_expected:assert action in ('assert_camera_hardware','assert_preview','assert_ops'),('Unexpected UI action after close',action)
  else:session.ensure_alive(app)
  if action=='assert_backend':session.assert_backend(app,qa/'ui-fixture.log',command['backend']);continue
  if action=='clipboard_set':session.set_clipboard(command['text']);continue
  if action=='clipboard_profile':
   imported=copy.deepcopy(snapshot['profiles'][0]);imported.update(id=str(uuid.uuid4()),name=command['name'],revision=0,persistent=False)
   imported['devices']['qa-headset']['voice']['character']=command['character']
   expected_imports.append(imported);session.set_clipboard(json.dumps(imported,ensure_ascii=False));continue
  if action=='capture':capture(command['path']);continue
  if action=='preview_fixture':
   assert command['mode'] in ('normal','error','busy','replaced','disconnected','delay','stall','appearance')
   preview.mode=command['mode'];continue
  if action == 'assert_preview_stops_without_redraw':
   # Pause only this fixture's compositor, which sends no visibility event.
   import signal
   assert backend == 'wayland' and session.compositor is not None
   before = preview.snapshot()
   assert (before['opens'], before['stopped'], before['active']) == (1, 0, 1), before
   session.compositor.send_signal(signal.SIGSTOP)
   try:
    time.sleep(.25)
    assert preview.snapshot()['active'] == 1, 'A short redraw delay stopped preview'
    until = time.monotonic() + 5
    while True:
     stats = preview.snapshot()
     if (stats['cleanups'], stats['stopped'], stats['active']) == (1, 1, 0):
      break
     assert time.monotonic() < until, ('Preview kept capturing without redraws', stats)
     time.sleep(.025)
   finally:
    session.compositor.send_signal(signal.SIGCONT)
   continue
  if action=='assert_preview':
   until=time.monotonic()+command.get('timeout',5)
   while True:
    stats=preview.snapshot()
    valid=all(stats[k]==v for k,v in command.get('counts',{}).items()) and all(stats[k]>=v for k,v in command.get('minimum',{}).items())
    if valid:break
    assert time.monotonic()<until,(command,stats);time.sleep(.02)
   continue
  if action=='focus_other':
   assert os.environ.get('QA_MODE')=='macro_playback'
   screen=xc.screen()
   other=screen.root.create_window(0,0,120,80,0,screen.root_depth,X.InputOutput,X.CopyFromParent)
   other.set_wm_name('Logilux playback focus target')
   other.map();xc.sync()
   deadline=time.monotonic()+1
   while other.get_attributes().map_state!=X.IsViewable:
    assert time.monotonic()<deadline,'Focus target did not map'
    time.sleep(.025)
   other.set_input_focus(X.RevertToParent,X.CurrentTime);xc.sync()
   assert xc.get_input_focus().focus.id==other.id
   continue
  if action=='wait':time.sleep(command['seconds']);continue
  if action=='chrome':
   assert command['button'] in ('minimize','close')
   capture('chrome-target.png')
   if backend=='wayland':
    geometries=re.findall(r'xdg_surface[#@]\d+\.set_window_geometry\(-?\d+,\s*-?\d+,\s*(\d+),\s*(\d+)\)',(qa/'ui-fixture.log').read_text());assert geometries
    width,height=map(int,geometries[-1]);logos=accent_regions(qa/'chrome-target.png',logo=True);assert len(logos)==1,logos
    left,top=logos[0][0]+4-13,logos[0][1]+4-14
   else:left=top=0;width=w.get_geometry().width
   target=(left+width-(102 if command['button']=='minimize' else 32),top+24)
   motion(*target)
   x11.XSync.argtypes=[ctypes.c_void_p,ctypes.c_int]
   x11.XSync(display,0)
   origin=xc.screen().root.translate_coords(w,0,0)
   pointer=xc.screen().root.query_pointer()
   assert (pointer.root_x,pointer.root_y)==(origin.x+target[0],origin.y+target[1]),('Title bar pointer clipped',target,(pointer.root_x,pointer.root_y))
   xtst.XTestFakeButtonEvent(display,1,1,0);x11.XFlush(display);time.sleep(.08)
   xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display);time.sleep(.4);continue
  if action=='assert_hidden':
   if backend=='x11':assert w.get_attributes().map_state!=X.IsViewable,'Owned app did not minimize'
   else:
    assert '.set_minimized(' in (qa/'ui-fixture.log').read_text(),'No native Wayland minimize request'
    capture('minimized.png');assert not accent_regions(qa/'minimized.png',logo=True),'Owned Wayland client remained visible'
   continue
  if action=='modern_receiver_slot_change':
   assert modern_unpair
   modern_pairing['pairing_inventory'][1]['name']='Changed Keys'
   continue
  if action=='connect_fixture_camera':
   device_id=command.get('id','qa-background-camera')
   assert all(entry['id']!=device_id for entry in snapshot['devices'])
   snapshot['devices']=[*snapshot['devices'],dict(camera,id=device_id,name='Background fixture camera')]
   continue
  if action=='camera_reconnect':camera_generation+=1;continue
  if action=='camera_external_framing':
   assert os.environ.get('QA_CAMERA_SHOW_MODE')=='1'
   assert next(c['current'] for c in controls if c['id']==0x10000006)==1
   deadline=time.monotonic()+8
   while len(verified_camera_replies)<command.get('after_verified_write',0):
    assert time.monotonic()<deadline,('Camera write reply not delivered',verified_camera_replies,command)
    time.sleep(.025)
   start=len(automatic_framing_replies)
   next(c for c in controls if c['id']==0x10000001)['current']=command['fov']
   next(c for c in controls if c['id']==0x009a090d)['current']=command['zoom']
   deadline=time.monotonic()+8
   expected=(command['fov'],command['zoom'])
   while expected not in automatic_framing_replies[start:]:
    assert time.monotonic()<deadline,('No automatic framing reply after external event',expected,automatic_framing_replies[start:])
    time.sleep(.025)
   continue
  if action=='assert_camera_writes':
   assert camera_writes==command['count'],('Unexpected camera writes',camera_writes,command)
   continue
  if action=='assert_camera_hardware':
   end=time.monotonic()+5
   while True:
    actual=next(c['current'] for c in controls if c['id']==command['id'])
    good=('different_from' not in command or actual!=command['different_from']) and ('value' not in command or actual==command['value']) and actual>=command.get('minimum',-2147483648) and actual<=command.get('maximum',2147483647)
    if good:break
    assert time.monotonic()<end,('Camera hardware fixture did not change',actual,command,requests,errors)
    time.sleep(.05)
   continue
  if action=='assert_camera_pixels':
   capture(command.get('path','camera-pixels.png'))
   value=next(c['current'] for c in controls if c['id']==9963776)
   histogram=subprocess.check_output([shutil.which('magick') or 'convert',str(qa/command.get('path','camera-pixels.png')),'-depth','8','-format','%c','histogram:info:-'],text=True)
   color=f'#{value:02X}468C'
   count=sum(int(m[1]) for m in re.finditer(r'(?m)^\s*(\d+):.*'+color+r'\b',histogram,re.I))
   assert count>1000,('Camera image does not reflect verified control',value,count,color)
   continue
  if action=='camera_live_fixture':camera_live_mode=command['mode'];continue
  if action in ('assert_same_crop','assert_changed_crop'):
   region=list(map(int,command['region']));assert len(region)==4 and min(region)>=0 and min(region[2:])>0
   x,y,width,height=region;paths=command['paths'];assert len(paths)==2
   cropped=[]
   for index,name in enumerate(paths):
    path=qa/f'constant-region-{index}.png'
    subprocess.run([shutil.which('magick') or 'convert',str(qa/name),'-crop',f'{width}x{height}+{x}+{y}','+repage',str(path)],check=True)
    cropped.append(path)
   compare=[shutil.which('magick'),'compare'] if shutil.which('magick') else [shutil.which('compare')]
   result=subprocess.run([*compare,'-metric','AE',*map(str,cropped),'null:'],capture_output=True,text=True)
   expected_code=0 if action=='assert_same_crop' else 1
   assert result.returncode==expected_code,(action,region,paths,result.stderr)
   continue
  if action=='assert_preview_preference':
   path=state/'ui-preferences.json';assert path.is_file() and path.stat().st_mode&0o777==0o600
   prefs=json.loads(path.read_text()).get('camera_preview',{})
   expected=dict(mirror=command['mirror'],grid=command['grid']);device_id=command.get('device_id',camera['id'])
   assert prefs.get(device_id,dict(mirror=False,grid=False))==expected,prefs
   if not any(expected.values()):assert device_id not in prefs,prefs
   continue
  if action=='assert_preview_resolutions':
   actual=[r['data'].get('resolution') for r in request_details if r['op']=='StartCameraPreview']
   assert actual==command['resolutions'],(actual,command)
   if 'intervals' in command:
    intervals=[r['data'].get('frame_interval') for r in request_details if r['op']=='StartCameraPreview']
    assert intervals==command['intervals'],(intervals,command)
   continue
  if action=='assert_preview_appearance':
   path=qa/command['path'];capture(command['path'])
   convert=shutil.which('magick') or shutil.which('convert')
   width,height=map(int,subprocess.check_output([convert,str(path),'-format','%w %h','info:'],text=True).split())
   raw=subprocess.check_output([convert,str(path),'-alpha','off','-depth','8','rgb:-'])
   assert len(raw)==width*height*3
   blue,orange=(40,72,160),(160,55,40)
   left,right=(orange,blue) if command['mirror'] else (blue,orange)
   def pixel(x,y):
    start=(y*width+x)*3;return tuple(raw[start:start+3])
   points=[(i%width,i//width) for i in range(width*height) if tuple(raw[3*i:3*i+3]) in (blue,orange)]
   assert len(points)>1000,'Generated asymmetric preview not rendered'
   x0=min(x for x,y in points);x1=max(x for x,y in points)
   y0=min(y for x,y in points);y1=max(y for x,y in points)
   assert x1-x0>100 and y1-y0>60,(x0,y0,x1,y1)
   if 'aspect' in command:
    assert abs((x1-x0+1)/(y1-y0+1)-command['aspect'])<.035,((x0,y0,x1,y1),command)
   def x(f):return round(x0+(x1-x0)*f)
   def y(f):return round(y0+(y1-y0)*f)
   assert pixel(x(.25),y(.5))==left and pixel(x(.75),y(.5))==right,(pixel(x(.25),y(.5)),pixel(x(.75),y(.5)),command)
   for fraction in (1/3,2/3):
    for other in (1/6,5/6):
     vertical=[sum(pixel(x(fraction)+delta,y(other))) for delta in range(-2,3)]
     horizontal=[sum(pixel(x(other),y(fraction)+delta)) for delta in range(-2,3)]
     v_base=sum(left if fraction<.5 else right);h_base=sum(left if other<.5 else right)
     if command['grid']:
      assert max(vertical)>v_base+65 and max(horizontal)>h_base+65,(vertical,horizontal,command)
     else:
      assert max(vertical)==v_base and max(horizontal)==h_base,(vertical,horizontal,command)
   continue
  if action=='assert_preview_pixels':
   for name in command['paths']:
    result=subprocess.check_output([shutil.which('magick') or 'convert',str(qa/name),'-depth','8','-format','%c','histogram:info:-'],text=True)
    blue=sum(int(m[1]) for m in re.finditer(r'(?m)^\s*(\d+):.*#3178A5\b',result,re.I))
    assert blue>1000,('Missing generated preview pixels',name,blue)
   compare=[shutil.which('magick'),'compare'] if shutil.which('magick') else [shutil.which('compare')]
   result=subprocess.run([*compare,'-metric','AE',str(qa/command['paths'][0]),str(qa/command['paths'][1]),'null:'],capture_output=True,text=True)
   assert result.returncode in (0,1),result.stderr
   assert float(result.stderr.strip().split()[0])>1000,('Preview did not change',result.stderr)
   continue
  if action=='assert_auto_reads_quiet':
   device_id=command['device_id']
   count=lambda:sum(r['op']=='AutomaticReadDevice' and r['data']['device_id']==device_id for r in request_details)
   before=count();duration=float(command['seconds']);assert 0<duration<=5
   time.sleep(duration);assert count()==before,(device_id,before,count())
   continue
  if action=='assert_auto_reads':
   wait=float(command.get('timeout',0));assert 0<=wait<=30
   until=time.monotonic()+wait
   while True:
    automatic=[r['data']['device_id'] for r in request_details if r['op']=='AutomaticReadDevice']
    valid=all(automatic.count(k)==v for k,v in command.get('counts',{}).items()) and all(automatic.count(k)>=v for k,v in command.get('minimum',{}).items())
    if valid or time.monotonic()>=until:break
    time.sleep(.025)
   for device_id,count in command.get('counts',{}).items():assert automatic.count(device_id)==count,(device_id,count,automatic)
   for device_id,count in command.get('minimum',{}).items():assert automatic.count(device_id)>=count,(device_id,count,automatic)
   assert all(r['data']['connection_epoch']>0 for r in request_details if r['op']=='AutomaticReadDevice')
   assert not any(op in requests for op in ['ApplyDevice','SetHostControl','StartMicrophone','RestartMicrophone','RunMacro']),requests
   continue
  if action=='assert_ops':
   if quiet_for:=command.get('quiet_for'):
    assert 0<quiet_for<=2
    before={op:requests.count(op) for op in command['quiet_ops']}
    time.sleep(quiet_for)
    assert before=={op:requests.count(op) for op in before},(before,requests)
   if 'voice_input' in command:assert snapshot['voice']['input']==command['voice_input'],snapshot['voice']
   if 'combined_pedal_changes' in command:
    actual=[row['data']['change']['mode'] for row in request_details if row['op']=='WheelCombinedPedals' and row['data']['change'] is not None]
    assert actual==command['combined_pedal_changes'],actual
   if 'accessory_edits' in command:
    actual=[[row['data']['change']['expected']['mode']['mode'],row['data']['change']['value']] for row in request_details if row['op']=='WheelAccessory' and row['data']['change'] is not None]
    assert actual==command['accessory_edits'],actual
   if 'pedal_curve_edits' in command:
    actual=[row['data']['change']['edit'] for row in request_details if row['op']=='WheelPedalCurve' and row['data']['change'] is not None]
    assert actual==command['pedal_curve_edits'],actual
   if 'volume_requests' in command:
    actual=[row['data'] for row in request_details if row['op']=='SetAudioVolume']
    assert actual==command['volume_requests'],actual
   for op,devices in command.get('device_requests',{}).items():
    actual=[row['data']['device_id'] for row in request_details if row['op']==op]
    assert actual==devices,(op,devices,actual)
   for assertion, operation in [('voice_start_source','StartMicrophone'),('voice_restart_source','RestartMicrophone')]:
    if assertion in command:
     source=[row['data']['source'] for row in request_details if row['op']==operation][-1]
     assert source==command[assertion],(source,command[assertion])
   operations=[op for op in requests if op!='Snapshot'];cursor=0
   for expected in command['sequence']:cursor=operations.index(expected,cursor)+1
   for op,count in command.get('counts',{}).items():assert requests.count(op)==count,(op,count,requests)
   continue
  if action=='wheel_accessory_mode':
   assert os.environ.get('QA_MODE')=='wheel_accessory'
   snapshot['wheel_accessory_fixture']=accessory_modes[command['mode']]
   continue
  if action=='button_reporting_flags':
   assignment_mapping['flags']=command['flags']
   continue
  if action=='assert_button_writes':
   assert assignment_mapping["writes"]==command["targets"],assignment_mapping
   continue
  if action=='assert_profile_bindings':
   assert snapshot['profiles'][0]['bindings']==command['value'],snapshot['profiles'][0]['bindings']
   continue
  if action=='assert_profile_button_mappings':
   actual=snapshot['profiles'][0].get('button_mappings',{}).get(mouse['id'],{})
   assert actual==command['value'],(actual,command['value'])
   continue
  if action=='assert_profile_button_macros':
   macros={macro['name']:macro['id'] for macro in snapshot['macros']}
   expected={control:macros[name] for control,name in command['value'].items()}
   actual=snapshot['profiles'][0].get('button_macros',{}).get(mouse['id'],{})
   assert actual==expected,(actual,expected)
   continue
  if action=='assert_profile_application':
   actual=snapshot['profiles'][0]['application']
   assert actual==command['value'],actual
   continue
  if action=='assert_profile_script':
   profile=next(profile for profile in snapshot['profiles'] if profile['name']==command['name'])
   script=profile.get('script')
   if command.get('removed'):assert script is None,script
   else:assert script and script['enabled']==command['enabled'] and 'PROFILE_ACTIVATED' in script['source'],script
   if 'source' in command:assert script['source']==command['source'],script
   if 'gaming_keyboard' in command:assert script.get('gaming_keyboard')==command['gaming_keyboard'],script
   if 'gaming_mouse' in command:assert script.get('gaming_mouse')==command['gaming_mouse'],script
   continue
  if action=='assert_profile_activation':
   profile=next(profile for profile in snapshot['profiles'] if profile['name']==command['name'])
   assert profile.get('apply_on_activation',False)==command['enabled'],profile
   if 'playback' in command:assert profile.get('follow_playback_eq',False)==command['playback'],profile
   if 'microphone' in command:assert profile.get('follow_microphone',False)==command['microphone'],profile
   if 'camera' in command:assert profile.get('follow_camera',False)==command['camera'],profile
   if 'button_macros' in command:assert profile.get('follow_button_macros',False)==command['button_macros'],profile
   if 'button_mappings' in command:assert profile.get('follow_button_mappings',False)==command['button_mappings'],profile
   continue
  if action=='microphone_cleanup_off':
   assert os.environ.get('QA_MODE')=='in_place_microphone' and not snapshot['voice']['phase']
   saved=snapshot['profiles'][0]
   voice=saved['devices'][headset['id']]['voice']
   assert not voice['bypass'] and voice.get('character','off')=='off'
   for stage,flag in VOICE_STAGE_FLAGS:voice['blue_voice'][stage][flag]=False
   saved['revision']+=1
   continue
  if action=='microphone_activity':
   assert snapshot['voice']['in_place'] and snapshot['voice']['phase'] in ('Processing','Waiting for audio','Activity unknown')
   snapshot['voice']['phase']={True:'Processing',False:'Waiting for audio',None:'Activity unknown'}[command['active']]
   peak=command.get('peak') if command['active'] else None
   microphone_poll_peak=None
   snapshot['voice'].update(in_place_meter=peak is not None,peak=peak or 0.,frames=49152 if peak is not None else 0)
   continue
  if action=='microphone_poll_peak':
   assert snapshot['voice']['phase']=='Processing'
   microphone_poll_peak=command['peak']
   continue
  if action=='assert_microphone_polling':
   # Allow a read queued just before a route change to finish.
   time.sleep(.2)
   start=len(requests)
   time.sleep(1.25)
   recent=requests[start:]
   if command['active']:
    assert 2<=recent.count('MicrophoneStatus')<=6,recent
   else:
    assert 'MicrophoneStatus' not in recent,recent
   continue
  if action=='assert_voice_preset':
   presets=json.loads((root/'assets/bluevoice/pro-x2-presets.json').read_text())
   expected=next(p['settings'] for p in presets if p['name']==command['name'])
   expected['noise_reduction']['release']=command['noise_release']
   actual=snapshot['profiles'][0]['devices']['qa-headset']['voice']['blue_voice']
   assert actual==expected,actual
   continue
  if action=='assert_character':
   actual=snapshot['profiles'][0]['devices']['qa-headset']['voice']
   assert actual.get('character','off')==command['value'],actual
   assert actual['blue_voice']==settings['voice']['blue_voice'],actual
   assert actual['bypass'] is False and actual['eq']==[0.]*10
   assert actual['gate_db']==-48. and actual['threshold_db']==-18. and actual['ratio']==3.
   continue
  if action=='assert_dpi_stages':
   actual=snapshot['profiles'][0]['devices'][mouse['id']]
   assert actual['dpi']==command['values'] and actual['active_dpi']==command['active'],actual
   continue
  if action=='assert_illumination':
   actual=snapshot['profiles'][0]['devices'][light['id']].get('illumination')
   assert actual==command['saved'],(actual,command['saved'])
   assert light_state['illumination']['current']==command['live'],light_state
   continue
  if action=='assert_headset_effect':
   actual=snapshot['profiles'][0]['devices'][headset['id']]['lighting_zones']['0']['lighting']
   assert actual['effect']==command['effect'],actual
   assert headset_state['lighting']['current']==command['parameters'],headset_state['lighting']
   continue
  if action=='assert_headset_lighting_removed':
   assert not snapshot['profiles'][0]['devices'][headset['id']].get('lighting_zones'),snapshot['profiles'][0]['devices'][headset['id']]
   continue
  if action=='assert_headset_lighting':
   actual=snapshot['profiles'][0]['devices'][headset['id']]['lighting_zones']['0']['lighting']
   assert actual['effect']==command['effect'],actual
   assert headset_state['lighting']['current'][3:6]==command['rgb'],headset_state['lighting']
   continue
  if action=='assert_lighting_zones':
   actual=snapshot['profiles'][0]['devices'][mouse['id']]
   expected={index:{'location':int(index)+1,'lighting':dict(settings['lighting'],effect=effect,brightness=50,period_ms=20000)} for index,effect in command['overrides'].items()}
   assert actual['lighting']==dict(settings['lighting'],effect='Static',brightness=50,period_ms=20000),actual['lighting']
   assert actual.get('lighting_zones',{})==expected,(actual.get('lighting_zones',{}),expected)
   if command.get('applied'):assert lighting_applies and lighting_applies[-1]==expected,lighting_applies
   continue
  if action=='lighting_zone_layout':
   assert os.environ.get('QA_MODE')=='lighting_zones'
   lighting_state['lighting']['zones'][command['index']]['location']=command['location']
   continue
  if action=='assert_lighting_effect':
   lighting=snapshot['profiles'][0]['devices'][mouse['id']]['lighting']
   expected=dict(settings['lighting'],effect=command['value'],brightness=50,period_ms=20000)
   expected.update(command.get('parameters',{}))
   assert lighting==expected,(lighting,expected)
   continue
  if action=='assert_playback_eq':
   actual=snapshot['profiles'][0]['devices']['qa-headset']
   expected=copy.deepcopy(settings)
   # VoiceConfig intentionally omits its legacy default high-pass on save.
   del expected['voice']['high_pass']
   assert snapshot['profiles'][0]['devices']['qa-camera']==expected
   expected['eq']=command['gains']
   if 'layout' in command and command['layout']!='Stereo':expected['playback_layout']=command['layout']
   if 'levels' in command and command['levels']!=[10]*8:expected['surround_levels']=command['levels']
   if 'room' in command and command['room']!='Gaming':expected['surround_room']=command['room']
   if 'stereo_presentation' in command and command['stereo_presentation']!='Off':expected['stereo_presentation']=command['stereo_presentation']
   assert actual==expected,actual
   continue
  if action=='playback_stopping':
   active=snapshot['playback']
   assert active['phase']=='Running',active
   active.update(phase='Stopping',error=command['error'])
   continue
  if action=='playback_cleanup_finished':
   active=snapshot['playback']
   assert active['phase']=='Stopping' and active['error'],active
   active['phase']='Stopped'
   continue
  if action=='playback_recovery':
   active=snapshot['playback']
   assert active['in_place'] and active['phase'] in ('Running','Recovering'),active
   active['phase']='Recovering' if command['active'] else 'Running'
   continue
  if action=='surround_activity':
   active=snapshot['playback']
   assert active['in_place'] and active['phase']=='Running' and active['layout'] in ('Surround51','Surround71'),active
   active['surround_activity']=command['value']
   first_request=len(requests)
   deadline=time.monotonic()+7
   while 'Snapshot' not in requests[first_request:]:
    assert time.monotonic()<deadline, 'Headphones did not request the updated surround state'
    time.sleep(.025)
   continue
  if action=='assert_playback':
   active=snapshot['playback'];assert active['phase']==command['phase'],active
   if 'target' in command:assert active['target']['name']==command['target'],active
   if 'output' in command:assert active['output']==command['output'],active
   if 'revision' in command:assert active['owner']['revision']==command['revision'],active
   if 'gains' in command:assert active['gains']==command['gains'],active
   if 'layout' in command:assert active.get('layout','Stereo')==command['layout'],active
   if 'levels' in command:assert active.get('levels',[10]*8)==command['levels'],active
   if 'room' in command:assert active.get('room','Gaming')==command['room'],active
   if 'stereo_presentation' in command:assert active.get('stereo_presentation','Off')==command['stereo_presentation'],active
   if 'voice_phase' in command:assert snapshot['voice']['phase']==command['voice_phase'],snapshot['voice']
   for expected in command.get('requests',[]):
    actual=[r for r in request_details if r['op']==expected['op']]
    assert len(actual)==expected['count'],(expected,actual)
    if 'revisions' in expected:assert [r['data']['expected_revision'] for r in actual]==expected['revisions'],actual
    if 'surround_outputs' in expected:assert [r['data']['surround_output'] for r in actual]==expected['surround_outputs'],actual
   continue
  if action=='assert_clipboard_profile':
   data=json.loads(clipboard_text());assert data['name']==command['name'];assert data['revision']==0;assert data['persistent'] is False
   assert data['id'] not in [p['id'] for p in snapshot['profiles']];continue
  if action=='assert_clipboard_saved':
   assert json.loads(clipboard_text())==snapshot['profiles'][0], 'Saved clipboard body differs from persisted fixture profile'
   continue
  if action=='assert_clipboard_onboard':
   assert json.loads(clipboard_text())==onboard_backup, 'Clipboard differs from the verified onboard backup'
   continue
  if action=='assert_clipboard_onboard_name':
   from binascii import crc_hqx
   expected=copy.deepcopy(onboard_backup)
   profile=next(profile for profile in expected['profiles'] if profile['slot']==command['slot'])
   sector=bytearray.fromhex(profile['data_hex'])
   sector[0xa0:0xd0]=command['name'].encode('utf-16le').ljust(48,b'\0')
   sector[-2:]=crc_hqx(sector[:-2],0xffff).to_bytes(2,'big');profile['data_hex']=sector.hex()
   assert json.loads(clipboard_text())==expected,'Renaming changed unexpected sector bytes'
   continue
  if action=='assert_clipboard_scalar_sensitivity':
   from binascii import crc_hqx
   expected=copy.deepcopy(onboard_backup)
   profile=next(profile for profile in expected['profiles'] if profile['slot']==command['slot'])
   sector=bytearray.fromhex(profile['data_hex'])
   sector[0]=4;sector[3:5]=(1200).to_bytes(2,'little')
   sector[-2:]=crc_hqx(sector[:-2],0xffff).to_bytes(2,'big');profile['data_hex']=sector.hex()
   assert json.loads(clipboard_text())==expected,'Scalar draft changed unexpected sector bytes'
   continue
  if action=='assert_clipboard_sensitivity':
   from binascii import crc_hqx
   expected=copy.deepcopy(onboard_backup)
   profile=next(profile for profile in expected['profiles'] if profile['slot']==command['slot'])
   sector=bytearray.fromhex(profile['data_hex'])
   if os.environ.get('QA_ONBOARD_SENSITIVITY_NO_SHIFT')=='1':
    sector[1]=1
   else:
    sector[:4]=bytes([6,1,1,1]);sector[4:6]=(1600).to_bytes(2,'little')
    if os.environ.get('QA_ONBOARD_BUNNY_HOPPING')=='1':sector[0x25]=10
    sector[0x70:0x74]=bytes([0x80,1,0,2]);profile['g_shift']['alternate_actions'][0]=[0x80,1,0,2]
   sector[-2:]=crc_hqx(sector[:-2],0xffff).to_bytes(2,'big');profile['data_hex']=sector.hex()
   assert json.loads(clipboard_text())==expected,'Combined draft changed unexpected sector bytes'
   continue
  if action=='assert_clipboard_shift_draft':
   from binascii import crc_hqx
   expected=copy.deepcopy(onboard_backup)
   profile=next(profile for profile in expected['profiles'] if profile['slot']==command['slot'])
   normal,alternate=(0x20,0x60) if expected['profile_format']<=5 else (0x30,0x70)
   sector=bytearray.fromhex(profile['data_hex']);shift=profile['g_shift']
   for edit in command['edits']:
    index=edit['button']-1;record=bytes.fromhex(edit['record'])
    start={'normal':normal,'alternate':alternate}[edit['layer']]
    offset=start+4*index;sector[offset:offset+4]=record
    if edit['layer']=='alternate':shift['alternate_actions'][index]=list(record)
   shift['trigger_slots']=[i+1 for i in range(len(shift['alternate_actions']))
                            if sector[normal+4*i]>>4==9 and sector[normal+4*i+1]==0x0b]
   if 'name' in command:sector[0xa0:0xd0]=command['name'].encode('utf-16le').ljust(48,b'\0')
   sector[-2:]=crc_hqx(sector[:-2],0xffff).to_bytes(2,'big')
   profile['data_hex']=sector.hex()
   assert json.loads(clipboard_text())==expected, 'The draft changed bytes outside the selected actions, name and checksum'
   continue
  if action=='assert_headset_microphone':
   observed=usb_mic_levels[command.get('device_id',headset['id'])]
   assert all(observed[key]==value for key,value in command.get('values',{}).items()),observed
   if 'gain_max' in command:assert observed['gain']<=command['gain_max'],observed
   if 'gain_min' in command:assert observed['gain']>=command['gain_min'],observed
   if 'raw_gain' in command:assert observed['gain_raw']['raw']==command['raw_gain'],observed
   continue
  if action=='assert_clipboard_report':
   raw=clipboard_text();data=json.loads(raw);assert data['application']['name']=='Logilux';assert data['inventory']['profiles']==len(snapshot['profiles'])
   for private in ['qa-headset','qa_input','Push to mute',*command.get('absent',[])]:assert private not in raw,(private,raw)
   continue
  if action in ['assert_text','assert_capture_text']:
   path=command.get('path','assertion.png')
   timeout=float(command.get('timeout_seconds',0))
   assert 0<=timeout<=10 and (action=='assert_text' or timeout==0)
   deadline=time.monotonic()+timeout
   def missing_text(actual):
    missing=[expected for expected in command['contains'] if not contains_text(actual, expected)]
    for alternatives in command.get('contains_any',[]):
     assert alternatives, 'Expected at least one OCR text alternative'
     if not any(contains_text(actual, expected) for expected in alternatives):
      missing.append(' or '.join(alternatives))
    return missing
   while True:
    if action=='assert_text':capture(path)
    actual=' '.join(read_text(qa/path,command.get('region')).split())
    if command.get('region') is None and missing_text(actual):
     sparse=subprocess.check_output(['tesseract',str(qa/path),'stdout','--psm','11'],stderr=subprocess.DEVNULL,text=True)
     actual+=' '+' '.join(sparse.casefold().split())
    if command.get('region') is None and missing_text(actual):
     actual+=' '+' '.join(' '.join(read_text(qa/path,region) for region in accent_regions(qa/path)).split())
    if missing_text(actual):
     actual+=' '+' '.join(' '.join(read_text(qa/path,region) for region in command.get('fallback_regions',[])).split())
    missing=missing_text(actual)
    unexpected=[absent for absent in command.get('absent',[]) if contains_text(actual, absent)]
    if not missing and not unexpected:break
    assert time.monotonic()<deadline,('Text mismatch',missing,unexpected,actual)
    time.sleep(.15)
   continue
  if action=='click':
   motion(command['x'],command['y']);xtst.XTestFakeButtonEvent(display,1,1,0)
   hold_seconds=float(command.get('hold_before_release',0));assert 0<=hold_seconds<=1
   if hold_seconds:x11.XFlush(display);time.sleep(hold_seconds)
   xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display)
  elif action=='click_last_text_target':
   # Reuse an actually OCR-located button without another slow OCR roundtrip.
   # The caller proves the action by its resulting state and exact RPC counts.
   target=saved_text_targets[command['target']] if 'target' in command else last_text_target
   assert target is not None,'No previously observed text target'
   hold_seconds=float(command.get('hold_before_release',0))
   assert 0<=hold_seconds<=1
   motion(*target)
   xtst.XTestFakeButtonEvent(display,1,1,0)
   if hold_seconds:
    x11.XFlush(display)
    time.sleep(hold_seconds)
   xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display)
  elif action=='move':
   motion(command['x'],command['y']);x11.XFlush(display)
  elif action=='drag':
   x,y=map(int,command['from']);end_x,end_y=map(int,command['to'])
   steps=int(command.get('steps',12));assert 1<=steps<=100
   motion(x,y);xtst.XTestFakeButtonEvent(display,1,1,0);x11.XFlush(display);time.sleep(.1)
   for step in range(1,steps+1):
    motion(round(x+(end_x-x)*step/steps),round(y+(end_y-y)*step/steps));x11.XFlush(display);time.sleep(.025)
   xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display)
  elif action in ('locate_text','click_text','drag_from_text'):
   capture('click-target.png');scale=2;image_path=qa/'click-normalized.png'
   crop=[];offset_x=offset_y=0
   if command.get('region') is not None:
    offset_x,offset_y,width,height=map(int,command['region']);assert min(offset_x,offset_y)>=0 and min(width,height)>0
    crop=['-crop',f'{width}x{height}+{offset_x}+{offset_y}','+repage']
   subprocess.run([shutil.which('magick') or 'convert',str(qa/'click-target.png'),*crop,'-colorspace','Gray','-negate','-resize','200%',str(image_path)],check=True)
   region_psm=str(command.get('region_psm',7));assert region_psm in ('6','7','11')
   tsv=subprocess.check_output(['tesseract',str(image_path),'stdout',*(['--psm',region_psm] if crop else []),'-c','tessedit_create_tsv=1','-c','tessedit_create_txt=0'],stderr=subprocess.DEVNULL,text=True)
   rows=[r for r in csv.DictReader(io.StringIO(tsv),delimiter='\t') if r['text'].strip()];found=find_text(rows,command['text'],ignore_case=command.get('ignore_case',False))
   if command.get('accent'):found=None
   if not found and not crop and not command.get('accent'):
    # Inversion helps dark controls but can merge light text with its border
    # (Import -> —|mport). Retain exact matching on the original rendering too.
    scale=1
    tsv=subprocess.check_output(['tesseract',str(qa/'click-target.png'),'stdout','-c','tessedit_create_tsv=1','-c','tessedit_create_txt=0'],stderr=subprocess.DEVNULL,text=True)
    rows=[r for r in csv.DictReader(io.StringIO(tsv),delimiter='\t') if r['text'].strip()];found=find_text(rows,command['text'],ignore_case=command.get('ignore_case',False))
   if not found and not crop and not command.get('accent'):
    scale=1
    found=find_sparse_text(qa/'click-target.png',command['text'],ignore_case=command.get('ignore_case',False))
   if not found and not crop:
    timeout=float(command.get('timeout_seconds',0))
    assert 0<=timeout<=10 and (command.get('accent') or timeout==0)
    deadline=time.monotonic()+timeout
    while True:
     for region in accent_regions(qa/'click-target.png'):
      candidate_x,candidate_y,width,height=region
      subprocess.run([shutil.which('magick') or 'convert',str(qa/'click-target.png'),'-crop',f'{width}x{height}+{candidate_x}+{candidate_y}','+repage','-colorspace','Gray','-negate','-resize','200%',str(image_path)],check=True)
      tsv=subprocess.check_output(['tesseract',str(image_path),'stdout','--psm','7','-c','tessedit_create_tsv=1','-c','tessedit_create_txt=0'],stderr=subprocess.DEVNULL,text=True)
      rows=[r for r in csv.DictReader(io.StringIO(tsv),delimiter='\t') if r['text'].strip()];found=find_text(rows,command['text'],ignore_case=command.get('ignore_case',False))
      if found:scale=2;offset_x=candidate_x;offset_y=candidate_y;break
     if found or time.monotonic()>=deadline:break
     time.sleep(.15)
     capture('click-target.png')
   assert found,('Text target missing',command['text'],[r['text'] for r in rows])
   left=min(int(r['left']) for r in found);top=min(int(r['top']) for r in found);right=max(int(r['left'])+int(r['width']) for r in found);bottom=max(int(r['top'])+int(r['height']) for r in found)
   x=offset_x+(left+right)//(2*scale);y=offset_y+(top+bottom)//(2*scale)
   dx,dy=command.get('offset',[0,0]);x+=int(dx);y+=int(dy)
   last_text_target=(x,y)
   if 'remember_as' in command:
    saved_text_targets[command['remember_as']]=last_text_target
   if action=='locate_text':
    continue
   expect_read=command.get('expect_read')
   request_start=len(requests)
   if expect_read is not None:
    assert action=='click_text' and expect_read in ('CameraControls','AssignmentReporting','FirmwareUpdates','OnboardProfiles','ProbeDevice','PairingInventory')
   motion(x,y);xtst.XTestFakeButtonEvent(display,1,1,0);x11.XFlush(display)
   if action=='click_text':
    hold_seconds=float(command.get('hold_before_release',.06 if expect_read else 0))
    assert 0<=hold_seconds<=1
    if hold_seconds:time.sleep(hold_seconds)
   if action=='drag_from_text':
    dx,dy=command['drag_by'];time.sleep(command.get('hold_before_drag',.1))
    for step in range(1,13):
     motion(x+round(dx*step/12),y+round(dy*step/12));x11.XFlush(display);time.sleep(.025)
   if action!='drag_from_text' or not command.get('keep_down',False):
    xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display)
   if expect_read:
    # A read button can be briefly disabled while another request is in flight.
    # Keep sending a click only until the fixture observes the manual read.
    for attempt in range(3):
     until=time.monotonic()+1
     while expect_read not in requests[request_start:] and time.monotonic()<until:
      time.sleep(.025)
     if expect_read in requests[request_start:]:break
     if attempt<2:
      motion(x,y);xtst.XTestFakeButtonEvent(display,1,1,0);x11.XFlush(display)
      time.sleep(.06)
      xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display)
    else:raise AssertionError(('Manual read did not reach service',expect_read,command,requests[request_start:]))
  elif action=='pointer_release':
   xtst.XTestFakeButtonEvent(display,1,0,0);x11.XFlush(display)
  elif action=='key':key(command['keys'])
  elif action=='text':type_text(command['text'])
  elif action=='scroll_into_view':
   # Scroll by actual visible text, since native desktops deliver different
   # wheel distances. Bound attempts and require the target in a safe band.
   low,high=command.get('y_range',[120,650]);assert 0<=low<high
   for attempt in range(10):
    capture('scroll-target.png')
    found=find_sparse_text(qa/'scroll-target.png',command['text'])
    if found:
     top=min(int(row['top']) for row in found);bottom=max(int(row['top'])+int(row['height']) for row in found)
     y=(top+bottom)//2
     if low<=y<=high:break
     down=y>high
    else:down=command.get('down',True)
    motion(command.get('x',1000),command.get('y',680));x11.XFlush(display);time.sleep(.1)
    for _ in range(2):
     xtest.fake_input(xc,X.ButtonPress,5 if down else 4);xtest.fake_input(xc,X.ButtonRelease,5 if down else 4)
    xc.sync();time.sleep(.35)
   else:raise AssertionError(('Could not scroll target into view',command))
  elif action=='scroll':
   for _ in range(command.get('count',3)):
    xtest.fake_input(xc,X.ButtonPress,5 if command.get('down',True) else 4);xtest.fake_input(xc,X.ButtonRelease,5 if command.get('down',True) else 4)
   xc.sync()
  elif action=='route':
   key(['Control_L','k']);time.sleep(.25);type_text(command['query']);time.sleep(.25);key(['Return'])
  elif action=='external_remove_audio_setup':
   assert os.environ.get('QA_MODE')=='appimage_audio'
   subprocess.run([binary,'audio-setup','remove'],env=env,check=True,capture_output=True,timeout=12)
  elif action=='restart_reply_input':restart_reply_input=command['input']
  elif action=='firmware_update_state':
   firmware_update_state=command['value']
  elif action=='firmware_install_phase':
   assert os.environ.get('QA_MODE')=='firmware_updates'
   snapshot['firmware_install']['phase']=command['value']
  elif action=='fail':fail_ops.clear();fail_ops.update(command['ops'])
  elif action=='hold':
   ops=frozenset(command['ops']);device_id=command.get('device_id')
   assert device_id is None or ops=={'AutomaticReadDevice'},'A device filter requires an automatic read'
   release_reply.clear();held_reply=(ops,device_id)
  elif action=='release':held_reply=(frozenset(),None);release_reply.set()
  elif action=='assert_macros':
   assert sorted(m['name'] for m in snapshot['macros'])==sorted(command['names']),snapshot['macros']
   if 'saved' in command:
    expected=command['saved'];actual=next(m for m in snapshot['macros'] if m['name']==expected['name'])
    for key_name,value in expected.items():assert actual[key_name]==value,(key_name,actual)
  elif action=='assert_recorded_macro':
   steps=next(m['steps'] for m in snapshot['macros'] if m['name']==command['name'])
   keys=[step for step in steps if 'Delay' not in step]
   assert keys==command['keys'],(keys,command['keys'])
   assert max((step.get('Delay',0) for step in steps),default=0)>=command.get('minimum_gap',0),steps

  elif action=='pairing_phase':
   assert (pairing_session or unpair_session or modern_unpair or modern_pair) and snapshot.get('pairing')
   phase=command['phase']
   if phase=='paired':
    pairing_slots[:]=[legacy_paired_mouse if legacy_target else paired_fixture_mouse]
    snapshot['pairing']['phase']={'paired':pairing_slots[0]}
   elif phase=='modern_pairing_observed':
    assert modern_pair
    modern_pairing['pairing_inventory'].insert(0,modern_paired_mouse)
    snapshot['pairing']['phase']={'modern_pairing_observed':modern_paired_mouse}
   elif phase=='removal_acknowledged':
    assert modern_unpair
    modern_pairing['pairing_inventory'].remove(paired_fixture_mouse)
    snapshot['pairing']['phase']={'removal_acknowledged':{'slot':2,'observed':modern_pairing['pairing_inventory'],'status':'The receiver rejected the follow-up slot read.'}}
   elif phase=='removed':
    pairing_slots.remove(paired_fixture_mouse)
    snapshot['pairing']['phase']={'removed':{'slot':2,'remaining':pairing_slots}}
   else:
    snapshot['pairing']['phase']=phase
  elif action=='devices':
   snapshot['devices']=[d for d in [headset,camera,mouse,keyboard,wheel,receiver] if d['id'] in command['ids']];time.sleep(2.5)
  elif action=='profile_add':
   added=copy.deepcopy(snapshot['profiles'][0]);added['id']=str(uuid.uuid4());added['name']=command['name'];snapshot['profiles'].append(added);time.sleep(2.5)
  elif action=='assert_camera_value':
   value=snapshot['profiles'][0]['devices']['qa-camera']['camera'][command['id']]
   assert value>=command['minimum'],('Camera preference did not change',value)
   if 'maximum' in command:assert value<=command['maximum'],('Camera preference exceeded expected drag',value)
  elif action=='assert_profiles':
   assert sorted(p['name'] for p in snapshot['profiles'])==sorted(command['names']),snapshot['profiles']
  elif action=='profile_name':
   snapshot['profiles'][0]['name']=command['name'];time.sleep(2.5)
  elif action=='assert_gnome_extension':
   assets=root/'assets/gnome-focus'
   uuid=json.loads((assets/'metadata.json').read_text())['uuid']
   installed=Path(env['XDG_DATA_HOME'])/'gnome-shell/extensions'/uuid
   for name in ('metadata.json','extension.js'):
    assert (installed/name).read_bytes()==(assets/name).read_bytes()
  elif action=='fixture':
   settle_seconds=float(command.get('settle_seconds',2.5));assert 0<=settle_seconds<=2.5
   snapshot.update(command['values']);time.sleep(settle_seconds)
  elif action=='camera_fixture':
   if 'controls' in command:
    controls[:]=command['controls']
   else:
    controls[:]=[] if command['empty'] else json.loads((root/'tests/fixtures/ui-camera.json').read_text())
  elif action=='resize':w.configure(width=command['width'],height=command['height']);xc.sync()
  else:raise ValueError(action)
  time.sleep(.5);print(json.dumps({'action':action,'running':app.poll() is None,'requests':requests[-8:],'request_count':len(requests),'errors':errors}),flush=True)
 assert not errors,errors
 assert not expected_imports,('Expected clipboard import was not received',expected_imports)
 completed=True
finally:
 cleanup()
