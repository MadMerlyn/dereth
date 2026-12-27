-- The Components page: the spell components the character has carried or buys, each with its icon,
-- what the pack holds against what to restock to, and the number that sets it in the buy list.
--
-- A component is remembered with the character once the pack has held it, so one that has run out
-- still shows.

local vendors = require("vendor")
local C = {}

-- What the last look through the pack held of each component, by lower-cased name.
local held = {}
-- The components the rows were built from, in order.
local built = {}

-- What is remembered with the character: nothing before one is logged in.
local function known()
	local ok, all = pcall(function() return store.character.tank_components end)
	return ok and all or {}
end

-- A count of the components a look through the pack comes across: `add` each item with its
-- class, then `done`.
function C.counter()
	local all, changed, counts = known(), false, {}
	return {
		add = function(it, class)
			if class ~= "SpellComponent" then return end
			local name = it.name
			if name == nil then return end
			local key = string.lower(name)
			counts[key] = (counts[key] or 0) + (it.stack or 1)
			local e, icon = all[key], it.icon
			if e == nil or e.icon ~= icon then
				all[key] = { name = name, icon = icon }
				changed = true
			end
		end,
		done = function()
			held = counts
			if changed then store.character.tank_components = all end
		end,
	}
end

local function targets()
	local out = {}
	for _, r in ipairs(vendors.buy_list()) do
		out[string.lower(r.name)] = r.count
	end
	return out
end

local function sorted()
	local out = {}
	for key, e in pairs(known()) do
		table.insert(out, { key = key, name = e.name, icon = e.icon })
	end
	table.sort(out, function(a, b) return a.name < b.name end)
	return out
end

-- Whether there are components the rows do not have yet.
function C.stale()
	return #sorted() ~= #built
end

local function meter_of(count, target)
	if target == nil then
		return count > 0 and 1 or 0, 1, string.format("%d held", count)
	end
	return math.min(count, target), target, string.format("%d / %d", count, target)
end

-- The page, built from what is known now.
function C.page()
	local want = targets()
	built = sorted()
	local nodes = { title = "Components",
		ui.row({
			ui.label({ text = "Restock to 0 leaves a component off the buy list.", grow = 1 }),
			ui.button({ id = "comp_refresh", text = "Refresh", tooltip = "Count the pack again" }),
		}),
	}
	if #built == 0 then
		table.insert(nodes, ui.label({ text = "No spell components seen in the pack yet." }))
	end
	for i, e in ipairs(built) do
		local value, max, text = meter_of(held[e.key] or 0, want[e.key])
		table.insert(nodes, ui.row({
			ui.image({ icon = e.icon or 0, width = 3, height = 2 }),
			ui.label({ text = e.name, width = 18 }),
			ui.meter({ id = "comp_meter:" .. i, value = value, max = max, text = text, style = "mana", grow = 1 }),
			ui.number({ id = "comp:" .. i, text = "Restock to", value = want[e.key] or 0, min = 0, max = 100000, step = 10 }),
		}))
	end
	return ui.group(nodes)
end

-- The bars brought up to date with the last look and the buy list.
function C.refresh(win)
	local want = targets()
	for i, e in ipairs(built) do
		if not win:has("comp_meter:" .. i) then return end
		local meter = win:get("comp_meter:" .. i)
		local value, max, text = meter_of(held[e.key] or 0, want[e.key])
		meter.max, meter.value, meter.text = max, value, text
	end
end

-- A restock number changed: the buy list takes it. Answers the line to log, or nil when the
-- control was none of this page's.
function C.changed(win, e)
	local i = tonumber(string.match(e.id or "", "^comp:(%d+)$") or "")
	local c = i and built[i]
	if c == nil then return nil end
	local line = vendors.set_buy(c.name, math.floor(tonumber(e.value) or 0))
	C.refresh(win)
	return line
end

return C
