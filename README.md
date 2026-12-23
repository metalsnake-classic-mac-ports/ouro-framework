# ouro-framework

What the [Ouro ports](https://github.com/metalsnake-classic-mac-ports)
(Ouro-Quagmire, Ouro-S.C.Out, Ouro-Harry-the-Handsome-Executive) share
at run time: the screens every port has by the ports' rules (the game
library, adding packs, a game's menu, the level selection, the keys
page, the options page, the timeline).

The split (decided 2026-11-19): the framework holds what a screen does
and where things go (state, keys, mouse, layout). How it looks is the
game's: each port draws the screens through a `Theme` (colours, font,
boxes, its title picture behind), so a screen works the same in every
port and looks like the game it belongs to. Where a game needs more
room, the layout gets a setting; a game does not rebuild a screen.

## Crates

- `ouro-ui`: the screens. No SDL; the port maps its keyboard and gamepad
  onto `ouro_ui::Key`, gives the mouse in screen pixels and shows what a
  screen draws (a picture of the port's own type and lines of text).
  - `library`: the games the program plays, each with its fan datasets;
    the selection starts on the game played last (Return: Continue);
    "Add from a file..." and "Get packs online...".
  - `online`: "Get packs online...": the library's packs for the game,
    each marked installed, with an update, or withdrawn (installed from
    the library, which no longer has it); the chosen one's preview,
    authors, licence, size and description, and Install / Update.
  - `get_packs` (feature `get-packs`): what runs behind that screen -
    the index, previews and packs fetched by threads of their own (with
    `ouro-pack`'s `online`), the marks of what is installed; generic over
    the port's picture type. The port says which packs it has and
    installs a pack downloaded as one added from a file (Quagmire, Harry).
  - `language`: English or German; the port sets it once (else English), a
    text stands with its translation where it is used (`tr`).
  - `browser`: choosing a file inside the game (full screen, gamepad),
    for where dragging a file onto the window does not work.
  - `menu`: a game's main menu, a column of entries in a box the port
    places (Sammy: its title's box; Quagmire: under its title's rail,
    the rows lower to fit).
  - `levels`: the level selection, the same in every port: the levels
    with number, name and a tick when done (other entries, a story
    sequence, with a play mark, maybe locked); the chosen one's start view
    and the port's lines about it (best, first, latest run).
  - `options`: the options page: the game's settings with their values
    (Left / Right change one), rows the port adds (the keys page,
    Defaults), Back; the port applies and saves a change at once.
  - `keys`: the keys page: the actions with their key and pad button,
    Defaults, Back; the port takes the new key and swaps one in use.
  - `timeline`: rewind's snapshots as a tree (a lane per branch), the
    chosen one's picture and the port's line about it; the port keeps
    the snapshots and gives their tree.

- `ouro-play`: what the screens show, kept with its files (serde, PNG):
  - `records`: the level selection's records, first / best / latest
    done run with its deaths, in a JSON file the port names;
  - `rewind`: rewind's snapshots as a tree (any state the port can
    clone and serialise, a PNG and a line each), with ouro-ui's
    timeline tree, saved and loaded incrementally;
  - `saved`: Continue's state in a file that names its format;
  - `picture`: RGB pictures as PNG, halved for the snapshots.

- `ouro-pack`: fan datasets ("packs", rule 8) and the pack library
  (`ouro-packs`; its FORMAT.md describes the format): the manifest
  `pack.toml`, the checks of a pack's zip (sizes, paths, file types,
  every picture and sound decoded once), a game's catalogue (its data
  pack's files and picture sizes, without content) and the library's
  `index.json`. The library's Actions and the games run the same checks.
  The command-line tool `ouro-pack` checks a pack (`ouro-pack check
  [--json] PACK.zip CATALOGUE`, a catalogue or a folder of them), writes
  a game's catalogue (`ouro-pack catalogue DATA-PACK.zip GAME
  PORT-VERSION WIDTHxHEIGHT`), and puts a pack into the library's index
  or takes it out (`publish`, `remove`; for the library's Actions).
  With the feature `online` it fetches the index, previews and packs
  over HTTPS (a pack is checked against the index's size and SHA-256);
  `OURO_PACKS_INDEX=<url>` points it at another index, for tests (plain
  HTTP only to this computer).

Releasing a port that uses it (the Homebrew formula brings the framework
as a resource): [RELEASING.md](RELEASING.md).

## Using it

The ports find this repository next to theirs:

    [dependencies]
    ouro-ui = { path = "../ouro-framework/crates/ouro-ui" }
    ouro-play = { path = "../ouro-framework/crates/ouro-play" }
    ouro-pack = { path = "../ouro-framework/crates/ouro-pack" }

The framework's own tests run with `cargo test` in this repository.

## Licence

GNU General Public License, version 3 or later ([LICENSE](LICENSE)), like
the ports.
