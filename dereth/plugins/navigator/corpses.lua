-- Corpses: where the characters on this computer left theirs, and which are still there.
--
-- Each character writes one file of its own in the plugin's data folder, under its world, and
-- reads the others'. A file holds the character's own corpses, and its notes on any corpse (its
-- own or another's): seen open, partly emptied, recovered, gone or forgotten. So one character
-- can take another's corpse off the list without writing the other's file, and several clients
-- open at once never write over one another. Characters see each other's because the player who
-- goes back for a corpse is often playing another of them.
--
--   dereth-corpses 1
--   <owner>
--   corpse  key died level cell x y z ns ew entrance_ns entrance_ew
--   note    owner key kind died count body
--   end     <lines of corpses and notes>      the file is whole only with this line

local P = require("places")
local L = require("locations")

local C = {}

local MAGIC = "dereth-corpses 1"
local KEPT = 5 -- corpses listed for each character
-- A body lasts 5 minutes for each level of the character, and an hour at least; one past its
-- time is listed this long yet, as "probably gone": a server may differ.
local PER_LEVEL, LEAST, GRACE = 300, 3600, 3600
local NOTES_LAST = 7 * 86400 -- longer than any corpse lasts
local NEAR, FLOOR = 12, 6 -- how far from where its owner fell a body may lie, meters
local BY, BY_FLOOR = 10, 3 -- how near a character stands to say no body is there
local LOOKED = 10 -- for how long, seconds
local SETTLE = 3 -- how long the "retained all your items" line has to arrive, seconds
local RETAINED = {
	["You have retained all your items. You do not need to recover your corpse!"] = true,
	["You do not need to recover your corpse!"] = true,
}

local say, destine, go, changed -- the plugin's own, given to `C.start`

local me = nil -- `{ world, name, path }` once in the world
local mine, notes = {}, {} -- this character's corpses (newest first) and notes
local others = {} -- path -> the other characters' files as last read whole
local pending = {} -- key -> when a new corpse is announced
local alive, fell, left = nil, nil, nil -- the last place alive, where health ran out, where a teleport began
local entrance = nil -- `{ lb, ns, ew }`: where the dungeon the character is in was entered
local retained_at = -math.huge
local opened = nil -- the corpse open: `{ id, since, most }`
local looking = {} -- owner|key -> since when the character has stood by an empty spot
local listed = nil -- the keys of the list last said, which the numbers typed refer to
local signature = ""

local function clock()
	return os.clock()
end

local function lower(s)
	return string.lower(s or "")
end

-- A name as part of a file name, so that no name is one the system keeps for itself.
local function safe(prefix, s)
	return prefix .. string.gsub(lower(s), "[^a-z0-9]", function(ch)
		return string.format("_%02x", string.byte(ch))
	end)
end

local function folder(world)
	return "corpses/" .. safe("w-", world) .. "/"
end

local function field(v)
	if v == nil then
		return ""
	end
	return (string.gsub(tostring(v), "[\t\r\n]", " "))
end

local function encode()
	local out = { MAGIC, field(me.name) }
	for _, c in ipairs(mine) do
		local f = { "corpse", c.key, c.died, field(c.level), c.at.cell, field(c.at.x), field(c.at.y), field(c.at.z),
			field(c.at.ns), field(c.at.ew), field(c.door and c.door.ns), field(c.door and c.door.ew) }
		table.insert(out, table.concat(f, "\t"))
	end
	for _, n in ipairs(notes) do
		table.insert(out, table.concat({ "note", field(n.owner), n.key, n.kind, n.died, field(n.count),
			field(n.body) }, "\t"))
	end
	table.insert(out, "end\t" .. (#mine + #notes))
	table.insert(out, "")
	return table.concat(out, "\n")
end

-- `{ owner, corpses, notes }` from a file's text, or nil when it is broken or not all there.
local function decode(text)
	local lines = string.split(text or "", "\n")
	if lines[1] ~= MAGIC or lines[2] == nil or lines[2] == "" then
		return nil
	end
	local file = { owner = lines[2], corpses = {}, notes = {} }
	for i = 3, #lines do
		local f = string.split(lines[i], "\t")
		local n = tonumber
		if f[1] == "corpse" and n(f[3]) and n(f[5]) then
			local c = { owner = file.owner, key = f[2], died = n(f[3]), level = n(f[4]),
				at = { cell = n(f[5]), x = n(f[6]), y = n(f[7]), z = n(f[8]), ns = n(f[9]), ew = n(f[10]) } }
			if n(f[11]) and n(f[12]) then
				c.door = { ns = n(f[11]), ew = n(f[12]) }
			end
			table.insert(file.corpses, c)
		elseif f[1] == "note" and n(f[5]) then
			table.insert(file.notes, { owner = f[2], key = f[3], kind = f[4], died = n(f[5]), count = n(f[6]),
				body = n(f[7]) })
		elseif f[1] == "end" then
			if n(f[2]) == #file.corpses + #file.notes then
				return file
			end
			return nil
		else
			return nil
		end
	end
	return nil
end

local function write()
	local ok, why = pcall(files.save_data, me.path, encode())
	if not ok then
		print("could not save the corpses: " .. tostring(why))
	end
end

-- Read the other characters' files of this world. One not whole (being written, say) keeps what
-- was read of it before.
local function read_others()
	local at, there = folder(me.world), {}
	for _, path in ipairs(files.data_list()) do
		if path ~= me.path and string.sub(path, 1, #at) == at and string.sub(path, -4) == ".txt" then
			there[path] = true
			local file = decode(files.data(path))
			if file ~= nil then
				others[path] = file
			end
		end
	end
	for path in pairs(others) do
		if not there[path] then
			others[path] = nil
		end
	end
end

-- Every character's notes, this one's first.
local function all_notes()
	local out = table.clone(notes)
	for _, file in pairs(others) do
		for _, n in ipairs(file.notes) do
			table.insert(out, n)
		end
	end
	return out
end

-- What the notes say of each corpse, by owner and key.
local function states()
	local out = {}
	for _, n in ipairs(all_notes()) do
		local id = lower(n.owner) .. "|" .. n.key
		local s = out[id] or { most = 0 }
		out[id] = s
		if n.kind == "recovered" or n.kind == "gone" or n.kind == "forgotten" then
			s.done = n.kind
		elseif n.kind == "partly" then
			s.partly = true
		end
		s.most = math.max(s.most, n.count or 0)
		s.body = n.body or s.body
	end
	return out
end

local function state_of(all, c)
	return all[lower(c.owner) .. "|" .. c.key] or { most = 0 }
end

-- Add or bring up to date this character's note of `kind` on corpse `c`.
local function note(c, kind, count, body)
	for _, n in ipairs(notes) do
		if lower(n.owner) == lower(c.owner) and n.key == c.key and n.kind == kind then
			if n.count == count and n.body == body then
				return false
			end
			n.count, n.body = count, body
			write()
			return true
		end
	end
	table.insert(notes, { owner = c.owner, key = c.key, kind = kind, died = c.died, count = count, body = body })
	write()
	return true
end

local function lifetime(c)
	return math.max(LEAST, PER_LEVEL * (c.level or 0))
end

local function over(c, now)
	return now > c.died + lifetime(c) + GRACE
end

-- The corpses of `list` still to be listed, newest first.
local function open_ones(list, all, now)
	local out = {}
	for _, c in ipairs(list) do
		if not state_of(all, c).done and not over(c, now) then
			table.insert(out, c)
		end
	end
	table.sort(out, function(a, b)
		if a.died ~= b.died then
			return a.died > b.died
		end
		return a.key > b.key
	end)
	while #out > KEPT do
		table.remove(out)
	end
	return out
end

-- Drop this character's corpses that are done, past their time or beyond the last five, and
-- notes too old to matter.
local function prune()
	-- A corpse just recorded may yet turn out to hold nothing: none gives way to it until then.
	if next(pending) ~= nil then
		return
	end
	local now = os.time()
	local kept = open_ones(mine, states(), now)
	local young = {}
	for _, n in ipairs(notes) do
		if now - n.died < NOTES_LAST then
			table.insert(young, n)
		end
	end
	if #kept ~= #mine or #young ~= #notes then
		mine, notes = kept, young
		write()
	end
end

-- Every corpse to list: this character's, then each other's, the one who died last first.
local function view()
	if me == nil then
		return {}
	end
	local all, now = states(), os.time()
	local out = {}
	local function add(list, own)
		for _, c in ipairs(list) do
			table.insert(out, { c = c, mine = own, partly = state_of(all, c).partly })
		end
	end
	add(open_ones(mine, all, now), true)
	local groups = {}
	for _, file in pairs(others) do
		local g = open_ones(file.corpses, all, now)
		if #g > 0 then
			table.insert(groups, g)
		end
	end
	table.sort(groups, function(a, b)
		if a[1].died ~= b[1].died then
			return a[1].died > b[1].died
		end
		return a[1].owner < b[1].owner
	end)
	for _, g in ipairs(groups) do
		add(g, false)
	end
	return out
end

-- The name the portals into a dungeon give it, or nil.
local names = {}
local function dungeon_name(lb)
	local had = names[lb]
	if had ~= nil and (had.name ~= nil or clock() - had.at < 30) then
		return had.name
	end
	local best, count, seen = nil, 0, {}
	if nav.known_portals ~= nil then
		for _, e in ipairs(nav.known_portals({ landblock = lb })) do
			local to, from = e.to, e.from
			if e.retired == nil and to ~= nil and to.ns == nil and P.landblock(to.cell) == lb
				and not (from ~= nil and from.ns == nil and P.landblock(from.cell) == lb) then
				local n = L.destination_name(e.name)
				seen[n] = (seen[n] or 0) + 1
				if seen[n] > count or (seen[n] == count and n < best) then
					best, count = n, seen[n]
				end
			end
		end
	end
	names[lb] = { name = best, at = clock() }
	return best
end

local function outdoors(at)
	return at.ns ~= nil
end

local function where(c)
	if outdoors(c.at) then
		return P.show(c.at)
	end
	local name = dungeon_name(P.landblock(c.at.cell))
	if name ~= nil then
		return name
	end
	if c.door ~= nil then
		return "a dungeon entered at " .. P.show(c.door)
	end
	return string.format("cell 0x%08X", c.at.cell)
end

local function span(secs)
	if secs >= 3600 then
		local tens = math.floor(secs / 600 + 0.5)
		local h, m = math.floor(tens / 6), tens % 6 * 10
		return m == 0 and string.format("%d h", h) or string.format("%d h %d min", h, m)
	end
	return string.format("%d min", math.max(1, math.floor(secs / 60)))
end

local function line(entry, number)
	local c, now = entry.c, os.time()
	local age = now - c.died
	local parts = { where(c), age < 60 and "just now" or (span(age) .. " ago") }
	local remaining = c.died + lifetime(c) - now
	table.insert(parts, remaining > 0 and ("about " .. span(remaining) .. " left") or "probably gone")
	if entry.partly then
		table.insert(parts, "partly emptied")
	end
	return string.format("%d. %s", number, table.concat(parts, ", "))
end

-- The list as rows of text: `{ text, id }`, headings without an `id`.
function C.rows()
	local rows, owner = {}, nil
	for i, e in ipairs(view()) do
		local heading = e.mine and "Your corpses:" or (e.c.owner .. ":")
		if heading ~= owner then
			owner = heading
			table.insert(rows, { text = heading })
		end
		table.insert(rows, { text = " " .. line(e, i), id = lower(e.c.owner) .. "|" .. e.c.key })
	end
	return rows
end

-- Where each corpse is, for the maps: `{ name, at, door }`, numbered as the list is.
function C.marks()
	local out = {}
	for i, e in ipairs(view()) do
		local name = e.mine and "Your corpse" or ("Corpse of " .. e.c.owner)
		table.insert(out, { name = string.format("%s (%d)", name, i), at = e.c.at, door = e.c.door })
	end
	return out
end

-- Whether there is any corpse to list.
function C.any()
	return #view() > 0
end

-- Tell the plugin when what is listed changes.
local function update()
	local rows = C.rows()
	local text = {}
	for _, r in ipairs(rows) do
		table.insert(text, (r.id or "") .. r.text)
	end
	local now = table.concat(text, "\n")
	if now ~= signature then
		signature = now
		changed()
	end
end

local function refresh()
	if me ~= nil then
		read_others()
		prune()
		update()
	end
end

-- Read this character's file and the others', once the character is in the world.
local function enter()
	local ok, info = pcall(session.info)
	local name = game.player.name
	if not ok or info.world == nil or name == nil or game.player.id == nil then
		return
	end
	me = { world = info.world, name = name, path = folder(info.world) .. safe("c-", name) .. ".txt" }
	mine, notes, others, pending = {}, {}, {}, {}
	local text = files.data(me.path)
	if text ~= nil then
		local file = decode(text)
		if file ~= nil then
			mine, notes = file.corpses, file.notes
		else
			pcall(files.save_data, me.path .. ".bad", text)
			print("the list of corpses was broken; a copy is kept as " .. me.path .. ".bad")
		end
	end
	refresh()
end

local function health()
	local h = game.player.health
	return h and h.current
end

local function in_portal()
	local ok, info = pcall(session.info)
	return ok and info.portal_space == true
end

-- Where the character is, whole: the cell and offset, and the coordinates outdoors.
local function here()
	local p = game.player.position
	if p == nil or p.cell == nil then
		return nil
	end
	return { cell = p.cell, x = p.x, y = p.y, z = p.z, ns = p.ns, ew = p.ew }
end

local function died()
	if me == nil then
		enter()
	end
	if me == nil then
		return
	end
	local now = clock()
	local at
	if fell ~= nil and now - fell.time < 60 then
		at = fell.at
	elseif left ~= nil and (in_portal() or now - left.time < 30) then
		at = left.at
	else
		at = here() or (alive and alive.at)
	end
	fell, left = nil, nil
	if at == nil or now - retained_at < SETTLE then
		return
	end
	local time = os.time()
	local serial = 1
	for _, c in ipairs(mine) do
		if c.died == time then
			serial = serial + 1
		end
	end
	local c = { owner = me.name, key = time .. "." .. serial, died = time, level = game.player.level, at = at }
	if entrance ~= nil and not outdoors(at) and entrance.lb == P.landblock(at.cell) then
		c.door = { ns = entrance.ns, ew = entrance.ew }
	end
	table.insert(mine, 1, c)
	listed = nil -- the numbers have moved on
	write()
	pending[c.key] = now + SETTLE
end

-- The game says nothing was dropped: the corpse just recorded holds nothing to go back for.
local function retained()
	retained_at = clock()
	local newest = mine[1]
	if newest ~= nil and pending[newest.key] ~= nil then
		pending[newest.key] = nil
		table.remove(mine, 1)
		write()
		update()
	end
end

local function announce()
	for key, at in pairs(pending) do
		if clock() >= at then
			pending[key] = nil
			for _, c in ipairs(mine) do
				if c.key == key then
					say("Your corpse is at " .. where(c) .. ". /corpses lists your corpses.")
				end
			end
			prune()
		end
	end
end

-- Meters between two places and between their heights, or nil when they cannot be compared.
local function apart(a, b)
	if a == nil or b == nil then
		return nil
	end
	local dz = math.abs((a.z or 0) - (b.z or 0))
	if a.ns ~= nil and b.ns ~= nil then
		local e, n = (a.ew - b.ew) * 240, (a.ns - b.ns) * 240
		return math.sqrt(e * e + n * n), dz
	end
	if a.ns == nil and b.ns == nil and a.cell ~= nil and b.cell ~= nil
		and P.landblock(a.cell) == P.landblock(b.cell) then
		local x, y = (a.x or 0) - (b.x or 0), (a.y or 0) - (b.y or 0)
		return math.sqrt(x * x + y * y), dz
	end
	return nil
end

local function owner_of(object)
	return object.class == "Corpse" and string.match(object.name or "", "^Corpse of (.+)$") or nil
end

-- Every corpse any character has listed and not done with, by owner.
local function still_open(owner, all)
	local out = {}
	local function from(list)
		for _, c in ipairs(list) do
			if lower(c.owner) == lower(owner) and not state_of(all, c).done then
				table.insert(out, c)
			end
		end
	end
	from(mine)
	for _, file in pairs(others) do
		from(file.corpses)
	end
	return out
end

-- The listed corpse that `body` is: the one seen to be it before, else the nearest to where its
-- owner fell that is not known to be another body.
local function match(owner, body)
	local all = states()
	for _, n in ipairs(all_notes()) do
		if n.body == body.id and lower(n.owner) == lower(owner) then
			for _, c in ipairs(still_open(owner, all)) do
				if c.key == n.key then
					return c, all
				end
			end
			return nil -- a body already done with
		end
	end
	local best, nearest = nil, math.huge
	for _, c in ipairs(still_open(owner, all)) do
		local d, dz = apart(c.at, body.position)
		if d ~= nil and d <= NEAR and dz <= FLOOR and d < nearest and state_of(all, c).body == nil then
			best, nearest = c, d
		end
	end
	return best, all
end

-- A corpse open: what is left in it.
local function look_inside()
	local id = game.inventory.open_container
	if id == nil then
		opened = nil
		return
	end
	if opened == nil or opened.id ~= id then
		opened = { id = id, since = clock(), most = 0 }
	end
	local body = game.world:get(id)
	local owner = body and owner_of(body)
	if owner == nil or me == nil then
		return
	end
	local count = #game.world:find({ container = id })
	-- Nothing in it at first sight may be what is in it not yet told.
	if count == 0 and opened.most == 0 and clock() - opened.since < 1 then
		return
	end
	local before = opened.most
	opened.most = math.max(opened.most, count)
	local c, all = match(owner, body)
	if c == nil then
		return
	end
	local dirty
	if count == 0 then
		dirty = note(c, "recovered", 0, id)
	else
		local most = math.max(state_of(all, c).most, before)
		dirty = note(c, "seen", math.max(most, count), id)
		if count < most then
			dirty = note(c, "partly", most, id) or dirty
		end
	end
	if dirty then
		update()
	end
end

-- Whether a wall stands between the character and a place in a dungeon, a meter off its floor: a
-- body behind one may not be told of.
local function hidden(at)
	if outdoors(at) then
		return false
	end
	local ok, clear = pcall(nav.sight, { cell = at.cell, x = at.x, y = at.y, z = (at.z or 0) + 1 })
	return ok and clear == false
end

-- Standing by where a corpse was, with no body of its owner there.
local function look_about()
	local at = here()
	if me == nil or at == nil or in_portal() or health() == 0 then
		looking = {}
		return
	end
	local all, now = states(), os.time()
	local bodies = nil
	local still = {}
	local lists = { mine }
	for _, file in pairs(others) do
		table.insert(lists, file.corpses)
	end
	for _, list in ipairs(lists) do
		for _, c in ipairs(open_ones(list, all, now)) do
			local d, dz = apart(at, c.at)
			if d ~= nil and d <= BY and dz <= BY_FLOOR and now - c.died >= 60 then
				bodies = bodies or game.world:find({ class = "Corpse" })
				local found = false
				for _, body in ipairs(bodies) do
					local off = apart(c.at, body.position)
					if lower(owner_of(body)) == lower(c.owner) and (off == nil or off <= NEAR) then
						found = true
					end
				end
				-- A wall between may keep the body from being told of.
				if not found and not hidden(c.at) then
					local id = lower(c.owner) .. "|" .. c.key
					still[id] = looking[id] or clock()
					if clock() - still[id] >= LOOKED then
						note(c, "gone")
						say((lower(c.owner) == lower(me.name) and "Your corpse" or ("The corpse of " .. c.owner))
							.. " at " .. where(c) .. " is not there any more.")
						update()
					end
				end
			end
		end
	end
	looking = still
end

-- The corpse numbered `n`, as the list last said numbers them; or nil, saying why.
local function numbered(n)
	local now = view()
	local id = listed and listed[n]
	if id == nil and now[n] ~= nil then
		return now[n]
	end
	for _, e in ipairs(now) do
		if lower(e.c.owner) .. "|" .. e.c.key == id then
			return e
		end
	end
	say(id and ("Corpse " .. n .. " is no longer listed.") or ("No corpse " .. tostring(n) .. "."))
	return nil
end

local function by_id(id)
	for _, e in ipairs(view()) do
		if lower(e.c.owner) .. "|" .. e.c.key == id then
			return e
		end
	end
	return nil
end

-- Make `e`'s corpse the destination.
local function show(e)
	local c = e.c
	local at = outdoors(c.at) and { ns = c.at.ns, ew = c.at.ew }
		or { cell = c.at.cell, x = c.at.x, y = c.at.y, z = c.at.z }
	local name = (e.mine and "your corpse" or ("the corpse of " .. c.owner)) .. " at " .. where(c)
	destine(name, at)
	say("Destination: " .. name .. ".")
end

local function forget(e)
	if e.mine then
		for i, c in ipairs(mine) do
			if c.key == e.c.key then
				table.remove(mine, i)
				break
			end
		end
		write()
	else
		note(e.c, "forgotten")
	end
	say("Forgot " .. (e.mine and "your corpse" or ("the corpse of " .. e.c.owner)) .. " at " .. where(e.c) .. ".")
	update()
end

-- The window's buttons, on the corpse of row `id`: "show", "go" or "forget".
function C.act(what, id)
	refresh()
	local e = id and by_id(id)
	if e == nil then
		say("Pick a corpse first.")
	elseif what == "forget" then
		forget(e)
	else
		show(e)
		if what == "go" then
			go()
		end
	end
end

local HELP = {
	"/corpses: the corpses of your characters on this computer",
	"/corpses <number>: make it the destination",
	"/corpses go <number>: go there",
	"/corpses forget <number>: take it off the list",
	"/corpses forget all: take this character's corpses off the list",
}

-- `/corpses` and `/nav corpses`, with the words after them.
function C.command(words)
	local verb = lower(words[1])
	if verb == "help" then
		for _, text in ipairs(HELP) do
			say(text)
		end
		return
	end
	if me == nil then
		enter()
	end
	if me == nil then
		say("Not in the world.")
		return
	end
	refresh()
	local n = tonumber(words[1])
	if verb == "" then
		local rows = C.rows()
		listed = {}
		for _, r in ipairs(rows) do
			if r.id then
				table.insert(listed, r.id)
			end
			say(r.text)
		end
		if #rows == 0 then
			say("No corpses.")
		end
	elseif n ~= nil then
		local e = numbered(n)
		if e then
			show(e)
		end
	elseif verb == "go" and tonumber(words[2]) then
		local e = numbered(tonumber(words[2]))
		if e then
			show(e)
			go()
		end
	elseif verb == "forget" and lower(words[2]) == "all" then
		mine, pending = {}, {}
		write()
		say("Forgot this character's corpses.")
		update()
	elseif verb == "forget" and tonumber(words[2]) then
		local e = numbered(tonumber(words[2]))
		if e then
			forget(e)
		end
	else
		say("/corpses help lists the commands.")
	end
end

-- Start watching. `hooks`: `say(text)`, `destine(name, place)`, `go()`, and `changed()`, called
-- when what is listed changes.
function C.start(hooks)
	say, destine, go, changed = hooks.say, hooks.destine, hooks.go, hooks.changed

	on("character.vital", function(e)
		if e.vital == "health" and e.current == 0 then
			local at = here()
			if at ~= nil and not in_portal() then
				fell = { at = at, time = clock() }
			end
		end
	end)
	on("character.death", died)
	on("session.portal_enter", function()
		if alive ~= nil then
			left = { at = alive.at, time = clock() }
		end
	end)
	on("session.portal_exit", function()
		local at = here()
		if at == nil or left == nil or outdoors(at) then
			entrance = nil
		elseif outdoors(left.at) then
			entrance = { lb = P.landblock(at.cell), ns = left.at.ns, ew = left.at.ew }
		end
	end)
	local function forget_character()
		me, listed, alive, fell, left, entrance, opened = nil, nil, nil, nil, nil, nil, nil
		mine, notes, others, pending, looking, names = {}, {}, {}, {}, {}, {}
		update()
	end
	on("session.login", forget_character)
	on("session.logout", forget_character)
	on("session.disconnect", forget_character)
	on("chat.line", function(e)
		if me ~= nil and (e.kind == "default" or e.kind == "system") and RETAINED[e.text] then
			retained()
		end
	end)
	for _, event in ipairs({ "inventory.container_opened", "inventory.item_removed", "inventory.item_moved" }) do
		on(event, look_inside)
	end

	local tick = 0
	task.every(100, function()
		if not in_portal() and health() ~= 0 then
			local at = here()
			if at ~= nil then
				alive = { at = at }
			end
		end
		tick = tick + 1
		if tick % 5 ~= 0 then
			return
		end
		if me == nil then
			enter()
			return
		end
		announce()
		look_inside()
		look_about()
		if tick % 50 == 0 then
			refresh()
		else
			update()
		end
	end)
end

return C
