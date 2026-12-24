use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const FIGHTER_IDS: [&str; 2] = ["striker", "powerhouse"];
pub const PREFIGHT_LINE_TICKS: u16 = 150;
pub const VICTORY_TICKS: u16 = 150;
pub const TAUNT_LINE_TICKS: u16 = 90;
pub const MAX_LINE_CHARACTERS: usize = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogueEvent {
    Prefight,
    Victory,
    Taunt,
}

#[derive(Clone, Debug)]
struct Lines {
    nl: Vec<String>,
    en: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct Entry {
    prefight_first: Option<bool>,
    prefight: Option<Lines>,
    victory: Option<Lines>,
    taunt: Option<Lines>,
    opponents: BTreeMap<String, Entry>,
}

impl Entry {
    fn lines(&self, event: DialogueEvent) -> Option<&Lines> {
        match event {
            DialogueEvent::Prefight => self.prefight.as_ref(),
            DialogueEvent::Victory => self.victory.as_ref(),
            DialogueEvent::Taunt => self.taunt.as_ref(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DialogueCatalog {
    default: Entry,
    fighters: BTreeMap<String, Entry>,
}

impl Default for DialogueCatalog {
    fn default() -> Self {
        Self::from_json(include_str!("../data/dialogue.json")).expect("Invalid embedded dialogue")
    }
}

impl DialogueCatalog {
    pub fn prefight_order(&self, fighters: [&str; 2]) -> [usize; 2] {
        let first = |slot: usize| {
            let entry = self.fighters.get(fighters[slot]);
            entry
                .and_then(|e| e.opponents.get(fighters[1 - slot]))
                .and_then(|e| e.prefight_first)
                .or_else(|| entry.and_then(|e| e.prefight_first))
                .unwrap_or(false)
        };
        if first(1) && !first(0) {
            [1, 0]
        } else {
            [0, 1]
        }
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(json).map_err(|e| format!("Dialogue JSON: {e}"))?;
        let root = object(&value, "dialogue")?;
        if root.get("version").and_then(Value::as_u64) != Some(1) {
            return Err("dialogue.version must be 1".into());
        }
        let default = parse_entry(
            root.get("default").ok_or("dialogue.default is required")?,
            "default",
            false,
        )?;
        if default.prefight.is_none() || default.victory.is_none() {
            return Err("default requires prefight and victory".into());
        }
        let mut fighters = BTreeMap::new();
        if let Some(value) = root.get("fighters") {
            for (id, value) in object(value, "fighters")? {
                validate_id(id)?;
                fighters.insert(
                    id.clone(),
                    parse_entry(value, &format!("fighters.{id}"), true)?,
                );
            }
        }
        Ok(Self { default, fighters })
    }

    pub fn line(
        &self,
        fighter: &str,
        opponent: &str,
        event: DialogueEvent,
        index: usize,
        english: bool,
    ) -> &str {
        let entry = self.fighters.get(fighter);
        let lines = entry
            .and_then(|e| e.opponents.get(opponent))
            .and_then(|e| e.lines(event))
            .or_else(|| entry.and_then(|e| e.lines(event)))
            .or_else(|| self.default.lines(event));
        let Some(lines) = lines else {
            return if english {
                "Come on, show me!"
            } else {
                "Kom maar op!"
            };
        };
        let active = if english && !lines.en.is_empty() {
            &lines.en
        } else {
            &lines.nl
        };
        &active[index % active.len()]
    }
}

fn object<'a>(value: &'a Value, path: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{path} must be an object"))
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return Err(format!("Invalid fighter id: {id}"));
    }
    Ok(())
}

fn parse_entry(value: &Value, path: &str, allow_opponents: bool) -> Result<Entry, String> {
    let map = object(value, path)?;
    let mut entry = Entry::default();
    for (key, value) in map {
        match key.as_str() {
            "prefight_first" => {
                entry.prefight_first = Some(
                    value
                        .as_bool()
                        .ok_or_else(|| format!("{path}.prefight_first must be boolean"))?,
                )
            }
            "prefight" => entry.prefight = Some(parse_lines(value, &format!("{path}.{key}"))?),
            "victory" => entry.victory = Some(parse_lines(value, &format!("{path}.{key}"))?),
            "taunt" => entry.taunt = Some(parse_lines(value, &format!("{path}.{key}"))?),
            "opponents" if allow_opponents => {
                for (id, value) in object(value, &format!("{path}.opponents"))? {
                    validate_id(id)?;
                    entry.opponents.insert(
                        id.clone(),
                        parse_entry(value, &format!("{path}.opponents.{id}"), false)?,
                    );
                }
            }
            _ => return Err(format!("Unknown dialogue field: {path}.{key}")),
        }
    }
    Ok(entry)
}

fn parse_lines(value: &Value, path: &str) -> Result<Lines, String> {
    let map = object(value, path)?;
    if map.keys().any(|key| key != "nl" && key != "en") {
        return Err(format!("{path} supports only nl and en"));
    }
    let read = |language: &str| -> Result<Vec<String>, String> {
        let Some(value) = map.get(language) else {
            return Ok(Vec::new());
        };
        value
            .as_array()
            .ok_or_else(|| format!("{path}.{language} must be an array"))?
            .iter()
            .map(|v| {
                let line = v
                    .as_str()
                    .ok_or_else(|| format!("{path}.{language} requires strings"))?;
                if line.trim().is_empty()
                    || line.chars().count() > MAX_LINE_CHARACTERS
                    || line.chars().any(char::is_control)
                {
                    return Err(format!(
                        "{path}.{language} lines require 1..=140 printable characters"
                    ));
                }
                Ok(line.to_owned())
            })
            .collect()
    };
    let nl = read("nl")?;
    let en = read("en")?;
    if nl.is_empty() {
        return Err(format!("{path}.nl needs at least one line"));
    }
    if !en.is_empty() && en.len() != nl.len() {
        return Err(format!("{path}.en must match the number of Dutch lines"));
    }
    Ok(Lines { nl, en })
}

mod director;
pub use director::{ActiveBubble, Director};

#[cfg(test)]
mod tests;
