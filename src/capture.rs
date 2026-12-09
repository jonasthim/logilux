//! Native capture selection and incoming-route proofs; no hardware is opened here.
#[path = "capture_pcm.rs"]
mod pcm;
use crate::{
    error::{Error, Result},
    playback::links::{Graph, Identity, id, identity, kind, number, props},
};
pub use pcm::CaptureGate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
fn invalid(s: &str) -> Error {
    Error::Unavailable(s.into())
}
fn name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceLayout {
    Mono,
    Stereo,
}
impl SourceLayout {
    pub fn channels(self) -> &'static [&'static str] {
        match self {
            Self::Mono => &["MONO"],
            Self::Stereo => &["FL", "FR"],
        }
    }
    pub fn frame_bytes(self) -> usize {
        self.channels().len() * 4
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceTarget {
    pub source: String,
    pub node: String,
    pub serial: u64,
    pub monitor: bool,
    pub layout: SourceLayout,
}
impl SourceTarget {
    pub fn from_pactl(bytes: &[u8], selected: &str) -> Result<Self> {
        if bytes.len() > 1024 * 1024
            || !name(selected)
            || crate::audio::is_processed_source(selected)
        {
            return Err(invalid("Choose an unprocessed microphone source"));
        }
        let rows: Vec<Value> = serde_json::from_slice(bytes)?;
        if rows.len() > 256 {
            return Err(invalid("Capture inventory exceeds its limit"));
        }
        let mut names = HashSet::new();
        let mut serials = HashSet::new();
        let mut indexes = HashSet::new();
        let mut result = None;
        for row in rows {
            let source = row["name"]
                .as_str()
                .filter(|s| name(s))
                .ok_or_else(|| invalid("Capture source name is invalid"))?;
            let serial = number(&row["properties"]["object.serial"])
                .filter(|n| *n > 0)
                .ok_or_else(|| invalid("Capture source has no valid object serial"))?;
            let index = row["index"]
                .as_u64()
                .filter(|n| *n < u64::from(u32::MAX))
                .ok_or_else(|| invalid("Capture source index is invalid"))?;
            if !names.insert(source.to_string())
                || !serials.insert(serial)
                || !indexes.insert(index)
            {
                return Err(invalid("Capture source identity is ambiguous"));
            }
            if source != selected {
                continue;
            }
            let node = row["properties"]["node.name"]
                .as_str()
                .filter(|s| name(s) && !crate::audio::is_processed_source(s))
                .ok_or_else(|| invalid("Capture native node name is invalid"))?;
            let monitor =
                source.ends_with(".monitor") || row["properties"]["device.class"] == "monitor";
            if row["properties"]["media.class"]
                != if monitor {
                    "Audio/Sink"
                } else {
                    "Audio/Source"
                }
            {
                return Err(invalid("Capture source class is inconsistent"));
            }
            if let Some(parent) = row["monitor_source"].as_str()
                && ((!parent.is_empty() && !monitor) || (monitor && parent != node))
            {
                return Err(invalid("Capture monitor identity is inconsistent"));
            }
            let layout = match row["channel_map"].as_str() {
                Some("mono") => SourceLayout::Mono,
                Some("front-left,front-right") => SourceLayout::Stereo,
                _ => return Err(invalid("Capture channel layout is not yet supported")),
            };
            result = Some(Self {
                source: source.into(),
                node: node.into(),
                serial,
                monitor,
                layout,
            });
        }
        result.ok_or_else(|| invalid("Selected microphone source disappeared"))
    }
}
fn ports(
    graph: &Graph,
    node: Identity,
    output: bool,
    layout: SourceLayout,
    monitor: bool,
) -> Result<Vec<Identity>> {
    let mut ports = vec![None; layout.channels().len()];
    for row in graph
        .rows
        .values()
        .filter(|r| kind(r, "Port") && id(&props(r)["node.id"]) == Some(node.id))
    {
        if props(row)["port.direction"] != if output { "out" } else { "in" } {
            continue;
        }
        if row["info"]["direction"] != if output { "output" } else { "input" } {
            return Err(invalid("Capture port directions disagree"));
        }
        let channel = props(row)["audio.channel"]
            .as_str()
            .and_then(|c| layout.channels().iter().position(|v| *v == c))
            .ok_or_else(|| invalid("Capture has an unexpected channel"))?;
        let is_monitor = matches!(&props(row)["port.monitor"], Value::Bool(true))
            || props(row)["port.monitor"] == "true";
        if output && is_monitor != monitor {
            return Err(invalid("Capture source monitor ports changed"));
        }
        if ports[channel].replace(identity(row)?).is_some() {
            return Err(invalid("Capture channel is ambiguous"));
        }
    }
    ports
        .into_iter()
        .map(|p| p.ok_or_else(|| invalid("Capture channel ports are not available")))
        .collect()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturePlan {
    target: SourceTarget,
    name: String,
    pid: u32,
    source: Identity,
    sink: Identity,
    client: Identity,
    outputs: Vec<Identity>,
    inputs: Vec<Identity>,
}
impl CapturePlan {
    pub fn from_dump(bytes: &[u8], target: &SourceTarget, name: &str, pid: u32) -> Result<Self> {
        Self::from_graph(&Graph::parse(bytes)?, target, name, pid)
    }
    fn from_graph(graph: &Graph, target: &SourceTarget, stream: &str, pid: u32) -> Result<Self> {
        if pid == 0
            || !name(stream)
            || !name(&target.source)
            || !name(&target.node)
            || target.serial == 0
            || crate::audio::is_processed_source(&target.source)
            || crate::audio::is_processed_source(&target.node)
        {
            return Err(invalid("Capture selection or child identity is invalid"));
        }
        let sink = graph.named_node(stream, "Stream/Input/Audio")?;
        let client_id = id(&props(sink)["client.id"])
            .ok_or_else(|| invalid("Capture stream has no native client"))?;
        let client = graph
            .rows
            .get(&client_id)
            .filter(|r| kind(r, "Client"))
            .ok_or_else(|| invalid("Capture native client is absent"))?;
        if number(&props(client)["pipewire.sec.pid"]) != Some(u64::from(pid)) {
            return Err(invalid("Capture stream does not belong to its child"));
        }
        let source = identity(graph.named_node(
            &target.node,
            if target.monitor {
                "Audio/Sink"
            } else {
                "Audio/Source"
            },
        )?)?;
        if source.serial != target.serial {
            return Err(invalid("Selected capture source was replaced"));
        }
        let sink = identity(sink)?;
        Ok(Self {
            target: target.clone(),
            name: stream.into(),
            pid,
            source,
            sink,
            client: identity(client)?,
            outputs: ports(graph, source, true, target.layout, target.monitor)?,
            inputs: ports(graph, sink, false, target.layout, false)?,
        })
    }
    pub fn layout(&self) -> SourceLayout {
        self.target.layout
    }
    pub fn port_pairs(&self) -> Vec<(u32, u32)> {
        self.outputs
            .iter()
            .zip(&self.inputs)
            .map(|(a, b)| (a.id, b.id))
            .collect()
    }
    pub fn ready_from_dump(&self, bytes: &[u8]) -> Result<Option<ReadyCapture>> {
        let graph = Graph::parse(bytes)?;
        if Self::from_graph(&graph, &self.target, &self.name, self.pid)? != *self {
            return Err(invalid("Pinned capture nodes, client or ports changed"));
        }
        let mut links = vec![None; self.inputs.len()];
        let mut active = true;
        for row in graph.rows.values().filter(|r| kind(r, "Link")) {
            let info = &row["info"];
            let input = id(&info["input-port-id"]);
            if id(&info["input-node-id"]) != Some(self.sink.id)
                && !self.inputs.iter().any(|p| Some(p.id) == input)
            {
                continue;
            }
            let channel = self
                .inputs
                .iter()
                .position(|p| Some(p.id) == input)
                .ok_or_else(|| invalid("Capture has an unexpected incoming link"))?;
            if id(&info["input-node-id"]) != Some(self.sink.id)
                || id(&info["output-node-id"]) != Some(self.source.id)
                || id(&info["output-port-id"]) != Some(self.outputs[channel].id)
                || links[channel].replace(identity(row)?).is_some()
            {
                return Err(invalid("Capture link endpoints changed or are ambiguous"));
            }
            match info["state"].as_str() {
                Some("active") => {}
                Some("init" | "negotiating" | "allocating" | "paused") => active = false,
                _ => return Err(invalid("Capture link failed")),
            }
        }
        if !active || links.iter().any(Option::is_none) {
            return Ok(None);
        }
        Ok(Some(ReadyCapture {
            plan: self.clone(),
            links: links.into_iter().flatten().collect(),
        }))
    }
}
#[derive(Clone, Debug)]
pub struct ReadyCapture {
    plan: CapturePlan,
    links: Vec<Identity>,
}
impl ReadyCapture {
    pub fn link_ids(&self) -> Vec<u32> {
        self.links.iter().map(|l| l.id).collect()
    }
    pub fn verify_dump(&self, bytes: &[u8]) -> Result<()> {
        let current = self
            .plan
            .ready_from_dump(bytes)?
            .ok_or_else(|| invalid("Capture links are no longer active"))?;
        if current.links != self.links {
            return Err(invalid("Capture links were replaced"));
        }
        Ok(())
    }
}
