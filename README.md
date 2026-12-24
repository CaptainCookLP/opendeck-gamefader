# GameFader

*Formerly SteamVolume. The folder and tags keep the old name. It has a new plugin ID since v0.4.0, so OpenDeck treats it as a new plugin: add its actions to your keys again, then remove the old version.*

OpenDeck plugin: a dial controls the volume of the **Steam game that is currently running**.
Developed for the STREONOR Stream Controller S10 (Pro), works with any device that OpenDeck reports as an encoder.

![GameFader: display states and settings](docs/vorschau.png)

## Features
- **Rotate:** Game volume ± step size (1/2/5/10%).
- **Press:** Toggle mute (can be turned off).
- **Display:** Game icon (from the Steam library cache, can be turned off, otherwise a gamepad symbol), game name, percentage and bar. When muted, the set volume stays visible as a gray bar. Messages: “No game”, “No audio”.
- **Platforms:** Windows and Linux in **one** plugin package (OpenDeck picks `steamvolume.exe` or `steamvolume` automatically).
- **Category:** The action appears in OpenDeck under **GameFader** (no longer under “Custom”).
- **Game detection:**
  1. `<Steam>/logs/gameprocess_log.txt` (AppID, PID; child processes are included, so on Linux also Proton/Wine processes)
  2. Fallback: `RunningAppID` from the registry (`HKCU\Software\Valve\Steam`, Windows) or `~/.steam/registry.vdf` (Linux) + processes in the game's installation folder
- **Audio:** Windows through the audio sessions (Core Audio), Linux through the playback streams of PulseAudio/PipeWire (`pactl`).
- **Steam folder:** The detected default folder (registry/default paths, including further libraries from `libraryfolders.vdf`) is entered in the text field automatically, and you can set your own path. “Check” shows the result below it with a green or red dot.

## Languages
The same as OpenDeck itself: English, German, Korean, Portuguese (Brazil), Swedish, Ukrainian (fallback: English). The display and the property inspector follow the language that OpenDeck reports. The plugin folder also contains language files (`de.json` etc.) for the name and tooltip.

## Installation (Windows and Linux)
Because of its own display layout, the plugin requires OpenDeck 2.14 or later (devices from device plugins, e.g. Ajazz), or 2.13 or later for the Stream Deck +.

1. Download `GameFader-vX.Y.Z.zip` from the [releases](https://github.com/CaptainCookLP/opendeck/releases?q=steamvolume) (tags `steamvolume-vX.Y.Z`; test builds: Actions → *GameFader CI* → Artifacts).
2. OpenDeck → Plugins → *Install from file* (or copy the folder `io.github.captaincooklp.gamefader.sdPlugin` into the OpenDeck plugin folder).
3. Drag the **Game volume** action onto a dial.

### Linux requirements
- `pactl` must be installed (package `pulseaudio-utils` or `libpulse`; also works with PipeWire through `pipewire-pulse`).
- Steam folders are searched for automatically: `~/.steam/steam`, `~/.local/share/Steam` and Flatpak (`~/.var/app/com.valvesoftware.Steam/.local/share/Steam`).
- Steam as a Flatpak or Snap: the process IDs inside the sandbox may not match those outside, in which case no game may be detected.

## Building
```bash
cargo test
cargo build --release   # on Windows: steamvolume.exe, on Linux: steamvolume
```
The folder `io.github.captaincooklp.gamefader.sdPlugin` plus `steamvolume.exe` and `steamvolume` makes up the plugin.

## Status / notes
- Alpha. The audio integration (Windows and Linux) and the interaction with OpenDeck have not been tested on real hardware yet.
- The log format of `gameprocess_log.txt` is parsed leniently (“adding PID … as a tracked process” / “no longer tracking PID …”). If yours looks different, please report a sample line as an issue.
- Not included: the planned second action “App volume” (master/focused app/fixed app).

## CI & releases
The plugin lives in the monorepo [CaptainCookLP/opendeck](https://github.com/CaptainCookLP/opendeck) in the `steamvolume/` folder. The workflows are in the root folder under `.github/workflows/`.
- **CI** (`steamvolume-ci.yml`, runs on changes in `steamvolume/` on `main`/`main-dev`): checks the plugin structure, `cargo fmt`/`clippy`, unit and protocol tests (Linux + Windows; the protocol tests run the plugin against a fake OpenDeck server), then Linux and Windows builds, combined into one ZIP artifact.
- **Release** (`steamvolume-release.yml`), two ways:
  1. Actions → *GameFader Release* → *Run workflow* on `main` with a version (e.g. `0.2.0`, optionally as a pre-release): the workflow sets the version in `Cargo.toml` and `manifest.json`, tests, builds, commits, creates the tag `steamvolume-v0.2.0` and publishes `GameFader-v0.2.0.zip` (Windows + Linux) with its SHA-256 as a GitHub release.
  2. Push a tag yourself (`git tag steamvolume-v0.2.0 && git push origin steamvolume-v0.2.0`): the version in the files must then already match (`python3 scripts/set_version.py 0.2.0`).
- Check locally (in the `steamvolume/` folder): `python3 scripts/validate_plugin.py && cargo test`.

## Publishing in the OpenAction catalogue
Prepared according to [OpenActionAPI/plugins](https://github.com/OpenActionAPI/plugins#submitting-a-plugin):
- Entry for `catalogue.json`: `docs/openaction-catalogue-entry.json` (key = bundle ID, `name`/`author` as in the manifest, `ai_assisted: true`).
- Catalogue icon: `docs/io.github.captaincooklp.gamefader.png` (512 px, same as `icons/plugin@2x.png`).
- Requirements in the GitHub repo: topic `openaction`, repo description identical to `description` in the entry, at least one release with `GameFader-vX.Y.Z.zip`.

*Note: This plugin was developed with the help of AI (Claude).*

---

This repository is generated from the [opendeck](https://github.com/CaptainCookLP/opendeck) monorepo with every release.
Please open issues and pull requests [there](https://github.com/CaptainCookLP/opendeck/issues).
