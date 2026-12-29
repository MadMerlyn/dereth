# Sample: Inventory

**Provenance: design.** A walk-through of a sample plugin that ships with Dereth; its source is
[`dereth/plugins/inventory/`](../../../../dereth/plugins/inventory/).

| | |
|---|---|
| id | `network.dereth.inventory`, version 0.4.0, API 0.7 |
| files | `plugin.toml`, `main.lua` (its window, commands and the task that does the work), `log.lua` (the log of every character's items), `browse.lua` (the Browse page's lists), `record.lua` (a character's list as a file), `look.lua` (an item's look as a line of it), `match.lua` (searching by colour), `info.lua` (an item's line), `tools.lua` (stacking, packing, sets of gear, trading at a vendor), `suits.lua` (the suit builder) |
| contexts | `world` |
| permissions | `act.interactive` ("Stacks, packs, trades and puts on a set of gear or a suit when you click or type /inv."), `auto.craft` ("Merges partial stacks and puts items in their packs as they come, when you turn that on."), `auto.vendor` ("Sells and buys by a vendor's profile when its wares show, when you turn that on."), `peers.local` ("Tells your other clients on this machine which character's list changed, so they read it again."), `plugins.call` ("Asks Tank for the looks you saved there, to find the items that match them.") |
| capabilities | `ui.window` required, `peers.local` and `ui.model` optional |

## What it does

The inventory tools of Mag-Tools, written for Dereth from what they do for a player:

- **The log.** What each character holds and wears is logged for the world: a few seconds after it
  enters the world, and again a few seconds after its inventory changes. Each item's record keeps
  its name, class, count, where it is (worn, the main pack, or which side pack), value and burden,
  and, once the item has been appraised, what its appraisal tells: armor level, spells, set,
  workmanship, ratings, what it takes to wield, arcane lore, tinkers, whether it is attuned. With
  **Appraise** on (the default), the gear the character holds that has not been appraised is
  appraised, four a second, so its record is whole; the list is written when they are done, or at
  most once a minute while there are many.
- **Files.** Each character's list is a file of its own in the plugin's data folder,
  `characters/<world>/<character>.txt`, and a client writes only the file of the character it is
  playing, so every character of the world sees every other's and clients open together lose
  nothing. After a write the other clients on the machine are told which file to read again
  (`peers.local`); they also read the files at login, when the window opens, on **Refresh** and on
  `/inv refresh`. A list the world store holds from version 0.1.0 is moved into its file at login.
  **Forget** leaves a marker in the file, until that character enters the world again.
- **Auto scan.** On by default, kept for each character. Off, nothing is recorded, appraised for the
  log or written; the last list stays searchable. **Scan now** records once either way.
- **Browsing.** The **Browse** page, the first, needs no search. **Everyone** and the characters
  are down the left, each with its count of items: the one being played first, then by name. The
  chosen one's items are at the right (**Item**, **Count**, **Where**, and with Everyone
  **Character**). **Show** takes Everything, Worn, Weapons (casters with them), Armor, Clothing,
  Jewelry, Salvage or Other; **Sort** is by Where (worn first, then pack by pack), Name, Value or
  Burden; **Filter** narrows the list as words are typed, by name, spells and set. The line under
  them says when that character was last recorded (with Everyone, the oldest list). An item chosen
  shows its model, details and **Match colors**. The list is read again when a character is
  recorded, here or on another client, keeping the item chosen. `/inv` opens on this page;
  `/inv browse <character>` (or `everyone`) shows one. The choices are kept until the character
  logs out or the plugin is reloaded.
- **Long lists.** A window holds 64 KiB of text, so Browse, Find and a color search show at most
  500 rows (fewer where the rows are long), and say how many more are hidden.
- **The window's size.** The lists, the details and the model share the window's height, down to
  22 lines; below that a page would scroll, so it is the least. The model is 80 to 320 units a
  side, by the window's size. The size is kept for the character.
- **Finding.** `/inv find <words>` (or the **Find** page) lists every logged item, of every
  character, whose name, spells or set's name hold each of the words: `/inv find epic strength`,
  `/inv find defender`. A result chosen in the window shows its line; `/inv info <words>` says the
  lines of the first five.
- **Models** (`ui.model`). Each item's look is recorded with it, as numbers that name records of
  the game's own files. The item chosen on **Find**, **Suits** or **Gear** shows its model beside
  the list, turning; a drag turns it. It works for the items of characters who are not logged in.
  `/inv set Models off` turns models off. An item recorded before this says to **Scan now** on its
  character. Armor is drawn as it lies on the ground, not as worn. Only the Horizon interface and
  its skins (Phosphor, Chitin Hive) draw models; the others show a placeholder.
- **Looks** (`ui.model`). `/inv look` lists the looks saved in Tank; `/inv look GSA` finds every
  character's armor and clothing that matches one, closest first, and `/inv look GSA within 8`
  allows more (5 otherwise, as in loot rules). On **Find**, **Colors** (closed at first) shows the
  look, the allowance, how colors are matched, **Worn on** and **Save as look**; choose the look
  there, and the words box narrows it. Closed, **Search** is by words alone. The comparison is Tank's own. Tank's looks are asked of it, and a copy is
  kept for when it is not loaded. Items recorded without a look are not compared: the line says how
  many and names up to three characters needing **Scan now**; the **Characters** page lists them all.
- **Match colors** (`ui.model`). The button beside a chosen item, or `/inv match [within <n>]`
  for the item selected in the game, finds the armor and clothing that go with it, on every
  character, leaving itself out. **Worn on** narrows it to one place. **Same colors** (the
  default) compares as `looks like` does; **Shares a color** takes a piece with one of its main
  colors, and names the color (the chosen result shows a square of it). An item with no dyed areas
  cannot be matched. **Save as look** saves the chosen item's colors in Tank under the name typed.
- **Item information.** When an appraisal of what the player has selected comes, a line of what
  it is goes to the chat (with **Info** on, the default): `Gold Ring: Epic Strength; Dmg 2; Value
  5,000`, its armor level or damage, spells, set, workmanship and tinkers, ratings, what it takes
  to wield, arcane lore, value and burden.
- **Stacking.** `/inv stack` merges partial stacks of one name, the top-most into the bottom-most
  with room, so the one partial stack left is the top-most; with **AutoStack** on, as items come.
- **Packing.** **PackRules** names where items go: `Scarab=2, Taper=2, Salvage=3` puts an item
  whose name holds `Scarab` in pack 2 (the first side pack). `/inv pack` moves each item to its
  rule's pack, while that pack has room; with **AutoPack** on, as items come.
- **Sets of gear.** `/inv gear save <name>` keeps what the character wears as a set;
  `/inv gear wear <name>` puts each of its items on again, one at a time, and says what it could
  not (an item no longer held). The sets are kept with the character, and never sold.
- **Trading at a vendor.** A vendor's own loot profile, `vendors/<its name>.utl` in the plugin's
  data folder, says what to sell to it and what to buy from it, as Mag-Tools reads one: when the
  vendor's wares show (with **AutoTrade** on), or on `/inv trade`, it sells what the profile's Sell
  rules match from the packs (nothing worn, no pack, nothing in a saved set), then buys what a Keep
  # rule matches up to its count and one of what a Keep rule matches that the character lacks, no
  more than its pyreals pay for.
- **Suits** (in the manner of SuitBuilder). From the gear every character of the world has
  logged, the best suit for the character playing: armor and underclothes over each part of the
  body (a hauberk over the chest, abdomen and upper arms takes all three), a necklace, two
  bracelets, two rings, a trinket and a cloak, no two pieces over one place. What matters, in this
  order: the spells asked for (`SuitSpells`: `Strength, Invulnerability`), each family counted
  once at the best tier the suit holds (Legendary, Epic, Major, Moderate, Minor), and the pieces
  of the set asked for (`SuitSet`: `Defender's`, up to five); then the items' ratings; then the
  armor level over each part of the body. `SuitFrom` names the characters to draw from (every one
  when empty). A piece is left out when it takes a higher level to wield than the character has,
  when it is attuned to another character, or when its appraisal is not logged. A piece locked
  (`/inv suit lock <words>`, or **Lock chosen**) is in every suit. The search tries the
  suits in turn, the most promising pieces first, leaving a branch once nothing in it could beat
  the best suit found, so the best it reports is the best there is among each place's eight most
  promising pieces; it shows that and the four best met on the way. `/inv suit wear` (or **Put on
  yours**) puts on the pieces the character holds, and names the characters holding the
  rest.

Its **window** has the **Auto scan** switch and **Scan now** above six pages: **Browse** (above),
**Find** (the words, **Search**, the results and the chosen one's details, a fact and a spell to a
row; **Browse**, **Suits** and **Gear** show the same for a chosen piece), **Characters** (each
logged character, its items, level and when it was last recorded; **Browse** (the one chosen),
**Log now**, **Forget chosen** and **Refresh**), **Tools** (the settings above, **Stack now**,
**Pack now** and **Trade now**), **Suits** (the spells, the set and the characters to draw from,
**Build**, the suits found and the chosen one's pieces, **Put on yours**, **Lock chosen** and
**Unlock all**) and **Gear** (the sets, a name, **Keep worn**, **Put it on**
and **Remove**). The commands are shortcuts:

| command | does |
|---|---|
| `/inv` | opens the window on Browse |
| `/inv browse [<character>\|everyone]` | opens Browse, on that character's items or everyone's |
| `/inv find <words>`, `/inv info <words>` | the items of every character holding the words, and their lines |
| `/inv look`, `/inv look <name> [within <n>]` | the looks saved in Tank; the items matching one |
| `/inv match [within <n>]` | the items whose colors go with the one selected |
| `/inv scan` (or `/inv log`), `/inv chars`, `/inv forget <character>` | records this character now; the characters logged; forgets one |
| `/inv auto [on\|off]`, `/inv refresh` | turns Auto scan on or off (no word: flips it); reads every file again |
| `/inv stack`, `/inv pack`, `/inv trade` | merges partial stacks; puts items in their packs; trades with the open vendor |
| `/inv gear`, `/inv gear save\|wear\|remove <name>` | the sets of gear, and keeping, wearing or forgetting one |
| `/inv suit`, `/inv suit wear [n]` | builds the best suits; puts on the pieces of suit `n` (1, the best) the character holds |
| `/inv suit lock <words>`, `/inv suit unlock [<words>]` | keeps a logged piece in every suit; lets one go, or all |
| `/inv set <setting> <value>`, `/inv settings` | a setting (`Info`, `Appraise`, `AutoStack`, `AutoPack`, `PackRules`, `AutoTrade`, `SuitSpells`, `SuitSet`, `SuitFrom`, `Models`), and all of them |

**The record of a look.** A list with any look is `dereth-inventory 2`: each different look once,
and each item naming one. Lists written before are `dereth-inventory 1` and still load.

## The source

One task does the work, a step every quarter second: a trade asked for, then a merge, then a move
to a pack, then the log when it is due, then an appraisal. Each step does one thing and awaits it,
so the plugin never asks the client for two inventory changes at once. A step that walks the whole
inventory yields to the next frame every few dozen items (`task.sleep(0)`), so a pack of hundreds
of items stays within an entry's time budget.

An item's record is read in one call, `item:properties()`, every property the client knows of it
by number:

```lua
	local props = item:properties() or {}
	local ints = props.ints or {}
```

and the log is kept per character in the world store, with an index of the characters logged:

```lua
	store.world[key(name)] = rec
```

The vendor's profile is read through `dereth.loot`, and each item of the pack classified by it:

```lua
			local hit = profile:classify(it)
			if hit ~= nil and hit.action == "sell" then
```

The suit builder is a branch-and-bound search over the places of the body, in a fixed order: at
each step the first place still free is given each of its candidates that fits, or left empty, so
each suit is met once. Its bound is the most the free places could still add: their best ratings
and armor, the set's pieces up to its cap, and each family's rise to the best tier among them.
Places are masks of the bits of where an item may be worn, combined with `bit32`:

```lua
	local function fit(c, place)
		if c.either ~= nil then
			return band(covered, place) == 0 and place or nil
		end
		return band(covered, c.cover) == 0 and c.cover or nil
	end
```

## How it is tested

- `dereth/testkit/tests/cpu/plugins/inventory/browse.rs`: each kind and order, the words typed,
  Everyone and a character with nothing; an item chosen; a list following another client's record
  and a forgotten character; the row limit; and the layout at the usual, least and a large size,
  kept over a reload. `browse_frames` there, run by hand, measures the longest frame.
- `dereth/testkit/tests/cpu/plugins/inventory/looks.rs`: a look saved in Tank found on two
  characters and kept without Tank; matching an item's colors, one shared color, the place worn,
  saving a look and the model beside a chosen row; a list recorded without looks counted as not
  compared; a host without `ui.model` keeping the window and files as before; a look saved on
  another client heard without a reload.
- `dereth/testkit/tests/cpu/plugins/inventory.rs :: the_inventory_logs_each_character_and_finds_items_across_them`:
  one character's items are logged, and another character's client, sharing the stores, finds
  them by a word of a name, a spell's words and a set's name; a logged item's line; an item the
  player selected says what it is when its appraisal comes.
- `dereth/testkit/tests/cpu/plugins/inventory.rs :: the_inventory_stacks_packs_puts_gear_on_again_and_trades_by_a_vendors_profile`:
  two partial stacks merged; a pack rule moving the stack to the side pack; a set of gear put on
  again after a piece came off; at a vendor, its profile's Sell rule selling the dagger and its
  Keep # rule buying tapers up to its count.
- `dereth/testkit/tests/cpu/plugins/inventory.rs :: the_suit_builder_finds_the_best_suit_across_characters_with_its_locks`:
  from two characters' gear, three pieces of the set asked for with the rings' Legendary Strength
  and Minor Invulnerability beat a hauberk's Major Invulnerability and armor; a bracelet attuned to
  the other character and leggings above the character's level are left out; with the hauberk
  locked it is in the suit; the pieces the character holds are put on, and the rest named with
  their holders.
