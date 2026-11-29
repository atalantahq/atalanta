#!/usr/bin/env python3
# SPDX-FileCopyrightText: the Atalanta authors
# SPDX-License-Identifier: AGPL-3.0-only

"""A tiny TLS server for Atalanta's local TLS smoke test.

Usage: python3 fixture_server.py <port> <cert.pem> <key.pem>

Serves only on 127.0.0.1:
  GET  /json            -> {"status":"ok","items":[{"sku":"A1","qty":2}]}
  POST /echo            -> the JSON body echoed back
  GET  /item/<id>       -> {"id":"<id>","name":"widget <id>"}
  anything else         -> 404 {"error":"not found"}

Every response carries `X-Atalanta-Fixture: tls` so the suite can assert a
header. The server prints one line per request to stdout so the smoke script
can watch it.
"""

from __future__ import annotations

import json
import ssl
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from typing import Optional


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def _send(self, code: int, body: object, extra: Optional[dict] = None) -> None:
        if isinstance(body, (dict, list)):
            payload = json.dumps(body).encode()
            ctype = "application/json"
        elif isinstance(body, str):
            payload = body.encode()
            ctype = "text/plain; charset=utf-8"
        else:
            payload = body
            ctype = "application/octet-stream"
        headers = {"Content-Type": ctype, "X-Atalanta-Fixture": "tls"}
        if extra:
            headers.update(extra)
        self.send_response(code)
        for k, v in headers.items():
            self.send_header(k, str(v))
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def do_GET(self) -> None:
        if self.path == "/json":
            self._send(200, {"status": "ok", "items": [{"sku": "A1", "qty": 2}, {"sku": "B2", "qty": 1}]})
        elif self.path.startswith("/item/"):
            item = self.path[len("/item/"):]
            self._send(200, {"id": item, "name": f"widget {item}"})
        else:
            self._send(404, {"error": "not found"})

    def do_POST(self) -> None:
        if self.path == "/echo":
            length = int(self.headers.get("Content-Length", "0") or "0")
            raw = self.rfile.read(length)
            try:
                body = json.loads(raw.decode()) if raw else {}
            except Exception:
                body = {"raw": raw.decode(errors="replace")}
            self._send(200, {"echo": body})
        else:
            self._send(404, {"error": "not found"})

    def log_message(self, fmt, *args) -> None:
        sys.stderr.write(f"[fixture] {self.address_string()} - {fmt % args}\n")
        sys.stderr.flush()


def main() -> None:
    if len(sys.argv) != 4:
        sys.stderr.write("usage: fixture_server.py <port> <cert.pem> <key.pem>\n")
        sys.exit(2)
    port = int(sys.argv[1])
    cert, key = sys.argv[2], sys.argv[3]

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)

    server = HTTPServer(("127.0.0.1", port), Handler)
    server.socket = ctx.wrap_socket(server.socket, server_side=True)
    print(f"listening on 127.0.0.1:{port}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
