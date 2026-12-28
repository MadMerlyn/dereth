-- Looks: the colours of dyed armor, saved under a name from a piece that has them, for a loot
-- profile's `looks like "name"`. The host reads the colours and does the comparing; here are the
-- file, the /tank look commands and the Looks page.

local lootlib = require("dereth.loot")

local L = {}

-- Beside the loot profiles in the data folder, so every character shares it. Its own ending keeps
-- it out of the list of loot profiles.
L.PATH = "profiles/saved.looks"

function L.text()
	return files.data(L.PATH) or ""
end

-- A profile given the looks as they are now; answers the names it uses that are not saved.
function L.apply(profile)
	local ok, unknown = pcall(profile.set_looks, profile, L.text())
	return ok and unknown or {}
end

-- The most of the file one part holds: under a service answer's 64 KiB once written as JSON.
local PART = 24000

-- The part of the file from byte `from` (0 the start), ending with a whole line:
-- { text, size, next }.
function L.part(from)
	local text = L.text()
	from = math.max(0, math.floor(tonumber(from) or 0))
	local part = string.sub(text, from + 1, from + PART)
	if from + #part < #text then
		part = string.match(part, "^(.*\n)") or part
	end
	local after = from + #part
	return { text = part, size = #text, next = after < #text and after or nil }
end

local function write(E, text)
	files.save_data(L.PATH, text)
	if E.profile ~= nil then L.apply(E.profile) end
end

-- The item's dyed areas as lines: the area's number (as a VTank palette entry is numbered), its
-- colour, and the palette's number and entries.
function L.describe(o)
	local areas = items.look(o.id)
	if areas == nil then
		return { string.format("%s has no dyed areas.", tostring(o.name)) }
	end
	local out = { string.format("%s:", tostring(o.name)) }
	for i, a in ipairs(areas) do
		table.insert(out, string.format("  area %d: %s, palette %08X, entries %d to %d", i - 1,
			a.color and ("#" .. a.color) or "colour not read", a.palette, a.offset, a.offset + a.count - 1))
	end
	return out
end

function L.save(E, name, o)
	local text = lootlib.save_look(L.text(), name, o)
	if text == nil then
		return string.format("%s has no dyed areas: nothing to save.", tostring(o.name))
	end
	write(E, text)
	return string.format("Saved the look of %s as %s.", tostring(o.name), name)
end

function L.remove(E, name)
	local text = lootlib.remove_look(L.text(), name)
	if text == nil then
		return "No look is saved as " .. name .. "."
	end
	write(E, text)
	return "Removed the look " .. name .. "."
end

function L.test(name, o)
	local got = lootlib.test_look(L.text(), name, o)
	if got == nil then
		return string.format("%s can't be compared with %s: no such look, or no dyed areas.", tostring(o.name), name)
	end
	return string.format("%s is %.1f from %s (compared by %s): the default rule, within %g, %s it.",
		tostring(o.name), got.distance, name, got.by, got.within, got.takes and "takes" or "leaves")
end

-- A line for each look saved.
function L.list()
	local out = {}
	for _, look in ipairs(lootlib.looks(L.text()) or {}) do
		table.insert(out, string.format("%s: %s", look.name, table.concat(look.pieces, ", ")))
	end
	if #out == 0 then
		out[1] = "No looks are saved. Select a dyed item: /tank look save <name>."
	end
	return out
end

local function selected()
	local o = game.selection()
	return o, o == nil and "Select the item first." or nil
end

-- `/tank look [save|test|list|remove] [name]`: answers the lines to tell.
function L.command(E, words)
	local verb = string.lower(words[2] or "")
	local name = table.concat(words, " ", 3)
	if verb == "list" then
		return L.list()
	end
	if verb == "remove" then
		return { name == "" and "/tank look remove <name>" or L.remove(E, name) }
	end
	if verb ~= "" and verb ~= "save" and verb ~= "test" then
		return { "/tank look | look save <name> | look test <name> | look list | look remove <name>" }
	end
	if verb ~= "" and name == "" then
		return { "/tank look " .. verb .. " <name>" }
	end
	local o, why = selected()
	if o == nil then
		return { why }
	end
	if verb == "save" then
		return { L.save(E, name, o) }
	end
	if verb == "test" then
		return { L.test(name, o) }
	end
	return L.describe(o)
end

-- A square of each area's colour, in the order the server lists the areas.
local SQUARE, GAP, ACROSS = 22, 4, 16
local function squares()
	local o = game.selection()
	local areas = o and items.look(o.id) or {}
	local cmds = {}
	for i, a in ipairs(areas) do
		if a.color and i <= ACROSS then
			local x = (i - 1) * (SQUARE + GAP)
			table.insert(cmds, { op = "rect", x = x, y = 0, w = SQUARE, h = SQUARE, color = "#" .. a.color, fill = true })
			table.insert(cmds, { op = "rect", x = x, y = 0, w = SQUARE, h = SQUARE, color = "#808080" })
		end
	end
	return cmds
end

local function looks_rows()
	local rows = {}
	for _, look in ipairs(lootlib.looks(L.text()) or {}) do
		table.insert(rows, { look.name, table.concat(look.pieces, ", ") })
	end
	return rows
end

function L.page()
	local ok, rows = pcall(looks_rows)
	local drawn, cmds = pcall(squares)
	return ui.group({ title = "Looks",
		ui.label({ text = "Colours to loot by: a loot profile's looks like \"name\"." }),
		ui.canvas({ id = "look_squares", width = ACROSS * (SQUARE + GAP), height = SQUARE, draw = drawn and cmds or {} }),
		ui.row({
			ui.button({ id = "look_show", text = "Show the selected item's colours" }),
		}),
		ui.row({
			ui.input({ id = "look_name", text = "Name", value = "", placeholder = "GSA", grow = 1 }),
			ui.button({ id = "look_save", text = "Save", tooltip = "The selected item's colours, under this name" }),
			ui.button({ id = "look_test", text = "Test", tooltip = "How close the selected item is" }),
			ui.button({ id = "look_remove", text = "Remove" }),
		}),
		ui.list({ id = "looks", columns = { { title = "Look", width = 14 }, "Saved from" },
			rows = ok and rows or {}, height = 6 }),
	})
end

-- A button of the page clicked: the lines to tell, or nil when it is not one of them.
function L.clicked(E, id, win)
	local verbs = { look_show = "", look_save = "save", look_test = "test", look_remove = "remove" }
	local verb = verbs[id]
	if verb == nil then
		return nil
	end
	local words = { "look", verb }
	for word in string.gmatch(win:get("look_name").value or "", "%S+") do
		table.insert(words, word)
	end
	return L.command(E, words)
end

return L
