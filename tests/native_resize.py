#!/usr/bin/env python3
"""Real pointer-driven resizing on owned Openbox/Weston desktops; no host input.

Unlike native_ui's layout screenshots, no resize assertion uses XConfigure.
"""
import ctypes,json,os,re,shutil,socket,subprocess,tempfile,threading,time
from pathlib import Path
from Xlib import display as xd, error as xe, X
from native_session import NativeSession
ROOT=Path(__file__).resolve().parents[1]
BACKEND=os.environ.get('LOGILUX_UI_BACKEND','x11')
OUT=ROOT/os.environ.get('LOGILUX_RESIZE_OUT','target/native-resize-'+BACKEND);OUT.mkdir(parents=True,exist_ok=True)
STATE=Path(tempfile.mkdtemp(prefix='logilux-resize-'));STATE.chmod(0o700)
VERSION=re.search(r'^version = "([0-9.]+)"',(ROOT/'Cargo.toml').read_text(),re.M)[1]
stop=threading.Event();requests=[];errors=[];checks=[];completed=False
listener=socket.socket(socket.AF_UNIX);listener.bind(str(STATE/'service.sock'));(STATE/'service.sock').chmod(0o600);listener.listen();listener.settimeout(.1)
snapshot=dict(profiles=[],selected=None,macros=[],devices=[],audio=[],diagnostics=[],audio_sources=[],voice=dict(phase='',input='',output='',frames=0,peak=0.,error=None))
def serve():
 while not stop.is_set():
  try:c,_=listener.accept()
  except socket.timeout:continue
  with c:
   try:
    line=c.makefile('r').readline()
    if not line:continue
    wire=json.loads(line);op=wire['request']['op'];requests.append(op)
    assert op=='Snapshot',('Unexpected operation in resize fixture',op)
    c.sendall(json.dumps(dict(version=wire['version'],service_version=VERSION,id=wire['id'],result={'Ok':{'Snapshot':snapshot}})).encode()+b'\n')
   except Exception as error:errors.append(str(error))
thread=threading.Thread(target=serve,daemon=True);thread.start()
session=NativeSession(OUT,STATE,BACKEND,desktop=True);app=connection=log=native_display=None
try:
 session.start();log=(OUT/'app.log').open('w')
 app=subprocess.Popen([os.environ.get('LOGILUX_UI_BINARY',str(ROOT/'target/release/logilux')),'gui','--state-dir',str(STATE)],env=session.app_env,stdout=log,stderr=log,start_new_session=True)
 session.wait_client(app,OUT/'app.log');connection=xd.Display(session.display);root=connection.screen().root
 x11=ctypes.CDLL('libX11.so.6');xtst=ctypes.CDLL('libXtst.so.6')
 x11.XOpenDisplay.argtypes=[ctypes.c_char_p];x11.XOpenDisplay.restype=ctypes.c_void_p
 x11.XFlush.argtypes=[ctypes.c_void_p];x11.XCloseDisplay.argtypes=[ctypes.c_void_p]
 xtst.XTestFakeMotionEvent.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_ulong]
 xtst.XTestFakeButtonEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint,ctypes.c_int,ctypes.c_ulong]
 native_display=x11.XOpenDisplay(session.display.encode());assert native_display

 client_list=connection.intern_atom('_NET_CLIENT_LIST')
 client_pid=connection.intern_atom('_NET_WM_PID')
 client_name=connection.intern_atom('_NET_WM_NAME')
 wm_state=connection.intern_atom('WM_STATE')
 observed=[]
 def mapped_client():
  managed=root.get_full_property(client_list,X.AnyPropertyType)
  managed_ids=set(map(int,managed.value)) if managed is not None else set()
  clients=[connection.create_resource_object('window',xid) for xid in managed_ids]
  # Openbox reparenting can be observed through the live window tree before
  # its cached EWMH client list describes the same set of windows.
  frames=root.query_tree().children
  for frame in frames:
   try:clients.extend(frame.query_tree().children)
   except xe.BadWindow:continue
  observed.clear()
  for candidate in clients:
   try:
    mapped=candidate.get_attributes().map_state==X.IsViewable
    title=candidate.get_wm_name()
    modern=candidate.get_full_property(client_name,X.AnyPropertyType)
    modern_title=modern.value if modern is not None else None
    pid=candidate.get_full_property(client_pid,X.AnyPropertyType)
    owner=int(pid.value[0]) if pid is not None and len(pid.value)==1 else None
    state=candidate.get_full_property(wm_state,wm_state)
    normal=state is not None and len(state.value)>=1 and state.value[0]==1
    observed.append((candidate.id,title,modern_title,owner,mapped,normal))
    if not mapped or not (candidate.id in managed_ids or normal):
     continue
    if owner==app.pid or (owner is None and (title=='Logilux' or modern_title==b'Logilux')):
     return candidate
   except xe.BadWindow:
    continue
  return None
 until=time.monotonic()+10
 while True:
  session.ensure_alive(app)
  if BACKEND=='wayland':
   visible=[w for w in root.query_tree().children if w.get_attributes().map_state==X.IsViewable]
   window=max(visible,key=lambda w:w.get_geometry().width*w.get_geometry().height,default=None)
  else:window=mapped_client()
  if window:break
  assert time.monotonic()<until,('No visible managed client/compositor window',BACKEND,observed)
  time.sleep(.025)
 # This places the initial test client only. All later dimension changes use
 # XTest pointer events, including the minimum-size and maximize checks.
 if BACKEND=='x11':window.configure(x=80,y=80)
 else:window.configure(x=0,y=0)
 connection.sync()
 window.set_input_focus(X.RevertToParent,X.CurrentTime);connection.sync();time.sleep(.4)
 def capture(name):
  path=OUT/name
  subprocess.run(['import','-display',session.display,'-window',str(window.id),str(path)],check=True)
  return path
 def rect():
  if BACKEND=='x11':
   geo=window.get_geometry();position=root.translate_coords(window,0,0)
   return position.x,position.y,geo.width,geo.height
  text=(OUT/'app.log').read_text()
  geometries=re.findall(r'xdg_surface[#@]\d+\.set_window_geometry\(-?\d+,\s*-?\d+,\s*(\d+),\s*(\d+)\)',text)
  assert geometries,'No actual Wayland client geometry'
  width,height=map(int,geometries[-1]);outer=window.get_geometry()
  move(2,outer.height-2);time.sleep(.03);path=capture('locating.png')
  tool=shutil.which('magick') or shutil.which('convert')
  pixels=subprocess.check_output([tool,str(path),'-depth','8','rgb:-'])
  # The custom title bar has flat CHROME rows above its buttons. Locate the
  # actual rendered surface inside the private compositor, rather than assuming
  # desktop-shell placement or testing the outer X11 backend window's size.
  for border in (0,1):
   needle=bytes((13,13,15))*(width-2*border)
   for y in range(outer.height):
    row=pixels[y*outer.width*3:(y+1)*outer.width*3];start=row.find(needle)
    if start>=0 and start%3==0:return start//3-border,y-border,width,height
  raise AssertionError(('Could not locate rendered client',width,height))
 def move(x,y):
  xtst.XTestFakeMotionEvent(native_display,0,int(x),int(y),0);x11.XFlush(native_display)
 def button(pressed):
  xtst.XTestFakeButtonEvent(native_display,1,int(pressed),0);x11.XFlush(native_display)
 def click(x,y):
  move(x,y);time.sleep(.04);button(True);time.sleep(.05);button(False);time.sleep(.2)
 def drag(x,y,dx,dy):
  move(x,y);time.sleep(.08);button(True);time.sleep(.12)
  for step in range(1,13):move(x+dx*step/12,y+dy*step/12);time.sleep(.025)
  button(False);time.sleep(.15)
 def await_size(width,height):
  until=time.monotonic()+3
  while True:
   session.ensure_alive(app);actual=rect()
   if actual[2:]==(width,height):return actual
   assert time.monotonic()<until,('Actual pointer drag did not produce size',(width,height),actual)
   time.sleep(.025)
 before=rect();assert before[2:]==(1280,800),before;capture('initial.png')
 x,y,w,h=before;drag(x+w-3,y+h//2,80,0);after=await_size(w+80,h)
 checks.append(dict(action='east edge',before=before,after=after));capture('edge-enlarged.png')
 x,y,w,h=after;drag(x+w-3,y+h-3,60,40);after=await_size(w+60,h+40)
 checks.append(dict(action='southeast corner',after=after))
 x,y,w,h=after;drag(x+3,y+3,-30,-20);after=await_size(w+30,h+20)
 checks.append(dict(action='northwest corner',after=after))
 x,y,w,h=after;drag(x+w-3,y+h-3,-1100,-900);after=await_size(940,640)
 checks.append(dict(action='minimum',after=after));capture('minimum.png')
 x,y,w,h=after;click(x+w-68,y+24);maximum=await_size(1600,1000);time.sleep(.2)
 x,y,w,h=maximum;drag(x+w-3,y+h-3,-120,-100);assert rect()[2:]==maximum[2:]
 checks.append(dict(action='maximized edges suppressed',after=maximum));capture('maximized.png')
 click(x+w-68,y+24);restored=await_size(940,640)
 checks.append(dict(action='restore button',after=restored))
 x,y,w,h=restored;click(x+w-33,y+24);app.wait(timeout=5);assert app.returncode==0
 checks.append(dict(action='close button'))
 assert not errors,errors
 if BACKEND=='wayland':
  evidence=(OUT/'app.log').read_text();assert len(re.findall(r'xdg_toplevel[#@]\d+\.resize\(',evidence))==4,'Expected exactly four native resize requests; maximized drag must emit none'
 assert set(requests)=={'Snapshot'},requests
 completed=True
finally:
 if app is not None:NativeSession.stop_process(app)
 stop.set();thread.join(timeout=2);listener.close()
 if native_display is not None:x11.XCloseDisplay(native_display)
 if connection is not None:connection.close()
 session.close()
 if log is not None:log.close()
 shutil.rmtree(STATE)
 (OUT/'result.json').write_text(json.dumps(dict(completed=completed,backend=BACKEND,checks=checks,requests=requests,errors=errors,state_removed=not STATE.exists(),physical_input=False,capture=False),indent=2))
print(json.dumps(dict(backend=BACKEND,checks=len(checks),completed=completed)),flush=True)
