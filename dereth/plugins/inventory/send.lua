-- Sending a tag's items to another of the player's characters, through the game's trade window,
-- and receiving them.
--
-- The items are traded themselves, never a pack. The server moves a trade whole or not at all. The
-- sender accepts only when its side of the window holds exactly the agreed items and the other side
-- nothing. The receiver accepts by itself only when the setting is on, the partner is on the list,
-- and the window holds exactly the ids the sender said it would offer.
--
-- A trade is opened only from `send`, which the player's click or command calls. Nothing the other
-- client says starts a trade or adds an item.
--
-- All that touches the game comes in `env`, so the whole of it runs against a stand-in world:
--   game, trade, act, peers(data), pawait, sleep(ms), clock(), say(line), progress(line),
--   tags (tags.lua), world(), setting(name)

local M = {}

M.CHANNEL = "send"
-- The most items in one exchange.
M.BATCH = 20
-- How near the receiver stands, metres: the game closes a trade past 5.
M.REACH = 4
-- How long the other side has to accept, and a trade's other waits, seconds.
local ACCEPT_WAIT, OPEN_WAIT, STEP_WAIT, REPLY_WAIT = 120, 10, 5, 2
local RETRIES, RETRY_AFTER = 3, 3000
-- The chat type of the server's short notices, which say why a trade was turned down.
local NOTICE = 0x1A
local ATTUNED, CAPACITY_USED = 114, 5

local function contains(list, v)
	for _, x in ipairs(list or {}) do
		if x == v then
			return true
		end
	end
	return false
end

-- Whether two lists of ids hold exactly the same, each once.
local function same(a, b)
	if #a ~= #b then
		return false
	end
	local seen = {}
	for _, x in ipairs(a) do
		seen[x] = true
	end
	for _, x in ipairs(b) do
		if not seen[x] then
			return false
		end
		seen[x] = nil
	end
	return true
end

-- A peer's list of ids, when it is one: 1 to BATCH whole numbers, each once.
local function ids_of(v)
	if type(v) ~= "table" or #v < 1 or #v > M.BATCH then
		return nil
	end
	local n, seen = 0, {}
	for k, id in pairs(v) do
		n = n + 1
		if type(k) ~= "number" or type(id) ~= "number" or id % 1 ~= 0 or id <= 0 or seen[id] then
			return nil
		end
		seen[id] = true
	end
	return n == #v and v or nil
end

function M.new(env)
	local game, trade = env.game, env.trade
	local S = {}

	-- The send under way: { stop, target, opened, health }.
	local run = nil
	-- What the other clients answered: "room"/"got" by character.
	local replies = {}
	-- The server's notices: { at, text }.
	local notices = {}
	-- The offer another of the player's characters said it would make.
	local offer = nil
	local accepting = false

	local function me()
		return game.player.name
	end

	local function held()
		local out = {}
		for _, it in ipairs(game.inventory.items()) do
			out[it.id] = it
		end
		return out
	end

	local function tell(to, data)
		data.to, data.world = to, env.world()
		return env.peers(data)
	end

	-- The character of exactly that name in sight, when it is a player.
	local function player_named(name)
		for _, o in ipairs(game.world:find({ name = name })) do
			if o.name == name and o.class == "Player" and o.id ~= game.player.id then
				return o
			end
		end
		return nil
	end

	local function fighting()
		local mode = game.player.combat_mode
		return mode ~= nil and mode ~= 1
	end

	local function health()
		local h = game.player.health
		return h and h.current or nil
	end

	local function free_slots()
		local n = 0
		for _, p in ipairs(game.inventory.packs()) do
			n = n + math.max(0, (p.capacity or 0) - (p.used or 0))
		end
		return n
	end

	-- The burden the character can still take: it may carry three times its capacity.
	local function spare_burden()
		local used, load = game.player_int(CAPACITY_USED), game.player.burden
		if used == nil or load == nil or used <= 0 or load <= 0 then
			return nil
		end
		return math.floor(used * (3 / load - 1))
	end

	local function notice_since(at, ...)
		for i = #notices, 1, -1 do
			local n = notices[i]
			if n.at < at then
				break
			end
			for _, want in ipairs({ ... }) do
				if string.find(string.lower(n.text), want, 1, true) then
					return n.text
				end
			end
		end
		return nil
	end

	local function wait_for(seconds, what)
		local until_ = env.clock() + seconds
		while true do
			local got = what()
			if got then
				return got
			end
			if env.clock() >= until_ then
				return nil
			end
			env.sleep(100)
		end
	end

	-- Why an item cannot be traded, or nil (inside a task: it may be appraised first).
	local function why_not(it, packs)
		if packs[it.id] or it.class == "Container" then
			return "a container"
		end
		if it.wielder == game.player.id then
			return "worn"
		end
		if it.mark == "keep" then
			return "marked Keep"
		end
		if not it.appraised then
			env.pawait(env.act.appraise(it.id))
			env.sleep(250)
			local again = held()[it.id]
			if again == nil or not again.appraised then
				return "not appraised, so it may be attuned"
			end
			it = again
		end
		if (it:int(ATTUNED) or 0) > 0 then
			return "attuned"
		end
		return nil
	end

	-- What a send of `tag` to `name` would do, trading nothing (inside a task):
	-- { problem } when none can be, else { target, distance, go = { id, ... }, names, burden,
	-- stay = { { name, why } }, peer = { free, burden, auto } or nil, short = why there is no room }.
	function S.check(tag, name)
		if game.player.id == nil then
			return { problem = "not in the world" }
		end
		if not contains(env.tags.list(), name) then
			return { problem = name .. " is not on your send list" }
		end
		if name == me() then
			return { problem = "that is this character" }
		end
		local o = player_named(name)
		if o == nil then
			return { problem = name .. " is not in sight" }
		end
		local d = o:distance()
		if d == nil or d > M.REACH then
			return { problem = string.format("%s is %s away: stand within %d m", name,
				d and string.format("%.1f m", d) or "an unknown distance", M.REACH) }
		end
		if fighting() then
			return { problem = "you are in combat stance: go to peace first" }
		end
		local info = trade.info()
		if info and info.partner then
			return { problem = "a trade is already open with " .. (info.partner_name or "someone") }
		end
		local packs = {}
		for _, p in ipairs(game.inventory.packs()) do
			packs[p.id] = true
		end
		local out = { target = o.id, distance = d, go = {}, names = {}, burden = 0, stay = {} }
		local tagged = {}
		for _, it in ipairs(game.inventory.items()) do
			if env.tags.has(it.id, tag) then
				table.insert(tagged, it.id)
			end
		end
		for _, id in ipairs(tagged) do
			local it = held()[id]
			if it ~= nil then
				local why = why_not(it, packs)
				it = held()[id] or it
				if why then
					table.insert(out.stay, { name = it.name, why = why })
				else
					table.insert(out.go, id)
					out.names[id] = it.name
					out.burden = out.burden + (it.burden or 0)
				end
			end
		end
		replies[name] = nil
		if tell(name, { kind = "room?" }) then
			out.peer = wait_for(REPLY_WAIT, function()
				local r = replies[name]
				return r and r.room
			end)
		end
		local p = out.peer
		if p and p.combat then
			return { problem = name .. " is in combat stance" }
		elseif p and p.trading then
			return { problem = name .. " is already trading" }
		end
		if p and p.free < #out.go then
			out.short = string.format("%s has %d free slots; %d items to send", name, p.free, #out.go)
		elseif p and p.burden and p.burden < out.burden then
			out.short = string.format("%s can carry %d more burden; the items weigh %d", name, p.burden, out.burden)
		end
		return out
	end

	-- The lines that tell what `check` found.
	function S.report(name, r)
		if r.problem then
			return { r.problem }
		end
		local lines = { string.format("%d to send to %s (%.1f m away)", #r.go, name, r.distance) }
		for _, s in ipairs(r.stay) do
			table.insert(lines, string.format("cannot go: %s (%s)", s.name, s.why))
		end
		if r.short then
			table.insert(lines, r.short)
		elseif r.peer == nil then
			table.insert(lines, name .. " did not answer: room unknown, and you accept by hand there")
		elseif not r.peer.auto then
			table.insert(lines, string.format("%s has room (%d free slots); you accept by hand there", name, r.peer.free))
		else
			table.insert(lines, string.format("%s has room (%d free slots) and accepts by itself", name, r.peer.free))
		end
		return lines
	end

	local function close()
		if run and run.opened then
			-- Marked first: Stop calls this too, and the send may be over when the close is answered.
			run.opened = false
			local info = trade.info()
			-- Only the trade this send opened: another partner's is left alone.
			if info and (info.partner == nil or info.partner == run.target) then
				env.pawait(trade.close())
			end
		end
	end

	-- Why the send must stop now, or nil.
	local function trouble()
		if run.stop then
			return "stopped"
		end
		if fighting() then
			return "a fight started"
		end
		local h = health()
		if h and run.health and h < run.health then
			return "you were hurt"
		end
		return nil
	end

	local function window()
		local info = trade.info()
		if info == nil or info.partner ~= run.target then
			return nil
		end
		return info
	end

	-- Open a trade with the target (or use the one this send already has). Answers nil, or
	-- "busy", or why not.
	local function open()
		local info = trade.info()
		if info and info.partner then
			if run.opened and info.partner == run.target then
				return nil
			end
			return "another trade is open"
		end
		local from = env.clock()
		local ok, why = env.pawait(trade.open(run.target))
		if not ok then
			if notice_since(from, "busy") then
				return "busy"
			end
			return "the trade did not open: " .. tostring(why)
		end
		run.opened = true
		if not wait_for(OPEN_WAIT, window) then
			if notice_since(from, "busy") then
				return "busy"
			end
			return "the trade did not open" .. (notice_since(from, "trade") and (": " .. notice_since(from, "trade")) or "")
		end
		return nil
	end

	-- One exchange of the items `ids`. Answers nil when they have left, "busy", or why not.
	local function exchange(name, ids, peer)
		local why = trouble() or open()
		if why then
			return why
		end
		-- After a finished exchange the server empties the window.
		if not wait_for(STEP_WAIT, function()
			local i = window()
			return i and #i.mine == 0 and #i.theirs == 0
		end) then
			return "the trade window was not empty"
		end
		local from = env.clock()
		for n, id in ipairs(ids) do
			env.progress(string.format("putting %d of %d in the window", n, #ids))
			why = trouble()
			if why then
				return why
			end
			local i = window()
			if i == nil then
				return name .. " left the trade"
			end
			if #i.theirs > 0 then
				return name .. " put something in the window"
			end
			local ok, no = env.pawait(trade.add(id))
			if not ok then
				return "the window would not take an item: " .. tostring(no)
			end
			if not wait_for(STEP_WAIT, function()
				local w = window()
				return w and contains(w.mine, id)
			end) then
				return "an item did not show in the window"
			end
		end
		if peer and peer.auto then
			tell(name, { kind = "offer", ids = ids })
		end
		why = trouble()
		if why then
			return why
		end
		local i = window()
		if i == nil then
			return name .. " left the trade"
		end
		if #i.theirs > 0 then
			return name .. " put something in the window"
		end
		if not same(i.mine, ids) then
			return "the window does not hold exactly what was agreed"
		end
		local ok, no = env.pawait(trade.accept())
		if not ok then
			return "could not accept: " .. tostring(no)
		end
		env.progress(peer and peer.auto and ("waiting for " .. name .. " to accept")
			or ("Accept on " .. name .. "'s screen"))
		if not (peer and peer.auto) then
			env.say("Accept on " .. name .. "'s screen")
		end
		local deadline, cleared_at = env.clock() + ACCEPT_WAIT, nil
		while true do
			local now_held, left = held(), 0
			for _, id in ipairs(ids) do
				if now_held[id] then
					left = left + 1
				end
			end
			if left == 0 then
				return nil
			end
			why = trouble()
			if why then
				return why
			end
			local w = window()
			if w and #w.theirs == 0 and same(w.mine, ids) and w.accepted then
				cleared_at = nil
				if env.clock() >= deadline then
					return name .. " did not accept in time"
				end
			else
				-- The items leave a moment after the window empties: wait before judging.
				cleared_at = cleared_at or env.clock()
				if w and #w.theirs > 0 then
					return name .. " put something in the window"
				end
				if env.clock() - cleared_at >= 1.5 then
					if w and #w.mine > 0 and not same(w.mine, ids) then
						return "the window changed"
					end
					local no_room = notice_since(from, "free slots", "encumbered")
					if no_room then
						return no_room
					end
					if notice_since(from, "busy") then
						return "busy"
					end
					if w == nil then
						return name .. " left the trade"
					end
					return "the trade was turned down"
				end
			end
			env.sleep(100)
		end
	end

	function S.running()
		return run ~= nil
	end

	-- Stop the send under way, closing its trade at once.
	function S.stop()
		if run == nil then
			return false
		end
		run.stop = true
		close()
		return true
	end

	local function names_of(ids, names)
		local out = {}
		for _, id in ipairs(ids) do
			table.insert(out, names[id] or "?")
		end
		return table.concat(out, ", ")
	end

	local function go(tag, name, rest)
		local r = S.check(tag, name)
		local function finish(line)
			env.progress(line)
			env.say(line)
		end
		if r.problem then
			return finish(r.problem)
		end
		for _, line in ipairs(S.report(name, r)) do
			env.say(line)
		end
		if #r.go == 0 then
			return finish("nothing tagged " .. tag .. " can be sent")
		end
		if r.short then
			return finish("not sent: " .. r.short)
		end
		if #r.stay > 0 and not rest then
			return finish(string.format("nothing sent: %d cannot go. Send the rest with Send the rest (/inv send %s %s rest)",
				#r.stay, tag, name))
		end
		run.target, run.health = r.target, health()
		local all, sent, why = r.go, {}, nil
		local at, tries = 1, 0
		while at <= #all and not why do
			local ids = { table.unpack(all, at, math.min(at + M.BATCH - 1, #all)) }
			local failed = exchange(name, ids, r.peer)
			-- Stop closes the trade at once, and that is then the reason, whatever was being waited for.
			if failed and run.stop then
				failed = "stopped"
			end
			if failed == nil then
				for _, id in ipairs(ids) do
					table.insert(sent, id)
				end
				at, tries = at + #ids, 0
			elseif failed == "busy" and tries < RETRIES then
				tries = tries + 1
				tell(name, { kind = "cancel" })
				close()
				env.progress(string.format("busy: trying again (%d of %d)", tries, RETRIES))
				env.sleep(RETRY_AFTER)
				why = trouble()
				if not why then
					-- Everything again: the receiver, the items and the room.
					local again = S.check(tag, name)
					if again.problem then
						why = again.problem
					elseif again.short then
						why = again.short
					elseif again.target ~= r.target then
						why = name .. " is not the same character"
					else
						for i = at, #all do
							if not contains(again.go, all[i]) then
								why = (r.names[all[i]] or "an item") .. " can no longer go"
							end
						end
						r.peer = again.peer
					end
				end
			else
				why = failed == "busy" and "still busy" or failed
				tell(name, { kind = "cancel" })
			end
		end
		close()
		local line = string.format("Sent %d of %d to %s", #sent, #all, name)
		if why then
			local left = { table.unpack(all, at) }
			line = string.format("%s: %s. Still here: %s", line, why, names_of(left, r.names))
		end
		if r.peer and r.peer.auto and #sent > 0 then
			local got = wait_for(REPLY_WAIT, function()
				local x = replies[name]
				if x == nil or x.got == nil then
					return nil
				end
				for _, id in ipairs(sent) do
					if not x.got[id] then
						return nil
					end
				end
				return true
			end)
			line = line .. (got and " (seen to arrive)" or " (arrival not confirmed: look there)")
		end
		finish(line)
	end

	-- Send the items tagged `tag` to `name` (inside a task); `rest`: send what can go when some
	-- cannot. Only the player's click or command calls this.
	function S.send(tag, name, rest)
		if run ~= nil then
			return env.say("a send is under way: Stop it first")
		end
		run, offer = { stop = false, opened = false }, nil
		local ok, err = pcall(go, tag, name, rest)
		if not ok then
			pcall(close)
			env.say("the send failed: " .. tostring(err))
		end
		run = nil
	end

	---------------------------------------------------------------------------------------------
	-- The receiving side, and what the clients say to each other.

	function S.line(text, kind)
		if kind == NOTICE then
			table.insert(notices, { at = env.clock(), text = text })
			if #notices > 20 then
				table.remove(notices, 1)
			end
		end
	end

	-- A peer message: data, checked; nothing in it opens a trade or adds an item.
	function S.heard(from, d)
		if type(d) ~= "table" or type(from) ~= "string" or from == "" or #from > 64 or d.world ~= env.world()
			or d.to ~= me() then
			return
		end
		if d.kind == "room?" then
			local t = trade.info()
			tell(from, { kind = "room", free = free_slots(), burden = spare_burden(),
				combat = fighting(), trading = t ~= nil and t.partner ~= nil,
				auto = env.setting("AcceptFromMyCharacters") == true and contains(env.tags.list(), from) })
		elseif d.kind == "room" then
			if type(d.free) == "number" and (d.burden == nil or type(d.burden) == "number") then
				replies[from] = replies[from] or {}
				replies[from].room = { free = d.free, burden = d.burden, auto = d.auto == true,
					combat = d.combat == true, trading = d.trading == true }
			end
		elseif d.kind == "offer" then
			local ids = ids_of(d.ids)
			if ids and run == nil then
				offer = { from = from, ids = { table.unpack(ids) }, until_ = env.clock() + ACCEPT_WAIT + 30 }
			end
		elseif d.kind == "cancel" then
			if offer and offer.from == from then
				offer = nil
			end
		elseif d.kind == "got" then
			local ids = ids_of(d.ids)
			if ids then
				replies[from] = replies[from] or {}
				replies[from].got = replies[from].got or {}
				for _, id in ipairs(ids) do
					replies[from].got[id] = true
				end
			end
		end
	end

	-- Whether the window holds exactly what was said, from the partner said, who has accepted.
	local function as_offered()
		if offer == nil or env.clock() > offer.until_ or run ~= nil
			or env.setting("AcceptFromMyCharacters") ~= true then
			return false
		end
		env.tags.sync()
		local i = trade.info()
		if i == nil or i.partner == nil or i.partner_name ~= offer.from or not contains(env.tags.list(), offer.from) then
			return false
		end
		local o = game.world:get(i.partner)
		return o ~= nil and o.name == offer.from and o.class == "Player" and #i.mine == 0
			and same(i.theirs, offer.ids) and i.partner_accepted == true and not i.accepted
	end

	function S.waiting()
		return offer ~= nil and not accepting
	end

	-- Accept an offer that is as it was said (inside a task).
	function S.receive()
		if accepting or not as_offered() then
			return
		end
		accepting = true
		local from, ids = offer.from, offer.ids
		local ok, err = pcall(function()
			-- Looked at again just before accepting.
			if not as_offered() then
				return
			end
			offer = nil
			local done, why = env.pawait(trade.accept())
			if not done then
				env.say(string.format("could not accept %s's trade (%s): accept it by hand", from, tostring(why)))
				return
			end
			local arrived = {}
			wait_for(STEP_WAIT * 2, function()
				local now_held = held()
				arrived = {}
				for _, id in ipairs(ids) do
					if now_held[id] then
						table.insert(arrived, id)
					end
				end
				return #arrived == #ids
			end)
			if #arrived > 0 then
				tell(from, { kind = "got", ids = arrived })
			end
			env.say(string.format("received %d of %d from %s", #arrived, #ids, from))
		end)
		accepting = false
		if not ok then
			env.say("receiving failed: " .. tostring(err))
		end
	end

	return S
end

return M
