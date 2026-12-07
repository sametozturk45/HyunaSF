//! `pack model <path-in-pack>`: what the model reader finds in a `.gr2` file (meshes, triangles, textures).

use std::io::{self, Write};

use anyhow::{Result, anyhow};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::open_collection;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::formats::granny::container::{GrannyFile, SectionCompression};
use crate::formats::granny::model::{StaticModel, texture_pack_path};
use crate::output::{Report, TextTable};

const PATH_ARGUMENT: &str = "path";

#[derive(Debug, Serialize)]
struct MeshSummary {
    name: String,
    vertices: usize,
    triangles: usize,
    skinned: bool,
    textures: Vec<String>,
}

#[derive(Debug, Serialize)]
struct TextureSummary {
    path: String,
    found: bool,
}

#[derive(Debug, Serialize)]
struct ModelReport {
    path: String,
    format_revision: u32,
    sections: usize,
    compressed_sections: usize,
    expanded_bytes: usize,
    vertices: usize,
    triangles: usize,
    /// Minimum and maximum corner of the model.
    bounds: Option<([f32; 3], [f32; 3])>,
    meshes: Vec<MeshSummary>,
    textures: Vec<TextureSummary>,
}

impl Report for ModelReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{}", self.path)?;
        writeln!(output, "biçim      : Granny sürüm {} ({} bölüm, {} tanesi sıkıştırılmış, açılmış boyut {} bayt)", self.format_revision, self.sections, self.compressed_sections, self.expanded_bytes)?;
        writeln!(output, "geometri   : {} köşe, {} üçgen", self.vertices, self.triangles)?;
        if let Some((minimum, maximum)) = self.bounds {
            writeln!(output, "sınırlar   : {minimum:.1?} .. {maximum:.1?}")?;
        }
        writeln!(output)?;
        let mut table = TextTable::new(["mesh", "köşe", "üçgen", "tür", "doku"]);
        for mesh in &self.meshes {
            table.add_row([mesh.name.clone(), mesh.vertices.to_string(), mesh.triangles.to_string(), if mesh.skinned { "iskeletli" } else { "sabit" }.to_string(), mesh.textures.join(", ")]);
        }
        table.write_to(output)?;
        for texture in self.textures.iter().filter(|texture| !texture.found) {
            writeln!(output, "doku paketlerde yok: {}", texture.path)?;
        }
        Ok(())
    }
}

pub struct ModelCommand;

impl ToolCommand for ModelCommand {
    fn name(&self) -> &'static str {
        "model"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Paketlerdeki bir 3D modeli (.gr2) okur: mesh'ler, köşe / üçgen sayıları, dokular")
            .arg(Arg::new(PATH_ARGUMENT).value_name("YOL").required(true).help("Paket içindeki .gr2 yolu (ör. d:/ymir work/item/weapon/00010.gr2)"))
            .after_help("Örnek:\n  hyunasf-tools pack model \"d:/ymir work/monster/wolf/wolf.gr2\"")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let path = arguments.get_one::<String>(PATH_ARGUMENT).expect("required argument");
        let collection = open_collection(arguments, context)?;
        let located = collection.find(path).ok_or_else(|| anyhow!("'{path}' hiçbir pakette yok"))?;
        let file = GrannyFile::parse(&located.read()?)?;
        let model = StaticModel::from_file(&file)?;
        let pack_path = located.entry.filename.clone();
        let textures: Vec<TextureSummary> = model
            .texture_file_names()
            .into_iter()
            .map(|name| {
                let texture_path = texture_pack_path(&pack_path, name);
                TextureSummary { found: collection.contains(&texture_path), path: texture_path }
            })
            .collect();
        let all_found = textures.iter().all(|texture| texture.found);
        context.emit(&ModelReport {
            path: pack_path.clone(),
            format_revision: file.revision,
            sections: file.sections.len(),
            compressed_sections: file.sections.iter().filter(|section| section.compression != SectionCompression::None && section.expanded_size > 0).count(),
            expanded_bytes: file.image_size(),
            vertices: model.vertex_count(),
            triangles: model.triangle_count(),
            bounds: model.bounds(),
            meshes: model
                .meshes
                .iter()
                .map(|mesh| MeshSummary {
                    name: mesh.name.clone(),
                    vertices: mesh.positions.len(),
                    triangles: mesh.indices.len() / 3,
                    skinned: mesh.skinned,
                    textures: mesh.groups.iter().filter_map(|group| group.texture_file_name.as_deref()).map(|name| texture_pack_path(&pack_path, name)).collect(),
                })
                .collect(),
            textures,
        })?;
        Ok(if all_found && !model.meshes.is_empty() { CommandOutcome::Success } else { CommandOutcome::ProblemsFound })
    }
}
