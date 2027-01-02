"""Client contract tests. The native control never contributes application results."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import http_application as app


class HttpApplication(unittest.TestCase):
    def test_oracle_rejects_bad_status_sequence_length_and_duplicate_headers(self):
        headers = [("Content-Type", "application/json"), ("Connection", "close"),
                   ("Content-Length", "19"), ("X-Content-Type-Options", "nosniff")]
        body = b'{"ok":true,"seq":1}'
        app.verify(200, headers, body, 1)
        for status, fields, data in [(500, headers, body), (200, headers, body[:-2] + b"2}"),
                                     (200, headers + headers[:1], body), (200, headers[:2], body),
                                     (200, headers, body + b" ")]:
            with self.assertRaises(ValueError):
                app.verify(status, fields, data, 1)

    def test_blocker_cannot_pass_strict_mode(self):
        with patch.object(app, "target", return_value={"declared_support": "blocked"}):
            with self.assertRaisesRegex(RuntimeError, "http_accept_req"):
                app.measure(1, 2, True)

    def test_control_exercises_native_link_and_client(self):
        # Exercise the native harness independently of #304. Never replace the
        # application in measure() or record this control as parity evidence.
        with tempfile.TemporaryDirectory() as directory:
            control = Path(directory) / "control.nk"
            control.write_text("""
struct Response { ok: Bool, seq: Int }
fn main(net: NetCap) -> Int {
    let srv = http_listen(net, "127.0.0.1:18991")
    print("READY")
    let mut seq = 0
    let mut active = true
    while active {
        match http_accept_once(srv) {
            HttpInbound::HttpReq(_m, path, _t, _b, reply) => {
                if path == "/__stop" { active = false } else { seq = seq + 1 }
                reply |> http_json(200, Response { ok: true, seq: seq })
            },
        }
    }
    return seq
}
""")
            with patch.object(app, "SOURCE", control):
                result = app.measure(2, 2, True)
            self.assertEqual([row["order"] for row in result["raw"]],
                             [["vm", "native"], ["native", "vm"]])
            for row in result["raw"]:
                for key in ["frontend", "ir", "bytecode_lower", "native_emit", "compile_link"]:
                    self.assertGreater(row["ns"][key], 0)


if __name__ == "__main__":
    unittest.main()
