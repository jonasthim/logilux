# Verify installed packages against an earlier stable release

The release workflow stages the highest public stable version below the
candidate version. It checks the SHA-256 digest published by GitHub and
extracts only the two regular executable members from that portable archive.
A first release records that an earlier stable build is unavailable. A failed
fetch, a mismatched digest or an invalid archive fails the build.

Arch package QA runs the earlier app and the newly installed package in an
isolated PipeWire session. The idle test replaces the installed executable
while its earlier daemon still runs, then verifies automatic takeover and the
saved profile. The active test keeps one recorder connected to the original
microphone. The earlier service keeps processing until explicit Stop. The
new service starts processing on the original source with the same profile.
The microphone's dry and Robot signals, recorder identity, listed devices
and audio defaults are measured throughout.

Local validation staged the published 0.46.0 archive and verified its SHA-256
`ac28e19c851c25712c6d61ab123acf28feef0ad3d2412fdd747c23e5bcbd3a70`.
The 0.47.0 preview passed idle replacement and the active upgrade on the
host and in an isolated Arch session, moving from service protocol 28 to 29
with profile schema 11. A separate local run upgraded the published 0.45.0
archive to a 0.46.0 build from main and passed both checks with protocols 27
and 29. The tests used synthetic microphones and generated profiles.
A disposable Arch container also built and installed the public 0.46.0 AUR
recipe from its verified assets. The installed package passed the same
checks against the public 0.45.0 baseline, through service protocols 27
and 28. Removing the package cleared the staged executable and audio policy.
The first hosted run reached the active Arch upgrade and found that the
replacement socket could reuse its predecessor's filesystem inode. The
fixture now checks the kernel peer credentials and process start time. It
requires the same daemon through refusal and a different daemon after an
explicit restart. A private rerun with the 0.46.0 and 0.47.0 binaries reported
the same inode to both checks. The old assertion failed and the new check
passed while preserving the recorder and direct routing.
[Hosted upgrade run](https://github.com/jonasthim/logilux/actions/runs/49434402484).

## Replace the installed executable during an active recording

The active test now replaces both executables in the same private installation
after Robot processing starts. The old daemon’s `/proc/PID/exe` reports a deleted
file, and the new CLI leaves that daemon and its processor running until explicit
Stop. The test checks that the old process exits and that its successor runs the
replacement executable at the original path.

The executable pair from the published 0.52.0 AppImage and the build from the
merged 0.53.0 source tree both passed against the combined 0.54.0 candidate. They covered protocol
30 to 32 and 31 to 32 with unchanged schema 11. Both preserved the recorder,
its input, the audio defaults and the saved profile. The retained recorder
measured dry audio after Stop and Robot again after the new service started.
The earlier 0.35.0 to 0.36.0 command also passed with installed-path replacement.
All audio in these checks was generated.

Physical audio acceptance remains separate.
[0.46.0 baseline](https://github.com/jonasthim/logilux/releases/tag/v0.46.0)
· [0.47.0 candidate](https://github.com/jonasthim/logilux/pull/236).

The downloaded 0.53.0 AppImage also passed idle and active replacement with
the later combined 0.54.0 build. The same private recorder measured Robot on
both services and dry audio between them.
[Combined build rehearsal](2026-12-15-0.54.0-private-rehearsal.md).

## Concurrent clients after a CachyOS package upgrade

CachyOS built the 0.54.0 and 0.55.0 packages from the public AUR recipe
archives and verified the recipe metadata and source checksums. The
private upgrade fixture used the package executables and bundled
WirePlumber policy. It replaced the idle installation while the old
daemon still ran from its deleted executable. Eight clients, launched
together, all returned the same saved profile and observed the same
successor process. The previous daemon exited.

The same package pair passed the active upgrade with a retained
recording. The older service processed audio until explicit Stop, and
the replacement resumed processing on the original input. The fixture
used generated audio and a private state directory.
[0.54.0 release](https://github.com/jonasthim/logilux/releases/tag/v0.54.0) ·
[0.55.0 release](https://github.com/jonasthim/logilux/releases/tag/v0.55.0).
