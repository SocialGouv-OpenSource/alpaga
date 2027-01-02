# Branche jetable (#1489) : sert la page comme le moteur, sans rien laisser au cache du disque.
import functools, http.server, sys
class Page(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[2])), functools.partial(Page, directory=sys.argv[1])).serve_forever()
