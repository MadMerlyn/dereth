-- Inventory: the inventory tools of Mag-Tools, for every character of the world.
--
-- - The log: what each character holds and wears, a file a character (log.lua), and searched
--   from any of them: by words of an item's name, its spells or its set.
-- - Item information: when the player appraises what they selected, a line of what it is
--   (info.lua).
-- - Stacking (partial stacks merged), packing by rules (an item put in the pack its name's rule
--   names), sets of gear put on at once, and trading at a vendor by the vendor's own loot profile
--   (`vendors/<its name>.utl` in the data folder), as soon as its wares show (tools.lua).
-- - The suit builder: from every character's logged gear, the best suits for this character by
--   the spells and the set asked for (suits.lua).
--
-- - Tags on items, the checklists saved from them, and sending a tag's items to another of the
--   player's characters through the trade window (tags.lua, sets.lua, send.lua, tagui.lua).
--
-- /inv                       open the window, on the Browse page
-- /inv browse [<character>|everyone]   a character's items, or everyone's
-- /inv find <words>          the items of every character holding the words
-- /inv look                  the looks saved in Tank
-- /inv look <name> [within n]   every character's armor and clothing matching a look
-- /inv match [within n]      the armor and clothing whose colors go with the item selected
-- /inv scan                  log this character now (/inv log too)
-- /inv auto [on|off]         scan this character's inventory by itself, or not (no word: flip)
-- /inv refresh               read every character's log again
-- /inv chars                 the characters logged
-- /inv forget <character>    forget a character's log
-- /inv info <item>           the information of a logged item, by part of its name
-- /inv stack                 merge partial stacks now
-- /inv pack                  put items in their rules' packs now
-- /inv trade                 trade with the open vendor by its profile now
-- /inv gear                  the sets of gear; /inv gear save|wear|remove <name>
-- /inv suit                  build the best suits by SuitSet, SuitSpells and SuitFrom
-- /inv suit lock <words>     keep a logged piece in every suit; /inv suit unlock [<words>]
-- /inv suit wear [n]         put on the pieces of suit n (1: the best) this character holds
-- /inv set <setting> <value> a setting; /inv settings lists them
-- /inv tag <tag> <words>     tag the logged items holding the words; /inv untag takes it off
-- /inv tags                  the tags in use
-- /inv checklist [<tag>]     each character's "9 of 10" of the tag's set, and what is missing
-- /inv checklist save <tag>  keep the names the tag covers as its set
-- /inv checklist tag <tag>   tag what this character holds of the set; /inv checklist confirm
-- /inv sendlist [add|remove <name>]   the characters to send to, in order
-- /inv check <tag> <character>|next   what a send would do
-- /inv send <tag> <character>|next [rest]; /inv send stop

local L = require("log")
local I = require("info")
local T = require("tools")
local Suits = require("suits")
local K = require("look")
local M = require("match")
local B = require("browse")
local U = require("tagui")

-- Whether this host reads an item's look, draws its model and compares colors.
local MODELS = host.has("ui.model")

-- The settings: name -> default.
local DEFAULTS = {
	AutoScan = true,
	Models = true,
	Info = true,
	Appraise = true,
	AutoStack = false,
	AutoPack = false,
	PackRules = "",
	AutoTrade = false,
	SuitSet = "",
	SuitSpells = "",
	SuitFrom = "",
	AcceptFromMyCharacters = false,
	TagPacks = "",
}

local function settings()
	local s = store.character.inv_settings or {}
	for k, v in pairs(DEFAULTS) do
		if type(s[k]) ~= type(v) then
			s[k] = v
		end
	end
	return s
end

local function get(name)
	return settings()[name]
end

local function setting_name(name)
	local want = string.lower(tostring(name or ""))
	for k in pairs(DEFAULTS) do
		if string.lower(k) == want then
			return k
		end
	end
	return nil
end

local refresh
local auto_changed

-- Set a setting from a value or the text typed for it; answers the line to tell.
local function set(name, value)
	local n = setting_name(name)
	if n == nil then
		return "no setting " .. tostring(name)
	end
	local kind = type(DEFAULTS[n])
	if type(value) == "string" and kind == "boolean" then
		local v = string.lower(value)
		if v == "true" or v == "on" or v == "yes" or v == "1" then
			value = true
		elseif v == "false" or v == "off" or v == "no" or v == "0" then
			value = false
		end
	end
	if type(value) ~= kind then
		return n .. " takes a " .. kind
	end
	local s = settings()
	s[n] = value
	store.character.inv_settings = s
	if n == "AutoScan" then
		auto_changed(value)
	end
	if refresh then
		refresh()
	end
	if n == "AutoScan" then
		return "Auto scan: " .. (value and "On" or "Off")
	end
	return string.format("%s = %s", n, tostring(value))
end

-- A line for the player: what the plugin prints is told in the chat under its name.
local function say(fmt, ...)
	print(string.format(fmt, ...))
end

local function where_text(w)
	if w == "worn" then
		return "worn"
	elseif w == 1 or w == nil then
		return "main pack"
	end
	return "pack " .. tostring(w)
end

---------------------------------------------------------------------------------------------------
-- The window.

-- A node of `kind` with these children (those left out of a host without them are nil).
local function of(kind, props, ...)
	for i = 1, select("#", ...) do
		local child = select(i, ...)
		if child ~= nil then
			table.insert(props, child)
		end
	end
	return kind(props)
end

-- What only a host that reads looks has.
local function seeing(make)
	if MODELS then
		return make()
	end
	return nil
end

local ANY_LOOK, SHARES = "(no look)", "Shares a color"
local places = { "Anywhere" }
for _, p in ipairs(M.PLACES) do
	table.insert(places, p[2])
end

---------------------------------------------------------------------------------------------------
-- What the window shows. It is kept here, not only in the window, because the window is declared
-- afresh when the Colors controls come or go, and when a list is filled anew: a list keeps its
-- place by its id, and follows its end as rows are added, so a list to be read from the top is
-- given a new id.

local win
-- What each node shows: id -> properties.
local V = {}
-- Each node's id in the window as declared now: "results", or "results~2" once filled anew.
local present = {}
local generation = {}
-- A new declaration is waiting.
local stale = false

local function kept(id)
	local t = V[id]
	if t == nil then
		t = {}
		V[id] = t
	end
	return t
end

-- A node, whether or not the window holds it now.
local function at(id)
	return setmetatable({}, {
		__index = function(_, k)
			return kept(id)[k]
		end,
		__newindex = function(_, k, v)
			kept(id)[k] = v
			if not stale and present[id] ~= nil then
				win:get(present[id])[k] = v
			end
		end,
	})
end

-- A node of `kind` with what it shows now, `props` where it shows nothing yet.
local function node(kind, id, props)
	local t = kept(id)
	for k, v in pairs(props) do
		if t[k] == nil then
			t[k] = v
		end
	end
	local real = id .. (generation[id] and ("~" .. generation[id]) or "")
	present[id] = real
	local out = { id = real }
	for k, v in pairs(t) do
		out[k] = v
	end
	return kind(out)
end

-- The window's size as the player left it, in cells and lines, and what follows from it.
local USUAL_W, USUAL_H, LEAST_W, LEAST_H = 86, MODELS and 40 or 34, 64, 24
local size = { w = USUAL_W, h = USUAL_H }

-- A model's side: smaller as the window is shorter, larger as it is taller, never much of its
-- width.
local function model_side()
	local side = 80 + (size.h - 22) * 80 / (40 - 22)
	return math.floor(math.clamp(math.min(side, size.w * 7 * 0.36), 80, 320))
end

-- The characters a line of the details holds.
local function detail_width()
	local beside = MODELS and math.ceil(model_side() / 7) or 0
	return math.clamp(size.w - beside - 14, 24, 60)
end

-- About the most rows a list shows at the window's size.
local function in_sight(id)
	if string.sub(id, 1, 7) == "detail_" then
		return math.max(10, math.floor(size.h * 0.3))
	end
	return math.max(6, math.floor(size.h * 0.45))
end

local declare

-- Declare the window again, once, after what is being done now.
local function redeclare()
	if stale then
		return
	end
	stale = true
	task.spawn(function()
		task.sleep(0)
		declare()
	end)
end

-- A list's rows. It is read from the top again when `fresh` (another view), and when it grows
-- from few enough rows that all were in sight, which would else show its end.
local function set_rows(id, rows, fresh)
	local t = kept(id)
	local had = t.rows and #t.rows or 0
	if (fresh and had > 0) or (#rows > had and had <= in_sight(id)) then
		generation[id] = (generation[id] or 0) + 1
		t.rows = rows
		redeclare()
	else
		at(id).rows = rows
	end
end

-- The most rows, and bytes of them, a long list shows: a window holds 64 KiB of text all told.
local MOST_ROWS, MOST_BYTES = 500, 20000

-- As many of `rows` as a list may show.
local function fitting(rows)
	local out, bytes = {}, 0
	for i, row in ipairs(rows) do
		for _, cell in ipairs(row) do
			bytes = bytes + #tostring(cell)
		end
		if i > MOST_ROWS or bytes > MOST_BYTES then
			break
		end
		out[i] = row
	end
	return out
end

-- The chosen item's facts, a row each: about ten lines, six at the least usual, whatever it
-- holds.
local function details(slot)
	return node(ui.list, "detail_" .. slot, { height = 10, width = 24, grow = 1, rows = {},
		columns = { { title = "Detail", width = 9 }, { title = "" } } })
end

-- The chosen item's details, and beside them its model and the button that finds what goes
-- with it.
local function detail_row(slot)
	if not MODELS then
		return details(slot)
	end
	local side = model_side()
	local model = node(ui.model, "model_" .. slot, { text = "Choose an item" })
	model.width, model.height = side, side
	local button = node(ui.button, "match_" .. slot, { text = "Match colors", enabled = false,
		tooltip = "Find the armor and clothing that go with this one" })
	if slot == "find" then
		button = ui.row({ button, node(ui.canvas, "swatch", { width = 14, height = 14, draw = {} }) })
	end
	return ui.row({
		details(slot),
		ui.column({ model, button }),
	})
end

-- A line of status: one line when there is little to say, more as there is more (scrolled past
-- four).
local STATUS_WIDTH = 60
local function status_box(id)
	return node(ui.textbox, id, { value = "", height = 1, width = 40 })
end

local function status(id, first, rest)
	local text = first
	if rest ~= nil and rest ~= "" then
		text = text .. "\n" .. rest
	end
	local lines = 0
	for line in string.gmatch(text, "[^\n]+") do
		lines = lines + math.max(1, #I.wrap(line, STATUS_WIDTH))
	end
	at(id).value = text
	at(id).height = math.clamp(lines, 1, 4)
end

local function people_page()
	return of(ui.group, { title = "Browse" },
		ui.row({
			node(ui.list, "people", { rows = {}, height = 12, width = 22,
				columns = { { title = "Character", width = 12 }, { title = "Items", width = 5 } } }),
			node(ui.list, "things", { rows = {}, height = 12, width = 38, grow = 2,
				columns = { "Item", "Count", "Where" } }),
		}),
		ui.row({
			node(ui.choice, "show", { text = "Show", options = B.SHOW, value = B.SHOW[1] }),
			node(ui.choice, "sort", { text = "Sort", options = B.SORT, value = B.SORT[1] }),
			node(ui.input, "filter", { text = "Filter", value = "", placeholder = "words", width = 8, grow = 1 }),
		}),
		U.tag_row("browse"),
		status_box("browsestate"),
		detail_row("browse"))
end

local function find_page()
	local open = MODELS and kept("colors").value == true
	return of(ui.group, { title = "Find" },
		of(ui.row, {},
			node(ui.input, "find", { text = "Find", value = "", placeholder = "epic strength", width = 12, grow = 1 }),
			node(ui.button, "search", { text = "Search" }),
			seeing(function()
				return node(ui.toggle, "colors", { text = "Colors", value = false,
					tooltip = "Search by a saved look, and choose how colors are matched" })
			end)),
		open and ui.row({
			node(ui.choice, "look", { text = "Look", options = { ANY_LOOK }, value = ANY_LOOK }),
			node(ui.input, "within", { text = "Within", value = "5", width = 4 }),
			node(ui.choice, "how", { text = "Match", options = { "Same colors", SHARES }, value = "Same colors" }),
		}) or nil,
		open and ui.row({
			node(ui.choice, "place", { text = "Worn on", options = places, value = places[1] }),
			node(ui.input, "lookname", { text = "Name", value = "", placeholder = "GSA", width = 8, grow = 1 }),
			node(ui.button, "savelook", { text = "Save as look", enabled = false,
				tooltip = "Save the chosen item's colors in Tank under this name" }),
		}) or nil,
		status_box("found"),
		node(ui.list, "results", { columns = { "Item", "Count", "Character", "Where" }, rows = {},
			height = 12, width = 56, grow = 2 }),
		U.tag_row("find"),
		detail_row("find"))
end

local function characters_page()
	return of(ui.group, { title = "Characters" },
		node(ui.list, "chars", { columns = { "Character", "Items", "Level", "Last recorded" }, rows = {},
			height = 8, width = 56, grow = 1 }),
		seeing(function()
			return node(ui.list, "uncompared", { height = 3, width = 56, rows = {},
				columns = { "No colors recorded", "Items" } })
		end),
		ui.row({
			node(ui.button, "browsechar", { text = "Browse", tooltip = "Show this character's items" }),
			node(ui.button, "lognow", { text = "Log now", tooltip = "Record this character now" }),
			node(ui.button, "forget", { text = "Forget chosen" }),
			node(ui.button, "reread", { text = "Refresh" }),
		}))
end

local function tools_page()
	return of(ui.group, { title = "Tools" },
		node(ui.toggle, "Info", { text = "Say what an item is when you appraise it", value = true }),
		node(ui.toggle, "Appraise", { text = "Appraise your gear for the log", value = true }),
		node(ui.toggle, "AutoStack", { text = "Merge partial stacks as items come", value = false }),
		node(ui.toggle, "AutoPack", { text = "Put items in their packs as they come", value = false }),
		node(ui.input, "PackRules", { text = "Pack rules (words=pack, ...)", value = "", placeholder = "Scarab=2, Taper=2, Salvage=3" }),
		node(ui.toggle, "AutoTrade", { text = "Trade at a vendor by its profile when its wares show", value = false }),
		ui.row({
			node(ui.button, "stack", { text = "Stack now" }),
			node(ui.button, "pack", { text = "Pack now" }),
			node(ui.button, "trade", { text = "Trade now" }),
		}),
		node(ui.label, "toolstate", { text = "" }))
end

local function suits_page()
	return of(ui.group, { title = "Suits" },
		node(ui.input, "SuitSpells", { text = "Spells", value = "", placeholder = "Strength, Invulnerability, Heavy Weapon" }),
		ui.row({
			node(ui.input, "SuitSet", { text = "Set", value = "", placeholder = "Defender's", width = 10, grow = 1 }),
			node(ui.input, "SuitFrom", { text = "From", value = "", placeholder = "every character", width = 14, grow = 1 }),
		}),
		ui.row({
			node(ui.button, "build", { text = "Build" }),
			node(ui.button, "suitwear", { text = "Put on yours", tooltip = "Put on the pieces this character holds" }),
			node(ui.button, "lock", { text = "Lock chosen", tooltip = "Keep the chosen piece in every suit" }),
			node(ui.button, "unlockall", { text = "Unlock all" }),
		}),
		status_box("suitstate"),
		ui.row({
			node(ui.list, "suits", { columns = { { title = "Suit", width = 4 }, "What it holds" }, rows = {},
				height = 8, width = 22, grow = 1 }),
			node(ui.list, "suitpieces", { columns = { { title = "Where", width = 9 }, "Item",
				{ title = "Character", width = 9 } }, rows = {}, height = 8, width = 36, grow = 2 }),
		}),
		detail_row("suits"))
end

local function gear_page()
	return of(ui.group, { title = "Gear" },
		of(ui.row, {},
			node(ui.list, "gear", { columns = { { title = "Set", width = 9 }, "Items" }, rows = {},
				height = 8, width = 28, grow = 2 }),
			seeing(function()
				return node(ui.list, "gearpieces", { columns = { "Piece" }, rows = {}, height = 8, width = 28,
					grow = 1 })
			end)),
		seeing(function()
			return detail_row("gear")
		end),
		ui.row({
			node(ui.input, "gearname", { text = "Name", value = "", placeholder = "melee", width = 8, grow = 1 }),
			node(ui.button, "gearsave", { text = "Keep worn", tooltip = "Keep what you wear as a set of this name" }),
			node(ui.button, "gearwear", { text = "Put it on" }),
			node(ui.button, "gearremove", { text = "Remove" }),
		}))
end

-- The pages, by the number of each.
local BROWSE, FIND = 1, 2

U.start({
	of = of,
	node = node,
	at = at,
	set_rows = set_rows,
	status = status,
	get = get,
	set = set,
	say = say,
	set_name = I.set_name,
	refresh = function()
		refresh()
	end,
	shown = function(slot)
		return U.shown_rows[slot]()
	end,
	picked = function(slot)
		return U.chosen_row(slot)
	end,
})

declare = function()
	stale, present = false, {}
	win = ui.window({
		id = "main",
		title = "Inventory",
		width = USUAL_W,
		height = USUAL_H,
		min_width = LEAST_W,
		min_height = LEAST_H,
		resizable = true,
		auto_open = false,
		ui.row({
			node(ui.toggle, "AutoScan", { text = "Auto scan: On", value = true }),
			node(ui.button, "scan", { text = "Scan now" }),
		}),
		node(function(props)
			table.insert(props, people_page())
			table.insert(props, find_page())
			table.insert(props, characters_page())
			table.insert(props, tools_page())
			table.insert(props, suits_page())
			table.insert(props, gear_page())
		table.insert(props, U.tags_page())
		table.insert(props, U.send_page())
			return ui.tabs(props)
		end, "tabs", { selected = BROWSE }),
	})
end
declare()
win:close()

-- The item chosen on each page that shows one: { character, item } (the item as logged).
local chosen = {}
-- Which item each page's details are of.
local detailed = {}

-- The page's chosen item: its model beside the list, and the buttons that act on it.
local function choose(slot, found)
	chosen[slot] = found
	-- Without models the Gear page lists no pieces, and has no details.
	if MODELS or slot ~= "gear" then
		local item = found and found.item
		local which = item and (found.character .. "\n" .. tostring(item.id)) or ""
		set_rows("detail_" .. slot, item
			and U.detail_rows(item, I.rows(item, found.character, item.w ~= nil and where_text(item.w) or nil,
				detail_width())) or {},
			which ~= detailed[slot])
		detailed[slot] = which
	end
	if not MODELS then
		return
	end
	local model = at("model_" .. slot)
	local item = found and get("Models") and found.item or nil
	model.look = item and K.decode(item.lk) or nil
	-- A box with nothing to say would take no room.
	model.text = not get("Models") and "Models are off" or item == nil and "Choose an item"
		or item.lk == nil and "Scan this character to see its model" or ""
	at("match_" .. slot).enabled = found ~= nil
	if slot == "find" then
		at("savelook").enabled = found ~= nil and (K.dyes(found.item.lk) or "") ~= ""
		at("swatch").draw = found and found.color
			and { { op = "rect", x = 0, y = 0, w = 14, h = 14, color = "#" .. found.color, fill = true } } or {}
	end
end

---------------------------------------------------------------------------------------------------
-- The Browse page.

-- Whose items are shown (nil: the one being played), and the rows' entries.
local browse_who = nil
local browse_rows = {}
-- The characters the left list names, its first row Everyone (false).
local browse_people = {}
-- What the item list was last filled for: a change of it reads the list from the top.
local browse_view = nil
-- The item chosen, by character and id.
local browse_key = nil
-- Counts up as a newer list is wanted.
local browse_wanted = 0
-- How many rows the item list shows.
local browse_shown = 0

local function entry_key(e)
	return e.character .. "\n" .. tostring(e.item.id)
end

-- The characters as listed: the one being played, then by name.
local function by_playing(sums)
	local me = string.lower(game.player.name or "")
	table.sort(sums, function(a, b)
		local x, y = string.lower(a.name), string.lower(b.name)
		if (x == me) ~= (y == me) then
			return x == me
		end
		return x < y
	end)
	return sums
end

local function when(t)
	return t and os.date("%Y-%m-%d %H:%M", t) or "never"
end

-- Fill the Browse page (inside a task).
local function fill_browse(mine)
	local function old()
		return mine ~= browse_wanted
	end
	L.wait()
	if old() then
		return
	end
	local sums = by_playing(L.summaries())
	local me = game.player.name or ""
	local total, listed_names = 0, {}
	for _, c in ipairs(sums) do
		total = total + (c.items or 0)
		listed_names[c.name] = c
	end
	local who = browse_who
	-- A forgotten character gives way to the one being played.
	if who ~= nil and who ~= B.EVERYONE and listed_names[who] == nil then
		who, browse_who = nil, nil
	end
	if who == nil then
		who = me
		for _, c in ipairs(sums) do
			if string.lower(c.name) == string.lower(me) then
				who = c.name
			end
		end
	end
	local everyone = who == B.EVERYONE

	local people, people_rows = { false }, { { "Everyone", total } }
	local marked = everyone and 1 or nil
	for _, c in ipairs(sums) do
		table.insert(people, c.name)
		table.insert(people_rows, { c.name, c.items or 0 })
		if c.name == who then
			marked = #people
		end
	end
	browse_people = people

	local names = {}
	if everyone then
		for _, c in ipairs(sums) do
			table.insert(names, c.name)
		end
	elseif listed_names[who] ~= nil then
		names = { who }
	end
	local show, sort, filter = at("show").value, at("sort").value, at("filter").value or ""
	local items = #names > 0 and B.items(names, sort, old) or {}
	if items == nil or old() then
		return
	end
	local found = B.narrow(items, show, filter, I.set_name, old)
	if found == nil or old() then
		return
	end
	local rows = {}
	for i = 1, math.min(#found, MOST_ROWS) do
		local e = found[i]
		local r = e.item
		rows[i] = { U.label(r, "browse"), r.k or 1, where_text(r.w), everyone and e.character or nil }
	end
	rows = fitting(rows)

	-- Writing what is shown in a frame of its own, and the window declared once for all of it,
	-- is far cheaper than a write at a time (each is checked against the window's whole text).
	task.sleep(0)
	if old() then
		return
	end
	redeclare()
	set_rows("people", people_rows)
	at("people").selected = marked
	browse_shown = #rows
	local view = table.concat({ who, show, sort, filter }, "\n")
	local fresh = view ~= browse_view
	browse_view = view
	at("things").columns = everyone
		and { { title = "Item", min_width = 8 }, { title = "Count", width = 5 }, { title = "Where", width = 9 },
			{ title = "Character", width = 10 } }
		or { { title = "Item", min_width = 8 }, { title = "Count", width = 5 }, { title = "Where", width = 9 } }
	-- The item chosen stays chosen while it is listed at all.
	local selected, still = nil, nil
	for i, e in ipairs(found) do
		if entry_key(e) == browse_key then
			still = e
			selected = i <= #rows and i or nil
			break
		end
	end
	browse_rows = found
	at("things").selected = selected
	set_rows("things", rows, fresh)
	if still == nil then
		browse_key = nil
	end
	choose("browse", still and { character = still.character, item = still.item })

	local line
	if everyone then
		local oldest = nil
		for _, c in ipairs(sums) do
			if oldest == nil or (c.at or 0) < (oldest.at or 0) then
				oldest = c
			end
		end
		line = oldest == nil and "No character is recorded yet."
			or string.format("%d characters. Oldest list: %s, recorded %s.", #sums, oldest.name, when(oldest.at))
	elseif listed_names[who] == nil then
		line = who == "" and "No character is recorded yet." or (who .. " has not been recorded yet: Scan now.")
	else
		line = string.format("%s: recorded %s.", who, when(listed_names[who].at))
	end
	local more = ""
	if #found > #rows then
		more = string.format("Showing %d of %d: %d more are hidden. Type in Filter to narrow.", #rows, #found,
			#found - #rows)
	elseif #found < #items then
		more = string.format("%d of %d shown.", #found, #items)
	elseif #found == 0 and listed_names[who] ~= nil then
		more = "No items."
	end
	status("browsestate", line, more)
end

-- Filled whether the window is up or not: the host opens one that was open again on a reload,
-- and says nothing of it.
local function browse()
	browse_wanted = browse_wanted + 1
	task.spawn(fill_browse, browse_wanted)
end

local results = {}
-- How many of them the list shows, and a result's row, for a list of found words.
local find_shown, find_row = 0, nil
local chosen_char = nil
-- The characters the Characters page lists.
local listed = ""

-- What a list of `all` showing `shown` of them leaves unsaid.
local function hidden_text(all, shown)
	if all <= shown then
		return ""
	end
	return string.format("Showing %d of %d: %d more are hidden. Add words to narrow.", shown, all, all - shown)
end

local function show_results(text)
	L.wait()
	results = L.find(text, I.set_name)
	local rows = {}
	find_row = function(f)
		return { U.label(f.item, "find"), f.item.k or 1, f.character, where_text(f.item.w) }
	end
	for i = 1, math.min(#results, MOST_ROWS) do
		rows[i] = find_row(results[i])
	end
	rows = fitting(rows)
	find_shown = #rows
	at("results").columns = { "Item", "Count", "Character", "Where" }
	at("results").selected = nil
	set_rows("results", rows, true)
	status("found", string.format("%d found in %d characters' logs.", #results, #L.characters()),
		hidden_text(#results, #rows))
	choose("find", nil)
	return results
end

---------------------------------------------------------------------------------------------------
-- Looks and matching colors.

-- Tank's looks as last heard, and their names.
local looks_text, look_names = "", {}

-- Ask Tank for its looks again (inside a task).
local function hear_looks()
	looks_text = M.fetch()
	local names = M.names(looks_text)
	if table.concat(names, "\n") ~= table.concat(look_names, "\n") then
		look_names = names
		local options = { ANY_LOOK }
		local was, now = at("look").value, ANY_LOOK
		for _, n in ipairs(names) do
			table.insert(options, n)
			if n == was then
				now = n
			end
		end
		at("look").options = options
		at("look").value = now
	end
end

local function typed_within()
	return math.max(0, tonumber(at("within").value) or M.WITHIN)
end

local function chosen_place()
	local name = at("place").value
	for _, p in ipairs(M.PLACES) do
		if p[2] == name then
			return p[1]
		end
	end
	return nil
end

-- Put the matches of a colour search in the window; answers the line to say of them.
local function show_matches(found, skipped, what, within, shares)
	results = found
	local rows = {}
	for i = 1, math.min(#results, MOST_ROWS) do
		local f = results[i]
		local row = { U.label(f.item, "find"), f.character, Suits.place_names(f.item.loc or 0),
			string.format("%.1f", f.distance) }
		if shares then
			table.insert(row, f.color and ("#" .. f.color) or "")
		end
		rows[i] = row
	end
	rows = fitting(rows)
	find_shown, find_row = #rows, nil
	local columns = { "Item", "Character", "Worn on", "Distance" }
	if shares then
		table.insert(columns, "Shared")
	end
	at("results").columns = columns
	at("results").selected = nil
	set_rows("results", rows, true)
	local line = string.format("%d match %s within %g.", #found, what, within)
	local missed = M.skipped_text(skipped)
	local hidden = hidden_text(#found, #rows)
	status("found", line, hidden == "" and missed or (missed == "" and hidden or (hidden .. "\n" .. missed)))
	if MODELS then
		-- Every character with items not compared, on the Characters page.
		local all = {}
		for _, s in ipairs(skipped) do
			table.insert(all, { s.name, s.count })
		end
		set_rows("uncompared", all)
	end
	choose("find", nil)
	if missed ~= "" then
		line = line .. " " .. missed
	end
	return line
end

local function say_matches(line, found)
	say("%s", line)
	for i, f in ipairs(found) do
		if i > 20 then
			say("... and %d more", #found - 20)
			break
		end
		say("%.1f  %s (%s, %s)", f.distance, f.item.n, f.character, where_text(f.item.w))
	end
end

-- The items matching the look `name` (inside a task); answers the line to say, and the items.
local function search_look(name, within, words)
	L.wait()
	hear_looks()
	local found, skipped, saved = M.by_look(looks_text, name, { within = within, words = words, set_name = I.set_name })
	if found == nil then
		local line = #look_names == 0 and "No looks are saved. Select a dyed item: /tank look save <name>."
			or string.format("No look is saved as %s. Saved: %s.", name, table.concat(look_names, ", "))
		status("found", line)
		return line, {}
	end
	return show_matches(found, skipped, saved, within, false), found
end

-- What goes with `item` (as logged, of `character`; inside a task); answers the line, and the items.
local function search_item(character, item, opt)
	L.wait()
	local like = K.decode(item.lk)
	local why = nil
	if like == nil then
		why = string.format("%s has no colors recorded: Scan now on %s.", item.n, character)
	elseif K.dyes(item.lk) == "" then
		why = string.format("%s has no dyed areas: there is nothing to match.", item.n)
	end
	if why ~= nil then
		status("found", why)
		return why, {}
	end
	opt.except = { character = character, id = item.id }
	opt.set_name = I.set_name
	local found, skipped = M.by_item(like, opt.how, opt)
	return show_matches(found, skipped, item.n, opt.within, opt.how == "shares"), found
end

-- The Match colors button: by the choices on the Find page.
local function match_button(slot)
	local f = chosen[slot]
	if f == nil then
		return
	end
	local opt = { within = typed_within(), words = at("find").value, place = chosen_place(),
		how = at("how").value == SHARES and "shares" or "same" }
	at("tabs").selected = FIND
	status("found", "Matching...")
	task.spawn(function()
		search_item(f.character, f.item, opt)
	end)
end

-- Save the chosen item's colors as a look, by Tank (which keeps them), while the click still
-- counts as the player's.
local function save_look()
	local f = chosen.find
	local name = string.match(at("lookname").value or "", "^%s*(.-)%s*$")
	local look = f and K.decode(f.item.lk)
	if look == nil or name == "" then
		status("found", "Choose an item and type a name for the look.")
		return
	end
	look.name = f.item.n
	local asked = services.call(M.tank(), "save_look", { name = name, look = look })
	task.spawn(function()
		local ok, got = pawait(asked)
		status("found", ok and tostring(got) or "Tank could not save the look: is it loaded?")
		hear_looks()
	end)
end

-- The rows the Browse and Find lists show, and the one chosen there, for tagging.
U.shown_rows = {
	browse = function()
		return { table.unpack(browse_rows, 1, browse_shown) }
	end,
	find = function()
		return { table.unpack(results, 1, find_shown) }
	end,
}
U.chosen_row = function(slot)
	return chosen[slot]
end

-- The Find list's rows drawn again, as their tags or ticks changed.
local function redraw_results()
	if find_row == nil or find_shown == 0 then
		return
	end
	local rows = {}
	for i = 1, find_shown do
		rows[i] = find_row(results[i])
	end
	set_rows("results", rows)
end

refresh = function()
	local s = settings()
	for _, k in ipairs({ "Info", "Appraise", "AutoStack", "AutoPack", "PackRules", "AutoTrade", "SuitSet", "SuitSpells", "SuitFrom", "AcceptFromMyCharacters" }) do
		at(k).value = s[k]
	end
	at("AutoScan").value = s.AutoScan
	at("AutoScan").text = "Auto scan: " .. (s.AutoScan and "On" or "Off")
	local rows, names = {}, {}
	for _, c in ipairs(L.summaries()) do
		table.insert(names, c.name)
		table.insert(rows, { c.name, c.items or 0, c.level or "", c.at and os.date("%Y-%m-%d %H:%M", c.at) or "" })
	end
	set_rows("chars", rows)
	-- Rows that moved leave nothing chosen.
	names = table.concat(names, "\n")
	if names ~= listed then
		listed, chosen_char = names, nil
		at("chars").selected = nil
	end
	local gear = {}
	for _, name in ipairs(T.set_names()) do
		local names = {}
		for _, it in ipairs(T.set_items(name)) do
			table.insert(names, it.name)
		end
		table.insert(gear, { name, table.concat(names, ", ") })
	end
	set_rows("gear", gear)
	U.refresh()
	redraw_results()
	if chosen.find then
		choose("find", chosen.find)
	end
	if MODELS then
		-- Turned off or on, the chosen items show their models or not.
		for _, slot in ipairs({ "find", "suits", "gear" }) do
			choose(slot, chosen[slot])
		end
	end
	browse()
end

-- The set chosen on the Gear page: its pieces listed.
local gear_set = {}
local function show_gear(name)
	if not MODELS then
		return
	end
	gear_set = T.set_items(name)
	local rows = {}
	for _, it in ipairs(gear_set) do
		table.insert(rows, { it.name })
	end
	at("gearpieces").selected = nil
	set_rows("gearpieces", rows, true)
	choose("gear", nil)
end

-- One of its pieces: as the character holds it now, or else as it was last logged.
local function choose_piece(n)
	local it = gear_set[n]
	if it == nil then
		return choose("gear", nil)
	end
	local me = game.player.name
	local line = K.encode(items.model(it.id))
	-- Shown at once by its name and shape, and then with what was logged of it.
	choose("gear", { character = me, item = { id = it.id, n = it.name, lk = line } })
	task.spawn(function()
		local rec = L.record(me)
		local now = chosen.gear
		if now == nil or now.item.id ~= it.id then
			return
		end
		for _, r in ipairs(rec and rec.items or {}) do
			if r.id == it.id then
				local item = {}
				for k, v in pairs(r) do
					item[k] = v
				end
				item.lk = line or r.lk
				return choose("gear", { character = me, item = item })
			end
		end
	end)
end

---------------------------------------------------------------------------------------------------
-- Suits.

-- The suits found last, best first; the one chosen in the window; its piece chosen.
local suits, chosen_suit, chosen_piece = {}, nil, nil
-- The set the suits were built for, by name.
local suits_set = nil

-- The pieces locked into every suit, by key ("<character>:<item id>").
local function locks()
	return store.character.inv_suit_locks or {}
end

local function show_suit(n)
	chosen_suit = n
	chosen_piece = nil
	choose("suits", nil)
	local suit = suits[n]
	local rows = {}
	for _, p in ipairs(suit and suit.pieces or {}) do
		local c = p.candidate
		table.insert(rows, { Suits.place_names(p.place), c.item.n .. (locks()[c.key] and " (locked)" or ""), c.owner })
	end
	at("suitpieces").selected = nil
	set_rows("suitpieces", rows, true)
end

-- Build the best suits by the settings (inside a task); answers the lines to say.
local function build()
	L.wait()
	local records = {}
	for _, name in ipairs(L.characters()) do
		table.insert(records, L.record(name))
		task.sleep(0)
	end
	local from = nil
	if get("SuitFrom") ~= "" then
		from = {}
		for part in string.gmatch(get("SuitFrom"), "[^,]+") do
			from[string.lower(string.match(part, "^%s*(.-)%s*$"))] = true
		end
	end
	local set = Suits.wanted_set(get("SuitSet"), I.SETS)
	local opt = { me = game.player.name, level = game.player_int(25), from = from,
		spells = Suits.wanted_spells(get("SuitSpells")), set = set }
	local cands = Suits.candidates(records, opt)
	local found, tried, stopped, refused = Suits.search(cands, opt, locks())
	suits = found
	local rows = {}
	local set_name = set and I.set_name(set) or nil
	for i, suit in ipairs(suits) do
		table.insert(rows, { i, Suits.summary(suit, set_name) })
	end
	suits_set = set_name
	at("suits").selected = #suits > 0 and 1 or nil
	set_rows("suits", rows, true)
	show_suit(#suits > 0 and 1 or nil)
	local lines = { string.format("%d pieces from %d characters; %d suits tried%s", #cands, #records, tried,
		stopped and " (the limit; the best found so far)" or "") }
	for _, c in ipairs(refused) do
		table.insert(lines, string.format("the locked %s (%s) does not fit with the other locked pieces", c.item.n, c.owner))
	end
	local best = suits[1]
	if best ~= nil then
		table.insert(lines, "best: " .. Suits.summary(best, set_name))
		for _, p in ipairs(best.pieces) do
			table.insert(lines, string.format("  %s: %s (%s)", Suits.place_names(p.place), p.candidate.item.n, p.candidate.owner))
		end
	end
	status("suitstate", lines[1])
	return lines
end

-- Lock the first logged piece holding `words` (inside a task); answers the line to say.
local function lock(words)
	L.wait()
	local found = L.find(words, I.set_name)
	for _, f in ipairs(found) do
		if (f.item.loc or 0) ~= 0 then
			local all = locks()
			all[f.character .. ":" .. tostring(f.item.id)] = true
			store.character.inv_suit_locks = all
			return string.format("locked %s (%s) into every suit", f.item.n, f.character)
		end
	end
	return "no logged piece of gear holds " .. tostring(words)
end

local function unlock(words)
	if words == nil or words == "" then
		store.character.inv_suit_locks = {}
		return "no piece locked"
	end
	L.wait()
	local all, n = locks(), 0
	for _, f in ipairs(L.find(words, I.set_name)) do
		local key = f.character .. ":" .. tostring(f.item.id)
		if all[key] then
			all[key] = nil
			n = n + 1
		end
	end
	store.character.inv_suit_locks = all
	return string.format("unlocked %d", n)
end

-- Put on the pieces of suit `n` this character holds (inside a task); answers the line to say.
local function wear_suit(n)
	local suit = suits[n or 1]
	if suit == nil then
		return "no suit built (/inv suit)"
	end
	local me = string.lower(game.player.name or "")
	local held, worn, others = {}, 0, {}
	for _, it in ipairs(game.inventory.items()) do
		held[it.id] = it
	end
	for _, p in ipairs(suit.pieces) do
		local c = p.candidate
		local it = string.lower(c.owner) == me and held[c.item.id] or nil
		if it == nil then
			table.insert(others, string.format("%s (%s)", c.item.n, c.owner))
		elseif it.wielder ~= game.player.id then
			local ok = pawait(items.wield(it.id))
			if ok then
				worn = worn + 1
			end
		end
	end
	local line = string.format("suit %d: %d put on", n or 1, worn)
	if #others > 0 then
		line = line .. "; held by others: " .. table.concat(others, ", ")
	end
	return line
end

---------------------------------------------------------------------------------------------------
-- The work: the log, appraisals, stacking and packing, trading. One task does it, a step every
-- quarter second (appraisals four a second, under the host's five).

-- The log is taken again five seconds after the first change since it was last taken; while gear
-- is being appraised, when the last piece is done, or at most once a minute.
local LOG_AFTER, BATCH_EVERY = 5, 60
-- Whether this character scans by itself (false until it is in the world).
local auto = false
local dirty, dirty_at = false, -100
-- A record to take before anything else; a scan the player asked for, waiting or under way.
local record_now, asked = false, false
-- Counts up to drop a scan under way.
local scan = 0
-- When the appraisals under way began or were last recorded, and each item's tries.
local batch_at, tries = nil, {}
-- The first entry to the world records without waiting.
local first_entry = true
local stack_wanted, pack_wanted, trade_wanted = false, false, false
-- What stacking and packing leave this pass: a name or an item that failed three times.
local failures, skip_names, skip_items = {}, {}, {}

local function drop_scan()
	scan = scan + 1
	dirty, record_now, asked, batch_at = false, false, false, nil
end

local function mark()
	if auto and not dirty then
		dirty, dirty_at = true, os.clock()
	end
end

local function changed()
	mark()
	stack_wanted = stack_wanted or get("AutoStack")
	pack_wanted = pack_wanted or get("AutoPack")
end

auto_changed = function(on_now)
	if not on_now then
		auto = false
		drop_scan()
	elseif not auto then
		auto, tries = true, {}
		dirty, dirty_at, record_now = true, -100, true
	end
end

-- Scan now, whether automatic scanning is on or off.
local function scan_now()
	asked, tries = true, {}
end

-- Take this character's list and write it (inside the work task). `forced`: the player asked.
local function record(forced)
	local at = scan
	local function cancelled()
		return at ~= scan
	end
	dirty = false
	local rec = L.take(cancelled)
	if rec == nil then
		return
	end
	local outcome = L.save(rec, forced, cancelled)
	U.seen_stacks(rec.stacking)
	if outcome == "written" then
		print(string.format("logged %s: %d items", rec.name, #rec.items))
		refresh()
	elseif outcome == "failed" then
		refresh()
	end
end

-- Appraise the next piece of gear, or record once there is none (inside the work task).
local function scan_step()
	if not (auto or asked) then
		return
	end
	if record_now then
		record_now = false
		record(false)
		return
	end
	local at = scan
	local it = get("Appraise") and L.next_unappraised(tries) or nil
	if at ~= scan then
		return
	end
	if it ~= nil then
		batch_at = batch_at or os.clock()
		if auto and dirty and os.clock() - batch_at >= BATCH_EVERY then
			batch_at = os.clock()
			record(false)
			return
		end
		tries[it.id] = (tries[it.id] or 0) + 1
		pawait(act.appraise(it.id))
		if at == scan then
			mark()
		end
		return
	end
	batch_at = nil
	if asked then
		asked = false
		record(true)
	elseif dirty and os.clock() - dirty_at >= LOG_AFTER then
		record(false)
	end
end

-- A stacking or packing step's outcome: three failures of one name or item leave it this pass.
local function failed(skip, what, ok)
	if ok or what == nil then
		return
	end
	failures[what] = (failures[what] or 0) + 1
	if failures[what] >= 3 then
		skip[what] = true
	end
end

local function step()
	if game.player.id == nil then
		return
	end
	if trade_wanted then
		trade_wanted = false
		local line = T.trade()
		if line ~= nil then
			say("%s", line)
		end
		return
	end
	if U.step() then
		return
	end
	if stack_wanted then
		local line, name, ok = T.stack_step(skip_names)
		if line ~= nil then
			print(line)
			failed(skip_names, name, ok)
			return
		end
		stack_wanted, skip_names = false, {}
	end
	if pack_wanted then
		local line, id, ok = T.pack_step(T.pack_rules(get("PackRules")), U.pack_skips(skip_items))
		if line ~= nil then
			print(line)
			failed(skip_items, id, ok)
			return
		end
		pack_wanted, skip_items = false, {}
	end
	scan_step()
end

task.spawn(function()
	local function where(e)
		return debug ~= nil and debug.traceback(tostring(e), 2) or tostring(e)
	end
	while true do
		local ok, err = xpcall(step, where)
		if not ok then
			print("error: " .. tostring(err))
		end
		task.sleep(250)
	end
end)

---------------------------------------------------------------------------------------------------
-- Events.

-- Read every character's log again, then show it (inside a task).
local function reread()
	L.sync()
	refresh()
end

-- The size the player left the window at, which the host gives it again.
local function sized(w, h)
	if type(w) ~= "number" or type(h) ~= "number" or (w == size.w and h == size.h) then
		return
	end
	size.w, size.h = w, h
	redeclare()
	for slot, found in pairs(chosen) do
		choose(slot, found)
	end
end

on("ui.resized", function(e)
	if e.window == "main" then
		store.character.inv_window = { w = e.width, h = e.height }
		sized(e.width, e.height)
	end
end)

on("context.begin", function()
	local was = store.character.inv_window or {}
	sized(was.w or USUAL_W, was.h or USUAL_H)
	browse_who, browse_key = nil, nil
	drop_scan()
	tries = {}
	local none = L.enter()
	U.enter()
	auto = get("AutoScan")
	changed()
	if first_entry then
		first_entry, dirty_at = false, -100
	end
	record_now = auto and none
	refresh()
	task.spawn(function()
		L.sync()
		-- With scanning off, nothing is written.
		if auto then
			L.migrate()
		end
		refresh()
	end)
end)

on("context.end", function()
	auto = false
	drop_scan()
end)

-- While the window is up, Tank's looks are heard again every so often, so a look saved in Tank,
-- here or on another client, is in the list without a reload.
local showing = false

local function opened()
	showing = true
	if MODELS then
		task.spawn(hear_looks)
	end
end

if MODELS then
	task.every(5000, function()
		if showing then
			hear_looks()
		end
	end)
end

on("ui.opened", function(e)
	if e.window == "main" then
		opened()
		task.spawn(reread)
	end
end)

on("ui.closed", function(e)
	if e.window == "main" then
		showing = false
	end
end)

on("peers.message", function(e)
	local d = e.data
	if e.channel ~= "inventory" or type(d) ~= "table" then
		return
	end
	task.spawn(function()
		if L.changed(d.world, d.character) then
			refresh()
		end
	end)
end)

for _, name in ipairs({ "inventory.item_added", "inventory.item_removed", "inventory.item_moved" }) do
	on(name, function(e)
		changed()
		if name == "inventory.item_added" then
			U.item_added(e.id)
		end
		-- With scanning off no list is written to refresh by.
		if not auto then
			U.refresh()
		end
	end)
end

-- The changes to an item that its record shows.
local LOGGED = { name = true, stack = true, value = true, burden = true, appraisal = true, icon = true }

on("world.object_changed", function(e)
	if not auto then
		return
	end
	local logged = false
	for _, k in ipairs(e.changed or {}) do
		logged = logged or LOGGED[k] == true
	end
	if not logged then
		return
	end
	local o = game.world:get(e.id)
	if o ~= nil and (o.container ~= nil or o.wielder == game.player.id) then
		for _, it in ipairs(game.inventory.items()) do
			if it.id == e.id then
				mark()
				return
			end
		end
	end
end)

on("items.appraised", function(e)
	if not get("Info") then
		return
	end
	local sel = game.selection()
	if sel == nil or sel.id ~= e.id then
		return
	end
	local o = game.world:get(e.id)
	if o ~= nil and L.GEAR[o.class] then
		chat.print("[Inventory] " .. I.describe(L.entry(o, nil)))
	end
end)

on("commerce.vendor_opened", function()
	if get("AutoTrade") then
		trade_wanted = true
	end
end)

-- A node's id as the plugin knows it, without the number of the list's filling.
local function plain(id)
	return (string.match(id or "", "^[^~]*"))
end

on("ui.changed", function(e)
	if e.window ~= "main" then
		return
	end
	local id = plain(e.id)
	kept(id).value = e.value
	if U.changed(id, e.value) then
		return
	elseif id == "colors" then
		redeclare()
	elseif id == "show" or id == "sort" or id == "filter" then
		browse()
	elseif setting_name(id) ~= nil then
		print(set(id, e.value))
		if id == "AutoStack" and e.value then
			stack_wanted = true
		elseif id == "AutoPack" and e.value then
			pack_wanted = true
		end
	end
end)

on("ui.selected", function(e)
	if e.window ~= "main" or e.rows == nil then
		return
	end
	local id, row = plain(e.id), e.rows[1]
	kept(id).selected = row
	if U.selected(id, row) then
		return
	elseif id == "results" then
		choose("find", results[row])
		if U.row_chosen("find", results[row]) then
			redraw_results()
		end
	elseif id == "things" then
		local found = browse_rows[row]
		browse_key = found and entry_key(found) or nil
		choose("browse", found and { character = found.character, item = found.item })
		if U.row_chosen("browse", found) then
			browse()
		end
	elseif id == "people" then
		local name = browse_people[row]
		if name ~= nil then
			browse_who = name or B.EVERYONE
			browse_key = nil
			choose("browse", nil)
			browse()
		end
	elseif id == "gearpieces" then
		choose_piece(row)
	elseif id == "chars" then
		chosen_char = L.characters()[row]
	elseif id == "gear" then
		local name = T.set_names()[row]
		if name then
			at("gearname").value = name
			show_gear(name)
		end
	elseif id == "suits" then
		show_suit(row)
		local suit = suits[row]
		if suit ~= nil then
			status("suitstate", Suits.summary(suit, suits_set))
		end
	elseif id == "suitpieces" then
		chosen_piece = row
		local suit = chosen_suit and suits[chosen_suit]
		local p = suit and suit.pieces[chosen_piece]
		choose("suits", p and { character = p.candidate.owner, item = p.candidate.item })
	end
end)

on("ui.clicked", function(e)
	if e.window ~= "main" then
		return
	end
	if U.clicked(plain(e.id)) then
		return
	elseif e.id == "search" then
		local text = at("find").value or ""
		-- A look searches only while its choice shows.
		local look = MODELS and at("colors").value and at("look").value or ANY_LOOK
		if look ~= ANY_LOOK then
			local within = typed_within()
			status("found", "Matching...")
			task.spawn(function()
				search_look(look, within, text)
			end)
		else
			task.spawn(function()
				show_results(text)
			end)
		end
	elseif e.id == "match_browse" then
		match_button("browse")
	elseif e.id == "browsechar" and chosen_char ~= nil then
		browse_who, browse_key = chosen_char, nil
		choose("browse", nil)
		at("tabs").selected = BROWSE
		browse()
	elseif e.id == "match_find" then
		match_button("find")
	elseif e.id == "match_suits" then
		match_button("suits")
	elseif e.id == "match_gear" then
		match_button("gear")
	elseif e.id == "savelook" then
		save_look()
	elseif e.id == "lognow" or e.id == "scan" then
		scan_now()
	elseif e.id == "reread" then
		task.spawn(reread)
	elseif e.id == "forget" and chosen_char ~= nil then
		L.forget(chosen_char)
		chosen_char = nil
		refresh()
	elseif e.id == "stack" then
		stack_wanted = true
	elseif e.id == "pack" then
		pack_wanted = true
	elseif e.id == "trade" then
		trade_wanted = true
	elseif e.id == "gearsave" then
		say("%s", T.save_set(at("gearname").value))
		refresh()
	elseif e.id == "gearwear" then
		local name = at("gearname").value
		task.spawn(function()
			say("%s", T.wear_set(name))
		end)
	elseif e.id == "gearremove" then
		say("%s", T.remove_set(at("gearname").value))
		refresh()
	elseif e.id == "build" then
		status("suitstate", "Building...")
		task.spawn(function()
			build()
		end)
	elseif e.id == "suitwear" then
		local n = chosen_suit
		task.spawn(function()
			say("%s", wear_suit(n))
		end)
	elseif e.id == "lock" then
		local suit = chosen_suit and suits[chosen_suit]
		local p = suit and chosen_piece and suit.pieces[chosen_piece]
		if p ~= nil then
			local all = locks()
			all[p.candidate.key] = true
			store.character.inv_suit_locks = all
			say("locked %s (%s) into every suit", p.candidate.item.n, p.candidate.owner)
			show_suit(chosen_suit)
		end
	elseif e.id == "unlockall" then
		say("%s", unlock(nil))
		show_suit(chosen_suit)
	end
end)

---------------------------------------------------------------------------------------------------
-- The command.

local function rest(args)
	return string.match(args or "", "^%s*%S+%s+(.-)%s*$")
end

-- "<words> within <n>": the words, and the number (the default when none is said).
local function within_of(text)
	local before, n = string.match(" " .. (text or ""), "^(.-)%s+[Ww]ithin%s+([%d%.]+)%s*$")
	if before == nil then
		return text or "", M.WITHIN
	end
	return string.match(before, "^%s*(.-)$"), tonumber(n) or M.WITHIN
end

-- /inv browse <name> (inside a task).
local function browse_to(name)
	L.wait()
	local want = string.lower(name)
	local who = want == "everyone" and B.EVERYONE or nil
	for _, n in ipairs(L.characters()) do
		if string.lower(n) == want then
			who = n
		end
	end
	if who == nil then
		return say("no log of %s", name)
	end
	browse_who, browse_key = who, nil
	choose("browse", nil)
	browse()
end

local function look_command(args)
	if not MODELS then
		return say("this client cannot compare colors")
	end
	local name, within = within_of(rest(args))
	task.spawn(function()
		if name == "" then
			hear_looks()
			say("%s", #look_names == 0 and "No looks are saved. Select a dyed item: /tank look save <name>."
				or "Looks: " .. table.concat(look_names, ", "))
		else
			say_matches(search_look(name, within, ""))
		end
	end)
end

local function match_command(args)
	if not MODELS then
		return say("this client cannot compare colors")
	end
	local extra, within = within_of(rest(args))
	local o = game.selection()
	if extra ~= "" then
		return say("/inv match [within <n>]")
	elseif o == nil then
		return say("select the item first")
	end
	local item = { id = o.id, n = o.name or "the item", lk = K.encode(items.model(o.id)) }
	task.spawn(function()
		say_matches(search_item(game.player.name, item, { within = within, how = "same" }))
	end)
end

local USAGE = "/inv [browse [<character>|everyone] | look [<name> [within <n>]] | match [within <n>] | find <words> | scan | log | auto [on|off] | refresh | chars | forget <character> | info <item> | stack | pack | trade | gear [save|wear|remove <name>] | suit [lock|unlock <words> | wear [n]] | set <setting> <value> | settings | " .. U.USAGE .. "]"

commands.add("inv", USAGE, function(args, words)
	local w = string.lower(words[1] or "")
	if U.command(w, words) then
		return
	elseif w == "" or w == "browse" then
		at("tabs").selected = BROWSE
		refresh()
		win:show()
		opened()
		if w == "browse" then
			local name = rest(args)
			if name ~= nil then
				task.spawn(function()
					browse_to(name)
				end)
			end
			return
		end
		task.spawn(function()
			reread()
			L.wait()
			say("%d characters logged", #L.characters())
		end)
	elseif w == "look" then
		look_command(args)
	elseif w == "match" then
		match_command(args)
	elseif w == "find" and words[2] ~= nil then
		local text = rest(args)
		task.spawn(function()
			local found = show_results(text)
			say("%d found", #found)
			for i, f in ipairs(found) do
				if i > 20 then
					say("... and %d more", #found - 20)
					break
				end
				say("%s: %s%s (%s)", f.character, f.item.n, (f.item.k or 1) > 1 and (" x" .. f.item.k) or "", where_text(f.item.w))
			end
		end)
	elseif w == "log" or w == "scan" then
		scan_now()
		say("logging this character")
	elseif w == "auto" then
		local v = words[2]
		if v == nil then
			v = not get("AutoScan")
		end
		say("%s", set("AutoScan", v))
	elseif w == "refresh" then
		task.spawn(function()
			reread()
			L.wait()
			say("%d characters logged", #L.characters())
		end)
	elseif w == "chars" then
		local function list()
			for _, c in ipairs(L.summaries()) do
				say("%s: %d items%s", c.name, c.items or 0, c.level and (", level " .. c.level) or "")
			end
		end
		if L.loading() then
			task.spawn(function()
				L.wait()
				list()
			end)
		else
			list()
		end
	elseif w == "forget" and words[2] ~= nil then
		local name = rest(args)
		say(L.forget(name) and ("forgot " .. name) or ("no log of " .. name))
		refresh()
	elseif w == "info" and words[2] ~= nil then
		local text = rest(args)
		task.spawn(function()
			local found = L.find(text, I.set_name)
			for i, f in ipairs(found) do
				if i > 5 then
					break
				end
				say("%s: %s", f.character, I.describe(f.item))
			end
			if #found == 0 then
				say("no logged item holds %s", text)
			end
		end)
	elseif w == "stack" then
		stack_wanted = true
	elseif w == "pack" then
		pack_wanted = true
	elseif w == "trade" then
		trade_wanted = true
	elseif w == "gear" then
		local verb, name = string.lower(words[2] or ""), table.concat(words, " ", 3)
		if verb == "save" then
			say("%s", T.save_set(name))
		elseif verb == "wear" then
			task.spawn(function()
				say("%s", T.wear_set(name))
			end)
		elseif verb == "remove" then
			say("%s", T.remove_set(name))
		else
			for _, n in ipairs(T.set_names()) do
				local names = {}
				for _, it in ipairs(T.set_items(n)) do
					table.insert(names, it.name)
				end
				say("gear %s: %s", n, table.concat(names, ", "))
			end
		end
		refresh()
	elseif w == "suit" then
		local verb = string.lower(words[2] or "")
		local what = table.concat(words, " ", 3)
		task.spawn(function()
			if verb == "lock" then
				say("%s", lock(what))
			elseif verb == "unlock" then
				say("%s", unlock(what))
			elseif verb == "wear" then
				say("%s", wear_suit(tonumber(words[3]) or 1))
			else
				for _, l in ipairs(build()) do
					say("%s", l)
				end
			end
		end)
	elseif w == "set" and words[3] ~= nil then
		say("%s", set(words[2], table.concat(words, " ", 3)))
	elseif w == "settings" then
		local names = {}
		for k in pairs(DEFAULTS) do
			table.insert(names, k)
		end
		table.sort(names)
		for _, k in ipairs(names) do
			say("%s = %s", k, tostring(get(k)))
		end
	else
		say("%s", USAGE)
	end
end)
