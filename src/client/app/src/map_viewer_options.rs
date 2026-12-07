//! Command line of the map viewer.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::command_line::{DEFAULT_PICTURE_SIZE, parse_number_list, parse_size};

pub const USAGE: &str = "kullanım: map_viewer <harita> [--screenshot <dosya.png>] [--size <genişlik>x<yükseklik>] [--camera <x>,<y>,<yükseklik>,<yaw>,<pitch>] [--blocks <yarıçap>]
  <harita>       paketlerdeki harita klasörü (örnek: metin2_map_a1)
  --screenshot   pencere açmadan tek kare çizer ve PNG olarak yazar
  --size         görüntü boyutu (varsayılan 1280x800)
  --camera       kamera: harita konumu x,y (cm, harita köşesinden; y blok satırıyla artar), zeminden yükseklik (cm),
                 yaw (derece; 0 = kuzey yani küçülen y, artınca sola döner), pitch (derece; eksi = aşağı bakar).
                 Varsayılan: haritanın ortası, 3000 cm yukarıda, kuzeye ve 25 derece aşağı.
  --blocks       kameranın çevresinde yüklenecek blok halkası (0..8; varsayılan sis uzaklığına göre)
örnek: map_viewer metin2_map_a1 --screenshot /tmp/a1.png --camera 51200,64000,3000,0,-25";

/// Where the camera starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapCameraPlacement {
    /// Map position in centimetres.
    pub map_x: f32,
    pub map_y: f32,
    /// Above the ground under the camera, in centimetres.
    pub height_above_ground: f32,
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapViewerOptions {
    pub map_name: String,
    /// Draw one frame into this PNG file instead of opening a window.
    pub screenshot_path: Option<PathBuf>,
    /// Picture size in pixels (window size, or screenshot size).
    pub size: (u32, u32),
    /// `None` starts above the middle of the map.
    pub camera: Option<MapCameraPlacement>,
    /// Blocks kept loaded around the camera's block along each axis; `None` picks it from the fog distance.
    pub block_radius: Option<u16>,
}

impl MapViewerOptions {
    pub const MAXIMUM_BLOCK_RADIUS: u16 = 8;

    /// Parses the arguments after the program name.
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut map_name = None;
        let mut options = Self { map_name: String::new(), screenshot_path: None, size: DEFAULT_PICTURE_SIZE, camera: None, block_radius: None };
        while let Some(argument) = arguments.next() {
            let mut value = |name: &str| arguments.next().with_context(|| format!("{name} bir değer bekliyor"));
            match argument.as_str() {
                "--screenshot" => options.screenshot_path = Some(PathBuf::from(value("--screenshot")?)),
                "--size" => options.size = parse_size(&value("--size")?)?,
                "--camera" => options.camera = Some(Self::parse_camera(&value("--camera")?)?),
                "--blocks" => options.block_radius = Some(Self::parse_block_radius(&value("--blocks")?)?),
                unknown if unknown.starts_with("--") => bail!("bilinmeyen seçenek: {unknown}"),
                _ if map_name.is_some() => {
                    bail!("yalnızca bir harita adı verilebilir (fazladan: {argument})")
                }
                _ => map_name = Some(argument),
            }
        }
        options.map_name = map_name.context("harita adı verilmedi")?;
        Ok(options)
    }

    fn parse_camera(text: &str) -> Result<MapCameraPlacement> {
        match parse_number_list(text).as_deref() {
            Some(&[map_x, map_y, height_above_ground, yaw_degrees, pitch_degrees]) => Ok(MapCameraPlacement { map_x, map_y, height_above_ground, yaw_degrees, pitch_degrees }),
            _ => bail!("--camera <x>,<y>,<yükseklik>,<yaw>,<pitch> biçiminde beş sayı olmalı (verilen: {text})"),
        }
    }

    fn parse_block_radius(text: &str) -> Result<u16> {
        match text.parse::<u16>() {
            Ok(radius) if radius <= Self::MAXIMUM_BLOCK_RADIUS => Ok(radius),
            _ => bail!("--blocks 0..{} arasında bir sayı olmalı (verilen: {text})", Self::MAXIMUM_BLOCK_RADIUS),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_viewer_options.rs"]
mod tests;
