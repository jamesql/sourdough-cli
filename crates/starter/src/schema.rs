//! `starter schema`: JSON Schemas for every `--json` output (05 §4).
//! Fields may be added at any time; `schema` is bumped only on breaking changes.

use serde_json::{Value, json};

fn nullable(t: &str) -> Value {
    json!({"type": [t, "null"]})
}

fn time() -> Value {
    json!({"type": ["string", "null"], "format": "date-time"})
}

fn phases() -> Value {
    json!({"enum": ["newborn", "false_rise", "quiet", "rising", "peak", "falling", "hungry",
        "hooch", "sluggish", "sour", "spoiling", "dead", "chilled", "dried"]})
}

pub fn schema() -> Value {
    let id = json!({"type": "object", "properties": {"id": {"type": "string"}, "name": {"type": "string"}}});
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "starter --json output",
        "description": "Every --json output is one envelope. Commands add their own fields beside the common ones.",
        "$defs": {
            "envelope": {
                "type": "object",
                "required": ["schema", "ok", "command", "actor"],
                "properties": {
                    "schema": {"const": 1},
                    "ok": {"type": "boolean"},
                    "command": {"type": "string"},
                    "noop": {"type": "boolean", "description": "A successful no-op: retries are harmless."},
                    "noop_reason": {
                        "type": "object",
                        "properties": {
                            "code": {"enum": ["already_fed", "journal_daily_limit", "starter_limit", "already_there"]},
                            "message": {"type": "string"}
                        }
                    },
                    "actor": {"type": "string", "description": "human or agent:<name>"},
                    "error": {"$ref": "#/$defs/error"}
                }
            },
            "error": {
                "type": "object",
                "required": ["code", "kind", "message"],
                "properties": {
                    "code": {"type": "integer", "description": "The process exit code: 1 unexpected, 2 usage, 3 not found, 4 not possible now, 5 dead, 6 locked (retry), 7 not permitted, 8 save file problem"},
                    "kind": {"type": "string"},
                    "message": {"type": "string"},
                    "hint": nullable("string")
                }
            },
            "starter": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "name": {"type": "string"},
                    "keeper": {"type": "string"},
                    "age_days": {"type": "integer"},
                    "born_at": {"type": "string", "format": "date-time"},
                    "storage": {"enum": ["counter", "fridge", "dried"]},
                    "phase": phases(),
                    "mood": {"enum": ["sleepy", "bubbly", "proud", "deflated", "hangry", "sulking", "chilly", "groggy"]},
                    "rise": {"type": "number", "description": "Height relative to just after the last feed: 2.0 is doubled"},
                    "high_water": {"type": "number"},
                    "hooch": {"type": "number", "minimum": 0, "maximum": 1},
                    "mass_g": {"type": "number"},
                    "flour": {"type": "string"},
                    "ready_to_bake": {"type": "boolean"},
                    "fed_at": time(),
                    "feeds": {"type": "integer"},
                    "streak_days": {"type": "integer"},
                    "smell": {"type": "array", "items": {"enum": ["floury", "funky", "gym_sock", "fruity",
                        "green_apple", "yoghurty", "beery", "tangy", "vinegar", "acetone", "cheesy", "rotten"]}},
                    "description": {"type": "string"},
                    "last_actor": nullable("string"),
                    "carers": {"type": "array", "items": {"type": "string"}}
                }
            },
            "forecast": {
                "type": "object",
                "description": "If nobody does anything. null: already past, or not within 400 days.",
                "properties": {
                    "peak_at": time(), "peak_rise": nullable("number"), "hungry_at": time(),
                    "hooch_at": time(), "sluggish_at": time(), "spoiling_at": time(), "dies_at": time(),
                    "next_phase": {"type": ["object", "null"], "properties": {"phase": phases(), "at": {"type": "string", "format": "date-time"}}}
                }
            },
            "due": {
                "type": "object",
                "properties": {
                    "care": {"enum": ["none", "soon", "feed", "urgent", "dead"]},
                    "reason": {"enum": [null, "falling", "hungry", "hooch", "fridge_week", "sluggish", "sour", "spoiling", "dead"]},
                    "message": nullable("string")
                }
            },
            "starter_state": {
                "description": "status, new, feed, stir, discard, pour, fridge, counter, dry, revive, sync, name, switch, adopt",
                "allOf": [{"$ref": "#/$defs/envelope"}],
                "properties": {
                    "starter": {"$ref": "#/$defs/starter"},
                    "forecast": {"$ref": "#/$defs/forecast"},
                    "due": {"$ref": "#/$defs/due"},
                    "action": {"type": "object", "description": "Actions only: the request, the simulation's outcome and the log sequence number",
                        "properties": {"request": {"type": "object"}, "outcome": {"type": "object"}, "seq": nullable("integer")}},
                    "recipe": {"type": "object", "description": "feed only", "properties": {
                        "keep_g": {"type": "number"}, "flour_g": {"type": "number"}, "water_g": {"type": "number"},
                        "flour": {"type": "string"}, "ratio": {"type": "string"}, "hydration_pct": {"type": "number"}}}
                }
            }
        },
        "commands": {
            "status": {"$ref": "#/$defs/starter_state"},
            "feed": {"$ref": "#/$defs/starter_state"},
            "list": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {
                "starters": {"type": "array", "items": {"type": "object", "properties": {
                    "id": {"type": "string"}, "name": {"type": "string"}, "keeper": {"type": "string"},
                    "active": {"type": "boolean"}, "age_days": {"type": "integer"},
                    "storage": {"type": "string"}, "phase": phases(), "due": {"type": "string"}}}},
                "flakes": {"type": "array", "items": {"type": "object", "properties": {
                    "id": {"type": "string"}, "name": {"type": "string"}, "keeper": {"type": "string"},
                    "ready": {"type": "boolean"}, "ready_at": {"type": "string"}}}},
                "memorial_count": {"type": "integer"}}},
            "journal": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {
                "starter": id.clone(),
                "entries": {"type": "array", "items": {"type": "object", "properties": {
                    "seq": {"type": "integer"}, "at": {"type": "string"}, "actor": {"type": "string"}, "text": {"type": "string"}}}}}},
            "journal add": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {
                "starter": id.clone(), "entry": {"type": ["object", "null"]}}},
            "memorial": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {
                "memorial": {"type": "array", "items": {"type": "object", "properties": {
                    "id": {"type": "string"}, "name": {"type": "string"}, "keeper": {"type": "string"},
                    "born_at": {"type": "string"}, "died_at": {"type": "string"}, "buried_at": {"type": "string"},
                    "days": {"type": "integer"}, "epitaph": nullable("string")}}}}},
            "gift": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"code": {"type": "string", "pattern": "^SD1-"}, "starter": id}},
            "kitchen": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"kitchen": {"type": "object"}}},
            "agent hint": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"hint": nullable("string")}},
            "agent guide": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"guide": {"type": "string"}}},
            "agent on": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"agents": {"type": "object"}}},
            "agent off": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"agents": {"type": "object"}}},
            "schema": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"schemas": {"type": "object"}}},
            "failure": {"allOf": [{"$ref": "#/$defs/envelope"}], "required": ["error"], "properties": {"ok": {"const": false}}}
        }
    })
}
