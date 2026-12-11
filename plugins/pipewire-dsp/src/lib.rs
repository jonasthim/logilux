//! LADSPA 1.1 ABI for the PipeWire filter graph. The host owns all port buffers.
use libc::{c_char, c_int, c_ulong, c_void};
use logilux::dsp::{
    SmoothEqualizer, VoiceStream,
    pipewire::{EQ_C_NAMES, VOICE_CONTROL_C_NAMES, VOICE_CONTROL_COUNT, voice_config},
};
use std::{mem::size_of, ptr, slice};

const INPUT_AUDIO: c_int = 0x1 | 0x8;
const OUTPUT_AUDIO: c_int = 0x2 | 0x8;
const INPUT_CONTROL: c_int = 0x1 | 0x4;
const VOICE_ID: c_ulong = 0x4c5801;
const EQ_ID: c_ulong = 0x4c5802;
const AUDIO_PORTS: usize = 2;
const VOICE_PORTS: usize = AUDIO_PORTS + VOICE_CONTROL_COUNT;
const EQ_PORTS: usize = AUDIO_PORTS + EQ_C_NAMES.len();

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

static VOICE_NAMES: PortNames<VOICE_PORTS> = port_names(VOICE_CONTROL_C_NAMES);
static EQUALIZER_NAMES: PortNames<EQ_PORTS> = port_names(&EQ_C_NAMES);
static VOICE_DESCRIPTORS: [c_int; VOICE_PORTS] = port_descriptors();
static EQ_DESCRIPTORS: [c_int; EQ_PORTS] = port_descriptors();
static PORT_HINTS: [PortHint; VOICE_PORTS] = [PortHint {
    flags: 0,
    lower: 0.,
    upper: 0.,
}; VOICE_PORTS];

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
static EQ: Descriptor = descriptor(
    EQ_ID,
    c"logilux_equalizer".as_ptr(),
    c"Logilux equalizer".as_ptr(),
    &EQUALIZER_NAMES,
    &EQ_DESCRIPTORS,
);

/// Enumerate the immutable plugin descriptors for the LADSPA host.
#[unsafe(no_mangle)]
pub extern "C" fn ladspa_descriptor(index: c_ulong) -> *const Descriptor {
    match index {
        0 => &VOICE,
        1 => &EQ,
        _ => ptr::null(),
    }
}

enum Processor {
    Voice(Box<VoiceStream>),
    Eq(Box<SmoothEqualizer>),
}

struct Instance {
    id: c_ulong,
    rate: c_ulong,
    ports: [*mut f32; VOICE_PORTS],
    processor: Option<Processor>,
}

unsafe extern "C" fn instantiate(descriptor: *const Descriptor, rate: c_ulong) -> Handle {
    let id = if ptr::eq(descriptor, &VOICE) && rate == 48000 {
        VOICE_ID
    } else if ptr::eq(descriptor, &EQ) && (44100..=192000).contains(&rate) {
        EQ_ID
    } else {
        return ptr::null_mut();
    };
    Box::into_raw(Box::new(Instance {
        id,
        rate,
        ports: [ptr::null_mut(); VOICE_PORTS],
        processor: None,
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
    instance.processor = if instance.id == VOICE_ID {
        unsafe { read_controls::<VOICE_CONTROL_COUNT>(&instance.ports[AUDIO_PORTS..VOICE_PORTS]) }
            .and_then(|values| voice_config(&values))
            .and_then(|config| VoiceStream::new(&config).ok())
            .map(|voice| Processor::Voice(Box::new(voice)))
    } else {
        let controls = unsafe { read_controls::<10>(&instance.ports[AUDIO_PORTS..EQ_PORTS]) };
        let rate = instance.rate as f64;
        controls
            .and_then(|values| SmoothEqualizer::new(rate, 1, values).ok())
            .or_else(|| SmoothEqualizer::new(rate, 1, [0.; 10]).ok())
            .map(|equalizer| Processor::Eq(Box::new(equalizer)))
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

unsafe extern "C" fn run(handle: Handle, samples: c_ulong) {
    let instance = unsafe { &mut *handle.cast::<Instance>() };
    let count = samples as usize;
    let input = instance.ports[0];
    let output = instance.ports[1];
    if output.is_null() || count == 0 || count > isize::MAX as usize / size_of::<f32>() {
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
        None => return,
    };
    if result.is_err() {
        samples.fill(0.);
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
        let descriptor = match id {
            VOICE_ID => &VOICE,
            EQ_ID => &EQ,
            _ => panic!("Unknown test descriptor"),
        };
        assert_eq!(descriptor.port_count as usize, AUDIO_PORTS + controls.len());
        // Test the host's supported in-place buffer layout across two calls.
        unsafe {
            let handle = (descriptor.instantiate)(descriptor, 48000);
            assert!(!handle.is_null());
            for (index, control) in controls.iter_mut().enumerate() {
                (descriptor.connect_port)(handle, (AUDIO_PORTS + index) as c_ulong, control);
            }
            descriptor.activate.unwrap()(handle);
            let (first, second) = samples.split_at_mut(513);
            for samples in [first, second] {
                (descriptor.connect_port)(handle, 0, samples.as_mut_ptr());
                (descriptor.connect_port)(handle, 1, samples.as_mut_ptr());
                (descriptor.run)(handle, samples.len() as c_ulong);
            }
            (descriptor.cleanup)(handle);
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
    fn unsupported_voice_rate_does_not_instantiate() {
        let invalid = unsafe { (VOICE.instantiate)(&VOICE, 44100) };
        assert!(invalid.is_null());
        assert!(ladspa_descriptor(2).is_null());
    }
}
