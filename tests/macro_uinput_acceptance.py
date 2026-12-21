#!/usr/bin/env python3
"""Exercise Logilux input against a real kernel in a RAM-only Linux guest."""

import argparse
import gzip
import json
import lzma
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import sysconfig
import tempfile


FIXTURES = Path(__file__).resolve().parent / 'fixtures'


def stage_libraries(root, binaries, *, package_root=Path('/'), env=None):
    libraries = set()
    for binary in binaries:
        output = subprocess.check_output(['ldd', binary], text=True, env=env)
        if 'not found' in output:
            raise RuntimeError(f'Missing guest runtime dependency for {binary}\n{output}')
        libraries.update(re.findall(r'(?:^|\s)(/\S+)', output))
    for name in sorted(libraries):
        source = Path(name)
        source_root = package_root if source.is_relative_to(package_root) else Path('/')
        destination = root / source.relative_to(source_root)
        destination.parent.mkdir(exist_ok=True, parents=True)
        shutil.copy2(source, destination)


def stage_modules(directory, root, kernel_root, kernel_release, names):
    modules = {}
    for name in names:
        plan = subprocess.check_output(
            ['modprobe', '--config', '/dev/null', '--ignore-install',
             '--dirname', kernel_root, '--set-version', kernel_release, '--show-depends', name],
            text=True,
        )
        for line in plan.splitlines():
            action, _, target = line.partition(' ')
            if action == 'builtin':
                continue
            if action != 'insmod' or not target.strip():
                raise RuntimeError(f'Unexpected module dependency output for {name}: {line}')
            source = Path(target.strip())
            if source not in modules:
                filename = f'{len(modules)}-{source.name.split(".ko", 1)[0]}.ko'
                modules[source] = filename

    for source, filename in modules.items():
        with (root / filename).open('wb') as destination:
            if source.suffix == '.zst':
                subprocess.run(['zstd', '-dc', source], stdout=destination, check=True)
            else:
                read = {'.xz': lzma.open, '.gz': gzip.open}.get(source.suffix, open)
                with read(source, 'rb') as binary:
                    shutil.copyfileobj(binary, destination)

    entries = ''.join(f'    {json.dumps("/" + filename)},\n' for filename in modules.values())
    (directory / 'guest_modules.h').write_text(
        f'static const char *const guest_modules[] = {{\n{entries}    NULL,\n}};\n'
    )


def stage_xorg(root, module_dir):
    server = next((path for path in map(Path, ('/usr/lib/Xorg', '/usr/lib/xorg/Xorg',
                                              '/usr/lib/xorg-server/Xorg'))
                   if path.is_file() and os.access(path, os.X_OK)), None)
    if server is None:
        raise RuntimeError('Install the Xorg server executable for desktop acceptance')
    programs = {
        server: 'usr/lib/Xorg',
        Path('/usr/bin/xkbcomp'): 'usr/bin/xkbcomp',
        Path('/usr/bin/setxkbmap'): 'usr/bin/setxkbmap',
        Path(shutil.which('udevadm') or '/usr/bin/udevadm'): 'usr/bin/udevadm',
        Path('/bin/sh'): 'bin/sh',
    }
    for module in ('drivers/dummy_drv.so', 'input/evdev_drv.so'):
        programs[module_dir / module] = f'usr/lib/xorg/modules/{module}'
    for source, name in programs.items():
        target = root / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)
    keyboard_libraries = []
    for name in ('libxkbcommon.so.0', 'libxkbcommon-x11.so.0'):
        library = next((base / name for base in map(Path, ('/usr/lib', '/usr/lib/x86_64-linux-gnu'))
                        if (base / name).is_file()), None)
        if library is None:
            raise RuntimeError(f'Install {name} for Xorg text macro acceptance')
        target = root / library.relative_to('/')
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(library, target)
        keyboard_libraries.append(library)
    for name in ('run', 'var/lib/xkb', 'usr/share/X11', 'etc/X11'):
        (root / name).mkdir(parents=True, exist_ok=True)
    shutil.copytree('/usr/share/X11/xkb', root / 'usr/share/X11/xkb')
    shutil.copy2(FIXTURES / 'macro_uinput_xorg.conf', root / 'etc/X11/xorg.conf')
    client = root / 'usr/bin/logilux-xorg-capture'
    subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2',
                    FIXTURES / 'macro_uinput_xorg_client.c', '-o', client, '-lX11', '-lXtst'], check=True)
    return [*programs, *keyboard_libraries, client]


def stage_weston(root, runtime, shell_protocol):
    runtime = runtime.resolve(strict=True)
    candidates = [runtime / 'usr/lib/weston/kiosk-shell.so',
                  *sorted(runtime.glob('usr/lib/*/weston/kiosk-shell.so'))]
    shell = next((path for path in candidates if path.is_file()), None)
    if shell is None:
        raise RuntimeError(f'No Weston kiosk shell in {runtime}')
    lib_dir = shell.parent.parent
    backends = list(lib_dir.glob('libweston-*/drm-backend.so'))
    if len(backends) != 1:
        raise RuntimeError(f'Expected one Weston DRM backend in {lib_dir}')
    backend = backends[0]
    weston_files = [runtime / 'usr/bin/weston', backend, shell]
    for source in weston_files:
        destination = root / source.relative_to(runtime)
        destination.parent.mkdir(exist_ok=True, parents=True)
        shutil.copy2(source, destination)
    search_dirs = (lib_dir, shell.parent)
    host_library_path = ':'.join(map(str, search_dirs))
    stage_libraries(root, weston_files, package_root=runtime,
                    env={**os.environ, 'LD_LIBRARY_PATH': host_library_path})
    guest_libs = ':'.join('/' + str(path.relative_to(runtime)) for path in search_dirs)
    modules = ';'.join(f'{path.name}=/{path.relative_to(runtime)}' for path in (backend, shell))
    (root / 'weston-environment.json').write_text(json.dumps({
        'LD_LIBRARY_PATH': guest_libs, 'LIBSEAT_BACKEND': 'seatd',
        'WESTON_MODULE_MAP': modules, 'WESTON_DATA_DIR': '/usr/share/weston',
    }))

    programs = [Path(name) for name in ('/usr/bin/udevadm', '/usr/lib/systemd/systemd-udevd', '/usr/bin/seatd')]
    rules = [Path('/usr/lib/udev/rules.d') / name for name in ('60-input-id.rules', '71-seat.rules')]
    for source in programs + rules:
        destination = root / source.relative_to('/')
        destination.parent.mkdir(exist_ok=True, parents=True)
        shutil.copy2(source, destination)
    for path in ('run', 'usr/share/X11'):
        (root / path).mkdir(parents=True, exist_ok=True)
    shutil.copytree('/usr/share/X11/xkb', root / 'usr/share/X11/xkb')
    shutil.copytree('/usr/share/libinput', root / 'usr/share/libinput')
    data = runtime / 'usr/share/weston'
    if data.is_dir():
        shutil.copytree(data, root / 'usr/share/weston')
    shutil.copy2(FIXTURES / 'macro_uinput_wayland.py', root / 'macro_uinput_wayland.py')

    with tempfile.TemporaryDirectory(prefix='xdg-shell-') as name:
        generated = Path(name)
        for kind, filename in (('client-header', 'xdg-shell.h'), ('private-code', 'xdg-shell.c')):
            subprocess.run(['wayland-scanner', kind, shell_protocol, generated / filename], check=True)
        client = root / 'usr/bin/logilux-wayland-capture'
        subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-I', generated,
                        FIXTURES / 'macro_uinput_wayland_client.c', generated / 'xdg-shell.c',
                        '-o', client, '-lwayland-client'], check=True)
    return [*programs, client]


def stage_hidpp_focus_desktop(root):
    xvfb = shutil.which('Xvfb')
    xkbcomp = shutil.which('xkbcomp')
    fonts = next((path for path in map(Path, ('/usr/share/fonts/misc', '/usr/share/fonts/X11/misc'))
                  if path.is_dir()), None)
    if not xvfb or not xkbcomp or fonts is None:
        raise RuntimeError('Install Xvfb, xkbcomp and the X11 misc fonts for HID++ focus acceptance')
    programs = {Path(xvfb): 'usr/bin/Xvfb', Path(xkbcomp): 'usr/bin/xkbcomp', Path('/bin/sh'): 'bin/sh'}
    for source, target in programs.items():
        (root / target).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, root / target)
    for directory in ('run', 'var/lib/xkb'):
        (root / directory).mkdir(parents=True)
    shutil.copytree('/usr/share/X11/xkb', root / 'usr/share/X11/xkb')
    shutil.copytree(fonts, root / 'usr/share/fonts/misc')
    client = root / 'usr/bin/hidpp-focus-game'
    subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2',
                    FIXTURES / 'hidpp_focus_window.c', '-o', client, '-lX11'], check=True)
    shutil.copy2(client, root / 'usr/bin/hidpp-focus-other')
    return [*programs, client]


def stage_hidpp_kwin(root, shell_protocol):
    programs = [Path(p) for p in (
        '/usr/bin/kwin_wayland', '/usr/bin/dbus-daemon', '/usr/bin/qdbus6',
        '/usr/lib/libEGL_mesa.so.0', '/usr/lib/dri/swrast_dri.so',
        '/usr/lib/qt6/plugins/platforms/libqoffscreen.so',
        '/usr/lib/qt6/plugins/platforms/libqminimal.so',
        '/usr/lib/qt6/plugins/platforms/libqwayland.so',
        '/usr/lib/qt6/plugins/kf6/kwindowsystem/KF6WindowSystemKWaylandPlugin.so',
        '/usr/lib/qt6/plugins/kf6/packagestructure/kwin_scripts.so',
    )]
    for path in programs:
        target = root / path.relative_to('/')
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(path, target)
    for name in ('/usr/share/dbus-1/session.conf', '/usr/share/glvnd/egl_vendor.d/50_mesa.json'):
        path = Path(name)
        target = root / path.relative_to('/')
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(path, target)
    for name in ('/etc/fonts', '/usr/share/fontconfig', '/usr/share/fonts/liberation', '/usr/share/X11/xkb', '/usr/share/kwin'):
        path = Path(name)
        if path.is_dir():
            shutil.copytree(path, root / path.relative_to('/'))
    xkb_default = Path('/usr/share/xkeyboard-config-2')
    if xkb_default.is_dir():
        (root / xkb_default.relative_to('/')).symlink_to('/usr/share/X11/xkb')
    (root / 'run').mkdir(exist_ok=True)
    (root / 'dev/shm').mkdir()
    with tempfile.TemporaryDirectory(prefix='hidpp-kwin-') as name:
        generated = Path(name)
        for kind, filename in (('client-header', 'xdg-shell.h'), ('private-code', 'xdg-shell.c')):
            subprocess.run(['wayland-scanner', kind, shell_protocol, generated / filename], check=True)
        client = root / 'usr/bin/hidpp-focus-game'
        subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-I', generated,
                        FIXTURES / 'macro_uinput_wayland_client.c', generated / 'xdg-shell.c',
                        '-o', client, '-lwayland-client'], check=True)
    shutil.copy2(client, root / 'usr/bin/hidpp-focus-other')
    return [*programs, client]


def build_initramfs(directory, binary, kernel_root, kernel_release, build, protocol, xorg_modules,
                    weston_runtime, shell_protocol, hidpp_assignment_read, hidpp_events_binary,
                    hidpp_macro_service, hidpp_profile_x11, hidpp_profile_kwin,
                    onboard_shift_write_binary, portal_test_binary, profile_lua_input, profile_gaming_keys, profile_mouse_buttons,
                    modern_pairing, legacy_pairing):
    root = directory / 'root'
    for name in ('dev', 'proc', 'sys', 'tmp', 'home', 'etc', 'usr/bin'):
        (root / name).mkdir(parents=True, exist_ok=True)
    (root / 'tmp').chmod(0o1777)
    (root / 'etc/passwd').write_text('root:x:0:0:root:/root:/bin/false\nqa:x:1000:1000:temporary user:/home/qa:/bin/false\n')
    (root / 'etc/group').write_text('root:x:0:\nqa:x:1000:\n')
    (root / 'fixture.json').write_text(json.dumps((build, protocol)))

    python = Path(sys.executable)
    helper = binary.with_name('logilux-audio')
    for source, name in [(binary, 'logilux'), (helper, 'logilux-audio'), (python, 'python3')]:
        staged = root / 'usr/bin' / name
        shutil.copy2(source, staged)
        staged.chmod(0o755)
    shutil.copy2(FIXTURES / 'macro_uinput_guest.py', root / 'macro_uinput_guest.py')

    stdlib = Path(sysconfig.get_paths()['stdlib'])
    guest_stdlib = root / stdlib.relative_to('/')
    shutil.copytree(stdlib, guest_stdlib, ignore=shutil.ignore_patterns(
        '__pycache__', 'test', 'tests', 'site-packages', 'config-*', 'ensurepip',
        'tkinter', 'idlelib', 'turtledemo', 'turtle.py', 'lib-dynload',
    ))
    dynamic = guest_stdlib / 'lib-dynload'
    dynamic.mkdir()
    extensions = []
    for name in ('_socket', '_struct', '_posixsubprocess', 'select', '_json', 'math', 'fcntl'):
        for extension in stdlib.glob(f'lib-dynload/{name}.*.so'):
            shutil.copy2(extension, dynamic / extension.name)
            extensions.append(extension)
    if profile_lua_input or profile_gaming_keys or profile_mouse_buttons:
        shutil.copy2(FIXTURES / 'profile_lua_input_guest.py', root / 'profile_lua_input_guest.py')
    desktop = stage_xorg(root, xorg_modules) if xorg_modules else []
    if weston_runtime:
        desktop = stage_weston(root, weston_runtime, shell_protocol)
    if hidpp_profile_x11:
        desktop = stage_hidpp_focus_desktop(root)
    if hidpp_profile_kwin:
        desktop = stage_hidpp_kwin(root, shell_protocol)
        (root / 'hidpp-kwin-profile').touch()
    if onboard_shift_write_binary:
        modules = ['hid_generic', 'uhid']
        guest = 'onboard_shift_write_guest.py'
        shutil.copy2(FIXTURES / guest, root / guest)
        subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-static',
                        FIXTURES / 'onboard_shift_write_fixture.c',
                        '-o', root / 'usr/bin/onboard-shift-write-fixture'], check=True)
        probe = root / 'usr/bin/onboard-shift-write-test'
        shutil.copy2(onboard_shift_write_binary, probe)
        probe.chmod(0o755)
        desktop.append(onboard_shift_write_binary)
    elif profile_gaming_keys or profile_mouse_buttons:
        modules = ['hid_generic', 'uhid', 'evdev', 'uinput']
        shutil.copy2(FIXTURES / 'profile_gaming_keys_guest.py', root / 'profile_gaming_keys_guest.py')
        shutil.copy2(FIXTURES / 'hidpp_claim_listener.py', root / 'hidpp_claim_listener.py')
        if profile_mouse_buttons:
            shutil.copy2(FIXTURES / 'profile_mouse_buttons_guest.py', root / 'profile_mouse_buttons_guest.py')
        subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-static',
                        FIXTURES / 'profile_gaming_keys_fixture.c',
                        '-o', root / 'usr/bin/profile-gaming-keys-fixture'], check=True)
    elif modern_pairing or legacy_pairing:
        modules = ['hid_generic', 'uhid']
        fixture = 'modern_pairing' if modern_pairing else 'legacy_pairing'
        shutil.copy2(FIXTURES / f'{fixture}_guest.py', root / 'hidpp_assignment_guest.py')
        if modern_pairing:
            shutil.copy2(FIXTURES / 'hidpp_claim_listener.py', root / 'hidpp_claim_listener.py')
        subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-static',
                        FIXTURES / f'{fixture}_fixture.c',
                        '-o', root / 'usr/bin/hidpp-assignment-fixture'], check=True)
        if legacy_pairing:
            # UHID emulates the reports. Expose a private USB-interface sysfs tree in the guest.
            for tool in ('mount', 'umount'):
                source = Path(shutil.which(tool)).resolve(strict=True)
                shutil.copy2(source, root / 'usr/bin' / tool)
                desktop.append(source)
    elif hidpp_assignment_read:
        modules = ['hid_generic', 'uhid']
        if hidpp_macro_service:
            modules.extend(('evdev', 'uinput'))
            (root / 'hidpp-macro-service').touch()
        shutil.copy2(FIXTURES / 'hidpp_assignment_guest.py', root / 'hidpp_assignment_guest.py')
        shutil.copy2(FIXTURES / 'hidpp_claim_listener.py', root / 'hidpp_claim_listener.py')
        subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-static',
                        FIXTURES / 'hidpp_assignment_fixture.c',
                        '-o', root / 'usr/bin/hidpp-assignment-fixture'], check=True)
    else:
        modules = ['evdev', 'uinput']
        if weston_runtime:
            modules.append('vkms')
    if portal_test_binary:
        guest = 'hidpp_portal_guest.py'
        shutil.copy2(FIXTURES / guest, root / guest)
        for source, target in (
            (portal_test_binary, root / 'usr/bin/logilux-portal-fixture'),
            (Path('/usr/bin/dbus-daemon'), root / 'usr/bin/dbus-daemon'),
            (Path('/usr/share/dbus-1/session.conf'), root / 'usr/share/dbus-1/session.conf'),
        ):
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
        desktop.extend([portal_test_binary, Path('/usr/bin/dbus-daemon')])
    if hidpp_events_binary:
        observer = root / 'usr/bin/hidpp-assignment-events'
        shutil.copy2(hidpp_events_binary, observer)
        observer.chmod(0o755)
        desktop.append(hidpp_events_binary)
    stage_libraries(root, [binary, helper, python, *extensions, *desktop])
    stage_modules(directory, root, kernel_root, kernel_release, modules)
    subprocess.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', '-static', '-I', directory,
                    FIXTURES / 'macro_uinput_init.c', '-o', root / 'init'], check=True)

    names = b'.\0' + b''.join(os.fsencode(str(path.relative_to(root))) + b'\0'
                              for path in sorted(root.rglob('*')))
    archive = subprocess.check_output(['cpio', '--null', '--create', '--format=newc',
                                       '--owner=0:0', '--quiet'], cwd=root, input=names)
    shutil.rmtree(root)
    initramfs = directory / 'initramfs.cpio.gz'
    with gzip.open(initramfs, 'wb', compresslevel=1) as stream:
        stream.write(archive)
    return initramfs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path, help='Built Logilux executable beside its audio helper')
    parser.add_argument('--version', required=True, help='Expected Logilux package version')
    parser.add_argument('--ipc', required=True, type=int, help='Expected Logilux IPC version')
    parser.add_argument('--kernel-release', default=os.uname().release, help='Installed Linux kernel release')
    parser.add_argument('--kernel-root', type=Path, default=Path('/'),
                        help='Root of an extracted kernel package with its module dependency index')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--xorg-module-dir', type=Path,
                         help='Also test a focused Xorg client using the dummy and evdev drivers in this directory')
    mode.add_argument('--weston-runtime', type=Path,
                         help='Verify Wayland discovery and delivery using Weston installed under this directory')
    mode.add_argument('--profile-lua-input', action='store_true',
                      help='Verify profile-script keyboard and pointer output using the guest evdev devices')
    mode.add_argument('--profile-mouse-buttons', action='store_true',
                      help='Verify concurrent keyboard and mouse Lua callbacks and recovery through emulated HID++')
    mode.add_argument('--profile-gaming-keys', action='store_true',
                      help='Verify saved-profile G/M callbacks and routing cleanup through emulated HID++')
    mode.add_argument('--hidpp-assignment-read', action='store_true',
                      help='Verify assignment reads and an independent event reader through guest hidraw')
    mode.add_argument('--modern-pairing', action='store_true',
                      help='Verify modern receiver inventory and guarded removal through guest hidraw')
    mode.add_argument('--legacy-pairing', action='store_true',
                      help='Verify legacy receiver fallback and guarded removal through guest hidraw')
    mode.add_argument('--onboard-shift-write-binary', type=Path,
                      help='Run the format-7 G-SHIFT edit and restore through guest hidraw')
    parser.add_argument('--hidpp-macro-service', action='store_true',
                        help='Also verify button-triggered macros through the candidate daemon and uinput')
    foreground = parser.add_mutually_exclusive_group()
    foreground.add_argument('--hidpp-profile-x11', action='store_true',
                            help='Also test HID++ profiles with private X11 windows')
    foreground.add_argument('--hidpp-profile-kwin', action='store_true',
                            help='Also test HID++ profiles in a private KWin Wayland session')
    mode.add_argument('--hidpp-text-portal-test', type=Path,
                      help='Run receiver text macros against the private portal in this Rust test executable')
    parser.add_argument('--hidpp-events-binary', type=Path,
                        help='Also verify the Rust observer using the hidpp_assignment_events example')
    parser.add_argument('--xdg-shell-protocol', type=Path,
                        default=Path('/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml'),
                        help='xdg-shell XML for the Weston or KWin guest')
    args = parser.parse_args()
    if args.hidpp_text_portal_test:
        args.hidpp_text_portal_test = args.hidpp_text_portal_test.resolve(strict=True)
        args.hidpp_assignment_read = True
        if args.hidpp_profile_x11 or args.hidpp_profile_kwin:
            parser.error('--hidpp-text-portal-test runs without a desktop')
    if args.hidpp_macro_service and not args.hidpp_assignment_read:
        parser.error('--hidpp-macro-service requires --hidpp-assignment-read')
    if (args.hidpp_profile_x11 or args.hidpp_profile_kwin) and not args.hidpp_macro_service:
        parser.error('--hidpp-profile-x11 and --hidpp-profile-kwin require --hidpp-macro-service')
    if (args.weston_runtime or args.hidpp_profile_kwin) and not args.xdg_shell_protocol.is_file():
        parser.error('Install wayland-protocols or pass the xdg-shell.xml path with --xdg-shell-protocol')
    if args.hidpp_events_binary and not args.hidpp_assignment_read:
        parser.error('--hidpp-events-binary requires --hidpp-assignment-read')
    if args.hidpp_events_binary:
        args.hidpp_events_binary = args.hidpp_events_binary.resolve(strict=True)
    if args.onboard_shift_write_binary:
        args.onboard_shift_write_binary = args.onboard_shift_write_binary.resolve(strict=True)
    kernel_root = args.kernel_root.resolve(strict=True)
    kernels = (kernel_root / 'usr/lib/modules' / args.kernel_release / 'vmlinuz',
               kernel_root / 'boot' / f'vmlinuz-{args.kernel_release}')
    kernel = next((kernel for kernel in kernels if os.access(kernel, os.R_OK)), None)
    if kernel is None:
        parser.error(f'No readable kernel image for {args.kernel_release}')
    if not os.access('/dev/kvm', os.R_OK | os.W_OK):
        parser.error('This isolated test requires access to /dev/kvm')
    binary = args.binary.resolve(strict=True)

    with tempfile.TemporaryDirectory(prefix='logilux-uinput-guest-') as name:
        # The outer scratch directory is private. The staged guest paths must
        # still be readable to its unprivileged daemon under a strict host umask.
        host_umask = os.umask(0o022)
        try:
            initramfs = build_initramfs(Path(name), binary, kernel_root, args.kernel_release,
                                         args.version, args.ipc, args.xorg_module_dir, args.weston_runtime,
                                         args.xdg_shell_protocol, args.hidpp_assignment_read,
                                         args.hidpp_events_binary, args.hidpp_macro_service,
                                         args.hidpp_profile_x11, args.hidpp_profile_kwin,
                                         args.onboard_shift_write_binary, args.hidpp_text_portal_test,
                                         args.profile_lua_input, args.profile_gaming_keys, args.profile_mouse_buttons,
                                         args.modern_pairing, args.legacy_pairing)
        finally:
            os.umask(host_umask)
        kernel_args = 'console=ttyS0 quiet rdinit=/init logilux_uinput_qa=1'
        if args.weston_runtime:
            kernel_args += ' i8042.nokbd i8042.noaux'
        # The KWin and Mesa libraries make a larger initramfs than the X11 suite.
        memory = '2048' if args.hidpp_profile_kwin else '1024' if args.hidpp_text_portal_test else '768'
        result = subprocess.run(
            ['qemu-system-x86_64', '-machine', 'q35,accel=kvm', '-cpu', 'host', '-smp', '2',
             '-m', memory, '-nodefaults', '-display', 'none', '-serial', 'stdio', '-monitor', 'none',
             '-nic', 'none', '-no-reboot', '-kernel', kernel, '-initrd', initramfs,
             '-append', kernel_args],
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, timeout=60,
        )
        print(result.stdout, end='')
        if result.returncode or 'LOGILUX_GUEST_EXIT=0' not in result.stdout.splitlines():
            return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
