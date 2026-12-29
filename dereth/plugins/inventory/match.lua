-- Searching the recorded items by colour: every item that matches a look Tank saved, or that goes
-- with another item. The host compares (the game's own colours, as `/tank look test` and the loot
-- rule do); here are Tank's looks, asked of it and kept for when it is not loaded, and the search.

local lootlib = require("dereth.loot")
local L = require("log")
local K = require("look")
local S = require("suits")

local M = {}

local MADTANK, TANK = "io.github.madmerlyn.madtank", "network.dereth.tank"
-- Tank's looks as last heard.
local KEPT = "looks.txt"
-- The most parts a looks file is asked in.
local PARTS = 40

-- How close a look must be when nothing says, as in a loot rule.
M.WITHIN = 5

-- The places a piece of armor or clothing may be worn.
M.PLACES = {}
for _, p in ipairs(S.PLACES) do
	if p[1] < 0x8000 then
		table.insert(M.PLACES, p)
	end
end

-- A search takes a frame for every so many items looked at, and every so many comparisons.
local ITEMS_A_FRAME, COMPARED_A_FRAME = 40, 8

function M.wearable(r)
	return r.c == "Armor" or r.c == "Clothing"
end

local function kept()
	return files.data(KEPT) or ""
end

-- The macro to ask: MadTank, else Tank. With both on, MadTank stands aside, so Tank.
function M.tank()
	local offered = {}
	for _, s in ipairs(services.list()) do
		if s.service == "looks" then
			offered[s.plugin] = true
		end
	end
	return (offered[MADTANK] and not offered[TANK]) and MADTANK or TANK
end

-- Ask Tank for its looks (inside a task): the file's text, a part at a time. Where Tank does not
-- answer, the copy kept.
function M.fetch()
	if services == nil then
		return kept()
	end
	local parts, from, size = {}, 0, nil
	for _ = 1, PARTS do
		local ok, got = pawait(services.call(M.tank(), "looks", { from = from }))
		if not ok or type(got) ~= "table" or type(got.text) ~= "string" then
			return kept()
		end
		if size ~= nil and got.size ~= size then
			-- Written between two parts: from the start again.
			parts, from, size = {}, 0, nil
		else
			size = got.size
			table.insert(parts, got.text)
			if got.next == nil then
				local text = table.concat(parts)
				if text ~= kept() then
					pcall(files.save_data, KEPT, text)
				end
				return text
			end
			from = got.next
		end
	end
	return kept()
end

-- The names of the looks in a looks file.
function M.names(text)
	local out = {}
	for _, look in ipairs(lootlib.looks(text) or {}) do
		table.insert(out, look.name)
	end
	return out
end

-- The lines of the one look of that name (whatever its case) and its name as saved, or nil.
function M.only(text, name)
	local want, out, saved = string.lower(name), nil, nil
	for line in string.gmatch(text, "[^\n]+") do
		local head = string.match(line, "^%s*look%s+(.-)%s*$")
		if head ~= nil then
			local this = string.match(head, "^\"(.*)\"$") or head
			if out ~= nil then
				break
			end
			if string.lower(this) == want then
				out, saved = { line }, this
			end
		elseif out ~= nil then
			table.insert(out, line)
		end
	end
	if out == nil then
		return nil
	end
	return table.concat(out, "\n"), saved
end

-- The words of a box, and whether a text holds them all.
local function holds(words, text)
	for w in string.gmatch(string.lower(words or ""), "%S+") do
		if not string.find(text, w, 1, true) then
			return false
		end
	end
	return true
end

-- Search every recorded character's armor and clothing (inside a task). `how_far(look)` answers
-- the distance of a stored look, and the colour that matched, or nil. `opt`: { within, words,
-- place (a bit of the location mask), except = { character, id }, set_name }.
-- Answers the matches, closest first, { character, item, distance, color }, and the characters
-- with items that have no look recorded, { name, count }.
function M.search(how_far, opt)
	-- The matches by their distance as shown, to a tenth: the characters come in order and each
	-- one's items are put in order, so no sort of everything found is needed.
	local nearness, skipped = {}, {}
	-- Items dyed alike are compared once.
	local seen, compared = {}, 0
	for _, name in ipairs(L.characters()) do
		local rec = L.record(name)
		task.sleep(0)
		local unknown, matched = 0, {}
		for i, r in ipairs(rec and rec.items or {}) do
			if i % ITEMS_A_FRAME == 0 then
				task.sleep(0)
			end
			local except = opt.except
			local itself = except ~= nil and except.id == r.id and except.character == rec.name
			if M.wearable(r) and not itself and (opt.place == nil or bit32.band(r.loc or 0, opt.place) ~= 0)
				and holds(opt.words, L.text_of(r, opt.set_name)) then
				local dyes = r.lk and K.dyes(r.lk)
				if dyes == nil then
					unknown = unknown + 1
				elseif dyes ~= "" then
					local got = seen[dyes]
					if got == nil then
						local look = K.decode(r.lk)
						got = look and how_far(look) or false
						seen[dyes] = got
						compared = compared + 1
						if compared % COMPARED_A_FRAME == 0 then
							task.sleep(0)
						end
					end
					if got and got.distance <= opt.within then
						table.insert(matched, { character = rec.name or name, item = r, distance = got.distance,
							color = got.color })
					end
				end
			end
		end
		table.sort(matched, function(a, b)
			return a.item.n < b.item.n
		end)
		for _, f in ipairs(matched) do
			local tenth = math.floor(f.distance * 10 + 0.5)
			nearness[tenth] = nearness[tenth] or {}
			table.insert(nearness[tenth], f)
		end
		if unknown > 0 then
			table.insert(skipped, { name = rec.name or name, count = unknown })
		end
	end
	local tenths = {}
	for tenth in pairs(nearness) do
		table.insert(tenths, tenth)
	end
	table.sort(tenths)
	local out = {}
	for _, tenth in ipairs(tenths) do
		for _, f in ipairs(nearness[tenth]) do
			table.insert(out, f)
			if #out % 1000 == 0 then
				task.sleep(0)
			end
		end
	end
	task.sleep(0)
	return out, skipped
end

-- Every item matching the look `name` of the looks `text`; nil when no look has that name.
function M.by_look(text, name, opt)
	local one, saved = M.only(text, name)
	if one == nil then
		return nil
	end
	local out, skipped = M.search(function(look)
		return lootlib.test_look(one, saved, look)
	end, opt)
	return out, skipped, saved
end

-- Every item whose colours go with `like` (a stored look): `how` is "same" or "shares".
function M.by_item(like, how, opt)
	return M.search(function(look)
		return lootlib.match_colors(look, like, how)
	end, opt)
end

-- What to say of the items that could not be compared, or "".
function M.skipped_text(skipped)
	local n, names = 0, {}
	for _, s in ipairs(skipped) do
		n = n + s.count
		if #names < 3 then
			table.insert(names, string.format("%s (%d)", s.name, s.count))
		end
	end
	if n == 0 then
		return ""
	end
	local more = #skipped > #names and string.format(" and %d more (see Characters)", #skipped - #names) or ""
	return string.format("%d not compared: no colors recorded. Scan now on %s%s.", n, table.concat(names, ", "), more)
end

return M
