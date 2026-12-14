"""Versioned JSON-Lines IPC protocol shared between Rust and Python."""

from __future__ import annotations

import json
from dataclasses import asdict, dataclass, field
from typing import Any

PROTOCOL_VERSION = "1.0"


@dataclass
class EngineRequest:
    id: str
    command: str
    protocol_version: str = PROTOCOL_VERSION
    payload: dict[str, Any] = field(default_factory=dict)

    @classmethod
    def from_json_line(cls, line: str) -> "EngineRequest":
        raw = json.loads(line)
        if not isinstance(raw, dict):
            raise ValueError("Request JSON must be an object")
        req_id = raw.get("id")
        command = raw.get("command")
        if not isinstance(req_id, str) or not req_id:
            raise ValueError("Missing or invalid string field 'id'")
        if not isinstance(command, str) or not command:
            raise ValueError("Missing or invalid string field 'command'")
        protocol_version = str(raw.get("protocol_version", PROTOCOL_VERSION))
        payload = raw.get("payload", {})
        if not isinstance(payload, dict):
            raise ValueError("Field 'payload' must be a JSON object")
        return cls(
            id=req_id,
            command=command,
            protocol_version=protocol_version,
            payload=payload,
        )


@dataclass
class EngineResponse:
    id: str
    event: str
    ok: bool
    protocol_version: str = PROTOCOL_VERSION
    payload: dict[str, Any] = field(default_factory=dict)
    error: dict[str, str] | None = None

    def to_json_line(self) -> str:
        return json.dumps(asdict(self), separators=(",", ":"))
