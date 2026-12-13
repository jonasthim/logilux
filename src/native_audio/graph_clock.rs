//! Observe the running clock of a selected PipeWire graph through its profiler.
use super::ffi;
use libspa_sys as spa;
use logilux::error::{Error, Result};
use pipewire_sys as pw;
use std::{
    ffi::c_void,
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

const MAX_SAMPLE_AGE: Duration = Duration::from_millis(500);

pub(super) struct GraphClock {
    proxy: *mut pw::pw_proxy,
    hook: Box<spa::spa_hook>,
    watch: Box<Watch>,
}

struct Watch {
    target: u32,
    clock: Option<(u32, u32)>,
    generation: u64,
    observed_at: Option<Instant>,
}

static EVENTS: pw::pw_profiler_events = pw::pw_profiler_events {
    version: pw::PW_VERSION_PROFILER_EVENTS,
    profile: Some(profile),
};

impl GraphClock {
    pub fn bind(
        registry: *mut pw::pw_registry,
        id: u32,
        version: u32,
        target: u32,
    ) -> Result<Self> {
        // SAFETY: the owner disconnects this binding before leaving its PipeWire loop.
        let proxy = unsafe { ffi::bind(registry, id, c"PipeWire:Interface:Profiler", version)? };
        if proxy.is_null() {
            return Err(Error::Unavailable(
                "Cannot observe the PipeWire graph clock".into(),
            ));
        }
        let mut clock = Self {
            proxy: proxy.cast(),
            hook: Box::new(unsafe { zeroed() }),
            watch: Box::new(Watch {
                target,
                clock: None,
                generation: 0,
                observed_at: None,
            }),
        };
        unsafe {
            pw::pw_proxy_add_object_listener(
                clock.proxy,
                &mut *clock.hook,
                (&EVENTS as *const pw::pw_profiler_events).cast(),
                (&mut *clock.watch as *mut Watch).cast(),
            );
        }
        Ok(clock)
    }

    pub fn observed(&self) -> Option<(u32, u64)> {
        let (_, rate) = self.watch.clock?;
        (self.watch.observed_at?.elapsed() <= MAX_SAMPLE_AGE)
            .then_some((rate, self.watch.generation))
    }
}

impl Drop for GraphClock {
    fn drop(&mut self) {
        unsafe {
            ffi::remove_hook(&mut self.hook);
            pw::pw_proxy_destroy(self.proxy);
        }
    }
}

unsafe extern "C" fn profile(data: *mut c_void, pod: *const spa::spa_pod) {
    let watch = unsafe { &mut *data.cast::<Watch>() };
    let mut list = unsafe { zeroed() };
    let mut frame = unsafe { zeroed() };
    unsafe {
        if pod.is_null() {
            return;
        }
        spa::spa_pod_parser_pod(&mut list, pod);
        if spa::spa_pod_parser_push_struct(&mut list, &mut frame) < 0 {
            return;
        }
        let mut sample = null_mut();
        while spa::spa_pod_parser_get_pod(&mut list, &mut sample) >= 0 {
            if let Some(clock) = clock_sample(sample, watch.target) {
                if watch.clock != Some(clock) {
                    watch.generation = watch.generation.wrapping_add(1);
                    watch.clock = Some(clock);
                }
                watch.observed_at = Some(Instant::now());
            }
        }
    }
}

unsafe fn clock_sample(pod: *const spa::spa_pod, target: u32) -> Option<(u32, u32)> {
    // The sample groups a driver's clock and all followers using that clock.
    unsafe {
        if pod.is_null() || !spa::spa_pod_is_object_type(pod, spa::SPA_TYPE_OBJECT_Profiler) {
            return None;
        }
        let driver = block_id(spa::spa_pod_find_prop(
            pod,
            null(),
            spa::SPA_PROFILER_driverBlock,
        ))?;
        if driver != target {
            let mut follower = null();
            loop {
                follower = spa::spa_pod_find_prop(pod, follower, spa::SPA_PROFILER_followerBlock);
                if follower.is_null() {
                    return None;
                }
                if block_id(follower) == Some(target) {
                    break;
                }
            }
        }
        let prop = spa::spa_pod_find_prop(pod, null(), spa::SPA_PROFILER_clock).as_ref()?;
        let mut parser = zeroed();
        let mut frame = zeroed();
        let mut ignored_int = 0;
        let mut ignored_string = null();
        let mut ignored_timestamp = 0;
        let mut fraction = spa::spa_fraction { num: 0, denom: 0 };
        spa::spa_pod_parser_pod(&mut parser, &prop.value);
        if spa::spa_pod_parser_push_struct(&mut parser, &mut frame) < 0
            || spa::spa_pod_parser_get_int(&mut parser, &mut ignored_int) < 0
            || spa::spa_pod_parser_get_int(&mut parser, &mut ignored_int) < 0
            || spa::spa_pod_parser_get_string(&mut parser, &mut ignored_string) < 0
            || spa::spa_pod_parser_get_long(&mut parser, &mut ignored_timestamp) < 0
            || spa::spa_pod_parser_get_fraction(&mut parser, &mut fraction) < 0
        {
            return None;
        }
        let rate = fraction.denom.checked_div(fraction.num)?;
        (rate > 0 && fraction.denom.is_multiple_of(fraction.num)).then_some((driver, rate))
    }
}

unsafe fn block_id(prop: *const spa::spa_pod_prop) -> Option<u32> {
    unsafe {
        let prop = prop.as_ref()?;
        let mut parser = zeroed();
        let mut frame = zeroed();
        let mut id = 0;
        spa::spa_pod_parser_pod(&mut parser, &prop.value);
        if spa::spa_pod_parser_push_struct(&mut parser, &mut frame) < 0
            || spa::spa_pod_parser_get_int(&mut parser, &mut id) < 0
        {
            return None;
        }
        id.try_into().ok()
    }
}
