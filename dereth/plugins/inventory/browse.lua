-- The Browse page's lists: one character's items, or everyone's, shown by kind, narrowed by words
-- and sorted. Everything here runs inside a task, a share a frame.

local L = require("log")

local B = {}

-- The choice of everyone (no character's name holds a space at its start).
B.EVERYONE = " everyone"

B.SHOW = { "Everything", "Worn", "Weapons", "Armor", "Clothing", "Jewelry", "Salvage", "Other" }
B.SORT = { "Where", "Name", "Value", "Burden" }

local WEAPONS = { MeleeWeapon = true, MissileWeapon = true, WandStaffOrb = true }
local NAMED = { Armor = true, Clothing = true, Jewelry = true, Salvage = true }

-- Whether an item is of the kind shown.
local function shown(r, show)
	if show == "Everything" then
		return true
	elseif show == "Worn" then
		return r.w == "worn"
	elseif show == "Weapons" then
		return WEAPONS[r.c] == true
	elseif show == "Other" then
		return not (WEAPONS[r.c] or NAMED[r.c])
	end
	return r.c == show
end

-- An entry is { character, item, name (lower case), at (0 worn, else the pack), text }.
local function by_name(a, b)
	if a.name ~= b.name then
		return a.name < b.name
	end
	if a.character ~= b.character then
		return a.character < b.character
	end
	return (a.item.id or 0) < (b.item.id or 0)
end

local ORDER = {
	Where = function(a, b)
		if a.at ~= b.at then
			return a.at < b.at
		end
		return by_name(a, b)
	end,
	Name = by_name,
	Value = function(a, b)
		local x, y = a.item.v or 0, b.item.v or 0
		if x ~= y then
			return x > y
		end
		return by_name(a, b)
	end,
	Burden = function(a, b)
		local x, y = a.item.b or 0, b.item.b or 0
		if x ~= y then
			return x > y
		end
		return by_name(a, b)
	end,
}

-- The items read since the last frame was let go.
local taken = 0
local function spend(n)
	taken = taken + n
	if taken >= 100 then
		taken = 0
		task.sleep(0)
	end
end

-- The reader calls this every 25 items.
local function read_on()
	spend(25)
end

-- A character's items as last read: name -> { text, entries, sorted (by sort) }.
local read = {}
-- Everyone's items in one order: { sig, sort, list }.
local all = nil

local function entries_of(name)
	local text = L.text(name)
	if text == nil then
		read[name] = nil
		return nil
	end
	local have = read[name]
	if have ~= nil and have.text == text then
		return have
	end
	local rec = L.record(name, read_on)
	if rec == nil then
		return nil
	end
	local entries = {}
	for i, r in ipairs(rec.items) do
		entries[i] = { character = rec.name or name, item = r, name = string.lower(r.n),
			at = r.w == "worn" and 0 or (tonumber(r.w) or 1) }
	end
	have = { text = text, entries = entries, sorted = {} }
	read[name] = have
	return have
end

local function sorted_of(name, sort)
	local have = entries_of(name)
	if have == nil then
		return {}
	end
	local list = have.sorted[sort]
	if list == nil then
		list = table.clone(have.entries)
		table.sort(list, ORDER[sort])
		have.sorted[sort] = list
		spend(#list // 3)
	end
	return list
end

-- The items of `names` in the order of `sort`: one character's, or everyone's merged, a share a
-- frame. Nil when `stale` says a newer list is wanted.
function B.items(names, sort, stale)
	if #names == 1 then
		local list = sorted_of(names[1], sort)
		return not stale() and list or nil
	end
	local lists, texts = {}, { sort }
	for _, name in ipairs(names) do
		local list = sorted_of(name, sort)
		if stale() then
			return nil
		end
		table.insert(lists, list)
		table.insert(texts, L.text(name) or "")
	end
	-- The same lists in the same order make the same merge.
	if all ~= nil and #all.texts == #texts then
		local same = true
		for i = 1, #texts do
			same = same and all.texts[i] == texts[i]
		end
		if same then
			return all.list
		end
	end
	local before, moved = ORDER[sort], 0
	while #lists > 1 do
		local next_lists = {}
		for i = 1, #lists, 2 do
			local a, b = lists[i], lists[i + 1]
			if b == nil then
				table.insert(next_lists, a)
				continue
			end
			local out, x, y = table.create(#a + #b), 1, 1
			for n = 1, #a + #b do
				if y > #b or (x <= #a and not before(b[y], a[x])) then
					out[n], x = a[x], x + 1
				else
					out[n], y = b[y], y + 1
				end
				moved = moved + 1
				if moved % 500 == 0 then
					task.sleep(0)
					if stale() then
						return nil
					end
				end
			end
			table.insert(next_lists, out)
		end
		lists = next_lists
	end
	all = { texts = texts, list = lists[1] or {} }
	return all.list
end

-- Those of `list` of the kind `show` holding every word of `filter` (in the name, the spells or
-- the set's name), or nil when `stale`.
function B.narrow(list, show, filter, set_name, stale)
	local words = {}
	for w in string.gmatch(string.lower(filter or ""), "%S+") do
		table.insert(words, w)
	end
	if show == "Everything" and #words == 0 then
		return list
	end
	local out, work = {}, 0
	for _, e in ipairs(list) do
		if shown(e.item, show) then
			local holds = true
			if #words > 0 then
				if e.text == nil then
					e.text = L.text_of(e.item, set_name)
					work = work + 4
				end
				for _, w in ipairs(words) do
					if not string.find(e.text, w, 1, true) then
						holds = false
						break
					end
				end
			end
			if holds then
				table.insert(out, e)
			end
		end
		work = work + 1
		if work >= 600 then
			work = 0
			task.sleep(0)
			if stale() then
				return nil
			end
		end
	end
	return out
end

return B
