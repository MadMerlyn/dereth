local W = require("world")

local cases, failed, current = 0, 0, nil

local function check(ok, what, w)
	if not ok then
		failed += 1
		print("FAIL " .. current .. ": " .. what)
		for _, line in ipairs(w and w.said or {}) do
			print("FAIL    said " .. line)
		end
	end
end

local function case(name, fn)
	current = name
	cases += 1
	local ok, err = pcall(fn)
	if not ok then
		failed += 1
		print("FAIL " .. name .. ": " .. tostring(err))
	end
end

-- Nothing moved and nothing was accepted by the sender.
local function untouched(w, n)
	check(#w.a.items == n and #w.b.items == 0, "nothing should move", w)
end

case("a plain send goes and is seen to arrive", function()
	local w = W.new()
	w:hub(10)
	w:send()
	check(#w.a.items == 0 and #w.b.items == 10, "all ten move", w)
	check(w:heard("Sent 10 of 10 to Brin (seen to arrive)"), "says so", w)
	check(w:count("Brin open") == 0 and w:count("Brin add") == 0, "the receiver only accepts", w)
	check(w:count("Ayla close") == 1, "the trade is closed", w)
end)

case("an attuned item among ten", function()
	local w = W.new()
	local items = w:hub(10)
	items[4].ints[114] = 1
	w:send()
	untouched(w, 10)
	check(w:heard("cannot go: Gem 4 (attuned)"), "names it", w)
	check(w:count("Ayla open") == 0, "no trade without the player's say", w)
	w:send(true)
	check(#w.a.items == 1 and #w.b.items == 9, "the rest go when asked", w)
end)

case("worn, Keep, a container and one not appraised stay", function()
	local w = W.new()
	local items = w:hub(5)
	items[1].wielder = w.a.id
	items[2].mark = "keep"
	items[3].class = "Container"
	items[4].appraised = false
	w.a.no_appraisal = true
	w:send(true)
	check(#w.b.items == 1, "only the fifth goes", w)
	check(w:heard("(worn)") and w:heard("(marked Keep)") and w:heard("(a container)") and w:heard("not appraised"),
		"each says why", w)
end)

case("each refusal before a trade", function()
	local function refused(why, set)
		local w = W.new()
		w:hub(2)
		set(w)
		w:send()
		untouched(w, 2)
		check(w:heard(why), "expected " .. why, w)
		check(w:count("Ayla open") == 0, "no trade for " .. why, w)
	end
	refused("is not on your send list", function(w)
		w.a.list = { "Ayla" }
	end)
	refused("is not in sight", function(w)
		w.a.sights = false
	end)
	refused("is not in sight", function(w)
		w.b.class = "Creature"
	end)
	refused("9.0 m away", function(w)
		w.distance = 9
	end)
	refused("you are in combat stance", function(w)
		w.a.combat = 2
	end)
	refused("Brin is in combat stance", function(w)
		w.b.combat = 2
	end)
	refused("Brin is already trading", function(w)
		w.b.engine.heard("Ayla", { kind = "nothing" })
		w.b.trade.info = function()
			return { partner = 99, mine = {}, theirs = {} }
		end
	end)
	refused("has 1 free slots", function(w)
		w.b.free = 1
	end)
	refused("more burden", function(w)
		w.b.burden, w.b.load = 2999, 0.9999
		w.a.items[1].burden = 500000
	end)
end)

case("a name not on the list, or only part of one", function()
	local w = W.new()
	w:hub(1)
	w.a.engine.send("hub", "Bri", false)
	untouched(w, 1)
	check(w:heard("Bri is not on your send list"), "refused", w)
end)

case("someone else's trade is left alone", function()
	local w = W.new()
	w:hub(2)
	w.b.trade.open(w.a.id)
	w:send()
	untouched(w, 2)
	check(w:heard("a trade is already open with Brin"), "says so", w)
	check(w:count("Ayla open") == 0 and w:count("Ayla close") == 0, "neither opened over nor closed", w)
end)

case("main pack full, side packs free", function()
	local w = W.new()
	w:hub(3)
	w.b.free = 3
	w:send()
	check(#w.b.items == 3, "the side pack's room counts", w)
end)

case("two batches", function()
	local w = W.new()
	w:hub(25)
	w:send()
	check(#w.b.items == 25 and w.exchanges == 2, "20 and 5", w)
	check(w:count("Ayla open") == 1, "one window for both", w)
	check(w:heard("Sent 25 of 25 to Brin (seen to arrive)"), "says so", w)
end)

case("the receiver fills halfway", function()
	local w = W.new()
	w:hub(25)
	w.hooks.after_exchange = function()
		w.b.free = 2
	end
	w:send()
	check(#w.b.items == 20 and #w.a.items == 5, "the first batch only, whole", w)
	check(w:heard("Sent 20 of 25"), "says how many", w)
	check(w:heard("free slots"), "says why", w)
	check(w:heard("Still here: Gem"), "says what stayed", w)
end)

case("the receiver walks off halfway", function()
	local w = W.new()
	w:hub(8)
	w.hooks.after_add = function(c, n)
		if c == w.a and n == 4 then
			w:close()
		end
	end
	w:send()
	untouched(w, 8)
	check(w:heard("Sent 0 of 8"), "nothing", w)
	check(w:count("Ayla accept") == 0, "never accepted", w)
end)

case("busy, then ready", function()
	local w = W.new()
	w:hub(5)
	w.busy = 1
	w:send()
	check(#w.b.items == 5, "goes on the second try", w)
	check(w:count("Ayla open") == 2, "the trade is opened again", w)
end)

case("busy every time", function()
	local w = W.new()
	w:hub(5)
	w.busy = 99
	w:send()
	untouched(w, 5)
	check(w:count("Ayla open") == 4, "the first try and three more", w)
	check(w:heard("still busy"), "says why", w)
end)

case("Stop while loading", function()
	local w = W.new()
	w:hub(8)
	w.hooks.after_add = function(c, n)
		if c == w.a and n == 3 then
			w.a.engine.stop()
		end
	end
	w:send()
	untouched(w, 8)
	check(w:heard("stopped"), "says so", w)
	check(w:count("Ayla close") >= 1 and w:count("Ayla accept") == 0, "closed, not accepted", w)
	check(not w.a.engine.running(), "over", w)
end)

case("a fight starts", function()
	local w = W.new()
	w:hub(4)
	w.hooks.after_add = function(c, n)
		if c == w.a and n == 2 then
			w.a.combat = 2
		end
	end
	w:send()
	untouched(w, 4)
	check(w:heard("a fight started"), "says so", w)
end)

case("an item added after the sender's accept", function()
	local w = W.new()
	w:hub(3)
	local extra = w:give(w.a, "Heirloom")
	w.b.auto = false
	w.hooks.after_accept = function(c)
		if c == w.a then
			w:put(w.a, extra.id)
		end
	end
	w:send()
	untouched(w, 4)
	check(w:heard("the window changed"), "says so", w)
	check(w:count("Brin accept") == 0, "not accepted", w)
end)

case("an item swapped after the sender's accept: the receiver does not accept", function()
	local w = W.new()
	w:hub(3)
	local junk = w:give(w.a, "Pebble")
	w.hooks.after_accept = function(c)
		if c == w.a then
			local offer = w:offer(w.a)
			offer[1] = junk.id
		end
	end
	w:send()
	untouched(w, 4)
	check(w:count("Brin accept") == 0, "not accepted", w)
end)

case("something on the receiver's own side", function()
	local w = W.new()
	w:hub(3)
	local mine = w:give(w.b, "Apple")
	local put = false
	w.hooks.after_add = function(c, n)
		if c == w.a and n == 3 and not put then
			put = true
			w:put(w.b, mine.id)
		end
	end
	w:send()
	check(#w.a.items == 3 and #w.b.items == 1, "nothing moves", w)
	check(w:count("Brin accept") == 0, "not accepted", w)
	check(w:heard("put something in the window"), "says so", w)
end)

case("a partner not on the receiver's list", function()
	local w = W.new()
	w:hub(3)
	w.b.list = { "Brin" }
	w:send()
	untouched(w, 3)
	check(w:count("Brin accept") == 0, "not accepted", w)
	check(w:heard("Accept on Brin's screen") and w:heard("did not accept in time"), "waits for the player", w)
	check(w.clock >= 120, "two minutes", w)
end)

case("the setting off", function()
	local w = W.new()
	w:hub(3)
	w.b.auto = false
	w:send()
	untouched(w, 3)
	check(w:count("Brin accept") == 0, "not accepted", w)
end)

case("a receiver without the plugin, accepting by hand", function()
	local w = W.new()
	w:hub(3)
	w.b.plugin = false
	local accepted = false
	w.hooks.tick = function()
		-- The player clicks accept on the other screen.
		if not accepted and w:count("Ayla accept") == 1 then
			accepted = true
			w.b.trade.accept()
		end
	end
	w:send()
	check(#w.b.items == 3, "all go", w)
	check(w:heard("room unknown"), "says room is unknown", w)
	check(w:heard("Accept on Brin's screen"), "asks for it", w)
	check(not w:heard("seen to arrive") and w:heard("Sent 3 of 3 to Brin"), "says what left", w)
end)

case("forged messages start nothing", function()
	local w = W.new()
	local mine = w:give(w.b, "Apple")
	local function say(d)
		w.b.engine.heard("Ayla", d)
		w:tick(1)
	end
	say({ kind = "offer", world = "Testland", to = "Brin", ids = { mine.id } })
	say({ kind = "offer", world = "Testland", to = "Brin", ids = { 1, 1 } })
	say({ kind = "offer", world = "Testland", to = "Brin", ids = { "x" } })
	say({ kind = "offer", world = "Testland", to = "Brin", ids = {} })
	say({ kind = "open", world = "Testland", to = "Brin", target = 1 })
	say({ kind = "add", world = "Testland", to = "Brin", id = mine.id })
	say({ kind = "accept", world = "Testland", to = "Brin" })
	say("accept")
	check(#w.requests == 0, "no request of any kind: " .. table.concat(w.requests, ", "), w)
end)

case("a forged offer does not let another partner's trade through", function()
	local w = W.new()
	local items = w:hub(2)
	w.b.engine.heard("Mallory", { kind = "offer", world = "Testland", to = "Brin", ids = { items[1].id, items[2].id } })
	w.a.plugin = false
	w:send()
	untouched(w, 2)
	check(w:count("Brin accept") == 0, "the partner is not the one who offered", w)
end)

print(string.format("done %d cases, %d failures", cases, failed))
