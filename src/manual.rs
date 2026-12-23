use std::env;
use std::io::{self, IsTerminal};

pub struct Opt {
    pub usage: &'static str,
    pub description: &'static str,
}

impl Opt {
    pub const fn described(usage: &'static str, description: &'static str) -> Self {
        Self { usage, description }
    }
}

#[macro_export]
macro_rules! opt {
    ($usage:literal, $desc:literal) => {
        $crate::manual::Opt::described($usage, $desc)
    };
}

#[allow(unused_imports)]
pub(crate) use opt;

pub struct CommandRow {
    pub name: &'static str,
    pub description: &'static str,
}

pub struct Example {
    pub sentence: &'static str,
    pub command: &'static str,
}

pub struct HelpPage {
    pub usage: &'static [&'static str],
    pub description: &'static str,
    pub options: &'static [Opt],
    pub commands: &'static [CommandRow],
    pub examples: &'static [Example],
    pub notes: &'static str,
}

const RED: &str = "\x1b[01;31m";
const GREEN: &str = "\x1b[01;32m";
const RESET: &str = "\x1b[00m";
const COMMANDS: &[&str] = &[
    "block",
    "blocked",
    "caelwlprs",
    "command",
    "daemon",
    "folder",
    "init",
    "key",
    "next",
    "path",
    "restart",
    "start",
    "status",
    "stop",
    "terms",
    "unblock",
    "unfolder",
    "uninstall",
    "update",
];

pub fn terminal_columns() -> usize {
    match env::var("COLUMNS") {
        Ok(value) => match value.trim().parse::<usize>() {
            Ok(width) if width >= 40 => width,
            _ => 80,
        },
        Err(_) => 80,
    }
}

pub fn stdout_is_terminal() -> bool {
    io::stdout().is_terminal()
}

pub fn render(page: &HelpPage, width: usize, color: bool) -> String {
    let mut sections = Vec::new();
    sections.push(usage_section(page.usage, width, color));
    sections.push(prose_block(page.description, width));
    if !page.options.is_empty() {
        sections.push(options_section(page.options, width, color));
    }
    if !page.commands.is_empty() {
        sections.push(commands_section(page.commands, width, color));
    }
    if !page.examples.is_empty() {
        sections.push(examples_section(page.examples, width, color));
    }
    if !page.notes.is_empty() {
        sections.push(notes_section(page.notes, width, color));
    }
    let mut text = sections.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn usage_section(lines: &[&str], width: usize, color: bool) -> String {
    if lines.len() == 1 {
        let single = format!("Usage: {}", lines[0]);
        if single.chars().count() <= width {
            let mut out = paint("Usage:", color, RED);
            out.push(' ');
            out.push_str(&colorize_usage(lines[0], color));
            out.push('\n');
            return out;
        }
    }
    let mut out = paint("Usage:", color, RED);
    out.push('\n');
    let room = width.saturating_sub(2).max(1);
    for line in lines {
        for part in wrap_words(line, room) {
            out.push_str("  ");
            out.push_str(&colorize_usage(&part, color));
            out.push('\n');
        }
    }
    out
}

fn prose_block(text: &str, width: usize) -> String {
    if text.is_empty() {
        return "  MISSING\n".to_string();
    }
    let room = width.saturating_sub(2).max(1);
    let mut out = String::new();
    for line in wrap_words(text, room) {
        out.push_str("  ");
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn notes_section(notes: &str, width: usize, color: bool) -> String {
    let mut out = paint("Notes:", color, RED);
    out.push('\n');
    out.push_str(&prose_block(notes, width));
    out
}

fn options_section(options: &[Opt], width: usize, color: bool) -> String {
    let mut rows: Vec<&Opt> = options.iter().collect();
    rows.sort_by(|left, right| {
        option_key(left.usage)
            .cmp(&option_key(right.usage))
            .then(left.usage.cmp(right.usage))
    });
    let mut out = paint("Options:", color, RED);
    out.push('\n');
    for option in rows {
        let description = if option.description.is_empty() {
            "MISSING".to_string()
        } else {
            option.description.to_string()
        };
        out.push_str(&table_row(option.usage, &description, width, color, true));
    }
    out
}

fn commands_section(commands: &[CommandRow], width: usize, color: bool) -> String {
    let mut rows: Vec<&CommandRow> = commands.iter().collect();
    rows.sort_by(|left, right| left.name.cmp(right.name));
    let mut out = paint("Commands:", color, RED);
    out.push('\n');
    for command in rows {
        let description = if command.description.is_empty() {
            "MISSING".to_string()
        } else {
            command.description.to_string()
        };
        let label = colorize_usage(command.name, color);
        out.push_str(&table_row_painted(
            command.name,
            &label,
            &description,
            width,
        ));
    }
    out
}

fn examples_section(examples: &[Example], width: usize, color: bool) -> String {
    let mut out = paint("Examples:", color, RED);
    out.push('\n');
    for (index, example) in examples.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let room = width.saturating_sub(2).max(1);
        for line in wrap_words(example.sentence, room) {
            out.push_str("  ");
            out.push_str(&line);
            out.push('\n');
        }
        for (line_index, line) in wrap_command(example.command, width).iter().enumerate() {
            if line_index == 0 {
                out.push_str("  ");
            } else {
                out.push_str("    ");
            }
            out.push_str(&colorize_usage(line, color));
            out.push('\n');
        }
    }
    out
}

fn table_row(label: &str, description: &str, width: usize, color: bool, colorize: bool) -> String {
    let painted = if colorize {
        colorize_usage(label, color)
    } else if color {
        paint(label, true, RED)
    } else {
        label.to_string()
    };
    table_row_painted(label, &painted, description, width)
}

fn table_row_painted(
    plain_label: &str,
    painted_label: &str,
    description: &str,
    width: usize,
) -> String {
    let start = description_column(plain_label.chars().count());
    let room = if start > width { 1 } else { width - start + 1 };
    let parts = wrap_words(description, room.max(1));
    let gap = column_gap(plain_label.chars().count());
    let mut out = String::new();
    for (index, part) in parts.iter().enumerate() {
        if index == 0 {
            out.push_str("  ");
            out.push_str(painted_label);
            out.push_str(&" ".repeat(gap));
            out.push_str(part);
        } else {
            out.push_str(&" ".repeat(start.saturating_sub(1)));
            out.push_str(part);
        }
        out.push('\n');
    }
    out
}

fn description_column(label_width: usize) -> usize {
    let end_column = 2 + label_width;
    if end_column <= 17 { 20 } else { end_column + 3 }
}

fn column_gap(label_width: usize) -> usize {
    let end_column = 2 + label_width;
    let start = description_column(label_width);
    start - end_column - 1
}

fn option_key(usage: &str) -> String {
    if let Some(rest) = usage.split("--").nth(1) {
        return rest
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
            .collect();
    }
    if let Some(index) = usage.find('-') {
        return usage.chars().nth(index + 1).unwrap_or(' ').to_string();
    }
    usage.to_string()
}

fn wrap_words(text: &str, room: usize) -> Vec<String> {
    let room = room.max(1);
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split(' ') {
        if word.is_empty() {
            continue;
        }
        for (piece_index, piece) in split_long_word(word, room).into_iter().enumerate() {
            if piece_index > 0 {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                current = piece;
                continue;
            }
            if current.is_empty() {
                current = piece;
                continue;
            }
            if current.chars().count() + 1 + piece.chars().count() <= room {
                current.push(' ');
                current.push_str(&piece);
            } else {
                lines.push(std::mem::take(&mut current));
                current = piece;
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn split_long_word(word: &str, room: usize) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() <= room {
        return vec![word.to_string()];
    }
    chars
        .chunks(room)
        .map(|chunk| chunk.iter().collect())
        .collect()
}

fn wrap_command(command: &str, width: usize) -> Vec<String> {
    let prefixed = format!("$ {command}");
    if 2 + prefixed.chars().count() <= width {
        return vec![prefixed];
    }
    let words: Vec<&str> = command.split(' ').filter(|word| !word.is_empty()).collect();
    let mut lines = Vec::new();
    let mut current = String::from("$");
    for word in words {
        let indent = if lines.is_empty() { 2 } else { 4 };
        let limit = width.saturating_sub(indent + 2).max(1);
        let extra = 1 + word.chars().count();
        if current != "$" && current.chars().count() + extra > limit {
            current.push_str(" \\");
            lines.push(std::mem::take(&mut current));
            current = word.to_string();
        } else {
            current.push(' ');
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn paint(text: &str, color: bool, code: &str) -> String {
    if color {
        format!("{code}{text}{RESET}")
    } else {
        text.to_string()
    }
}

fn colorize_usage(line: &str, color: bool) -> String {
    if !color {
        return line.to_string();
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '<' {
            let end = chars[index..]
                .iter()
                .position(|item| *item == '>')
                .map(|pos| index + pos + 1)
                .unwrap_or(chars.len());
            out.push_str(GREEN);
            for item in &chars[index..end] {
                out.push(*item);
            }
            out.push_str(RESET);
            index = end;
            continue;
        }
        if ch == '-'
            && index + 1 < chars.len()
            && (chars[index + 1] == '-' || chars[index + 1].is_ascii_alphanumeric())
        {
            let mut end = index + 1;
            if chars[end] == '-' {
                end += 1;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '-')
                {
                    end += 1;
                }
            } else {
                end += 1;
            }
            out.push_str(RED);
            for item in &chars[index..end] {
                out.push(*item);
            }
            out.push_str(RESET);
            index = end;
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let mut end = index + 1;
            while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '-') {
                end += 1;
            }
            let word: String = chars[index..end].iter().collect();
            if COMMANDS.iter().any(|command| *command == word) {
                out.push_str(RED);
            } else {
                out.push_str(GREEN);
            }
            out.push_str(&word);
            out.push_str(RESET);
            index = end;
            continue;
        }
        out.push(ch);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_example_ends_with_a_backslash_and_uses_no_tabs() {
        const OPTION: Opt = Opt::described("-h, --help", "show this help");
        const COMMAND: CommandRow = CommandRow {
            name: "next",
            description: "switch to another wallpaper now",
        };
        const EXAMPLE: Example = Example {
            sentence: "Run it with a long argument list.",
            command: "caelwlprs command caelestia wallpaper --file {path} --extra one --extra two",
        };
        let page = HelpPage {
            usage: &["caelwlprs <command> [<args>]"],
            description: "Rotate landscape wallpapers.",
            options: &[OPTION],
            commands: &[COMMAND],
            examples: &[EXAMPLE],
            notes: "The path is quoted.",
        };
        let text = render(&page, 40, false);
        assert!(text.contains(" \\\n"));
        assert!(!text.contains('\t'));
        assert!(text.contains("Usage:"));
        let colored = render(&page, 80, true);
        assert!(colored.contains("\x1b[01;31m"));
        assert!(colored.contains("\x1b[01;32m"));
        assert!(!render(&page, 80, false).contains('\x1b'));
    }
}
