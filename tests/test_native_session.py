import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from native_session import NativeSession

class FailedSession(unittest.TestCase):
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
