//! Command line of the game client.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use super::network::Credentials;
use super::screens::dialog_screen::DialogAnswer;
use super::scripted_input::{InputStep, parse_input_script};
use super::server_list::{AddressOverrides, ServerList};
use crate::client_settings::{ClientSettings, SettingsFile};
use crate::command_line::parse_size;
use crate::saved_accounts::AccountsFile;

pub const USAGE: &str = "kullanım: hyunasf-app [--login <hesap> --password <şifre>] [--slot <no>] [--host <adres>] [--auth-port <port>] [--channel-port <port>] [--size <genişlik>x<yükseklik>] [--interface-scale <ölçek>] [--theme <ad>] [--watch-theme] [--settings <dosya>]
                    [--screenshot <dosya.png> [--seconds <süre>] [--walk <dx>,<dy>] [--say <metin>] [--zoom <adım>] [--attack] [--pickup] [--inventory] [--character] [--next-theme] [--use-item <hücre>] [--use-skill <beceri>] [--drop-item <hücre> [--drop-answer <drop|destroy|cancel>]] [--pointer <x>,<y>] [--input <adımlar>]]
  --login, --password  giriş ekranını atlayıp bu hesapla bağlanır
  --slot               karakter seçim ekranını atlayıp bu sıradaki (0'dan başlar) karakterle oyuna girer
  --host               sunucu listesindeki adresin yerine geçer; --auth-port giriş sunucusunun, --channel-port kanalın portu
                       (liste: ayar dosyasının yanındaki servers.conf, yoksa client'ın içindeki)
  --size               pencere / görüntü boyutu (varsayılan 1600x1080)
  --interface-scale    arayüz ölçeği (1, 1.5, 2...); verilmezse ekranın ölçeği (oyunda Ctrl + / Ctrl - / Ctrl 0)
  --theme              arayüz teması: tema klasöründeki bir klasörün adı (verilmezse son seçilen, o da yoksa classic;
                       oyunda F6 sıradakine geçer)
  --settings           seçilen tema ile arayüz ölçeğinin hatırlandığı dosya (varsayılan ~/.config/hyunasf/client.conf);
                       ekran görüntüsü kipinde yalnız bu seçenek verilirse ayar okunur ve yazılır
  --watch-theme        tema dosyaları değişince arayüzü oyun açıkken yeniler (tema geliştirirken)
  --screenshot         pencere açmadan oyuna girer, --seconds saniye (varsayılan 3) bekler, tek kare çizip PNG yazar;
                       --login, --password ve --slot verilmezse oyuna girmez, giriş ekranını çizer (--input orada uygulanır)
  --walk               ekran görüntüsü kipinde karakteri bulunduğu yerden dx,dy santimetre ötedeki noktaya yürütür
  --say                ekran görüntüsü kipinde oyuna girince bu metni sohbete yazar (/ ile başlayan komutlar dahil)
  --zoom               ekran görüntüsü kipinde kamerayı bu kadar tekerlek adımı yakınlaştırır (eksi: uzaklaştırır)
  --attack             ekran görüntüsü kipinde en yakın canavara yürüyüp süre boyunca saldırır (ölünce sıradakine geçer)
  --pickup             ekran görüntüsü kipinde erişimdeki (9 m) alınabilir her eşyayı yerden alır
  --inventory          ekran görüntüsü kipinde envanter penceresini açar
  --character          ekran görüntüsü kipinde karakter penceresini açar
  --use-skill          ekran görüntüsü kipinde sürenin yarısında bu numaralı beceriyi kullanır (seçili kimse yoksa en yakın
                       canavarı seçer; uzaktaysa yanına yürür)
  --use-item           ekran görüntüsü kipinde sürenin yarısında envanter penceresinin bu hücresindeki eşyayı kullanır
                       (sağ tıkın yaptığı: giy / çıkar / iç); giyili eşyalar 1080 + giyim yerinden başlar
  --drop-item          ekran görüntüsü kipinde sürenin yarısında bu hücredeki eşya için atma sorusunu açar
                       (eşyayı pencerelerin dışına bırakmanın yaptığı); cevap verilmezse görüntüde soru penceresi durur
  --drop-answer        o soruyu sürenin dörtte üçünde cevaplar: drop (yere at), destroy (yok et), cancel (vazgeç)
  --pointer            ekran görüntüsü kipinde görüntüden önce fareyi bu piksele getirir (ipuçlarını görmek için)
  --input              ekran görüntüsü kipinde sürenin yarısında fare / klavye adımlarını sırayla uygular; adımlar `;` ile
                       ayrılır: move:x,y  click:x,y  right-click:x,y  shift-click:x,y  type:metin  key:enter|escape|backspace
                       wait:saniye  talk:ırk (o ırktan en yakın NPC ile konuş)  answer:n|button|close (görev penceresini yanıtla)
  --next-theme         ekran görüntüsü kipinde bir kare çizdikten sonra sıradaki temaya geçer (oyunda F6'nın yaptığı)";

/// The theme the interface starts with when neither `--theme` nor the settings name one (a folder of the themes
/// folder).
pub const DEFAULT_THEME_NAME: &str = "classic";

/// The files beside the settings file: the saved accounts, and a server list that replaces the built-in one.
const ACCOUNTS_FILE_NAME: &str = "accounts.conf";
const SERVERS_FILE_NAME: &str = "servers.conf";

/// Size of the game's window (and of a screenshot run's picture) when `--size` is not given.
pub const DEFAULT_WINDOW_SIZE: (u32, u32) = (1600, 1080);

/// What `--screenshot` asks for: play without a window and write one picture.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenshotRun {
    pub path: PathBuf,
    /// How long to stay in the game before the picture is taken.
    pub seconds: f32,
    /// Where to walk meanwhile, relative to where the character stands (game world centimetres).
    pub walk_offset: Option<[f32; 2]>,
    /// A chat line (or `/command`) to send once in the game.
    pub chat_line: Option<String>,
    /// Wheel notches to zoom the camera in before the picture is taken.
    pub zoom_notches: f32,
    /// Fight whoever is nearest for the whole run.
    pub attack: bool,
    /// Pick up every item within reach for the whole run.
    pub pickup: bool,
    /// Show the inventory window in the picture.
    pub open_inventory: bool,
    /// Show the character window in the picture.
    pub open_character: bool,
    /// Go on to the next theme after a first frame was drawn, so that the picture shows a theme changed in the
    /// running game.
    pub switch_theme: bool,
    /// Use the item in this cell of the inventory window half way through the run.
    pub use_item_cell: Option<u16>,
    /// Use the skill with this vnum half way through the run.
    pub use_skill_vnum: Option<u32>,
    /// Ask whether the item in this cell of the inventory window is to be thrown away, half way through the run.
    pub drop_item_cell: Option<u16>,
    /// Answer that question three quarters through the run; `None` leaves it open for the picture.
    pub drop_answer: Option<DialogAnswer>,
    /// Where the pointer rests when the picture is taken (pixels from the top left corner).
    pub pointer: Option<[f32; 2]>,
    /// What a user does with mouse and keyboard, half way through the run.
    pub input_steps: Vec<InputStep>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameOptions {
    /// What `--host`, `--auth-port` and `--channel-port` put in place of the server list's.
    pub address: AddressOverrides,
    /// `None` shows the login screen.
    pub credentials: Option<Credentials>,
    /// `None` shows the character selection screen.
    pub slot: Option<u8>,
    pub size: (u32, u32),
    /// How many physical pixels one theme pixel is; `None` follows the monitor's scale factor.
    pub interface_scale: Option<f32>,
    /// The theme `--theme` asks for; `None` leaves the choice to the settings ([`Self::starting_theme_name`]).
    pub theme_name: Option<String>,
    /// The settings file `--settings` names; `None` leaves the choice to [`Self::settings_file`].
    pub settings_path: Option<PathBuf>,
    /// Read the theme anew whenever its files are edited.
    pub watch_theme: bool,
    pub screenshot: Option<ScreenshotRun>,
}

impl GameOptions {
    const DEFAULT_SCREENSHOT_SECONDS: f32 = 3.0;

    /// Parses the arguments after the program name.
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut address = AddressOverrides::default();
        let (mut login, mut password, mut slot, mut size, mut interface_scale) = (None, None, None, DEFAULT_WINDOW_SIZE, None);
        let (mut theme_name, mut watch_theme, mut settings_path) = (None, false, None);
        let (mut screenshot_path, mut seconds, mut walk_offset, mut chat_line, mut zoom_notches, mut attack, mut pickup, mut open_inventory, mut open_character, mut switch_theme, mut use_item_cell, mut use_skill_vnum, mut drop_item_cell, mut drop_answer, mut pointer, mut input_steps) = (None, Self::DEFAULT_SCREENSHOT_SECONDS, None, None, 0.0, false, false, false, false, false, None, None, None, None, None, Vec::new());
        while let Some(argument) = arguments.next() {
            let mut value = || arguments.next().with_context(|| format!("{argument} bir değer bekliyor"));
            match argument.as_str() {
                "--attack" => attack = true,
                "--pickup" => pickup = true,
                "--inventory" => open_inventory = true,
                "--character" => open_character = true,
                "--next-theme" => switch_theme = true,
                "--use-item" => use_item_cell = Some(value()?.parse().context("--use-item bir hücre numarası olmalı")?),
                "--use-skill" => use_skill_vnum = Some(value()?.parse().context("--use-skill bir beceri numarası olmalı")?),
                "--drop-item" => drop_item_cell = Some(value()?.parse().context("--drop-item bir hücre numarası olmalı")?),
                "--drop-answer" => {
                    drop_answer = Some(match value()?.as_str() {
                        "drop" => DialogAnswer::Accept,
                        "destroy" => DialogAnswer::Destroy,
                        "cancel" => DialogAnswer::Cancel,
                        other => bail!("--drop-answer drop, destroy ya da cancel olmalı: {other}"),
                    })
                }
                "--input" => input_steps = parse_input_script(&value()?)?,
                "--watch-theme" => watch_theme = true,
                "--theme" => theme_name = Some(value()?),
                "--settings" => settings_path = Some(PathBuf::from(value()?)),
                "--interface-scale" => interface_scale = Some(value()?.parse::<f32>().ok().filter(|scale| *scale > 0.0).context("--interface-scale sıfırdan büyük bir sayı olmalı")?),
                "--login" => login = Some(value()?),
                "--password" => password = Some(value()?),
                "--slot" => slot = Some(value()?.parse().context("--slot bir sayı olmalı")?),
                "--host" => address.host = Some(value()?),
                "--auth-port" => address.auth_port = Some(value()?.parse().context("--auth-port bir port numarası olmalı")?),
                "--channel-port" => address.channel_port = Some(value()?.parse().context("--channel-port bir port numarası olmalı")?),
                "--size" => size = parse_size(&value()?)?,
                "--screenshot" => screenshot_path = Some(PathBuf::from(value()?)),
                "--seconds" => seconds = value()?.parse().context("--seconds bir sayı olmalı")?,
                "--say" => chat_line = Some(value()?),
                "--zoom" => zoom_notches = value()?.parse().context("--zoom bir sayı olmalı")?,
                "--pointer" => {
                    let text = value()?;
                    let parts: Vec<f32> = text.split(',').map(|part| part.trim().parse()).collect::<Result<_, _>>().with_context(|| format!("--pointer iki sayı bekliyor (x,y): {text}"))?;
                    let [x, y] = parts[..] else { bail!("--pointer iki sayı bekliyor (x,y): {text}") };
                    pointer = Some([x, y]);
                }
                "--walk" => {
                    let text = value()?;
                    let parts: Vec<f32> = text.split(',').map(|part| part.trim().parse()).collect::<Result<_, _>>().with_context(|| format!("--walk iki sayı bekliyor (dx,dy): {text}"))?;
                    let [offset_x, offset_y] = parts[..] else { bail!("--walk iki sayı bekliyor (dx,dy): {text}") };
                    walk_offset = Some([offset_x, offset_y]);
                }
                other => bail!("bilinmeyen seçenek: {other}"),
            }
        }
        let credentials = match (login, password) {
            (Some(login), Some(password)) => Some(Credentials { login, password }),
            (None, None) => None,
            _ => bail!("--login ve --password birlikte verilmeli"),
        };
        let screenshot = screenshot_path.map(|path| ScreenshotRun { path, seconds, walk_offset, chat_line, zoom_notches, attack, pickup, open_inventory, open_character, switch_theme, use_item_cell, use_skill_vnum, drop_item_cell, drop_answer, pointer, input_steps });
        if screenshot.is_some() && credentials.is_some() != slot.is_some() {
            bail!("--screenshot ya --login, --password ve --slot ile (oyun) ya da hiçbiri olmadan (giriş ekranı) kullanılır");
        }
        Ok(Self { address, credentials, slot, size, interface_scale, theme_name, settings_path, watch_theme, screenshot })
    }

    /// Where this run remembers the player's choices: the file `--settings` names, otherwise the user's own
    /// file. A screenshot run without `--settings` remembers nothing, so that scripted runs neither depend on
    /// what the player chose nor overwrite it.
    pub fn settings_file(&self) -> Option<SettingsFile> {
        match (&self.settings_path, &self.screenshot) {
            (Some(path), _) => Some(SettingsFile::new(path.clone())),
            (None, Some(_)) => None,
            (None, None) => SettingsFile::discover(),
        }
    }

    /// Where this run keeps the saved accounts: beside its settings, or nowhere like them.
    pub fn accounts_file(&self) -> Option<AccountsFile> {
        self.settings_file().map(|settings_file| AccountsFile::new(settings_file.beside(ACCOUNTS_FILE_NAME)))
    }

    /// The server list of this run, without the command line's changes: the player's own beside the settings when there
    /// is one, otherwise the one built into the client.
    pub fn server_list(&self) -> Result<ServerList> {
        let Some(path) = self.settings_file().map(|settings_file| settings_file.beside(SERVERS_FILE_NAME)) else { return Ok(ServerList::built_in()) };
        match std::fs::read_to_string(&path) {
            Ok(text) => ServerList::parse(&text).with_context(|| format!("sunucu listesinde hata: {}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(ServerList::built_in()),
            Err(error) => Err(error).with_context(|| format!("sunucu listesi okunamadı: {}", path.display())),
        }
    }

    /// The theme to start with: the one `--theme` asks for (even when there is no such theme: the mistake is
    /// then reported instead of hidden), otherwise the remembered one when it is still among
    /// `available_theme_names`, otherwise [`DEFAULT_THEME_NAME`].
    pub fn starting_theme_name(&self, settings: &ClientSettings, available_theme_names: &[String]) -> String {
        let remembered_theme_name = settings.theme_name.as_ref().filter(|theme_name| available_theme_names.contains(theme_name));
        self.theme_name.as_ref().or(remembered_theme_name).cloned().unwrap_or_else(|| DEFAULT_THEME_NAME.to_owned())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/game_options.rs"]
mod tests;
