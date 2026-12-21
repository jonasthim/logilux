//! LADSPA 1.1 ABI for the PipeWire filter graph. The host owns all port buffers.
mod voice_rate;

use libc::{c_char, c_int, c_ulong, c_void};
use logilux::{
    dsp::{
        Equalizer, SmoothEqualizer, VoiceStream, direct_meter,
        pipewire::{
            EQ_C_NAMES, RECEIPT_CONTROL_VERSION, VOICE_CONTROL_C_NAMES, VOICE_CONTROL_COUNT,
            live_voice_edit, supports_direct_microphone_rate, voice_config,
        },
    },
    model::{PlaybackLayout, StereoPresentation, SurroundLevels, SurroundRoom},
    playback::{StereoPresentationStream, SurroundStream},
};
use std::{mem::size_of, ptr, slice};

const INPUT_AUDIO: c_int = 0x1 | 0x8;
const OUTPUT_AUDIO: c_int = 0x2 | 0x8;
const INPUT_CONTROL: c_int = 0x1 | 0x4;
const VOICE_ID: c_ulong = 0x4c5801;
const EQ_ID: c_ulong = 0x4c5802;
const STEREO_EQ_ID: c_ulong = 0x4c5808;
const SURROUND_51_ID: c_ulong = 0x4c5806;
const SURROUND_71_ID: c_ulong = 0x4c5807;
const STEREO_VOICE_ID: c_ulong = 0x4c5805;
const AUDIO_PORTS: usize = 2;
const VOICE_PORTS: usize = AUDIO_PORTS + VOICE_CONTROL_COUNT + direct_meter::PORTS.len();
const STEREO_VOICE_AUDIO_PORTS: usize = 4;
const STEREO_VOICE_PORTS: usize =
    STEREO_VOICE_AUDIO_PORTS + VOICE_CONTROL_COUNT + direct_meter::PORTS.len();
const EQ_PORTS: usize = AUDIO_PORTS + EQ_C_NAMES.len();
const STEREO_EQ_PORTS: usize = 4 + EQ_C_NAMES.len() + 1;
const SURROUND_51_CHANNELS: usize = 6;
const SURROUND_71_CHANNELS: usize = 8;
const SURROUND_51_PORTS: usize = 2 * SURROUND_51_CHANNELS + 3;
const SURROUND_71_PORTS: usize = 2 * SURROUND_71_CHANNELS + 3;

type Handle = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct PortHint {
    flags: c_int,
    lower: f32,
    upper: f32,
}

#[repr(C)]
pub struct Descriptor {
    id: c_ulong,
    label: *const c_char,
    properties: c_int,
    name: *const c_char,
    maker: *const c_char,
    copyright: *const c_char,
    port_count: c_ulong,
    port_descriptors: *const c_int,
    port_names: *const *const c_char,
    port_hints: *const PortHint,
    implementation_data: *mut c_void,
    instantiate: unsafe extern "C" fn(*const Descriptor, c_ulong) -> Handle,
    connect_port: unsafe extern "C" fn(Handle, c_ulong, *mut f32),
    activate: Option<unsafe extern "C" fn(Handle)>,
    run: unsafe extern "C" fn(Handle, c_ulong),
    run_adding: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    set_run_adding_gain: Option<unsafe extern "C" fn(Handle, f32)>,
    deactivate: Option<unsafe extern "C" fn(Handle)>,
    cleanup: unsafe extern "C" fn(Handle),
}

// The descriptors and their port tables are immutable for the life of the library.
unsafe impl Sync for Descriptor {}

struct PortNames<const N: usize>([*const c_char; N]);

// All pointers in the names tables refer to static NUL-terminated strings.
unsafe impl<const N: usize> Sync for PortNames<N> {}

const fn port_names<const N: usize>(controls: &[*const c_char]) -> PortNames<N> {
    assert!(controls.len() + AUDIO_PORTS == N);
    let mut names = [ptr::null(); N];
    names[0] = c"In".as_ptr();
    names[1] = c"Out".as_ptr();
    let mut i = 0;
    while i < controls.len() {
        names[i + AUDIO_PORTS] = controls[i];
        i += 1;
    }
    PortNames(names)
}

const fn port_descriptors<const N: usize>() -> [c_int; N] {
    let mut ports = [INPUT_CONTROL; N];
    ports[0] = INPUT_AUDIO;
    ports[1] = OUTPUT_AUDIO;
    ports
}
const fn surround_names<const N: usize>() -> PortNames<N> {
    let channels = [c"FL", c"FR", c"FC", c"LFE", c"RL", c"RR", c"SL", c"SR"];
    let controls = [
        c"FL level",
        c"FR level",
        c"FC level",
        c"LFE level",
        c"RL level",
        c"RR level",
        c"SL level",
        c"SR level",
    ];
    let count = (N - 3) / 2;
    let mut names = [ptr::null(); N];
    names[count] = c"Left".as_ptr();
    names[count + 1] = c"Right".as_ptr();
    let mut port = 0;
    while port < count {
        names[port] = channels[port].as_ptr();
        names[count + 2 + port] = controls[port].as_ptr();
        port += 1;
    }
    names[N - 1] = c"Room".as_ptr();
    PortNames(names)
}

const fn surround_descriptors<const N: usize>() -> [c_int; N] {
    let count = (N - 3) / 2;
    let mut ports = [INPUT_CONTROL; N];
    let mut port = 0;
    while port < count {
        ports[port] = INPUT_AUDIO;
        port += 1;
    }
    ports[count] = OUTPUT_AUDIO;
    ports[count + 1] = OUTPUT_AUDIO;
    ports
}

const fn voice_names<const N: usize>(stereo: bool) -> PortNames<N> {
    let mut names = [ptr::null(); N];
    let controls = if stereo {
        names[0] = c"Left In".as_ptr();
        names[1] = c"Right In".as_ptr();
        names[2] = c"Left Out".as_ptr();
        names[3] = c"Right Out".as_ptr();
        STEREO_VOICE_AUDIO_PORTS
    } else {
        names[0] = c"In".as_ptr();
        names[1] = c"Out".as_ptr();
        AUDIO_PORTS
    };
    let mut index = 0;
    while index < VOICE_CONTROL_COUNT {
        names[controls + index] = VOICE_CONTROL_C_NAMES[index];
        index += 1;
    }
    let mut meter = 0;
    while meter < direct_meter::C_PORTS.len() {
        names[controls + index + meter] = direct_meter::C_PORTS[meter];
        meter += 1;
    }
    PortNames(names)
}

const fn stereo_descriptors<const N: usize>() -> [c_int; N] {
    let mut ports = [INPUT_CONTROL; N];
    ports[0] = INPUT_AUDIO;
    ports[1] = INPUT_AUDIO;
    ports[2] = OUTPUT_AUDIO;
    ports[3] = OUTPUT_AUDIO;
    ports
}

static VOICE_NAMES: PortNames<VOICE_PORTS> = voice_names(false);
static STEREO_VOICE_NAMES: PortNames<STEREO_VOICE_PORTS> = voice_names(true);
static STEREO_VOICE_DESCRIPTORS: [c_int; STEREO_VOICE_PORTS] = stereo_descriptors();
static EQUALIZER_NAMES: PortNames<EQ_PORTS> = port_names(&EQ_C_NAMES);
static STEREO_EQ_NAMES: PortNames<STEREO_EQ_PORTS> = {
    let mut names = [ptr::null(); STEREO_EQ_PORTS];
    names[0] = c"Left In".as_ptr();
    names[1] = c"Right In".as_ptr();
    names[2] = c"Left Out".as_ptr();
    names[3] = c"Right Out".as_ptr();
    let mut index = 0;
    while index < EQ_C_NAMES.len() {
        names[4 + index] = EQ_C_NAMES[index];
        index += 1;
    }
    names[STEREO_EQ_PORTS - 1] = c"presentation".as_ptr();
    PortNames(names)
};
static STEREO_EQ_DESCRIPTORS: [c_int; STEREO_EQ_PORTS] = stereo_descriptors();

static VOICE_DESCRIPTORS: [c_int; VOICE_PORTS] = port_descriptors();
static EQ_DESCRIPTORS: [c_int; EQ_PORTS] = port_descriptors();
static SURROUND_51_NAMES: PortNames<SURROUND_51_PORTS> = surround_names();
static SURROUND_71_NAMES: PortNames<SURROUND_71_PORTS> = surround_names();
static SURROUND_51_DESCRIPTORS: [c_int; SURROUND_51_PORTS] = surround_descriptors();
static SURROUND_71_DESCRIPTORS: [c_int; SURROUND_71_PORTS] = surround_descriptors();
static PORT_HINTS: [PortHint; STEREO_VOICE_PORTS] = [PortHint {
    flags: 0,
    lower: 0.,
    upper: 0.,
}; STEREO_VOICE_PORTS];

const fn descriptor<const N: usize>(
    id: c_ulong,
    label: *const c_char,
    name: *const c_char,
    names: &'static PortNames<N>,
    descriptors: &'static [c_int; N],
) -> Descriptor {
    Descriptor {
        id,
        label,
        properties: 0,
        name,
        maker: c"Logilux contributors".as_ptr(),
        copyright: c"GPL-3.0-or-later".as_ptr(),
        port_count: N as c_ulong,
        port_descriptors: descriptors.as_ptr(),
        port_names: names.0.as_ptr(),
        port_hints: PORT_HINTS.as_ptr(),
        implementation_data: ptr::null_mut(),
        instantiate,
        connect_port,
        activate: Some(activate),
        run,
        run_adding: None,
        set_run_adding_gain: None,
        deactivate: None,
        cleanup,
    }
}

static VOICE: Descriptor = descriptor(
    VOICE_ID,
    c"logilux_microphone".as_ptr(),
    c"Logilux microphone".as_ptr(),
    &VOICE_NAMES,
    &VOICE_DESCRIPTORS,
);
static STEREO_VOICE: Descriptor = descriptor(
    STEREO_VOICE_ID,
    c"logilux_stereo_microphone".as_ptr(),
    c"Logilux linked stereo microphone".as_ptr(),
    &STEREO_VOICE_NAMES,
    &STEREO_VOICE_DESCRIPTORS,
);
static EQ: Descriptor = descriptor(
    EQ_ID,
    c"logilux_equalizer".as_ptr(),
    c"Logilux equalizer".as_ptr(),
    &EQUALIZER_NAMES,
    &EQ_DESCRIPTORS,
);
static STEREO_EQ: Descriptor = descriptor(
    STEREO_EQ_ID,
    c"logilux_stereo_equalizer".as_ptr(),
    c"Logilux stereo equalizer and presentation".as_ptr(),
    &STEREO_EQ_NAMES,
    &STEREO_EQ_DESCRIPTORS,
);
static SURROUND_51: Descriptor = descriptor(
    SURROUND_51_ID,
    c"logilux_surround_51_voicing".as_ptr(),
    c"Logilux 5.1 binaural render".as_ptr(),
    &SURROUND_51_NAMES,
    &SURROUND_51_DESCRIPTORS,
);
static SURROUND_71: Descriptor = descriptor(
    SURROUND_71_ID,
    c"logilux_surround_71_voicing".as_ptr(),
    c"Logilux 7.1 binaural render".as_ptr(),
    &SURROUND_71_NAMES,
    &SURROUND_71_DESCRIPTORS,
);

/// Enumerate the immutable plugin descriptors for the LADSPA host.
#[unsafe(no_mangle)]
pub extern "C" fn ladspa_descriptor(index: c_ulong) -> *const Descriptor {
    match index {
        0 => &VOICE,
        1 => &EQ,
        2 => &SURROUND_51,
        3 => &SURROUND_71,
        4 => &STEREO_VOICE,
        5 => &STEREO_EQ,
        _ => ptr::null(),
    }
}

enum Processor {
    Voice(Box<VoiceStream>),
    ResampledVoice(Box<voice_rate::ResampledVoice>),
    Eq(Box<SmoothEqualizer>),
    StereoEq(Box<StereoEqProcessor>),
    Surround(Box<SurroundStream>, usize),
}

struct StereoEqProcessor {
    eq: SmoothEqualizer,
    presentation: StereoPresentationStream,
}

struct Instance {
    id: c_ulong,
    rate: c_ulong,
    ports: [*mut f32; STEREO_VOICE_PORTS],
    processor: Option<Processor>,
    meter: Option<direct_meter::Meter>,
    voice_controls: Option<[f32; VOICE_CONTROL_COUNT]>,
}

unsafe extern "C" fn instantiate(descriptor: *const Descriptor, rate: c_ulong) -> Handle {
    let voice_rate = u32::try_from(rate).is_ok_and(supports_direct_microphone_rate);
    let surround_rate = u32::try_from(rate).is_ok_and(SurroundStream::supports_rate);
    let id = if ptr::eq(descriptor, &VOICE) && voice_rate {
        VOICE_ID
    } else if ptr::eq(descriptor, &STEREO_VOICE) && voice_rate {
        STEREO_VOICE_ID
    } else if ptr::eq(descriptor, &EQ) && Equalizer::supports_rate(rate as f64) {
        EQ_ID
    } else if ptr::eq(descriptor, &STEREO_EQ) && Equalizer::supports_rate(rate as f64) {
        STEREO_EQ_ID
    } else if ptr::eq(descriptor, &SURROUND_51) && surround_rate {
        SURROUND_51_ID
    } else if ptr::eq(descriptor, &SURROUND_71) && surround_rate {
        SURROUND_71_ID
    } else {
        return ptr::null_mut();
    };
    Box::into_raw(Box::new(Instance {
        id,
        rate,
        ports: [ptr::null_mut(); STEREO_VOICE_PORTS],
        processor: None,
        meter: None,
        voice_controls: None,
    }))
    .cast()
}

unsafe extern "C" fn connect_port(handle: Handle, port: c_ulong, data: *mut f32) {
    // The host serializes callbacks for each live handle.
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    if let Some(slot) = instance.ports.get_mut(port as usize) {
        *slot = data;
    }
}

unsafe extern "C" fn activate(handle: Handle) {
    // Audio state is built during graph activation, before the first run.
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    instance.voice_controls = None;
    instance.processor = if matches!(instance.id, VOICE_ID | STEREO_VOICE_ID) {
        let channels = if instance.id == STEREO_VOICE_ID { 2 } else { 1 };
        let start = 2 * channels;
        let meter = start + VOICE_CONTROL_COUNT;
        instance.meter = unsafe {
            read_controls::<{ direct_meter::PORTS.len() }>(
                &instance.ports[meter..meter + direct_meter::PORTS.len()],
            )
        }
        .and_then(direct_meter::graph_id)
        .and_then(direct_meter::Meter::connect);
        let activated =
            unsafe { read_controls::<VOICE_CONTROL_COUNT>(&instance.ports[start..meter]) }
                .and_then(|values| {
                    let config = voice_config(&values)?;
                    let processor = if config.bypass
                        || (config.effects_bypassed() && instance.rate != 48000)
                    {
                        None
                    } else {
                        let voice = VoiceStream::for_channels(&config, channels).ok()?;
                        Some(if instance.rate != 48000 {
                            Processor::ResampledVoice(Box::new(voice_rate::ResampledVoice::new(
                                voice,
                                channels,
                                instance.rate as u32,
                            )))
                        } else {
                            Processor::Voice(Box::new(voice))
                        })
                    };
                    Some((values, processor))
                });
        activated.and_then(|(values, processor)| {
            let confirmed = instance
                .meter
                .as_mut()
                .is_some_and(|meter| meter.record_activation(&values));
            // Legacy servers with incomplete Props must have a graph-scoped
            // receipt. An orphaned request stays dry if it reactivates.
            if values[0] == RECEIPT_CONTROL_VERSION && !confirmed {
                return None;
            }
            if processor.is_some() {
                instance.voice_controls = Some(values);
            }
            processor
        })
    } else if instance.id == EQ_ID {
        let controls = unsafe { read_controls::<10>(&instance.ports[AUDIO_PORTS..EQ_PORTS]) };
        let rate = instance.rate as f64;
        controls
            .and_then(|values| SmoothEqualizer::new(rate, 1, values).ok())
            .or_else(|| SmoothEqualizer::new(rate, 1, [0.; 10]).ok())
            .map(|equalizer| Processor::Eq(Box::new(equalizer)))
    } else if instance.id == STEREO_EQ_ID {
        let controls = unsafe { read_controls::<10>(&instance.ports[4..STEREO_EQ_PORTS - 1]) };
        let rate = instance.rate as f64;
        let eq = controls
            .and_then(|values| SmoothEqualizer::new(rate, 2, values).ok())
            .or_else(|| SmoothEqualizer::new(rate, 2, [0.; 10]).ok());
        let mode = unsafe { presentation_control(instance) }.unwrap_or_default();
        let presentation = StereoPresentationStream::new(instance.rate as u32, mode).ok();
        eq.zip(presentation).map(|(eq, presentation)| {
            Processor::StereoEq(Box::new(StereoEqProcessor { eq, presentation }))
        })
    } else {
        let (layout, channels) = if instance.id == SURROUND_51_ID {
            (PlaybackLayout::Surround51, SURROUND_51_CHANNELS)
        } else {
            (PlaybackLayout::Surround71, SURROUND_71_CHANNELS)
        };
        SurroundStream::at_rate(layout, instance.rate as u32)
            .map(|stream| Processor::Surround(Box::new(stream), channels))
    };
}

unsafe fn read_controls<const N: usize>(ports: &[*mut f32]) -> Option<[f32; N]> {
    let ports: &[*mut f32; N] = ports.try_into().ok()?;
    let mut values = [0.; N];
    for (&port, value) in ports.iter().zip(values.iter_mut()) {
        // The host holds one readable f32 at each connected control port.
        *value = *unsafe { port.as_ref() }?;
    }
    Some(values)
}

fn update_voice_controls(instance: &mut Instance) {
    let Some(previous) = instance.voice_controls else {
        return;
    };
    let start = if instance.id == STEREO_VOICE_ID { 4 } else { 2 };
    let Some(values) = (unsafe {
        read_controls::<VOICE_CONTROL_COUNT>(&instance.ports[start..start + VOICE_CONTROL_COUNT])
    }) else {
        return;
    };
    let Some(config) = live_voice_edit(&previous, &values, instance.rate == 48000) else {
        return;
    };
    let apply =
        |processor: &mut Option<Processor>, config: &logilux::dsp::VoiceConfig| match processor {
            Some(Processor::Voice(voice)) => voice.update_live(config),
            Some(Processor::ResampledVoice(voice)) => voice.update_live(config),
            _ => false,
        };
    if !apply(&mut instance.processor, &config) {
        return;
    }
    let confirmed = instance
        .meter
        .as_mut()
        .is_some_and(|meter| meter.record_live_controls(&values));
    if values[0] == RECEIPT_CONTROL_VERSION && !confirmed {
        // A superseded or unconfirmed graph must not acknowledge a change.
        if let Some(old_config) = voice_config(&previous) {
            apply(&mut instance.processor, &old_config);
        }
        return;
    }
    instance.voice_controls = Some(values);
}

unsafe extern "C" fn run(handle: Handle, samples: c_ulong) {
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    let count = samples as usize;
    if count == 0 || count > isize::MAX as usize / size_of::<f32>() {
        return;
    }
    if matches!(instance.id, VOICE_ID | STEREO_VOICE_ID) {
        update_voice_controls(instance);
    }
    if instance.id == STEREO_VOICE_ID {
        unsafe { run_stereo_voice(instance, count) };
        return;
    }
    if instance.id == STEREO_EQ_ID {
        unsafe { run_stereo_eq(instance, count) };
        return;
    }
    if matches!(instance.id, SURROUND_51_ID | SURROUND_71_ID) {
        let Some(Processor::Surround(renderer, channels)) = &mut instance.processor else {
            return;
        };
        let (input, rest) = instance.ports.split_at(*channels);
        let output = &rest[..2];
        let mut levels = SurroundLevels::default();
        for (port, level) in rest[2..2 + *channels].iter().zip(&mut levels.0) {
            if let Some(value) = unsafe { port.as_ref() }
                && (0. ..=11.).contains(value)
                && value.fract() == 0.
            {
                *level = *value as u8;
            }
        }
        let room = unsafe { rest[2 + *channels].as_ref() }
            .copied()
            .filter(|value| (0. ..=2.).contains(value) && value.fract() == 0.)
            .and_then(|value| SurroundRoom::from_selector(value as u8))
            .unwrap_or_default();
        let _ = renderer.set_mix(levels, room);
        for frame in 0..count {
            // Read all ports for this frame before writing any potentially aliased output.
            let mut frame_samples = [0.; 8];
            for (&port, channel) in input.iter().zip(frame_samples.iter_mut()) {
                if !port.is_null() {
                    let sample = unsafe { *port.add(frame) };
                    if sample.is_finite() {
                        *channel = sample;
                    }
                }
            }
            for (sample, &port) in renderer
                .render_frame(&frame_samples)
                .into_iter()
                .zip(output)
            {
                if !port.is_null() {
                    unsafe { *port.add(frame) = sample };
                }
            }
        }
        return;
    }
    let input = instance.ports[0];
    let output = instance.ports[1];
    if output.is_null() {
        return;
    }
    // Audio ports may alias. Copy before borrowing the output as a Rust slice.
    if input.is_null() {
        unsafe { ptr::write_bytes(output, 0, count) };
    } else {
        unsafe { ptr::copy(input, output, count) };
    }
    let samples = unsafe { slice::from_raw_parts_mut(output, count) };
    // Guard the DSP's finite-input contract on the audio thread.
    for sample in samples.iter_mut() {
        if !sample.is_finite() {
            *sample = 0.;
        }
    }
    let result = match &mut instance.processor {
        Some(Processor::Voice(voice)) => voice.process_samples(samples),
        Some(Processor::ResampledVoice(voice)) => voice.process(samples),
        Some(Processor::Eq(eq)) => {
            if let Some(values) =
                unsafe { read_controls::<10>(&instance.ports[AUDIO_PORTS..EQ_PORTS]) }
            {
                // Preserve the last accepted curve if a host supplies an
                // invalid control. Retuning reuses the filter state buffers.
                let _ = eq.update(values);
            }
            eq.process_in_place(samples)
        }
        None => Ok(()),
        Some(Processor::Surround(..) | Processor::StereoEq(_)) => return,
    };
    if result.is_err() {
        samples.fill(0.);
    }
    if let Some(meter) = &instance.meter {
        let peak = samples.iter().map(|sample| sample.abs()).fold(0., f32::max);
        meter.publish(count, peak);
    }
}

unsafe fn presentation_control(instance: &Instance) -> Option<StereoPresentation> {
    unsafe { instance.ports[STEREO_EQ_PORTS - 1].as_ref() }
        .copied()
        .filter(|value| (0. ..=3.).contains(value) && value.fract() == 0.)
        .and_then(|value| StereoPresentation::from_selector(value as u8))
}

unsafe fn run_stereo_eq(instance: &mut Instance, count: usize) {
    let mode = unsafe { presentation_control(instance) };
    let controls = unsafe { read_controls::<10>(&instance.ports[4..STEREO_EQ_PORTS - 1]) };
    let Some(Processor::StereoEq(processor)) = &mut instance.processor else {
        return;
    };
    if let Some(mode) = mode {
        processor.presentation.set_presentation(mode);
    }
    if let Some(gains) = controls {
        let _ = processor.eq.update(gains);
    }
    let inputs = &instance.ports[..2];
    let outputs = &instance.ports[2..4];
    let mut buffer = [0.; 128];
    for first in (0..count).step_by(buffer.len() / 2) {
        let frames = (count - first).min(buffer.len() / 2);
        let samples = &mut buffer[..frames * 2];
        for (frame, samples) in samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            for (sample, &input) in samples.iter_mut().zip(inputs) {
                let value = if input.is_null() {
                    0.
                } else {
                    unsafe { *input.add(first + frame) }
                };
                *sample = if value.is_finite() { value } else { 0. };
            }
            *samples = processor.presentation.render_frame(*samples);
        }
        if processor.eq.process_in_place(samples).is_err() {
            samples.fill(0.);
        }
        for (frame, samples) in samples.as_chunks::<2>().0.iter().enumerate() {
            for (&sample, &output) in samples.iter().zip(outputs) {
                if !output.is_null() {
                    unsafe { *output.add(first + frame) = sample };
                }
            }
        }
    }
}

unsafe fn run_stereo_voice(instance: &mut Instance, count: usize) {
    let inputs = &instance.ports[..2];
    let outputs = &instance.ports[2..4];
    let mut buffer = [0.0; 128];
    let mut peak: f32 = 0.;
    for first in (0..count).step_by(buffer.len() / 2) {
        let frames = (count - first).min(buffer.len() / 2);
        let samples = &mut buffer[..frames * 2];
        // Read both inputs before writing either output so aliased ports are safe.
        for (frame, samples) in samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            for (sample, &input) in samples.iter_mut().zip(inputs) {
                let value = if input.is_null() {
                    0.0
                } else {
                    unsafe { *input.add(first + frame) }
                };
                *sample = if value.is_finite() { value } else { 0.0 };
            }
        }
        let processed = match &mut instance.processor {
            Some(Processor::Voice(voice)) => voice.process_samples(samples),
            Some(Processor::ResampledVoice(voice)) => voice.process(samples),
            _ => Ok(()),
        };
        if processed.is_err() {
            samples.fill(0.0);
        }
        if instance.meter.is_some() {
            for sample in samples.iter() {
                peak = peak.max(sample.abs());
            }
        }
        for (frame, samples) in samples.as_chunks::<2>().0.iter().enumerate() {
            for (&sample, &output) in samples.iter().zip(outputs) {
                if !output.is_null() {
                    unsafe { *output.add(first + frame) = sample };
                }
            }
        }
    }
    if let Some(meter) = &instance.meter {
        meter.publish(count, peak);
    }
}

unsafe extern "C" fn cleanup(handle: Handle) {
    // The host calls this exactly once after the last callback.
    drop(unsafe { Box::from_raw(handle.cast::<Instance>()) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use logilux::dsp::{
        Equalizer, VoiceConfig, bluevoice, character::CharacterVoice, pipewire::voice_controls,
    };

    fn render(id: c_ulong, controls: &mut [f32], samples: &mut [f32]) {
        render_at_rate(id, 48000, 513, controls, samples);
    }

    fn render_at_rate(
        id: c_ulong,
        rate: c_ulong,
        block: usize,
        controls: &mut [f32],
        samples: &mut [f32],
    ) {
        let (descriptor, optional_ports) = match id {
            VOICE_ID => (&VOICE, direct_meter::PORTS.len()),
            EQ_ID => (&EQ, 0),
            _ => panic!("Unknown test descriptor"),
        };
        assert_eq!(
            descriptor.port_count as usize,
            AUDIO_PORTS + controls.len() + optional_ports
        );
        // Exercise the host's supported in-place buffer layout across calls.
        unsafe {
            let handle = (descriptor.instantiate)(descriptor, rate);
            assert!(!handle.is_null());
            for (index, control) in controls.iter_mut().enumerate() {
                (descriptor.connect_port)(handle, (AUDIO_PORTS + index) as c_ulong, control);
            }
            descriptor.activate.unwrap()(handle);
            for samples in samples.chunks_mut(block) {
                (descriptor.connect_port)(handle, 0, samples.as_mut_ptr());
                (descriptor.connect_port)(handle, 1, samples.as_mut_ptr());
                (descriptor.run)(handle, samples.len() as c_ulong);
            }
            (descriptor.cleanup)(handle);
        }
    }

    #[test]
    fn live_cleanup_edits_preserve_mono_stereo_and_resampler_state() {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.noise_reduction.enabled = true;
        settings.multi_band_eq.enabled = true;
        settings.high_pass_filter.enabled = true;
        settings.high_pass_filter.frequency = 60.;
        settings.noise_reduction.max_attenuation = -10.;
        settings.hard_limiter.enabled = true;
        settings.gating_compressor.noise_gate_enabled = true;
        settings.gating_compressor.compressor_enabled = true;
        settings.de_popper.enabled = true;
        settings.de_esser.enabled = true;
        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        };
        let depth = logilux::dsp::pipewire::VOICE_CONTROL_NAMES
            .iter()
            .position(|&name| name == "bv_noise_attenuation")
            .unwrap();
        for (descriptor, channels) in [(&VOICE, 1), (&STEREO_VOICE, 2)] {
            for rate in [44100, 48000] {
                let mut edited = config.clone();
                let mut controls = voice_controls(&config);
                let mut reference = voice_rate::ResampledVoice::new(
                    VoiceStream::for_channels(&config, channels).unwrap(),
                    channels,
                    rate,
                );
                let mut native_reference = VoiceStream::for_channels(&config, channels).unwrap();
                unsafe {
                    let handle = (descriptor.instantiate)(descriptor, rate as c_ulong);
                    for (index, control) in controls.iter_mut().enumerate() {
                        (descriptor.connect_port)(
                            handle,
                            (2 * channels + index) as c_ulong,
                            control,
                        );
                    }
                    descriptor.activate.unwrap()(handle);
                    for block in 0..128 {
                        if block == 32 || block == 64 {
                            let settings = edited.blue_voice.as_mut().unwrap();
                            settings.noise_reduction.max_attenuation =
                                if block == 32 { -20. } else { -15. };
                            settings.noise_reduction.sensitivity =
                                if block == 32 { 25. } else { 15. };
                            settings.noise_reduction.bias = if block == 32 { 0.5 } else { 2. };
                            settings.noise_reduction.release =
                                if block == 32 { 800. } else { 100. };
                            settings.hard_limiter.attack = if block == 32 { 1. } else { 5. };
                            settings.hard_limiter.release = if block == 32 { 60. } else { 500. };
                            settings.hard_limiter.boost = if block == 32 { 12. } else { -5. };
                            let dynamics = &mut settings.gating_compressor;
                            dynamics.noise_gate_threshold = if block == 32 { -45. } else { -35. };
                            dynamics.noise_gate_max_attenuation = -35.;
                            dynamics.noise_gate_attack = 1.;
                            dynamics.noise_gate_release = 60.;
                            dynamics.noise_gate_hold_time = 100.;
                            dynamics.compressor_threshold = -30.;
                            dynamics.compressor_ratio = if block == 32 { 8. } else { 4. };
                            dynamics.compressor_pre_gain = 6.;
                            dynamics.compressor_post_gain = 6.;
                            dynamics.compressor_attack = 1.;
                            dynamics.compressor_release = 60.;
                            for (band, frequency) in [
                                (&mut settings.de_popper, 500.),
                                (&mut settings.de_esser, 6000.),
                            ] {
                                band.frequency = frequency;
                                band.width = if block == 32 { 4. } else { 1. };
                                band.max_attenuation = -3.;
                                band.attack = 40.;
                                band.release = 250.;
                                band.threshold = -30.;
                            }
                            settings.high_pass_filter.frequency = 250.;
                            settings.high_pass_filter.enabled = block == 32;
                            if block == 64 {
                                settings.multi_band_eq.low_band_filter.gain = -6.;
                                settings.multi_band_eq.mid_band_filter.frequency = 1250.;
                                settings.multi_band_eq.high_band_filter.q = 4.;
                            }
                            controls.copy_from_slice(&voice_controls(&edited));
                            assert!(reference.update_live(&edited));
                            assert!(native_reference.update_live(&edited));
                        }
                        if block == 96 {
                            controls[depth] = -30.;
                            controls[1] = 3.; // Structural edits require a fresh graph.
                        }
                        let mut pcm: Vec<Vec<f32>> = (0..channels)
                            .map(|channel| {
                                (0..256)
                                    .map(|frame| {
                                        let time = (block * 256 + frame) as f32;
                                        0.04 * (time * (0.051 + channel as f32 * 0.011)).sin()
                                            + 0.01 * (time * 1.33).sin()
                                    })
                                    .collect()
                            })
                            .collect();
                        let mut expected = (0..256)
                            .flat_map(|frame| pcm.iter().map(move |channel| channel[frame]))
                            .collect::<Vec<_>>();
                        if rate == 48000 {
                            native_reference.process_samples(&mut expected).unwrap();
                        } else {
                            reference.process(&mut expected).unwrap();
                        }
                        for (channel, samples) in pcm.iter_mut().enumerate() {
                            (descriptor.connect_port)(
                                handle,
                                channel as c_ulong,
                                samples.as_mut_ptr(),
                            );
                            (descriptor.connect_port)(
                                handle,
                                (channel + channels) as c_ulong,
                                samples.as_mut_ptr(),
                            );
                        }
                        (descriptor.run)(handle, 256);
                        let actual = (0..256)
                            .flat_map(|frame| pcm.iter().map(move |channel| channel[frame]))
                            .collect::<Vec<_>>();
                        assert_eq!(
                            actual, expected,
                            "{channels} channels at {rate} Hz, block {block}"
                        );
                    }
                    (descriptor.cleanup)(handle);
                }
            }
        }
    }

    #[test]
    fn receipt_required_microphone_stays_dry_without_its_owner() {
        let config = VoiceConfig {
            character: CharacterVoice::Robot,
            ..VoiceConfig::default()
        };
        let mut controls = voice_controls(&config);
        let dry = vec![0.25; 1024];
        let mut ordinary = dry.clone();
        render(VOICE_ID, &mut controls, &mut ordinary);
        assert_ne!(ordinary, dry);

        controls[0] = RECEIPT_CONTROL_VERSION;
        let mut required = dry.clone();
        render(VOICE_ID, &mut controls, &mut required);
        assert_eq!(required, dry);
    }

    fn render_stereo_voice_at_rate(
        rate: c_ulong,
        config: &VoiceConfig,
        channels: &mut [Vec<f32>; 2],
    ) {
        let mut controls = voice_controls(config);
        let stereo = &STEREO_VOICE;
        let handle = unsafe { (stereo.instantiate)(stereo, rate) };
        assert!(!handle.is_null());
        unsafe {
            for (port, value) in controls.iter_mut().enumerate() {
                (stereo.connect_port)(handle, (STEREO_VOICE_AUDIO_PORTS + port) as c_ulong, value);
            }
            stereo.activate.unwrap()(handle);
            for offset in (0..channels[0].len()).step_by(157) {
                let frames = (channels[0].len() - offset).min(157);
                // The two output ports alias their corresponding inputs.
                for (channel, samples) in channels.iter_mut().enumerate() {
                    let audio = samples[offset..].as_mut_ptr();
                    (stereo.connect_port)(handle, channel as c_ulong, audio);
                    (stereo.connect_port)(handle, (channel + 2) as c_ulong, audio);
                }
                (stereo.run)(handle, frames as c_ulong);
            }
            (stereo.cleanup)(handle);
        }
    }

    fn dry_blue_voice_config() -> VoiceConfig {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.high_pass_filter.enabled = false;
        settings.multi_band_eq.enabled = false;
        settings.noise_reduction.enabled = false;
        settings.gating_compressor.noise_gate_enabled = false;
        settings.gating_compressor.compressor_enabled = false;
        settings.de_popper.enabled = false;
        settings.de_esser.enabled = false;
        settings.hard_limiter.enabled = false;
        VoiceConfig {
            blue_voice: Some(settings),
            ..VoiceConfig::default()
        }
    }

    #[test]
    fn microphone_with_all_effects_off_preserves_pcm_without_conversion() {
        let config = dry_blue_voice_config();
        let original: [Vec<f32>; 2] = [
            (0..1049)
                .map(|frame| match frame % 127 {
                    0 => 0.26,
                    2 => -0.07,
                    _ => 0.0,
                })
                .collect(),
            (0..1049)
                .map(|frame| match frame % 113 {
                    0 => -0.16,
                    1 => 0.08,
                    _ => -0.0,
                })
                .collect(),
        ];
        let bits = |pcm: &[f32]| {
            pcm.iter()
                .map(|sample| sample.to_bits())
                .collect::<Vec<_>>()
        };
        for rate in [
            16000, 22050, 24000, 32000, 44100, 48000, 88200, 96000, 176400, 192000,
        ] {
            let mut mono = original[0].clone();
            render_at_rate(VOICE_ID, rate, 157, &mut voice_controls(&config), &mut mono);
            let mut stereo = original.clone();
            render_stereo_voice_at_rate(rate, &config, &mut stereo);
            assert!(
                bits(&mono) == bits(&original[0]),
                "mono at {rate} Hz altered dry PCM"
            );
            assert!(
                stereo.each_ref().map(|pcm| bits(pcm)) == original.each_ref().map(|pcm| bits(pcm)),
                "stereo at {rate} Hz altered dry PCM"
            );
        }
        let config = VoiceConfig {
            character: CharacterVoice::Robot,
            ..config
        };
        let mut effected = original[0].clone();
        render_at_rate(
            VOICE_ID,
            44100,
            157,
            &mut voice_controls(&config),
            &mut effected,
        );
        assert_ne!(bits(&effected), bits(&original[0]));
    }

    #[test]
    fn highpass_crosses_the_dry_boundary_on_the_native_graph() {
        let dry = dry_blue_voice_config();
        let mut wet = dry.clone();
        let hp = &mut wet.blue_voice.as_mut().unwrap().high_pass_filter;
        hp.enabled = true;
        hp.frequency = 250.;
        for (descriptor, channels) in [(&VOICE, 1), (&STEREO_VOICE, 2)] {
            for rate in [44100, 48000] {
                let mut controls = voice_controls(&dry);
                unsafe {
                    let handle = (descriptor.instantiate)(descriptor, rate);
                    for (index, control) in controls.iter_mut().enumerate() {
                        (descriptor.connect_port)(
                            handle,
                            (2 * channels + index) as c_ulong,
                            control,
                        );
                    }
                    let mut buffers = [[0.2; 256], [-0.2; 256]];
                    for (channel, buffer) in buffers.iter_mut().take(channels).enumerate() {
                        let audio = buffer.as_mut_ptr();
                        (descriptor.connect_port)(handle, channel as c_ulong, audio);
                        (descriptor.connect_port)(handle, (channel + channels) as c_ulong, audio);
                    }
                    descriptor.activate.unwrap()(handle);
                    (descriptor.run)(handle, 256);
                    assert_eq!(buffers, [[0.2; 256], [-0.2; 256]]);
                    controls.copy_from_slice(&voice_controls(&wet));
                    for _ in 0..12 {
                        buffers = [[0.2; 256], [-0.2; 256]];
                        (descriptor.run)(handle, 256);
                    }
                    if rate == 48000 {
                        assert!(
                            buffers
                                .iter()
                                .take(channels)
                                .flatten()
                                .all(|sample| sample.abs() < 0.0001)
                        );
                    } else {
                        assert_eq!(buffers, [[0.2; 256], [-0.2; 256]]);
                    }
                    controls.copy_from_slice(&voice_controls(&dry));
                    for _ in 0..12 {
                        buffers = [[0.2; 256], [-0.2; 256]];
                        (descriptor.run)(handle, 256);
                    }
                    assert_eq!(buffers, [[0.2; 256], [-0.2; 256]]);
                    (descriptor.cleanup)(handle);
                }
            }
        }
    }

    fn tone() -> Vec<f32> {
        (0..4096).map(|i| (i as f32 * 0.13).sin() * 0.4).collect()
    }

    #[test]
    fn microphone_module_matches_the_live_processor_across_buffer_boundaries() {
        for config in [
            VoiceConfig::default(),
            VoiceConfig {
                blue_voice: Some(bluevoice::presets()[0].settings.clone()),
                character: CharacterVoice::Robot,
                ..VoiceConfig::default()
            },
            VoiceConfig {
                character: CharacterVoice::Giant,
                ..VoiceConfig::default()
            },
        ] {
            let mut plugin_samples = tone();
            let mut reference_samples = plugin_samples.clone();
            render(VOICE_ID, &mut voice_controls(&config), &mut plugin_samples);
            VoiceStream::new(&config)
                .unwrap()
                .process_samples(&mut reference_samples)
                .unwrap();
            assert_eq!(plugin_samples, reference_samples);
        }
    }

    #[test]
    fn equalizer_module_matches_the_live_processor_and_invalid_controls_pass_audio() {
        let mut gains = [0.; 10];
        gains[5] = 6.;
        let mut plugin_samples = tone();
        let mut reference = vec![0.; plugin_samples.len()];
        Equalizer::new(48000., 1, gains)
            .unwrap()
            .process(&plugin_samples, &mut reference)
            .unwrap();
        render(EQ_ID, &mut gains, &mut plugin_samples);
        assert_eq!(plugin_samples, reference);

        let mut invalid = voice_controls(&VoiceConfig::default());
        invalid[0] = 0.;
        let mut samples = tone();
        render(VOICE_ID, &mut invalid, &mut samples);
        assert_eq!(samples, tone());
    }

    #[test]
    fn equalizer_keeps_available_bands_and_bypasses_the_nyquist_band() {
        for rate in [8000, 16000, 32000] {
            let mut in_band = [0.; 10];
            in_band[5] = 6.;
            let mut curve = in_band;
            curve[9] = -12.;
            let mut adjusted = tone();
            let mut without_high_band = adjusted.clone();
            render_at_rate(EQ_ID, rate, 157, &mut curve, &mut adjusted);
            render_at_rate(EQ_ID, rate, 157, &mut in_band, &mut without_high_band);
            assert_eq!(adjusted, without_high_band);
            assert_ne!(adjusted, tone());
            assert!(adjusted.iter().all(|sample| sample.is_finite()));
        }
    }

    #[test]
    fn resampled_voice_keeps_pitch_gain_and_samples_across_arbitrary_calls() {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.high_pass_filter.enabled = false;
        settings.multi_band_eq.enabled = false;
        settings.noise_reduction.enabled = false;
        settings.gating_compressor.noise_gate_enabled = false;
        settings.gating_compressor.compressor_enabled = false;
        settings.de_popper.enabled = false;
        settings.de_esser.enabled = false;
        settings.hard_limiter.enabled = true;
        settings.hard_limiter.boost = 6.0;
        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..VoiceConfig::default()
        };
        let bypass = VoiceConfig {
            bypass: true,
            ..config.clone()
        };
        for (rate, period) in [
            (16000, 16.0),
            (22050, 30.0),
            (24000, 24.0),
            (44100, 60.0),
            (88200, 120.0),
            (176400, 240.0),
            (192000, 240.0),
        ] {
            let phase = |index: usize| std::f64::consts::TAU * index as f64 / period;
            let original: Vec<_> = (0..rate as usize / 2)
                .map(|index| (phase(index).sin() * 0.1) as f32)
                .collect();
            let mut single = original.clone();
            let mut irregular = original.clone();
            render_at_rate(
                VOICE_ID,
                rate,
                single.len(),
                &mut voice_controls(&config),
                &mut single,
            );
            render_at_rate(
                VOICE_ID,
                rate,
                157,
                &mut voice_controls(&config),
                &mut irregular,
            );
            assert_eq!(single, irregular, "{rate} Hz");
            if rate > 48000 {
                let mut one_frame = original.clone();
                render_at_rate(
                    VOICE_ID,
                    rate,
                    1,
                    &mut voice_controls(&config),
                    &mut one_frame,
                );
                assert_eq!(single, one_frame, "{rate} Hz");
            }

            // Measure whole periods after the conversion buffers and limiter have settled.
            let (mut real, mut imaginary) = (0.0, 0.0);
            let measured = &single[rate as usize / 10..];
            for (index, &sample) in measured.iter().enumerate() {
                let (sin, cos) = phase(index).sin_cos();
                real += f64::from(sample) * cos;
                imaginary += f64::from(sample) * sin;
            }
            let amplitude = 2.0 * real.hypot(imaginary) / measured.len() as f64;
            assert!(
                (0.196..0.203).contains(&amplitude),
                "{rate} Hz: {amplitude}"
            );

            let mut dry = original.clone();
            render_at_rate(VOICE_ID, rate, 73, &mut voice_controls(&bypass), &mut dry);
            assert_eq!(original, dry, "{rate} Hz");
        }
    }

    #[test]
    fn stereo_microphone_shares_the_limiter_without_mixing_channels() {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.high_pass_filter.enabled = false;
        settings.multi_band_eq.enabled = false;
        settings.noise_reduction.enabled = false;
        settings.gating_compressor.noise_gate_enabled = false;
        settings.gating_compressor.compressor_enabled = false;
        settings.de_popper.enabled = false;
        settings.de_esser.enabled = false;
        settings.hard_limiter.enabled = true;
        settings.hard_limiter.boost = 6.0;
        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..VoiceConfig::default()
        };
        let tones = [(375.0, 0.75), (1650.0, 0.05)];
        for rate in [
            16000, 22050, 24000, 32000, 44100, 48000, 88200, 96000, 176400, 192000,
        ] {
            let phase =
                |hz: f64, frame: usize| std::f64::consts::TAU * hz * frame as f64 / rate as f64;
            let mut channels = tones.map(|(hz, level)| {
                (0..rate as usize / 2)
                    .map(|frame| (level * phase(hz, frame).sin()) as f32)
                    .collect::<Vec<_>>()
            });
            render_stereo_voice_at_rate(rate, &config, &mut channels);
            let amplitude = |channel: usize, hz| {
                let samples = &channels[channel][channels[channel].len() - rate as usize / 5..];
                let (mut real, mut imaginary) = (0., 0.);
                for (frame, sample) in samples.iter().enumerate() {
                    let (sin, cos) = phase(hz, frame).sin_cos();
                    real += f64::from(*sample) * cos;
                    imaginary += f64::from(*sample) * sin;
                }
                2. * real.hypot(imaginary) / samples.len() as f64
            };
            let [(left_hz, left_level), (right_hz, right_level)] = tones;
            let left = amplitude(0, left_hz) / left_level;
            let right = amplitude(1, right_hz) / right_level;
            assert!(
                amplitude(0, right_hz) < 0.001,
                "{rate}: right leaked into left"
            );
            assert!(
                amplitude(1, left_hz) < 0.001,
                "{rate}: left leaked into right"
            );
            assert!(
                (0.9..1.25).contains(&left) && (left - right).abs() < 0.02,
                "{rate}: {left} vs {right}"
            );
        }
    }

    #[test]
    fn resampled_voice_bounds_full_scale_transients() {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.high_pass_filter.enabled = false;
        settings.noise_reduction.enabled = false;
        settings.gating_compressor.noise_gate_enabled = false;
        settings.gating_compressor.compressor_enabled = false;
        settings.de_popper.enabled = false;
        settings.de_esser.enabled = false;
        settings.hard_limiter.enabled = false;
        settings.multi_band_eq.enabled = true;
        settings.multi_band_eq.low_band_filter.gain = 0.0;
        settings.multi_band_eq.mid_band_filter.gain = 0.0;
        settings.multi_band_eq.high_band_filter.gain = 0.0;
        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..VoiceConfig::default()
        };
        let mut samples: Vec<_> = (0..4096)
            .map(|index| if index / 512 % 2 == 0 { -1.0 } else { 1.0 })
            .collect();
        render_at_rate(
            VOICE_ID,
            44100,
            127,
            &mut voice_controls(&config),
            &mut samples,
        );
        let peak = samples
            .iter()
            .map(|sample| sample.abs())
            .fold(0.0, f32::max);
        assert!(
            (0.99..=1.0).contains(&peak),
            "full-scale converted peak {peak}"
        );
    }

    #[test]
    fn unsupported_voice_rate_does_not_instantiate() {
        let invalid = unsafe { (VOICE.instantiate)(&VOICE, 12000) };
        assert!(invalid.is_null());
        assert_eq!(ladspa_descriptor(5), &STEREO_EQ as *const Descriptor);
        assert!(ladspa_descriptor(6).is_null());
    }

    #[test]
    fn stereo_presentation_matches_the_renderer_with_aliased_ports_and_live_controls() {
        const FRAMES: usize = 637;
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let mut controls = [0.; 11];
            controls[10] = StereoPresentation::Front as u8 as f32;
            let mut reference =
                StereoPresentationStream::new(rate, StereoPresentation::Front).unwrap();
            let mut channels = [[0.; FRAMES]; 2];
            unsafe {
                let handle = (STEREO_EQ.instantiate)(&STEREO_EQ, rate.into());
                assert!(!handle.is_null());
                for (port, control) in controls.iter_mut().enumerate() {
                    (STEREO_EQ.connect_port)(handle, (4 + port) as c_ulong, control);
                }
                for (index, channel) in channels.iter_mut().enumerate() {
                    (STEREO_EQ.connect_port)(handle, index as c_ulong, channel.as_mut_ptr());
                    (STEREO_EQ.connect_port)(handle, (2 + index) as c_ulong, channel.as_mut_ptr());
                }
                (STEREO_EQ.activate.unwrap())(handle);
                for (block, control) in [1., 2., 99., 3., 0.].into_iter().enumerate() {
                    controls[10] = control;
                    if let Some(mode) = StereoPresentation::from_selector(control as u8) {
                        reference.set_presentation(mode);
                    }
                    let mut expected = [[0.; FRAMES]; 2];
                    for frame in 0..FRAMES {
                        let position = (block * FRAMES + frame) as f32;
                        let input = [
                            0.2 * (std::f32::consts::TAU * 900. * position / rate as f32).sin(),
                            0.1 * (std::f32::consts::TAU * 400. * position / rate as f32).sin(),
                        ];
                        let output = reference.render_frame(input);
                        for ear in 0..2 {
                            channels[ear][frame] = input[ear];
                            expected[ear][frame] = output[ear];
                        }
                    }
                    (STEREO_EQ.run)(handle, FRAMES as c_ulong);
                    for (actual, expected) in
                        channels.iter().flatten().zip(expected.iter().flatten())
                    {
                        assert!(
                            (actual - expected).abs() < 1e-6,
                            "{rate} Hz, selector {control}"
                        );
                    }
                }
                (STEREO_EQ.cleanup)(handle);
            }
        }
    }

    #[test]
    fn surround_modules_match_the_existing_renderer_with_aliased_stereo_outputs() {
        const FRAMES: usize = 637;
        for (layout, descriptor, channels) in [
            (
                PlaybackLayout::Surround51,
                &SURROUND_51,
                SURROUND_51_CHANNELS,
            ),
            (
                PlaybackLayout::Surround71,
                &SURROUND_71,
                SURROUND_71_CHANNELS,
            ),
        ] {
            assert_eq!(descriptor.port_count as usize, 2 * channels + 3);
            assert!(unsafe { (descriptor.instantiate)(descriptor, 32000) }.is_null());
            for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
                let mut planar: Vec<_> = (0..channels)
                    .map(|channel| {
                        (0..FRAMES)
                            .map(|frame| ((frame * (channel + 3)) as f32 * 0.031).sin() * 0.1)
                            .collect::<Vec<_>>()
                    })
                    .collect();
                let input: Vec<_> = (0..FRAMES)
                    .flat_map(|frame| {
                        planar
                            .iter()
                            .map(move |channel| channel[frame].to_le_bytes())
                    })
                    .flatten()
                    .collect();
                let mut reference = SurroundStream::at_rate(layout, rate).unwrap();
                let blocks = [(0, 251), (251, 257), (508, 129)];
                let changed = SurroundLevels([3, 7, 0, 11, 5, 2, 9, 1]);
                let mut expected = Vec::new();
                for (offset, frames) in blocks {
                    if offset == 251 {
                        reference
                            .set_mix(changed, SurroundRoom::Entertainment)
                            .unwrap();
                    }
                    for block in input[offset * channels * 4..(offset + frames) * channels * 4]
                        .chunks(251 * channels * 4)
                    {
                        expected.extend(reference.process_pcm(block).unwrap());
                    }
                }
                // The test host reuses Front Left/Right for output and connects each
                // plane for the duration of a complete run callback.
                unsafe {
                    let handle = (descriptor.instantiate)(descriptor, rate as c_ulong);
                    assert!(!handle.is_null());
                    descriptor.activate.unwrap()(handle);
                    let mut controls = [10.; 8];
                    let mut room = 1.;
                    for (offset, frames) in blocks {
                        if offset == 251 {
                            room = 0.;
                            for (level, new) in controls.iter_mut().zip(changed.0) {
                                *level = f32::from(new);
                            }
                        }
                        for (port, level) in controls[..channels].iter_mut().enumerate() {
                            (descriptor.connect_port)(
                                handle,
                                (channels + 2 + port) as c_ulong,
                                level,
                            );
                        }
                        (descriptor.connect_port)(handle, (2 * channels + 2) as c_ulong, &mut room);
                        for (port, plane) in planar.iter_mut().enumerate() {
                            (descriptor.connect_port)(
                                handle,
                                port as c_ulong,
                                plane.as_mut_ptr().add(offset),
                            );
                        }
                        for (ear, plane) in planar[..2].iter_mut().enumerate() {
                            (descriptor.connect_port)(
                                handle,
                                (channels + ear) as c_ulong,
                                plane.as_mut_ptr().add(offset),
                            );
                        }
                        (descriptor.run)(handle, frames as c_ulong);
                    }
                    (descriptor.cleanup)(handle);
                }
                let actual: Vec<_> = (0..FRAMES)
                    .flat_map(|frame| {
                        [
                            planar[0][frame].to_le_bytes(),
                            planar[1][frame].to_le_bytes(),
                        ]
                    })
                    .flatten()
                    .collect();
                assert_eq!(actual, expected);
            }
        }
    }
}
