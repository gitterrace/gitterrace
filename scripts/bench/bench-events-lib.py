#!/usr/bin/env python3
"""The bench's held /events client: the read loop that must not spin. Imported, not run."""

from __future__ import annotations

import contextlib
import http.client
import socket
import socketserver
import sys
import threading
import time
from typing import Any


def drain(readline: Any, stop: threading.Event) -> int:
    """Reads lines until `stop`, the peer closes or the socket is closed under it. A closed
    stream reads b"" at once, so looping on it spins a core and the bench measures its own
    client. Returns the lines read. The socket blocks (see Held), so a quiet stream is waited on
    and never times out: a timed out SocketIO raises on every later read, which is the spin."""
    n = 0
    while not stop.is_set():
        try:
            line = readline()
        except OSError:
            break
        if not line:
            break
        n += 1
    return n


class Held:
    """One /events client held open. The connect and the headers get `timeout`, then the socket
    blocks for good. close() shuts the socket, which wakes a read blocked on a quiet stream."""

    def __init__(self, host: str, port: int, path: str, timeout: float = 5) -> None:
        self.stop = threading.Event()
        self.sock: socket.socket | None = None
        self.conn = http.client.HTTPConnection(host, port, timeout=timeout)
        self.thread = threading.Thread(target=self.run, args=(path,), daemon=True)
        self.thread.start()

    def run(self, path: str) -> None:
        try:
            self.conn.request("GET", path)
            # Kept before getresponse: a response without a length closes conn.sock there.
            self.sock = self.conn.sock
            resp = self.conn.getresponse()
            if self.sock is not None:
                self.sock.settimeout(None)
            drain(resp.fp.readline, self.stop)
        except OSError:
            pass

    def close(self) -> None:
        self.stop.set()
        sock = self.sock
        if sock is not None:
            with contextlib.suppress(OSError):
                sock.shutdown(socket.SHUT_RDWR)
        self.conn.close()
        self.thread.join(2)


def silent_server() -> tuple[socketserver.TCPServer, int]:
    """A local server that answers /events with headers and then sends nothing."""

    class H(socketserver.StreamRequestHandler):
        def handle(self) -> None:
            self.rfile.readline()
            self.wfile.write(b"HTTP/1.0 200 OK\r\nContent-Type: text/event-stream\r\n\r\n")
            self.wfile.flush()
            with contextlib.suppress(OSError):
                self.request.recv(1)

    srv = socketserver.ThreadingTCPServer(("127.0.0.1", 0), H)
    srv.daemon_threads = True
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv, srv.server_address[1]


def held_test() -> bool:
    """Against a real socket that stays silent longer than the timeout, the client is still
    connected, it burns almost no CPU, and close() ends it at once. A client left on the
    timeout disconnects after the first quiet period."""
    srv, port = silent_server()
    try:
        h = Held("127.0.0.1", port, "/events", timeout=0.3)
        cpu = time.process_time()
        time.sleep(1.2)
        alive = h.thread.is_alive()
        calm = time.process_time() - cpu < 0.3
        t = time.perf_counter()
        h.close()
        return alive and calm and not h.thread.is_alive() and time.perf_counter() - t < 1
    finally:
        srv.shutdown()
        srv.server_close()


def drain_test() -> bool:
    """A closed stream ends the loop at its first empty read (the old loop never would), a
    read on a closed socket ends it too, and lines are counted up to the close."""
    calls = [0]

    def closed() -> bytes:
        calls[0] += 1
        if calls[0] > 1000:
            raise AssertionError("spun on a closed stream")
        return b""

    try:
        ended = drain(closed, threading.Event()) == 0 and calls[0] == 1
    except AssertionError:
        ended = False
    lines = iter([b"a\n", b"b\n", b""])
    counted = drain(lambda: next(lines), threading.Event()) == 2

    def broken() -> bytes:
        raise OSError("cannot read from timed out object")

    return ended and counted and drain(broken, threading.Event()) == 0 and held_test()


if __name__ == "__main__":
    good = drain_test()
    print("events self-test", "ok" if good else "FAILED")
    sys.exit(0 if good else 1)
