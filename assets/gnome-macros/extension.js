// SPDX-License-Identifier: GPL-3.0-or-later
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Dialog from 'resource:///org/gnome/shell/ui/dialog.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as ModalDialog from 'resource:///org/gnome/shell/ui/modalDialog.js';

const PATH = '/io/github/jonasthim/Logilux/GnomeMacros';
const INTERFACE = 'io.github.jonasthim.Logilux.GnomeMacros';
const XML = `
<node>
  <interface name="${INTERFACE}">
    <method name="DisplayV1"><arg type="s" direction="out"/></method>
    <method name="RequestConsentV1"><arg type="b" direction="out"/></method>
    <method name="StatusV1"><arg type="s" direction="out"/></method>
    <method name="RevokeV1"/>
    <method name="TargetV1"><arg type="u" direction="out"/></method>
    <method name="CommitV1">
      <arg type="u" direction="in"/><arg type="s" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
    <method name="TapV1">
      <arg type="u" direction="in"/><arg type="u" direction="in"/>
      <arg type="b" direction="out"/>
    </method>
  </interface>
</node>`;

function reply(invocation, signature, value) {
    invocation.return_value(new GLib.Variant(signature, [value]));
}

function requestingProgram(sender) {
    return new Promise((resolve, reject) => {
        Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
            'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
            new GLib.Variant('(s)', [sender]), new GLib.VariantType('(u)'),
            Gio.DBusCallFlags.NONE, 1500, null, (connection, result) => {
                try {
                    const [pid] = connection.call_finish(result).deep_unpack();
                    if (pid === 0 || GLib.file_read_link(`/proc/${pid}/ns/pid`) !==
                        GLib.file_read_link('/proc/self/ns/pid'))
                        throw new Error('Requester is outside the desktop process namespace');
                    const path = GLib.file_read_link(`/proc/${pid}/exe`);
                    // Present the kernel's executable path as plain text in the dialog.
                    resolve(path.replace(/\p{C}/gu, '?').slice(0, 512));
                } catch (error) {
                    reject(error);
                }
            });
    });
}

export default class LogiluxTextMacros extends Extension {
    enable() {
        this._owner = null;
        this._pending = null;
        this._dialog = null;
        this._keyboard = null;
        this._targetSerial = 1;
        this._focus = global.display.connect('notify::focus-window', () => {
            this._targetSerial = (this._targetSerial % 0xffffffff) + 1;
        });
        this._mode = Main.sessionMode.connect('updated', () => {
            if (!Main.sessionMode.hasWindows || Main.sessionMode.isLocked)
                this._revoke();
        });
        this._peers = Gio.DBus.session.signal_subscribe('org.freedesktop.DBus',
            'org.freedesktop.DBus', 'NameOwnerChanged', '/org/freedesktop/DBus', null,
            Gio.DBusSignalFlags.NONE, (_bus, _name, _path, _interface, _member, args) => {
                const [name, oldOwner, nextOwner] = args.deep_unpack();
                if (oldOwner && !nextOwner && (name === this._owner || name === this._pending))
                    this._revoke();
            });
        this._object = Gio.DBusExportedObject.wrapJSObject(XML, this);
        this._object.export(Gio.DBus.session, PATH);
    }

    disable() {
        this._revoke();
        this._object?.unexport();
        this._object = null;
        global.display.disconnect(this._focus);
        Main.sessionMode.disconnect(this._mode);
        Gio.DBus.session.signal_unsubscribe(this._peers);
    }

    _desktopAvailable() {
        return Main.sessionMode.hasWindows && !Main.sessionMode.isLocked;
    }

    _finish(accepted) {
        const sender = this._pending;
        const dialog = this._dialog;
        this._pending = null;
        this._dialog = null;
        if (accepted && this._desktopAvailable())
            this._owner = sender;
        dialog?.close();
    }

    _revoke() {
        this._owner = null;
        this._keyboard = null;
        this._finish(false);
    }

    DisplayV1() {
        return GLib.getenv('WAYLAND_DISPLAY') ?? '';
    }

    async RequestConsentV1Async(_args, invocation) {
        const sender = invocation.get_sender();
        if (this._owner === sender || this._pending === sender) {
            reply(invocation, '(b)', true);
            return;
        }
        if (!this._desktopAvailable() || this._owner || this._pending) {
            reply(invocation, '(b)', false);
            return;
        }
        this._pending = sender;
        let program;
        try {
            program = await requestingProgram(sender);
        } catch (_error) {
            if (this._pending === sender)
                this._finish(false);
            reply(invocation, '(b)', false);
            return;
        }
        if (this._pending !== sender || !this._desktopAvailable()) {
            if (this._pending === sender)
                this._finish(false);
            reply(invocation, '(b)', false);
            return;
        }
        const dialog = new ModalDialog.ModalDialog();
        dialog.contentLayout.add_child(new Dialog.MessageDialogContent({
            title: 'Allow text playback?',
            description: `${program} is requesting keyboard access. Allow only if you started this request in Logilux.`,
        }));
        dialog.setButtons([
            {label: 'Cancel', key: Clutter.KEY_Escape, action: () => this._finish(false)},
            {label: 'Allow', action: () => this._finish(true)},
        ]);
        if (!dialog.open()) {
            this._finish(false);
            dialog.destroy();
            reply(invocation, '(b)', false);
            return;
        }
        this._dialog = dialog;
        reply(invocation, '(b)', true);
    }

    StatusV1Async(_args, invocation) {
        const sender = invocation.get_sender();
        const state = sender === this._owner ? 'ready' : sender === this._pending ? 'pending' : 'closed';
        reply(invocation, '(s)', state);
    }

    RevokeV1Async(_args, invocation) {
        const sender = invocation.get_sender();
        if (sender === this._owner || sender === this._pending)
            this._revoke();
        invocation.return_value(new GLib.Variant('()', []));
    }

    _target(sender) {
        const input = Main.inputMethod;
        const shellFocus = global.stage.get_key_focus();
        if (sender !== this._owner || !this._desktopAvailable() || Main.overview.visible ||
            Main.modalCount !== 0 || (shellFocus && shellFocus !== global.stage) ||
            !global.display.focus_window || !input?._currentFocus?.is_focused())
            return 0;
        const purpose = input.content_purpose;
        const hints = Clutter.InputContentHintFlags;
        const protectedHints = hints.SENSITIVE_DATA | (hints.HIDDEN_TEXT ?? 0);
        if (purpose === Clutter.InputContentPurpose.PASSWORD || purpose === Clutter.InputContentPurpose.PIN ||
            (input.content_hints & protectedHints))
            return 0;
        return this._targetSerial;
    }

    TargetV1Async(_args, invocation) {
        reply(invocation, '(u)', this._target(invocation.get_sender()));
    }

    CommitV1Async([target, text], invocation) {
        // Recheck the window and active input method synchronously with dispatch.
        const accepted = target !== 0 && target === this._target(invocation.get_sender()) &&
            text.length > 0 && text.length <= 8192 && !/[\x00-\x1f\x7f]/u.test(text);
        if (accepted)
            Main.inputMethod.commit(text);
        reply(invocation, '(b)', accepted);
    }

    TapV1Async([target, keysym], invocation) {
        const accepted = target !== 0 && target === this._target(invocation.get_sender()) &&
            (keysym === Clutter.KEY_Return || keysym === Clutter.KEY_Tab);
        if (accepted) {
            this._keyboard ??= Clutter.get_default_backend().get_default_seat()
                .create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
            this._keyboard.notify_keyval(GLib.get_monotonic_time(), keysym, Clutter.KeyState.PRESSED);
            this._keyboard.notify_keyval(GLib.get_monotonic_time(), keysym, Clutter.KeyState.RELEASED);
        }
        reply(invocation, '(b)', accepted);
    }
}
