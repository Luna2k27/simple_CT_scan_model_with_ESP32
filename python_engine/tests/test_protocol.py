from __future__ import annotations

import io
import json
import sys
import unittest
from pathlib import Path

SRC_DIR = Path(__file__).resolve().parents[1] / "src"
sys.path.insert(0, str(SRC_DIR))

from scanner_engine.worker import run_worker  # noqa: E402


class WorkerProtocolTests(unittest.TestCase):
    def test_initialize_and_shutdown_handshake(self) -> None:
        requests = "\n".join(
            [
                json.dumps(
                    {
                        "id": "req-1",
                        "command": "initialize_engine",
                        "protocol_version": "1.0",
                        "payload": {},
                    }
                ),
                json.dumps(
                    {
                        "id": "req-2",
                        "command": "shutdown",
                        "protocol_version": "1.0",
                        "payload": {},
                    }
                ),
            ]
        )
        stdin = io.StringIO(requests + "\n")
        stdout = io.StringIO()

        exit_code = run_worker(stdin=stdin, stdout=stdout)
        self.assertEqual(exit_code, 0)

        lines = [json.loads(line) for line in stdout.getvalue().strip().splitlines()]
        self.assertEqual(len(lines), 2)
        self.assertTrue(lines[0]["ok"])
        self.assertEqual(lines[0]["event"], "engine_initialized")
        self.assertEqual(lines[0]["payload"]["protocol_version"], "1.0")
        self.assertTrue(lines[1]["ok"])
        self.assertEqual(lines[1]["event"], "engine_shutdown")


if __name__ == "__main__":
    unittest.main()
