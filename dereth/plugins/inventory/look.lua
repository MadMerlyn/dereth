-- An item's look (what items.model answers) as a short line of text, to keep in a character's
-- file, and back. The line is "setup;scale;palette;colors;textures;parts": ids in hex, the three
-- lists comma-separated, each entry's numbers joined by dots. They are numbers only; what they
-- name is in the game's own files.

local K = {}

local function rows(list, fmt)
	local out = {}
	for i, row in ipairs(list or {}) do
		out[i] = string.format(fmt, row[1], row[2], row[3])
	end
	return table.concat(out, ",")
end

-- The line for a look, or nil for none.
function K.encode(look)
	if type(look) ~= "table" or look.setup == nil then
		return nil
	end
	return string.format("%X;%g;%X;%s;%s;%s", look.setup, look.scale or 1, look.palette or 0,
		rows(look.colors, "%X.%d.%d"), rows(look.textures, "%d.%X.%X"), rows(look.parts, "%d.%X"))
end

-- A list's entries, each number read as hex where `hex` says so; nil when one is not a number.
local function list(text, hex)
	local out = {}
	for entry in string.gmatch(text, "[^,]+") do
		local row = {}
		for part in string.gmatch(entry, "[^%.]+") do
			local n = tonumber(part, hex[#row + 1] and 16 or 10)
			if n == nil then
				return nil
			end
			table.insert(row, n)
		end
		if #row ~= #hex then
			return nil
		end
		table.insert(out, row)
	end
	return out
end

local function split(line)
	return string.match(line or "", "^(%x+);([^;]*);(%x+);([^;]*);([^;]*);([^;]*)$")
end

-- The look a line holds, or nil.
function K.decode(line)
	local setup, scale, palette, colors, textures, parts = split(line)
	if setup == nil then
		return nil
	end
	local look = {
		setup = tonumber(setup, 16),
		scale = tonumber(scale),
		palette = tonumber(palette, 16),
		colors = list(colors, { true, false, false }),
		textures = list(textures, { false, true, true }),
		parts = list(parts, { false, true }),
	}
	if look.scale == nil or look.colors == nil or look.textures == nil or look.parts == nil then
		return nil
	end
	return look
end

-- The dyes a line names, as their text: two items dyed alike have the same. Empty for none, nil
-- for no look.
function K.dyes(line)
	local _, _, _, colors = split(line)
	return colors
end

return K
