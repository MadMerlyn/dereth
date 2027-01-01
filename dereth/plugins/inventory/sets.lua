-- The checklists: a set's names (one for each item, so a name needed twice is there twice) held
-- against what a character holds tagged. Nothing here reads the game or a file.

local S = {}

-- name -> how many.
function S.count(names)
	local out = {}
	for _, n in ipairs(names) do
		out[n] = (out[n] or 0) + 1
	end
	return out
end

-- What of the set `need` (names) the names `have` cover: how many, of how many, and the names
-- still missing, sorted, one for each item short.
function S.check(need, have)
	local left = S.count(have)
	local got, missing = 0, {}
	for _, n in ipairs(need) do
		if (left[n] or 0) > 0 then
			left[n] = left[n] - 1
			got = got + 1
		else
			table.insert(missing, n)
		end
	end
	table.sort(missing)
	return got, #need, missing
end

-- Of the items `held` ({ id, name, tagged, stacks }), those to tag for the set `need`: untagged,
-- of a name still missing, no more of a name than are short; and the names left out because they
-- stack.
function S.to_tag(need, held)
	local have = {}
	for _, it in ipairs(held) do
		if it.tagged then
			table.insert(have, it.name)
		end
	end
	local _, _, missing = S.check(need, have)
	local short = S.count(missing)
	local out, stacked = {}, {}
	for _, it in ipairs(held) do
		if not it.tagged and (short[it.name] or 0) > 0 then
			if it.stacks then
				table.insert(stacked, it.name)
			else
				short[it.name] = short[it.name] - 1
				table.insert(out, it)
			end
		end
	end
	return out, stacked
end

-- "Gem, Gem, Ring" as "Gem x2, Ring".
function S.names_text(names)
	local counts, order = S.count(names), {}
	for n in pairs(counts) do
		table.insert(order, n)
	end
	table.sort(order)
	for i, n in ipairs(order) do
		order[i] = counts[n] > 1 and (n .. " x" .. counts[n]) or n
	end
	return table.concat(order, ", ")
end

return S
