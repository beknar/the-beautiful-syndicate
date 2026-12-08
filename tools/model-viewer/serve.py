"""Local three.js viewer for the game's glTF models and their animation clips.

    python tools/model-viewer/serve.py [--port 8765] [--open]

Serves the viewer page, a JSON list of every .glb/.gltf under the project's
assets/ folder (gitignored third-party exports included), and those files.
Binds to 127.0.0.1 only: the third-party bytes must not leave this machine.
"""

import argparse
import json
import mimetypes
import webbrowser
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlparse

VIEWER_DIR = Path(__file__).resolve().parent
ASSETS_DIR = VIEWER_DIR.parent.parent / "assets"
MODEL_SUFFIXES = {".glb", ".gltf"}

mimetypes.add_type("model/gltf-binary", ".glb")
mimetypes.add_type("model/gltf+json", ".gltf")
mimetypes.add_type("text/javascript", ".js")


def list_models() -> list[dict]:
    models = []
    for path in sorted(ASSETS_DIR.rglob("*")):
        if path.suffix.lower() in MODEL_SUFFIXES and path.is_file():
            rel = path.relative_to(ASSETS_DIR).as_posix()
            models.append({"path": rel, "bytes": path.stat().st_size})
    return models


def inside(root: Path, candidate: Path) -> bool:
    try:
        candidate.resolve().relative_to(root.resolve())
        return True
    except ValueError:
        return False


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(VIEWER_DIR), **kwargs)

    def do_GET(self):
        route = unquote(urlparse(self.path).path)
        if route == "/api/models":
            body = json.dumps(list_models()).encode()
            self.send_response(HTTPStatus.OK)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)
            return
        if route.startswith("/assets/"):
            # glTF files reference textures and .bin buffers by relative path,
            # so the whole assets tree is served, never anything above it.
            target = ASSETS_DIR / route[len("/assets/"):]
            if not inside(ASSETS_DIR, target) or not target.is_file():
                self.send_error(HTTPStatus.NOT_FOUND)
                return
            data = target.read_bytes()
            kind = mimetypes.guess_type(target.name)[0] or "application/octet-stream"
            self.send_response(HTTPStatus.OK)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if route in ("/", "/index.html"):
            return super().do_GET()
        self.send_error(HTTPStatus.NOT_FOUND)

    def log_message(self, fmt, *args):
        if "/api/" not in self.path:
            super().log_message(fmt, *args)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--open", action="store_true", help="open the viewer in a browser")
    args = parser.parse_args()
    if not ASSETS_DIR.is_dir():
        raise SystemExit(f"assets folder not found at {ASSETS_DIR}")
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    url = f"http://127.0.0.1:{args.port}/"
    print(f"Model viewer at {url} ({len(list_models())} models under {ASSETS_DIR})")
    if args.open:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
