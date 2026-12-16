//! Transfers a sealed mapping at graph activation. Audio callbacks only write atomics.
use super::pipewire::VOICE_CONTROL_COUNT;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, SealFlags, fcntl_add_seals, fcntl_get_seals, fstat, ftruncate, memfd_create},
    net::{
        AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
        SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketAddrUnix, SocketFlags,
        SocketType, connect, recvmsg, sendmsg, socket_with, sockopt::socket_peercred,
    },
    process::geteuid,
};
use std::{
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
    sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence},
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
struct Reading {
    frames: AtomicU64,
    peak: AtomicU32,
    active: AtomicBool,
    generation: AtomicU64,
    controls: [AtomicU32; VOICE_CONTROL_COUNT],
}

const LENGTH: usize = size_of::<Reading>();
const SEALS: SealFlags = SealFlags::SEAL
    .union(SealFlags::SHRINK)
    .union(SealFlags::GROW);
#[doc(hidden)]
pub const HELPER_ENV: &str = "LOGILUX_MICROPHONE_LEVEL";
const VERSION: u8 = 2;

pub struct Meter {
    mapping: NonNull<Reading>,
    activation: Option<u64>,
}

// The mapping is shared only through atomic fields, and the owner can move
// to the worker before any reads. Each process owns its own mapping lifetime.
unsafe impl Send for Meter {}

impl Meter {
    fn map(fd: &OwnedFd) -> io::Result<Self> {
        if !fcntl_get_seals(fd)?.contains(SEALS)
            || u64::try_from(fstat(fd)?.st_size).ok() != Some(LENGTH as u64)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid meter mapping",
            ));
        }
        // The size seals prevent truncation while either process is accessing it.
        let address = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                LENGTH,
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
            unsafe { libc::munmap(address, LENGTH) };
            return Err(io::Error::other("Invalid meter mapping address"));
        };
        Ok(Self {
            mapping: address,
            activation: None,
        })
    }

    fn reading(&self) -> &Reading {
        // mmap returns an aligned, initialized (zero-filled on creation) record.
        // Every writer and reader accesses the fields using atomics.
        unsafe { self.mapping.as_ref() }
    }

    pub fn connect(graph: Uuid) -> Option<Self> {
        let address = SocketAddrUnix::new_abstract_name(socket_name(graph).as_bytes()).ok()?;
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
        Self::map(&receive_mapping(&socket)?).ok()
    }

    /// Record the values accepted by this plugin instance during activation.
    pub fn record_activation(&mut self, values: &[f32; VOICE_CONTROL_COUNT]) {
        let reading = self.reading();
        let generation = reading.generation.load(Ordering::Acquire);
        let Some(next) = generation.checked_add(2) else {
            return;
        };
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
            return;
        }
        for (slot, value) in reading.controls.iter().zip(values) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        reading.active.store(true, Ordering::Relaxed);
        reading.generation.store(next, Ordering::Release);
        self.activation = Some(next);
    }

    pub fn active_controls(&self) -> Option<[f32; VOICE_CONTROL_COUNT]> {
        let reading = self.reading();
        let generation = reading.generation.load(Ordering::Acquire);
        if !generation.is_multiple_of(2) || !reading.active.load(Ordering::Relaxed) {
            return None;
        }
        let controls =
            std::array::from_fn(|i| f32::from_bits(reading.controls[i].load(Ordering::Relaxed)));
        // A replacement may be writing through a different mapping. Read the
        // sequence again after reading its payload to reject a partial record.
        fence(Ordering::Acquire);
        (reading.generation.load(Ordering::Relaxed) == generation).then_some(controls)
    }

    pub fn publish(&self, frames: usize, peak: f32) {
        let reading = self.reading();
        if peak.is_finite() {
            // Positive finite floats have the same ordering as their bit patterns.
            reading
                .peak
                .fetch_max(peak.abs().to_bits(), Ordering::Relaxed);
        }
        reading.frames.fetch_add(frames as u64, Ordering::Release);
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        let reading = self.reading();
        if let Some(generation) = self.activation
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
        // The address and length are exactly those returned by map.
        unsafe { libc::munmap(self.mapping.as_ptr().cast(), LENGTH) };
    }
}

fn receive_mapping(socket: &OwnedFd) -> Option<OwnedFd> {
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
    if result.bytes != 1 || version != [VERSION] || result.flags.contains(ReturnFlags::CTRUNC) {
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

fn socket_name(graph: Uuid) -> String {
    format!("logilux-microphone-level-v2-{}", graph.simple())
}

pub(crate) struct MeterOwner {
    meter: Meter,
    previous_frames: u64,
    stop: UnixStream,
    worker: Option<JoinHandle<()>>,
}

impl MeterOwner {
    pub(crate) fn start(graph: Uuid) -> io::Result<Self> {
        let file = memfd_create(
            c"logilux-microphone-level",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )?;
        ftruncate(&file, LENGTH as u64)?;
        fcntl_add_seals(&file, SEALS)?;
        let meter = Meter::map(&file)?;
        let address = SocketAddr::from_abstract_name(socket_name(graph).as_bytes())?;
        let listener = UnixListener::bind_addr(&address)?;
        listener.set_nonblocking(true)?;
        let (stop, watch) = UnixStream::pair()?;
        let worker = thread::Builder::new()
            .name("microphone-level".into())
            .spawn(move || {
                let _ = share_mapping(listener, watch, file);
            })?;
        Ok(Self {
            meter,
            previous_frames: 0,
            stop,
            worker: Some(worker),
        })
    }

    pub(crate) fn take_level(&mut self) -> Option<(u64, f32)> {
        let reading = self.meter.reading();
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

fn share_mapping(listener: UnixListener, stop: UnixStream, file: OwnedFd) -> io::Result<()> {
    let mut events = [
        PollFd::new(&stop, PollFlags::IN),
        PollFd::new(&listener, PollFlags::IN),
    ];
    loop {
        match poll(&mut events, None) {
            Ok(_) => (),
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
        }
        if !events[0].revents().is_empty() || !events[1].revents().contains(PollFlags::IN) {
            return Ok(());
        }
        let (client, _) = match listener.accept() {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            result => result?,
        };
        if socket_peercred(&client).is_ok_and(|credentials| credentials.uid == geteuid()) {
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            let data = [IoSlice::new(&[VERSION])];
            let files = [file.as_fd()];
            if control.push(SendAncillaryMessage::ScmRights(&files)) {
                let _ = sendmsg(
                    &client,
                    &data,
                    &mut control,
                    SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn older_plugin_cannot_withdraw_a_replacement_activation() {
        let graph = Uuid::new_v4();
        let _owner = MeterOwner::start(graph).unwrap();
        let receipt = Meter::connect(graph).unwrap();
        assert_eq!(receipt.active_controls(), None);

        let mut first = Meter::connect(graph).unwrap();
        let before = super::super::pipewire::voice_controls(&Default::default());
        first.record_activation(&before);
        assert_eq!(receipt.active_controls(), Some(before));

        let mut replacement = Meter::connect(graph).unwrap();
        let mut after = before;
        after[1] = 3.0;
        replacement.record_activation(&after);
        drop(first);
        assert_eq!(receipt.active_controls(), Some(after));
        drop(replacement);
        assert_eq!(receipt.active_controls(), None);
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
