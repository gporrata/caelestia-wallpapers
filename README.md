# hypr-wallpaper

`hyprwps` rotates landscape wallpapers on a Hyprland session. It downloads photos from Unsplash, Pexels, Pixabay, and Wallhaven, includes folders you configure, and sets the current image with [hyprpaper](https://wiki.hyprland.org/Hypr-Ecosystem/hyprpaper/).

A shown image is at least 1920 by 1080 and at least 1.5 times as wide as it is tall, which keeps 3:2 and wider. The file on screen is a labelled 16:9 JPEG, applied with cover on every monitor. Wallhaven searches are 16:9 at that minimum size.

## Requirements

- Hyprland
- hyprpaper
- Quickshell (`qs`), for `hyprwps run`
- A systemd user session, for the rotation service

## Install

```sh
make install
```

`make install` builds the release binary. It installs `hyprwps` into `~/.cargo/bin` when that directory exists, and into `~/.local/bin` otherwise. `PREFIX` or `BINDIR` selects another directory. `make test` runs the unit tests. `make uninstall` removes the binary and leaves the user service in place.

## Use

```sh
hyprwps terms mountains
hyprwps key unsplash <key>
hyprwps init
hyprwps start
hyprwps run
```

`hyprwps start` installs and starts the `hypr-wallpaper` user service. The service runs `hyprwps daemon`, which switches wallpapers on the configured interval. The default interval is 30 minutes. Change it with `hyprwps update 1h`.

`hyprwps run` opens the Quickshell menu. The menu can switch to another wallpaper, hide or delete the current file, block the photographer, and list search terms and blocked photographers. Escape closes the menu. The arrow keys move through the items.

`hyprwps terms` with no arguments edits the search list. Up and down move, Del removes the selected term and the pictures downloaded for it, and Esc saves. `hyprwps folder ~/Pictures/Trips` adds a folder in place. Hiding one of those files skips it and leaves it on disk. Deleting a downloaded file removes it and skips that download later.

Wallhaven can search without an API key. Unsplash, Pexels, and Pixabay need a key. `hyprwps key` lists whether each key is set, and it does not print a saved key.

`hyprwps --help` prints the full command list. `hyprwps <command> --help` prints one command.

## Files

| Path | Contents |
| --- | --- |
| `~/.config/hypr-wallpaper/config.json` | Interval, search terms, folders, and API keys |
| `~/.config/hypr-wallpaper/<provider>/` | Downloaded images |
| `~/.local/share/hypr-wallpaper/hypr-wallpaper.db` | Download, hide, and block history |
| `~/.cache/hypr-wallpaper/` | Labelled copy shown by hyprpaper |
| `~/.local/state/hypr-wallpaper/current.txt` | Source path of the current wallpaper |
| `~/Pictures/Wallpapers/` | Symlinks to the provider caches and configured folders |

`hyprwps path` prints these locations. The first run renames leftover `caelestia-wallpapers` config, data, cache, and state directories.
