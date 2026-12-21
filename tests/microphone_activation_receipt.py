#!/usr/bin/env python3
"""Measure graph readback and audio only in a disposable PipeWire session."""
import argparse
import array
from contextlib import nullcontext
import copy
import errno
import fcntl
import json
import mmap
import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import threading
import uuid

from in_place_audio import capture_command, command, effect_lease, endpoints, node_record, running_client, set_graph
from microphone_leases import input_fixture, voice_config
from microphone_release_handoff import spectrum, wait_for

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('graph', type=Path)
parser.add_argument('--expect-props', action=argparse.BooleanOptionalAction, required=True)
parser.add_argument('--observe-activation', action='store_true')
parser.add_argument('--lease-helper', type=Path)
args = parser.parse_args()
assert os.environ['LOGILUX_PRIVATE_AUDIO'] == '1'
runtime = Path(os.environ['PIPEWIRE_RUNTIME_DIR'])
assert runtime.parent.name.startswith('logilux-audio-qa-')
graphs = args.graph.read_text().splitlines()
config = json.loads(graphs[0])
plugin = config['nodes'][0]
graph_id = uuid.uuid4()
instance = 'logilux_microphone_' + graph_id.hex
plugin.update(name=instance, plugin='liblogilux_pipewire_dsp')
plugin['control'].update(character=3, bv_limiter_boost=0)
controls = frozenset(plugin['control'])
source = 'logilux_qa_unreadable_props_source'
name = 'logilux_qa_unreadable_props_recorder'

# Start the dynamics stages with transparent settings, then edit each scalar.
DYNAMICS_EDITS = [
    ('noise_gate_threshold', 'bv_gate_threshold', -80., -45.),
    ('noise_gate_max_attenuation', 'bv_gate_attenuation', 0., -35.),
    ('noise_gate_attack', 'bv_gate_attack', 5., 1.),
    ('noise_gate_release', 'bv_gate_release', 200., 60.),
    ('noise_gate_hold_time', 'bv_gate_hold', 50., 100.),
    ('compressor_threshold', 'bv_compressor_threshold', 0., -30.),
    ('compressor_ratio', 'bv_compressor_ratio', 1., 8.),
    ('compressor_pre_gain', 'bv_compressor_pre_gain', 0., 6.),
    ('compressor_post_gain', 'bv_compressor_post_gain', 0., 6.),
    ('compressor_attack', 'bv_compressor_attack', 5., 1.),
    ('compressor_release', 'bv_compressor_release', 130., 60.),
]

BAND_EDITS = [
    (stage, field, f'bv_{stage}_{control}', initial, updated)
    for stage, center, next_center in [('de_popper', 120., 500.), ('de_esser', 4500., 6000.)]
    for field, control, initial, updated in [
        ('frequency', 'hz', center, next_center),
        ('width', 'width', 1., 4.),
        ('max_attenuation', 'attenuation', 0., -3.),
        ('attack', 'attack', 1., 40.),
        ('release', 'release', 80., 250.),
        ('threshold', 'threshold', 0., -30.),
    ]
]


class ActivationProbe:
    def __init__(self):
        self.names = graphs[2].split(",")
        assert set(self.names) == controls, self.names
        # repr(C) layout of the prototype activation mapping on x86-64.
        length = 12 + 4 * len(self.names)
        size = (length + 7) // 8 * 8
        self.fd = os.memfd_create('logilux-test-microphone-activation', os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING)
        os.ftruncate(self.fd, size)
        fcntl.fcntl(self.fd, fcntl.F_ADD_SEALS, fcntl.F_SEAL_SEAL | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_GROW)
        self.mapping = mmap.mmap(self.fd, size)
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.bind('\0logilux-microphone-level-v2-' + graph_id.hex)
        self.socket.listen(3)
        self.socket.settimeout(0.1)
        self.connections = 0
        self.stopped = threading.Event()
        self.thread = threading.Thread(target=self.share, daemon=True)
        self.thread.start()
        plugin['control']['control_version'] = 2
        words = struct.unpack('>8h', graph_id.bytes)
        plugin['control'].update({f'meter_{i}': value for i, value in enumerate(words)})

    def share(self):
        while not self.stopped.is_set():
            try:
                peer, _ = self.socket.accept()
            except TimeoutError:
                continue
            with peer:
                _, uid, _ = struct.unpack('3i', peer.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
                assert uid == os.geteuid(), uid
                self.connections += 1
                peer.sendmsg([b'\x02'], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', [self.fd]))])

    def read(self):
        generation, = struct.unpack_from('=Q', self.mapping, 0)
        if generation & 1:
            return None
        live = bool(self.mapping[8])
        payload = self.mapping[12:12 + 4 * len(self.names)]
        end, = struct.unpack_from('=Q', self.mapping, 0)
        return (generation, live, payload) if generation == end else None

    def verify(self, settings, previous):
        expected = struct.pack(f'={len(self.names)}f', *(settings[key] for key in self.names))

        def confirmed():
            value = self.read()
            if value and value[0] > previous and value[1] and value[2] == expected:
                return value[0]

        return wait_for(confirmed, 'DSP did not confirm the requested settings')

    def verify_removed(self, previous):
        def withdrawn():
            value = self.read()
            if value and value[0] > previous and not value[1]:
                return value[0]

        return wait_for(withdrawn, 'DSP did not withdraw its activation')

    def __enter__(self):
        return self

    def close_server(self):
        if not self.stopped.is_set():
            self.stopped.set()
            self.thread.join()
            self.socket.close()

    def __exit__(self, *_):
        self.close_server()
        self.mapping.close()
        os.close(self.fd)


recorder = [*capture_command(source), f'--property=node.name={name}']


def dsp_is_active():
    with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as probe:
        try:
            probe.bind('\0logilux-microphone-active-v1-' + graph_id.hex)
        except OSError as error:
            if error.errno == errno.EADDRINUSE:
                return True
            raise
        return False


def defaults():
    return [command('pactl', f'get-default-{kind}') for kind in ('sink', 'source')]


def measure(recording, effect, carrier):
    for _ in range(5):
        levels = spectrum(recording, (375, 305, 445))
        if effect == 'robot' and min(levels['305.00'], levels['445.00']) > 0.25 * carrier:
            return levels
        if effect == 'dry' and max(levels['305.00'], levels['445.00']) < 0.05 * carrier:
            assert levels['375.00'] > 0.90 * carrier, levels
            return levels
    raise AssertionError((effect, carrier, levels))


def measure_eq_gain(recording, baseline, carrier):
    for _ in range(5):
        levels = measure(recording, 'robot', carrier)
        if all(1.40 < levels[hz] / baseline[hz] < 1.75 for hz in ('305.00', '445.00')):
            return levels
    raise AssertionError(('EQ boost did not reach recorder', baseline, levels))


def enumerated(node, kind):
    reply = command('pw-cli', 'enum-params', str(node), kind)
    observed = {control for control in controls if f'"{instance}:{control}"' in reply}
    return observed


def verify_helper_lease(helper):
    with input_fixture(runtime, source, 'aux0'):
        selected = node_record(source)['info']['props']['object.serial']
        spec = dict(source=dict(source=source, node=source, serial=int(selected), monitor=False,
                                layout='AuxMono'),
                    graph=graph_id.hex, config={**voice_config(0.), 'character': 'robot'},
                    report_cookie=True, receipt_required=True)
        answer = ' yes' if args.expect_props else ' receipt'
        assert command(helper, 'probe-mic', json.dumps(spec)).endswith(answer)
        original_endpoints, original_defaults = endpoints(), defaults()
        with tempfile.TemporaryFile(dir=runtime) as recording, running_client(recorder, stdout=recording):
            base = spectrum(recording, (375, 305, 445))
            assert base['375.00'] > 3000, base
            stream = node_record(name)['info']['props']['object.serial']
            missing = subprocess.run([helper, 'start-mic', json.dumps(spec)], capture_output=True,
                                     text=True, timeout=4)
            assert missing.returncode != 0 and 'DSP readback is unavailable' in missing.stderr, missing
            assert not dsp_is_active()
            with ActivationProbe() as probe:
                with effect_lease(helper, 'start-mic', spec) as lease:
                    robot = measure(recording, 'robot', base['375.00'])
                    initial, active, _ = probe.read()
                    assert initial > 0 and active and dsp_is_active()
                    updated = {**spec, 'config': {**voice_config(6.), 'character': 'robot'}}
                    connections = probe.connections
                    assert command(helper, 'set-mic', json.dumps(updated)) == 'Verified'
                    for _ in range(5):
                        boosted = measure(recording, 'robot', base['375.00'])
                        if 1.85 < boosted['305.00'] / robot['305.00'] < 2.10:
                            break
                    else:
                        raise AssertionError(('boosted update did not reach recorder', robot, boosted))
                    revised, active, payload = probe.read()
                    assert revised == initial + 2 and active
                    assert probe.connections == connections + 1, 'The boost edit activated another processor'
                    expected = dict(zip(probe.names, struct.unpack(f'={len(probe.names)}f', payload)))
                    assert expected['bv_limiter_boost'] == 6.
                    limiter_generations = [revised]
                    limiter = updated['config']['blue_voice']['hard_limiter']
                    for field, value in [('attack', 1.), ('release', 60.)]:
                        connections = probe.connections
                        limiter[field] = value
                        assert command(helper, 'set-mic', json.dumps(updated)) == 'Verified'
                        expected[f'bv_limiter_{field}'] = value
                        generation = probe.verify(expected, revised)
                        assert generation == revised + 2
                        assert probe.connections == connections + 1, f'The limiter {field} edit activated another processor'
                        revised = generation
                        limiter_generations.append(generation)
                    noise_spec = copy.deepcopy(updated)
                    noise = noise_spec['config']['blue_voice']['noise_reduction']
                    noise.update(enabled=True, max_attenuation=-10.)
                    eq = noise_spec['config']['blue_voice']['multi_band_eq']
                    eq['enabled'] = True
                    eq['low_band_filter'].update(frequency=300., gain=0., q=1.)
                    eq['mid_band_filter']['gain'] = 0.
                    eq['high_band_filter']['gain'] = 0.
                    assert command(helper, 'set-mic', json.dumps(noise_spec)) == 'Verified'
                    noise_generation, active, payload = probe.read()
                    assert active and noise_generation > revised
                    expected = dict(zip(probe.names, struct.unpack(f'={len(probe.names)}f', payload)))
                    assert expected['bv_noise_attenuation'] == -10.
                    connections = probe.connections
                    noise['max_attenuation'] = -20.
                    assert command(helper, 'set-mic', json.dumps(noise_spec)) == 'Verified'
                    expected['bv_noise_attenuation'] = -20.
                    revised = probe.verify(expected, noise_generation)
                    assert revised == noise_generation + 2
                    assert probe.connections == connections + 1, 'The edit activated another processor'
                    noise_generations = [revised]
                    for field, value in [('sensitivity', 25.), ('bias', 0.5), ('release', 800.)]:
                        connections = probe.connections
                        noise[field] = value
                        assert command(helper, 'set-mic', json.dumps(noise_spec)) == 'Verified'
                        expected[f'bv_noise_{field}'] = value
                        generation = probe.verify(expected, revised)
                        assert generation == revised + 2
                        assert probe.connections == connections + 1, f'The {field} edit activated another processor'
                        revised = generation
                        noise_generations.append(generation)
                    flat = measure(recording, 'robot', base['375.00'])
                    noise_revised = revised
                    connections = probe.connections
                    eq['low_band_filter'].update(frequency=375., gain=4., q=2.)
                    assert command(helper, 'set-mic', json.dumps(noise_spec)) == 'Verified'
                    expected.update(bv_eq_low_hz=375., bv_eq_low_db=4., bv_eq_low_q=2.)
                    revised = probe.verify(expected, noise_revised)
                    assert revised == noise_revised + 2
                    assert probe.connections == connections + 1, 'The EQ edit activated another processor'
                    eq_boosted = measure_eq_gain(recording, flat, base['375.00'])
                    eq_revised = revised

                    # Isolate the high-pass and exercise both sides of the
                    # dry boundary on the same 48 kHz microphone and recorder.
                    hp_spec = {**spec, 'config': voice_config(0.)}
                    hp_spec['config']['blue_voice']['hard_limiter']['enabled'] = False
                    highpass = hp_spec['config']['blue_voice']['high_pass_filter']
                    assert command(helper, 'set-mic', json.dumps(hp_spec)) == 'Verified'
                    revised, active, payload = probe.read()
                    assert active and revised > eq_revised
                    expected = dict(zip(probe.names, struct.unpack(f'={len(probe.names)}f', payload)))
                    dry_hp = spectrum(recording, (50, 375))
                    assert dry_hp['50.00'] > 500
                    hp_generations = []
                    hp_levels = []
                    for enabled, cutoff in [(True, 250.), (True, 60.), (False, 60.)]:
                        connections = probe.connections
                        highpass.update(enabled=enabled, frequency=cutoff)
                        assert command(helper, 'set-mic', json.dumps(hp_spec)) == 'Verified'
                        expected.update(bv_high_pass=float(enabled), bv_high_pass_hz=cutoff)
                        generation = probe.verify(expected, revised)
                        assert generation == revised + 2
                        assert probe.connections == connections + 1, 'The high-pass edit activated another processor'
                        hp_generations.append(generation)
                        hp_levels.append(spectrum(recording, (50, 375)))
                        revised = generation
                    high, low, dry_again = hp_levels
                    assert 0.15 < high['50.00'] / dry_hp['50.00'] < 0.25, hp_levels
                    assert 0.58 < low['50.00'] / dry_hp['50.00'] < 0.72, hp_levels
                    assert 0.98 < dry_again['50.00'] / dry_hp['50.00'] < 1.02, hp_levels
                    dynamics_spec = copy.deepcopy(hp_spec)
                    dynamics = dynamics_spec['config']['blue_voice']['gating_compressor']
                    dynamics.update(noise_gate_enabled=True, compressor_enabled=True)
                    dynamics.update({field: initial for field, _, initial, _ in DYNAMICS_EDITS})
                    assert command(helper, 'set-mic', json.dumps(dynamics_spec)) == 'Verified'
                    revised, active, payload = probe.read()
                    assert active and revised > hp_generations[-1]
                    expected = dict(zip(probe.names, struct.unpack(f'={len(probe.names)}f', payload)))
                    dynamics_generations = []
                    for field, control, _, value in DYNAMICS_EDITS:
                        connections = probe.connections
                        dynamics[field] = value
                        assert command(helper, 'set-mic', json.dumps(dynamics_spec)) == 'Verified'
                        expected[control] = value
                        generation = probe.verify(expected, revised)
                        assert generation == revised + 2
                        assert probe.connections == connections + 1, f'The {field} edit activated another processor'
                        revised = generation
                        dynamics_generations.append(generation)
                    bands_spec = copy.deepcopy(hp_spec)
                    bands = bands_spec['config']['blue_voice']
                    for stage in ('de_popper', 'de_esser'):
                        bands[stage]['enabled'] = True
                    for stage, field, _, initial, _ in BAND_EDITS:
                        bands[stage][field] = initial
                    assert command(helper, 'set-mic', json.dumps(bands_spec)) == 'Verified'
                    revised, active, payload = probe.read()
                    assert active and revised > dynamics_generations[-1]
                    expected = dict(zip(probe.names, struct.unpack(f'={len(probe.names)}f', payload)))
                    band_generations = []
                    for stage, field, control, _, value in BAND_EDITS:
                        connections = probe.connections
                        bands[stage][field] = value
                        assert command(helper, 'set-mic', json.dumps(bands_spec)) == 'Verified'
                        expected[control] = value
                        generation = probe.verify(expected, revised)
                        assert generation == revised + 2
                        assert probe.connections == connections + 1, f'The {stage} {field} edit activated another processor'
                        revised = generation
                        band_generations.append(generation)
                    lease_cookie = lease.server_cookie
                probe.verify_removed(revised)
                assert command(helper, 'verify-mic-detached',
                               json.dumps({**spec, 'server_cookie': lease_cookie})) == 'Detached'
                restored = measure(recording, 'dry', base['375.00'])
            assert not dsp_is_active()
            assert node_record(name)['info']['props']['object.serial'] == stream
            assert node_record(source)['info']['props']['object.serial'] == selected
            assert endpoints() == original_endpoints and defaults() == original_defaults
            print(json.dumps(dict(dry=base, robot=robot, boosted=boosted, restored=restored,
                                  live_limiter_generations=limiter_generations,
                                  live_noise_generation=noise_revised, live_noise_generations=noise_generations,
                                  live_noise_mapping_connections=1,
                                  live_eq_generation=eq_revised, live_eq_mapping_connections=1,
                                  flat=flat, eq_boosted=eq_boosted,
                                  highpass_generations=hp_generations, highpass_levels=hp_levels,
                                  highpass_dry=dry_hp,
                                  dynamics_generations=dynamics_generations,
                                  band_generations=band_generations,
                                  same_recorder=True, same_source=True,
                                  endpoints_and_defaults_unchanged=True)), flush=True)


if args.lease_helper:
    verify_helper_lease(args.lease_helper)
    raise SystemExit(0)


with (ActivationProbe() if args.observe_activation else nullcontext()) as probe:
    with input_fixture(runtime, source, 'aux0'):
        original_endpoints, original_defaults = endpoints(), defaults()
        endpoint = node_record(source)
        target = endpoint['id']
        serial = endpoint['info']['props']['object.serial']
        with tempfile.TemporaryFile(dir=runtime) as recording, running_client(recorder, stdout=recording):
            base = spectrum(recording, (375, 305, 445))
            assert base["375.00"] > 3000, base
            stream = node_record(name)['info']['props']['object.serial']
            try:
                set_graph(target, json.dumps(config, separators=(',', ':')))
                robot = measure(recording, 'robot', base['375.00'])
                initial_activation = probe.verify(plugin['control'], 0) if probe else None
                props = enumerated(target, 'Props')
                info = enumerated(target, 'PropInfo')
                assert info == controls, (info, controls - info)
                assert props == (controls if args.expect_props else set()), (props, controls - props)
                boosted_graph = copy.deepcopy(config)
                boosted_graph['nodes'][0]['control']['bv_limiter_boost'] = 6
                set_graph(target, json.dumps(boosted_graph, separators=(',', ':')))
                for _ in range(5):
                    boosted = measure(recording, 'robot', base['375.00'])
                    if 1.85 < boosted['305.00'] / robot['305.00'] < 2.10:
                        break
                else:
                    raise AssertionError(('boosted update did not reach recorder', robot, boosted))
                updated_activation = probe.verify(boosted_graph['nodes'][0]['control'], initial_activation) if probe else None
                assert enumerated(target, 'PropInfo') == controls
                assert enumerated(target, 'Props') == props
                live_noise_activation = None
                live_limiter_generations = []
                live_dynamics_generations = []
                live_band_generations = []
                live_eq_activation = None
                if probe:
                    assert dsp_is_active()
                    noise_graph = copy.deepcopy(boosted_graph)
                    noise_controls = noise_graph['nodes'][0]['control']
                    noise_controls.update(blue_voice=1, bv_noise_reduction=1, bv_noise_attenuation=-10.,
                                          bv_eq=1, bv_eq_low_hz=300., bv_eq_low_db=0., bv_eq_low_q=1.,
                                          bv_eq_mid_db=0., bv_eq_high_db=0., bv_gate=1., bv_compressor=1.)
                    noise_controls.update({control: initial for _, control, initial, _ in DYNAMICS_EDITS})
                    noise_controls.update(bv_de_popper=1., bv_de_esser=1.)
                    noise_controls.update({control: initial for _, _, control, initial, _ in BAND_EDITS})
                    set_graph(target, json.dumps(noise_graph, separators=(',', ':')))
                    noise_activation = probe.verify(noise_controls, updated_activation)
                    probe.close_server()
                    assert dsp_is_active(), 'Stopping the meter server hid the working DSP'
                    command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                        'params': [f'{instance}:bv_noise_attenuation', -20.]}))
                    noise_controls['bv_noise_attenuation'] = -20.
                    live_noise_activation = probe.verify(noise_controls, noise_activation)
                    assert live_noise_activation == noise_activation + 2, 'The edit replaced its DSP instance'
                    assert dsp_is_active(), 'Live attenuation lost its existing graph'
                    for field, value in [('sensitivity', 25.), ('bias', 0.5), ('release', 800.)]:
                        control = f'bv_noise_{field}'
                        command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                            'params': [f'{instance}:{control}', value]}))
                        noise_controls[control] = value
                        generation = probe.verify(noise_controls, live_noise_activation)
                        assert generation == live_noise_activation + 2
                        assert dsp_is_active(), f'Live {field} lost its existing graph'
                        live_noise_activation = generation
                    generation = live_noise_activation
                    for field, value in [('attack', 1.), ('release', 60.), ('boost', 3.), ('boost', 6.)]:
                        control = f'bv_limiter_{field}'
                        command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                            'params': [f'{instance}:{control}', value]}))
                        noise_controls[control] = value
                        updated = probe.verify(noise_controls, generation)
                        assert updated == generation + 2
                        assert dsp_is_active(), f'Live limiter {field} lost its existing graph'
                        generation = updated
                        live_limiter_generations.append(generation)
                    flat = measure(recording, 'robot', base['375.00'])
                    eq_edit = dict(bv_eq_low_hz=375., bv_eq_low_db=4., bv_eq_low_q=2.)
                    command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                        'params': [item for name, value in eq_edit.items() for item in (f'{instance}:{name}', value)]}))
                    noise_controls.update(eq_edit)
                    live_eq_activation = probe.verify(noise_controls, generation)
                    assert live_eq_activation == generation + 2, 'The EQ edit replaced its DSP instance'
                    assert dsp_is_active(), 'Live EQ lost its existing graph'
                    eq_boosted = measure_eq_gain(recording, flat, base['375.00'])
                    highpass_generation = live_eq_activation
                    for hp_enabled, hp_cutoff in [(1., 250.), (1., 60.), (0., 60.)]:
                        hp_edit = dict(bv_high_pass=hp_enabled, bv_high_pass_hz=hp_cutoff)
                        command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                            'params': [item for name, value in hp_edit.items() for item in (f'{instance}:{name}', value)]}))
                        noise_controls.update(hp_edit)
                        generation = probe.verify(noise_controls, highpass_generation)
                        assert generation == highpass_generation + 2
                        assert dsp_is_active(), 'Live high-pass lost its existing graph'
                        highpass_generation = generation
                    measure(recording, 'robot', base['375.00'])
                    generation = highpass_generation
                    for field, control, _, value in DYNAMICS_EDITS:
                        command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                            'params': [f'{instance}:{control}', value]}))
                        noise_controls[control] = value
                        updated = probe.verify(noise_controls, generation)
                        assert updated == generation + 2
                        assert dsp_is_active(), f'Live {field} lost its existing graph'
                        generation = updated
                        live_dynamics_generations.append(generation)
                    for stage, field, control, _, value in BAND_EDITS:
                        command('pw-cli', 'set-param', str(target), 'Props', json.dumps({
                            'params': [f'{instance}:{control}', value]}))
                        noise_controls[control] = value
                        updated = probe.verify(noise_controls, generation)
                        assert updated == generation + 2
                        assert dsp_is_active(), f'Live {stage} {field} lost its existing graph'
                        generation = updated
                        live_band_generations.append(generation)
                    orphaned = copy.deepcopy(boosted_graph)
                    orphaned['nodes'][0]['control']['bv_limiter_boost'] = 3
                    set_graph(target, json.dumps(orphaned, separators=(',', ':')))
                    measure(recording, 'dry', base['375.00'])
                    wait_for(lambda: not dsp_is_active(), 'An ownerless graph reactivated its DSP')
            finally:
                set_graph(target, None)
            restored = measure(recording, 'dry', base['375.00'])
            cleared_activation = probe.verify_removed(updated_activation) if probe else None
            if probe:
                wait_for(lambda: not dsp_is_active(), 'DSP activity survived graph removal')
            remaining_info = enumerated(target, 'PropInfo')
            remaining_props = enumerated(target, 'Props')
            assert node_record(name)['info']['props']['object.serial'] == stream
            assert node_record(source)['info']['props']['object.serial'] == serial
            assert endpoints() == original_endpoints and defaults() == original_defaults
            print(json.dumps(dict(profile_controls=len(controls), props=len(props), propinfo=len(info),
                                props_after_remove=len(remaining_props), propinfo_after_remove=len(remaining_info),
                                dry=base, robot=robot, boosted=boosted, restored=restored,
                                activations=[initial_activation, updated_activation, cleared_activation],
                                visible_without_meter_server=probe is not None,
                                live_noise_activation=live_noise_activation,
                                live_limiter_generations=live_limiter_generations,
                                live_dynamics_generations=live_dynamics_generations,
                                live_band_generations=live_band_generations,
                                live_eq_activation=live_eq_activation,
                                live_highpass_activation=highpass_generation if probe else None,
                                eq_boosted=eq_boosted if probe else None,
                                reactivation_without_owner_is_dry=probe is not None,
                                same_recorder=True, same_source=True, endpoints_and_defaults_unchanged=True)),
                  flush=True)
