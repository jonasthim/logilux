import os
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
import sys
import signal
import time
from contextlib import closing
from unittest.mock import patch
from native_session import NativeSession, managed_x11_window

class FailedSession(unittest.TestCase):
    def test_running_client_does_not_hide_window_manager_failure(self):
        from unittest.mock import Mock

        session = NativeSession(Path('.'), Path('.'), 'x11', desktop=True)
        session.xvfb = Mock()
        session.xvfb.poll.return_value = None
        session.window_manager = Mock()
        session.window_manager.poll.return_value = 1
        app = Mock()
        app.poll.return_value = None

        with self.assertRaisesRegex(AssertionError, 'Private Openbox exited'):
            session.ensure_alive(app)

    def test_managed_client_is_found_through_multiple_frame_levels_without_ewmh(self):
        from Xlib import X, Xatom, display

        with tempfile.TemporaryDirectory(prefix='logilux-nested-client-') as name:
            state = Path(name)
            session = NativeSession(state, state, 'x11')
            try:
                session.start()
                with closing(display.Display(session.display)) as connection:
                    root = connection.screen().root
                    wm_state = connection.intern_atom('WM_STATE')
                    client_pid = connection.intern_atom('_NET_WM_PID')
                    window = root
                    for _ in range(3):
                        window = window.create_window(0, 0, 150, 100, 0, X.CopyFromParent)
                        window.map()
                    window.set_wm_name('Logilux')
                    window.change_property(wm_state, wm_state, 32, [1, 0])
                    window.change_property(client_pid, Xatom.CARDINAL, 32, [os.getpid()])
                    connection.sync()
                    found, _ = managed_x11_window(connection, root, os.getpid(), 'Logilux')
                    self.assertIsNotNone(found)
                    self.assertEqual(found.id, window.id)
                    unrelated, _ = managed_x11_window(connection, root, os.getpid() + 1, 'Logilux')
                    self.assertIsNone(unrelated)
                    window.delete_property(Xatom.WM_NAME)
                    window.change_property(connection.intern_atom('_NET_WM_NAME'),
                                           connection.intern_atom('UTF8_STRING'), 8, b'Logilux')
                    connection.sync()
                    self.assertIsNone(window.get_wm_name())
                    found, _ = managed_x11_window(connection, root, os.getpid(), 'Logilux')
                    self.assertIsNotNone(found)
                    self.assertEqual(found.id, window.id)
            finally:
                session.close()

    def test_app_tmp_is_private_to_each_session_not_an_inherited_shared_cache(self):
        with tempfile.TemporaryDirectory(prefix='logilux-session-tmp-') as name:
            root=Path(name);shared=root/'shared';shared.mkdir()
            sessions=[]
            try:
                with patch.dict(os.environ,{'TMPDIR':str(shared)}):
                    for index in range(2):
                        state=root/str(index);state.mkdir(mode=0o700)
                        session=NativeSession(state,state,'x11');sessions.append(session)
                        session.start()
                for session in sessions:
                    actual=Path(session.app_env['TMPDIR'])
                    self.assertEqual(actual,session.state/'tmp')
                    self.assertTrue(actual.is_dir())
                    self.assertEqual(actual.stat().st_mode&0o777,0o700)
                self.assertNotEqual(sessions[0].app_env['TMPDIR'],sessions[1].app_env['TMPDIR'])
            finally:
                for session in sessions:session.close()

    def test_cleanup_kills_owned_children_even_after_the_launcher_exits(self):
        for exited in (True,False):
            with self.subTest(launcher_already_exited=exited):
                # The child deliberately inherits ignored SIGTERM; cleanup must escalate.
                script='trap "" TERM; sleep 60 & echo $!; '
                script+='exit 0' if exited else 'trap "exit 0" TERM; wait'
                launcher=subprocess.Popen(['bash','-c',script],stdout=subprocess.PIPE,
                                          text=True,start_new_session=True)
                child=int(launcher.stdout.readline())
                try:
                    if exited:launcher.wait(timeout=3)
                    NativeSession.stop_process(launcher)
                    deadline=time.monotonic()+1
                    stat=Path(f'/proc/{child}/stat')
                    while time.monotonic()<deadline:
                        try:
                            status=stat.read_text().rsplit(')',1)[1].split()[0]
                        except (FileNotFoundError, ProcessLookupError):
                            break
                        if status=='Z':break
                        time.sleep(.02)
                    else:self.fail(f'Owned child {child} is still running after cleanup')
                    NativeSession.stop_process(launcher)  # Idempotent after the whole group retires.
                finally:
                    try:os.killpg(launcher.pid,signal.SIGKILL)
                    except ProcessLookupError:pass
                    launcher.wait(timeout=3);launcher.stdout.close()

    def test_ui_connection_failure_still_cleans_the_owned_session(self):
        root=Path(__file__).resolve().parents[1]
        with tempfile.TemporaryDirectory(prefix='logilux-ui-failure-') as name:
            output=Path(name)
            script='''
import json, os, runpy
from pathlib import Path
from unittest.mock import patch
from native_session import NativeSession
original=NativeSession.start
def start(session):
    result=original(session)
    Path(os.environ['LOGILUX_UI_OUT'], 'owned.json').write_text(json.dumps({'pids':[session.xvfb.pid],'state':str(session.state)}))
    return result
with patch.object(NativeSession, 'start', start), patch('Xlib.display.Display', side_effect=RuntimeError('Fixture connection failure')):
    runpy.run_path('tests/native_ui.py', run_name='__main__')
'''
            env=os.environ.copy()
            env.update(LOGILUX_UI_OUT=str(output),LOGILUX_UI_BACKEND='x11',
                       LOGILUX_UI_BINARY='/bin/false',PYTHONPATH=str(root/'tests'))
            long_tmp=output/('valid-tmp-'+'x'*95);long_tmp.mkdir()
            env['TMPDIR']=str(long_tmp)
            try:
                result=subprocess.run([sys.executable,'-c',script],cwd=root,env=env,
                                      capture_output=True,text=True,timeout=15)
                self.assertNotEqual(result.returncode,0)
                self.assertIn('Fixture connection failure',result.stderr)
                evidence=json.loads((output/'ui-fixture-result.json').read_text())
                self.assertTrue(evidence['state_removed'])
                self.assertFalse(evidence['completed'])
                for pid in json.loads((output/'owned.json').read_text())['pids']:
                    with self.assertRaises(ProcessLookupError):os.kill(pid,0)
            finally:
                # Only test-recorded processes, even when exercising a broken cleanup.
                if (output/'owned.json').exists():
                    import signal
                    for pid in json.loads((output/'owned.json').read_text())['pids']:
                        try:os.killpg(pid,signal.SIGTERM)
                        except ProcessLookupError:pass
                    import shutil
                    shutil.rmtree(json.loads((output/'owned.json').read_text())['state'],ignore_errors=True)

    def test_failed_window_manager_start_reaps_the_owned_display(self):
        with tempfile.TemporaryDirectory(prefix='logilux-resize-session-') as name:
            state=Path(name);state.chmod(0o700)
            before=len(list(Path('/proc/self/fd').iterdir()))
            session=NativeSession(state,state,'x11',desktop=True)
            try:
                with patch.dict(os.environ,{'LOGILUX_OPENBOX_BINARY':'/bin/false'}):
                    with self.assertRaisesRegex(RuntimeError,'window manager'):
                        session.start()
            finally:session.close()
            self.assertIsNotNone(session.xvfb.poll())
            self.assertEqual(len(list(Path('/proc/self/fd').iterdir())),before)

    def test_slow_display_start_waits_for_readiness_and_still_cleans_up(self):
        original = subprocess.Popen
        def start(args, **kwargs):
            if args[0] == 'Xvfb' and '-displayfd' in args:
                args = [sys.executable, '-c',
                        'import os,sys,time; time.sleep(5.2); os.execvp(sys.argv[1], sys.argv[1:])', *args]
            return original(args, **kwargs)
        with tempfile.TemporaryDirectory(prefix='logilux-slow-display-') as name:
            state = Path(name); state.chmod(0o700)
            session = NativeSession(state, state, 'x11')
            try:
                with patch('native_session.subprocess.Popen', side_effect=start):
                    session.start()
                self.assertRegex(session.display, r'^:[0-9]+$')
                self.assertIsNone(session.xvfb.poll())
            finally:
                session.close()
            self.assertIsNotNone(session.xvfb.poll())

    def test_incomplete_display_announcement_times_out_and_reaps_the_owned_process(self):
        original = subprocess.Popen
        def start(args, **kwargs):
            if args[0] == 'Xvfb' and '-displayfd' in args:
                args = [sys.executable, '-c', 'import os,time; os.write(1,b"9"); time.sleep(60)']
            return original(args, **kwargs)
        with tempfile.TemporaryDirectory(prefix='logilux-partial-display-') as name:
            state = Path(name); state.chmod(0o700)
            session = NativeSession(state, state, 'x11')
            began = time.monotonic()
            try:
                with patch('native_session.subprocess.Popen', side_effect=start), patch('native_session.DISPLAY_START_TIMEOUT', .15, create=True):
                    with self.assertRaisesRegex((AssertionError, RuntimeError), 'display'):
                        session.start()
            finally:
                session.close()
            self.assertLess(time.monotonic() - began, 2.)
            self.assertIsNotNone(session.xvfb.poll())

    def test_failed_compositor_start_reaps_the_already_started_display(self):
        with tempfile.TemporaryDirectory(prefix='logilux-session-test-') as name:
            state=Path(name);state.chmod(0o700)
            before=len(list(Path('/proc/self/fd').iterdir()))
            session=NativeSession(state,state,'wayland')
            with patch.dict(os.environ,{'LOGILUX_WESTON_BINARY':'/bin/false'}):
                with self.assertRaises(subprocess.CalledProcessError):session.start()
            self.assertIsNotNone(session.xvfb.poll())
            session.close()  # A second cleanup must also be harmless.
            self.assertEqual(len(list(Path('/proc/self/fd').iterdir())),before)

if __name__=='__main__':unittest.main()
