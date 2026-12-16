# Native device access on an active seat

A networkless QEMU guest booted Arch userspace on CachyOS 7.3.8 with
systemd, udev and logind. Two ordinary users logged in on different
virtual terminals on `seat0`. The fixture used a generated Logitech HID
interface and a generated BRIO 4K Stream Edition (`046d:086b`) attached
through the guest's `dummy_hcd`. The guest used no physical USB devices.

The guest installed the public 0.58.0 build from its Arch recipe and
upgraded to a local 0.59.0 candidate from its generated recipe. Both
`makepkg` runs validated the declared portable archive checksum.

The first active user could not write the HID node before Logilux was
installed. `pacman -U` granted read/write access to the already-connected
node and loaded uinput. The upgrade retained access, with no deferred
activation reported on either install. The HID++ ownership socket was
active after both package operations.

The inactive user could not write to the HID, UVC or uinput nodes. After
switching the virtual terminal, logind moved access to the new active user
and removed it from the previous user. The active user started Logilux's
service under their own UID, saved a profile and found the BRIO in normal
device discovery.

Package removal stopped the socket, removed the packaged udev rule and
preserved the profile database. Reloading and retriggering udev left the
HID node's existing ACL in place. Reconnecting the HID device recreated
the node without the removed permission. Arch's stock UVC policy granted
camera access before installation and still granted it after removal and
reconnection. These checks cover generated devices and a local candidate
package.
