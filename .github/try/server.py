# Serves a folder on this machine, also from the middle of a file. Anything under /slow comes at 200 KB a second.
import http.server, os, re, time, urllib.parse
class H(http.server.BaseHTTPRequestHandler):
    def do_HEAD(self): self.do_GET()
    def do_GET(self):
        name = urllib.parse.unquote(self.path).replace('/slow/', '/').lstrip('/')
        if not os.path.isfile(name): return self.send_error(404)
        size = os.path.getsize(name); m = re.match(r'bytes=(\d+)-(\d*)', self.headers.get('Range', ''))
        a, b = (int(m[1]), int(m[2] or size - 1)) if m else (0, size - 1)
        self.send_response(206 if m else 200); self.send_header('Accept-Ranges', 'bytes'); self.send_header('Content-Type', 'video/mp4')
        if m: self.send_header('Content-Range', f'bytes {a}-{b}/{size}')
        self.send_header('Content-Length', b - a + 1); self.end_headers()
        if self.command == 'HEAD': return
        with open(name, 'rb') as f:
            f.seek(a); left = b - a + 1
            while left and (piece := f.read(min(20000, left))):
                self.wfile.write(piece); left -= len(piece)
                if '/slow/' in self.path: time.sleep(.1)
http.server.ThreadingHTTPServer(('127.0.0.1', 8000), H).serve_forever()
