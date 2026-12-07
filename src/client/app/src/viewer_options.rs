//! Command line of the model viewer.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::command_line::{DEFAULT_PICTURE_SIZE, parse_number_list, parse_size};

pub const USAGE: &str = "kullanım: model_viewer [\"<paket yolu .gr2>\"] [--effect <paket yolu .mse>] [--screenshot <dosya.png>] [--size <genişlik>x<yükseklik>] [--camera <yaw>,<pitch>[,<uzaklık çarpanı>]] [--alpha-cutout] [--animation <paket yolu .gr2>] [--time <saniye>] [--once] [--part <paket yolu .gr2>]... [--attach <kemik>=<paket yolu .gr2>]...
  --screenshot   pencere açmadan tek kare çizer ve PNG olarak yazar
  --size         görüntü boyutu (varsayılan 1280x800)
  --camera       kameranın modelin çevresindeki açısı, derece (varsayılan 25,15) ve uzaklık çarpanı (1 = model ekrana sığar)
  --alpha-cutout dokuların alfa kanalını kesme maskesi olarak kullanır
  --animation    modeli bu animasyonla oynatır (pencerede döngülü; ekran görüntüsünde --time anındaki poz)
  --time         animasyonun ve efektin gösterileceği anı, saniye (varsayılan 0; pencerede başlangıç anı)
  --once         animasyon döngüye girmez, son pozunda kalır
  --part         gövdenin iskeletini paylaşan ek parça (saç); birden çok kez verilebilir
  --attach       gövdenin bir kemiğine takılan parça (silah), ör. \"equip_right=d:/ymir work/item/weapon/00010.gr2\"
  --effect       modelin başlangıç noktasında (model verilmediyse boş sahnede) oynatılan efekt; pencerede gerçek zamanlı
örnek: model_viewer \"d:/ymir work/zone/b/obj/general_obj_watermill_01.gr2\" --screenshot /tmp/watermill.png
örnek: model_viewer \"d:/ymir work/pc/warrior/warrior_novice.gr2\" --animation \"d:/ymir work/pc/warrior/general/run.gr2\" --time 0.2 --screenshot /tmp/run.png
örnek: model_viewer --effect \"locale/common/effect/gm.mse\" --time 1 --screenshot /tmp/gm.png";

/// Where the camera stands around the model; unset parts keep the automatic framing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CameraPlacement {
    pub yaw_degrees: Option<f32>,
    pub pitch_degrees: Option<f32>,
    /// Multiplies the distance at which the model just fits the picture.
    pub distance_scale: Option<f32>,
}

/// A model hung on a bone of the shown model (`--attach <bone>=<path>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedPartOption {
    pub bone_name: String,
    pub model_path: String,
}

/// What `--animation`, `--time`, `--once`, `--part` and `--attach` ask for. Any of them makes the viewer show the
/// model through the skeletal animation path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnimationOptions {
    /// Pack path of the animation to play.
    pub animation_path: Option<String>,
    /// The moment of the animation to show (screenshot) or to start from (window), in seconds.
    pub time_seconds: f32,
    /// Play the animation once and hold its last pose instead of looping.
    pub play_once: bool,
    /// Models that share the shown model's skeleton.
    pub linked_part_paths: Vec<String>,
    pub attached_parts: Vec<AttachedPartOption>,
}

impl AnimationOptions {
    /// Whether the model has to be shown as an animated model at all.
    pub fn is_requested(&self) -> bool {
        self.animation_path.is_some() || !self.linked_part_paths.is_empty() || !self.attached_parts.is_empty()
    }
}

/// What `--effect` asks for: an effect played at the model's origin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectOptions {
    /// Pack path of the `.mse` effect to play.
    pub effect_path: Option<String>,
    /// The moment of the effect to show (screenshot) or to start from (window), in seconds.
    pub time_seconds: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewerOptions {
    /// Pack path of the model to show; `None` shows an effect alone.
    pub model_path: Option<String>,
    /// Draw one frame into this PNG file instead of opening a window.
    pub screenshot_path: Option<PathBuf>,
    /// Picture size in pixels (window size, or screenshot size).
    pub size: (u32, u32),
    pub camera: CameraPlacement,
    pub alpha_cutout: bool,
    pub animation: AnimationOptions,
    pub effect: EffectOptions,
}

impl ViewerOptions {
    pub const DEFAULT_SIZE: (u32, u32) = DEFAULT_PICTURE_SIZE;

    /// Parses the arguments after the program name.
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut options = Self { model_path: None, screenshot_path: None, size: Self::DEFAULT_SIZE, camera: CameraPlacement::default(), alpha_cutout: false, animation: AnimationOptions::default(), effect: EffectOptions::default() };
        let mut time_seconds = None;
        while let Some(argument) = arguments.next() {
            let mut value = |name: &str| arguments.next().with_context(|| format!("{name} bir değer bekliyor"));
            match argument.as_str() {
                "--screenshot" => options.screenshot_path = Some(PathBuf::from(value("--screenshot")?)),
                "--size" => options.size = parse_size(&value("--size")?)?,
                "--camera" => options.camera = Self::parse_camera(&value("--camera")?)?,
                "--alpha-cutout" => options.alpha_cutout = true,
                "--animation" => options.animation.animation_path = Some(value("--animation")?),
                "--time" => time_seconds = Some(Self::parse_time(&value("--time")?)?),
                "--once" => options.animation.play_once = true,
                "--part" => options.animation.linked_part_paths.push(value("--part")?),
                "--attach" => options.animation.attached_parts.push(Self::parse_attachment(&value("--attach")?)?),
                "--effect" => options.effect.effect_path = Some(value("--effect")?),
                unknown if unknown.starts_with("--") => bail!("bilinmeyen seçenek: {unknown}"),
                _ if options.model_path.is_some() => {
                    bail!("yalnızca bir model yolu verilebilir (fazladan: {argument})")
                }
                _ => options.model_path = Some(argument),
            }
        }
        if options.model_path.is_none() && options.effect.effect_path.is_none() {
            bail!("model yolu verilmedi");
        }
        if options.model_path.is_none() && options.animation != AnimationOptions::default() {
            bail!("--animation, --once, --part ve --attach bir model ister");
        }
        if options.animation.play_once && options.animation.animation_path.is_none() {
            bail!("--once yalnızca --animation ile birlikte anlamlıdır");
        }
        if let Some(time_seconds) = time_seconds {
            if options.animation.animation_path.is_none() && options.effect.effect_path.is_none() {
                bail!("--time yalnızca --animation ya da --effect ile birlikte anlamlıdır");
            }
            // The moment counts for whatever plays.
            if options.animation.animation_path.is_some() {
                options.animation.time_seconds = time_seconds;
            }
            if options.effect.effect_path.is_some() {
                options.effect.time_seconds = time_seconds;
            }
        }
        Ok(options)
    }

    fn parse_time(text: &str) -> Result<f32> {
        match text.trim().parse::<f32>() {
            Ok(seconds) if seconds.is_finite() && seconds >= 0.0 => Ok(seconds),
            _ => bail!("--time sıfır ya da daha büyük bir saniye değeri olmalı (verilen: {text})"),
        }
    }

    fn parse_attachment(text: &str) -> Result<AttachedPartOption> {
        match text.split_once('=') {
            Some((bone_name, model_path)) if !bone_name.trim().is_empty() && !model_path.trim().is_empty() => Ok(AttachedPartOption { bone_name: bone_name.trim().to_string(), model_path: model_path.trim().to_string() }),
            _ => bail!("--attach <kemik adı>=<paket yolu .gr2> biçiminde olmalı (verilen: {text})"),
        }
    }

    fn parse_camera(text: &str) -> Result<CameraPlacement> {
        let numbers = parse_number_list(text).with_context(|| format!("--camera sayılardan oluşmalı: <yaw>,<pitch>[,<uzaklık çarpanı>] (verilen: {text})"))?;
        match numbers[..] {
            [yaw, pitch] => Ok(CameraPlacement { yaw_degrees: Some(yaw), pitch_degrees: Some(pitch), distance_scale: None }),
            [yaw, pitch, distance_scale] if distance_scale > 0.0 => Ok(CameraPlacement { yaw_degrees: Some(yaw), pitch_degrees: Some(pitch), distance_scale: Some(distance_scale) }),
            _ => bail!("--camera <yaw>,<pitch>[,<uzaklık çarpanı>] biçiminde olmalı, çarpan sıfırdan büyük (verilen: {text})"),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/viewer_options.rs"]
mod tests;
