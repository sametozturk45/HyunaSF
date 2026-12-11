quest suffering_souls_enter begin
	state start begin
		when 9435.chat."Enter Suffering Souls" begin
			if pc.in_dungeon() then
				say("You are already inside a dungeon.")
				return
			end

			local s = SufferingSoulsLIB.Settings()

			say("Welcome to the Suffering Souls dungeon!")
			say("Floor 1: Kill all monsters, destroy stones, find the correct seal.")
			say("Floor 2: DO NOT DIE or the dungeon ends!")

			if select("Enter", "Cancel") == 2 then return end

			if SufferingSoulsLIB.checkEnter() then
				SufferingSoulsLIB.CreateDungeon()
			end
		end
	end
end