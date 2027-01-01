-- What the player marks items with, kept for the world: tags on items (by object id), the sets
-- saved from tags, the ordered list of the characters to send to, and the names seen to stack.
--
-- Each character has a file of its own (tags/<world>/<character>.txt) and a client writes only the
-- file of the character it plays, so clients open together never overwrite each other. Reading
-- merges the files: of two entries for the same thing, the later stamp wins. A stamp is later than
-- every stamp its writer had read, so a change made after seeing another always wins over it.
--
--   dereth-tags 1
--   T <stamp> <item id> <1 on | 0 off> <tag>
--   S <stamp> <tag> <name> ...          the set saved from a tag, a name for each item
--   L <stamp> <character> ...           the characters to send to, in order
--   K <name>                            an item name seen to stack
--   end <count of lines>                the file is whole only with this line
--
-- Fields are separated by tabs. The text is data only: it is split, never run.

local R = require("record")

local G = {}

local MAGIC = "dereth-tags 1"
G.LONGEST = 24

local world, me = nil, nil
-- path -> { text, data }: each file as last read whole.
local files_read = {}
-- The merged view: rebuilt after a file changes.
local merged = nil

local function folder()
	return "tags/" .. R.safe("w-", world) .. "/"
end

local function path_of(name)
	return folder() .. R.safe("c-", string.lower(name)) .. ".txt"
end

local function empty()
	return { T = {}, S = {}, L = nil, K = {} }
end

-- A field is kept free of the separators.
local function clean(s)
	return (string.gsub(tostring(s), "[\t\r\n]", " "))
end

local function decode(text)
	local lines = string.split(text, "\n")
	local count = tonumber(string.match(lines[#lines - 1] or "", "^end\t(%d+)$"))
	if lines[1] ~= MAGIC or lines[#lines] ~= "" or count ~= #lines - 3 then
		return nil
	end
	local data = empty()
	for i = 2, #lines - 2 do
		local f = string.split(lines[i], "\t")
		local stamp = tonumber(f[2])
		if f[1] == "T" and stamp and tonumber(f[3]) and f[5] then
			data.T[f[3] .. "\t" .. f[5]] = { stamp = stamp, id = tonumber(f[3]), on = f[4] == "1", tag = f[5] }
		elseif f[1] == "S" and stamp and f[3] then
			data.S[f[3]] = { stamp = stamp, names = { table.unpack(f, 4) } }
		elseif f[1] == "L" and stamp then
			data.L = { stamp = stamp, names = { table.unpack(f, 3) } }
		elseif f[1] == "K" and f[2] then
			data.K[f[2]] = true
		end
	end
	return data
end

local function encode(data)
	local out = { MAGIC }
	for _, e in pairs(data.T) do
		table.insert(out, table.concat({ "T", e.stamp, e.id, e.on and "1" or "0", e.tag }, "\t"))
	end
	for tag, e in pairs(data.S) do
		table.insert(out, table.concat({ "S", e.stamp, tag, table.unpack(e.names) }, "\t"))
	end
	if data.L then
		table.insert(out, table.concat({ "L", data.L.stamp, table.unpack(data.L.names) }, "\t"))
	end
	for name in pairs(data.K) do
		table.insert(out, "K\t" .. name)
	end
	table.insert(out, "end\t" .. (#out - 1))
	table.insert(out, "")
	return table.concat(out, "\n")
end

-- Read one file; false when it is there but not whole (the last whole copy is kept).
local function read(path)
	local text = files.data(path)
	local had = files_read[path]
	if text == nil or (had and had.text == text) then
		return true
	end
	local data = decode(text)
	if data == nil then
		return false
	end
	files_read[path] = { text = text, data = data }
	merged = nil
	return true
end

-- Read this world's files again.
function G.sync()
	if world == nil then
		return
	end
	local prefix = folder()
	for _, path in ipairs(files.data_list()) do
		if string.sub(path, 1, #prefix) == prefix and string.sub(path, -4) == ".txt" then
			read(path)
		end
	end
end

function G.enter(new_world, name)
	if new_world ~= world then
		files_read, merged = {}, nil
	end
	world, me = new_world, name
	G.sync()
end

-- Whether `a`, of file `pa`, is later than `b`, of file `pb`.
local function later(a, pa, b, pb)
	return b == nil or a.stamp > b.e.stamp or (a.stamp == b.e.stamp and pa > pb)
end

local function view()
	if merged then
		return merged
	end
	local T, S, K, L = {}, {}, {}, nil
	local top = 0
	for path, f in pairs(files_read) do
		local d = f.data
		for key, e in pairs(d.T) do
			top = math.max(top, e.stamp)
			if later(e, path, T[key], T[key] and T[key].path) then
				T[key] = { e = e, path = path }
			end
		end
		for tag, e in pairs(d.S) do
			top = math.max(top, e.stamp)
			if later(e, path, S[tag], S[tag] and S[tag].path) then
				S[tag] = { e = e, path = path }
			end
		end
		if d.L then
			top = math.max(top, d.L.stamp)
			if later(d.L, path, L, L and L.path) then
				L = { e = d.L, path = path }
			end
		end
		for name in pairs(d.K) do
			K[name] = true
		end
	end
	local by_id, by_tag = {}, {}
	for _, w in pairs(T) do
		local e = w.e
		if e.on then
			by_id[e.id] = by_id[e.id] or {}
			table.insert(by_id[e.id], e.tag)
			by_tag[e.tag] = by_tag[e.tag] or {}
			by_tag[e.tag][e.id] = true
		end
	end
	for _, list in pairs(by_id) do
		table.sort(list)
	end
	local sets = {}
	for tag, w in pairs(S) do
		if #w.e.names > 0 then
			sets[tag] = w.e.names
		end
	end
	merged = { by_id = by_id, by_tag = by_tag, sets = sets, list = L and L.e.names or {}, stack = K, top = top }
	return merged
end

-- A tag as kept: lower case, one word (a space becomes "-"), or nil when nothing is left of it.
function G.clean_tag(text)
	local t = string.lower(string.match(tostring(text or ""), "^%s*(.-)%s*$"))
	t = string.sub((string.gsub(t, "%s+", "-")), 1, G.LONGEST)
	return t ~= "" and t or nil
end

function G.tags_of(id)
	return view().by_id[id] or {}
end

function G.has(id, tag)
	local t = view().by_tag[tag]
	return t ~= nil and t[id] == true
end

-- The ids carrying `tag`: id -> true.
function G.ids(tag)
	return view().by_tag[tag] or {}
end

-- Every tag in use or with a set, sorted: { tag, count } each.
function G.all()
	local v, seen, out = view(), {}, {}
	for tag, ids in pairs(v.by_tag) do
		local n = 0
		for _ in pairs(ids) do
			n = n + 1
		end
		seen[tag] = n
	end
	for tag in pairs(v.sets) do
		seen[tag] = seen[tag] or 0
	end
	for tag, n in pairs(seen) do
		table.insert(out, { tag = tag, count = n })
	end
	table.sort(out, function(a, b)
		return a.tag < b.tag
	end)
	return out
end

function G.set_of(tag)
	return view().sets[tag]
end

function G.list()
	return table.clone(view().list)
end

function G.stacks(name)
	return view().stack[clean(name)] == true
end

-- Whether `word` (lower case) is a tag word ("tag:hub") the item `id` carries; nil when it is no
-- tag word.
function G.word(id, word)
	local tag = string.match(word, "^tag:(.+)$")
	if tag == nil then
		return nil
	end
	return G.has(id, tag)
end

-- Change this character's file: `change(data, stamp)` answers whether it changed anything. The
-- other files are read first, so the stamp is later than every one of theirs.
local function write(change)
	if world == nil or me == nil then
		return false, "not in the world"
	end
	G.sync()
	local path = path_of(me)
	if not read(path) then
		return false, "this character's tag file does not read whole; it is left as it is"
	end
	local data = files_read[path] and decode(files_read[path].text) or empty()
	local stamp = math.max(view().top + 1, os.time())
	if not change(data, stamp) then
		return true
	end
	local text = encode(data)
	local ok, why = pcall(files.save_data, path, text)
	if not ok then
		return false, tostring(why)
	end
	files_read[path] = { text = text, data = data }
	merged = nil
	if host.has("peers.local") then
		pcall(peers.send, "inventory", { world = world, tags = true })
	end
	return true
end

-- Put `tag` on the items of `ids`, or take it off. Answers how many changed, or nil and why.
function G.set(ids, tag, on)
	local changed = 0
	local ok, why = write(function(data, stamp)
		for _, id in ipairs(ids) do
			if G.has(id, tag) ~= on then
				data.T[id .. "\t" .. tag] = { stamp = stamp, id = id, on = on, tag = tag }
				changed = changed + 1
			end
		end
		return changed > 0
	end)
	if not ok then
		return nil, why
	end
	return changed
end

function G.save_set(tag, names)
	return write(function(data, stamp)
		local kept = {}
		for i, n in ipairs(names) do
			kept[i] = clean(n)
		end
		data.S[tag] = { stamp = stamp, names = kept }
		return true
	end)
end

function G.save_list(names)
	return write(function(data, stamp)
		local kept = {}
		for i, n in ipairs(names) do
			kept[i] = clean(n)
		end
		data.L = { stamp = stamp, names = kept }
		return true
	end)
end

function G.note_stacks(names)
	local new = {}
	for _, n in ipairs(names) do
		if not G.stacks(n) then
			table.insert(new, clean(n))
		end
	end
	if #new == 0 then
		return true
	end
	return write(function(data)
		for _, n in ipairs(new) do
			data.K[n] = true
		end
		return true
	end)
end

return G
