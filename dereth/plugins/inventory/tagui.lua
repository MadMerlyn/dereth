-- The window and commands of tags, checklists and sending: the row under the Browse and Find
-- lists, the Tags and Send pages, and the moving of tagged items into their pack as they arrive.

local Tg = require("tags")
local Sets = require("sets")
local Send = require("send")
local L = require("log")
local T = require("tools")

local U = {}

local NO_TAG, NO_ONE = "(tag)", "(character)"

-- From main.lua: { of, node, at, set_rows, status, get, set, say, refresh, shown(slot),
-- picked(slot), set_name }.
local ctx
local engine

-- The slots (browse, find) in Pick mode, and the item ids ticked in each.
local picking, ticks = {}, { browse = {}, find = {} }
-- The tag chosen on the Tags page, and what "Tag from set" waits to do: { tag, ids, names }.
local current, pending = nil, nil
-- The tags and names the lists show.
local tag_rows, list_rows = {}, {}
local list_chosen = nil
-- The ids of items that arrived, waiting to be moved to their pack.
local arrived = {}

local function say(...)
	ctx.say(...)
end

local function held()
	local out = {}
	for _, it in ipairs(game.inventory.items()) do
		out[it.id] = it
	end
	return out
end

---------------------------------------------------------------------------------------------------
-- What the other pages show of tags.

-- An item's name in a list: its tags after it, and a mark before it when ticked.
function U.label(r, slot)
	local tags = Tg.tags_of(r.id)
	local name = #tags > 0 and (r.n .. " [" .. table.concat(tags, ", ") .. "]") or r.n
	if slot and picking[slot] and ticks[slot][r.id] then
		name = "> " .. name
	end
	return name
end

-- The details' rows with the item's tags.
function U.detail_rows(r, rows)
	local tags = Tg.tags_of(r.id)
	if #tags > 0 then
		table.insert(rows, 3, { "Tags", table.concat(tags, ", ") })
	end
	return rows
end

function U.tag_row(slot)
	return ui.row({
		ctx.node(ui.input, "tagname_" .. slot, { text = "Tag", value = "", placeholder = "hub", width = 8, grow = 1 }),
		ctx.node(ui.button, "tagadd_" .. slot, { text = "Add", tooltip = "Tag the ticked items, or the chosen one" }),
		ctx.node(ui.button, "tagcut_" .. slot, { text = "Remove", tooltip = "Take the tag off them" }),
		ctx.node(ui.button, "tagall_" .. slot, { text = "Tag all shown" }),
		ctx.node(ui.toggle, "tagpick_" .. slot, { text = "Pick", value = false,
			tooltip = "Click rows to tick several" }),
	})
end

-- A row was chosen: tick it, in Pick mode.
function U.row_chosen(slot, found)
	if found and picking[slot] then
		local id = found.item.id
		ticks[slot][id] = not ticks[slot][id] or nil
		return true
	end
	return false
end

---------------------------------------------------------------------------------------------------
-- Tagging.

local function stacks(r, mine)
	local it = mine[r.id]
	return (r.k or 1) > 1 or Tg.stacks(r.n) or (it ~= nil and (it.max_stack or 1) > 1)
end

-- Put `tag` on the items of `entries` ({ item } each), or take it off; says what was done.
local function tag_entries(tag, entries, on)
	tag = Tg.clean_tag(tag)
	if tag == nil then
		return say("type a tag first")
	end
	if #entries == 0 then
		return say("no item chosen")
	end
	Tg.sync()
	local mine, ids, seen, stacked = held(), {}, {}, {}
	for _, e in ipairs(entries) do
		local r = e.item
		if not seen[r.id] then
			seen[r.id] = true
			if on and stacks(r, mine) then
				table.insert(stacked, r.n)
			else
				table.insert(ids, r.id)
			end
		end
	end
	local n, why = Tg.set(ids, tag, on)
	if n == nil then
		return say("could not save the tags: %s", why)
	end
	say("%s %s: %d items", on and "tagged" or "untagged", tag, n)
	if #stacked > 0 then
		say("not tagged, as stacked items change id when split or merged: %s", Sets.names_text(stacked))
	end
	ctx.refresh()
end

-- The shown items ticked in `slot`, else the chosen one.
local function targets(slot)
	local out = {}
	if picking[slot] then
		for _, e in ipairs(ctx.shown(slot)) do
			if ticks[slot][e.item.id] then
				table.insert(out, e)
			end
		end
	end
	if #out == 0 then
		local one = ctx.picked(slot)
		if one then
			out = { one }
		end
	end
	return out
end

---------------------------------------------------------------------------------------------------
-- Checklists (inside a task).

-- What each logged character holds: name -> { { id, name, stacks } }, and the names in order. The
-- one being played is read live.
local function holdings()
	L.wait()
	local me = game.player.name
	local out, order = {}, {}
	local mine = {}
	for _, it in ipairs(game.inventory.items()) do
		table.insert(mine, { id = it.id, name = it.name, stacks = (it.max_stack or 1) > 1 })
	end
	out[me], order[1] = mine, me
	local at = {}
	for _, c in ipairs(L.summaries()) do
		if string.lower(c.name) ~= string.lower(me) then
			local rec = L.record(c.name)
			local list = {}
			for _, r in ipairs(rec and rec.items or {}) do
				table.insert(list, { id = r.id, name = r.n })
			end
			out[c.name], at[c.name] = list, c.at or 0
			table.insert(order, c.name)
		end
	end
	return out, order, at
end

local function tagged_names(list, tag)
	local names = {}
	for _, it in ipairs(list) do
		if Tg.has(it.id, tag) then
			table.insert(names, it.name)
		end
	end
	return names
end

-- The lines of each character's checklist of `tag`, and the rows.
local function checklist(tag)
	local need = Tg.set_of(tag)
	if need == nil then
		return { "no set is saved for " .. tag }, {}
	end
	local all, order = holdings()
	local lines, rows = {}, {}
	for _, name in ipairs(order) do
		local got, total, missing = Sets.check(need, tagged_names(all[name], tag))
		local text = Sets.names_text(missing)
		table.insert(rows, { name, string.format("%d of %d", got, total), text })
		table.insert(lines, string.format("%s: %s: %d of %d%s", name, tag, got, total,
			text ~= "" and (", missing " .. text) or ""))
	end
	return lines, rows
end

-- "Save as set": the names the tag covers, each item once, by the newest list holding it.
local function save_set(tag)
	local all, order, at = holdings()
	local me = order[1]
	table.sort(order, function(a, b)
		local x, y = a == me and math.huge or at[a], b == me and math.huge or at[b]
		return x > y
	end)
	local names, seen = {}, {}
	for _, who in ipairs(order) do
		for _, it in ipairs(all[who]) do
			if not seen[it.id] and Tg.has(it.id, tag) then
				seen[it.id] = true
				table.insert(names, it.name)
			end
		end
	end
	if #names == 0 then
		return say("no item carries %s", tag)
	end
	table.sort(names)
	local ok, why = Tg.save_set(tag, names)
	if not ok then
		return say("could not save the set: %s", why)
	end
	say("set %s: %d items (%s)", tag, #names, Sets.names_text(names))
	ctx.refresh()
end

-- "Tag from set": list what would be tagged, and wait for the player's yes.
local function from_set(tag)
	pending = nil
	local need = Tg.set_of(tag)
	if need == nil then
		return say("no set is saved for %s", tag)
	end
	Tg.sync()
	local list = {}
	for _, it in ipairs(game.inventory.items()) do
		table.insert(list, { id = it.id, name = it.name, tagged = Tg.has(it.id, tag),
			stacks = (it.max_stack or 1) > 1 or Tg.stacks(it.name) })
	end
	local found, stacked = Sets.to_tag(need, list)
	if #stacked > 0 then
		say("left out, as they stack: %s", Sets.names_text(stacked))
	end
	if #found == 0 then
		say("nothing here to tag for %s", tag)
		return U.refresh()
	end
	local ids, names = {}, {}
	for _, it in ipairs(found) do
		table.insert(ids, it.id)
		table.insert(names, it.name)
	end
	pending = { tag = tag, ids = ids, names = names }
	say("to tag %s: %s. Confirm with Yes, tag them (/inv checklist confirm)", tag, Sets.names_text(names))
	U.refresh()
end

local function confirm()
	local p = pending
	pending = nil
	if p == nil then
		return say("nothing waits to be tagged")
	end
	local mine, ids = held(), {}
	for _, id in ipairs(p.ids) do
		if mine[id] then
			table.insert(ids, id)
		end
	end
	local n, why = Tg.set(ids, p.tag, true)
	if n == nil then
		return say("could not save the tags: %s", why)
	end
	say("tagged %s: %d items", p.tag, n)
	ctx.refresh()
end

---------------------------------------------------------------------------------------------------
-- The send list and sending.

local function position(list, name)
	local want = string.lower(name or "")
	for i, n in ipairs(list) do
		if string.lower(n) == want then
			return i
		end
	end
	return nil
end

local function save_list(list)
	local ok, why = Tg.save_list(list)
	if not ok then
		say("could not save the send list: %s", why)
	end
	ctx.refresh()
end

local function list_add(name)
	name = string.match(name or "", "^%s*(.-)%s*$")
	if name == "" or name == NO_ONE then
		return say("type or choose a character's full name")
	end
	Tg.sync()
	local list = Tg.list()
	if position(list, name) then
		return say("%s is on the list already", name)
	end
	table.insert(list, name)
	save_list(list)
	say("added %s to the send list", name)
end

local function list_remove(name)
	Tg.sync()
	local list = Tg.list()
	local i = position(list, name)
	if i == nil then
		return say("%s is not on the send list", name or "that character")
	end
	local gone = table.remove(list, i)
	save_list(list)
	say("removed %s from the send list", gone)
end

local function list_move(name, by)
	Tg.sync()
	local list = Tg.list()
	local i = position(list, name)
	if i and list[i + by] then
		list[i], list[i + by] = list[i + by], list[i]
		list_chosen = i + by
		save_list(list)
	end
end

-- The character a typed name means: the list's spelling of it; "next" is the one after this one.
local function resolve(name)
	Tg.sync()
	local list = Tg.list()
	if string.lower(name) == "next" then
		local i = position(list, game.player.name)
		if i == nil then
			return nil, "this character is not on the send list, so there is no next"
		end
		if list[i + 1] == nil then
			return nil, "no one is after this character on the send list"
		end
		return list[i + 1]
	end
	local i = position(list, name)
	if i == nil then
		return nil, name .. " is not on your send list"
	end
	return list[i]
end

local function progress(line)
	ctx.status("sendstate", line)
end

-- Check or send (inside a task).
local function act_on(verb, tag, name, rest)
	tag = Tg.clean_tag(tag)
	if tag == nil or tag == NO_TAG then
		return say("choose a tag")
	end
	if name == nil or name == "" or name == NO_ONE then
		return say("choose a character")
	end
	local who, why = resolve(name)
	if who == nil then
		progress(why)
		return say("%s", why)
	end
	if verb == "check" then
		if engine.running() then
			return say("a send is under way")
		end
		local lines = engine.report(who, engine.check(tag, who))
		progress(table.concat(lines, "\n"))
		for _, line in ipairs(lines) do
			say("%s", line)
		end
	else
		engine.send(tag, who, rest)
	end
end

local function stop()
	if not engine.stop() then
		say("no send is under way")
	end
end

---------------------------------------------------------------------------------------------------
-- The pages.

function U.tags_page()
	local node = ctx.node
	return ctx.of(ui.group, { title = "Tags" },
		node(ui.list, "tagsum", { columns = { "Tag", { title = "Tagged", width = 6 }, { title = "Set", width = 4 } },
			rows = {}, height = 4, width = 56 }),
		node(ui.list, "checks", { columns = { { title = "Character", width = 10 }, { title = "Has", width = 8 }, "Missing" },
			rows = {}, height = 7, width = 56, grow = 1 }),
		node(ui.textbox, "tagstate", { value = "Choose a tag.", height = 2, width = 40 }),
		ui.row({
			node(ui.button, "saveset", { text = "Save as set", tooltip = "Keep the names the tag covers as the set" }),
			node(ui.button, "fromset", { text = "Tag from set", tooltip = "Tag what this character holds of the set" }),
			node(ui.button, "fromyes", { text = "Yes, tag them", enabled = false }),
		}),
		ui.row({
			node(ui.input, "packtag", { text = "Pack tag", value = "", placeholder = "hub", width = 8, grow = 1 }),
			node(ui.input, "packno", { text = "Side pack", value = "", placeholder = "1", width = 3 }),
			node(ui.button, "packset", { text = "Set", tooltip = "Move arriving items of the tag into that side pack; empty: off" }),
		}))
end

function U.send_page()
	local node = ctx.node
	return ctx.of(ui.group, { title = "Send" },
		ui.row({
			node(ui.choice, "sendtag", { text = "Tag", options = { NO_TAG }, value = NO_TAG }),
			node(ui.choice, "sendto", { text = "To", options = { NO_ONE }, value = NO_ONE }),
		}),
		ui.row({
			node(ui.button, "sendcheck", { text = "Check" }),
			node(ui.button, "sendgo", { text = "Send" }),
			node(ui.button, "sendrest", { text = "Send the rest", tooltip = "Send what can go when some cannot" }),
			node(ui.button, "sendstop", { text = "Stop" }),
		}),
		node(ui.textbox, "sendstate", { value = "", height = 3, width = 40 }),
		node(ui.list, "sendlist", { columns = { { title = "#", width = 3 }, "Send list, in order" }, rows = {},
			height = 5, width = 56, grow = 1 }),
		ui.row({
			node(ui.button, "listup", { text = "Up" }),
			node(ui.button, "listdown", { text = "Down" }),
			node(ui.button, "listremove", { text = "Remove" }),
		}),
		ui.row({
			node(ui.choice, "listlogged", { text = "Logged", options = { NO_ONE }, value = NO_ONE }),
			node(ui.input, "listname", { text = "Or name", value = "", placeholder = "full name", width = 10, grow = 1 }),
			node(ui.button, "listadd", { text = "Add" }),
		}),
		node(ui.toggle, "AcceptFromMyCharacters", { text = "Accept trades from my characters by itself", value = false }),
		node(ui.label, "accepthelp1", { text = "Only from a character on the list, only the items it said it" }),
		node(ui.label, "accepthelp2", { text = "would send, and only while your side of the window is empty." }))
end

-- A choice's options and value, kept while the value is still offered.
local function offer(id, first, names)
	local options = { first }
	local value = ctx.at(id).value
	local still = false
	for _, n in ipairs(names) do
		table.insert(options, n)
		still = still or n == value
	end
	ctx.at(id).options = options
	ctx.at(id).value = still and value or first
end

-- Fill the Tags and Send pages (the checklist in a task of its own).
function U.refresh()
	if game.player.id == nil then
		return
	end
	Tg.sync()
	local tags, names = {}, {}
	tag_rows = {}
	for _, t in ipairs(Tg.all()) do
		local set = Tg.set_of(t.tag)
		table.insert(tag_rows, t.tag)
		table.insert(tags, { t.tag, t.count, set and #set or "" })
		table.insert(names, t.tag)
	end
	ctx.set_rows("tagsum", tags)
	local selected = nil
	for i, t in ipairs(tag_rows) do
		selected = t == current and i or selected
	end
	ctx.at("tagsum").selected = selected
	offer("sendtag", NO_TAG, names)

	local list = Tg.list()
	local rows = {}
	for i, n in ipairs(list) do
		rows[i] = { i, n }
	end
	list_rows = list
	ctx.set_rows("sendlist", rows)
	ctx.at("sendlist").selected = list_chosen and list[list_chosen] and list_chosen or nil
	offer("sendto", NO_ONE, list)
	local others = {}
	for _, n in ipairs(L.characters()) do
		if not position(list, n) then
			table.insert(others, n)
		end
	end
	offer("listlogged", NO_ONE, others)

	ctx.at("fromyes").enabled = pending ~= nil
	local pack = T.pack_rules(ctx.get("TagPacks"))[1]
	ctx.at("packtag").value = pack and pack.words or ""
	ctx.at("packno").value = pack and tostring(pack.pack) or ""
	local tag = current
	if tag then
		task.spawn(function()
			local _, checks = checklist(tag)
			if tag == current then
				ctx.set_rows("checks", checks)
				ctx.status("tagstate", pending and ("To tag " .. pending.tag .. ": " .. Sets.names_text(pending.names))
					or (Tg.set_of(tag) and ("Set " .. tag .. ": " .. Sets.names_text(Tg.set_of(tag)))
						or ("No set is saved for " .. tag .. ".")))
			end
		end)
	end
end

---------------------------------------------------------------------------------------------------
-- What the window does. Each answers whether the event was its own.

function U.changed(id, value)
	local slot = string.match(id, "^tagpick_(%a+)$")
	if slot then
		picking[slot] = value == true or nil
		ticks[slot] = {}
		ctx.refresh()
		return true
	end
	return false
end

function U.selected(id, row)
	if id == "tagsum" then
		current = tag_rows[row]
		if pending and pending.tag ~= current then
			pending = nil
		end
		U.refresh()
	elseif id == "sendlist" then
		list_chosen = row
	else
		return false
	end
	return true
end

function U.clicked(id)
	local verb, slot = string.match(id, "^(tag%a+)_(%a+)$")
	if verb == "tagadd" or verb == "tagcut" or verb == "tagall" then
		local tag = ctx.at("tagname_" .. slot).value
		local entries = verb == "tagall" and ctx.shown(slot) or targets(slot)
		ticks[slot] = {}
		tag_entries(tag, entries, verb ~= "tagcut")
	elseif id == "saveset" or id == "fromset" then
		local tag = current
		if tag == nil then
			say("choose a tag in the list first")
		else
			task.spawn(function()
				if id == "saveset" then
					save_set(tag)
				else
					from_set(tag)
				end
			end)
		end
	elseif id == "fromyes" then
		confirm()
	elseif id == "packset" then
		local tag, n = Tg.clean_tag(ctx.at("packtag").value), tonumber(ctx.at("packno").value)
		say("%s", ctx.set("TagPacks", tag and n and n >= 1 and (tag .. "=" .. math.floor(n)) or ""))
	elseif id == "sendcheck" or id == "sendgo" or id == "sendrest" then
		local tag, who = ctx.at("sendtag").value, ctx.at("sendto").value
		task.spawn(function()
			act_on(id == "sendcheck" and "check" or "send", tag, who, id == "sendrest")
		end)
	elseif id == "sendstop" then
		stop()
	elseif id == "listadd" then
		local typed = ctx.at("listname").value or ""
		list_add(typed ~= "" and typed or ctx.at("listlogged").value)
		ctx.at("listname").value = ""
	elseif id == "listremove" then
		list_remove(list_chosen and list_rows[list_chosen])
		list_chosen = nil
	elseif id == "listup" or id == "listdown" then
		list_move(list_chosen and list_rows[list_chosen], id == "listup" and -1 or 1)
	else
		return false
	end
	return true
end

---------------------------------------------------------------------------------------------------
-- The commands.

U.USAGE = "tag|untag <tag> <words> | tags | checklist [<tag> | save <tag> | tag <tag> | confirm] | sendlist [add|remove <name>] | check|send <tag> <character>|next [rest] | send stop"

local function tag_words(verb, tag, words)
	L.wait()
	tag_entries(tag, L.find(words, ctx.set_name), verb == "tag")
end

function U.command(w, words)
	local tail = function(from)
		return table.concat(words, " ", from)
	end
	if w == "tag" or w == "untag" then
		if words[3] == nil then
			say("/inv %s <tag> <words of the item's name>", w)
		else
			local tag, what = words[2], tail(3)
			task.spawn(function()
				tag_words(w, tag, what)
			end)
		end
	elseif w == "tags" then
		Tg.sync()
		local all = Tg.all()
		for _, t in ipairs(all) do
			local set = Tg.set_of(t.tag)
			say("%s: %d tagged%s", t.tag, t.count, set and (", set of " .. #set) or "")
		end
		if #all == 0 then
			say("no item is tagged")
		end
	elseif w == "checklist" then
		local verb = string.lower(words[2] or "")
		if verb == "confirm" then
			confirm()
		elseif (verb == "save" or verb == "tag") and words[3] then
			local tag = Tg.clean_tag(tail(3))
			task.spawn(function()
				if verb == "save" then
					save_set(tag)
				else
					from_set(tag)
				end
			end)
		else
			Tg.sync()
			local only = words[2] and Tg.clean_tag(tail(2))
			task.spawn(function()
				local any = false
				for _, t in ipairs(Tg.all()) do
					if (only == nil and Tg.set_of(t.tag)) or t.tag == only then
						any = true
						for _, line in ipairs((checklist(t.tag))) do
							say("%s", line)
						end
					end
				end
				if not any then
					say("no set is saved%s", only and (" for " .. only) or "")
				end
			end)
		end
	elseif w == "sendlist" then
		local verb = string.lower(words[2] or "")
		if verb == "add" and words[3] then
			list_add(tail(3))
		elseif verb == "remove" and words[3] then
			list_remove(tail(3))
		else
			Tg.sync()
			local list = Tg.list()
			for i, n in ipairs(list) do
				say("%d. %s", i, n)
			end
			if #list == 0 then
				say("the send list is empty: /inv sendlist add <full name>")
			end
		end
	elseif w == "send" or w == "check" then
		if w == "send" and string.lower(words[2] or "") == "stop" then
			stop()
		elseif words[3] == nil then
			say("/inv %s <tag> <character>|next", w)
		else
			local tag, last = words[2], #words
			local rest = last > 3 and string.lower(words[last]) == "rest"
			local name = table.concat(words, " ", 3, rest and last - 1 or last)
			task.spawn(function()
				act_on(w, tag, name, rest)
			end)
		end
	else
		return false
	end
	return true
end

---------------------------------------------------------------------------------------------------
-- Receiving.

function U.item_added(id)
	if ctx.get("TagPacks") ~= "" then
		arrived[id] = true
	end
end

-- Move one arrived item to its tag's pack, when that pack has room (inside the work task).
-- Answers whether it moved one (or tried).
function U.step()
	local id = next(arrived)
	if id == nil or engine.running() then
		return false
	end
	arrived[id] = nil
	local it = held()[id]
	local rule = T.pack_rules(ctx.get("TagPacks"))[1]
	if it == nil or rule == nil or rule.pack < 1 then
		return false
	end
	Tg.sync()
	local pack = game.inventory.packs()[rule.pack + 1]
	if pack == nil or not Tg.has(id, Tg.clean_tag(rule.words)) or it.container == pack.id or it.class == "Container"
		or it.wielder == game.player.id or (pack.used or 0) >= (pack.capacity or 0) then
		return false
	end
	local name = it.name
	local ok, why = pawait(items.move(id, pack.id))
	print(ok and string.format("put %s in side pack %d", name, rule.pack)
		or string.format("putting %s in side pack %d: %s", name, rule.pack, tostring(why)))
	return true
end

-- The items TagPacks moves, which the pack rules leave alone.
function U.pack_skips(skip)
	local rule = T.pack_rules(ctx.get("TagPacks"))[1]
	local out = table.clone(skip)
	if rule then
		for id in pairs(Tg.ids(Tg.clean_tag(rule.words))) do
			out[id] = true
		end
	end
	return out
end

function U.enter()
	pending, current, list_chosen = nil, nil, nil
	picking, ticks, arrived = {}, { browse = {}, find = {} }, {}
	Tg.enter(session.info().world or "unknown", game.player.name)
end

-- Stacked item names seen by a scan.
function U.seen_stacks(names)
	Tg.note_stacks(names)
end

function U.start(context)
	ctx = context
	engine = Send.new({
		game = game,
		trade = trade,
		act = act,
		pawait = pawait,
		tags = Tg,
		sleep = task.sleep,
		clock = os.clock,
		say = function(line)
			ctx.say("%s", line)
		end,
		progress = progress,
		setting = ctx.get,
		world = function()
			return session.info().world or "unknown"
		end,
		peers = function(data)
			return host.has("peers.local") and (pcall(peers.send, Send.CHANNEL, data)) or false
		end,
	})

	local function receive()
		if engine.waiting() then
			engine.receive()
		end
	end
	task.every(250, receive)
	on("chat.line", function(e)
		engine.line(e.text, e.type)
	end)
	on("peers.message", function(e)
		local d = e.data
		if type(d) ~= "table" then
			return
		end
		if e.channel == Send.CHANNEL then
			task.spawn(function()
				Tg.sync()
				engine.heard(e.from, d)
			end)
		elseif e.channel == "inventory" and d.tags and d.world == session.info().world then
			Tg.sync()
			ctx.refresh()
		end
	end)
end

return U
