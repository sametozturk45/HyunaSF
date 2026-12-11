quest suffering_souls_zone begin
	state start begin

		when login begin
			if pc.getqf("ss_initialized") == 1 then return end

			pc.setqf("ss_initialized", 1)
			local s = SufferingSoulsLIB.Settings()
			pc.setqf("ss_stage", 1)
			pc.setqf("ss_start_time", get_time())
			pc.setqf("ss_floor", 1)
			pc.setqf("ss_f1_mobs_done", 0)
			pc.setqf("ss_f1_kill_count", 0)
			pc.setqf("ss_stones_destroyed", 0)
			pc.setqf("ss_seals_spawned", 0)
			pc.setqf("ss_seal_found", 0)
			pc.setqf("ss_seals_clicked", 0)
			pc.setqf("ss_boss_alive", 0)
			pc.setqf("ss_mid_boss_dead", 0)
			pc.setqf("ss_wave", 0)
			pc.setqf("ss_wave1_done", 0)
			pc.setqf("ss_wave2_done", 0)
			pc.setqf("ss_boss_phase", 0)
			pc.setqf("ss_boss_stone_up", 0)
			pc.setqf("ss_floor1_stone_deadline", 0)
			pc.setqf("ss_floor2_stone_deadline", 0)
			pc.setqf("ss_boss_window_end", 0)

			SufferingSoulsLIB.spawnF1()
			d.notice("[Suffering Souls] Floor 1 started! Kill all monsters to proceed.")
			server_timer("ss_total_time", s["total_time"], d.get_map_index())
		end

				when 4509.kill or 4510.kill or 4511.kill or 4512.kill or 4513.kill or 4514.kill
			with pc.getqf("ss_initialized") == 1 and pc.getqf("ss_f1_mobs_done") == 0 begin
			local s = SufferingSoulsLIB.Settings()
			-- Init on first kill
			if pc.getqf("ss_stage") == 0 then
				pc.setqf("ss_stage", 1)
				pc.setqf("ss_start_time", get_time())
				pc.setqf("ss_floor", 1)
				d.notice("[Suffering Souls] Floor 1 started! Kill all monsters to proceed.")
				server_timer("ss_total_time", s["total_time"], d.get_map_index())
			end
			if pc.getqf("ss_floor") ~= 1 then return end
			if d.count_monster(s["mob_leader_w1"]) == 0 then
				pc.setqf("ss_f1_mobs_done", 1)
				pc.setqf("ss_floor1_stone_deadline", get_time() + s["floor1_stone_time"])
				d.regen_file(s["regen_stones"])
				d.notice("[Suffering Souls] All monsters defeated! Destroy the 4 stones within "..math.floor(s["floor1_stone_time"]/60).." minutes!")
			end
		end

		when 8719.kill with pc.getqf("ss_initialized") == 1 and pc.getqf("ss_f1_mobs_done") == 1 and pc.getqf("ss_seals_spawned") == 0 begin
			local s = SufferingSoulsLIB.Settings()
			local destroyed = pc.getqf("ss_stones_destroyed") + 1
			pc.setqf("ss_stones_destroyed", destroyed)
			d.notice("[Suffering Souls] Stone destroyed! ("..destroyed.."/4)")

			if destroyed >= 4 then
				pc.setqf("ss_seals_spawned", 1)
				local in_time = 0
				if get_time() < pc.getqf("ss_floor1_stone_deadline") then
					in_time = 1
				end
				if in_time == 1 then
					d.regen_file(s["regen_seals_4"])
					pc.setqf("ss_total_seals", s["seal_success"])
					d.notice("[Suffering Souls] All stones destroyed in time! "..s["seal_success"].." seals appear.")
				else
					d.regen_file(s["regen_seals_8"])
					pc.setqf("ss_total_seals", s["seal_fail"])
					d.notice("[Suffering Souls] Too slow! "..s["seal_fail"].." seals appear!")
				end
				local correct = math.random(1, pc.getqf("ss_total_seals"))
				pc.setqf("ss_correct_seal", correct)
				pc.setqf("ss_seals_clicked", 0)
				d.notice("[Suffering Souls] Find the correct seal! Wrong seals spawn a boss!")
			end
		end

		when 9436.chat."Investigate Seal" with pc.getqf("ss_initialized") == 1 begin
			local s = SufferingSoulsLIB.Settings()
			if pc.getqf("ss_seal_found") == 1 then
				say("The correct seal has already been found.")
				return
			end
			if pc.getqf("ss_boss_alive") == 1 then
				say("Defeat the Gibbering Souls first!")
				return
			end
			local clicked = pc.getqf("ss_seals_clicked") + 1
			pc.setqf("ss_seals_clicked", clicked)
			if clicked == pc.getqf("ss_correct_seal") then
				pc.setqf("ss_seal_found", 1)
				npc.purge()
				d.regen_file(s["regen_mid_boss"])
				d.notice("[Suffering Souls] Correct seal found! Prepare for the second boss!")
			else
				pc.setqf("ss_boss_alive", 1)
				npc.purge()
				d.regen_file(s["regen_seal_fail"])
				d.notice("[Suffering Souls] Wrong seal! Gibbering Souls appears!")
			end
		end

		when 4515.kill with pc.getqf("ss_initialized") == 1 begin
			pc.setqf("ss_boss_alive", 0)
			d.notice("[Suffering Souls] Gibbering Souls defeated! Try another seal.")
		end

		when 4516.kill with pc.getqf("ss_initialized") == 1 begin
			pc.setqf("ss_mid_boss_dead", 1)
			d.notice("[Suffering Souls] Second boss defeated! Speak with the NPC to proceed to Floor 2.")
		end

		when 9435.chat."Proceed to Floor 2" with pc.getqf("ss_initialized") == 1 and pc.getqf("ss_mid_boss_dead") == 1 begin
			local s = SufferingSoulsLIB.Settings()
			if s["ticket_floor2"] > 0 and pc.count_item(s["ticket_floor2"]) < 1 then
				say("You need a ticket to proceed to Floor 2!")
				return
			end
			if s["ticket_floor2"] > 0 then
				pc.remove_item(s["ticket_floor2"], 1)
			end
			pc.setqf("ss_floor", 2)
			pc.setqf("ss_floor2_stone_deadline", get_time() + s["floor2_stone_time"])
			d.regen_file(s["regen_f2_stone"])
			d.notice("[Suffering Souls] Floor 2! WARNING: If you die, the dungeon is OVER!")
			d.notice("[Suffering Souls] Destroy the stone within "..math.floor(s["floor2_stone_time"]/60).." minutes!")
			d.new_jump(s["map_index"], s["floor2_pos"][1]*100, s["floor2_pos"][2]*100)
		end

		when pc.dead with pc.getqf("ss_initialized") == 1 and pc.getqf("ss_floor") == 2 begin
			d.notice("[Suffering Souls] A player died! Dungeon over!")
			clear_server_timer("ss_total_time", d.get_map_index())
			d.clear_regen()
			d.kill_all()
			d.exit_all()
		end

		when 8721.kill with pc.getqf("ss_initialized") == 1 and pc.getqf("ss_floor") == 2 begin
			local s = SufferingSoulsLIB.Settings()
			if get_time() > pc.getqf("ss_floor2_stone_deadline") then
				d.notice("[Suffering Souls] Time's up! Both bosses appear as punishment!")
				d.regen_file(s["regen_f2_fail"])
				pc.setqf("ss_wave", 99)
				return
			end
			pc.setqf("ss_wave", 1)
			SufferingSoulsLIB.spawnW1()
			d.notice("[Suffering Souls] Stone destroyed! Wave 1 begins!")
		end

		when 4509.kill or 4510.kill or 4511.kill or 4512.kill or 4513.kill or 4514.kill
			with pc.getqf("ss_initialized") == 1 and pc.getqf("ss_floor") == 2 begin
			local s = SufferingSoulsLIB.Settings()
			local wave = pc.getqf("ss_wave")

			if wave == 99 then
				if d.count_monster(s["boss_mid"]) == 0 then
					pc.setqf("ss_wave", 1)
					SufferingSoulsLIB.spawnW1()
					d.notice("[Suffering Souls] Punishment bosses defeated! Wave 1 begins!")
				end
				return
			end
			if wave == 1 and pc.getqf("ss_wave1_done") == 0 then
				if d.is_unique_dead("ss_w1_leader") then
					pc.setqf("ss_wave1_done", 1)
					pc.setqf("ss_wave", 2)
					SufferingSoulsLIB.spawnW2()
					d.notice("[Suffering Souls] Wave 1 complete! Wave 2 incoming!")
				end
			elseif wave == 2 and pc.getqf("ss_wave2_done") == 0 then
				if d.is_unique_dead("ss_w2_leader") then
					pc.setqf("ss_wave2_done", 1)
					d.regen_file(s["regen_big_boss"])
					pc.setqf("ss_boss_phase", 1)
					pc.setqf("ss_boss_window_end", get_time() + s["boss_damage_time"])
					d.notice("[Suffering Souls] Wave 2 complete! Final boss appears! You have "..s["boss_damage_time"].." seconds!")
				end
			end
		end

		when 8720.kill with pc.getqf("ss_initialized") == 1 begin
			local s = SufferingSoulsLIB.Settings()
			pc.setqf("ss_boss_stone_up", 0)
			pc.setqf("ss_boss_window_end", get_time() + s["boss_damage_time"])
			d.notice("[Suffering Souls] Stone destroyed! "..s["boss_damage_time"].." seconds to damage boss!")
		end

		when 4517.attacked with pc.getqf("ss_initialized") == 1 begin
			local s = SufferingSoulsLIB.Settings()
			if pc.getqf("ss_boss_phase") == 1 and pc.getqf("ss_boss_stone_up") == 0 then
				if get_time() > pc.getqf("ss_boss_window_end") then
					pc.setqf("ss_boss_stone_up", 1)
					d.regen_file(s["regen_big_stone"])
					d.notice("[Suffering Souls] Boss is protected! Destroy the stone!")
				end
			end
		end

		when 4517.kill with pc.getqf("ss_initialized") == 1 begin
			local s = SufferingSoulsLIB.Settings()
			local elapsed = get_time() - pc.getqf("ss_start_time")
			clear_server_timer("ss_total_time", d.get_map_index())

			local chest_vnum = s["chest_low"]
			if elapsed < s["chest_high_time"] then
				chest_vnum = s["chest_high"]
				d.notice("[Suffering Souls] Incredible time! High Reward Chest!")
			elseif elapsed < s["chest_mid_time"] then
				chest_vnum = s["chest_mid"]
				d.notice("[Suffering Souls] Great time! Middle Reward Chest!")
			else
				d.notice("[Suffering Souls] Low Reward Chest spawned.")
			end

			d.spawn_mob(chest_vnum, s["floor2_pos"][1], s["floor2_pos"][2])
			server_timer("ss_exit", 120, d.get_map_index())
		end

when ss_total_time.server_timer begin
			if d.select(get_server_timer_arg()) then
				d.notice("[Suffering Souls] Time's up! Dungeon over!")
				d.exit_all()
			end
		end

		when ss_exit.server_timer begin
			if d.select(get_server_timer_arg()) then
				d.exit_all()
			end
		end

		when logout with pc.getqf("ss_initialized") == 1 begin
			local s = SufferingSoulsLIB.Settings()
			if not pc.is_gm() then
				game.set_event_flag("ss_cooldown_"..pc.get_player_id(), get_time() + s["cooldown"])
			end
		end

	end
end