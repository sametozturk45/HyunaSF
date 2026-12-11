--+-------------------------------+------------+
--+-------------------------------+------------+
--|                                            |                 |
--| Teleport-Panel Quest by Aslan  | Version 2.0 |
--|                                            |                 |
--+-------------------------------+------------+
--+-------------------------------+------------+

quest teleportpanel_aslan begin
	state start begin

		function MAP_DICT()
		return 
		{
			-- EMPIRES
			{["command"] = "m1_red",			["coord_red"] = { 474300, 954800},		["coord_yel"] = { 474300, 954800},		["coord_blu"] = { 474300, 954800},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "m1_yel",			["coord_red"] = { 63800, 166400},		["coord_yel"] = { 63800, 166400},		["coord_blu"] = { 63800, 166400},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "m1_blu",			["coord_red"] = { 959900, 269200},		["coord_yel"] = { 959900, 269200},		["coord_blu"] = { 959900, 269200},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "m2_red",			["coord_red"] = { 353100, 882900},		["coord_yel"] = { 353100, 882900},		["coord_blu"] = { 353100, 882900},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "m2_yel",			["coord_red"] = { 145500, 240000},		["coord_yel"] = { 145500, 240000},		["coord_blu"] = { 145500, 240000},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "m2_blu",			["coord_red"] = { 863900, 246000},		["coord_yel"] = { 863900, 246000},		["coord_blu"] = { 863900, 246000},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "zenkyo_arena",		["coord_red"] = { 8100, 562500},		["coord_yel"] = { 0, 550000},		["coord_blu"] = { 0, 550000},		["min_lv"] = 30,	["max_lv"] = 120,	["money_cost"] = 10000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },

			-- NEUTRAL
			{["command"] = "seungryong_middle",	["coord_red"] = { 345900, 731900},		["coord_yel"] = { 317100, 731900},		["coord_blu"] = { 333100, 755900},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 50000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "yongbi_start",		["coord_red"] = { 216800, 628400},		["coord_yel"] = { 220800, 501300},		["coord_blu"] = { 344000, 502500},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 50000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "yongbi_middle",		["coord_red"] = { 297200, 547100},		["coord_yel"] = { 297200, 547100},		["coord_blu"] = { 297200, 547100},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 50000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "sohan_start",		["coord_red"] = { 434000, 292400},		["coord_yel"] = { 376000, 174000},		["coord_blu"] = { 492800, 172000},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 50000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "fireland_start",	["coord_red"] = { 599500, 756400},		["coord_yel"] = { 597700, 622300},		["coord_blu"] = { 731500, 689600},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 50000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "hwang_start",		["coord_red"] = { 553700, 145000},		["coord_yel"] = { 553700, 145000},		["coord_blu"] = { 553700, 145000},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 75000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "ghostwood_start",	["coord_red"] = { 289300, 5700},		["coord_yel"] = { 289300, 5700},		["coord_blu"] = { 289300, 5700},		["min_lv"] = 50,	["max_lv"] = 120,	["money_cost"] = 250000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "redwood_start",		["coord_red"] = { 1119000, 69700},		["coord_yel"] = { 1119000, 69700},		["coord_blu"] = { 1119000, 69700},		["min_lv"] = 50,	["max_lv"] = 120,	["money_cost"] = 250000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "giants_start",		["coord_red"] = { 829000, 763500},		["coord_yel"] = { 829000, 763500},		["coord_blu"] = { 829000, 763500},		["min_lv"] = 1,		["max_lv"] = 120,	["money_cost"] = 250000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "abisal_start",		["coord_red"] = { 519700, 320700},		["coord_yel"] = { 519700, 320700},		["coord_blu"] = { 519700, 320700},		["min_lv"] = 75,	["max_lv"] = 120,	["money_cost"] = 3000000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },

			-- DUNGEON
			{["command"] = "sd1_start",			["coord_red"] = { 59900, 496300},		["coord_yel"] = { 59900, 496300},		["coord_blu"] = { 59900, 496300},		["min_lv"] = 40,	["max_lv"] = 120,	["money_cost"] = 75000,		["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "sd2_start",			["coord_red"] = { 704100, 464100},		["coord_yel"] = { 704100, 464100},		["coord_blu"] = { 704100, 464100},		["min_lv"] = 60,	["max_lv"] = 120,	["money_cost"] = 100000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "sd2_end",			["coord_red"] = { 704100, 522600},		["coord_yel"] = { 704100, 522600},		["coord_blu"] = { 704100, 522600},		["min_lv"] = 60,	["max_lv"] = 120,	["money_cost"] = 100000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
			{["command"] = "skipia1",			["coord_red"] = { 10000, 1206700},		["coord_yel"] = { 10000, 1206700},		["coord_blu"] = { 10000, 1206700},		["min_lv"] = 75,	["max_lv"] = 120,	["money_cost"] = 1000000,	["item_cost_vnum"] = 30190,	["item_cost_count"] = 1 },
			{["command"] = "skipia2",			["coord_red"] = { 241700, 1274900},		["coord_yel"] = { 241700, 1274900},		["coord_blu"] = { 241700, 1274900},		["min_lv"] = 75,	["max_lv"] = 120,	["money_cost"] = 1000000,	["item_cost_vnum"] = 30190,	["item_cost_count"] = 1 },
			{["command"] = "inframundo",		["coord_red"] = { 1051600,4134400},		["coord_yel"] = { 1051600,4134400},		["coord_blu"] = { 1051600,4134400},		["min_lv"] = 75,	["max_lv"] = 120,	["money_cost"] = 5000000,	["item_cost_vnum"] = 47013,	["item_cost_count"] = 1 },
			{["command"] = "mineria_gaya",		["coord_red"] = { 507200, 788800},		["coord_yel"] = { 507200, 788800},		["coord_blu"] = { 507200, 788800},		["min_lv"] = 75,	["max_lv"] = 120,	["money_cost"] = 5000000,	["item_cost_vnum"] = 0,		["item_cost_count"] = 0 },
		}
		end

		when login begin
			cmdchat('teleportpanel '..string.format("SET_QUEST_ID(%d)", q.getcurrentquestindex()))
		end
		
		when button begin
			local MAP_DICT = teleportpanel_aslan.MAP_DICT()
			local cmd = teleportpanel_aslan.get_quest_cmd()
			for i = 1, table.getn(MAP_DICT), 1 do
				if MAP_DICT[i]["command"] == cmd[2] then
					if pc.can_warp() == false then
						syschat("You cannot teleport right now.")
						return
					end
					
					if pc.get_level() < MAP_DICT[i]["min_lv"] or pc.get_level() > MAP_DICT[i]["max_lv"] then
						syschat("You are outside the level limits.")
						return
					end
					
					if pc.get_gold() < MAP_DICT[i]["money_cost"] then
						syschat("You don't have enough Yang.")
						return
					end
					
					if MAP_DICT[i]["item_cost_vnum"] != 0 then
						if pc.count_item(MAP_DICT[i]["item_cost_vnum"]) < MAP_DICT[i]["item_cost_count"] then
							syschat("You don't have the required items.")
							return
						end
						pc.remove_item(MAP_DICT[i]["item_cost_vnum"], MAP_DICT[i]["item_cost_count"])
					end
					
					pc.change_gold(-MAP_DICT[i]["money_cost"])
					if pc.get_empire() == 1 then
						pc.warp(MAP_DICT[i]["coord_red"][1], MAP_DICT[i]["coord_red"][2])
					elseif pc.get_empire() == 2 then
						pc.warp(MAP_DICT[i]["coord_yel"][1], MAP_DICT[i]["coord_yel"][2])
					elseif pc.get_empire() == 3 then
						pc.warp(MAP_DICT[i]["coord_blu"][1], MAP_DICT[i]["coord_blu"][2])
					end
					return
				end
			end
		end
		
		function get_quest_cmd()
			cmdchat('GET_INPUT_BEGIN')
			local ret = input(cmdchat('teleportpanel GET_QUEST_CMD()'))
			cmdchat('GET_INPUT_END')
			return teleportpanel_aslan.split_(ret,'#')
		end

		function split_(string_, sep)
			local sep, fields = sep or ":", {}
			local pattern = string.format("([^%s]+)", sep)
			string.gsub(string_,pattern, function(c) fields[table.getn(fields)+1] = c end)
			return fields
		end
	end
end