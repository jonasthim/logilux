# Diagnose deferred device-access activation

One local 0.65.0 upgrade in a booted CachyOS guest reported deferred HID++
ownership activation. Its package output did not identify which systemd
command failed. Three fresh reruns installed 0.64.0, upgraded to the same
0.65.0 package, replaced the managed user daemon and removed the package.
All three instrumented reruns completed systemd reload, socket start and
service restart with exit status zero. The measured intervals from the
first command's start to the last command's completion were 0.76, 0.70
and 0.20 seconds. The original deferral's cause remains unverified.

The development setup report names the failed systemd step and keeps
later dependent steps from running after a failure. The app warns when
activation is deferred and still refreshes the inventory. The regression
forces each failure separately and checks that the remaining commands
are skipped. All 20 focused setup and device-access tests passed.

In a disposable CachyOS guest, the native activation command also returned
each warning in its JSON report with the device policy installed. The
guest injected a failure at each systemd step in turn and recorded every
attempted command. Later steps were skipped on all three runs.

Private X11 and Weston Wayland fixtures simulated authorized file
installation with a failed socket start. Both showed the warning and
the Repair device access action after one mock authorization. The
fixtures used generated state and made no system changes.
