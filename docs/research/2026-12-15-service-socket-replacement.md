# Service socket replacement during startup

In a hosted Arch upgrade test, Linux recycled the unlinked daemon socket's
inode for the replacement pathname. That test now verifies each connected
daemon's identity. The desktop launcher also tracked an earlier socket by
its filesystem and inode when deciding how to clean up an incomplete launch.

The client now opens a descriptor that holds a filesystem reference to
the original socket during both connection and failed-launch checks. It
validates that the descriptor refers to a private socket owned by the
current user. Holding the descriptor keeps the original inode allocated
while comparing it with the replacement pathname. The peer credential
check remains in place. The launcher can identify a replacement socket
while handling a timeout so its next connection attempt can still reach
the daemon. [Hosted upgrade test](https://github.com/jonasthim/logilux/actions/runs/49434402484)

The regression test unlinks a private socket while holding its reference,
binds a replacement at the same path and verifies that the two identities
stay distinct. All ten upgrade unit tests and strict Clippy passed. An
isolated PipeWire run upgraded the public 0.46.0 binaries to this 0.47.0
development build. It replaced an idle daemon and kept the original
synthetic recorder, source and audio defaults during the explicit active
handoff. The retained recorder measured Robot on the direct microphone.
