# Microphone Stop under a stalled audio inventory

The direct microphone Stop handler used to send a full inventory snapshot
after cleanup. In a disposable Arch container, holding the private
WirePlumber process for five seconds delayed the reply to 5.010 seconds,
even though the helper had already reported unconfirmed retirement. The
full snapshot queries both playback and capture inventories.

Protocol 35 returns the microphone status directly. With the same delay,
Stop replied after 2.448 seconds and kept the unresolved graph journal.
Once WirePlumber resumed, another Stop confirmed release and removed the
journal. The same recorder and source kept their serials and returned to
dry capture. The 1.85-second delay also passed and stopped in 1.871
seconds. The full graph-rate and private WirePlumber restart checks passed
on Arch with PipeWire 1.6.12 and WirePlumber 0.5.21.

The published 0.65.0 portable binaries served as the old service in a
separate package handoff. Eight idle clients converged on one replacement.
With a recording active, explicit handoff retained the same recorder,
regular microphone, audio defaults and schema 11 profile across protocols
34 and 35. The desktop notice test verified successful and unconfirmed
Stop replies independent of the previous Restart notice.

The review corrected the desktop cancellation test to deliver a real
protocol 35 Stop reply after a pending Restart. It verifies the final
“Microphone stopped” notice. The release handoff fixture also accepts the
snapshot reply used through protocol 34. In isolated Arch sessions, the
published 0.27.0 and 0.43.0 portable binaries passed with both the direct
and virtual routes. The 0.65.0-to-candidate run passed with protocol 35.
All three runs kept the original recorder and defaults, returned to dry
capture after Stop, and converged on one service for eight idle clients.
