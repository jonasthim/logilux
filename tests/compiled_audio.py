#!/usr/bin/env python3
"""Run the same compiled native/app audio tests on a second private runtime stack."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess

LEGACY_MICROPHONE = 'legacy_export_recovery_does_not_depend_on_optional_source_properties'

# Explicit functional contract: no guarded child entry and no zero-test successes.
EXPECTED = {'native_capture_helper': ['capture_monitor_receives_normalized_stereo_as_raw_mono',
                           'capture_sources_keep_channel_mapping_and_stop_on_source_replacement',
                           'auxiliary_capture_keeps_pcm_and_stops_on_source_replacement',
                           'capture_backpressure_is_bounded_and_does_not_leave_a_live_stream',
                           'missing_capture_source_never_emits_readiness_or_pcm'],
 'native_playback_helper': ['helper_proves_route_transfers_stereo_and_stops_on_same_name_target_replacement',
                            'auxiliary_playback_proves_stereo_pcm_and_stops_on_target_replacement',
                            'helper_drains_complete_eof_and_rejects_a_truncated_stereo_frame',
                            'missing_target_never_announces_ready_and_has_a_bounded_failure'],
 'native_source_helper': ['source_drains_without_recorders_and_survives_attach_detach',
                          'idle_source_eof_is_bounded_and_bad_samples_fail_closed',
                          'source_keeps_live_pcm_with_large_and_changed_server_quanta'],
 'playback_route': ['a_prevalidated_target_is_not_resolved_again_by_name_after_replacement',
                    'processed_stereo_updates_keep_export_and_microphone_then_stop_to_silence',
                    'target_replacement_stops_job_without_falling_back_to_an_alternate',
                    'blocked_audio_server_keeps_recovery_records_without_delaying_worker_stop',
                    'playback_reports_monitor_error_while_cleanup_is_still_running',
                    'playback_survives_single_monitor_timeouts_on_the_same_export',
                    'startup_faults_share_one_deadline_and_preserve_unconfirmed_cleanup',
                    'process_crash_stops_playback_and_next_start_recovers_only_its_state',
                    'blocked_playback_child_is_reaped_without_stranding_export'],
 'playback_service': ['a_disconnected_device_cannot_start_eq_or_allocate_an_export',
                      'exported_stereo_presentation_changes_live_pcm_without_replacing_the_output',
                      'saved_surround_formats_render_directional_pcm_and_require_restart',
                      'saved_surround_formats_fall_back_after_the_late_helper_releases',
                      'a_connected_device_rejects_an_unassociated_output_before_allocating_audio',
                      'queued_start_rejects_a_replacement_with_the_same_output_name',
                      'private_service_uses_saved_revision_preserves_mic_and_stops_deleted_owner',
                      'replacement_during_audio_inventory_cannot_receive_the_old_profile',
                      'service_preflight_and_worker_share_the_original_five_second_deadline',
                      'failed_start_exposes_pending_cleanup_and_stop_retries_without_stopping_microphone',
                      'private_daemon_restart_recovers_playback_export_and_keeps_saved_profile'],
 'voice_route': ['daemon_crash_kills_capture_and_restart_cleans_owned_export',
                 'service_explains_virtual_microphone_when_direct_policy_is_missing',
                 'deleting_the_processing_profile_stops_capture_even_when_another_is_active',
                 'synthetic_pcm_reaches_processed_microphone_and_stop_removes_it',
                 'restart_keeps_one_consumer_and_rejects_bad_replacements',
                 'service_restart_tracks_saved_profile_and_preserves_output_on_rejection',
                 'native_source_loss_fails_the_job_and_backpressure_stop_reaps_both_helpers',
                 LEGACY_MICROPHONE,
                 'blocked_control_server_keeps_voice_stop_bounded_and_removes_native_source'],
 'linked_audio_profiles': [
    'service::tests::linked_microphone_changes_processing_without_replacing_capture_or_source',
    'service::tests::manual_microphone_start_rejects_a_replacement_with_the_same_name',
    'service::tests::linked_playback_switches_live_audio_without_recreating_route_and_restores',
 ]}
RETIREMENT_SUITE = 'microphone_retirement'
SUITES = (*EXPECTED, RETIREMENT_SUITE)
PLAYBACK_RECOVERY = {
    'stereo': 'direct_stereo_eq_recovers_the_last_applied_curve_after_policy_restart',
    'surround-51': 'direct_surround_51_recovers_the_last_applied_curve_after_policy_restart',
    'surround-71': 'direct_surround_71_recovers_the_last_applied_curve_after_policy_restart',
    'surround-old-policy': 'automatic_surround_exports_when_only_previous_policy_is_loaded',
}
EXPECTED_IN_PLACE = {
    RETIREMENT_SUITE: ['native_audio::effect_controls::tests::retirement_rereads_only_the_matching_stored_receipt'],
    'playback_route': ['direct_eq_stops_on_output_replacement_and_allows_explicit_retry'],
    'playback_service': [
        'service_runs_stereo_eq_on_the_selected_pipewire_sink_without_a_virtual_output',
        'direct_stereo_presentation_changes_live_pcm_without_replacing_the_output',
        'earbuds_can_start_and_stop_stereo_eq_on_their_original_output',
        'direct_eq_stop_verifies_a_graph_left_by_a_crashed_helper',
        'saved_surround_formats_use_existing_multichannel_streams_and_update_live',
        'direct_surround_retains_its_curve_after_graph_rate_changes',
        'direct_surround_accepts_51_side_channels_on_the_original_output',
        'direct_surround_can_start_before_a_player_opens_the_headset',
        'direct_surround_releases_a_replaced_output_and_allows_restart',
    ],
    'voice_route': ['service_applies_saved_microphone_profiles_on_the_original_input'],
}

IN_PLACE_CASES = {test: suite for suite, tests in EXPECTED_IN_PLACE.items() for test in tests}
assert len(IN_PLACE_CASES) == sum(map(len, EXPECTED_IN_PLACE.values()))


def run_isolated_in_place(args):
    """Give every direct-audio contract its own real server and deadline."""
    driver = Path(__file__).resolve()
    results = []
    reference = json.loads(args.compare_receipt.read_text())
    for test, suite in IN_PLACE_CASES.items():
        directory = args.receipt.parent / test
        receipt = directory / 'compiled-inputs.json'
        command = ['python3', str(driver.with_name('private_audio.py')), '--out', str(directory),
                   '--timeout', '240', '--wireplumber-eq-leases', '--',
                   'python3', str(driver), '--in-place', '--in-place-case', test,
                   '--artifacts', str(args.artifacts), '--build-root', str(args.build_root),
                   '--receipt', str(receipt), '--compare-receipt', str(args.compare_receipt)]
        result = subprocess.run(command)
        log = directory / 'tests.log'
        if log.is_file():
            print(log.read_text(), end='', flush=True)
        if result.returncode == 0:
            evidence = json.loads(receipt.read_text())
            compare_inputs(evidence['inputs'], reference)
            assert evidence['results'] == [{'suite': suite, 'exit_code': 0, 'expected': 1,
                                            'tests': [test], 'passed': 1}], ('Incomplete case', test)
        results.append({'suite': suite, 'test': test, 'exit_code': result.returncode})
        args.receipt.parent.mkdir(parents=True, exist_ok=True)
        args.receipt.write_text(json.dumps({'inputs': reference['inputs'], 'results': results}, indent=2) + '\n')
    assert all(row['exit_code'] == 0 for row in results), 'Isolated direct audio cases failed'


def compare_inputs(inputs, reference):
    assert inputs == reference["inputs"], "Audio stacks did not execute identical compiled inputs"

def validate_summary(output, expected):
    summaries = re.findall(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;", output)
    assert len(summaries) == 1, ("Missing or ambiguous test summary", summaries)
    assert tuple(map(int, summaries[0])) == (expected, 0, 0), ("Incomplete audio acceptance", summaries)



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--artifacts', type=Path, required=True)
    parser.add_argument('--receipt', type=Path, required=True)
    parser.add_argument('--build-root', type=Path, default=Path('/build'))
    parser.add_argument('--compare-receipt', type=Path, help='Require identical old-stack inputs before execution')
    parser.add_argument('--in-place', action='store_true', help='Run the service tests that need Logilux WirePlumber policy')
    parser.add_argument('--isolated-in-place', action='store_true',
                        help='Run each direct-audio case in an independent private server')
    parser.add_argument('--in-place-case', choices=tuple(IN_PLACE_CASES),
                        help='Select one direct-audio case inside its private server')
    parser.add_argument('--playback-recovery', choices=tuple(PLAYBACK_RECOVERY),
                        help='Run one playback recovery or previous-policy case in its private server')
    parser.add_argument('--legacy-microphone', choices=('all', 'skip', 'only'), default='all',
                        help='Run the retained legacy microphone fixture in a separate private server')
    args = parser.parse_args()
    if args.isolated_in_place:
        if args.in_place or args.in_place_case or args.playback_recovery or args.legacy_microphone != 'all' or not args.compare_receipt:
            parser.error('--isolated-in-place requires a reference receipt and no other suite selector')
        return run_isolated_in_place(args)
    if args.in_place_case and (not args.in_place or args.playback_recovery):
        parser.error('--in-place-case requires --in-place and no playback recovery selector')
    if args.playback_recovery and not args.in_place:
        parser.error('--playback-recovery requires --in-place')
    if args.in_place and args.legacy_microphone != 'all':
        parser.error('--legacy-microphone requires the fallback suite')
    assert os.environ.get('LOGILUX_PRIVATE_AUDIO') == '1', 'Use tests/private_audio.py'
    assert os.environ.get('XDG_RUNTIME_DIR', '').startswith('/tmp/logilux-audio-qa-')
    assert (os.environ.get('LOGILUX_PRIVATE_EQ_LEASES') == '1') == args.in_place, (
        'Use --in-place with the private WirePlumber policy'
    )
    binaries = {}
    for line in args.artifacts.read_text().splitlines():
        row = json.loads(line)
        target = row.get('target', {})
        name = target.get('name')
        if row.get('reason') != 'compiler-artifact' or not row.get('executable'):
            continue
        if target.get('kind') == ['lib'] and name == 'logilux' and row.get('profile', {}).get('test'):
            name = 'linked_audio_profiles'
        elif target.get('kind') == ['bin'] and name == 'logilux-audio' and row.get('profile', {}).get('test'):
            name = RETIREMENT_SUITE
        elif target.get('kind') != ['test'] or name not in EXPECTED or name == 'linked_audio_profiles':
            continue
        assert name not in binaries, ('Duplicate compiled test', name)
        path = Path(row['executable'])
        # Cargo's artifact JSON is authoritative; supported toolchains place tests
        # in debug/deps or debug/build/<package>/<hash>/out. Keep either inside
        # this selected build root, then require the exact functional inventory.
        assert path.is_absolute() and path.resolve().is_relative_to(args.build_root.resolve() / 'debug'), ('Test executable outside selected build', str(path))
        assert path.is_file() and not path.is_symlink() and os.access(path, os.X_OK)
        binaries[name] = path
    assert set(binaries) == set(SUITES), ('Missing compiled tests', set(SUITES) - set(binaries))
    inputs = {name: {'path': str(path), 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
              for name, path in binaries.items()}
    for name in ('logilux', 'logilux-audio'):
        path = args.build_root / 'debug' / name
        assert path.is_file() and not path.is_symlink()
        inputs[name] = {'path': str(path), 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
    if args.compare_receipt:
        compare_inputs(inputs, json.loads(args.compare_receipt.read_text()))
    results = []
    args.receipt.parent.mkdir(parents=True, exist_ok=True)
    expected = EXPECTED_IN_PLACE if args.in_place else EXPECTED
    if args.in_place_case:
        expected = {IN_PLACE_CASES[args.in_place_case]: [args.in_place_case]}
    if args.playback_recovery:
        expected = {'playback_service': [PLAYBACK_RECOVERY[args.playback_recovery]]}
    if args.legacy_microphone == 'only':
        expected = {'voice_route': [LEGACY_MICROPHONE]}
    elif args.legacy_microphone == 'skip':
        expected = dict(EXPECTED, voice_route=[name for name in EXPECTED['voice_route']
                                               if name != LEGACY_MICROPHONE])
    for name, test_names in expected.items():
        command = [str(binaries[name]), '--ignored']
        env = os.environ.copy()
        if args.in_place or args.legacy_microphone == 'only':
            command += ['--exact', *test_names]
        elif name == 'linked_audio_profiles':
            command += ['--exact', *test_names]
            env['LOGILUX_QA_PLAYBACK_HELPER'] = inputs['logilux-audio']['path']
        else:
            command += ['--skip', 'embedded_audio_service_entry']
            if name == 'playback_service':
                for recovery_test in PLAYBACK_RECOVERY.values():
                    command += ['--skip', recovery_test]
            if name == 'voice_route' and args.legacy_microphone == 'skip':
                command += ['--skip', LEGACY_MICROPHONE]
            for in_place_test in EXPECTED_IN_PLACE.get(name, []):
                command += ['--skip', in_place_test]
        listing = subprocess.run(command + ['--list', '--format', 'terse'], capture_output=True, text=True, check=True, env=env)
        names = [line.removesuffix(': test') for line in listing.stdout.splitlines() if line.endswith(': test')]
        assert len(names) == len(set(names)) and set(names) == set(test_names), ('Incorrect functional test inventory', name, names)
        result = subprocess.run(command + ['--test-threads=1', '--nocapture', '--format', 'pretty'], capture_output=True, text=True, env=env)
        print(result.stdout, end='', flush=True)
        print(result.stderr, end='', flush=True)
        row = {'suite': name, 'exit_code': result.returncode, 'expected': len(names), 'tests': sorted(names), 'passed': 0}
        results.append(row)
        if result.returncode == 0:
            validate_summary(result.stdout, len(names))
            row['passed'] = len(names)
        args.receipt.write_text(json.dumps({'inputs': inputs, 'results': results}, indent=2) + '\n')
        print(json.dumps(results[-1]), flush=True)
    assert all(row['exit_code'] == 0 and row['passed'] == row['expected'] for row in results), 'Compiled audio suite failed'


if __name__ == '__main__':
    main()
