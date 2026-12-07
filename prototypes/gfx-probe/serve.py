# Serves the probe page and logs each browser's report to reports.log.
import http.server, os, datetime
os.chdir(os.path.dirname(os.path.abspath(__file__)))
class H(http.server.SimpleHTTPRequestHandler):
    def do_POST(self):
        n=min(int(self.headers.get('Content-Length',0)),8192); body=self.rfile.read(n).decode('utf-8','replace')
        with open('reports.log','a') as f: f.write(f"--- {datetime.datetime.now():%H:%M:%S}\n{body}\n")
        self.send_response(204); self.end_headers()
http.server.ThreadingHTTPServer(('0.0.0.0',8790),H).serve_forever()
