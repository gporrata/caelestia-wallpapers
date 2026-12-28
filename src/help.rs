use crate::manual::{self, CommandRow, Example, HelpPage, Opt, opt};

const HELP_OPT: Opt = opt!("-h, --help", "show this help");
const HELP_OPTS: &[Opt] = &[HELP_OPT];

const MAIN_DESCRIPTION: &str = "Rotate landscape wallpapers on this Hyprland session and show the current file from the Caelestia bar tray. Photos are downloaded from Unsplash, Pexels, Pixabay, and Wallhaven. Configured folders are included in place.";

const MAIN_NOTES: &str = "The wallpaper command is a shell command. {path} is replaced with a shell-quoted path of the labelled 16:9 JPEG. When {path} is absent, that path is appended. The default command is caelestia wallpaper --file {path}. Settings live in ~/.config/caelestia-wallpapers/config.json. Provider images are stored beside that file, history is in ~/.local/share/caelestia-wallpapers/caelestia-wallpapers.db, and the labelled copy is in ~/.cache/caelestia-wallpapers/. The daemon installs a systemd user service. Its tray icon uses the status notifier host in the Caelestia bar. When the daemon starts, it sets bar.popouts.tray to true in ~/.config/caelestia/shell.json so the bar shows tray menus on hover. It also removes downloaded wallpapers whose search term is no longer configured, and it does not set one of those files as the wallpaper. Clicking the icon opens a wallpaper info window. More actions hides a folder file, deletes a downloaded file, or blocks the photographer, and then shows another wallpaper. Deleting a downloaded wallpaper removes the file and skips that download later. Hiding a file from a configured folder leaves the file on disk. A shown image must be at least 1920 by 1080 and at least 1.5 times as wide as it is tall, which keeps 3:2 and wider. Wallhaven searches 16:9 at that minimum size. Symlinks for the provider caches and configured folders are placed in ~/Pictures/Wallpapers so the Caelestia launcher can browse them.";

pub fn print_main() {
    print_page(&main_page());
}

pub fn print_command(name: &str) -> bool {
    let Some(page) = command_page(name) else {
        return false;
    };
    print_page(&page);
    true
}

fn print_page(page: &HelpPage) {
    let text = manual::render(
        page,
        manual::terminal_columns(),
        manual::stdout_is_terminal(),
    );
    print!("{text}");
}

fn main_page() -> HelpPage {
    HelpPage {
        usage: &["cwps <command> [<args>]"],
        description: MAIN_DESCRIPTION,
        options: HELP_OPTS,
        commands: MAIN_COMMANDS,
        examples: MAIN_EXAMPLES,
        notes: MAIN_NOTES,
    }
}

const MAIN_COMMANDS: &[CommandRow] = &[
    CommandRow {
        name: "block <name>",
        description: "block a photographer and remove cached downloads",
    },
    CommandRow {
        name: "blocked",
        description: "list blocked photographers and history counts",
    },
    CommandRow {
        name: "command [<template>]",
        description: "print or set the wallpaper switch command",
    },
    CommandRow {
        name: "daemon",
        description: "run the rotation loop. The user service starts this.",
    },
    CommandRow {
        name: "folder [<path>]",
        description: "list image folders, or add one path",
    },
    CommandRow {
        name: "init",
        description: "download one image per term from each configured provider",
    },
    CommandRow {
        name: "key [<provider> [<key>]]",
        description: "list, save, or clear a provider API key",
    },
    CommandRow {
        name: "next",
        description: "switch to another wallpaper now",
    },
    CommandRow {
        name: "path",
        description: "print the config, image, database, and cache paths",
    },
    CommandRow {
        name: "restart",
        description: "restart the user service",
    },
    CommandRow {
        name: "start",
        description: "install and start the user service",
    },
    CommandRow {
        name: "status",
        description: "show the user service status",
    },
    CommandRow {
        name: "stop",
        description: "stop the user service",
    },
    CommandRow {
        name: "terms [<term>...]",
        description: "add search terms, or edit the list interactively",
    },
    CommandRow {
        name: "unblock <name>",
        description: "unblock a photographer",
    },
    CommandRow {
        name: "unfolder <path>",
        description: "remove an image folder from rotation",
    },
    CommandRow {
        name: "uninstall",
        description: "stop and remove the user service",
    },
    CommandRow {
        name: "update <frequency>",
        description: "set the rotation interval, such as 30m or 1h",
    },
];

const MAIN_EXAMPLES: &[Example] = &[
    Example {
        sentence: "Point the switch command at Caelestia.",
        command: "cwps command caelestia wallpaper --file {path}",
    },
    Example {
        sentence: "Add a search term and a local folder.",
        command: "cwps terms mountains",
    },
    Example {
        sentence: "Include an existing folder without copying its files.",
        command: "cwps folder ~/Pictures/Trips",
    },
];

fn command_page(name: &str) -> Option<HelpPage> {
    let page = match name {
        "block" => page(
            &["cwps block <name>"],
            "Block a photographer so later downloads skip their work, and remove that photographer's cached files. Files inside a configured folder stay on disk.",
            "",
        ),
        "blocked" => page(
            &["cwps blocked"],
            "List blocked photographers and the number of wallpapers in each history status.",
            "",
        ),
        "command" => page(
            &["cwps command [<template>]"],
            "Print the shell command that switches the wallpaper, or replace it. {path} marks where the labelled image path is substituted, and it is inserted already quoted for the shell.",
            "{path} is replaced with a shell-quoted image path. Leave {path} out to append the path as the last argument. The default command is caelestia wallpaper --file {path}.",
        ),
        "daemon" => page(
            &["cwps daemon"],
            "Run the rotation loop, download when the pool is empty, and show the tray menu in the Caelestia bar. The systemd user service starts this command.",
            "On start, the daemon sets bar.popouts.tray to true in ~/.config/caelestia/shell.json so the bar can open tray menus on hover. It removes downloaded wallpapers whose search term is no longer configured, and it does not set one of those files as the wallpaper.",
        ),
        "folder" => page(
            &["cwps folder [<path>]"],
            "List configured image folders, or add a folder when a path is given. Images stay where they are and are scanned recursively.",
            "Hiding one of these images from the tray skips it during rotation and does not delete the file.",
        ),
        "init" => page(
            &["cwps init"],
            "Download one new landscape image per search term from each provider that has an API key. Wallhaven runs without a key.",
            "",
        ),
        "key" => page(
            &["cwps key [<provider> [<key>]]"],
            "List whether each provider has an API key, save a key, or clear a key when the key argument is omitted. The provider is unsplash, pexels, pixabay, or wallhaven.",
            "Wallhaven can search safe-for-work 16:9 images without a key. A saved key is not printed back.",
        ),
        "next" => page(
            &["cwps next"],
            "Choose another wallpaper that meets the landscape frame and switch to it immediately.",
            "",
        ),
        "path" => page(
            &["cwps path"],
            "Print the config file, provider directories, database, labelled-image cache, picture links, and the current switch command.",
            "",
        ),
        "restart" => page(
            &["cwps restart"],
            "Install the systemd user service when it is missing, then restart it.",
            "",
        ),
        "start" => page(
            &["cwps start"],
            "Install the systemd user service when it is missing, enable it, and start it.",
            "",
        ),
        "status" => page(
            &["cwps status"],
            "Show the systemd user status for the wallpaper service.",
            "",
        ),
        "stop" => page(
            &["cwps stop"],
            "Stop the systemd user service. The unit file stays installed.",
            "",
        ),
        "terms" => page(
            &["cwps terms [<term>...]"],
            "Add one or more search terms used by every provider. With no terms, open an interactive list.",
            "In the interactive list, the up and down arrows move, Del removes the selected term, and Esc saves. Removing a term deletes the wallpapers downloaded for that term and takes those files out of rotation. A wallpaper deleted on its own stays deleted. The daemon also skips a file whose search term is no longer configured.",
        ),
        "unblock" => page(
            &["cwps unblock <name>"],
            "Unblock a photographer. Individually deleted wallpapers stay deleted.",
            "",
        ),
        "unfolder" => page(
            &["cwps unfolder <path>"],
            "Remove a folder from rotation. The directory and its images stay on disk.",
            "",
        ),
        "uninstall" => page(
            &["cwps uninstall"],
            "Stop and disable the systemd user service, then remove its unit file.",
            "",
        ),
        "update" => page(
            &["cwps update <frequency>"],
            "Set how often the daemon switches wallpapers. The frequency is a humantime value such as 30m, 1h, or 2h30m.",
            "",
        ),
        _ => return None,
    };
    Some(page)
}

fn page(
    usage: &'static [&'static str],
    description: &'static str,
    notes: &'static str,
) -> HelpPage {
    HelpPage {
        usage,
        description,
        options: HELP_OPTS,
        commands: &[],
        examples: &[],
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_help_has_the_required_sections_and_the_switch_command() {
        let text = manual::render(&main_page(), 80, false);
        assert!(text.starts_with("Usage: cwps <command> [<args>]\n"));
        assert!(text.contains("\n\nOptions:\n"));
        assert!(text.contains("\n\nCommands:\n"));
        assert!(text.contains("\n\nExamples:\n"));
        assert!(text.contains("\n\nNotes:\n"));
        assert!(text.contains("{path}"));
        assert!(text.contains("caelestia wallpaper --file {path}"));
        assert!(!text.contains('\t'));
        assert!(text.contains("  block <name>"));
        assert!(command_page("command").is_some());
        assert!(command_page("missing").is_none());
    }
}
