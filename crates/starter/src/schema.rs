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

fn bake_stages() -> Value {
    json!({"enum": ["levain", "autolyse", "bulk", "bench_rest", "proof", "retard", "oven_lid_on",
        "oven_lid_off", "cooling", "sliced", "lost"]})
}

pub fn schema() -> Value {
    let id = json!({"type": "object", "properties": {"id": {"type": "string"}, "name": {"type": "string"}}});
    let mut v = json!({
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
                            "code": {"enum": ["already_fed", "journal_daily_limit", "starter_limit", "already_there", "bake_in_progress", "already_done"]},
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
                        "flour": {"type": "string"}, "ratio": {"type": "string"}, "hydration_pct": {"type": "number"}}},
                    "bake": {"description": "status only: the bake in progress, if any", "oneOf": [{"$ref": "#/$defs/bake"}, {"type": "null"}]},
                    "handoff": {"type": "object", "description": "status only, once: the previous agent keeper's last journal entry",
                        "properties": {"from": {"type": "string"}, "at": {"type": "string"}, "text": {"type": "string"}}}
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
    });
    if let (Some(d), Value::Object(extra)) = (v["$defs"].as_object_mut(), bake_defs(&id)) {
        d.extend(extra);
    }
    if let (Some(c), Value::Object(extra)) = (v["commands"].as_object_mut(), bake_commands()) {
        c.extend(extra);
    }
    v
}

/// The bake, the loaf and their recipe.
fn bake_defs(id: &Value) -> Value {
    json!({
            "recipe": {
                "type": "object",
                "properties": {
                    "flour_g": {"type": "number"}, "water_g": {"type": "number"}, "levain_g": {"type": "number"},
                    "salt_g": {"type": "number"}, "flour": {"type": "string"}, "hydration_pct": {"type": "number"},
                    "starter_g": {"type": "number", "description": "taken from the starter for the levain"},
                    "levain_build": {"type": ["object", "null"]}
                }
            },
            "bake": {
                "type": "object",
                "description": "A bake in progress, as of now",
                "properties": {
                    "starter": id,
                    "keeper": {"type": "string"}, "started_by": {"type": "string"},
                    "started_at": {"type": "string", "format": "date-time"},
                    "stage": bake_stages(),
                    "stage_label": {"type": "string"},
                    "stage_since": {"type": "string", "format": "date-time"},
                    "stage_hours": {"type": "number"},
                    "recipe": {"$ref": "#/$defs/recipe"},
                    "dough": {"type": "object", "properties": {
                        "rise": {"type": "number", "description": "volume relative to just mixed: 1.5 is half again"},
                        "activity": {"type": "number"}, "gluten": {"type": "number"}, "folds": {"type": "integer"},
                        "dome": {"type": "number"}, "shape": {"enum": ["boule", "batard", null]},
                        "score_pattern": {"type": ["string", "null"]}, "crust_colour": {"type": "number"},
                        "steam": {"type": "number"}, "in_fridge": {"type": "boolean"}}},
                    "poke": {"enum": ["springs_back", "slow_spring", "stays_dented", null]},
                    "auto_fridged": {"type": "boolean"},
                    "description": {"type": "string"},
                    "next": {"type": ["object", "null"], "properties": {
                        "step": {"enum": ["mix", "levain", "fold", "shape", "proof", "proof --retard", "score", "oven", "lid", "out", "slice"]},
                        "command": {"type": "string"},
                        "due_now": {"type": "boolean"},
                        "at": time(), "past_at": time()}},
                    "forecast": {"type": "object", "properties": {
                        "ready_at": time(), "past_at": time(), "next_fold_at": time(), "auto_fridge_at": time()}}
                }
            },
            "loaf": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"}, "number": {"type": ["integer", "null"]},
                    "code": {"type": "string", "pattern": "^SD1-"},
                    "baked_at": {"type": "string", "format": "date-time"},
                    "starter": {"type": "object", "properties": {"name": {"type": "string"}, "age_days": {"type": "integer"},
                        "generation": {"type": "integer"}, "keeper": {"type": "string"}}},
                    "shape": {"enum": ["boule", "batard"]}, "score_pattern": {"type": "string"},
                    "flour": {"type": "object"}, "hydration_pct": {"type": "number"},
                    "attrs": {"type": "object", "description": "0..1 except proof (-1 under .. +1 over)", "properties": {
                        "proof": {"type": "number"}, "spring": {"type": "number"}, "ear": {"type": "number"},
                        "crumb_open": {"type": "number"}, "crumb_irregularity": {"type": "number"},
                        "crumb_type": {"enum": ["open_even", "tight", "fools_crumb", "collapsed", "dense"]},
                        "crust_colour": {"type": "number"}, "blisters": {"type": "number"}, "sour": {"type": "number"},
                        "acetic": {"type": "number"}, "depth": {"type": "number"}, "gummy": {"type": "number"},
                        "blowout": {"type": "number"}}},
                    "words": {"type": "object"},
                    "causes": {"type": "array", "items": {"type": "object", "properties": {"about": {"type": "string"}, "text": {"type": "string"}}}},
                    "tasting_note": {"type": "string"},
                    "baker": {"type": "string"}, "carers": {"type": "array", "items": {"type": "string"}}
                }
            },
            "bake_state": {
                "description": "bake status, start, mix, levain, fold, shape, proof, score, oven, lid, out, abandon",
                "allOf": [{"$ref": "#/$defs/envelope"}],
                "properties": {
                    "bake": {"oneOf": [{"$ref": "#/$defs/bake"}, {"type": "null"}]},
                    "action": {"type": "object", "properties": {"request": {"type": "object"}, "outcome": {"type": "object"}}},
                    "last_loaf": {"type": ["object", "null"]},
                    "recipe": {"$ref": "#/$defs/recipe"}
                }
            }
    })
}

/// The bake, breadbox, card, loaf and agent setup commands.
fn bake_commands() -> Value {
    json!({
            "bake status": {"$ref": "#/$defs/bake_state"},
            "bake slice": {"allOf": [{"$ref": "#/$defs/envelope"}], "description": "the verdict",
                "properties": {"bake": {"type": "null"}, "loaf": {"$ref": "#/$defs/loaf"}}},
            "bake recipe": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {
                "recipe": {"$ref": "#/$defs/recipe"}, "kitchen_c": {"type": "number"}, "text": {"type": "string"}}},
            "breadbox": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {
                "loaves": {"type": "array", "items": {"$ref": "#/$defs/loaf"}, "description": "newest first"},
                "count": {"type": "integer"}}},
            "card": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"card": {"type": "object", "properties": {
                "format": {"enum": ["ansi", "txt", "html", "png", "gif"]}, "number": {"type": ["integer", "null"]},
                "code": {"type": "string"}, "id": {"type": ["string", "null"]}, "bytes": {"type": "integer"},
                "path": {"type": "string", "description": "when written to a file"},
                "text": {"type": "string", "description": "text formats printed to stdout"}}}}},
            "loaf": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"loaf": {"$ref": "#/$defs/loaf"}}},
            "agent setup": {"allOf": [{"$ref": "#/$defs/envelope"}], "properties": {"setup": {"type": "object", "properties": {
                "tool": {"type": "string"}, "agent": {"type": "string"},
                "instructions": {"type": "object"}, "hook": {"type": ["object", "null"]},
                "notes": {"type": "array"}, "planned": {"type": "array"}, "installed": {"type": "array"}}}}}
    })
}
