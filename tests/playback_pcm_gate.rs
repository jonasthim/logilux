use logilux::playback::{links::RoutePlan, pcm::PcmGate, target::OutputTarget};
use serde_json::{Value, json};
use std::io::{self, Read};

fn row(id: u32, kind: &str, serial: u64, properties: Value) -> Value {
    let mut props = properties.as_object().unwrap().clone();
    props.insert("object.id".into(), json!(id));
    props.insert("object.serial".into(), json!(serial));
    json!({"id":id,"type":format!("PipeWire:Interface:{kind}"),"info":{"props":props}})
}
fn graph(active: bool) -> Vec<u8> {
    let mut rows = vec![
        row(10, "Client", 20, json!({"pipewire.sec.pid":123})),
        row(
            11,
            "Node",
            21,
            json!({"node.name":"stream","media.class":"Stream/Output/Audio","client.id":10}),
        ),
        row(
            12,
            "Node",
            22,
            json!({"node.name":"sink","media.class":"Audio/Sink"}),
        ),
    ];
    for (id, node, channel, output) in [
        (13, 11, "FL", true),
        (14, 11, "FR", true),
        (15, 12, "FL", false),
        (16, 12, "FR", false),
    ] {
        let mut p = row(
            id,
            "Port",
            id as u64 + 20,
            json!({"node.id":node,"port.direction":if output {"out"} else {"in"},"audio.channel":channel}),
        );
        p["info"]["direction"] = json!(if output { "output" } else { "input" });
        rows.push(p);
    }
    if active {
        for (id, output, input) in [(17, 13, 15), (18, 14, 16)] {
            let mut link = row(id, "Link", id as u64 + 20, json!({}));
            link["info"].as_object_mut().unwrap().extend([
                ("output-node-id".into(), json!(11)),
                ("input-node-id".into(), json!(12)),
                ("output-port-id".into(), json!(output)),
                ("input-port-id".into(), json!(input)),
                ("state".into(), json!("active")),
            ]);
            rows.push(link);
        }
    }
    serde_json::to_vec(&rows).unwrap()
}
fn waiting_gate() -> PcmGate {
    PcmGate::new(
        RoutePlan::from_dump(
            &graph(false),
            &OutputTarget {
                name: "sink".into(),
                index: 22,
                serial: 22,
                layout: logilux::audio_layout::ChannelLayout::Stereo,
            },
            "stream",
            123,
        )
        .unwrap(),
    )
}
struct Counted {
    data: io::Cursor<Vec<u8>>,
    calls: usize,
    limit: usize,
}
impl Counted {
    fn new(data: Vec<u8>) -> Self {
        Self {
            data: io::Cursor::new(data),
            calls: 0,
            limit: usize::MAX,
        }
    }
}
impl Read for Counted {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.calls += 1;
        let size = out.len().min(self.limit);
        self.data.read(&mut out[..size])
    }
}
#[test]
fn waiting_does_not_consume_application_pcm_and_ready_preserves_exact_bits() {
    let mut gate = waiting_gate();
    let bytes: Vec<_> = [-0f32, 2., -3., 0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    let mut input = Counted::new(bytes.clone());
    let mut output = [0x55; 16];
    let report = gate.render(&mut input, &mut output).unwrap();
    assert_eq!(report.input_frames, 0);
    assert!(!report.end);
    assert_eq!(input.calls, 0);
    assert_eq!(output, [0; 16]);
    gate.observe(&graph(true)).unwrap();
    assert!(gate.is_ready());
    let report = gate.render(&mut input, &mut output).unwrap();
    assert_eq!(report.input_frames, 2);
    assert_eq!(output.as_slice(), bytes);
    assert_eq!(input.calls, 1);
}
#[test]
fn invalidated_route_latches_closed_even_if_the_graph_returns() {
    let mut gate = waiting_gate();
    gate.observe(&graph(true)).unwrap();
    let mut changed: Value = serde_json::from_slice(&graph(true)).unwrap();
    changed[3]["info"]["props"]["object.serial"] = json!(133);
    assert!(
        gate.observe(&serde_json::to_vec(&changed).unwrap())
            .is_err()
    );
    assert!(!gate.is_ready());
    assert!(gate.observe(&graph(true)).is_err());
    let mut input = Counted::new(vec![0; 16]);
    let mut output = [0x55; 16];
    assert!(gate.render(&mut input, &mut output).is_err());
    assert_eq!(input.calls, 0);
    assert_eq!(output, [0; 16]);
}
#[test]
fn short_reads_preserve_partial_stereo_frames_and_reject_truncated_eof() {
    let bytes: Vec<_> = [0.1f32, 0.2, 0.3, 0.4]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    let mut input = Counted::new(bytes.clone());
    input.limit = 7;
    let mut gate = waiting_gate();
    gate.observe(&graph(true)).unwrap();
    let mut captured = vec![];
    for _ in 0..3 {
        let mut out = [0x55; 16];
        let report = gate.render(&mut input, &mut out).unwrap();
        captured.extend_from_slice(&out[..report.input_frames * 8]);
        assert!(out[report.input_frames * 8..].iter().all(|&b| b == 0));
    }
    assert_eq!(captured, bytes);
    assert!(gate.render(&mut input, &mut [0; 16]).unwrap().end);
    let mut gate = waiting_gate();
    gate.observe(&graph(true)).unwrap();
    let mut input = Counted::new(vec![0; 7]);
    assert_eq!(
        gate.render(&mut input, &mut [0; 8]).unwrap().input_frames,
        0
    );
    assert!(gate.render(&mut input, &mut [0; 8]).is_err());
    assert!(!gate.is_ready());
}
#[test]
fn nonfinite_block_is_rejected_without_leaking_a_finite_prefix() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut gate = waiting_gate();
        gate.observe(&graph(true)).unwrap();
        let bytes = [0.1f32, 0.2, value, 0.4]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let mut input = Counted::new(bytes);
        let mut out = [0x55; 16];
        assert!(gate.render(&mut input, &mut out).is_err());
        assert_eq!(out, [0; 16]);
        assert!(!gate.is_ready());
    }
}
struct Blocked(io::ErrorKind);
impl Read for Blocked {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::from(self.0))
    }
}

#[test]
fn real_nonblocking_pipe_preserves_partial_frames_and_reports_eof() {
    use std::{fs::File, io::Write, os::fd::FromRawFd};
    let mut descriptors = [-1; 2];
    assert_eq!(
        unsafe { libc::pipe2(descriptors.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) },
        0
    );
    // Both descriptors are new, exclusively owned and closed by File Drop.
    let mut input = unsafe { File::from_raw_fd(descriptors[0]) };
    let mut writer = unsafe { File::from_raw_fd(descriptors[1]) };
    let mut gate = waiting_gate();
    gate.observe(&graph(true)).unwrap();
    let mut output = [0x55; 8];
    assert_eq!(
        gate.render(&mut input, &mut output).unwrap().input_frames,
        0
    );
    assert_eq!(output, [0; 8]);
    let frame: Vec<_> = [-0f32, 2.].into_iter().flat_map(f32::to_le_bytes).collect();
    writer.write_all(&frame[..7]).unwrap();
    assert_eq!(
        gate.render(&mut input, &mut output).unwrap().input_frames,
        0
    );
    writer.write_all(&frame[7..]).unwrap();
    assert_eq!(
        gate.render(&mut input, &mut output).unwrap().input_frames,
        1
    );
    assert_eq!(output.as_slice(), frame);
    drop(writer);
    assert!(gate.render(&mut input, &mut output).unwrap().end);
    assert!(!gate.is_ready());
    assert_eq!(output, [0; 8]);
}

#[test]
fn hard_read_failure_permanently_closes_the_gate() {
    let mut gate = waiting_gate();
    gate.observe(&graph(true)).unwrap();
    let mut output = [0x55; 8];
    assert!(
        gate.render(&mut Blocked(io::ErrorKind::BrokenPipe), &mut output)
            .is_err()
    );
    assert_eq!(output, [0; 8]);
    assert!(!gate.is_ready());
    assert!(gate.observe(&graph(true)).is_err());
    let mut input = Counted::new(vec![0; 8]);
    assert!(gate.render(&mut input, &mut output).is_err());
    assert_eq!(input.calls, 0);
}
#[test]
fn transient_io_emits_silence_without_blocking_and_bad_buffers_never_read() {
    let mut gate = waiting_gate();
    gate.observe(&graph(true)).unwrap();
    for kind in [io::ErrorKind::WouldBlock, io::ErrorKind::Interrupted] {
        let mut out = [0x55; 16];
        let report = gate.render(&mut Blocked(kind), &mut out).unwrap();
        assert_eq!(report.input_frames, 0);
        assert_eq!(out, [0; 16]);
        assert!(gate.is_ready());
    }
    let mut input = Counted::new(vec![0; 16]);
    assert!(gate.render(&mut input, &mut [0; 7]).is_err());
    assert!(
        gate.render(&mut input, &mut vec![0; 64 * 1024 + 8])
            .is_err()
    );
    assert_eq!(input.calls, 0);
}
