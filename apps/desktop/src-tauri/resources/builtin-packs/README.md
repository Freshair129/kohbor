# Built-in announcer packs (package files not in git)

The three announcer packs that ship with the app (DEC-BUILTIN-PACKS-20261130) are copied here
as their original package files, byte for byte, before a build. They hold voice audio, so they
are never committed; only this file and `manifest.json` are.

`manifest.json` pins each file by name, package id, revision and container SHA-256. It is
compiled into the host, so a missing or altered file is reported, never trusted.
`tauri.conf.json` maps this folder to `<resource dir>/builtin-packs/`.

On start the host installs each listed pack that is not installed yet through the normal
store install (same integrity checks), remembers it in `builtin-packs.json` in the app data
directory, and never reinstalls a pack the player removed. Without the files nothing happens
and the log says why.

Fill the folder (copy, never re-zip): see the packs section of `docs/design/MEDIA-PACK-SPEC.md`.
