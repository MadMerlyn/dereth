-- A stand-in world for send.lua: two characters, a server that keeps the trade and moves the
-- items, each client's view of the window, and the bus between the clients. Time is virtual: a
-- sleep moves the clock and lets the other side act.

local Send = require("send")

local W = {}

local SENDER, RECEIVER = "Ayla", "Brin"

function W.new(opt)
	opt = opt or {}
	local w = { clock = 0, said = {}, progress = {}, requests = {}, hooks = {}, next_id = 100 }

	local function character(name, id)
		return { name = name, id = id, items = {}, list = { SENDER, RECEIVER }, auto = true, combat = 1,
			health = 100, free = 50, burden = 100, load = 0.1, plugin = true, sights = true }
	end
	local A, B = character(SENDER, 1), character(RECEIVER, 2)
	w.a, w.b = A, B
	local chars = { [SENDER] = A, [RECEIVER] = B }
	w.distance = 2
	w.busy = 0
	-- { sides = { [name] = { offer = {}, accepted = false } } } while a trade is on; `shown` are
	-- the characters whose window is up.
	local trade, shown = nil, {}
	-- What each client's mirror says was accepted, which a cleared window does not reset.
	local mirror = { [SENDER] = {}, [RECEIVER] = {} }

	local function other(c)
		return c == A and B or A
	end

	function w:give(c, name, extra)
		w.next_id += 1
		local it = { id = w.next_id, name = name, class = "Misc", appraised = true, burden = 5, max_stack = 1,
			ints = {}, tags = {} }
		for k, v in pairs(extra or {}) do
			it[k] = v
		end
		function it:int(n)
			return self.ints[n]
		end
		table.insert(c.items, it)
		return it
	end

	local function find(c, id)
		for i, it in ipairs(c.items) do
			if it.id == id then
				return it, i
			end
		end
		return nil
	end

	local function notice(text)
		for _, c in ipairs({ A, B }) do
			if c.engine then
				c.engine.line(text, 0x1A)
			end
		end
	end

	local function side(name)
		return trade.sides[name]
	end

	function w:close()
		trade = nil
		mirror[SENDER], mirror[RECEIVER] = {}, {}
	end

	function w:offer(c)
		return trade and side(c.name).offer or {}
	end

	-- A hand puts an item in `c`'s side of the window: both acceptances are cleared, as the
	-- server clears them.
	function w:put(c, id)
		table.insert(side(c.name).offer, id)
		side(A.name).accepted, side(B.name).accepted = false, false
	end

	local function finalize()
		if w.busy > 0 then
			w.busy -= 1
			notice("You are too busy to complete the trade!")
			side(A.name).offer, side(B.name).offer = {}, {}
			side(A.name).accepted, side(B.name).accepted = false, false
			return
		end
		for _, c in ipairs({ A, B }) do
			local coming = side(other(c).name).offer
			if #coming > c.free then
				notice("Your trading partner does not have enough free slots to complete the trade!")
				side(A.name).offer, side(B.name).offer = {}, {}
				side(A.name).accepted, side(B.name).accepted = false, false
				return
			end
		end
		local moves = {}
		for _, c in ipairs({ A, B }) do
			for _, id in ipairs(side(c.name).offer) do
				local it, i = find(c, id)
				table.remove(c.items, i)
				table.insert(moves, { other(c), it })
			end
		end
		for _, m in ipairs(moves) do
			table.insert(m[1].items, m[2])
			m[1].free -= 1
		end
		w.exchanges = (w.exchanges or 0) + 1
		side(A.name).offer, side(B.name).offer = {}, {}
		side(A.name).accepted, side(B.name).accepted = false, false
		mirror[SENDER], mirror[RECEIVER] = {}, {}
		if w.hooks.after_exchange then
			w.hooks.after_exchange()
		end
	end

	local function promise(ok, why)
		return { ok = ok, why = why }
	end

	local function api(c)
		local me = c
		local log = function(what)
			table.insert(w.requests, me.name .. " " .. what)
		end
		local trade_api = {
			open = function(id)
				log("open")
				if me.combat ~= 1 or other(me).combat ~= 1 then
					notice("You can't trade while in combat mode!")
					return promise(false, "refused")
				end
				shown[me.name], shown[other(me).name] = true, true
				trade = { sides = { [A.name] = { offer = {}, accepted = false },
					[B.name] = { offer = {}, accepted = false } } }
				mirror[SENDER], mirror[RECEIVER] = {}, {}
				return promise(true)
			end,
			add = function(id)
				log("add")
				if trade == nil or find(me, id) == nil then
					return promise(false, "no such item")
				end
				w:put(me, id)
				mirror[SENDER], mirror[RECEIVER] = {}, {}
				if w.hooks.after_add then
					w.hooks.after_add(me, #side(me.name).offer)
				end
				return promise(true)
			end,
			accept = function()
				log("accept")
				if trade == nil then
					return promise(false, "no trade")
				end
				side(me.name).accepted = true
				mirror[me.name].me = true
				mirror[other(me).name].them = true
				if w.hooks.after_accept then
					w.hooks.after_accept(me)
				end
				if trade and side(A.name).accepted and side(B.name).accepted then
					finalize()
				end
				return promise(true)
			end,
			close = function()
				log("close")
				shown[me.name] = false
				w:close()
				return promise(true)
			end,
			info = function()
				if not shown[me.name] then
					return nil
				end
				if trade == nil then
					return { mine = {}, theirs = {}, partner_name = "", accepted = false, partner_accepted = false }
				end
				return { partner = other(me).id, partner_name = other(me).name,
					mine = table.clone(side(me.name).offer), theirs = table.clone(side(other(me).name).offer),
					accepted = mirror[me.name].me == true, partner_accepted = mirror[me.name].them == true }
			end,
		}
		local function object(c2)
			return { id = c2.id, name = c2.name, class = c2.class or "Player",
				distance = function()
					return w.distance
				end }
		end
		local player = setmetatable({}, { __index = function(_, k)
			if k == "name" then
				return me.name
			elseif k == "id" then
				return me.id
			elseif k == "combat_mode" then
				return me.combat
			elseif k == "health" then
				return { current = me.health }
			elseif k == "burden" then
				return me.load
			end
			return nil
		end })
		local game = {
			player = player,
			player_int = function()
				return me.burden
			end,
			inventory = {
				items = function()
					return table.clone(me.items)
				end,
				packs = function()
					-- The main pack is full; the room is in a side pack.
					return { { id = me.id, capacity = 102, used = 102 }, { id = me.id + 10, capacity = me.free, used = 0 } }
				end,
			},
			world = {
				find = function(_, filter)
					local o = other(me)
					if me.sights and o.name == filter.name then
						return { object(o) }
					end
					return {}
				end,
				get = function(_, id)
					return id == other(me).id and object(other(me)) or nil
				end,
			},
		}
		return game, trade_api
	end

	local function engine(c)
		local game, trade_api = api(c)
		c.trade = trade_api
		c.engine = Send.new({
			game = game,
			trade = trade_api,
			act = { appraise = function(id)
				local it = find(c, id)
				if not c.no_appraisal then
					it.appraised = true
				end
				return promise(true)
			end },
			pawait = function(p)
				return p.ok, p.why
			end,
			sleep = function(ms)
				w:tick(ms / 1000)
			end,
			clock = function()
				return w.clock
			end,
			say = function(line)
				table.insert(w.said, c.name .. ": " .. line)
			end,
			progress = function(line)
				table.insert(w.progress, c.name .. ": " .. line)
			end,
			setting = function(name)
				return name == "AcceptFromMyCharacters" and c.auto or nil
			end,
			world = function()
				return "Testland"
			end,
			tags = {
				sync = function() end,
				list = function()
					return table.clone(c.list)
				end,
				has = function(id, tag)
					local it = find(c, id)
					return it ~= nil and it.tags[tag] == true
				end,
			},
			peers = function(data)
				local to = chars[data.to]
				if not (c.plugin and to and to.plugin) then
					return true
				end
				to.engine.heard(c.name, table.clone(data))
				return true
			end,
		})
	end
	engine(A)
	engine(B)

	local inside = false
	function w:tick(seconds)
		w.clock += seconds
		if inside then
			return
		end
		inside = true
		if w.hooks.tick then
			w.hooks.tick()
		end
		if B.plugin and B.engine.waiting() then
			B.engine.receive()
		end
		inside = false
	end

	-- `n` items tagged "hub" for the sender.
	function w:hub(n)
		local out = {}
		for i = 1, n do
			out[i] = w:give(A, "Gem " .. i, { tags = { hub = true } })
		end
		return out
	end

	function w:send(rest)
		A.engine.send("hub", RECEIVER, rest)
	end

	function w:count(what)
		local n = 0
		for _, r in ipairs(w.requests) do
			if r == what then
				n += 1
			end
		end
		return n
	end

	function w:heard(text)
		for _, line in ipairs(w.said) do
			if string.find(line, text, 1, true) then
				return true
			end
		end
		return false
	end

	return w
end

return W
