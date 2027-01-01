-- The inventory log, in the manner of Mag-Tools' inventory logger: what each character holds (its
-- packs and what it wears), kept for the world, so that any character of it searches them all.
--
-- Each character has a file of its own in the data folder (record.lua), and a client writes only
-- the file of the character it is playing, so clients open together do not overwrite each other.
-- (Forgetting a character writes a marker in its file.) After a write, the other clients on the
-- machine are told which file to read again.
--
-- A character's log is taken a few seconds after it enters the world, and again a few seconds
-- after its inventory changes, while its automatic scanning is on. Each item is kept as a record: its name, class, count, where it is
-- (worn, or which pack), value and burden, and, once it has been appraised, what its appraisal
-- tells (armor level, spells, set, workmanship, ratings, what it takes to wield, arcane lore,
-- tinkers, whether it is attuned). With Appraise on, the gear held that has not been appraised is
-- appraised, four a second, so its record is whole.

local R = require("record")
local K = require("look")
local Tg = require("tags")

local L = {}

-- Property numbers.
local P = {
	VALUE = 19, BURDEN = 5, STACK = 12, LOCATIONS = 9, ARMOR = 28, WORK = 105, SET = 265,
	REQ = 158, REQ_SKILL = 159, REQ_DIFF = 160, LORE = 109, TINKERS = 171, ATTUNED = 114,
	DAMAGE = 44, LEVEL = 25,
}
-- The ratings an item may carry: its property, and the record's key.
L.RATINGS = {
	{ 370, "dmg" }, { 371, "dmgres" }, { 372, "crit" }, { 373, "critres" }, { 374, "critdmg" },
	{ 375, "critdmgres" }, { 376, "heal" }, { 379, "vit" },
}
-- The figure outside the property tables of where an item may be worn.
local VALID_LOCATIONS = 0x0D00000E
-- An item's spell list marks an enchantment cast on it (not its own) with the high bit.
local ENCHANTMENT = 0x80000000

-- The classes of gear: what is worn or wielded, appraised for the log.
L.GEAR = { Armor = true, Clothing = true, Jewelry = true, MeleeWeapon = true, MissileWeapon = true,
	WandStaffOrb = true }

-- Where the log was kept before: the world store's key of a character's log, and of the list of
-- characters logged. Read once to move them into files; never written.
local function key(name)
	return "inv:" .. string.lower(name)
end
local INDEX = "inv_characters"

-- A spell's name, by id (the spell table does not change).
local spell_names = {}
local function spell_name(id)
	local n = spell_names[id]
	if n == nil then
		local sp = magic.spell(id)
		n = sp and sp.name or ("spell " .. id)
		spell_names[id] = n
	end
	return n
end

-- The record of one item: `where` is "worn", or the pack it is in (1 the main pack).
function L.entry(item, where)
	local props = item:properties() or {}
	local ints = props.ints or {}
	local r = {
		id = item.id,
		n = item.name or (props.strings or {})[1] or "?",
		c = item.class,
		k = item.stack or ints[P.STACK] or 1,
		w = where,
		v = item.value or ints[P.VALUE],
		b = item.burden or ints[P.BURDEN],
		loc = ints[P.LOCATIONS] or item:int(VALID_LOCATIONS),
	}
	-- What it is drawn from: its model is shown from this, and its colors compared.
	if host.has("ui.model") then
		r.lk = K.encode(items.model(item.id))
	end
	local wk = item.workmanship or ints[P.WORK]
	if wk ~= nil then
		r.wk = math.floor(wk * 100 + 0.5) / 100
	end
	if item.appraised then
		r.ap = true
		r.al = ints[P.ARMOR]
		r.set = ints[P.SET]
		r.lore = ints[P.LORE]
		r.tk = ints[P.TINKERS]
		r.dmg = ints[P.DAMAGE]
		if (ints[P.ATTUNED] or 0) > 0 then
			r.att = true
		end
		if ints[P.REQ] ~= nil and ints[P.REQ] > 0 then
			r.rq = { t = ints[P.REQ], s = ints[P.REQ_SKILL], d = ints[P.REQ_DIFF] }
		end
		for _, rt in ipairs(L.RATINGS) do
			local v = ints[rt[1]]
			if v ~= nil and v ~= 0 then
				r.r = r.r or {}
				r.r[rt[2]] = v
			end
		end
		local sp = {}
		for _, id in ipairs(item.spells or {}) do
			if id < ENCHANTMENT then
				table.insert(sp, spell_name(id))
			end
		end
		if #sp > 0 then
			r.sp = sp
		end
	end
	return r
end

-- Where each item the character holds is: "worn", or its pack's place (1 the main pack).
local function places()
	local me = game.player.id
	local order = {}
	for i, p in ipairs(game.inventory.packs()) do
		order[p.id] = i
	end
	return function(item)
		if item.wielder == me then
			return "worn"
		end
		return order[item.container] or 1
	end
end

-- The files of this world's characters, as last read: path -> what each says of itself
-- (record.lua's peek) and its `text`, and `unsaved` when its last write failed, so the list is
-- only here. The items are taken from the text when asked for, not held.
local cache = {}
-- The world, once the character is in it.
local world = nil
-- The reads under way.
local loading = 0
-- The character's own forgotten marker found as it entered: the one it may write over.
local seen_marker = nil

local function pause()
	task.sleep(0)
end

-- Tell the other clients that a character's file changed (not what is in it). Optional: without
-- it they read the files again at login, on opening the window and on Refresh.
local function tell(name)
	if host.has("peers.local") then
		pcall(peers.send, "inventory", { world = world, character = name })
	end
end

-- Write `text` as the file of `rec`; answers whether it was written. The list stays in memory
-- either way.
local function write(path, rec, text)
	local ok, why = pcall(files.save_data, path, text)
	cache[path] = { name = rec.name, level = rec.level, count = #rec.items, at = rec.at,
		forgotten = rec.forgotten, text = text, unsaved = not ok or nil }
	if ok then
		tell(rec.name)
	else
		print(string.format("could not save the list of %s: %s", rec.name, tostring(why)))
	end
	return ok
end

-- Read one file into the cache. False when it is there but not whole: the last good copy is
-- kept.
local function read(path)
	local text = files.data(path)
	local had = cache[path]
	if text == nil then
		if had ~= nil and not had.unsaved then
			cache[path] = nil
		end
		return true
	end
	if had ~= nil and had.text == text then
		return true
	end
	local head = R.peek(text)
	if head == nil then
		return false
	end
	-- A list only in memory gives way only to a newer one.
	if not (had and had.unsaved and had.at >= head.at) then
		head.text = text
		cache[path] = head
	end
	return true
end

-- Read these files, a file at a time, trying those not whole again shortly: another client may
-- be writing one.
local function read_all(paths)
	for try = 1, 4 do
		local bad = {}
		for _, path in ipairs(paths) do
			if not read(path) then
				table.insert(bad, path)
			end
			task.sleep(0)
		end
		if #bad == 0 then
			return
		end
		paths = bad
		if try < 4 then
			task.sleep(300)
		end
	end
	for _, path in ipairs(paths) do
		print("could not read a saved list, left as it is: " .. path)
	end
end

local function counted(fn, ...)
	loading = loading + 1
	local ok, err = pcall(fn, ...)
	loading = loading - 1
	if not ok then
		print("error: " .. tostring(err))
	end
end

-- Read every file of this world again (inside a task).
function L.sync()
	if world == nil then
		return
	end
	local folder, paths, there = R.folder(world), {}, {}
	for _, path in ipairs(files.data_list()) do
		if string.sub(path, 1, #folder) == folder and string.sub(path, -4) == ".txt" then
			table.insert(paths, path)
			there[path] = true
		end
	end
	for path, e in pairs(cache) do
		if string.sub(path, 1, #folder) ~= folder or not (there[path] or e.unsaved) then
			cache[path] = nil
		end
	end
	counted(read_all, paths)
end

-- Another client wrote `name`'s file on `of`: read it again (inside a task). Answers whether it
-- is this world's.
function L.changed(of, name)
	if world == nil or of ~= world or type(name) ~= "string" then
		return false
	end
	counted(read_all, { R.path(world, name) })
	return true
end

-- Wait, inside a task, for the reads under way.
function L.wait()
	while loading > 0 do
		task.sleep(50)
	end
end

function L.loading()
	return loading > 0
end

-- The character entered the world. Answers whether it has no list to be found by yet.
function L.enter()
	local now = session.info().world or "unknown"
	if now ~= world then
		world, cache = now, {}
	end
	seen_marker = nil
	local name = game.player.name
	if name == nil then
		return false
	end
	local text = files.data(R.path(world, name))
	if text == nil then
		-- A list still in the world store is moved across instead. (The index says so without
		-- reading the whole list.)
		for _, c in ipairs(store.world[INDEX] or {}) do
			if type(c) == "table" and string.lower(c.name or "") == string.lower(name) then
				return false
			end
		end
		return true
	end
	local head = R.peek(text)
	if head and head.forgotten then
		seen_marker = text
		return true
	end
	return false
end

-- Move the lists kept in the world store into files, once each (inside a task): a character with
-- no file, or with a file older than the store's list. The store is left as it is.
local function migrate()
	for _, c in ipairs(store.world[INDEX] or {}) do
		if type(c) == "table" and type(c.name) == "string" then
			local path = R.path(world, c.name)
			local there = files.data(path)
			-- A file not whole is left (it may be being written): only one read whole is judged.
			local e = cache[path]
			local newer = there == nil or (e ~= nil and e.text == there and e.at < (c.at or 0))
			local old = newer and store.world[key(c.name)] or nil
			if old ~= nil then
				-- Reading it is most of an entry's time.
				task.sleep(0)
				local rec = { name = old.name or c.name, world = world, at = old.at or c.at or 0,
					level = old.level, items = old.items or {} }
				local text = R.encode(rec, L.RATINGS, pause)
				-- Another client may have written it meanwhile.
				if files.data(path) == there then
					write(path, rec, text)
					-- Under the host's twenty messages a second.
					task.sleep(60)
				end
			end
			task.sleep(0)
		end
	end
end

function L.migrate()
	if world ~= nil then
		counted(migrate)
	end
end

-- This character's list, taken now (inside a task: a few items a frame), or nil when
-- `cancelled` says so.
function L.take(cancelled)
	local where = places()
	local items, stacking = {}, {}
	for i, it in ipairs(game.inventory.items()) do
		table.insert(items, L.entry(it, where(it)))
		if (it.max_stack or 1) > 1 and it.name then
			table.insert(stacking, it.name)
		end
		if i % 5 == 0 then
			task.sleep(0)
			if cancelled() then
				return nil
			end
		end
	end
	return { name = game.player.name, world = world, at = os.time(), level = game.player_int(P.LEVEL),
		items = items, stacking = stacking }
end

-- Write this character's list (inside a task). `asked` is a scan the player asked for: written
-- even when the list is as it was, and over a forgotten marker. Answers "written", "same",
-- "forgotten", "cancelled" or "failed".
function L.save(rec, asked, cancelled)
	if rec.world == nil then
		return "cancelled"
	end
	local path = R.path(rec.world, rec.name)
	local text = R.encode(rec, L.RATINGS, pause)
	if cancelled() then
		return "cancelled"
	end
	local there = files.data(path)
	if there ~= nil and not asked then
		local head = R.peek(there)
		if head and head.forgotten then
			-- Forgotten while it was playing: it comes back when it next enters the world.
			if there ~= seen_marker then
				return "forgotten"
			end
		elseif R.list_of(there) == R.list_of(text) then
			return "same"
		end
	end
	if not write(path, rec, text) then
		return "failed"
	end
	seen_marker = nil
	return "written"
end

-- The characters logged, sorted: { name, level, items, at } each.
function L.summaries()
	local out = {}
	for _, e in pairs(cache) do
		if not e.forgotten then
			table.insert(out, { name = e.name, level = e.level, items = e.count, at = e.at })
		end
	end
	table.sort(out, function(a, b)
		return a.name < b.name
	end)
	return out
end

-- The names of the characters logged, sorted.
function L.characters()
	local out = {}
	for _, c in ipairs(L.summaries()) do
		table.insert(out, c.name)
	end
	return out
end

-- A character's cache entry, unless forgotten.
local function entry_of(name)
	if world == nil or name == nil then
		return nil
	end
	local e = cache[R.path(world, name)]
	return e ~= nil and not e.forgotten and e or nil
end

-- The text of a character's list as last read, or nil: it changes when the list does.
function L.text(name)
	local e = entry_of(name)
	return e and e.text or nil
end

-- A character's log, or nil (inside a task: a few items a frame, or as `between`, called every
-- few items, shares them out).
function L.record(name, between)
	local e = entry_of(name)
	return e and R.decode(e.text, L.RATINGS, between or pause) or nil
end

-- Forget a character's log; answers whether there was one. A marker takes the list's place in
-- its file.
function L.forget(name)
	if world == nil then
		return false
	end
	local path = R.path(world, name)
	local e = entry_of(name)
	local there = files.data(path)
	local head = there and R.peek(there)
	local found = e ~= nil or (there ~= nil and not (head and head.forgotten))
	if found then
		local marker = { name = e and e.name or name, world = world, at = os.time(), forgotten = true,
			items = {} }
		write(path, marker, R.encode(marker, L.RATINGS))
	end
	return found
end

-- The items known appraised, and those known not to be gear, by id: each is looked at once.
local appraised, not_gear = {}, {}

-- The first piece of gear held that has not been appraised, those of `given_up` (by id) aside,
-- or nil (inside a task: a few dozen items a frame).
function L.next_unappraised(given_up)
	for i, it in ipairs(game.inventory.items()) do
		local id = it.id
		if not appraised[id] and not not_gear[id] then
			if it.appraised then
				appraised[id] = true
			elseif L.GEAR[it.class] then
				if (given_up[id] or 0) < 3 then
					return it
				end
			else
				not_gear[id] = true
			end
		end
		if i % 40 == 0 then
			task.sleep(0)
		end
	end
	return nil
end

-- Whether the record `r`, found by `text` (L.text_of), holds the word: a tag word ("tag:hub")
-- by its tags, any other in the text.
function L.holds(r, text, word)
	local tagged = Tg.word(r.id, word)
	if tagged ~= nil then
		return tagged
	end
	return string.find(text, word, 1, true) ~= nil
end

-- What a record is found by: its name, its spells and its set's name, lower case.
function L.text_of(r, set_name)
	local parts = { r.n }
	for _, s in ipairs(r.sp or {}) do
		table.insert(parts, s)
	end
	if r.set ~= nil and set_name ~= nil then
		table.insert(parts, set_name(r.set) or "")
	end
	return string.lower(table.concat(parts, " | "))
end

-- Every logged item, of every character, whose text holds each word of `text` (without case):
-- { character, item } each, by character and then name. Inside a task: a few hundred items a
-- frame.
function L.find(text, set_name)
	-- A client without peer messages may have changed a tag since the last read.
	Tg.sync()
	local words = {}
	for w in string.gmatch(string.lower(text or ""), "%S+") do
		table.insert(words, w)
	end
	local out, looked = {}, 0
	for _, name in ipairs(L.characters()) do
		local rec = L.record(name)
		task.sleep(0)
		for _, r in ipairs(rec and rec.items or {}) do
			looked = looked + 1
			if looked % 300 == 0 then
				task.sleep(0)
			end
			local t = L.text_of(r, set_name)
			local all = true
			for _, w in ipairs(words) do
				if not L.holds(r, t, w) then
					all = false
					break
				end
			end
			if all then
				table.insert(out, { character = rec.name or name, item = r })
			end
		end
	end
	table.sort(out, function(a, b)
		if a.character ~= b.character then
			return a.character < b.character
		end
		return a.item.n < b.item.n
	end)
	return out
end

return L
