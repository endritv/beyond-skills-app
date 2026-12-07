"""Export a public activity log from explicitly selected Codex sessions."""

import argparse
import json
import re
from pathlib import Path


def public_events(session):
    with session.open(encoding="utf-8") as records:
        for line in records:
            entry = json.loads(line)
            payload = entry.get("payload", {})
            kind = payload.get("type")
            event = None
            if entry.get("type") == "turn_context":
                model = payload.get("model", "")
                effort = payload.get("effort", "")
                if re.fullmatch(r"gpt-[0-9.]+-(astra|sol)", model):
                    event = {"event": "model", "model": model}
                    if effort in {"low", "medium", "high", "xhigh", "max", "ultra"}:
                        event["reasoning_effort"] = effort
            elif entry.get("type") == "response_item" and kind in {"function_call", "custom_tool_call"}:
                tool = payload.get("name", "")
                if re.fullmatch(r"[a-z_][a-z0-9_]{0,80}", tool):
                    event = {"event": "tool_call", "tool": tool}
            elif entry.get("type") == "response_item" and kind == "message" and payload.get("role") in {"assistant", "user"}:
                event = {"event": "message", "role": payload["role"]}
            elif entry.get("type") == "response_item" and kind == "agent_message":
                event = {"event": "worker_communication"}
            elif entry.get("type") == "event_msg" and kind in {"task_started", "task_complete"}:
                event = {"event": kind}
            if event:
                timestamp = entry.get("timestamp", "")
                if re.fullmatch(r"[0-9TZ:.+\-]+", timestamp):
                    event["at"] = timestamp
                yield event


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("session", type=Path)
    args = parser.parse_args()
    for event in public_events(args.session):
        print(json.dumps(event, separators=(",", ":")))


if __name__ == "__main__":
    main()
