use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub fn enable_tray_popout() -> Result<bool> {
    let path = shell_config_path()?;
    enable_tray_popout_at(&path)
}

fn shell_config_path() -> Result<PathBuf> {
    let dir = dirs::config_dir().context("could not resolve the config directory")?;
    Ok(dir.join("caelestia").join("shell.json"))
}

fn enable_tray_popout_at(path: &Path) -> Result<bool> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_shell_config(path, missing_shell_config())?;
        return Ok(true);
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
    match updated_shell_config(&text)? {
        Some(updated) => {
            write_shell_config(path, &updated)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

fn write_shell_config(path: &Path, contents: &str) -> Result<()> {
    let temporary = path.with_extension("json.cwps-tmp");
    fs::write(&temporary, contents)
        .with_context(|| format!("could not write {}", temporary.display()))?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error).with_context(|| format!("could not replace {}", path.display()));
    }
    Ok(())
}

fn missing_shell_config() -> &'static str {
    "{\n    \"bar\": {\n        \"popouts\": {\n            \"tray\": true\n        }\n    }\n}\n"
}

fn updated_shell_config(text: &str) -> Result<Option<String>> {
    let value: Value =
        serde_json::from_str(text).context("could not parse the Caelestia shell config")?;
    if tray_popout_enabled(&value) {
        return Ok(None);
    }
    let root = parse_document(text)?;
    let Node::Object { entries, .. } = &root else {
        bail!("Caelestia shell config is not a JSON object");
    };
    let edited = enable_in_root(text, &root, entries)?;
    let check: Value =
        serde_json::from_str(&edited).context("edited Caelestia shell config is not valid JSON")?;
    if !tray_popout_enabled(&check) {
        bail!("could not set bar.popouts.tray");
    }
    Ok(Some(edited))
}

fn tray_popout_enabled(value: &Value) -> bool {
    value
        .get("bar")
        .and_then(|bar| bar.get("popouts"))
        .and_then(|popouts| popouts.get("tray"))
        .and_then(|tray| tray.as_bool())
        == Some(true)
}

fn enable_in_root(text: &str, root: &Node, entries: &[Entry]) -> Result<String> {
    if let Some(bar) = entries.iter().rev().find(|entry| entry.key == "bar") {
        let Node::Object {
            entries: bar_entries,
            ..
        } = &bar.value
        else {
            bail!("bar in the Caelestia shell config is not an object");
        };
        return enable_in_bar(text, &bar.value, bar_entries);
    }
    Ok(insert_property(
        text,
        root,
        entries,
        "\"bar\": {\"popouts\": {\"tray\": true}}",
    ))
}

fn enable_in_bar(text: &str, bar: &Node, entries: &[Entry]) -> Result<String> {
    if let Some(popouts) = entries.iter().rev().find(|entry| entry.key == "popouts") {
        let Node::Object {
            entries: popout_entries,
            ..
        } = &popouts.value
        else {
            bail!("bar.popouts in the Caelestia shell config is not an object");
        };
        return enable_in_popouts(text, &popouts.value, popout_entries);
    }
    Ok(insert_property(
        text,
        bar,
        entries,
        "\"popouts\": {\"tray\": true}",
    ))
}

fn enable_in_popouts(text: &str, popouts: &Node, entries: &[Entry]) -> Result<String> {
    if let Some(tray) = entries.iter().rev().find(|entry| entry.key == "tray") {
        return Ok(replace_span(
            text,
            tray.value.start(),
            tray.value.end(),
            "true",
        ));
    }
    Ok(insert_property(text, popouts, entries, "\"tray\": true"))
}

fn insert_property(text: &str, object: &Node, entries: &[Entry], property: &str) -> String {
    let open = object.start();
    let close = object.end() - 1;
    if entries.is_empty() {
        return insert_into_empty_object(text, open, close, property);
    }
    let key_indent = line_indent(text, entries[0].key_at);
    let between = &text[entries.last().unwrap().value.end()..close];
    let needs_comma = !between.contains(',');
    if let Some(indent) = key_indent {
        let close_indent = line_indent(text, close).unwrap_or("");
        let mut edited = String::new();
        let value_end = entries.last().unwrap().value.end();
        edited.push_str(&text[..value_end]);
        if needs_comma {
            edited.push(',');
        }
        edited.push('\n');
        edited.push_str(indent);
        edited.push_str(property);
        edited.push('\n');
        edited.push_str(close_indent);
        edited.push_str(&text[close..]);
        return edited;
    }
    let piece = if needs_comma {
        format!(", {property}")
    } else {
        property.to_string()
    };
    replace_span(text, close, close, &piece)
}

fn insert_into_empty_object(text: &str, open: usize, close: usize, property: &str) -> String {
    let interior = &text[open + 1..close];
    if interior.contains('\n') {
        let close_indent = line_indent(text, close).unwrap_or("");
        let child_indent = format!("{close_indent}    ");
        let mut edited = String::new();
        edited.push_str(&text[..open + 1]);
        edited.push('\n');
        edited.push_str(&child_indent);
        edited.push_str(property);
        edited.push('\n');
        edited.push_str(close_indent);
        edited.push_str(&text[close..]);
        return edited;
    }
    replace_span(text, open + 1, close, property)
}

fn line_indent(text: &str, index: usize) -> Option<&str> {
    let line_start = text[..index]
        .rfind('\n')
        .map(|offset| offset + 1)
        .unwrap_or(0);
    let prefix = &text[line_start..index];
    if !prefix.is_empty()
        && prefix
            .chars()
            .all(|character| character == ' ' || character == '\t')
    {
        Some(prefix)
    } else {
        None
    }
}

fn replace_span(text: &str, start: usize, end: usize, replacement: &str) -> String {
    let mut edited = String::with_capacity(text.len() - (end - start) + replacement.len());
    edited.push_str(&text[..start]);
    edited.push_str(replacement);
    edited.push_str(&text[end..]);
    edited
}

struct Entry {
    key: String,
    key_at: usize,
    value: Node,
}

enum Node {
    Object {
        start: usize,
        end: usize,
        entries: Vec<Entry>,
    },
    Value {
        start: usize,
        end: usize,
    },
}

impl Node {
    fn start(&self) -> usize {
        match self {
            Self::Object { start, .. } | Self::Value { start, .. } => *start,
        }
    }

    fn end(&self) -> usize {
        match self {
            Self::Object { end, .. } | Self::Value { end, .. } => *end,
        }
    }
}

fn parse_document(text: &str) -> Result<Node> {
    let mut parser = Parser { text, index: 0 };
    let root = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.index != text.len() {
        bail!("unexpected trailing data in the Caelestia shell config");
    }
    Ok(root)
}

struct Parser<'a> {
    text: &'a str,
    index: usize,
}

impl<'a> Parser<'a> {
    fn parse_value(&mut self) -> Result<Node> {
        self.skip_whitespace();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => {
                let start = self.index;
                self.parse_string()?;
                Ok(Node::Value {
                    start,
                    end: self.index,
                })
            }
            Some(character)
                if character == '-'
                    || character.is_ascii_digit()
                    || matches!(character, 't' | 'f' | 'n') =>
            {
                let start = self.index;
                self.parse_literal()?;
                Ok(Node::Value {
                    start,
                    end: self.index,
                })
            }
            Some(character) => bail!("unexpected {character} in the Caelestia shell config"),
            None => bail!("unexpected end of the Caelestia shell config"),
        }
    }

    fn parse_object(&mut self) -> Result<Node> {
        let start = self.index;
        self.bump();
        let mut entries = Vec::new();
        loop {
            self.skip_whitespace();
            if self.peek() == Some('}') {
                self.bump();
                return Ok(Node::Object {
                    start,
                    end: self.index,
                    entries,
                });
            }
            if !entries.is_empty() {
                if self.peek() != Some(',') {
                    bail!("expected a comma in the Caelestia shell config");
                }
                self.bump();
                self.skip_whitespace();
            }
            let key_at = self.index;
            if self.peek() != Some('"') {
                bail!("expected an object key in the Caelestia shell config");
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.peek() != Some(':') {
                bail!("expected a colon in the Caelestia shell config");
            }
            self.bump();
            let value = self.parse_value()?;
            entries.push(Entry { key, key_at, value });
        }
    }

    fn parse_array(&mut self) -> Result<Node> {
        let start = self.index;
        self.bump();
        let mut seen_value = false;
        loop {
            self.skip_whitespace();
            if self.peek() == Some(']') {
                self.bump();
                return Ok(Node::Value {
                    start,
                    end: self.index,
                });
            }
            if seen_value {
                if self.peek() != Some(',') {
                    bail!("expected a comma in the Caelestia shell config");
                }
                self.bump();
                self.skip_whitespace();
            }
            self.parse_value()?;
            seen_value = true;
        }
    }

    fn parse_string(&mut self) -> Result<String> {
        if self.bump() != Some('"') {
            bail!("expected a string in the Caelestia shell config");
        }
        let mut decoded = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(decoded),
                Some('\\') => decoded.push(self.parse_escape()?),
                Some(character) => decoded.push(character),
                None => bail!("unterminated string in the Caelestia shell config"),
            }
        }
    }

    fn parse_escape(&mut self) -> Result<char> {
        match self.bump() {
            Some('"') => Ok('"'),
            Some('\\') => Ok('\\'),
            Some('/') => Ok('/'),
            Some('b') => Ok('\u{0008}'),
            Some('f') => Ok('\u{000c}'),
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some('u') => {
                let mut hex = String::new();
                for _ in 0..4 {
                    match self.bump() {
                        Some(character) if character.is_ascii_hexdigit() => hex.push(character),
                        _ => bail!("invalid escape in the Caelestia shell config"),
                    }
                }
                let code = u32::from_str_radix(&hex, 16)
                    .context("invalid escape in the Caelestia shell config")?;
                char::from_u32(code).context("invalid escape in the Caelestia shell config")
            }
            _ => bail!("invalid escape in the Caelestia shell config"),
        }
    }

    fn parse_literal(&mut self) -> Result<()> {
        let start = self.index;
        while self.peek().is_some_and(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        }) {
            self.bump();
        }
        if self.index == start {
            bail!("expected a value in the Caelestia shell config");
        }
        Ok(())
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.index..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.index += character.len_utf8();
        Some(character)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn false_tray_popout_becomes_true_and_the_rest_stays() {
        let original = "{\n    \"bar\": {\n        \"persistent\": false,\n        \"popouts\": {\n            \"tray\": false\n        },\n        \"tray\": {\n            \"recolour\": false\n        }\n    },\n    \"other\": {\n        \"tray\": false\n    }\n}\n";
        let updated = updated_shell_config(original).unwrap().unwrap();
        assert_eq!(
            updated,
            "{\n    \"bar\": {\n        \"persistent\": false,\n        \"popouts\": {\n            \"tray\": true\n        },\n        \"tray\": {\n            \"recolour\": false\n        }\n    },\n    \"other\": {\n        \"tray\": false\n    }\n}\n"
        );
        assert!(updated_shell_config(&updated).unwrap().is_none());
    }

    #[test]
    fn missing_popout_keys_are_inserted() {
        let original = "{\n    \"bar\": {\n        \"persistent\": false\n    }\n}\n";
        let updated = updated_shell_config(original).unwrap().unwrap();
        assert_eq!(
            updated,
            "{\n    \"bar\": {\n        \"persistent\": false,\n        \"popouts\": {\"tray\": true}\n    }\n}\n"
        );
        let no_bar = "{\n    \"launcher\": {\n        \"showOnHover\": true\n    }\n}\n";
        let with_bar = updated_shell_config(no_bar).unwrap().unwrap();
        assert!(with_bar.contains("\"bar\": {\"popouts\": {\"tray\": true}}"));
        assert!(with_bar.contains("\"showOnHover\": true"));
        assert_eq!(
            updated_shell_config("{}").unwrap().unwrap(),
            "{\"bar\": {\"popouts\": {\"tray\": true}}}"
        );
    }

    #[test]
    fn compact_popouts_gain_a_tray_key() {
        let original = "{\"bar\":{\"popouts\":{\"activeWindow\":true}}}";
        let updated = updated_shell_config(original).unwrap().unwrap();
        assert_eq!(
            updated,
            "{\"bar\":{\"popouts\":{\"activeWindow\":true, \"tray\": true}}}"
        );
    }

    #[test]
    fn invalid_shell_config_is_rejected() {
        assert!(updated_shell_config("{").is_err());
        assert!(updated_shell_config("[1, 2]").is_err());
    }

    #[test]
    fn writing_the_file_enables_the_popout_once() {
        let directory =
            std::env::temp_dir().join(format!("cwps-shell-{}-{}", std::process::id(), "enable"));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("shell.json");
        fs::write(&path, "{\n    \"bar\": {\n        \"popouts\": {\n            \"tray\": false\n        }\n    }\n}\n").unwrap();
        assert!(enable_tray_popout_at(&path).unwrap());
        assert!(!enable_tray_popout_at(&path).unwrap());
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"tray\": true"));
        assert!(!saved.contains("\"tray\": false"));
        let _ = fs::remove_dir_all(&directory);
    }
}
