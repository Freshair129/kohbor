# Game dataset text and images (not in git)

`tools/gamedata` writes the Kohbor game dataset's text + images bundle here as
`b<build>/` (`gamedata-b<build>.text.json`, `images/`, `manifest.json`). It holds Valve
text and art, so it is never committed (DEC-GAME-ASSETS-20261129); only this file is.

`tauri.conf.json` maps this folder to `<resource dir>/gamedata/`. The host commands
`gamedata_text` and `gamedata_image` read it offline. Without the bundle the Game Data
pages show names from unit ids and placeholder portraits, with a reason.

Installer builds: `tools/release/check_gamedata_set.py` checks this folder against the set's
`manifest.json` and stops the build when the set of the app's dataset build is missing, incomplete
or changed, or when the folder holds any other file (every file here is shipped). Its
`--copy-from <folder b<build>>` copies a published set in; it never overwrites or deletes one.
See `docs/operations/RELEASE-UPDATES.md`.
