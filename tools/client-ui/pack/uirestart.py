import dbg
import app
import net
import background

import ui
import uiScriptLocale

if app.__FATAL_FURY__:
	import player

# Whitelist de mapas donde NO debe aparecer el botón "Volver a Empezar Aquí"
RESTART_HERE_DISABLED_MAPS = ["rampage2_biolog_dungeon", "metin2_map_horus_mine"]

# HyunaSF: seconds after the death before each button works; the buttons count down. The server enforces the same
# times (game service: RESTART_HERE_DELAY / RESTART_TOWN_DELAY in commands.rs).
RESTART_HERE_DELAY = 5
RESTART_TOWN_DELAY = 10

###################################################################################################
## Restart
class RestartDialog(ui.ScriptWindow):

	def __init__(self):
		ui.ScriptWindow.__init__(self)

	def __del__(self):
		ui.ScriptWindow.__del__(self)

	def LoadDialog(self):
		try:
			pyScrLoader = ui.PythonScriptLoader()
			pyScrLoader.LoadScriptFile(self, "uiscript/restartdialog.py")
		except Exception, msg:
			import sys
			(type, msg, tb)=sys.exc_info()
			dbg.TraceError("RestartDialog.LoadDialog - %s:%s" % (type, msg))
			app.Abort()
			return 0

		try:
			self.restartHereButton=self.GetChild("restart_here_button")
			self.restartTownButton=self.GetChild("restart_town_button")
		except:
			import sys
			(type, msg, tb)=sys.exc_info()
			dbg.TraceError("RestartDialog.LoadDialog - %s:%s" % (type, msg))
			app.Abort()
			return 0

		self.restartHereButton.SetEvent(ui.__mem_func__(self.RestartHere))
		self.restartTownButton.SetEvent(ui.__mem_func__(self.RestartTown))

		return 1

	@ui.WindowDestroy
	def Destroy(self):
		self.restartHereButton=0
		self.restartTownButton=0
		self.openedAt=0
		self.ClearDictionary()

	def OpenDialog(self):
		self.Show()
		self.openedAt = app.GetTime()
		self.RefreshCountdown()
		currentMapName = background.GetCurrentMapName()
		if currentMapName in RESTART_HERE_DISABLED_MAPS:
			self.restartHereButton.Hide()
		else:
			self.restartHereButton.Show()
			if app.__FATAL_FURY__:
				if player.IsInFFWar():
					self.restartHereButton.Disable()
				else:
					self.restartHereButton.Enable()

	def OnUpdate(self):
		self.RefreshCountdown()

	def RefreshCountdown(self):
		elapsed = app.GetTime() - self.openedAt
		self.CountDown(self.restartHereButton, uiScriptLocale.RESTART_HERE, RESTART_HERE_DELAY - elapsed)
		self.CountDown(self.restartTownButton, uiScriptLocale.RESTART_TOWN, RESTART_TOWN_DELAY - elapsed)

	def CountDown(self, button, label, secondsLeft):
		if secondsLeft > 0:
			button.SetText("%s (%d)" % (label, int(secondsLeft) + 1))
			button.Disable()
		else:
			button.SetText(label)
			button.Enable()

	def Close(self):
		self.Hide()
		return True

	def RestartHere(self):
		net.SendChatPacket("/restart_here")

	def RestartTown(self):
		net.SendChatPacket("/restart_town")

	def OnPressExitKey(self):
		return True

	def OnPressEscapeKey(self):
		return True
