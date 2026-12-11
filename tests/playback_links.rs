//! Minimal synthetic forms of the observed native registry/PW-dump metadata.
//! The reused58/59 channel mapping reproduces the retained native probe failure.
use logilux::playback::{links::RoutePlan, target::OutputTarget};
use serde_json::{Value, json};

fn object(id: u32, kind: &str, serial: u64, properties: Value) -> Value {
    let mut props = properties.as_object().unwrap().clone();
    props.insert("object.id".into(), json!(id));
    props.insert("object.serial".into(), json!(serial));
    json!({"id":id,"type":format!("PipeWire:Interface:{kind}"),"info":{"props":props}})
}
fn graph() -> Vec<Value> {
    let mut rows = vec![
        object(
            39,
            "Client",
            53,
            json!({"pipewire.sec.pid":123,"application.process.id":"999"}),
        ),
        object(
            50,
            "Node",
            59,
            json!({"node.name":"speakers","media.class":"Audio/Sink"}),
        ),
        object(
            57,
            "Node",
            69,
            json!({"node.name":"owned-playback","media.class":"Stream/Output/Audio","client.id":39}),
        ),
    ];
    for (id, serial, node, direction, channel) in [
        (58, 70, 57, "out", "FL"),
        (59, 71, 57, "out", "FR"),
        (47, 60, 50, "in", "FL"),
        (51, 61, 50, "in", "FR"),
    ] {
        let mut port = object(
            id,
            "Port",
            serial,
            json!({"node.id":node,"port.direction":direction,"audio.channel":channel}),
        );
        port["info"]["direction"] = json!(if direction == "out" {
            "output"
        } else {
            "input"
        });
        rows.push(port);
    }
    rows
}
fn link(id: u32, serial: u64, output: u32, input: u32) -> Value {
    let mut row = object(id, "Link", serial, json!({}));
    row["info"].as_object_mut().unwrap().extend([
        ("output-node-id".into(), json!(57)),
        ("output-port-id".into(), json!(output)),
        ("input-node-id".into(), json!(50)),
        ("input-port-id".into(), json!(input)),
        ("state".into(), json!("active")),
    ]);
    row
}
fn bytes(rows: &[Value]) -> Vec<u8> {
    serde_json::to_vec(rows).unwrap()
}
fn target() -> OutputTarget {
    OutputTarget {
        name: "speakers".into(),
        index: 59,
        serial: 59,
        layout: logilux::audio_layout::ChannelLayout::Stereo,
    }
}
fn pinned_plan(rows: &[Value]) -> RoutePlan {
    RoutePlan::from_dump(&bytes(rows), &target(), "owned-playback", 123).unwrap()
}
fn active() -> Vec<Value> {
    let mut rows = graph();
    rows.extend([link(67, 80, 58, 47), link(68, 81, 59, 51)]);
    rows
}
#[test]
fn readiness_requires_both_active_links_and_actual_channel_endpoints() {
    let mut rows = graph();
    let plan = pinned_plan(&rows);
    let pairs = plan.port_pairs();
    assert_eq!(pairs, [(58, 47), (59, 51)]);
    assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_none());
    rows.push(link(67, 80, 58, 47));
    assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_none());
    let mut right = link(68, 81, 59, 51);
    right["info"]["state"] = json!("negotiating");
    rows.push(right);
    assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_none());
    rows.last_mut().unwrap()["info"]["state"] = json!("active");
    let ready = plan.ready_from_dump(&bytes(&rows)).unwrap().unwrap();
    assert_eq!(ready.link_ids(), [67, 68]);
    ready.verify_dump(&bytes(&rows)).unwrap();
}

#[test]
fn staged_route_rejects_a_paused_link_and_replaced_ports() {
    let mut rows = graph();
    let plan = pinned_plan(&rows);
    plan.require_unlinked(&bytes(&rows)).unwrap();
    let mut paused = link(67, 80, 58, 47);
    paused["info"]["state"] = json!("paused");
    rows.push(paused);
    assert!(plan.ready_from_dump(&bytes(&rows)).unwrap().is_none());
    assert!(plan.require_unlinked(&bytes(&rows)).is_err());
    rows.pop();
    rows.iter_mut().find(|row| row["id"] == 47).unwrap()["info"]["props"]["object.serial"] =
        json!(3002);
    assert!(plan.require_unlinked(&bytes(&rows)).is_err());
}

#[test]
fn auxiliary_playback_uses_exact_auxiliary_ports_and_keeps_channel_order() {
    let inventory = json!([{"name":"speakers","index":59,"channel_map":"aux0,aux1","properties":{"object.serial":"59","media.class":"Audio/Sink"}}]);
    let target =
        OutputTarget::from_pactl(&serde_json::to_vec(&inventory).unwrap(), "speakers").unwrap();
    let mut rows = active();
    for row in &mut rows {
        let props = &mut row["info"]["props"];
        let channel = match props["audio.channel"].as_str() {
            Some("FL") => Some("AUX0"),
            Some("FR") => Some("AUX1"),
            _ => None,
        };
        if let Some(channel) = channel {
            props["audio.channel"] = json!(channel);
        }
    }
    let plan = RoutePlan::from_dump(&bytes(&rows), &target, "owned-playback", 123)
        .expect("auxiliary physical channels must be routable");
    assert_eq!(plan.port_pairs(), [(58, 47), (59, 51)]);
    let ready = plan.ready_from_dump(&bytes(&rows)).unwrap().unwrap();
    rows.iter_mut().find(|r| r["id"] == 47).unwrap()["info"]["props"]["audio.channel"] =
        json!("FL");
    assert!(ready.verify_dump(&bytes(&rows)).is_err());
}
#[test]
fn stale_numeric_ids_cannot_admit_swapped_channels() {
    let initial = graph();
    let plan = pinned_plan(&initial);
    let mut current = active();
    for row in &mut current {
        if row["id"] == 58 {
            row["info"]["props"]["audio.channel"] = json!("FR");
            row["info"]["props"]["object.serial"] = json!(73);
        }
        if row["id"] == 59 {
            row["info"]["props"]["audio.channel"] = json!("FL");
            row["info"]["props"]["object.serial"] = json!(72);
        }
    }
    assert!(plan.ready_from_dump(&bytes(&current)).is_err());
    let fresh = pinned_plan(&current);
    assert_eq!(fresh.port_pairs(), [(59, 47), (58, 51)]);
    // Replanning alone must not certify links left on the earlier port IDs.
    assert!(fresh.ready_from_dump(&bytes(&current)).is_err());
}
#[test]
fn same_id_or_name_replacements_and_in_place_channel_changes_reject() {
    let rows = active();
    let ready = pinned_plan(&rows)
        .ready_from_dump(&bytes(&rows))
        .unwrap()
        .unwrap();
    for (id, key, value) in [
        (50, "object.serial", json!(159)),
        (57, "object.serial", json!(169)),
        (58, "object.serial", json!(170)),
        (47, "audio.channel", json!("FR")),
        (58, "audio.channel", json!("FR")),
    ] {
        let mut changed = rows.clone();
        let row = changed.iter_mut().find(|r| r["id"] == id).unwrap();
        row["info"]["props"][key] = value;
        assert!(ready.verify_dump(&bytes(&changed)).is_err(), "{id} {key}");
    }
}
#[test]
fn source_ownership_uses_authenticated_client_pid_and_pinned_client_object() {
    let mut rows = graph();
    rows[0]["info"]["props"]["application.process.id"] = json!("123");
    rows[0]["info"]["props"]["pipewire.sec.pid"] = json!(11);
    assert!(RoutePlan::from_dump(&bytes(&rows), &target(), "owned-playback", 123).is_err());
    let rows = active();
    let ready = pinned_plan(&rows)
        .ready_from_dump(&bytes(&rows))
        .unwrap()
        .unwrap();
    let mut changed = rows.clone();
    changed[0]["info"]["props"]["object.serial"] = json!(153);
    assert!(ready.verify_dump(&bytes(&changed)).is_err());
    assert!(RoutePlan::from_dump(&bytes(&rows), &target(), "owned-playback", 0).is_err());
}
#[test]
fn moved_crosswired_duplicate_or_replaced_links_never_certify_running_audio() {
    let rows = active();
    let plan = pinned_plan(&rows);
    let ready = plan.ready_from_dump(&bytes(&rows)).unwrap().unwrap();
    for (key, value) in [
        ("input-port-id", json!(51)),
        ("input-node-id", json!(99)),
        ("output-port-id", json!(59)),
        ("state", json!("error")),
    ] {
        let mut changed = rows.clone();
        changed[7]["info"][key] = value;
        assert!(ready.verify_dump(&bytes(&changed)).is_err(), "{key}");
    }
    let mut duplicate = rows.clone();
    duplicate.push(link(90, 91, 58, 47));
    assert!(plan.ready_from_dump(&bytes(&duplicate)).is_err());
    let mut replaced = rows.clone();
    replaced[7]["info"]["props"]["object.serial"] = json!(180);
    assert!(ready.verify_dump(&bytes(&replaced)).is_err());
    let mut removed = rows;
    removed.pop();
    assert!(ready.verify_dump(&bytes(&removed)).is_err());
}
#[test]
fn ambiguous_native_nodes_ports_and_oversized_graphs_reject() {
    let rows = graph();
    let mut duplicate = rows.clone();
    duplicate.push(object(
        90,
        "Node",
        190,
        json!({"node.name":"owned-playback","media.class":"Stream/Output/Audio","client.id":39}),
    ));
    assert!(RoutePlan::from_dump(&bytes(&duplicate), &target(), "owned-playback", 123).is_err());
    let mut duplicate = rows.clone();
    duplicate.push(object(
        90,
        "Port",
        190,
        json!({"node.id":57,"port.direction":"out","audio.channel":"FL"}),
    ));
    assert!(RoutePlan::from_dump(&bytes(&duplicate), &target(), "owned-playback", 123).is_err());
    let mut duplicate = rows;
    duplicate.push(duplicate[0].clone());
    assert!(RoutePlan::from_dump(&bytes(&duplicate), &target(), "owned-playback", 123).is_err());
    assert!(
        RoutePlan::from_dump(
            &vec![b' '; 1024 * 1024 + 1],
            &target(),
            "owned-playback",
            123
        )
        .is_err()
    );
}

#[test]
#[ignore = "requires an explicitly supplied retained private generated-tone graph"]
fn replay_native_graph_checks_endpoint_metadata() {
    let path = std::env::var_os("LOGILUX_QA_NATIVE_GRAPH").expect("set LOGILUX_QA_NATIVE_GRAPH");
    let capture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let pid: u32 = std::env::var("LOGILUX_QA_NATIVE_CHILD_PID")
        .expect("supply the recorded child PID")
        .parse()
        .unwrap();
    let sink = &capture["target"];
    assert!(
        sink["name"]
            .as_str()
            .unwrap()
            .starts_with("logilux_qa_native_")
    );
    let target = OutputTarget::from_pactl(
        &bytes(std::slice::from_ref(sink)),
        sink["name"].as_str().unwrap(),
    )
    .unwrap();
    let name = capture["stream"]["properties"]["node.name"]
        .as_str()
        .unwrap();
    let dump = serde_json::to_vec(&capture["nodes"]).unwrap();
    let plan = RoutePlan::from_dump(&dump, &target, name, pid).unwrap();
    match std::env::var("LOGILUX_QA_NATIVE_GRAPH_EXPECT")
        .unwrap()
        .as_str()
    {
        "ready" => plan
            .ready_from_dump(&dump)
            .unwrap()
            .unwrap()
            .verify_dump(&dump)
            .unwrap(),
        "crosswired" => {
            let error = plan.ready_from_dump(&dump).unwrap_err().to_string();
            assert!(
                error.contains("Playback link endpoints changed"),
                "unexpected rejection: {error}"
            );
        }
        _ => panic!("expected ready or crosswired"),
    }
}
