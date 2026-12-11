quest dungeon begin
	state start begin
		when login or enter begin
			set_state("run")
		end
	end
	
	state run begin
		when login or enter begin
		end
	end
end