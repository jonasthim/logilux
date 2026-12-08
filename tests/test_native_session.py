import os
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
import sys
from unittest.mock import patch
from native_session import NativeSession

class FailedSession(unittest.TestCase):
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
