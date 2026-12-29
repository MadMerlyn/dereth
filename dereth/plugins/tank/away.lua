-- What happens after the character leaves the hunt: recalled out, killed, or taken elsewhere by
-- a teleport that was none of the Tank's doing; the way back and what to do when there is none;
-- stopping and logging out, always saying why.

local S = require("settings")
local patrol = require("patrol")
local bb = require("buffbot")
local feedback = require("feedback")

local M = {}

-- How long after a recall command, spell or item a teleport is taken for it, seconds.
local INTENT = 30
-- At most this many returns in this many seconds, counted over all three causes.
local RETURNS, WINDOW = 3, 30 * 60
-- How long a teleport is waited for to end.
local ARRIVAL_WAIT = 60
-- A moment after landing for the player to show they are here.
local SETTLE = 3
-- The longest a logout waits for an attack to end, seconds.
local LOGOUT_WAIT = 60
-- Lifestone recalls tried, how long each is waited for, and the pause between, seconds.
local RECALL_TRIES, RECALL_WAIT, RECALL_PAUSE = 4, 25, 5
-- A portal this near where a teleport began is what took the character, metres.
local IN_PORTAL = 2.5

M.state = nil -- the return, recall or logout under way
M.pending = nil -- a teleport not yet judged
M.returns = {}
M.preview = nil -- the preset shown and not yet applied
local intent = nil -- when the player last recalled
local acted_at, moved_at, own_at = -math.huge, -math.huge, -math.huge

function M.reset()
	M.state, M.pending, M.returns = nil, nil, {}
	intent, acted_at, moved_at, own_at = nil, -math.huge, -math.huge, -math.huge
end

-- The Tank is about to use something of its own accord: not the player's doing.
function M.own_action()
	own_at = os.clock()
end

-- A teleport of the Tank's own: a recall its journey or route made is not the player's.
function M.forget_recall()
	intent = nil
end

---------------------------------------------------------------------------------------------------
-- What the player did

local function did(recall)
	if os.clock() - own_at > 3 then acted_at = os.clock() end
	if recall then intent = os.clock() end
end

local function carried(id)
	for _, it in ipairs(game.world:find({ inventory = true })) do
		if it.id == id then return it end
	end
end

local function used(m)
	local it = m.fields and carried(m.fields.object)
	local name = it and string.lower(it.name or "") or ""
	did(it ~= nil and (it.class == "Gem" or string.find(name, "recall", 1, true) ~= nil
		or string.find(name, "portal", 1, true) ~= nil))
end

local function cast(m)
	local ok, sp = pcall(magic.spell, m.fields and m.fields.spell_id or 0)
	local name = ok and sp and sp.name or ""
	did(string.find(name, "Recall", 1, true) ~= nil or name == "Lifestone Sending")
end

if host.has("messages") and permissions.has("messages") then
	for _, name in ipairs({ "Character_TeleToLifestone", "Character_TeleToMarketplace", "Character_TeleToPKArena",
		"Character_TeleToPKLArena", "House_TeleToHouse", "House_TeleToMansion",
		"Allegiance_RecallAllegianceHometown" }) do
		messages.on(name, function() did(true) end)
	end
	messages.on("Magic_CastUntargetedSpell", cast)
	messages.on("Magic_CastTargetedSpell", cast)
	messages.on("Inventory_UseEvent", used)
	messages.on("Inventory_UseWithTargetEvent", function() did(false) end)
	-- A spell or item refused recalls nobody.
	messages.on("Item_UseDone", function(m)
		if m.fields and (m.fields.failure_type or 0) ~= 0 then intent = nil end
	end)
end

on("frame.facts", function(e)
	if e.player_input then
		moved_at, acted_at = os.clock(), os.clock()
		-- Moving breaks off a recall: a teleport after it is not known to be one.
		intent = nil
	end
end)

---------------------------------------------------------------------------------------------------
-- Saying why

local function said(p)
	if not p then return nil end
	if p.ns ~= nil and not patrol.block(p) then
		return string.format("%.1f%s %.1f%s", math.abs(p.ns), p.ns < 0 and "S" or "N", math.abs(p.ew),
			p.ew < 0 and "W" or "E")
	end
	return p.cell and string.format("0x%08X (%.0f, %.0f, %.0f)", p.cell, p.x or 0, p.y or 0, p.z or 0) or nil
end
M.said = said

-- Kept with the character, said again at the next login.
function M.remember(why)
	local E = M.E
	local corpse = E.corpse and said(E.corpse.at) or nil
	local died = not corpse and string.find(why, "died", 1, true) and said(E.died_at) or nil
	pcall(function()
		store.character.tank_last_stop = { why = why, at = os.time(), where = said(game.player.position),
			corpse = corpse, died = died }
	end)
end

function M.last_line(last)
	local line = "[Tank] The last run stopped: " .. last.why .. "."
	if last.where then
		line = line .. string.format(" At %s, %s.", last.where, os.date("%m/%d %H:%M", last.at))
	end
	if last.corpse then
		line = line .. " A corpse was left at " .. last.corpse .. "."
	elseif last.died then
		line = line .. " Died at " .. last.died .. "; a corpse may be there."
	else
		line = line .. " No corpse was left."
	end
	return line
end

local function say(text)
	M.E.note("%s", text)
	chat.print("[Tank] " .. text)
end

---------------------------------------------------------------------------------------------------
-- Stopping and logging out

local function log_out()
	local E = M.E
	task.spawn(function()
		local ok, err = false, "this client cannot"
		if session.logout then
			local sent, promise = pcall(session.logout)
			if sent then
				ok, err = pawait(promise)
			else
				err = promise
			end
		end
		if not ok then
			E.note("could not log out: %s", tostring(err))
			chat.print("[Tank] Could not log out (" .. tostring(err) .. "). Tank is stopped.")
		end
	end)
end

local function attacked()
	return feedback.pressure() > 0 or (M.E.hurt_at ~= nil and os.clock() - M.E.hurt_at < 5)
end

local function finish_logout(why)
	M.state = nil
	M.E.stop(why)
	log_out()
end

-- Stop the run, saying why; with `logout`, log out too, once nothing is attacking.
function M.leave(why, logout)
	local E = M.E
	M.remember(why)
	chat.print("[Tank] Stopped: " .. why .. (logout and ". Logging out." or "."))
	E.note("stopped for good: %s", why)
	if not logout then
		M.state = nil
		E.stop(why)
	elseif attacked() and E.running then
		E.trip, E.btrip = nil, nil
		nav.stop()
		M.state = { stage = "logout", why = why, since = os.clock() }
		E.note("under attack: logging out once clear, within %d s", LOGOUT_WAIT)
	else
		finish_logout(why)
	end
end

-- The way back failed: what IfNoReturn says.
function M.cant_return(why)
	local E = M.E
	local choice = S.get("IfNoReturn")
	E.trip, E.btrip, E.hunt_due = nil, nil, false
	nav.stop()
	feedback.stop()
	if choice == "stop" then
		M.leave(why, false)
		return
	end
	say(why .. ". Recalling to the lifestone first.")
	M.state = { stage = "lifestone", why = why, logout = choice == "logout" }
end

local function in_portal_space()
	local info = session.info()
	return info ~= nil and info.portal_space == true
end

-- Wait up to `seconds` for portal space to be `want`.
local function portal_is(want, seconds, A)
	local limit = os.clock() + seconds
	while in_portal_space() ~= want do
		if os.clock() >= limit or M.state ~= A then return false end
		task.sleep(100)
	end
	return true
end

local function lifestone(A)
	local E = M.E
	E.set_state("Recalling")
	local recalled = false
	for try = 1, RECALL_TRIES do
		if M.state ~= A or not E.running then return end
		local h = E.share("health")
		-- Possible: in the world, alive (health unknown counts) and not already in portal space.
		if not (h and h <= 0) and not in_portal_space() then
			E.own_teleport = os.clock() + RECALL_WAIT + 30
			feedback.stop()
			nav.stop()
			if E.can("combat") then pawait(combat.set_mode("peace")) end
			local sent, err = pcall(chat.command, "@ls")
			if not sent then
				E.note("cannot recall: %s", tostring(err))
				break
			end
			if portal_is(true, RECALL_WAIT, A) then
				portal_is(false, ARRIVAL_WAIT, A)
				recalled = true
				break
			end
		end
		if M.state ~= A then return end
		E.note("the lifestone recall did not happen (try %d of %d)", try, RECALL_TRIES)
		task.sleep(RECALL_PAUSE * 1000)
	end
	if M.state ~= A or not E.running then return end
	M.leave(A.why .. (recalled and "; recalled to the lifestone"
		or "; the lifestone recall never worked, so the character is where it stood"), A.logout)
end

---------------------------------------------------------------------------------------------------
-- A teleport

-- Whether another return is allowed, counting it.
function M.count_return()
	local now = os.time()
	while M.returns[1] and now - M.returns[1] >= WINDOW do
		table.remove(M.returns, 1)
	end
	if #M.returns >= RETURNS then return false end
	table.insert(M.returns, now)
	return true
end

M.LOOPING = string.format("went back %d times in %d minutes already", RETURNS, WINDOW // 60)

local function metres_between(a, b)
	local ax, ay = M.E.global_of(a)
	local bx, by = M.E.global_of(b)
	return ax and bx and math.sqrt((ax - bx) ^ 2 + (ay - by) ^ 2) or math.huge
end

-- Portal space began with none of the Tank's doing: judged on arrival.
function M.teleported()
	local E = M.E
	local stood = E.entry_stood
	local from = stood and stood.at
	local portal = stood and stood.portal and stood.portal.from
	local recall = intent ~= nil and os.clock() - intent < INTENT
		and not (portal and metres_between(from, portal) <= IN_PORTAL)
	intent = nil
	local cause = recall and "recall" or "taken"
	local choice = S.get(recall and "WhenRecalled" or "WhenTaken")
	if not (E.route or E.hunt or M.state or (choice ~= "fight" and not E.paused)) then return end
	M.pending = { at = os.clock(), cause = cause, from = from, portal = portal }
	nav.stop()
end

local function words(p)
	return p.cause == "recall" and "recalled out" or "taken elsewhere by a portal or unknown teleport"
end

local function carry_on(here)
	local E = M.E
	local r = E.route
	E.retreat.clear()
	if not r or not r.dungeon then return end
	r.ahead, r.guard, r.planned_note = nil, nil, nil
	-- Not begun yet (or being mapped again): it starts from the nearest waypoint anyway.
	if not r.at then return end
	r.at = patrol.rejoin(r, here) or E.nearest_point() or r.at
	E.note("teleported within the dungeon: carrying on the patrol from waypoint %d", r.at)
end

local function begin(p)
	local E = M.E
	feedback.stop()
	nav.stop()
	E.retreat.clear()
	E.target = nil
	local old = M.state
	-- Taken again while on the way back: the way still leads to where it was first.
	M.state = { stage = "start", cause = p.cause, from = old and old.from or p.from,
		portal = old and old.portal or p.portal, landed = os.clock() }
end

function M.arrived()
	local p = M.pending
	if not p then return end
	local E = M.E
	local here = game.player.position
	local waiting = in_portal_space() or not here
	if waiting and os.clock() - p.at < ARRIVAL_WAIT then return end
	M.pending = nil
	-- Stopped or died meanwhile: what becomes of the route is theirs to say.
	if not E.own_free() then return end
	local r = E.route
	local dungeon = r and r.dungeon or patrol.block(p.from)
	-- Landing inside the dungeon it was in is not leaving it.
	if not waiting and dungeon and patrol.block(here) == dungeon then
		carry_on(here)
		if p.cause == "taken" and r and r.dungeon and p.from then patrol.traps.teleport(E, p.from) end
		return
	end
	local choice = S.get(p.cause == "recall" and "WhenRecalled" or "WhenTaken")
	-- Paused, the player has the character.
	if M.state == nil and (choice == "fight" or E.paused) then
		if E.route or E.hunt then E.leave_route() end
	elseif choice == "stop" or choice == "logout" then
		M.leave(words(p) .. " from " .. (said(p.from) or "an unknown place"), choice == "logout")
	elseif choice == "fight" then
		M.state = nil
		E.leave_route()
	elseif not p.from then
		M.cant_return(words(p) .. ", from a place not known")
	else
		begin(p)
	end
end

---------------------------------------------------------------------------------------------------
-- The way back

local function plan_words(A)
	return A.cause == "recall" and "resupplying, then going back" or "going back"
end

local function there(A)
	local here = game.player.position
	if not here then return false end
	local block = patrol.block(A.from)
	if block then return patrol.block(here) == block end
	local d = M.E.return_distance(A.from)
	return d ~= nil and d <= 10
end

-- Where to go back to: where it was, or, taken there by a portal, a waypoint clear of it.
local function target(A)
	local r = M.E.route
	if not A.portal or not r then return A.from end
	local best, best_d
	for _, p in ipairs(r.points or {}) do
		if p.position and metres_between(p.position, A.portal) >= 10 then
			local d = metres_between(p.position, A.from)
			if not best_d or d < best_d then best, best_d = p.position, d end
		end
	end
	return best or A.from
end

local function arrive_back(A)
	local E = M.E
	M.state = nil
	E.hunt_due = false
	local r = E.route
	if r then
		r.at = nil
		if r.dungeon then r.at = patrol.rejoin(r, game.player.position) end
	end
	say("Back. Carrying on.")
end

local function returning(A)
	local E = M.E
	if there(A) then
		arrive_back(A)
		return true
	end
	A.tries, A.since = A.tries or 0, A.since or os.clock()
	local tries, minutes = S.get("ReturnTries"), S.get("ReturnMinutes")
	if A.tries >= tries or os.clock() - A.since >= minutes * 60 then
		M.cant_return(string.format("%s and could not get back (%s)",
			A.cause == "recall" and "recalled out" or "taken elsewhere", tostring(A.why or "out of time")))
		return true
	end
	if not E.can("nav") then
		task.sleep(500)
		return true
	end
	E.set_state("Going back")
	local began = os.clock()
	local watch = task.every(500, function()
		if M.state ~= A or moved_at > began or os.clock() - A.since >= minutes * 60 then nav.stop() end
	end)
	local ok, why = E.go_to(target(A), "back to where it was")
	task.cancel(watch)
	if M.state ~= A or not E.running or E.paused or moved_at > began then return true end
	if there(A) then
		arrive_back(A)
	else
		A.tries, A.why = A.tries + 1, ok and "arrived short of it" or why
		E.note("could not get back (%s): try %d of %d", tostring(A.why), A.tries, tries)
		task.sleep(3000)
	end
	return true
end

local function supplying(A)
	local E = M.E
	if not A.shopped then
		A.shopped, E.trip_missed = true, nil
		local line = E.vendor_trip("recalled out")
		if E.trip then
			E.trip.back, E.trip.away = nil, true
		else
			say("No resupply: " .. line .. ".")
		end
		return true
	end
	if E.btrip then E.btrip.back = nil end
	-- The loop makes the trip.
	if E.trip or E.btrip then return false end
	if E.trip_missed then
		M.cant_return("the vendor trip failed (" .. E.trip_missed .. ")")
		return true
	end
	if not A.buffed then
		A.buffed = true
		if bb.buffbot() and bb.due() then
			bb.start("recalled out")
			if E.btrip then E.btrip.back = nil end
			return true
		end
	end
	A.stage = "return"
	return true
end

-- One step of what is under way; false leaves the step to the loop.
function M.step()
	local A = M.state
	if not A then return false end
	local E = M.E
	if A.stage == "logout" then
		if attacked() and os.clock() - A.since < LOGOUT_WAIT then
			if not E.retreat.escape(E, E.set_state, true) then task.sleep(500) end
		else
			finish_logout(A.why)
		end
		return true
	end
	if A.stage == "lifestone" then
		lifestone(A)
		return true
	end
	if A.stage == "start" then
		if not M.count_return() then
			M.cant_return((A.cause == "recall" and "recalled out, and " or "taken elsewhere, and ") .. M.LOOPING)
			return true
		end
		say(string.format("%s: %s. /tank stop or Stay here cancels.",
			A.cause == "recall" and "Recalled out" or "Taken elsewhere", plan_words(A)))
		A.stage, A.at = "settle", os.clock() + SETTLE
		return true
	end
	local waiting = A.stage == "settle" or A.stage == "wait"
	-- Before setting off, a move, a cast or a use is the player's; on the way, only a move can be
	-- told from the Tank's own doing.
	local latest = waiting and acted_at or moved_at
	if latest > (A.seen or A.landed + 1) then
		A.seen = latest
		if A.stage ~= "wait" then
			say(string.format("You're here: %s in %d s. /tank stop or Stay here cancels.", plan_words(A), S.get("ReturnWait")))
			if not waiting then
				A.resume = A.stage
				nav.stop()
			end
		end
		-- The minutes are for getting back, not for waiting on the player.
		A.since = nil
		A.stage, A.at = "wait", os.clock() + S.get("ReturnWait")
		return true
	end
	if waiting then
		if os.clock() < A.at then
			E.set_state("Waiting to go back")
			task.sleep(300)
		else
			A.stage = A.resume or (A.cause == "recall" and "supply" or "return")
			A.resume = nil
		end
		return true
	end
	if A.stage == "supply" then return supplying(A) end
	return returning(A)
end

-- Whether a return is pending that the player can call off.
function M.returning()
	return M.state ~= nil and M.state.stage ~= "logout"
end

-- Stay here: the return called off, the run going on where the character stands.
function M.stay()
	if not M.returning() then return "nothing to cancel" end
	local E = M.E
	local A = M.state
	M.state = nil
	if A.shopped then E.trip, E.btrip = nil, nil end
	nav.stop()
	E.leave_route()
	return "staying here"
end

---------------------------------------------------------------------------------------------------
-- The presets

M.PRESETS = {
	unattended = { WhenRecalled = "resupply", WhenKilled = "logout", WhenTaken = "back", IfNoReturn = "logout" },
	keyboard = { WhenRecalled = "fight", WhenKilled = "recover", WhenTaken = "fight", IfNoReturn = "stop" },
}
M.PRESET_NAMES = { unattended = "Leave unattended", keyboard = "At the keyboard" }

local ORDER = { "WhenRecalled", "WhenKilled", "WhenTaken", "IfNoReturn" }

-- What a preset would change, a line each.
function M.changes(name)
	local out = {}
	for _, setting in ipairs(ORDER) do
		local now, new = S.get(setting), M.PRESETS[name][setting]
		if now ~= new then
			table.insert(out, string.format("%s: %s -> %s", S.LABELS[setting], S.label(setting, now),
				S.label(setting, new)))
		end
	end
	return out
end

function M.apply(name)
	for _, setting in ipairs(ORDER) do
		S.set(setting, M.PRESETS[name][setting])
	end
end

return M
