quest __buffi__ begin
	state start begin
		when 61030.use begin
			say_title(item_name(61030))
			say("")
			if pc.get_buffi_count() < 1 then
				say("Please first summon buffi.")
				return
			end
			say("Please put your want name.")

			local result = pc.set_buffi_name(tostring(input()))
			say_title(item_name(61030))
			say("")
			if result == 99 then
				say("Congrats your buffi name changed.")
				item.set_count(item.get_count()-1)
			elseif result == 0 then
				say("Something went wrong please try again..")
			elseif result == 1 or result == 2 then
				say("Please try other name..")
			end
		end
		function BuildSkillList()
			local skillIdxList = {164, 165, 166, 167}
			local skillNameList = {"Buffi Dragon", "Buffi Dragon Power", "Buffi Speed of Wind", "Buffi Strengthened Attack"}
			local ret_vnum_list = {}
			local ret_name_list = {}
			table.foreach(skillIdxList, 
			function(i, skillIdx)
			local skillLevel = pc.get_skill_level(skillIdx)
			if skillLevel >= 30 and skillLevel < 40 then
				table.insert(ret_vnum_list, skillIdx)
				table.insert(ret_name_list, skillNameList[i])
				end
			end)
			return {ret_vnum_list, ret_name_list}
		end

		when 61035.use begin
			if pc.get_skill_level(164) >= 30 and pc.get_skill_level(164) < 40 then
				if pc.learn_grand_master_skill(164) then
					say("Buffi Dragon skill improved!")
					item.set_count(item.get_count()-1)
				else
					say("Training failed!")
					item.set_count(item.get_count()-1)
				end
			else
				say("You cannot train this skill.")
			end
		end

		when 61036.use begin
			if pc.get_skill_level(165) >= 30 and pc.get_skill_level(165) < 40 then
				if pc.learn_grand_master_skill(165) then
					say("Buffi Dragon Power skill improved!")
					item.set_count(item.get_count()-1)
				else
					say("Training failed!")
					item.set_count(item.get_count()-1)
				end
			else
				say("You cannot train this skill.")
			end
		end

		when 61037.use begin
			if pc.get_skill_level(166) >= 30 and pc.get_skill_level(166) < 40 then
				if pc.learn_grand_master_skill(166) then
					say("Buffi Speed of Wind skill improved!")
					item.set_count(item.get_count()-1)
				else
					say("Training failed!")
					item.set_count(item.get_count()-1)
				end
			else
				say("You cannot train this skill.")
			end
		end

		when 61038.use begin
			if pc.get_skill_level(167) >= 30 and pc.get_skill_level(167) < 40 then
				if pc.learn_grand_master_skill(167) then
					say("Buffi Strengthened Attack skill improved!")
					item.set_count(item.get_count()-1)
				else
					say("Training failed!")
					item.set_count(item.get_count()-1)
				end
			else
				say("You cannot train this skill.")
			end
		end
		
		when 61031.use begin
			local result = __buffi__.BuildSkillList()

			local vnum_list = result[1]
			local name_list = result[2]
			
			say_title(item_name(61031))
			say("")

			if table.getn(vnum_list) == 0 then
				say("You don't has any buffi skill for need upgrade.")
				return
			end

			say("Please select a skill.")

			local menu_list = {}
			table.foreach(name_list, function(i, name) table.insert(menu_list, name) end)
			table.insert(menu_list, "Cancel")
			local s=select_table(menu_list)
			if table.getn(menu_list) == s then
				return
			end

			local skill_name=name_list[s]
			local skill_vnum=vnum_list[s]
			local skill_level = pc.get_skill_level(skill_vnum)
			local cur_alignment = pc.get_real_alignment()
			local need_alignment = 1000+500*(skill_level-30)

			say_title("Skill training of the grand masters")
			say("The grand master training uses up rank points. So[ENTER]it's possible that your level might drop into a[ENTER]negative point value.")

			if cur_alignment<-19000+need_alignment then
				say_reward("You do not have enough rank points for training.")
				return
			end

			if cur_alignment<0 then
				say_reward(string.format("Necessary amount of rank points: %d -> %d", need_alignment, need_alignment*2))
				say_reward("Your rank point level is in the negative region.[ENTER]This means that you have to spend twice as many[ENTER]rank points to improve your grand master skills[ENTER]as someone who has points in the positive region. ")
				need_alignment=need_alignment*2
			elseif cur_alignment<need_alignment then
				say_reward(string.format("Necessary rank points: %d", need_alignment))
				say_reward("If you train now, your rank points will drop into[ENTER]the negative area.")
			else
				say_reward(string.format("Necessary rank points: %d", need_alignment))
			end

			local s= select("Yes", "Cancel")
			if s==2 then
				return
			end
			if need_alignment>0 then
				if pc.count_item(61031) > 0 then
					local title=string.format("%s grand master skill training", name_list[s])
					if pc.learn_grand_master_skill(skill_vnum) then
						pc.change_alignment(-need_alignment)
						say_title(title)
						say_reward("Successful!")
						if 40 == pc.get_skill_level(skill_vnum) then
							say("Congratulations! You did it.")
							say(string.format("%s is now at Perfect Master.", name_list[s]))
							say("This means that you have reached a perfect level[ENTER]for this skill and can't improve it any more.")
						else
							say("Congratulations! You did it. Thanks to the skill[ENTER]training of the grand masters,")
							say(string.format(" %s went up to level %s.", name_list[s], skill_level-30+1+1))
						end
						say_reward("You have successfully raised your level!")
						say_reward(string.format("You have used up %d rank points", need_alignment))
					else
						say_title(title)
						say_reward("Training has failed!")
						say("You couldn't improve your skills.")
						say_reward("You have lost some rank points and used up the[ENTER]Soul Stone.")
						pc.change_alignment(-number(need_alignment/3, need_alignment/2))
					end
					pc.remove_item(61031)
				end
			end
		end
	end
end
