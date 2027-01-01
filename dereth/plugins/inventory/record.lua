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
-- A list with any item's look (look.lua) is "dereth-inventory 2" instead: after the header comes
-- "looks <count>" and each look once, a line each, and each item has one more field after FIELDS,
-- the number of its look (empty for none). Both versions are read.
--
-- Fields are separated by tabs; a tab, a line break or a % inside one is written %XX.

local R = {}

local MAGIC, WITH_LOOKS = "dereth-inventory 1", "dereth-inventory 2"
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

R.safe = safe

-- The folder of a world's files. Worlds that differ only in capitals stay apart.
function R.folder(world)
	return "characters/" .. safe("w-", world) .. "/"
end

-- A character's file. A character's name is the same name whatever its capitals.
function R.path(world, name)
	return R.folder(world) .. safe("c-", string.lower(name)) .. ".txt"
end

-- `looks` is the number of each look, by its line, when the list keeps them.
local function item_line(r, ratings, looks)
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
	if looks then
		table.insert(out, r.lk and tostring(looks[r.lk]) or "")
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
	-- Each look once, in the order the items first have it.
	local lines, number = {}, {}
	for _, r in ipairs(items) do
		if r.lk and not number[r.lk] then
			table.insert(lines, r.lk)
			number[r.lk] = #lines
		end
	end
	local looks = #lines > 0 and number or nil
	local out = { looks and WITH_LOOKS or MAGIC, escape(rec.name), escape(rec.world),
		tostring(rec.at or 0), rec.level and tostring(rec.level) or "", rec.forgotten and "1" or "0" }
	if looks then
		table.insert(out, "looks\t" .. #lines)
		for _, line in ipairs(lines) do
			table.insert(out, line)
		end
	end
	for i, r in ipairs(items) do
		table.insert(out, item_line(r, ratings, looks))
		if pause and i % SHARE == 0 then
			pause()
		end
	end
	table.insert(out, "end\t" .. #items)
	table.insert(out, "")
	return table.concat(out, "\n")
end

-- `looks` are the list's look lines, when it keeps them.
local function item(line, ratings, looks)
	local f = string.split(line, "\t")
	local own = looks and 1 or 0
	if #f < #FIELDS + own + #ratings then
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
	if looks then
		r.lk = looks[tonumber(f[#FIELDS + 1])]
	end
	for i, rt in ipairs(ratings) do
		local v = tonumber(f[#FIELDS + own + i])
		if v ~= nil then
			r.r = r.r or {}
			r.r[rt[2]] = v
		end
	end
	for i = #FIELDS + own + #ratings + 1, #f do
		r.sp = r.sp or {}
		table.insert(r.sp, unescape(f[i]))
	end
	r.n = r.n or "?"
	return r
end

-- What a whole file of this version says of itself, without taking its items apart: { name,
-- world, at, level, count, forgotten }, or nil.
function R.peek(text)
	local magic, name, world, at, level, forgotten = string.match(text,
		"^([^\n]*)\n([^\n]*)\n([^\n]*)\n([^\n]*)\n([^\n]*)\n([01])\n")
	-- Only the tail is matched: a pattern tried all along a long text is slow.
	local count = tonumber(string.match(string.sub(text, -24), "\nend\t(%d+)\n$"))
	if (magic ~= MAGIC and magic ~= WITH_LOOKS) or name == "" or tonumber(at) == nil or count == nil then
		return nil
	end
	-- Six lines before the items (and the looks, when kept), the last, and the nothing after its
	-- line break.
	local head = 6
	if magic == WITH_LOOKS then
		local looks = tonumber(string.match(text,
			"^[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\nlooks\t(%d+)\n"))
		if looks == nil then
			return nil
		end
		head = 7 + looks
	end
	if #string.split(text, "\n") ~= head + count + 2 then
		return nil
	end
	return { name = unescape(name), world = unescape(world), at = tonumber(at), level = tonumber(level),
		count = count, forgotten = forgotten == "1" or nil, head = head }
end

-- The record a whole file holds, with its items, or nil.
function R.decode(text, ratings, pause)
	local rec = R.peek(text)
	if rec == nil then
		return nil
	end
	local lines = string.split(text, "\n")
	local looks = nil
	if rec.head > 6 then
		looks = {}
		for i = 8, rec.head do
			table.insert(looks, lines[i])
		end
	end
	rec.items = {}
	for i = rec.head + 1, #lines - 2 do
		local r = item(lines[i], ratings, looks)
		if r == nil then
			return nil
		end
		table.insert(rec.items, r)
		if pause and #rec.items % SHARE == 0 then
			pause()
		end
	end
	return rec
end

-- A text without the line saying when it was recorded: two of them equal hold the same list.
function R.list_of(text)
	-- The fourth line says when.
	local at = 0
	for _ = 1, 3 do
		at = string.find(text, "\n", at + 1, true)
		if at == nil then
			return text
		end
	end
	local after = string.find(text, "\n", at + 1, true)
	return after and (string.sub(text, 1, at) .. string.sub(text, after + 1)) or text
end

return R
