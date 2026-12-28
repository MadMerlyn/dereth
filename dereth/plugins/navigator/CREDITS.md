# The atlas

Navigator comes with no places of its own. The atlas is an optional file the player supplies, in
the plugin's data folder, `plugin-data/network.dereth.navigator` in the Dereth settings folder
(on Windows, `%APPDATA%\Dereth\client`). Reload Navigator after adding it.

- `atlas.txt`: one place a line, its fields separated by tabs: type, north-south, east-west, the
  north-south and east-west it leads to (both empty unless it is a portal), and name. South and
  west are negative.
- `atlas-notes.txt`, optional: the description of each place, on the same line number, with `\n`
  for a line break. `/nav info` says it.
