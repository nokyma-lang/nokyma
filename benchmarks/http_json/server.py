import http.server
import json
import threading

seq = 0

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        global seq
        if self.path == "/__stop":
            body = json.dumps({"ok": True, "seq": seq}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            threading.Thread(target=self.server.shutdown, daemon=True).start()
            return
        seq += 1
        body = json.dumps({"ok": True, "seq": seq}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

def main():
    srv = http.server.HTTPServer(("127.0.0.1", 18993), Handler)
    print("READY", flush=True)
    srv.serve_forever()

if __name__ == "__main__":
    main()
