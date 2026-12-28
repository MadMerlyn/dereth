-- A character's list as the text of one file, and the file's name. The text is data only: it is
-- split into lines and fields, never run.
--
--   dereth-inventory 1        the format's version
--   <name>
--   <world>
--   <when recorded>
--   <level, or empty>
--   <1 when forgotten, else 0>
--   <one line an item: the fields of FIELDS, the ratings, then a field a spell>
--   end <count of items>      the file is whole only with this line
--
-- Fields are separated by tabs; a tab, a line break or a % inside one is written %XX.

local R = {}

local MAGIC = "dereth-inventory 1"
-- The items taken between two calls of `pause`.
local SHARE = 25

local FIELDS = { "id", "n", "c", "k", "w", "v", "b", "loc", "wk", "ap", "al", "set", "lore", "tk",
	"dmg", "att", "rqt", "rqs", "rqd" }
local TEXT = { n = true, c = true }
local FLAG = { ap = true, att = true }

local function escape(s)
	s = tostring(s)
	if string.find(s, "[%%\t\r\n]") then
		s = string.gsub(s, "[%%\t\r\n]", function(ch)
			return string.format("%%%02X", string.byte(ch))
		end)
	end
	return s
end

local function unescape(s)
	if string.find(s, "%", 1, true) then
		s = string.gsub(s, "%%(%x%x)", function(hex)
			return string.char(tonumber(hex, 16))
		end)
	end
	return s
end

-- A name as part of a file name: small letters and digits as they are, every other byte _xx, after
-- a prefix, so no name is one Windows keeps for itself (CON, NUL, COM1 ...).
local function safe(prefix, s)
	return prefix .. string.gsub(s, "[^a-z0-9]", function(ch)
		return string.format("_%02x", string.byte(ch))
	end)
end

-- The folder of a world's files. Worlds that differ only in capitals stay apart.
function R.folder(world)
	return "characters/" .. safe("w-", world) .. "/"
end

-- A character's file. A character's name is the same name whatever its capitals.
function R.path(world, name)
	return R.folder(world) .. safe("c-", string.lower(name)) .. ".txt"
end

local function item_line(r, ratings)
	local rq = r.rq or {}
	local out = {}
	for i, f in ipairs(FIELDS) do
		local v
		if f == "rqt" then
			v = rq.t
		elseif f == "rqs" then
			v = rq.s
		elseif f == "rqd" then
			v = rq.d
		else
			v = r[f]
		end
		if v == nil or v == false then
			out[i] = ""
		elseif v == true then
			out[i] = "1"
		else
			out[i] = escape(v)
		end
	end
	for _, rt in ipairs(ratings) do
		local v = r.r and r.r[rt[2]]
		table.insert(out, v and tostring(v) or "")
	end
	for _, s in ipairs(r.sp or {}) do
		table.insert(out, escape(s))
	end
	return table.concat(out, "\t")
end

-- The text of `rec` ({ name, world, at, level, forgotten, items }). `pause` is called now and
-- then, for a task to sleep in.
function R.encode(rec, ratings, pause)
	local items = rec.items or {}
	local out = { MAGIC, escape(rec.name), escape(rec.world), tostring(rec.at or 0),
		rec.level and tostring(rec.level) or "", rec.forgotten and "1" or "0" }
	for i, r in ipairs(items) do
		table.insert(out, item_line(r, ratings))
		if pause and i % SHARE == 0 then
			pause()
		end
	end
	table.insert(out, "end\t" .. #items)
	table.insert(out, "")
	return table.concat(out, "\n")
end

local function item(line, ratings)
	local f = string.split(line, "\t")
	if #f < #FIELDS + #ratings then
		return nil
	end
	local r = {}
	for i, key in ipairs(FIELDS) do
		local v = f[i]
		if v ~= "" then
			if TEXT[key] then
				r[key] = unescape(v)
			elseif FLAG[key] then
				r[key] = true
			else
				r[key] = tonumber(v) or unescape(v)
			end
		end
	end
	if r.rqt ~= nil then
		r.rq = { t = r.rqt, s = r.rqs, d = r.rqd }
	end
	r.rqt, r.rqs, r.rqd = nil, nil, nil
	for i, rt in ipairs(ratings) do
		local v = tonumber(f[#FIELDS + i])
		if v ~= nil then
			r.r = r.r or {}
			r.r[rt[2]] = v
		end
	end
	for i = #FIELDS + #ratings + 1, #f do
		r.sp = r.sp or {}
		table.insert(r.sp, unescape(f[i]))
	end
	r.n = r.n or "?"
	return r
end

-- The record a whole file of this version holds, or nil.
function R.decode(text, ratings, pause)
	local lines = string.split(text, "\n")
	local n = #lines
	if n < 8 or lines[1] ~= MAGIC or lines[n] ~= "" or lines[n - 1] ~= "end\t" .. (n - 8) then
		return nil
	end
	local rec = {
		name = unescape(lines[2]),
		world = unescape(lines[3]),
		at = tonumber(lines[4]),
		level = tonumber(lines[5]),
		forgotten = lines[6] == "1" or nil,
		items = {},
	}
	if rec.name == "" or rec.at == nil then
		return nil
	end
	for i = 7, n - 2 do
		local r = item(lines[i], ratings)
		if r == nil then
			return nil
		end
		table.insert(rec.items, r)
		if pause and i % SHARE == 0 then
			pause()
		end
	end
	return rec
end

-- Whether a text is a forgotten marker: its sixth line says so.
function R.forgotten(text)
	return string.match(text, "^[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n1\n") ~= nil
end

-- A text without the line saying when it was recorded: two of them equal hold the same list.
function R.list_of(text)
	local a, b = string.match(text, "^([^\n]*\n[^\n]*\n[^\n]*\n)[^\n]*\n(.*)$")
	return a and (a .. b) or text
end

return R
