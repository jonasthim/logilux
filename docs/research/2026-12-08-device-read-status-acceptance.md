# Device read-status acceptance

The initial regression reproduced an empty successful camera reply retaining old
controls and verified proof. The observation model now replaces that vector and
records the new read time without granting image-control proof for an empty list.

Focused model checks also cover targeted read failure, receiver versus child
invalidation, empty receiver replacement, observed disappearance/reconnect and
changed HID endpoint identity. Cached hardware values and proof retire; timestamps
remain at the last successful explicit observation. A new successful read restores
only its scope. Snapshot polling cannot grant proof or renew read times. Ordinary
battery/status-description changes do not count as a replaced connection.

Saved profile data is independent from these UI observations. Desktop integration,
wrong-target reply validation, persistent status, native retry acceptance, final
review, CI and 0.8.2 release acceptance remain in progress. This is synthetic
verification; physical hardware writes, camera/audio capture, vendor equivalence
and the separate serial I/O/microphone Stop-latency audit are not established here.
