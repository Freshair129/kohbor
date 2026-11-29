# Game dataset text and images (not in git)

`tools/gamedata` writes the Kohbor game dataset's text + images bundle here as
`b<build>/` (`gamedata-b<build>.text.json`, `images/`, `manifest.json`). It holds Valve
text and art, so it is never committed (DEC-GAME-ASSETS-20261129); only this file is.

`tauri.conf.json` maps this folder to `<resource dir>/gamedata/`. The host commands
`gamedata_text` and `gamedata_image` read it offline. Without the bundle the Game Data
pages show names from unit ids and placeholder portraits, with a reason.
