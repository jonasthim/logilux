//! Identity and bounded PCM admission for an owned native virtual microphone.
//! Recorder links belong to their clients and are deliberately not adopted.
use crate::{
    error::{Error, Result},
    playback::links::{Graph, Identity, id, identity, kind, number, props},
};
use std::{
    collections::VecDeque,
    io::{self, Read},
};

fn invalid(message: &str) -> Error {
    Error::Unavailable(message.into())
}
pub fn valid_name(name: &str) -> bool {
    name.strip_prefix("logilux_microphone_")
        .is_some_and(|suffix| suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceProof {
    name: String,
    pid: u32,
    node: Identity,
    client: Identity,
    port: Identity,
}
impl SourceProof {
    pub fn from_dump(bytes: &[u8], name: &str, pid: u32) -> Result<Self> {
        if !valid_name(name) || pid == 0 {
            return Err(invalid("Virtual microphone identity is invalid"));
        }
        let graph = Graph::parse(bytes)?;
        let node = graph.named_node(name, "Audio/Source")?;
        let client = id(&props(node)["client.id"])
            .and_then(|id| graph.rows.get(&id))
            .filter(|r| kind(r, "Client"))
            .ok_or_else(|| invalid("Virtual microphone client is absent"))?;
        if number(&props(client)["pipewire.sec.pid"]) != Some(u64::from(pid)) {
            return Err(invalid("Virtual microphone does not belong to its helper"));
        }
        let node = identity(node)?;
        let mut port = None;
        for row in graph
            .rows
            .values()
            .filter(|r| kind(r, "Port") && id(&props(r)["node.id"]) == Some(node.id))
        {
            if props(row)["port.direction"] != "out"
                || row["info"]["direction"] != "output"
                || props(row)["audio.channel"] != "MONO"
                || port.replace(identity(row)?).is_some()
            {
                return Err(invalid("Virtual microphone ports are ambiguous or changed"));
            }
        }
        Ok(Self {
            name: name.into(),
            pid,
            node,
            client: identity(client)?,
            port: port.ok_or_else(|| invalid("Virtual microphone output is not available"))?,
        })
    }
    pub fn verify(&self, bytes: &[u8]) -> Result<()> {
        if Self::from_dump(bytes, &self.name, self.pid)? != *self {
            return Err(invalid(
                "Virtual microphone node, client or port was replaced",
            ));
        }
        Ok(())
    }
}
// Cover a short producer scheduling delay without changing the existing queue bound.
const LIVE_RESERVE_BYTES: usize = 512 * size_of::<f32>();

pub struct SourceGate {
    proof: SourceProof,
    failure: Option<String>,
    ended: bool,
    buffer: Vec<u8>,
    tail: usize,
    queued: VecDeque<u8>,
    window_bytes: usize,
    live: bool,
    primed: bool,
}
impl SourceGate {
    pub fn new(proof: SourceProof) -> Self {
        Self {
            proof,
            failure: None,
            ended: false,
            buffer: vec![0; 65536],
            tail: 0,
            queued: VecDeque::with_capacity(3840),
            window_bytes: 3840,
            live: false,
            primed: false,
        }
    }
    fn latch(&mut self, error: Error) -> Error {
        self.failure = Some(error.to_string());
        self.tail = 0;
        self.queued.clear();
        error
    }
    fn check(&self) -> Result<()> {
        if let Some(message) = &self.failure {
            Err(invalid(message))
        } else {
            Ok(())
        }
    }
    pub fn observe(&mut self, bytes: &[u8]) -> Result<()> {
        self.check()?;
        self.proof.verify(bytes).map_err(|error| self.latch(error))
    }
    /// Keep a complete live quantum plus scheduling headroom. Idle/paused
    /// admission retains only20ms; every live window remains bounded by64KiB.
    pub fn recording_quantum(&mut self, frames: Option<usize>) -> Result<()> {
        self.check()?;
        let window = match frames {
            None => 3840,
            Some(frames) if (1..=16384).contains(&frames) => (frames * 8).clamp(3840, 65536),
            Some(_) => return Err(self.latch(invalid("Virtual microphone quantum exceeds limits"))),
        };
        self.queued
            .drain(..self.queued.len().saturating_sub(window));
        self.window_bytes = window;
        let live = frames.is_some();
        // Changing demand within a live stream can still be served from the
        // existing reserve. Render checks each request against queued PCM.
        if self.live != live {
            self.live = live;
            self.primed = false;
        }
        Ok(())
    }
    /// One nonblocking read of at most 64 KiB, retaining at most three partial
    /// bytes. Idle/paused queues hold20ms; live queues fit the observed quantum.
    /// A virtual microphone has no historical recording to replay on attachment.
    pub fn ingest(&mut self, input: &mut impl Read) -> Result<bool> {
        self.check()?;
        if self.ended {
            return Ok(true);
        }
        let available = self.buffer.len() - self.tail;
        let count = match input.read(&mut self.buffer[self.tail..]) {
            Ok(n) if n <= available => n,
            Ok(_) => {
                return Err(self.latch(invalid(
                    "Virtual microphone reader returned an invalid size",
                )));
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                return Ok(false);
            }
            Err(e) => return Err(self.latch(e.into())),
        };
        if count == 0 {
            if self.tail != 0 {
                return Err(self.latch(invalid("Virtual microphone PCM ended within a sample")));
            }
            self.ended = true;
            return Ok(true);
        }
        let total = self.tail + count;
        let complete = total / 4 * 4;
        if self.buffer[..complete]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&v| !f32::from_le_bytes(v).is_finite())
        {
            return Err(self.latch(invalid(
                "Virtual microphone PCM contains a nonfinite sample",
            )));
        }
        let start = complete.saturating_sub(self.window_bytes);
        let retained = complete - start;
        let excess = (self.queued.len() + retained).saturating_sub(self.window_bytes);
        self.queued.drain(..excess);
        self.queued.extend(&self.buffer[start..complete]);
        self.buffer.copy_within(complete..total, 0);
        self.tail = total - complete;
        Ok(false)
    }
    /// Render without reading the producer or blocking the PipeWire callback.
    /// Only complete finite samples enter the bounded queue. During live
    /// underruns, emit silence and retain input until the reserve is rebuilt.
    pub fn render(&mut self, output: &mut [u8]) -> Result<bool> {
        output.fill(0);
        self.check()?;
        if output.len() > 65536 || !output.len().is_multiple_of(4) {
            return Err(self.latch(invalid("Virtual microphone PCM buffer is invalid")));
        }
        if self.ended && self.queued.is_empty() {
            return Ok(true);
        }
        if self.live && !self.ended && !output.is_empty() {
            let demand = output.len();
            let needed = if self.primed {
                demand
            } else {
                (demand + LIVE_RESERVE_BYTES)
                    .min(self.window_bytes)
                    .max(demand)
            };
            self.primed = self.queued.len() >= needed;
            if !self.primed {
                return Ok(false);
            }
        }
        let count = output.len().min(self.queued.len());
        for (byte, value) in output.iter_mut().zip(self.queued.drain(..count)) {
            *byte = value;
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    const NAME: &str = "logilux_microphone_0123456789abcdef0123456789abcdef";
    fn rows() -> Vec<Value> {
        vec![
            json!({"id":10,"type":"PipeWire:Interface:Node","info":{"props":{"object.id":10,"object.serial":100,"node.name":NAME,"media.class":"Audio/Source","client.id":20}}}),
            json!({"id":20,"type":"PipeWire:Interface:Client","info":{"props":{"object.id":20,"object.serial":200,"pipewire.sec.pid":321,"application.process.id":321}}}),
            json!({"id":30,"type":"PipeWire:Interface:Port","info":{"direction":"output","props":{"object.id":30,"object.serial":300,"node.id":10,"port.direction":"out","audio.channel":"MONO"}}}),
        ]
    }
    fn bytes(rows: &[Value]) -> Vec<u8> {
        serde_json::to_vec(rows).unwrap()
    }
    fn gate() -> SourceGate {
        SourceGate::new(SourceProof::from_dump(&bytes(&rows()), NAME, 321).unwrap())
    }
    #[test]
    fn source_requires_native_owner_and_pins_every_identity() {
        let rows = rows();
        let proof = SourceProof::from_dump(&bytes(&rows), NAME, 321).unwrap();
        assert!(SourceProof::from_dump(&bytes(&rows), NAME, 123).is_err());
        for object in 0..3 {
            let mut changed = rows.clone();
            changed[object]["info"]["props"]["object.serial"] = json!(999);
            assert!(proof.verify(&bytes(&changed)).is_err());
        }
        for (object, key, value) in [
            (0, "media.class", json!("Stream/Output/Audio")),
            (0, "client.id", json!(21)),
            (1, "pipewire.sec.pid", json!(999)),
            (2, "audio.channel", json!("FL")),
            (2, "port.direction", json!("in")),
        ] {
            let mut changed = rows.clone();
            changed[object]["info"]["props"][key] = value;
            assert!(proof.verify(&bytes(&changed)).is_err(), "{key}");
        }
        let mut duplicate = rows.clone();
        duplicate.push(rows[2].clone());
        assert!(proof.verify(&bytes(&duplicate)).is_err());
    }
    #[test]
    fn recorders_can_attach_without_becoming_owned_routes() {
        let mut rows = rows();
        let proof = SourceProof::from_dump(&bytes(&rows), NAME, 321).unwrap();
        rows.push(json!({"id":40,"type":"PipeWire:Interface:Link","info":{"props":{"object.id":40,"object.serial":400},"output-node-id":10,"output-port-id":30,"input-node-id":50,"input-port-id":60,"state":"active"}}));
        proof.verify(&bytes(&rows)).unwrap();
        rows.pop();
        proof.verify(&bytes(&rows)).unwrap();
    }
    struct Reader {
        bytes: std::io::Cursor<Vec<u8>>,
        limit: usize,
        calls: usize,
    }
    impl Read for Reader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            self.calls += 1;
            let count = out.len().min(self.limit);
            self.bytes.read(&mut out[..count])
        }
    }
    #[test]
    fn mono_words_keep_their_bits_with_at_most_one_read_per_render() {
        let expected = [0x80000000u32, 1, 0x40000000, 0xbf800000];
        let data: Vec<_> = expected.into_iter().flat_map(u32::to_le_bytes).collect();
        let mut reader = Reader {
            bytes: std::io::Cursor::new(data.clone()),
            limit: 3,
            calls: 0,
        };
        let mut gate = gate();
        let mut actual = Vec::new();
        // Every third 3-byte read completes either one sample or none.
        for complete in [0, 4, 4, 4, 0, 4] {
            let before = reader.calls;
            let mut out = [0u8; 8];
            assert!(!gate.ingest(&mut reader).unwrap());
            assert!(!gate.render(&mut out).unwrap());
            assert_eq!(reader.calls, before + 1);
            actual.extend_from_slice(&out[..complete]);
            assert!(out[complete..].iter().all(|&b| b == 0));
        }
        assert_eq!(actual, data);
        let mut out = [255; 4];
        assert!(gate.ingest(&mut reader).unwrap());
        assert!(gate.render(&mut out).unwrap());
        assert_eq!(out, [0; 4]);
        let before = reader.calls;
        assert!(gate.ingest(&mut reader).unwrap());
        assert!(gate.render(&mut out).unwrap());
        assert_eq!(reader.calls, before);
    }
    #[test]
    fn invalidation_and_bad_pcm_latch_before_any_further_input() {
        let mut gate = gate();
        let mut changed = rows();
        changed[2]["info"]["props"]["object.serial"] = json!(999);
        assert!(gate.observe(&bytes(&changed)).is_err());
        let mut reader = Reader {
            bytes: std::io::Cursor::new(vec![0; 4]),
            limit: 4,
            calls: 0,
        };
        assert!(gate.ingest(&mut reader).is_err());
        assert!(gate.render(&mut [0; 4]).is_err());
        assert_eq!(reader.calls, 0);
        for data in [
            vec![0, 0, 0],
            f32::NAN.to_le_bytes().to_vec(),
            f32::INFINITY.to_le_bytes().to_vec(),
        ] {
            let mut gate = super::tests::gate();
            let mut input = data.as_slice();
            let mut out = [0; 4];
            let first = gate.ingest(&mut input);
            assert!(first.is_err() || gate.ingest(&mut input).is_err());
            assert!(gate.observe(&bytes(&rows())).is_err());
            assert!(gate.ingest(&mut reader).is_err());
            assert!(gate.render(&mut out).is_err());
            assert_eq!(reader.calls, 0);
        }
    }
    #[test]
    fn mono_buffer_bound_and_identity_input_are_strict() {
        for name in [
            "",
            "logilux_microphone_",
            "ghub_linux_microphone_0123456789abcdef0123456789abcdef",
            "logilux_microphone_0123456789abcdef0123456789abcdeg",
        ] {
            assert!(SourceProof::from_dump(&bytes(&rows()), name, 321).is_err());
        }
        for length in [1, 3, 65540] {
            let mut gate = gate();
            let mut reader = Reader {
                bytes: std::io::Cursor::new(vec![0; 65540]),
                limit: 65540,
                calls: 0,
            };
            assert!(gate.render(&mut vec![0; length]).is_err());
            assert!(gate.ingest(&mut reader).is_err());
            assert_eq!(reader.calls, 0);
        }
        let mut gate = gate();
        let mut input = &vec![0; 65536][..];
        assert!(!gate.ingest(&mut input).unwrap());
        assert!(!gate.render(&mut vec![0; 65536]).unwrap());
        assert!(input.is_empty());
    }
    #[test]
    fn idle_or_paused_clients_keep_only_the_latest_twenty_milliseconds() {
        let mut gate = gate();
        let pcm: Vec<_> = (0..976).flat_map(|i| (i as f32).to_le_bytes()).collect();
        assert!(!gate.ingest(&mut pcm.as_slice()).unwrap());
        let mut output = vec![255; 65536];
        assert!(!gate.render(&mut output).unwrap());
        assert_eq!(&output[..4], &16f32.to_le_bytes());
        assert_eq!(&output[3836..3840], &975f32.to_le_bytes());
        assert!(output[3840..].iter().all(|&b| b == 0));
        let mut silence = [255; 4];
        assert!(!gate.render(&mut silence).unwrap());
        assert_eq!(silence, [0; 4]);
    }
    #[test]
    fn live_quanta_keep_complete_pcm_and_return_to_bounded_idle() {
        let mut gate = gate();
        gate.recording_quantum(Some(1024)).unwrap();
        let pcm: Vec<_> = (1..=2048).flat_map(|i| (i as f32).to_le_bytes()).collect();
        gate.ingest(&mut pcm.as_slice()).unwrap();
        let mut output = vec![0; 8192];
        gate.render(&mut output).unwrap();
        assert_eq!(output, pcm);
        gate.ingest(&mut pcm.as_slice()).unwrap();
        gate.recording_quantum(None).unwrap();
        gate.render(&mut output).unwrap();
        assert_eq!(&output[..4], &1089f32.to_le_bytes());
        assert_eq!(&output[3836..3840], &2048f32.to_le_bytes());
        assert!(output[3840..].iter().all(|&b| b == 0));
    }
    #[test]
    fn live_quanta_prime_a_small_reserve_and_absorb_a_delayed_producer_chunk() {
        let mut gate = gate();
        gate.recording_quantum(Some(1024)).unwrap();
        let pcm: Vec<_> = (1..=3584).flat_map(|i| (i as f32).to_le_bytes()).collect();
        let mut output = [0; 4096];
        gate.ingest(&mut &pcm[..4096]).unwrap();
        gate.render(&mut output).unwrap();
        assert!(
            output.iter().all(|&byte| byte == 0),
            "preserve input while the reserve fills"
        );
        gate.ingest(&mut &pcm[4096..6144]).unwrap();
        gate.render(&mut output).unwrap();
        assert_eq!(output, pcm[..4096]);
        // The producer delivered 512 fewer frames than the current clock request.
        gate.ingest(&mut &pcm[6144..8192]).unwrap();
        gate.render(&mut output).unwrap();
        assert_eq!(output, pcm[4096..8192], "reserve absorbs one short write");
        // A larger real underrun returns to priming without consuming partial input.
        gate.ingest(&mut &pcm[8192..9216]).unwrap();
        gate.render(&mut output).unwrap();
        assert_eq!(output, [0; 4096]);
        gate.ingest(&mut &pcm[9216..]).unwrap();
        gate.render(&mut output).unwrap();
        assert_eq!(output, pcm[8192..12288]);
    }

    #[test]
    fn live_quantum_variation_keeps_queued_audio_in_order() {
        let mut gate = gate();
        gate.recording_quantum(Some(256)).unwrap();
        let pcm: Vec<_> = (1..=768).flat_map(|i| (i as f32).to_le_bytes()).collect();
        gate.ingest(&mut pcm.as_slice()).unwrap();

        let mut offset = 0;
        for frames in [256, 257, 255] {
            gate.recording_quantum(Some(frames)).unwrap();
            let mut output = vec![0; frames * 4];
            gate.render(&mut output).unwrap();
            let end = offset + output.len();
            assert!(
                output == pcm[offset..end],
                "lost PCM when demand became {frames} frames"
            );
            offset = end;
        }
    }

    #[test]
    fn ending_live_input_drains_short_final_pcm_even_before_priming() {
        let mut gate = gate();
        gate.recording_quantum(Some(1024)).unwrap();
        let pcm = 0.125f32.to_le_bytes();
        let mut input = pcm.as_slice();
        assert!(!gate.ingest(&mut input).unwrap());
        assert!(gate.ingest(&mut input).unwrap());
        let mut output = [0; 4096];
        assert!(!gate.render(&mut output).unwrap());
        assert_eq!(&output[..4], &pcm);
        assert!(output[4..].iter().all(|&b| b == 0));
        assert!(gate.render(&mut output).unwrap());
    }

    #[test]
    fn maximum_live_window_stays_within_the_pcm_bound_and_cannot_reopen_failure() {
        let mut gate = gate();
        gate.recording_quantum(Some(16384)).unwrap();
        let pcm: Vec<_> = (1..=16384).flat_map(|i| (i as f32).to_le_bytes()).collect();
        gate.ingest(&mut pcm.as_slice()).unwrap();
        let mut output = vec![0; 65536];
        gate.render(&mut output).unwrap();
        assert_eq!(output, pcm);
        assert!(gate.recording_quantum(Some(16385)).is_err());
        assert!(gate.recording_quantum(None).is_err());
        assert!(gate.render(&mut output).is_err());
    }
}
