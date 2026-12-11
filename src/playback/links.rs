//! Native playback route proofs. Numeric IDs alone never establish an endpoint.
//!
//! The transport must withhold application PCM until `ready_from_dump` returns
//! a proof, then invalidate it when `verify_dump` fails. These pure checks do not
//! create links or start audio themselves.
use super::target::OutputTarget;
use crate::error::{Error, Result};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn invalid(message: &str) -> Error {
    Error::Unavailable(message.into())
}
pub(crate) fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let s = value.as_str()?;
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    })
}
pub(crate) fn id(value: &Value) -> Option<u32> {
    number(value)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n != u32::MAX)
}
pub(crate) fn props(row: &Value) -> &Value {
    &row["info"]["props"]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) id: u32,
    pub(crate) serial: u64,
}
pub(crate) fn identity(row: &Value) -> Result<Identity> {
    let object = Identity {
        id: id(&row["id"]).ok_or_else(|| invalid("Native audio object ID is invalid"))?,
        serial: number(&props(row)["object.serial"])
            .filter(|&n| n > 0)
            .ok_or_else(|| invalid("Native audio object serial is invalid"))?,
    };
    if id(&props(row)["object.id"]) != Some(object.id) {
        return Err(invalid("Native audio object IDs disagree"));
    }
    Ok(object)
}
pub(crate) fn kind(row: &Value, suffix: &str) -> bool {
    row["type"]
        .as_str()
        .is_some_and(|s| s.strip_prefix("PipeWire:Interface:") == Some(suffix))
}
pub(crate) struct Graph {
    pub(crate) rows: HashMap<u32, Value>,
}
impl Graph {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 1024 * 1024 {
            return Err(invalid("Native audio graph exceeds its size limit"));
        }
        let rows: Vec<Value> = serde_json::from_slice(bytes)?;
        if rows.len() > 4096 {
            return Err(invalid("Native audio graph has too many objects"));
        }
        let mut objects = HashMap::new();
        let mut serials = HashSet::new();
        for row in rows {
            let object_id = id(&row["id"])
                .ok_or_else(|| invalid("Native audio graph has an invalid global ID"))?;
            if ["Node", "Port", "Link", "Client"]
                .iter()
                .any(|k| kind(&row, k))
                && !serials.insert(identity(&row)?.serial)
            {
                return Err(invalid("Native audio object serial is ambiguous"));
            }
            if objects.insert(object_id, row).is_some() {
                return Err(invalid("Native audio global ID is ambiguous"));
            }
        }
        Ok(Self { rows: objects })
    }
    pub(crate) fn named_node(&self, name: &str, class: &str) -> Result<&Value> {
        let mut matches = self
            .rows
            .values()
            .filter(|row| kind(row, "Node") && props(row)["node.name"].as_str() == Some(name));
        let row = matches
            .next()
            .ok_or_else(|| invalid("Pinned audio node is missing"))?;
        if matches.next().is_some() || props(row)["media.class"].as_str() != Some(class) {
            return Err(invalid(
                "Pinned audio node is ambiguous or has a different class",
            ));
        }
        Ok(row)
    }
    fn stereo_ports(
        &self,
        node: Identity,
        output: bool,
        layout: crate::audio_layout::ChannelLayout,
    ) -> Result<[Identity; 2]> {
        layout.require_stereo()?;
        let mut channels = [None; 2];
        for row in self
            .rows
            .values()
            .filter(|row| kind(row, "Port") && id(&props(row)["node.id"]) == Some(node.id))
        {
            let direction = props(row)["port.direction"].as_str();
            if direction != Some(if output { "out" } else { "in" }) {
                continue;
            }
            if row["info"]["direction"].as_str() != Some(if output { "output" } else { "input" }) {
                return Err(invalid("Native audio port directions disagree"));
            }
            let channel = props(row)["audio.channel"]
                .as_str()
                .and_then(|label| {
                    layout
                        .channels()
                        .iter()
                        .position(|expected| *expected == label)
                })
                .ok_or_else(|| invalid("Playback route has an unexpected channel"))?;
            if channels[channel].replace(identity(row)?).is_some() {
                return Err(invalid("Native audio channel is ambiguous"));
            }
        }
        let [Some(left), Some(right)] = channels else {
            return Err(invalid("Native audio stereo ports are not available"));
        };
        Ok([left, right])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutePlan {
    target: OutputTarget,
    name: String,
    pid: u32,
    source: Identity,
    sink: Identity,
    client: Identity,
    outputs: [Identity; 2],
    inputs: [Identity; 2],
}
impl RoutePlan {
    pub fn from_dump(bytes: &[u8], target: &OutputTarget, name: &str, pid: u32) -> Result<Self> {
        Self::from_graph(&Graph::parse(bytes)?, target, name, pid)
    }
    fn from_graph(graph: &Graph, target: &OutputTarget, name: &str, pid: u32) -> Result<Self> {
        if pid == 0 || name.is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
            return Err(invalid("Playback stream name or owning PID is invalid"));
        }
        let source = graph.named_node(name, "Stream/Output/Audio")?;
        let client_id = id(&props(source)["client.id"])
            .ok_or_else(|| invalid("Playback stream has no native client"))?;
        let client = graph
            .rows
            .get(&client_id)
            .filter(|row| kind(row, "Client"))
            .ok_or_else(|| invalid("Playback stream client is missing"))?;
        if number(&props(client)["pipewire.sec.pid"]) != Some(u64::from(pid)) {
            return Err(invalid("Playback stream does not belong to its child"));
        }
        let sink = identity(graph.named_node(&target.name, "Audio/Sink")?)?;
        if sink.serial != target.serial {
            return Err(invalid("Selected audio output was replaced"));
        }
        let source = identity(source)?;
        Ok(Self {
            target: target.clone(),
            name: name.into(),
            pid,
            source,
            sink,
            client: identity(client)?,
            outputs: graph.stereo_ports(source, true, target.layout)?,
            inputs: graph.stereo_ports(sink, false, target.layout)?,
        })
    }
    /// Ordered by the selected physical layout. IDs are requests, never readiness evidence.
    pub fn port_pairs(&self) -> [(u32, u32); 2] {
        [
            (self.outputs[0].id, self.inputs[0].id),
            (self.outputs[1].id, self.inputs[1].id),
        ]
    }
    pub fn ready_from_dump(&self, bytes: &[u8]) -> Result<Option<ReadyRoute>> {
        self.ready(&Graph::parse(bytes)?)
    }
    pub fn require_unlinked(&self, bytes: &[u8]) -> Result<()> {
        let graph = Graph::parse(bytes)?;
        if Self::from_graph(&graph, &self.target, &self.name, self.pid)? != *self {
            return Err(invalid(
                "Pinned audio node, client or channel ports changed",
            ));
        }
        if self.outgoing(&graph).next().is_some() {
            return Err(invalid("Staged playback was linked before activation"));
        }
        Ok(())
    }

    fn outgoing<'a>(&'a self, graph: &'a Graph) -> impl Iterator<Item = &'a Value> {
        graph.rows.values().filter(|row| {
            let info = &row["info"];
            kind(row, "Link")
                && (id(&info["output-node-id"]) == Some(self.source.id)
                    || self
                        .outputs
                        .iter()
                        .any(|port| Some(port.id) == id(&info["output-port-id"])))
        })
    }

    fn ready(&self, graph: &Graph) -> Result<Option<ReadyRoute>> {
        if Self::from_graph(graph, &self.target, &self.name, self.pid)? != *self {
            return Err(invalid(
                "Pinned audio node, client or channel ports changed",
            ));
        }
        let mut links = [None; 2];
        let mut active = true;
        for row in self.outgoing(graph) {
            let info = &row["info"];
            let output_port = id(&info["output-port-id"]);
            let channel = self
                .outputs
                .iter()
                .position(|port| Some(port.id) == output_port)
                .ok_or_else(|| invalid("Playback stream has an unexpected output link"))?;
            if id(&info["output-node-id"]) != Some(self.source.id)
                || id(&info["input-node-id"]) != Some(self.sink.id)
                || id(&info["input-port-id"]) != Some(self.inputs[channel].id)
                || links[channel].replace(identity(row)?).is_some()
            {
                return Err(invalid("Playback link endpoints changed or are ambiguous"));
            }
            match info["state"].as_str() {
                Some("active") => {}
                Some("init" | "negotiating" | "allocating" | "paused") => active = false,
                _ => return Err(invalid("Playback link failed or has an invalid state")),
            }
        }
        match links {
            [Some(left), Some(right)] if active => Ok(Some(ReadyRoute {
                plan: self.clone(),
                links: [left, right],
            })),
            _ => Ok(None),
        }
    }
}
#[derive(Clone, Debug)]
pub struct ReadyRoute {
    plan: RoutePlan,
    links: [Identity; 2],
}
impl ReadyRoute {
    /// Ordered FL then FR; the native owner must match these to its own proxies.
    pub fn link_ids(&self) -> [u32; 2] {
        [self.links[0].id, self.links[1].id]
    }
    pub fn verify_dump(&self, bytes: &[u8]) -> Result<()> {
        let current = self
            .plan
            .ready_from_dump(bytes)?
            .ok_or_else(|| invalid("Playback links are no longer active"))?;
        if current.links != self.links {
            return Err(invalid("Playback links were replaced"));
        }
        Ok(())
    }
}
