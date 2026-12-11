-- ============================================================
-- Suffering Souls LIB
-- ============================================================
SufferingSoulsLIB = {}

SufferingSoulsLIB.Settings = function()
	if SufferingSoulsLIB.data == nil then
		SufferingSoulsLIB.data = {
			["map_index"]			= 155,
			["inside_pos"]			= {35323, 23253},
			["floor2_pos"]			= {35247, 22608},
			["floor2_local"]		= {175, 85},
			["min_level"]			= 90,
			["max_level"]			= 120,
			["cooldown"]			= 10800,

			["ticket_floor1"]		= 0,
			["ticket_floor2"]		= 0,

			["floor1_stone_time"]	= 600,
			["f1_kill_count"]		= 100,
			["floor2_stone_time"]	= 240,
			["boss_damage_time"]	= 30,
			["total_time"]			= 1800,

			["chest_high_time"]		= 900,
			["chest_mid_time"]		= 1200,
			["chest_low_time"]		= 1500,

			["seal_success"]		= 4,
			["seal_fail"]			= 8,

			["mob_leader_w1"]		= 4509,
			["mob_2"]			= 4510,
			["mob_3"]			= 4511,
			["mob_leader_w2"]		= 4512,
			["boss_small"]			= 4515,
			["boss_mid"]			= 4516,
			["boss_final"]			= 4517,

			["seal_npc"]			= 9436,
			["chest_low"]			= 9437,
			["chest_mid"]			= 9438,
			["chest_high"]			= 9439,

			["regen_f1"]			= "data/dungeon/SufferingSouls/regen_ss_f1.txt",
			["regen_stones"]		= "data/dungeon/SufferingSouls/regen_ss_stones.txt",
			["regen_seals_4"]		= "data/dungeon/SufferingSouls/regen_ss_seals_4.txt",
			["regen_seals_8"]		= "data/dungeon/SufferingSouls/regen_ss_seals_8.txt",
			["regen_seal_fail"]		= "data/dungeon/SufferingSouls/regen_ss_seal_fail_boss.txt",
			["regen_mid_boss"]		= "data/dungeon/SufferingSouls/regen_ss_mid_boss.txt",
			["regen_f2_stone"]		= "data/dungeon/SufferingSouls/regen_ss_f2_stone.txt",
			["regen_wave1"]			= "data/dungeon/SufferingSouls/regen_ss_wave1.txt",
			["regen_wave2"]			= "data/dungeon/SufferingSouls/regen_ss_wave2.txt",
			["regen_f2_fail"]		= "data/dungeon/SufferingSouls/regen_ss_f2_fail_bosses.txt",
			["regen_big_boss"]		= "data/dungeon/SufferingSouls/regen_ss_big_boss.txt",
			["regen_big_stone"]		= "data/dungeon/SufferingSouls/regen_ss_big_boss_stone.txt",
		}
	end
	return SufferingSoulsLIB.data
end

SufferingSoulsLIB.isActive = function()
	local base = math.floor(pc.get_map_index() / 10000)
	return base == SufferingSoulsLIB.Settings()["map_index"]
end

SufferingSoulsLIB.CreateDungeon = function()
	local s = SufferingSoulsLIB.Settings()
	if s["ticket_floor1"] > 0 then
		pc.remove_item(s["ticket_floor1"], 1)
	end
	d.new_jump(s["map_index"], s["inside_pos"][1]*100, s["inside_pos"][2]*100)
end

SufferingSoulsLIB.checkEnter = function()
	local s = SufferingSoulsLIB.Settings()
	local pid = pc.get_player_id()
	local cooldown_flag = game.get_event_flag("ss_cooldown_"..pid)

	if pc.get_level() < s["min_level"] then
		say("You must be at least level "..s["min_level"].." to enter.")
		return false
	end
	if pc.get_level() > s["max_level"] then
		say("Maximum level is "..s["max_level"]..".")
		return false
	end
	if not pc.is_gm() and cooldown_flag > get_time() then
		local rem = cooldown_flag - get_time()
		local h = math.floor(rem / 3600)
		local m = math.floor(rem / 60) - h * 60
		local sc = rem - h * 3600 - m * 60
		say("You must wait "..h.."h "..m.."m "..sc.."s before entering again.")
		return false
	end
	if s["ticket_floor1"] > 0 and pc.count_item(s["ticket_floor1"]) < 1 then
		say("You need a dungeon ticket to enter.")
		return false
	end
	return true
end

SufferingSoulsLIB.spawnF1 = function()
	local s = SufferingSoulsLIB.Settings()
	d.regen_file(s["regen_f1"])
end

SufferingSoulsLIB.spawnW1 = function()
	local s = SufferingSoulsLIB.Settings()
	d.set_unique("ss_w1_leader", d.spawn_mob(s["mob_leader_w1"], s["floor2_local"][1], s["floor2_local"][2]))
	d.regen_file(s["regen_wave1"])
end

SufferingSoulsLIB.spawnW2 = function()
	local s = SufferingSoulsLIB.Settings()
	d.set_unique("ss_w2_leader", d.spawn_mob(s["mob_leader_w2"], s["floor2_local"][1], s["floor2_local"][2]))
	d.regen_file(s["regen_wave2"])
end