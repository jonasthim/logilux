#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    #[error(transparent)]
    Model(#[from] crate::model::ModelError),
    #[error("{0}")]
    Protocol(String),
    #[error("{message}")]
    Remote { kind: String, message: String },
    #[error(
        "The background service belongs to an older build or a different release ({build_version:?}, IPC {protocol_version}). Reopen the installed app to update the service."
    )]
    ServiceBuild {
        protocol_version: u32,
        build_version: Option<String>,
    },
    #[error("{0}")]
    Upgrade(Box<crate::client::upgrade::UpgradeNotice>),
    #[error("{0}")]
    Unavailable(String),
    #[error("HID++ feature {feature:02x} function {function:02x} rejected: error {code:02x}")]
    HidppRejected { feature: u8, function: u8, code: u8 },
    #[error("{0}")]
    HidDeviceChanged(&'static str),
    #[error("Another HID++ command is using this interface")]
    HidBusy,
    #[error(
        "Background reads paused on this connection. Read the device manually or reconnect the receiver."
    )]
    BackgroundHidppPaused,
    #[error("Headset is powered off or not connected")]
    HeadsetOffline,
    #[error("Operation timed out")]
    Timeout,
}
pub type Result<T> = std::result::Result<T, Error>;
