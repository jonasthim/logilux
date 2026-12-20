//! Transfers a sealed mapping at graph activation. Audio callbacks only write atomics.
use super::pipewire::VOICE_CONTROL_COUNT;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, SealFlags, fcntl_add_seals, fcntl_get_seals, fstat, ftruncate, memfd_create},
    net::{
        AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
        SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketAddrUnix, SocketFlags,
        SocketType, bind, connect, recvmsg, sendmsg, socket_with, sockopt::socket_peercred,
    },
    process::geteuid,
};
use std::{
    collections::HashMap,
    ffi::c_char,
    io::{self, IoSlice, IoSliceMut},
    mem::{MaybeUninit, size_of},
    net::Shutdown,
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixListener, UnixStream},
    },
    ptr::NonNull,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence},
    },
    thread::{self, JoinHandle},
};
use uuid::Uuid;

macro_rules! meter_ports {
    ($($name:literal),+ $(,)?) => {
        pub const PORTS: [&str; 8] = [$($name),+];
        pub const C_PORTS: [*const c_char; PORTS.len()] = [$(concat!($name, "\0").as_ptr().cast()),+];
    };
}
meter_ports!(
    "meter_0", "meter_1", "meter_2", "meter_3", "meter_4", "meter_5", "meter_6", "meter_7"
);

// Signed 16-bit integers are exactly representable in LADSPA's f32 controls
// and inside the WirePlumber policy's allowed control range.
pub fn controls(graph: Uuid) -> [f32; PORTS.len()] {
    let (words, _) = graph.as_bytes().as_chunks::<2>();
    std::array::from_fn(|i| f32::from(i16::from_be_bytes(words[i])))
}

pub fn graph_id(values: [f32; PORTS.len()]) -> Option<Uuid> {
    let mut bytes = [0; 16];
    for (word, value) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(values) {
        if !(f32::from(i16::MIN)..=f32::from(i16::MAX)).contains(&value) || value.fract() != 0. {
            return None;
        }
        *word = (value as i16).to_be_bytes();
    }
    let graph = Uuid::from_bytes(bytes);
    (!graph.is_nil()).then_some(graph)
}

#[repr(C)]
struct Level {
    frames: AtomicU64,
    peak: AtomicU32,
}

#[repr(C)]
struct Receipt {
    generation: AtomicU64,
    active: AtomicBool,
    controls: [AtomicU32; VOICE_CONTROL_COUNT],
}

const SEALS: SealFlags = SealFlags::SEAL
    .union(SealFlags::SHRINK)
    .union(SealFlags::GROW);
#[doc(hidden)]
pub const HELPER_ENV: &str = "LOGILUX_MICROPHONE_LEVEL";
const LEVEL_VERSION: u8 = 1;
const RECEIPT_VERSION: u8 = 2;

pub enum Activation {
    Unobserved,
    Active { matches_expected: bool },
    Retired,
    Changing,
}

struct Mapping<T>(NonNull<T>);

// The level and activation records contain only atomics. Each process owns
// its mapping, and moving it between threads cannot change its lifetime.
unsafe impl<T: Send> Send for Mapping<T> {}

impl<T> Mapping<T> {
    fn open(fd: &OwnedFd) -> io::Result<Self> {
        let length = size_of::<T>();
        if !fcntl_get_seals(fd)?.contains(SEALS)
            || u64::try_from(fstat(fd)?.st_size).ok() != Some(length as u64)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid meter mapping",
            ));
        }
        // Both record types contain zero-valid atomics. The size seals
        // prevent truncation while either process is accessing a record.
        let address = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if address == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let Some(address) = NonNull::new(address.cast()) else {
            unsafe { libc::munmap(address, length) };
            return Err(io::Error::other("Invalid meter mapping address"));
        };
        Ok(Self(address))
    }

    fn record(&self) -> &T {
        // mmap returns an aligned, initialized record of the verified size.
        unsafe { self.0.as_ref() }
    }
}

impl<T> Drop for Mapping<T> {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.0.as_ptr().cast(), size_of::<T>()) };
    }
}

pub struct Meter {
    graph: Uuid,
    level: Option<Mapping<Level>>,
    receipt: Option<Mapping<Receipt>>,
    activation: Option<u64>,
    activity: Option<Arc<OwnedFd>>,
}

impl Meter {
    pub fn connect(graph: Uuid) -> Option<Self> {
        let level = connect_mapping(graph, LEVEL_VERSION);
        let receipt = connect_mapping(graph, RECEIPT_VERSION);
        (level.is_some() || receipt.is_some()).then_some(Self {
            graph,
            level,
            receipt,
            activation: None,
            activity: None,
        })
    }

    pub fn connect_receipt(graph: Uuid) -> Option<Self> {
        Some(Self {
            graph,
            level: None,
            receipt: Some(connect_mapping(graph, RECEIPT_VERSION)?),
            activation: None,
            activity: None,
        })
    }

    /// Record the values accepted by this plugin instance during activation.
    pub fn record_activation(&mut self, values: &[f32; VOICE_CONTROL_COUNT]) -> bool {
        let Some(reading) = self.receipt.as_ref().map(Mapping::record) else {
            return false;
        };
        let Some(activity) = hold_graph_activity(self.graph) else {
            return false;
        };
        let generation = reading.generation.load(Ordering::Acquire);
        let Some(next) = write_controls(reading, generation, values) else {
            return false;
        };
        self.activation = Some(next);
        self.activity = Some(activity);
        true
    }

    /// Publish accepted live controls without acquiring locks or opening mappings.
    pub fn record_live_controls(&mut self, values: &[f32; VOICE_CONTROL_COUNT]) -> bool {
        let Some(reading) = self.receipt.as_ref().map(Mapping::record) else {
            return false;
        };
        let Some(generation) = self.activation else {
            return false;
        };
        let Some(next) = write_controls(reading, generation, values) else {
            return false;
        };
        self.activation = Some(next);
        true
    }

    pub fn activation(&self, expected: &[f32]) -> Activation {
        match self.read_active_controls() {
            Ok(values) => Activation::Active {
                matches_expected: values.as_slice() == expected,
            },
            Err(state) => state,
        }
    }

    pub fn active_controls(&self) -> Option<[f32; VOICE_CONTROL_COUNT]> {
        self.read_active_controls().ok()
    }

    fn read_active_controls(&self) -> Result<[f32; VOICE_CONTROL_COUNT], Activation> {
        let Some(reading) = self.receipt.as_ref().map(Mapping::record) else {
            return Err(Activation::Unobserved);
        };
        let generation = reading.generation.load(Ordering::Acquire);
        if generation == 0 {
            return Err(Activation::Unobserved);
        }
        if !generation.is_multiple_of(2) {
            return Err(Activation::Changing);
        }
        let controls = reading.active.load(Ordering::Relaxed).then(|| {
            std::array::from_fn(|index| {
                f32::from_bits(reading.controls[index].load(Ordering::Relaxed))
            })
        });
        // A replacement may be writing through a different mapping. Read the
        // sequence again after reading its payload to reject a partial record.
        fence(Ordering::Acquire);
        if reading.generation.load(Ordering::Relaxed) != generation {
            return Err(Activation::Changing);
        }
        controls.ok_or(Activation::Retired)
    }

    pub fn publish(&self, frames: usize, peak: f32) {
        let Some(reading) = self.level.as_ref().map(Mapping::record) else {
            return;
        };
        if peak.is_finite() {
            // Positive finite floats have the same ordering as their bit patterns.
            reading
                .peak
                .fetch_max(peak.abs().to_bits(), Ordering::Relaxed);
        }
        reading.frames.fetch_add(frames as u64, Ordering::Release);
    }
}

fn write_controls(
    reading: &Receipt,
    generation: u64,
    values: &[f32; VOICE_CONTROL_COUNT],
) -> Option<u64> {
    let next = generation.checked_add(2)?;
    if !generation.is_multiple_of(2)
        || reading
            .generation
            .compare_exchange(
                generation,
                generation + 1,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_err()
    {
        return None;
    }
    for (slot, value) in reading.controls.iter().zip(values) {
        slot.store(value.to_bits(), Ordering::Relaxed);
    }
    reading.active.store(true, Ordering::Relaxed);
    reading.generation.store(next, Ordering::Release);
    Some(next)
}

impl Drop for Meter {
    fn drop(&mut self) {
        if let Some(generation) = self.activation
            && let Some(reading) = self.receipt.as_ref().map(Mapping::record)
            && let Some(next) = generation.checked_add(2)
            && reading
                .generation
                .compare_exchange(
                    generation,
                    generation + 1,
                    Ordering::AcqRel,
                    Ordering::Relaxed,
                )
                .is_ok()
        {
            reading.active.store(false, Ordering::Relaxed);
            reading.generation.store(next, Ordering::Release);
        }
    }
}

fn activity_address(graph: Uuid) -> io::Result<SocketAddrUnix> {
    let name = format!("logilux-microphone-active-v1-{}", graph.simple());
    Ok(SocketAddrUnix::new_abstract_name(name.as_bytes())?)
}

fn bind_activity(graph: Uuid) -> io::Result<OwnedFd> {
    let socket = socket_with(
        AddressFamily::UNIX,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        None,
    )?;
    bind(&socket, &activity_address(graph)?)?;
    Ok(socket)
}

fn hold_graph_activity(graph: Uuid) -> Option<Arc<OwnedFd>> {
    static ACTIVATIONS: OnceLock<Mutex<HashMap<Uuid, Weak<OwnedFd>>>> = OnceLock::new();
    let mut active = ACTIVATIONS.get_or_init(Default::default).lock().ok()?;
    if let Some(socket) = active.get(&graph).and_then(Weak::upgrade) {
        return Some(socket);
    }
    active.retain(|_, socket| socket.strong_count() != 0);
    let socket = Arc::new(bind_activity(graph).ok()?);
    active.insert(graph, Arc::downgrade(&socket));
    Some(socket)
}

/// The reservation lives in the DSP process, even if the meter server exits.
/// Check it after the session manager confirms that the graph has retired.
pub fn graph_is_active(graph: Uuid) -> io::Result<bool> {
    match bind_activity(graph) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => Ok(true),
        Err(error) => Err(error),
    }
}

fn connect_mapping<T>(graph: Uuid, version: u8) -> Option<Mapping<T>> {
    let address = SocketAddrUnix::new_abstract_name(socket_name(graph, version).as_bytes()).ok()?;
    let socket = socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )
    .ok()?;
    connect(&socket, &address).ok()?;
    if socket_peercred(&socket).ok()?.uid != geteuid() {
        return None;
    }
    let mut events = [PollFd::new(&socket, PollFlags::IN)];
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: 30_000_000,
    };
    if poll(&mut events, Some(&timeout)).ok()? == 0 {
        return None;
    }
    Mapping::open(&receive_mapping(&socket, version)?).ok()
}

fn receive_mapping(socket: &OwnedFd, expected_version: u8) -> Option<OwnedFd> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let mut version = [0];
    let result = recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut version)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC,
    )
    .ok()?;
    if result.bytes != 1
        || version != [expected_version]
        || result.flags.contains(ReturnFlags::CTRUNC)
    {
        return None;
    }
    let mut messages = control.drain();
    let Some(RecvAncillaryMessage::ScmRights(mut fds)) = messages.next() else {
        return None;
    };
    let fd = fds.next()?;
    if fds.next().is_some() {
        return None;
    }
    messages.next().is_none().then_some(fd)
}

fn socket_name(graph: Uuid, version: u8) -> String {
    format!("logilux-microphone-level-v{version}-{}", graph.simple())
}

struct ServerMapping {
    listener: UnixListener,
    file: OwnedFd,
    version: u8,
}

impl ServerMapping {
    fn bind<T>(graph: Uuid, version: u8) -> io::Result<(Self, Mapping<T>)> {
        let file = memfd_create(
            c"logilux-microphone-level",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )?;
        ftruncate(&file, size_of::<T>() as u64)?;
        fcntl_add_seals(&file, SEALS)?;
        let mapping = Mapping::open(&file)?;
        let address = SocketAddr::from_abstract_name(socket_name(graph, version).as_bytes())?;
        let listener = UnixListener::bind_addr(&address)?;
        listener.set_nonblocking(true)?;
        Ok((
            Self {
                listener,
                file,
                version,
            },
            mapping,
        ))
    }

    fn send(&self) -> io::Result<()> {
        let (client, _) = match self.listener.accept() {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            result => result?,
        };
        if socket_peercred(&client).is_ok_and(|credentials| credentials.uid == geteuid()) {
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            let data = [IoSlice::new(std::slice::from_ref(&self.version))];
            let files = [self.file.as_fd()];
            if control.push(SendAncillaryMessage::ScmRights(&files)) {
                let _ = sendmsg(
                    &client,
                    &data,
                    &mut control,
                    SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
                );
            }
        }
        Ok(())
    }
}

pub(crate) struct MeterOwner {
    level: Mapping<Level>,
    previous_frames: u64,
    stop: UnixStream,
    worker: Option<JoinHandle<()>>,
}

impl MeterOwner {
    pub(crate) fn start(graph: Uuid) -> io::Result<Self> {
        let (level_server, level) = ServerMapping::bind(graph, LEVEL_VERSION)?;
        let (receipt_server, _receipt) = ServerMapping::bind::<Receipt>(graph, RECEIPT_VERSION)?;
        let (stop, watch) = UnixStream::pair()?;
        let worker = thread::Builder::new()
            .name("microphone-level".into())
            .spawn(move || {
                let _ = share_mapping(watch, [level_server, receipt_server]);
            })?;
        Ok(Self {
            level,
            previous_frames: 0,
            stop,
            worker: Some(worker),
        })
    }

    pub(crate) fn take_level(&mut self) -> Option<(u64, f32)> {
        let reading = self.level.record();
        let frames = reading.frames.load(Ordering::Acquire);
        if frames == self.previous_frames {
            return None;
        }
        self.previous_frames = frames;
        let peak = f32::from_bits(reading.peak.swap(0, Ordering::Relaxed));
        peak.is_finite().then_some((frames, peak))
    }
}

impl Drop for MeterOwner {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn share_mapping(stop: UnixStream, servers: [ServerMapping; 2]) -> io::Result<()> {
    let mut events = [
        PollFd::new(&stop, PollFlags::IN),
        PollFd::new(&servers[0].listener, PollFlags::IN),
        PollFd::new(&servers[1].listener, PollFlags::IN),
    ];
    loop {
        match poll(&mut events, None) {
            Ok(_) => (),
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
        }
        if !events[0].revents().is_empty() {
            return Ok(());
        }
        for (event, server) in events[1..].iter().zip(&servers) {
            if event.revents().contains(PollFlags::IN) {
                server.send()?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn transport_is_scoped_to_the_graph_and_collects_only_fresh_peaks() {
        let graph = Uuid::new_v4();
        let mut owner = MeterOwner::start(graph).unwrap();
        assert_eq!(owner.take_level(), None);
        assert!(Meter::connect(Uuid::new_v4()).is_none());
        let meter = Meter::connect(graph).unwrap();
        meter.publish(64, 0.25);
        meter.publish(32, -0.5);
        assert_eq!(owner.take_level(), Some((96, 0.5)));
        assert_eq!(owner.take_level(), None);
        Meter::connect(graph).unwrap().publish(32, 0.125);
        assert_eq!(owner.take_level(), Some((128, 0.125)));
        drop(owner);
        assert!(Meter::connect(graph).is_none());
        meter.publish(32, 0.5);
    }

    #[test]
    fn legacy_level_only_plugin_keeps_reporting_to_a_service_with_receipts() {
        let graph = Uuid::new_v4();
        let mut owner = MeterOwner::start(graph).unwrap();
        let legacy = connect_mapping::<Level>(graph, LEVEL_VERSION).unwrap();
        legacy
            .record()
            .peak
            .store(0.5_f32.to_bits(), Ordering::Relaxed);
        legacy.record().frames.store(64, Ordering::Release);
        assert_eq!(owner.take_level(), Some((64, 0.5)));
        assert!(matches!(
            Meter::connect_receipt(graph).unwrap().activation(&[]),
            Activation::Unobserved,
        ));
    }

    #[test]
    fn older_plugin_cannot_withdraw_a_replacement_activation() {
        let graph = Uuid::new_v4();
        let owner = MeterOwner::start(graph).unwrap();
        let receipt = Meter::connect(graph).unwrap();
        assert!(matches!(receipt.activation(&[]), Activation::Unobserved));

        let mut first = Meter::connect(graph).unwrap();
        let before = super::super::pipewire::voice_controls(&Default::default());
        assert!(first.record_activation(&before));
        assert!(matches!(
            receipt.activation(&before),
            Activation::Active {
                matches_expected: true
            }
        ));

        let mut edited = before;
        edited[1] = 2.0;
        assert!(first.record_live_controls(&edited));
        assert!(matches!(
            receipt.activation(&edited),
            Activation::Active {
                matches_expected: true
            }
        ));
        let mut replacement = Meter::connect(graph).unwrap();
        let mut after = before;
        after[1] = 3.0;
        assert!(replacement.record_activation(&after));
        assert!(!first.record_live_controls(&edited));
        drop(first);
        assert!(matches!(
            receipt.activation(&before),
            Activation::Active {
                matches_expected: false
            },
        ));
        assert!(matches!(
            receipt.activation(&after),
            Activation::Active {
                matches_expected: true
            }
        ));
        drop(owner);
        assert!(graph_is_active(graph).unwrap());
        drop(replacement);
        assert!(matches!(receipt.activation(&[]), Activation::Retired));
        // A concurrent test's fork can hold a close-on-exec socket until
        // the child execs. The receipt retires before the address is released.
        let deadline = Instant::now() + Duration::from_secs(1);
        while graph_is_active(graph).unwrap() {
            assert!(
                Instant::now() < deadline,
                "Retired graph still owns its socket"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn port_encoding_is_lossless_and_rejects_missing_or_invalid_controls() {
        let graph = Uuid::from_u128(0x7fff_8000_ff01_0000_1234_5678_fedc_ba98);
        assert_eq!(graph_id(controls(graph)), Some(graph));
        assert_eq!(graph_id([0.; PORTS.len()]), None);
        for invalid in [32768., -32769., 12.5, f32::NAN] {
            let mut values = controls(graph);
            values[3] = invalid;
            assert_eq!(graph_id(values), None);
        }
    }
}
