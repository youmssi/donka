"""Checks that each OTLP backend received the model calls' spans (DNK-124).

Run after `donka-admin authoring-eval` sent its spans to Langfuse, Arize Phoenix and
OpenObserve with the model name MODEL: each backend must hold a call of that model with the
tokens the fake endpoint reported, recognised as a model call, and without the prompts.

    python3 eval/traces/check.py traces-check
"""

import base64
import json
import sys
import time
import urllib.request

MODEL = sys.argv[1]
CALL = f"chat {MODEL}"


def get(url, user=None, password=None, body=None):
    request = urllib.request.Request(url, data=body)
    if user is not None:
        token = base64.b64encode(f"{user}:{password}".encode()).decode()
        request.add_header("authorization", f"Basic {token}")
    if body is not None:
        request.add_header("content-type", "application/json")
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def langfuse():
    found = get(
        "http://127.0.0.1:3000/api/public/v2/observations?limit=50&fields=core,basic,usage,model,io",
        "pk-lf-traces-check",
        "sk-lf-traces-check",
    )["data"]
    call = next(o for o in found if o.get("name") == CALL)
    assert call["type"] == "GENERATION", call
    assert call["model"] == MODEL, call
    assert call["usageDetails"]["input"] == 1200, call
    assert call["usageDetails"]["output"] == 400, call
    assert not call.get("input"), call
    return f"a {call['type'].lower()} of {call['model']}"


def phoenix():
    found = get("http://127.0.0.1:6006/v1/projects/default/spans?limit=50")["data"]
    call = next(s for s in found if s["name"] == CALL)
    attributes = call["attributes"]
    assert call["span_kind"] == "LLM", call
    assert attributes["llm.model_name"] == MODEL, attributes
    assert attributes["llm.token_count.prompt"] == 1200, attributes
    assert attributes["llm.token_count.completion"] == 400, attributes
    assert "input.value" not in attributes, attributes
    return f"an {call['span_kind']} span of {attributes['llm.model_name']}"


def openobserve():
    now = int(time.time() * 1_000_000)
    query = {
        "query": {
            "sql": 'SELECT * FROM "default"',
            "start_time": now - 3_600_000_000,
            "end_time": now,
            "size": 50,
        }
    }
    found = get(
        "http://127.0.0.1:5080/api/default/_search?type=traces",
        "ci@donka.local",
        "Complexpass#123",
        json.dumps(query).encode(),
    )["hits"]
    call = next(s for s in found if s.get("operation_name") == CALL)
    assert call["gen_ai_request_model"] == MODEL, call
    assert int(call["gen_ai_usage_input_tokens"]) == 1200, call
    assert int(call["gen_ai_usage_output_tokens"]) == 400, call
    assert "gen_ai_input_messages" not in call, call
    return f"a span of {call['gen_ai_request_model']}"


failed = False
for name, check in [("Langfuse", langfuse), ("Arize Phoenix", phoenix), ("OpenObserve", openobserve)]:
    # The backends write what they receive a few seconds later.
    for attempt in range(12):
        try:
            print(f"{name}: received {check()}, 1200 tokens in and 400 out, no text")
            break
        except Exception as error:  # noqa: BLE001 - retried, then reported
            last = error
            time.sleep(5)
    else:
        print(f"::error::{name} did not receive the model calls: {last!r}")
        failed = True
sys.exit(1 if failed else 0)
