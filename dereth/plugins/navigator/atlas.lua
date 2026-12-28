-- The atlas: an optional list of places the player supplies, in the plugin's data folder (see
-- CREDITS.md). The plugin comes with none. `atlas.txt` holds one place a line (type, north-south, east-west, where it leads if
-- it is a portal, name), read a few lines a turn so no one step costs much; `atlas-notes.txt` holds
-- each place's description on the same line, read only when one is asked for.

local A = {}

A.places = {}
A.ready = false
A.missing = false -- whether the data folder had no `atlas.txt` when it was read

-- Where the player puts the file named `file`, for telling them.
function A.where(file)
	return "put " .. file .. " in plugin-data/network.dereth.navigator in your Dereth settings folder"
		.. " (on Windows, %APPDATA%\\Dereth\\client), then reload Navigator."
end

-- Lines read between chances to yield.
local STRIDE = 50

local function turn(n)
	if n % STRIDE == 0 and task.checkpoint then
		task.checkpoint()
	end
end

-- A name, or the words searched for, as words with a space before each.
local function words(text)
	return (" " .. string.gsub(string.lower(text), "[^%w]+", " "))
end

-- Read the atlas, in a task; `done()` once it is all in.
function A.load(done)
	task.spawn(function()
		local text = files.data("atlas.txt")
		A.missing = text == nil
		local n = 0
		for line in string.gmatch(text or "", "[^\r\n]+") do
			local kind, ns, ew, xns, xew, name = string.match(line,
				"^(%a+)\t([^\t]*)\t([^\t]*)\t([^\t]*)\t([^\t]*)\t(.+)$")
			n = n + 1
			if kind ~= nil then
				local to = nil
				if xns ~= "" and xew ~= "" then
					to = { ns = tonumber(xns), ew = tonumber(xew) }
				end
				table.insert(A.places, { name = name, type = kind, ns = tonumber(ns), ew = tonumber(ew), to = to,
					words = words(name), line = n })
			end
			turn(n)
		end
		A.ready = true
		done()
	end)
end

-- The places of type `kind` (nil or "all" for any) whose names have words beginning with each of
-- `text`'s: the `limit` nearest `origin` (map coordinates; the atlas's own order without one), and
-- any named exactly so, none of which `skip(place)` picks. Answers them and how many match.
function A.find(text, kind, origin, limit, skip)
	local want = string.lower(text or "")
	local sought = {}
	for w in string.gmatch(words(want), "%w+") do
		table.insert(sought, " " .. w)
	end
	local all = kind == nil or kind == "all"
	local near, exact, total = {}, {}, 0
	for _, p in ipairs(A.places) do
		local hit = all or p.type == kind
		for _, w in ipairs(sought) do
			hit = hit and string.find(p.words, w, 1, true) ~= nil
		end
		if hit and not skip(p) then
			total = total + 1
			local d = 0
			if origin ~= nil then
				local dn, de = p.ns - origin.ns, p.ew - origin.ew
				d = dn * dn + de * de
			end
			if want ~= "" and string.lower(p.name) == want then
				table.insert(exact, p)
			elseif #near < limit or d < near[#near].d then
				local low, high = 1, #near + 1
				while low < high do
					local mid = math.floor((low + high) / 2)
					if near[mid].d <= d then
						low = mid + 1
					else
						high = mid
					end
				end
				table.insert(near, low, { d = d, place = p })
				near[limit + 1] = nil
			end
		end
	end
	for _, e in ipairs(near) do
		table.insert(exact, e.place)
	end
	return exact, total
end

-- The description of the atlas's place on line `line`, to `done(text)`: nil when it has none, and
-- `done(nil, true)` when there is no `atlas-notes.txt`.
function A.note(line, done)
	task.spawn(function()
		local text = files.data("atlas-notes.txt")
		if text == nil then
			done(nil, true)
			return
		end
		local n = 0
		for note in string.gmatch(text, "([^\n]*)\n") do
			n = n + 1
			if n == line then
				note = string.gsub(note, "\r$", "")
				done(note ~= "" and string.gsub(note, "\\n", "\n") or nil)
				return
			end
			turn(n)
		end
		done(nil)
	end)
end

return A
