//! Capture shapes observed on private PipeWire sources and monitor ports.
use logilux::capture::{CapturePlan, SourceTarget};
use serde_json::{Value, json};
fn inventory(monitor: bool, stereo: bool) -> Vec<u8> {
    serde_json::to_vec(&json!([{"index":45,"name":if monitor {"input.monitor"}else{"input"},"channel_map":if stereo {"front-left,front-right"}else{"mono"},"monitor_source":if monitor{"input"}else{""},"properties":{"node.name":"input","object.serial":"55","media.class":if monitor{"Audio/Sink"}else{"Audio/Source"}}}])).unwrap()
}
fn target(monitor: bool, stereo: bool) -> SourceTarget {
    SourceTarget::from_pactl(
        &inventory(monitor, stereo),
        if monitor { "input.monitor" } else { "input" },
    )
    .unwrap()
}
fn object(id: u32, kind: &str, serial: u64, props: Value) -> Value {
    let mut props = props.as_object().unwrap().clone();
    props.insert("object.id".into(), json!(id));
    props.insert("object.serial".into(), json!(serial));
    json!({"id":id,"type":format!("PipeWire:Interface:{kind}"),"info":{"props":props}})
}
fn graph(monitor: bool, stereo: bool) -> Vec<Value> {
    let mut rows = vec![
        object(
            39,
            "Client",
            53,
            json!({"pipewire.sec.pid":123,"application.process.id":"999"}),
        ),
        object(
            48,
            "Node",
            55,
            json!({"node.name":"input","media.class":if monitor{"Audio/Sink"}else{"Audio/Source"}}),
        ),
        object(
            57,
            "Node",
            69,
            json!({"node.name":"owned-capture","media.class":"Stream/Input/Audio","client.id":39}),
        ),
    ];
    let channels = if stereo {
        vec!["FL", "FR"]
    } else {
        vec!["MONO"]
    };
    for (i, c) in channels.into_iter().enumerate() {
        for (id, serial, node, dir) in [
            (50 + i as u32, 60 + i as u64, 48, "out"),
            (58 + i as u32, 70 + i as u64, 57, "in"),
        ] {
            let mut row = object(
                id,
                "Port",
                serial,
                json!({"node.id":node,"port.direction":dir,"audio.channel":c,"port.monitor":monitor&&dir=="out"}),
            );
            row["info"]["direction"] = json!(if dir == "out" { "output" } else { "input" });
            rows.push(row);
        }
    }
    rows
}
fn link(id: u32, serial: u64, out: u32, input: u32) -> Value {
    let mut row = object(id, "Link", serial, json!({}));
    row["info"].as_object_mut().unwrap().extend([
        ("output-node-id".into(), json!(48)),
        ("output-port-id".into(), json!(out)),
        ("input-node-id".into(), json!(57)),
        ("input-port-id".into(), json!(input)),
        ("state".into(), json!("active")),
    ]);
    row
}
fn bytes(v: &[Value]) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}
#[test]
fn mono_stereo_and_monitor_capture_require_exact_incoming_channels() {
    for (monitor, stereo) in [(false, false), (false, true), (true, true)] {
        let mut rows = graph(monitor, stereo);
        let plan = CapturePlan::from_dump(
            &bytes(&rows),
            &target(monitor, stereo),
            "owned-capture",
            123,
        )
        .unwrap();
        assert_eq!(
            plan.port_pairs(),
            if stereo {
                vec![(50, 58), (51, 59)]
            } else {
                vec![(50, 58)]
            }
        );
        assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_none());
        rows.push(link(66, 80, 50, 58));
        if stereo {
            assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_none());
            rows.push(link(67, 81, 51, 59));
        }
        let ready = plan.ready_from_dump(&bytes(&rows)).unwrap().unwrap();
        ready.verify_dump(&bytes(&rows)).unwrap();
        assert_eq!(
            ready.link_ids(),
            if stereo { vec![66, 67] } else { vec![66] }
        );
    }
}
#[test]
fn auxiliary_capture_keeps_physical_labels_and_converts_to_existing_mono_pcm() {
    for (map, labels, stereo) in [
        ("aux0", vec!["AUX0"], false),
        ("aux0,aux1", vec!["AUX0", "AUX1"], true),
    ] {
        let mut sources: Value = serde_json::from_slice(&inventory(false, stereo)).unwrap();
        sources[0]["channel_map"] = json!(map);
        let selected = SourceTarget::from_pactl(&serde_json::to_vec(&sources).unwrap(), "input")
            .expect("valid auxiliary capture must be supported");
        assert_eq!(selected.layout.channels(), labels.as_slice());
        let mut rows = graph(false, stereo);
        for row in &mut rows {
            let props = &mut row["info"]["props"];
            let label = match props["audio.channel"].as_str() {
                Some("MONO" | "FL") => Some("AUX0"),
                Some("FR") => Some("AUX1"),
                _ => None,
            };
            if let Some(label) = label {
                props["audio.channel"] = json!(label);
            }
        }
        let plan = CapturePlan::from_dump(&bytes(&rows), &selected, "owned-capture", 123).unwrap();
        let mut gate = logilux::capture::CaptureGate::new(plan.clone());
        let pcm: Vec<u8> = if stereo {
            vec![0.25f32, 0.75]
        } else {
            vec![0.5]
        }
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
        let mut output = Vec::new();
        assert_eq!(gate.forward(&pcm, &mut output).unwrap(), 0);
        assert!(
            output.is_empty(),
            "no capture PCM before the incoming route proof"
        );
        rows.push(link(66, 80, 50, 58));
        if stereo {
            rows.push(link(67, 81, 51, 59));
        }
        gate.observe(&bytes(&rows)).unwrap();
        assert_eq!(gate.forward(&pcm, &mut output).unwrap(), 1);
        assert_eq!(output, 0.5f32.to_le_bytes());
        let ready = plan.ready_from_dump(&bytes(&rows)).unwrap().unwrap();
        rows.iter_mut().find(|r| r["id"] == 50).unwrap()["info"]["props"]["audio.channel"] =
            json!("MONO");
        assert!(
            ready.verify_dump(&bytes(&rows)).is_err(),
            "physical label changes invalidate readiness"
        );
    }
}
#[test]
fn capture_inventory_rejects_a_sample_channel_count_that_disagrees_with_its_map() {
    let mut rows: Value = serde_json::from_slice(&inventory(false, false)).unwrap();
    rows[0]["sample_specification"] = json!("float32le 2ch 48000Hz");
    assert!(SourceTarget::from_pactl(&serde_json::to_vec(&rows).unwrap(), "input").is_err());
}
#[test]
fn foreign_capture_links_do_not_make_the_selected_source_exclusive() {
    let mut rows = graph(false, false);
    let plan =
        CapturePlan::from_dump(&bytes(&rows), &target(false, false), "owned-capture", 123).unwrap();
    rows.push(link(66, 80, 50, 58));
    let mut shared = link(67, 81, 50, 100);
    shared["info"]["input-node-id"] = json!(99);
    rows.push(shared);
    assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_some());
    let mut unexpected = link(68, 82, 500, 58);
    unexpected["info"]["output-node-id"] = json!(501);
    rows.push(unexpected);
    assert!(plan.ready_from_dump(&bytes(&rows)).is_err());
}
#[test]
fn capture_proof_rejects_replaced_source_pid_ports_channels_and_links() {
    let mut rows = graph(false, true);
    let plan =
        CapturePlan::from_dump(&bytes(&rows), &target(false, true), "owned-capture", 123).unwrap();
    rows.extend([link(66, 80, 50, 58), link(67, 81, 51, 59)]);
    let ready = plan.ready_from_dump(&bytes(&rows)).unwrap().unwrap();
    for (id, key, value) in [
        (48, "object.serial", json!(500)),
        (39, "pipewire.sec.pid", json!(999)),
        (58, "object.serial", json!(700)),
        (50, "audio.channel", json!("FR")),
        (66, "object.serial", json!(800)),
    ] {
        let mut changed = rows.clone();
        changed.iter_mut().find(|r| r["id"] == id).unwrap()["info"]["props"][key] = value;
        assert!(
            ready.verify_dump(&bytes(&changed)).is_err(),
            "accepted {id}:{key}"
        );
    }
    let mut cross = rows.clone();
    cross.iter_mut().find(|r| r["id"] == 66).unwrap()["info"]["input-port-id"] = json!(59);
    assert!(plan.ready_from_dump(&bytes(&cross)).is_err());
}
#[test]
fn processed_ambiguous_malformed_and_unsupported_source_inventory_is_rejected() {
    for mutation in 0..7 {
        let mut rows: Value = serde_json::from_slice(&inventory(false, false)).unwrap();
        let selected = if mutation == 0 {
            "logilux_microphone_own"
        } else {
            "input"
        };
        match mutation {
            0 => rows[0]["name"] = json!(selected),
            1 => rows[0]["properties"]["object.serial"] = json!("0"),
            2 => rows[0]["channel_map"] = json!("front-left"),
            3 => {
                let row = rows[0].clone();
                rows.as_array_mut().unwrap().push(row);
            }
            4 => rows[0]["properties"]["media.class"] = json!("Audio/Sink"),
            5 => rows[0]["properties"]["node.name"] = json!("logilux_microphone_alias"),
            _ => rows[0]["properties"]["object.serial"] = json!("+55"),
        };
        assert!(
            SourceTarget::from_pactl(&serde_json::to_vec(&rows).unwrap(), selected).is_err(),
            "accepted mutation{mutation}"
        );
    }
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    limit: Option<usize>,
    blocked: bool,
    calls: usize,
}
impl std::io::Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.calls += 1;
        if self.blocked {
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        let n = bytes.len().min(self.limit.unwrap_or(bytes.len()));
        self.bytes.extend_from_slice(&bytes[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn capture_gate(stereo: bool) -> (logilux::capture::CaptureGate, Vec<Value>) {
    let mut rows = graph(false, stereo);
    let plan = CapturePlan::from_dump(&bytes(&rows), &target(false, stereo), "owned-capture", 123)
        .unwrap();
    rows.push(link(66, 80, 50, 58));
    if stereo {
        rows.push(link(67, 81, 51, 59));
    }
    let mut gate = logilux::capture::CaptureGate::new(plan);
    gate.observe(&bytes(&rows)).unwrap();
    (gate, rows)
}
#[test]
fn capture_admission_never_writes_before_ready_and_latches_source_invalidation() {
    let rows = graph(false, false);
    let plan =
        CapturePlan::from_dump(&bytes(&rows), &target(false, false), "owned-capture", 123).unwrap();
    let mut gate = logilux::capture::CaptureGate::new(plan);
    let mut output = Writer::default();
    let input: Vec<u8> = [
        0x80000000u32,
        1,
        f32::MAX.to_bits(),
        1.3f32.to_bits(),
        (-1.7f32).to_bits(),
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    gate.forward(&input, &mut output).unwrap();
    gate.observe(&bytes(&rows)).unwrap();
    gate.forward(&input, &mut output).unwrap();
    assert_eq!(output.calls, 0);
    let mut active = rows;
    active.push(link(66, 80, 50, 58));
    gate.observe(&bytes(&active)).unwrap();
    gate.forward(&input, &mut output).unwrap();
    assert_eq!(output.bytes, input);
    active.iter_mut().find(|r| r["id"] == 48).unwrap()["info"]["props"]["object.serial"] =
        json!(500);
    assert!(gate.observe(&bytes(&active)).is_err());
    assert!(gate.forward(&input, &mut output).is_err());
    assert_eq!(output.calls, 1);
}
#[test]
fn stereo_capture_downmix_is_normalized_finite_and_retains_mono_headroom() {
    let (mut gate, _) = capture_gate(true);
    let words = [
        0.8f32,
        -0.4,
        f32::MAX,
        f32::MAX,
        f32::from_bits(1),
        f32::from_bits(1),
        1.,
        -1.,
        -0.,
        -0.,
    ];
    let input: Vec<u8> = words.into_iter().flat_map(f32::to_le_bytes).collect();
    let mut output = Writer::default();
    gate.forward(&input, &mut output).unwrap();
    let expected: Vec<u8> = [0.2f32, f32::MAX, f32::from_bits(1), 0., -0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(output.bytes, expected);
    assert_eq!(output.calls, 1);
}
#[test]
fn capture_pending_pcm_handles_partial_nonblocking_writes_and_has_a_hard_bound() {
    let (mut gate, _) = capture_gate(false);
    let mut output = Writer {
        limit: Some(3),
        ..Default::default()
    };
    let first = [0x00, 0x00, 0x80, 0x3f];
    let second = [0x00, 0x00, 0x00, 0x40];
    gate.forward(&first, &mut output).unwrap();
    gate.forward(&second, &mut output).unwrap();
    gate.forward(&[], &mut output).unwrap();
    assert_eq!(output.bytes, [first, second].concat());
    assert_eq!(output.calls, 3);
    let (mut blocked, _) = capture_gate(false);
    let mut output = Writer {
        blocked: true,
        ..Default::default()
    };
    for _ in 0..4 {
        blocked.forward(&vec![0; 16384], &mut output).unwrap();
    }
    assert!(blocked.forward(&[0; 4], &mut output).is_err());
    assert_eq!(output.calls, 4);
    output.blocked = false;
    assert!(blocked.forward(&[], &mut output).is_err());
    assert!(output.bytes.is_empty());
}
#[test]
fn capture_malformed_or_nonfinite_pcm_cannot_escape_or_reopen_the_gate() {
    for input in [
        vec![0; 3],
        f32::NAN.to_le_bytes().to_vec(),
        f32::INFINITY.to_le_bytes().to_vec(),
        vec![0; 65540],
    ] {
        let (mut gate, rows) = capture_gate(false);
        let mut output = Writer::default();
        assert!(gate.forward(&input, &mut output).is_err());
        assert!(gate.observe(&bytes(&rows)).is_err());
        assert!(gate.forward(&[0; 4], &mut output).is_err());
        assert_eq!(output.calls, 0);
    }
}
