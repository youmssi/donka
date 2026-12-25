"""An OpenAI-compatible endpoint that answers every request with one recorded proposal.

The traces check (DNK-124) needs model calls, not good answers: `donka-admin authoring-eval`
against this endpoint makes real calls, each exported as a span, at no cost and without a model.

    python3 eval/traces/fake-model.py 8099 crates/authoring/tests/recorded/credit-good.json
"""

import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1])
with open(sys.argv[2], encoding="utf-8") as recorded:
    ANSWER = recorded.read()


class Model(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("content-length", "0"))
        asked = json.loads(self.rfile.read(length) or b"{}")
        body = json.dumps(
            {
                "id": "fake",
                "object": "chat.completion",
                "model": asked.get("model", "fake"),
                "choices": [
                    {
                        "index": 0,
                        "finish_reason": "stop",
                        "message": {"role": "assistant", "content": ANSWER},
                    }
                ],
                "usage": {"prompt_tokens": 1200, "completion_tokens": 400},
            }
        ).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


ThreadingHTTPServer(("127.0.0.1", PORT), Model).serve_forever()
