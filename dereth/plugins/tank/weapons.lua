-- What a weapon strikes with, what a monster takes of it, and on which side of the power bar a
-- weapon of two damage types strikes. The one place Tank decides a weapon's type.
--
-- The rules are the server's (`empyrean/crates/world/src/world_objects`):
-- * `get_weapon_resistance_modifier` (world_object_weapon.rs): Resistance Cleaving is 1 plus the
--   weapon's ResistanceModifier (x2 for the usual 1.0); a rend is the wielder's base skill / 160
--   (melee) or / 144 (missile), from 1 to 2.5; the larger of the two counts.
-- * `get_power_mod` (player_combat.rs): a melee swing's damage is multiplied by the power bar + 0.5.
-- * `THRUST_THRESHOLD`, `get_attack_type` (world_object_weapon.rs) and `get_damage_type`
--   (player_combat.rs): which of slash and pierce a swing deals.

local W = {}

local TYPES = { "slash", "pierce", "blunt", "cold", "fire", "acid", "lightning", "nether" }
W.BITS = { slash = 0x1, pierce = 0x2, blunt = 0x4, cold = 0x8, fire = 0x10, acid = 0x20, lightning = 0x40, nether = 0x400 }
local RENDS = { slash = 0x8, pierce = 0x10, blunt = 0x20, acid = 0x40, cold = 0x80, lightning = 0x100, fire = 0x200, nether = 0x4000 }

-- An appraisal's properties: the damage type, the five imbued effects, the Resistance Cleaving
-- type and amount, and the weapon's skill. The figures of the weapon block come as keys of their
-- own, as most items send no property for them.
local DAMAGE_TYPE, BLOCK_TYPE = 45, 0x0D000021
local IMBUED = { 179, 303, 304, 305, 306 }
local CLEAVE_TYPE, CLEAVE_AMOUNT = 263, 157
local BLOCK_DAMAGE, DAMAGE = 0x0D000022, 44
local BLOCK_MODIFIER, DAMAGE_MOD = 0x0A00000E, 63
local BLOCK_SKILL, SKILL = 0x0D000020, 48

-- The power bar's mark: under it a weapon of both thrusts and slashes thrusts.
W.THRUST = 0.33
W.UNDER = W.THRUST - 0.01

-- The weapon's damage figure (a launcher's damage modifier), or nil when it cannot be read.
function W.damage(it)
	if it.class == "MissileWeapon" then
		return it:float(BLOCK_MODIFIER) or it:float(DAMAGE_MOD)
	end
	return it:int(BLOCK_DAMAGE) or it:int(DAMAGE)
end

-- The damage types its damage type names.
function W.kinds(it)
	local kind = it:int(DAMAGE_TYPE) or it:int(BLOCK_TYPE) or 0
	local out = {}
	for _, t in ipairs(TYPES) do
		if bit32.band(kind, W.BITS[t]) ~= 0 then table.insert(out, t) end
	end
	return out
end

local function rend_bonus(it, skills)
	local id = it:int(BLOCK_SKILL) or it:int(SKILL)
	local skill = id and skills[id]
	if not skill or not skill.base then return 1 end
	local per = it.class == "MissileWeapon" and 144 or 160
	return math.min(math.max(skill.base / per, 1), 2.5)
end

-- The types a rend or Resistance Cleaving gives it: `{ type = { bonus, how } }`, or nil for a
-- weapon with neither. These decide what type the weapon is, whatever else it could deal.
function W.forced(it, skills)
	local imbued = 0
	for _, key in ipairs(IMBUED) do
		imbued = bit32.bor(imbued, it:int(key) or 0)
	end
	local cleave = it:int(CLEAVE_TYPE) or 0
	local out, any = {}, false
	for _, t in ipairs(TYPES) do
		local bonus, how = nil, nil
		if bit32.band(cleave, W.BITS[t]) ~= 0 then
			bonus, how = 1 + (it:float(CLEAVE_AMOUNT) or 1), "cleaving"
		end
		if bit32.band(imbued, RENDS[t]) ~= 0 then
			local rend = rend_bonus(it, skills or {})
			if bonus == nil or rend > bonus then bonus, how = rend, "rend" end
		end
		if bonus then out[t], any = { bonus = bonus, how = how }, true end
	end
	return any and out or nil
end

-- AttackType bits.
local PUNCHES = 0x1 + 0x10
local THRUST, SLASH, DSLASH, TSLASH, DTHRUST, TTHRUST = 0x2, 0x4, 0x20, 0x40, 0x80, 0x100
local THRUSTS = THRUST + DTHRUST + TTHRUST

-- The attack a weapon of attack types `t` makes in `stance` ("sword", "shield", "dual" or
-- "other"), with the bar at the mark or over (`high`) or under it: `get_attack_type`.
local function attack(t, stance, high)
	local function has(bits) return bit32.band(t, bits) == bits end
	local function pick(forced, a, b)
		return (high or forced) and a or b
	end
	local alone = not has(THRUST)
	local out = t
	if stance == "dual" then
		if has(TTHRUST + TSLASH) then out = pick(false, TSLASH, TTHRUST)
		elseif has(DTHRUST + DSLASH) then out = pick(false, DSLASH, DTHRUST)
		elseif has(DTHRUST) then out = pick(alone, DTHRUST, THRUST)
		elseif has(THRUST + DSLASH) then out = pick(false, DSLASH, THRUST)
		elseif has(THRUST + TSLASH) then out = pick(false, TSLASH, THRUST)
		end
	elseif stance == "shield" then
		if has(TTHRUST) then out = pick(alone, TTHRUST, THRUST)
		elseif has(DTHRUST) then out = pick(alone, DTHRUST, THRUST)
		elseif has(THRUST) and bit32.band(t, DSLASH + TSLASH) ~= 0 then out = THRUST
		end
	elseif stance == "sword" then
		if has(TSLASH) then out = pick(alone, TSLASH, THRUST)
		elseif has(DSLASH) then out = pick(alone, DSLASH, THRUST)
		elseif has(DTHRUST) then out = THRUST
		end
	end
	if bit32.band(out, THRUST + SLASH) == THRUST + SLASH then out = high and SLASH or THRUST end
	return out
end

-- What a slash/pierce weapon deals under the mark and at it or over ("pierce" or "slash" each).
-- With no attack types known, or a punching weapon, the bar alone decides.
function W.sides(t, stance)
	if t == nil or t == 0 or bit32.band(t, PUNCHES) ~= 0 then return "pierce", "slash" end
	local function side(high)
		return bit32.band(attack(t, stance, high), THRUSTS) ~= 0 and "pierce" or "slash"
	end
	return side(false), side(true)
end

-- The power to swing at for `want` ("pierce" or "slash"), from `power`.
function W.power_for(want, low, high, power)
	if low == want and high ~= want then return math.min(power, W.UNDER) end
	if high == want and low ~= want then return math.max(power, W.THRUST) end
	return power
end

-- What monsters taking `takes` take from weapon `it`, or nil when it cannot be told:
-- `{ type, take, bonus, how, score, factor }`, `score` what to compare weapons by. `ctx` has the
-- character's `skills` by id, the `power` a swing would have, whether Tank may move it (`auto`)
-- and the `stance`.
function W.assess(it, takes, ctx)
	local best = nil
	local function offer(t, bonus, how, factor)
		local take = takes[t]
		if take == nil then return end
		local score = take * bonus * (factor or 1)
		if best == nil or score > best.score then
			best = { type = t, take = take, bonus = bonus, how = how, factor = factor, score = score }
		end
	end
	local forced = W.forced(it, ctx.skills)
	if forced then
		for _, t in ipairs(TYPES) do
			if forced[t] then offer(t, forced[t].bonus, forced[t].how) end
		end
		return best
	end
	local kinds = W.kinds(it)
	if it.class == "MeleeWeapon" and #kinds == 2 and kinds[1] == "slash" and kinds[2] == "pierce" then
		local low, high = W.sides(it:int(47), ctx.stance)
		local base = ctx.power
		if low == high then
			offer(low, 1)
		elseif ctx.auto then
			-- A low bar does less damage.
			for _, t in ipairs(kinds) do
				offer(t, 1, nil, (W.power_for(t, low, high, base) + 0.5) / (base + 0.5))
			end
		else
			offer(base < W.THRUST and low or high, 1)
		end
		return best
	end
	for _, t in ipairs(kinds) do offer(t, 1) end
	return best
end

-- "slash 0.50 (x2 cleaving = 1.00)".
function W.describe(a)
	if a == nil then return "an unknown type" end
	local line = string.format("%s %.2f", a.type, a.take)
	if a.how then
		line = string.format("%s (x%g %s = %.2f)", line, math.floor(a.bonus * 100 + 0.5) / 100, a.how, a.score)
	elseif a.factor and math.abs(a.factor - 1) > 0.001 then
		line = string.format("%s (low bar = %.2f)", line, a.score)
	end
	return line
end

return W
