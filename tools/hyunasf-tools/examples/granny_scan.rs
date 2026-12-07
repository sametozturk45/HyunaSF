//! Developer aid: reads every `.gr2` file of the client packs and reports how many can be read, why the others
//! cannot, which section compressions and curve formats occur, and whether the animations sample to sane values
//! (`cargo run --release -p hyunasf-tools --example granny_scan [-- --list]`). `--list` prints every unreadable
//! file. Takes about a minute in release mode for the ~17 700 files.

use std::collections::BTreeMap;

use hyunasf_tools::client_pack::PackCollection;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::formats::granny::animation::{Animation, CurveFormat};
use hyunasf_tools::formats::granny::container::{GrannyFile, SectionCompression};
use hyunasf_tools::formats::granny::model::{BoneTransform, StaticModel};

/// Totals over all files.
#[derive(Default)]
struct ScanReport {
    file_count: usize,
    /// Error text -> files.
    unreadable: BTreeMap<String, Vec<String>>,
    compression_counts: BTreeMap<String, usize>,
    pointer_size_counts: BTreeMap<usize, usize>,
    files_with_meshes: usize,
    animation_files: usize,
    /// Files that carry both meshes and an animation (animated props, wings, some weapons).
    mesh_and_animation_files: usize,
    /// File name without folder -> number of animation files with that name.
    animation_file_names: BTreeMap<String, usize>,
    animation_count: usize,
    track_count: usize,
    curve_format_counts: BTreeMap<(CurveFormat, &'static str), usize>,
    unreadable_curve_count: usize,
    /// Files whose sampled transforms are not finite or whose quaternions are not unit length.
    insane_samples: Vec<String>,
}

fn compression_name(compression: SectionCompression) -> String {
    match compression {
        SectionCompression::Other(code) => format!("tür {code}"),
        other => format!("{other:?}"),
    }
}

fn is_sane(transform: &BoneTransform) -> bool {
    let length: f32 = transform.orientation.iter().map(|value| value * value).sum();
    transform.position.iter().chain(transform.scale_shear.iter().flatten()).all(|value| value.is_finite() && value.abs() < 1.0e6) && (length - 1.0).abs() < 1.0e-3
}

fn scan_file(report: &mut ScanReport, path: &str, bytes: &[u8]) -> Result<(), String> {
    let file = GrannyFile::parse(bytes).map_err(|error| error.to_string())?;
    *report.pointer_size_counts.entry(file.pointer_size()).or_default() += 1;
    for section in file.sections.iter().filter(|section| section.expanded_size > 0) {
        *report.compression_counts.entry(compression_name(section.compression)).or_default() += 1;
    }
    let model = StaticModel::from_file(&file).map_err(|error| error.to_string())?;
    if !model.meshes.is_empty() {
        report.files_with_meshes += 1;
    }
    let animations = Animation::all_from_file(&file).map_err(|error| error.to_string())?;
    if animations.is_empty() {
        return Ok(());
    }
    report.animation_files += 1;
    if !model.meshes.is_empty() {
        report.mesh_and_animation_files += 1;
    }
    *report.animation_file_names.entry(path.rsplit('/').next().unwrap_or(path).to_string()).or_default() += 1;
    report.animation_count += animations.len();
    for animation in &animations {
        report.unreadable_curve_count += animation.unreadable_curve_count;
        for track in animation.track_groups.iter().flat_map(|group| group.transform_tracks.iter()) {
            report.track_count += 1;
            for (curve, channel) in [(&track.position, "konum"), (&track.orientation, "dönüş"), (&track.scale_shear, "ölçek")] {
                *report.curve_format_counts.entry((curve.format, channel)).or_default() += 1;
            }
            let samples = [0.0, animation.duration * 0.37, animation.duration];
            if samples.iter().any(|time| !is_sane(&track.sample(*time, &BoneTransform::IDENTITY))) {
                report.insane_samples.push(format!("{path} / {}", track.name));
                break;
            }
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let list_all = std::env::args().any(|argument| argument == "--list");
    let collection = PackCollection::open(&DataPaths::built_in().client_pack_directory())?;
    let mut paths: Vec<String> = collection.archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| entry.filename.clone())).filter(|name| name.ends_with(".gr2")).collect();
    paths.sort();
    paths.dedup();

    let mut report = ScanReport { file_count: paths.len(), ..ScanReport::default() };
    for path in &paths {
        let result = collection.read(path).map_err(|error| format!("paketten okunamadı: {error}")).and_then(|bytes| scan_file(&mut report, path, &bytes));
        if let Err(error) = result {
            report.unreadable.entry(error).or_default().push(path.clone());
        }
    }

    let unreadable_count: usize = report.unreadable.values().map(Vec::len).sum();
    println!("{} .gr2 dosyası, {} okundu, {} okunamadı", report.file_count, report.file_count - unreadable_count, unreadable_count);
    for (error, files) in &report.unreadable {
        let shown = if list_all { files.len() } else { files.len().min(3) };
        println!("  {:5} x {error}: {:?}{}", files.len(), &files[..shown], if shown < files.len() { " ..." } else { "" });
    }
    println!("işaretçi boyutu (bayt -> dosya): {:?}", report.pointer_size_counts);
    println!("bölüm sıkıştırması (bölüm sayısı): {:?}", report.compression_counts);
    println!("mesh içeren dosya: {}", report.files_with_meshes);
    println!("animasyon içeren dosya: {}, animasyon: {}, kemik izi: {}, okunamayan eğri: {}", report.animation_files, report.animation_count, report.track_count, report.unreadable_curve_count);
    let mut names: Vec<_> = report.animation_file_names.iter().collect();
    names.sort_by(|left, right| right.1.cmp(left.1));
    println!("mesh + animasyon içeren dosya: {}; en sık animasyon dosya adları: {:?}", report.mesh_and_animation_files, &names[..names.len().min(25)]);
    let mut formats: Vec<_> = report.curve_format_counts.iter().collect();
    formats.sort_by(|left, right| right.1.cmp(left.1));
    for ((format, channel), count) in formats {
        println!("  {count:8}  {channel:6} {format:?}");
    }
    println!("tutarsız örnek veren iz: {} {:?}", report.insane_samples.len(), &report.insane_samples[..report.insane_samples.len().min(5)]);
    Ok(())
}
