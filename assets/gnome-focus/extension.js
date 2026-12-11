// SPDX-License-Identifier: GPL-3.0-or-later
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const PATH = '/io/github/jonasthim/Logilux/GnomeFocus';
const XML = `
<node>
  <interface name="io.github.jonasthim.Logilux.GnomeFocus">
    <method name="GetFocusedProcessV1">
      <arg type="s" name="wayland_display" direction="out"/>
      <arg type="u" name="pid" direction="out"/>
    </method>
  </interface>
</node>`;

export default class LogiluxAppProfiles extends Extension {
    enable() {
        this._endpoint = Gio.DBusExportedObject.wrapJSObject(XML, this);
        this._endpoint.export(Gio.DBus.session, PATH);
    }

    disable() {
        this._endpoint?.unexport();
        this._endpoint = null;
    }

    GetFocusedProcessV1() {
        const display = GLib.getenv('WAYLAND_DISPLAY') ?? '';
        const window = Main.sessionMode.hasWindows && !Main.sessionMode.isLocked &&
            !Main.overview.visible ? global.display.focus_window : null;
        const pid = window?.get_pid() ?? 0;
        return [display, pid > 0 ? pid : 0];
    }
}
