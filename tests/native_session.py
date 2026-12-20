"""Owned, isolated native QA displays; never use the user's desktop or clipboard."""
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import time

DISPLAY_START_TIMEOUT = 15.


def managed_x11_window(connection, root, pid, title):
    """Find a visible client through the EWMH list and the live reparenting tree."""
    from Xlib import X, error

    client_list = connection.intern_atom('_NET_CLIENT_LIST')
    client_pid = connection.intern_atom('_NET_WM_PID')
    client_name = connection.intern_atom('_NET_WM_NAME')
    wm_state = connection.intern_atom('WM_STATE')
    listed = root.get_full_property(client_list, X.AnyPropertyType)
    managed = set(map(int, listed.value)) if listed is not None else set()
    candidates = [connection.create_resource_object('window', xid) for xid in managed]
    candidates.extend(root.query_tree().children)
    visited = set()
    observed = {}
    for candidate in candidates:
        if candidate.id in visited:
            continue
        visited.add(candidate.id)
        try:
            candidates.extend(candidate.query_tree().children)
            mapped = candidate.get_attributes().map_state == X.IsViewable
            legacy_name = candidate.get_wm_name()
            name = candidate.get_full_property(client_name, X.AnyPropertyType)
            modern_name = name.value if name is not None else None
            owner_property = candidate.get_full_property(client_pid, X.AnyPropertyType)
            owner = int(owner_property.value[0]) if owner_property is not None and len(owner_property.value) == 1 else None
            state = candidate.get_full_property(wm_state, wm_state)
            normal = state is not None and len(state.value) >= 1 and state.value[0] == 1
            if candidate.id in managed or normal or legacy_name or modern_name or owner:
                observed[candidate.id] = (legacy_name, modern_name, owner, mapped, normal)
            owned = owner == pid or (owner is None and (legacy_name == title or modern_name == title.encode()))
            if mapped and (candidate.id in managed or normal) and owned:
                return candidate, observed
        except error.BadWindow:
            continue
    return None, observed


class NativeSession:
    def __init__(self, output, state, backend, *, desktop=False):
        if backend not in ('x11', 'wayland'):
            raise ValueError('LOGILUX_UI_BACKEND must be x11 or wayland')
        self.output, self.state, self.backend = Path(output), Path(state), backend
        self.desktop=desktop
        self.window_manager=None
        self.xvfb = self.compositor = None
        self.clipboard = None
        self.logs = []
        self.display = None
        self.app_env = None

    @staticmethod
    def stop_process(process):
        if process is not None and not getattr(process, '_logilux_group_stopped', False):
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                pass
            # The launcher may have exited before cleanup, or during SIGTERM,
            # while a child in its owned group survives. Retire that group too.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.wait(timeout=3)
            process._logilux_group_stopped = True

    def wait_display(self):
        deadline = time.monotonic() + DISPLAY_START_TIMEOUT
        announcement = bytearray()
        while True:
            if self.xvfb.poll() is not None:
                raise RuntimeError('Xvfb exited before announcing a display; inspect xvfb.log')
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError('Xvfb did not announce a complete display within its startup deadline')
            if not select.select([self.xvfb.stdout], [], [], min(.1, remaining))[0]:
                continue
            chunk = os.read(self.xvfb.stdout.fileno(), 64)
            if not chunk:
                raise RuntimeError('Xvfb closed its display announcement; inspect xvfb.log')
            announcement.extend(chunk)
            if len(announcement) > 32:
                raise RuntimeError('Xvfb returned an invalid display announcement')
            if b'\n' in announcement:
                number = bytes(announcement).strip()
                if not number.isdigit() or self.xvfb.poll() is not None:
                    raise RuntimeError('Xvfb failed to start a valid display')
                return ':' + number.decode('ascii')

    def start(self):
        try:
            xlog = (self.output / 'xvfb.log').open('w')
            self.logs.append(xlog)
            size = '1600x1000' if self.desktop else '1280x900'
            command = ['Xvfb', '-displayfd', '1', '-screen', '0', f'{size}x24', '-nolisten', 'tcp']
            help_text = subprocess.run(
                ['Xvfb', '-help'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                text=True, timeout=5).stdout
            # Newer Xvfb can otherwise leave its active output at 1280x1024
            # even when the framebuffer is larger, clipping all pointer input.
            if '-crtcs' in help_text:
                command.extend(['-crtcs', f'1@{size}'])
            self.xvfb = subprocess.Popen(
                command, stdout=subprocess.PIPE, stderr=xlog, text=True, start_new_session=True)
            self.display = self.wait_display()
            env = os.environ.copy()
            for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET', 'DBUS_SESSION_BUS_ADDRESS',
                        'DBUS_STARTER_ADDRESS', 'DBUS_STARTER_BUS_TYPE', 'XAUTHORITY',
                        'SESSION_MANAGER', 'DESKTOP_STARTUP_ID', 'XDG_ACTIVATION_TOKEN',
                        'WINIT_UNIX_BACKEND', 'WAYLAND_DEBUG'):
                env.pop(key, None)
            env.update(DISPLAY=self.display, XDG_RUNTIME_DIR=str(self.state),
                       XDG_SESSION_TYPE='x11', LIBGL_ALWAYS_SOFTWARE='1')
            for key, folder in (('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache'),
                                ('XDG_DATA_HOME', 'data'), ('TMPDIR', 'tmp')):
                path = self.state / folder
                path.mkdir(mode=0o700,exist_ok=True)
                env[key] = str(path)
            self.app_env = env.copy()
            if self.desktop and self.backend=='x11':
                manager=os.environ.get('LOGILUX_OPENBOX_BINARY') or shutil.which('openbox')
                assert manager,'Install Openbox or set LOGILUX_OPENBOX_BINARY for native resize QA'
                config=self.state/'openbox.xml'
                config.write_text('<openbox_config xmlns="http://openbox.org/3.4/rc"><focus><focusNew>yes</focusNew></focus><theme><name>Clearlooks</name><keepBorder>no</keepBorder></theme><desktops><number>1</number></desktops></openbox_config>')
                log=(self.output/'openbox.log').open('w');self.logs.append(log)
                self.window_manager=subprocess.Popen([manager,'--sm-disable','--config-file',str(config)],env=env,stdout=log,stderr=log,start_new_session=True)
                from Xlib import display as xd,X
                connection=xd.Display(self.display)
                try:
                    atom=connection.intern_atom('_NET_SUPPORTING_WM_CHECK')
                    deadline=time.monotonic()+5
                    while not connection.screen().root.get_full_property(atom,X.AnyPropertyType):
                        if self.window_manager.poll() is not None:raise RuntimeError('Private window manager exited; inspect openbox.log')
                        if time.monotonic()>=deadline:raise RuntimeError('Private window manager did not become ready')
                        time.sleep(.025)
                finally:connection.close()
            if self.backend == 'wayland':
                weston = os.environ.get('LOGILUX_WESTON_BINARY') or shutil.which('weston')
                assert weston, 'Install Weston or set LOGILUX_WESTON_BINARY for Wayland QA'
                assert shutil.which('wl-paste') and shutil.which('wl-copy'), 'Install wl-clipboard for Wayland QA'
                help_text = subprocess.check_output([weston, '--help'], env=env, text=True, timeout=5)
                renderer = '--renderer=pixman' if '--renderer=' in help_text else '--use-pixman'
                log = (self.output / 'weston.log').open('w')
                self.logs.append(log)
                if self.desktop:
                    config=self.state/'weston-resize.ini'
                    contents='[shell]\npanel-position=none\nlocking=false\nanimation=none\nstartup-animation=none\nbackground-color=0xff203040\n'
                    client=os.environ.get('LOGILUX_WESTON_DESKTOP_CLIENT')
                    if client:contents+='client='+client+'\n'
                    config.write_text(contents)
                    shell=['--shell=desktop-shell.so','--width=1600','--height=1000','--config='+str(config)]
                else:shell=['--shell=kiosk-shell.so','--width=1280','--height=800','--no-config']
                self.compositor = subprocess.Popen(
                    [weston, '--backend=x11-backend.so', renderer,*shell,
                     '--socket=logilux-qa','--idle-time=0'],
                    env=env, stdout=log, stderr=log, start_new_session=True)
                deadline = time.monotonic() + 10
                while not (self.state / 'logilux-qa').is_socket():
                    assert self.compositor.poll() is None, 'Weston exited; inspect weston.log'
                    assert time.monotonic() < deadline, 'Weston did not create its private socket'
                    time.sleep(.025)
                self.app_env.pop('DISPLAY')
                self.app_env.update(WAYLAND_DISPLAY='logilux-qa', XDG_SESSION_TYPE='wayland', WAYLAND_DEBUG='1')
            return self
        except BaseException:
            self.close()
            raise

    def ensure_alive(self, app):
        assert self.xvfb.poll() is None, 'Private Xvfb exited'
        if self.window_manager is not None:
            assert self.window_manager.poll() is None, 'Private Openbox exited; inspect openbox.log'
        if self.compositor is not None:
            assert self.compositor.poll() is None, 'Private Weston exited'
        assert app.poll() is None, ('Application exited', app.returncode)

    def wait_client(self, app, log):
        if self.backend == 'wayland':
            deadline = time.monotonic() + 15
            while True:
                self.ensure_alive(app)
                text = Path(log).read_text()
                if 'wl_registry' in text and '.attach(wl_buffer' in text:
                    break
                assert time.monotonic() < deadline, ('No actual Wayland client frame', text[-4000:])
                time.sleep(.05)

    def assert_backend(self, app, log, requested):
        self.ensure_alive(app)
        assert self.backend == requested
        if requested == 'wayland':
            assert 'DISPLAY' not in self.app_env and 'WAYLAND_SOCKET' not in self.app_env
            assert self.app_env['WAYLAND_DISPLAY'] == 'logilux-qa'
            assert (self.state / 'logilux-qa').is_socket()
            text = Path(log).read_text()
            assert 'wl_registry' in text and '.attach(wl_buffer' in text, 'Missing native Wayland protocol/frame evidence'

    def clipboard_text(self):
        assert self.backend == 'wayland'
        env = self.app_env.copy()
        env.pop('WAYLAND_DEBUG', None)
        return subprocess.check_output(
            ['wl-paste', '--no-newline', '--type', 'text/plain;charset=utf-8'],
            env=env, text=True, encoding='utf-8', timeout=4)

    def set_clipboard(self, text):
        assert self.backend == 'wayland'
        self.stop_process(self.clipboard)
        env = self.app_env.copy()
        env.pop('WAYLAND_DEBUG', None)
        log = (self.output / 'clipboard.log').open('a')
        self.logs.append(log)
        self.clipboard = subprocess.Popen(
            ['wl-copy', '--foreground', '--type', 'text/plain;charset=utf-8'],
            env=env, stdin=subprocess.PIPE, stdout=log, stderr=log,
            text=True, encoding='utf-8', start_new_session=True)
        self.clipboard.stdin.write(text)
        self.clipboard.stdin.close()
        deadline = time.monotonic() + 6
        while True:
            assert self.clipboard.poll() is None, 'Private clipboard producer exited'
            try:
                if self.clipboard_text() == text:
                    return
            except subprocess.CalledProcessError:
                pass  # The compositor has not installed the new offer yet.
            assert time.monotonic() < deadline, 'Private clipboard offer did not arrive'
            time.sleep(.05)

    def close(self):
        self.stop_process(self.clipboard)
        self.stop_process(self.compositor)
        self.stop_process(self.window_manager)
        self.stop_process(self.xvfb)
        if self.xvfb is not None and self.xvfb.stdout is not None:
            self.xvfb.stdout.close()
        for log in self.logs:
            log.close()
        self.logs.clear()
