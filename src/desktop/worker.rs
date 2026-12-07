use crate::{
    client::{Client, ensure_service},
    protocol::{Request, Response},
};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::Duration,
};
pub struct Event {
    pub request: Option<Request>,
    pub result: std::result::Result<Response, String>,
}
pub fn spawn(state: PathBuf, ctx: eframe::egui::Context) -> (Sender<Request>, Receiver<Event>) {
    let (tx, rx) = mpsc::channel::<Request>();
    let (out, events) = mpsc::channel();
    std::thread::spawn(move || {
        let client = Client::new(&state);
        let initial = ensure_service(&state)
            .and_then(|_| client.request(Request::Snapshot))
            .map_err(|e| e.to_string());
        if out
            .send(Event {
                request: None,
                result: initial,
            })
            .is_err()
        {
            return;
        }
        ctx.request_repaint();
        loop {
            let request = match rx.recv_timeout(Duration::from_secs(3)) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let operation = request.clone().unwrap_or(Request::Snapshot);
            let result = if matches!(operation, Request::Snapshot) {
                ensure_service(&state).and_then(|_| client.request(operation))
            } else {
                client.request(operation)
            }
            .map_err(|e| e.to_string());
            if out.send(Event { request, result }).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (tx, events)
}
