//! Standalone owned process fixture. No device, service or profile access.
use std::{
    io::{Read, Write},
    time::Duration,
};
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let mut command = String::new();
    std::io::stdin().read_to_string(&mut command).unwrap();
    if let Some(root) = std::env::args().nth(2) {
        std::fs::write(
            std::path::Path::new(&root).join("pid"),
            std::process::id().to_string(),
        )
        .unwrap();
    }
    if mode == "stall" {
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    if mode == "trickle" {
        for _ in 0..400 {
            if std::io::stdout().write_all(b" ").is_err() {
                return;
            }
            std::io::stdout().flush().unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        return;
    }
    if mode == "oversize" {
        let _ = std::io::stdout().write_all(&vec![b' '; 1024 * 1024 + 1]);
        return;
    }
    if mode == "mismatch" {
        command = command.replace("generated-camera", "wrong-camera");
    }
    if command.contains("\"saved_controls\":") {
        if !command.contains("\"connection\":\"fixture-connection-1\"") {
            println!(
                "{{\"command\":{},\"outcome\":{{\"status\":\"rejected\",\"message\":\"Camera connection changed before the profile could be applied\"}}}}",
                command.trim()
            );
            return;
        }
        println!("{{\"command\":{},\"outcome\":{{\"status\":\"verified\",\"report\":{{\"device_id\":\"generated-camera\",\"applied\":[\"Brightness (readback verified)\"],\"errors\":[],\"unavailable\":[]}}}}}}",command.trim());
        return;
    }
    if !command.contains("\"id\":") {
        println!("{{\"command\":{},\"outcome\":{{\"status\":\"verified\",\"connection\":\"fixture-connection-1\",\"controls\":[{{\"id\":123,\"name\":\"Brightness\",\"kind\":1,\"minimum\":0,\"maximum\":100,\"step\":5,\"default\":10,\"current\":10,\"flags\":0,\"menu\":{{}}}}]}}}}",command.trim());
        return;
    }
    let mut outcome = r#"{"status":"verified","previous":10,"before":[{"id":123,"name":"Brightness","kind":1,"minimum":0,"maximum":100,"step":5,"default":10,"current":10,"flags":0,"menu":{}}],"controls":[{"id":123,"name":"Brightness","kind":1,"minimum":0,"maximum":100,"step":5,"default":10,"current":30,"flags":0,"menu":{}}]}"#.to_owned();
    if mode == "bad-baseline" {
        outcome = outcome.replace("\"previous\":10", "\"previous\":35");
    }
    println!("{{\"command\":{},\"outcome\":{}}}", command.trim(), outcome);
    if mode == "failed-exit" {
        std::process::exit(7);
    }
}
