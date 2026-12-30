use crate::manual::{self, CommandRow, Example, HelpPage, Opt, opt};

const HELP_OPT: Opt = opt!("-h, --help", "show this help");
const HELP_OPTS: &[Opt] = &[HELP_OPT];

const MAIN_DESCRIPTION: &str = "Rotate landscape wallpapers on this Hyprland session with hyprpaper, and open a Quickshell menu for the current file. Photos are downloaded from Unsplash, Pexels, Pixabay, and Wallhaven. Configured folders are included in place.";

const MAIN_NOTES: &str = "Wallpapers are set with hyprpaper. The labelled 16:9 JPEG is applied with cover on every monitor. hyprwps run opens the Quickshell menu, which can switch, hide, or delete the current wallpaper, block the photographer, and list search terms and blocked photographers. Settings live in ~/.config/hypr-wallpaper/config.json. Provider images are stored beside that file, history is in ~/.local/share/hypr-wallpaper/hypr-wallpaper.db, and the labelled copy is in ~/.cache/hypr-wallpaper/. The daemon installs a systemd user service. It removes downloaded wallpapers whose search term is no longer configured, and it does not set one of those files as the wallpaper. Deleting a downloaded wallpaper removes the file and skips that download later. Hiding a file from a configured folder leaves the file on disk. A shown image must be at least 1920 by 1080 and at least 1.5 times as wide as it is tall, which keeps 3:2 and wider. Wallhaven searches 16:9 at that minimum size. Symlinks for the provider caches and configured folders are placed in ~/Pictures/Wallpapers.";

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
        usage: &["hyprwps <command> [<args>]"],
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
        name: "run",
        description: "open the Quickshell wallpaper menu",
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
        sentence: "Open the wallpaper menu.",
        command: "hyprwps run",
    },
    Example {
        sentence: "Add a search term and a local folder.",
        command: "hyprwps terms mountains",
    },
    Example {
        sentence: "Include an existing folder without copying its files.",
        command: "hyprwps folder ~/Pictures/Trips",
    },
];

fn command_page(name: &str) -> Option<HelpPage> {
    let page = match name {
        "block" => page(
            &["hyprwps block <name>"],
            "Block a photographer so later downloads skip their work, and remove that photographer's cached files. Files inside a configured folder stay on disk.",
            "",
        ),
        "blocked" => page(
            &["hyprwps blocked"],
            "List blocked photographers and the number of wallpapers in each history status.",
            "",
        ),
        "daemon" => page(
            &["hyprwps daemon"],
            "Run the rotation loop, download when the pool is empty, and publish the tray menu. The systemd user service starts this command. Wallpapers are applied with hyprpaper.",
            "The daemon removes downloaded wallpapers whose search term is no longer configured, and it does not set one of those files as the wallpaper. Open the Quickshell menu with hyprwps run.",
        ),
        "run" => page(
            &["hyprwps run"],
            "Open the Quickshell wallpaper menu. The menu switches to another wallpaper, hides or deletes the current file, blocks the photographer, and lists search terms and blocked photographers.",
            "The menu is a Quickshell layer. Escape closes it, and the arrow keys move through the items.",
        ),
        "folder" => page(
            &["hyprwps folder [<path>]"],
            "List configured image folders, or add a folder when a path is given. Images stay where they are and are scanned recursively.",
            "Hiding one of these images from the menu skips it during rotation and does not delete the file.",
        ),
        "init" => page(
            &["hyprwps init"],
            "Download one new landscape image per search term from each provider that has an API key. Wallhaven runs without a key.",
            "",
        ),
        "key" => page(
            &["hyprwps key [<provider> [<key>]]"],
            "List whether each provider has an API key, save a key, or clear a key when the key argument is omitted. The provider is unsplash, pexels, pixabay, or wallhaven.",
            "Wallhaven can search safe-for-work 16:9 images without a key. A saved key is not printed back.",
        ),
        "next" => page(
            &["hyprwps next"],
            "Choose another wallpaper that meets the landscape frame and switch to it immediately.",
            "",
        ),
        "path" => page(
            &["hyprwps path"],
            "Print the config file, provider directories, database, labelled-image cache, picture links, and the current wallpaper.",
            "",
        ),
        "restart" => page(
            &["hyprwps restart"],
            "Install the systemd user service when it is missing, then restart it.",
            "",
        ),
        "start" => page(
            &["hyprwps start"],
            "Install the systemd user service when it is missing, enable it, and start it.",
            "",
        ),
        "status" => page(
            &["hyprwps status"],
            "Show the systemd user status for the wallpaper service.",
            "",
        ),
        "stop" => page(
            &["hyprwps stop"],
            "Stop the systemd user service. The unit file stays installed.",
            "",
        ),
        "terms" => page(
            &["hyprwps terms [<term>...]"],
            "Add one or more search terms used by every provider. With no terms, open an interactive list.",
            "In the interactive list, the up and down arrows move, Del removes the selected term, and Esc saves. Removing a term deletes the wallpapers downloaded for that term and takes those files out of rotation. A wallpaper deleted on its own stays deleted. The daemon also skips a file whose search term is no longer configured.",
        ),
        "unblock" => page(
            &["hyprwps unblock <name>"],
            "Unblock a photographer. Individually deleted wallpapers stay deleted.",
            "",
        ),
        "unfolder" => page(
            &["hyprwps unfolder <path>"],
            "Remove a folder from rotation. The directory and its images stay on disk.",
            "",
        ),
        "uninstall" => page(
            &["hyprwps uninstall"],
            "Stop and disable the systemd user service, then remove its unit file.",
            "",
        ),
        "update" => page(
            &["hyprwps update <frequency>"],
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
        assert!(text.starts_with("Usage: hyprwps <command> [<args>]\n"));
        assert!(text.contains("\n\nOptions:\n"));
        assert!(text.contains("\n\nCommands:\n"));
        assert!(text.contains("\n\nExamples:\n"));
        assert!(text.contains("\n\nNotes:\n"));
        assert!(text.contains("hyprpaper"));
        assert!(text.contains("hyprwps run"));
        assert!(!text.contains('\t'));
        assert!(text.contains("  block <name>"));
        assert!(command_page("run").is_some());
        assert!(command_page("command").is_none());
        assert!(command_page("missing").is_none());
    }
}
