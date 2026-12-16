# Switch installations while the old service is still running

The 0.64.0 AppImage reused an idle service started by the 0.64.0 release
archive after its staged executable and audio helper were removed. Both
launchers reported the same build and protocol. Linux still showed the
original process on the service socket, with zero links to its executable.
The test ran with generated profile data in a temporary state directory.

The development client reused the same service before removal. After removal
it used the existing idle shutdown request and started a new service. The
profile list matched its previous contents and the new process had a linked
executable. The same change preserved two simulated active services, one
with microphone processing and one also installing firmware. Both received
only the read-only information request. Firmware installation still blocks
an explicit restart.

The candidate client passed the same checks from a local test AppImage
using the public 0.64.0 image's runtime and packaged audio helper.

The managed-service check waits for the previous unit to finish and requires
that it have no main process before relinquishing ownership of a removed
installation. The hosted fixture exercises this with a temporary user,
an enabled user unit and two copies of the same candidate binary.
