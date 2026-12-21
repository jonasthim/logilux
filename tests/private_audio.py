#!/usr/bin/env python3
"""Run an explicit QA command against owned audio servers, without host hardware."""
import argparse
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


def enable_eq_policy(config, data, installed, packaged=None):
    """Install the additional component in the private session's search paths."""
    source = ROOT / 'packaging/wireplumber'
    script = data / 'wireplumber/scripts/logilux/eq-leases.lua'
    fragment = config / 'wireplumber.conf.d/51-logilux-eq.conf'
    files = [(source / fragment.name, fragment), (source / script.name, script)]
    if installed:
        # WIREPLUMBER_CONFIG_DIR points at an isolated configuration. Leave
        # the Lua script in the package's ordinary WirePlumber data directory.
        files = [(Path('/usr/share/wireplumber/wireplumber.conf.d') / fragment.name, fragment)]
    elif packaged is not None:
        files = [(packaged / 'wireplumber.conf.d' / fragment.name, fragment),
                 (packaged / 'scripts/logilux' / script.name, script)]
    for origin, destination in files:
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(origin, destination)


def wireplumber_configuration(destination, share=Path('/usr/share/wireplumber'), *, allow_legacy=False):
    """Prepare only inspected layouts; never edit the system/session configuration."""
    config = (share / 'wireplumber.conf').read_text()
    hardware = ('hardware.audio', 'hardware.bluetooth', 'hardware.video-capture')
    if all(f'{key} = required' in config for key in hardware):
        enabled = set(re.findall(r'(hardware\.[\w.-]+)\s*=\s*(?:required|optional)', config))
        if enabled - set(hardware):
            raise RuntimeError(f'Unknown WirePlumber hardware features: {enabled - set(hardware)}')
        for key in hardware:
            config = config.replace(f'{key} = required', f'{key} = disabled')
        destination.mkdir(parents=True, exist_ok=True)
        (destination / 'wireplumber.conf').write_text(config)
        return 'profiles', []

    components = set(re.findall(r'name\s*=\s*([^\s,}]+)\s*,\s*type\s*=\s*config/lua', config))
    if not allow_legacy or components != {'main.lua', 'policy.lua', 'bluetooth.lua'}:
        raise RuntimeError('Unknown WirePlumber configuration, or legacy QA lacks container isolation')
    monitors = {'alsa_monitor', 'v4l2_monitor', 'libcamera_monitor', 'bluez_monitor'}
    policy = {'default_access', 'device_defaults', 'stream_defaults', 'default_policy'}
    prepared = {}
    removed = set()
    for component in ('main', 'policy', 'bluetooth'):
        directory = share / f'{component}.lua.d'
        if not directory.is_dir():
            raise RuntimeError(f'Missing legacy WirePlumber component: {component}')
        for source in sorted(directory.glob('*.lua')):
            lines = []
            for line in source.read_text().splitlines(keepends=True):
                active = line.split('--', 1)[0].strip()
                if not re.search(r'\bfunction\s+', active):
                    calls = re.findall(r'\b(\w+)\.enable\s*\(\s*\)', active)
                    if set(calls) - monitors - policy:
                        raise RuntimeError(f'Unknown legacy hardware/policy enable call in {source.name}')
                    if set(calls) & monitors:
                        if not re.fullmatch(r'\w+\.enable\s*\(\s*\)\s*;?', active):
                            raise RuntimeError(f'Unknown legacy monitor startup syntax in {source.name}')
                        removed.update(calls)
                        continue
                lines.append(line)
            prepared[source.relative_to(share)] = ''.join(lines)
    if not {'alsa_monitor', 'v4l2_monitor', 'bluez_monitor'}.issubset(removed):
        raise RuntimeError('Legacy monitor startup layout is not recognized')
    destination.mkdir(parents=True, exist_ok=True)
    (destination / 'wireplumber.conf').write_text(config)
    for path, content in prepared.items():
        target = destination / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content)
    proofs = []
    for component in ('main', 'bluetooth'):
        marker = f'LOGILUX_QA_{component.upper()}_NO_MONITORS'
        proofs.append(marker)
        (destination / f'{component}.lua.d/zz-logilux-qa-proof.lua').write_text(
            'for name, _ in pairs(components) do\n'
            '  assert(not string.match(name, "^monitors/"), "QA forbids hardware monitors")\n'
            'end\n'
            f'print("{marker}")\n')
    return 'legacy-lua', proofs


def tool_version(tool, env):
    result = subprocess.run([tool, '--version'], env=env, capture_output=True, text=True, timeout=4)
    if result.returncode == 0 and result.stdout.strip():
        return result.stdout.strip().splitlines()[-1]
    # WP0.4.8 predates --version. Query the installed package, never invent a
    # version from its configuration layout or an operator-provided label.
    if tool == 'wireplumber':
        for manager, arguments in (
            ('dpkg-query', ['-W', '-f=${Version}', 'wireplumber']),
            ('rpm', ['-q', '--qf', '%{VERSION}-%{RELEASE}', 'wireplumber']),
            ('pacman', ['-Q', 'wireplumber']),
        ):
            if shutil.which(manager):
                version = subprocess.check_output([manager, *arguments], env=env, text=True, timeout=4).strip()
                if version:
                    return f'{version} ({manager})'
    raise RuntimeError(f'Cannot establish the installed version of {tool}')


def session_outcome(call, before, servers):
    after = None
    unchanged = None
    error = None
    try:
        after = [call("pactl", "get-default-sink"), call("pactl", "get-default-source")]
        unchanged = before == after
    except (OSError, subprocess.SubprocessError) as exc:
        error = str(exc)
    return dict(defaults_before=before, defaults_after=after,
                defaults_unchanged=unchanged, defaults_error=error,
                server_exit_codes={name: process.poll() for name, process in servers.items()})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=Path("target/private-audio"))
    parser.add_argument("--timeout", type=float, default=180)
    parser.add_argument("--wireplumber-filter-rules", type=Path)
    eq_policy = parser.add_mutually_exclusive_group()
    eq_policy.add_argument("--wireplumber-eq-leases", action="store_true")
    eq_policy.add_argument("--installed-wireplumber-eq-leases", action="store_true")
    eq_policy.add_argument("--packaged-wireplumber-eq-leases", type=Path, metavar="SHARE_DIR",
                           help="Use the WirePlumber component from an extracted package")
    parser.add_argument("--legacy-surround-policy", action="store_true",
                        help="Model the previous surround policy with its older marker and labels")
    parser.add_argument("--expect-wireplumber-restart", action="store_true")
    parser.add_argument("--single-cpu", action="store_true",
                        help="Constrain only this private audio case and its children to one available CPU")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("provide a test command after --")
    if args.legacy_surround_policy and not args.wireplumber_eq_leases:
        parser.error("--legacy-surround-policy requires --wireplumber-eq-leases")
    if args.single_cpu:
        os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="logilux-audio-qa-") as name:
        root = Path(name)
        root.chmod(0o700)
        for part in ("runtime", "config", "data", "state", "cache", "wp"):
            (root / part).mkdir(mode=0o700)
        # Legacy Lua setup is accepted only in an explicitly isolated container
        # without audio/camera device mounts; its loaded guards must also log proof.
        container = Path('/run/.containerenv').exists() or Path('/.dockerenv').exists()
        mounted_hardware = any(any(Path('/dev').glob(pattern)) for pattern in ('snd', 'video*', 'media*', 'v4l-subdev*'))
        allow_legacy = os.environ.get('LOGILUX_QA_ISOLATED_CONTAINER') == '1' and container and not mounted_hardware
        config_mode, config_proofs = wireplumber_configuration(root / 'wp', allow_legacy=allow_legacy)
        use_eq_policy = (args.wireplumber_eq_leases or args.installed_wireplumber_eq_leases
                         or args.packaged_wireplumber_eq_leases is not None)
        if use_eq_policy:
            if config_mode != 'profiles':
                parser.error("EQ lease tests require a WirePlumber 0.5 layout")
            enable_eq_policy(root / "wp", root / "data", args.installed_wireplumber_eq_leases,
                             args.packaged_wireplumber_eq_leases)
            if args.legacy_surround_policy:
                script = root / 'data/wireplumber/scripts/logilux/eq-leases.lua'
                content = script.read_text()
                for current, previous, count in (
                    ('logilux-in-place-surround-v5', 'logilux-in-place-surround-v4', 1),
                    ('logilux_surround_51_voicing', 'logilux_surround_51_lfe', 2),
                    ('logilux_surround_71_voicing', 'logilux_surround_71_lfe', 2),
                ):
                    assert content.count(current) == count
                    content = content.replace(current, previous)
                script.write_text(content)
        if args.wireplumber_filter_rules is not None:
            if config_mode != 'profiles':
                parser.error("--wireplumber-filter-rules requires a WirePlumber 0.5 layout")
            rules = json.loads(args.wireplumber_filter_rules.read_text())
            if not isinstance(rules, list):
                parser.error("--wireplumber-filter-rules requires a JSON array")
            fragments = root / 'wp/wireplumber.conf.d'
            fragments.mkdir(mode=0o700, exist_ok=True)
            (fragments / '90-logilux-qa.conf').write_text(
                'node.filter-graph.rules = ' + json.dumps(rules) + '\n')
        env = dict(os.environ, XDG_RUNTIME_DIR=str(root / "runtime"),
                   PIPEWIRE_RUNTIME_DIR=str(root / "runtime"), PIPEWIRE_REMOTE="pipewire-0",
                   PULSE_SERVER="unix:" + str(root / "runtime/pulse/native"),
                   XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state"),
                   XDG_DATA_HOME=str(root / "data"),
                   XDG_CACHE_HOME=str(root / "cache"), WIREPLUMBER_CONFIG_DIR=str(root / "wp"),
                   LOGILUX_PRIVATE_AUDIO="1")
        env.pop("LOGILUX_PRIVATE_EQ_LEASES", None)
        if use_eq_policy:
            env["LOGILUX_PRIVATE_EQ_LEASES"] = "1"
        # Do not let inherited host client/session configuration select a server.
        for key in ("PIPEWIRE_CONFIG_DIR", "PIPEWIRE_CONFIG_NAME", "PIPEWIRE_NODE",
                    "PIPEWIRE_PROPS", "PULSE_CLIENTCONFIG", "PULSE_COOKIE",
                    "WIREPLUMBER_PROFILE", "WIREPLUMBER_DATA_DIR", "DBUS_SESSION_BUS_ADDRESS", "PULSE_RUNTIME_PATH"):
            env.pop(key, None)
        children, logs = [], []
        servers = {}

        def spawn(argv, address=False, name=None):
            log = (args.out / ((name or Path(argv[0]).name) + ".log")).open("w")
            logs.append(log)
            child = subprocess.Popen(argv, env=env, stdout=subprocess.PIPE if address else log,
                                     stderr=log, start_new_session=True)
            children.append(child)
            servers[name or Path(argv[0]).name] = child
            return child

        def wait_socket(path):
            end = time.monotonic() + 5
            while not path.exists():
                if time.monotonic() >= end or any(p.poll() is not None for p in children):
                    raise RuntimeError(f"Private server did not create {path.name}")
                time.sleep(.02)

        def call(*argv):
            return subprocess.check_output(argv, env=env, text=True, timeout=4).strip()

        try:
            bus = spawn(["dbus-daemon", "--session", "--nofork", "--print-address=1"], address=True)
            if not select.select([bus.stdout], [], [], 5)[0]:
                raise RuntimeError("Private session bus did not start")
            env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().decode().strip()
            if not env["DBUS_SESSION_BUS_ADDRESS"].startswith("unix:"):
                raise RuntimeError("Private session bus returned an invalid address")
            spawn(["pipewire"])
            wait_socket(root / "runtime/pipewire-0")
            # Config/lua exposes print, not runtime-script Log. Line buffering
            # makes its guard proof observable before launching the test child.
            policy_command = ["stdbuf", "-oL", "wireplumber"] if config_proofs else ["wireplumber"]
            policy = spawn(policy_command, name="wireplumber")
            env["LOGILUX_PRIVATE_WP_PID"] = str(policy.pid)
            restart_request = root / "restart-wireplumber"
            if args.expect_wireplumber_restart:
                env["LOGILUX_PRIVATE_WP_RESTART"] = str(restart_request)
            pulse = spawn(["pipewire-pulse"])
            env["LOGILUX_PRIVATE_PULSE_PID"] = str(pulse.pid)
            wait_socket(root / "runtime/pulse/native")
            # Only fallback tests need a weak automatic output. Direct-policy
            # fixtures also use this sink as an explicit stream-move target.
            # With the previous policy loaded, its associated fixture keeps
            # the direct-test priority of 0. Keep the baseline preferred.
            baseline_priority = 100 if args.legacy_surround_policy else (0 if use_eq_policy else -200)
            call("pactl", "load-module", "module-null-sink", "sink_name=logilux_qa_baseline",
                 "rate=48000", "channels=2", "channel_map=front-left,front-right",
                 f"sink_properties=priority.session={baseline_priority}")
            end = time.monotonic() + 5
            while True:
                nodes = json.loads(call("pw-dump"))
                if any(n.get("type") == "PipeWire:Interface:Device" for n in nodes):
                    raise RuntimeError("Hardware device monitor unexpectedly active")
                names = []
                for node in nodes:
                    props = node.get("info", {}).get("props", {})
                    if props.get("media.class") in ("Audio/Sink", "Audio/Source"):
                        name = props.get("node.name", "")
                        if not name.startswith(("logilux_qa_baseline", "auto_null")):
                            raise RuntimeError("Unexpected initial audio node")
                        names.append(name)
                loaded = (args.out / 'wireplumber.log').read_text(errors='replace')
                if "logilux_qa_baseline" in names and all(marker in loaded for marker in config_proofs):
                    break
                if time.monotonic() >= end:
                    raise RuntimeError("Synthetic baseline did not register")
                time.sleep(.02)
            before = [call("pactl", "get-default-sink"), call("pactl", "get-default-source")]
            versions = {tool: tool_version(tool, env)
                        for tool in ("pipewire", "wireplumber", "pactl")}
            log = (args.out / "tests.log").open("w")
            logs.append(log)
            test = subprocess.Popen(command, env=env, stdout=log, stderr=log,
                                    start_new_session=True)
            children.append(test)
            restarted = False
            end = time.monotonic() + args.timeout
            while True:
                try:
                    remaining = max(end - time.monotonic(), 0)
                    result = test.wait(timeout=min(remaining, .05) if args.expect_wireplumber_restart else remaining)
                    break
                except subprocess.TimeoutExpired:
                    if time.monotonic() >= end:
                        result = None
                        break
                    if args.expect_wireplumber_restart and restart_request.is_file() and not restarted:
                        policy = servers["wireplumber"]
                        policy.kill()
                        if policy.wait(timeout=3) != -signal.SIGKILL:
                            raise RuntimeError("Owned WirePlumber did not stop for the restart test")
                        # A terminated process can still own registry globals
                        # until PipeWire handles the disconnect. Do not start
                        # the replacement while the old policy owns metadata.
                        retirement_deadline = time.monotonic() + 3
                        while 'Found "default" metadata ' in call("pw-metadata", "-l"):
                            if time.monotonic() >= retirement_deadline:
                                raise RuntimeError("The old policy registry did not retire")
                            time.sleep(.025)
                        # Match the 100 ms restart interval used by the stock
                        # WirePlumber systemd user service on our Arch host.
                        time.sleep(.1)
                        servers["wireplumber"] = spawn(policy_command, name="wireplumber-restarted")
                        restarted = True
            outcome = session_outcome(call, before, servers)
            receipt = dict(exit_code=result, timed_out=result is None, versions=versions,
                           cpu_affinity=sorted(os.sched_getaffinity(0)),
                           hardware_devices=0, wireplumber_config=config_mode,
                           configuration_proofs=config_proofs, command=command,
                           wireplumber_restarted=restarted, **outcome)
            (args.out / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
            if (result != 0 or outcome["defaults_unchanged"] is not True
                    or args.expect_wireplumber_restart != restarted
                    or any(code is not None for code in outcome["server_exit_codes"].values())):
                raise RuntimeError(f"Private audio test failed; inspect {args.out / 'tests.log'}")
            print("Private audio test passed; defaults unchanged and hardware monitors disabled.")
        finally:
            for child in reversed(children):
                if child.poll() is None:
                    os.killpg(child.pid, signal.SIGTERM)
            for child in reversed(children):
                try:
                    child.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait()
                if child.stdout is not None:
                    child.stdout.close()
            for log in logs:
                log.close()
    print("Owned servers, session bus and temporary runtime removed.")


if __name__ == "__main__":
    main()
