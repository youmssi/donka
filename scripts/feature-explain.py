#!/usr/bin/env python3
"""Controlled language model for disposable live feature tests.

Explanations carry the decision in <decision>…</decision> and are answered by the case's mode.
Authoring requests (proposals and questions to the assistant) carry `[case:<id>]` in what the person
typed and get the answers recorded for that case with PUT /cases/<id> {"answers": [...]}, in turn,
the last one again once they run out.
"""

import json
import os
import re
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

CASES = {}
LOCK = threading.Lock()
MODES = {"success", "unavailable", "declined", "unreadable"}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        # Request bodies may hold the synthetic privacy probes; never print them.
        pass

    def reply(self, status, body):
        data = json.dumps(body, ensure_ascii=False).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def body(self):
        size = int(self.headers.get("Content-Length", "0"))
        if not 0 < size <= 1024 * 1024:
            raise ValueError("invalid body size")
        return json.loads(self.rfile.read(size))

    def do_GET(self):
        if self.path == "/health":
            return self.reply(200, {"ready": True})
        if self.path.startswith("/cases/"):
            with LOCK:
                case = CASES.get(self.path.removeprefix("/cases/"), {"calls": []})
                return self.reply(200, case)
        self.reply(404, {"error": "not found"})

    def do_PUT(self):
        try:
            body = self.body()
            answers = body.get("answers")
            valid_answers = isinstance(answers, list) and answers and all(isinstance(a, str) for a in answers)
            if not self.path.startswith("/cases/") or (body.get("mode") not in MODES and not valid_answers):
                return self.reply(400, {"error": "invalid case"})
            with LOCK:
                case = CASES.setdefault(self.path.removeprefix("/cases/"), {"calls": []})
                if body.get("mode") in MODES:
                    case["mode"] = body["mode"]
                if valid_answers:
                    case["answers"] = answers
            self.reply(200, {"ready": True})
        except (ValueError, TypeError):
            self.reply(400, {"error": "invalid JSON"})

    def do_POST(self):
        if self.path not in ("/v1/messages", "/v1/chat/completions"):
            return self.reply(404, {"error": "not found"})
        try:
            body = self.body()
            prompt = body["messages"][-1]["content"]
            match = re.search(r"<decision>\s*(.*?)\s*</decision>", prompt, re.S)
            if not match:
                return self.authoring(body)
            decision = json.loads(match.group(1))
            key = decision["input"]["caseId"]
            anthropic = self.path == "/v1/messages"
            expected = os.environ["FEATURE_EXPLAIN_KEY"]
            authenticated = (
                self.headers.get("x-api-key") == expected
                if anthropic
                else self.headers.get("Authorization") == f"Bearer {expected}"
            )
            with LOCK:
                case = CASES.setdefault(key, {"calls": [], "mode": "success"})
                case["calls"].append({"body": body, "authenticated": authenticated, "path": self.path})
                mode = case["mode"]
            if not authenticated:
                return self.reply(401, {"error": "invalid fixture credential"})
            if mode == "unavailable":
                return self.reply(503, {"error": "controlled provider outage"})
            if mode == "unreadable":
                return self.reply(200, {"unexpected": "controlled malformed answer"})
            french = prompt.endswith("French.")
            text = (
                "Le score du service est 712. La règle a conservé ce résultat."
                if french
                else "The service score is 712. The rule preserved that result."
            )
            if anthropic:
                return self.reply(200, {
                    "model": "feature-explain-responder",
                    "stop_reason": "refusal" if mode == "declined" else "end_turn",
                    "content": [{"type": "text", "text": text}],
                })
            self.reply(200, {
                "model": "feature-explain-responder",
                "choices": [{
                    "finish_reason": "content_filter" if mode == "declined" else "stop",
                    "message": {"content": text},
                }],
            })
        except (ValueError, TypeError, KeyError, IndexError, AttributeError):
            self.reply(400, {"error": "invalid explanation request"})

    def authoring(self, body):
        """A proposal or a question to the assistant: the case's recorded answers, in turn."""
        anthropic = self.path == "/v1/messages"
        expected = os.environ["FEATURE_EXPLAIN_KEY"]
        authenticated = (
            self.headers.get("x-api-key") == expected
            if anthropic
            else self.headers.get("Authorization") == f"Bearer {expected}"
        )
        if not authenticated:
            return self.reply(401, {"error": "invalid fixture credential"})
        text = "\n".join(str(message.get("content", "")) for message in body["messages"])
        found = re.search(r"\[case:([A-Za-z0-9-]+)\]", text)
        if not found:
            return self.reply(400, {"error": "no case in the authoring request"})
        with LOCK:
            case = CASES.setdefault(found.group(1), {"calls": []})
            case["calls"].append({"body": body, "authenticated": True, "path": self.path})
            answers = case.get("answers") or []
            count = sum(1 for call in case["calls"] if "<decision>" not in call["body"]["messages"][-1]["content"])
        if not answers:
            return self.reply(503, {"error": "no answer recorded for this case"})
        answer = answers[min(count, len(answers)) - 1]
        if body.get("stream") is True:
            return self.stream(answer, anthropic)
        usage = {"input_tokens": 900, "output_tokens": 300}
        if anthropic:
            return self.reply(200, {
                "model": "feature-authoring-model",
                "stop_reason": "end_turn",
                "content": [{"type": "text", "text": answer}],
                "usage": usage,
            })
        self.reply(200, {
            "model": "feature-authoring-model",
            "choices": [{"finish_reason": "stop", "message": {"content": answer}}],
            "usage": {"prompt_tokens": 900, "completion_tokens": 300},
        })

    def stream(self, answer, anthropic):
        """The answer as the endpoint streams it (DNK-119): server-sent events, a few characters
        at a time, in the protocol's own form."""
        pieces = [answer[i:i + 12] for i in range(0, len(answer), 12)]
        if anthropic:
            events = [("message_start", {"type": "message_start", "message": {
                "model": "feature-authoring-model", "usage": {"input_tokens": 900, "output_tokens": 0}}})]
            events.append(("content_block_start", {"type": "content_block_start", "index": 0,
                                                   "content_block": {"type": "text", "text": ""}}))
            events += [("content_block_delta", {"type": "content_block_delta", "index": 0,
                                                "delta": {"type": "text_delta", "text": piece}}) for piece in pieces]
            events.append(("content_block_stop", {"type": "content_block_stop", "index": 0}))
            events.append(("message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn"},
                                             "usage": {"output_tokens": 300}}))
            events.append(("message_stop", {"type": "message_stop"}))
            lines = [f"event: {name}\ndata: {json.dumps(data, ensure_ascii=False)}\n\n" for name, data in events]
        else:
            chunks = [{"model": "feature-authoring-model",
                       "choices": [{"index": 0, "delta": {"content": piece}}]} for piece in pieces]
            chunks.append({"model": "feature-authoring-model",
                           "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                           "usage": {"prompt_tokens": 900, "completion_tokens": 300}})
            lines = [f"data: {json.dumps(chunk, ensure_ascii=False)}\n\n" for chunk in chunks]
            lines.append("data: [DONE]\n\n")
        data = "".join(lines).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    if not os.environ.get("FEATURE_EXPLAIN_KEY"):
        raise SystemExit("Set FEATURE_EXPLAIN_KEY for the controlled endpoint")
    # The default backlog of 5 drops connections when parallel tests call at once; the client
    # retries a second later, after a short connector timeout has already expired.
    ThreadingHTTPServer.request_queue_size = 128
    ThreadingHTTPServer((sys.argv[1], int(sys.argv[2])), Handler).serve_forever()
