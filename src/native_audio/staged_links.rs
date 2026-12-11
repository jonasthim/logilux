//! Own and verify the stereo links from a staged filter to its original sink.
use super::{
    ffi,
    graph::{self, Binding, State},
    stream::create_owned_link,
};
use libspa_sys as spa;
use logilux::{
    error::{Error, Result},
    playback::{
        links::{ReadyRoute, RoutePlan},
        target::OutputTarget,
    },
};
use pipewire_sys as pw;
use std::{cell::UnsafeCell, collections::HashMap, fs::File, mem::zeroed};

pub(super) struct StagedLinks {
    core: *mut pw::pw_core,
    registry: *mut pw::pw_registry,
    hook: Box<spa::spa_hook>,
    events: Box<pw::pw_registry_events>,
    state: Box<UnsafeCell<State>>,
    bindings: HashMap<u32, Binding>,
    links: Vec<*mut pw::pw_proxy>,
    render: String,
    target: OutputTarget,
    plan: Option<RoutePlan>,
    ready: Option<ReadyRoute>,
    checked: Option<u64>,
}

impl StagedLinks {
    /// The caller owns the entered loop and drops this route before the core.
    pub(super) unsafe fn new(
        core: *mut pw::pw_core,
        render: String,
        target: OutputTarget,
    ) -> Result<Self> {
        let state = Box::new(UnsafeCell::new(State::new(File::open("/dev/null")?)));
        let registry = unsafe { ffi::registry(core)? };
        if registry.is_null() {
            return Err(Error::Unavailable(
                "Staged link registry is unavailable".into(),
            ));
        }
        let mut events: Box<pw::pw_registry_events> = Box::new(unsafe { zeroed() });
        events.global = Some(graph::global);
        events.global_remove = Some(graph::global_remove);
        let mut route = Self {
            core,
            registry,
            hook: Box::new(unsafe { zeroed() }),
            events,
            state,
            bindings: HashMap::new(),
            links: Vec::new(),
            render,
            target,
            plan: None,
            ready: None,
            checked: None,
        };
        ffi::checked(unsafe {
            ffi::registry_listen(
                route.registry,
                &mut *route.hook,
                &*route.events,
                route.state.get().cast(),
            )?
        })?;
        Ok(route)
    }

    pub(super) fn check(&mut self) -> Result<bool> {
        let state = self.state.get();
        if let Some(error) = unsafe { &mut *state }.error.take() {
            return Err(Error::Unavailable(error));
        }
        let revision = unsafe { &*state }.revision;
        if self.ready.is_some() && Some(revision) == self.checked {
            return Ok(true);
        }
        let mut relevant = unsafe { &*state }.relevant_ids(&self.render, &self.target.name);
        let owned: Vec<_> = self
            .links
            .iter()
            .map(|&proxy| unsafe { pw::pw_proxy_get_bound_id(proxy) })
            .filter(|&id| id != u32::MAX)
            .collect();
        relevant.extend(owned.iter().copied());
        unsafe { graph::refresh_bindings(self.registry, state, &mut self.bindings, &relevant)? };
        let state = unsafe { &*state };
        if self.plan.is_none() && relevant.iter().any(|id| !state.rows.contains_key(id)) {
            return Ok(false);
        }
        let dump = state.dump()?;
        self.checked = Some(revision);
        if let Some(ready) = &self.ready {
            ready.verify_dump(&dump)?;
        } else if let Some(plan) = &self.plan {
            if let Some(ready) = plan.ready_from_dump(&dump)? {
                if owned.len() < 2 {
                    return Ok(false);
                }
                if ready.link_ids().as_slice() != owned {
                    return Err(Error::Unavailable(
                        "Staged playback links belong to another client".into(),
                    ));
                }
                self.ready = Some(ready);
            }
        } else if let Ok(plan) =
            RoutePlan::from_dump(&dump, &self.target, &self.render, std::process::id())
        {
            plan.require_unlinked(&dump)?;
            for (output, input) in plan.port_pairs() {
                self.links
                    .push(unsafe { create_owned_link(self.core, output, input)? });
            }
            self.plan = Some(plan);
        }
        Ok(self.ready.is_some())
    }
}

impl Drop for StagedLinks {
    fn drop(&mut self) {
        for proxy in self.links.drain(..) {
            unsafe { pw::pw_proxy_destroy(proxy) };
        }
        self.bindings.clear();
        unsafe {
            ffi::remove_hook(&mut self.hook);
            pw::pw_proxy_destroy(self.registry.cast());
        }
    }
}
