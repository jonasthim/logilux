"""Generated preview transport for private native QA, never a camera API."""
import os,select,socket,struct,threading,time,uuid

HEADER=struct.Struct('<4sHH16sQIII')
def packet(kind,session,sequence=0,width=0,height=0,payload=b''):
    return HEADER.pack(b'LPVX',1,kind,uuid.UUID(session).bytes,sequence,width,height,len(payload))+payload
def control(stream,session):
    end=time.monotonic()+.2;data=bytearray()
    while len(data)<HEADER.size:
        left=end-time.monotonic()
        if left<=0:raise TimeoutError('Incomplete preview control')
        stream.settimeout(left);chunk=stream.recv(HEADER.size-len(data))
        if not chunk:return None
        data.extend(chunk)
    magic,version,kind,identity,seq,width,height,length=HEADER.unpack(data)
    assert (magic,version,identity,seq,width,height,length)==(b'LPVX',1,uuid.UUID(session).bytes,0,0,0,0)
    assert kind in (1,3)
    return kind

class PreviewFixture:
    def __init__(self,stop,errors):
        self.stop=stop;self.errors=errors;self.lock=threading.Lock();self.jobs=[];self.sessions={};self.mode='normal';self.control_value=None
        self.stats=dict(leases=0,opens=0,cleanups=0,stopped=0,expired=0,frames=0,cancelled_replies=0,delayed_frames=0)
    def snapshot(self):
        with self.lock:return dict(self.stats,active=len(self.sessions))
    def increment(self,key):
        with self.lock:self.stats[key]+=1
    def start(self,data,devices):
        session=data['session_id'];device=data['device_id'];uuid.UUID(session)
        assert any(d['id']==device and d['kind']=='CAMERA' for d in devices)
        with self.lock:
            assert session not in self.sessions and not any(v==device for v in self.sessions.values())
            assert len(self.sessions)<4
            self.sessions[session]=device;self.stats['leases']+=1
        name='logilux-preview-qa-'+uuid.uuid4().hex;listener=socket.socket(socket.AF_UNIX);listener.bind('\0'+name);listener.listen(1);listener.settimeout(.05)
        mode=self.mode;resolution=data.get('resolution');job=threading.Thread(target=self.serve,args=(listener,session,mode,resolution),daemon=True);self.jobs.append(job);job.start()
        return dict(device_id=device,session_id=session,socket_name=name)
    def serve(self,listener,session,mode,resolution):
        opened=False
        try:
            deadline=time.monotonic()+3
            with listener:
                while not self.stop.is_set():
                    if time.monotonic()>=deadline:self.increment('expired');return
                    try:stream,_=listener.accept();break
                    except socket.timeout:continue
                else:return
            with stream:
                credentials=struct.unpack('3i',stream.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,12));assert credentials[1]==os.getuid()
                kind=control(stream,session)
                if kind==3:stream.sendall(packet(4,session));self.increment('stopped');return
                if kind!=1:return
                self.increment('opens');opened=True
                if mode=='error':stream.sendall(packet(5,session,payload=b'Fixture camera unavailable. Retry preview.'));return
                if mode=='busy':stream.sendall(packet(5,session,payload=b'Camera is busy. Close other apps using it and retry preview.'));return
                if mode=='replaced':stream.sendall(packet(5,session,payload=b'Camera connection changed since preview was reserved. Refresh devices and retry preview.'));return
                sequence=0;next_frame=time.monotonic()+(3 if mode=='delay' else 0)
                while not self.stop.is_set():
                    readable,_,_=select.select([stream],[],[],.01)
                    if readable:
                        if control(stream,session)==3:
                            self.increment('stopped');stream.settimeout(.2);stream.sendall(packet(4,session))
                        return
                    if time.monotonic()<next_frame or (mode=='stall' and sequence):continue
                    if mode == 'disconnected' and sequence == 3:
                        stream.sendall(packet(5, session, payload=b'Camera disconnected. Reconnect it and start preview again.'))
                        return
                    sequence+=1;width,height=(resolution['width'],resolution['height']) if resolution else (480,270);x=(sequence*19)%(width-24)
                    # Two flat blue shades and a moving lime bar identify actual
                    # texture pixels independently of labels or frame counters.
                    shade=bytes([self.control_value(),70,140]) if self.control_value else b'\x31\x78\xa5'
                    row=shade*x+b'\xd2\xf6\x5a'*24+shade*(width-x-24)
                    dark=b'\x20\x42\x64'*width;rgb=dark*30+row*(height-60)+dark*30
                    if mode=='appearance':
                        row=b'\x28\x48\xa0'*(width//2)+b'\xa0\x37\x28'*(width//2)
                        rgb=row*height
                    stream.settimeout(.2);stream.sendall(packet(2,session,sequence,width,height,rgb));self.increment('frames');
                    if mode=='delay':self.increment('delayed_frames')
                    next_frame=time.monotonic()+.1
        except (BrokenPipeError,ConnectionResetError,TimeoutError,socket.timeout):pass
        except Exception as error:self.errors.append('Preview fixture: '+str(error))
        finally:
            if opened:self.increment('cleanups')
            with self.lock:self.sessions.pop(session,None)
    def close(self):
        for job in self.jobs:job.join(timeout=2)
        assert all(not job.is_alive() for job in self.jobs),'Preview fixture retained a worker'
