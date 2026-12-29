//! Draws one screen of a theme into a PNG file, without opening a window and without a game: what a theme's files
//! look like, at any surface size and interface scale, with the pointer anywhere and items in its slots.
//!
//! ```text
//! cargo run -p hyunasf-app --bin interface_viewer -- app/themes/classic inventory /tmp/inventory.png
//! cargo run -p hyunasf-app --bin interface_viewer -- app/themes/classic inventory /tmp/big.png 800 700 2 hover=bag-page-2 selected=bag-page-1 item=bag:7:2:icon/item/00010.tga:x
//! ```
//!
//! After the output file: surface width and height (default 480 x 640), interface scale (default 1), then any
//! number of these words:
//!
//! * `selected=id`, `disabled=id`: marks a part;
//! * `hover=id`, `pressed=id`: puts the pointer on the middle of a part (and holds the button down);
//! * `pointer=x,y`: puts the pointer at a place of the surface;
//! * `item=id:cell:height:icon[:count[:tooltip]]`: puts an item into a slot part;
//! * `mark=id:cell`: makes the item in that cell stand out (a new item, one that is switched on);
//! * `rest=id:cell:share`: lays the cover of a resting item over that share (0 to 1) of the item in that cell;
//! * `usable=id:count`: locks the cells of a slot part from that one on (style `cell-lock`);
//! * `carry=id:cell`: picks the item in that cell up (it follows the pointer);
//! * `text=id:text`: shows a text in a part;
//! * `class=id:name`: gives a part a class (the look the game's logic would choose);
//! * `hide=id`: takes a part away (the pages of a window that are not the open one);
//! * `row=list:template[:classes[:texts]]`: adds a row to a list part: a copy of the template with that first
//!   class, with the classes `a,b` and the texts `part class=text;part class=text`; `part class%=40` shows only that many
//!   hundredths of a part (a gauge), `part class!=` leaves a part out;
//! * `size=id:width,height`: how large the logic makes a part whose style does not say it (a window the player resizes);
//! * `slide=id:share`: puts the handle of a slider part at that share (0 to 1) of its way;
//! * `scroll=list:offset`: scrolls a list part by that many theme pixels.

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use hyunasf_app::font_discovery::{DiscoveredFont, discover_interface_font};
use hyunasf_app::interface_host::InterfaceHost;
use hyunasf_app::pack_location::pack_directory;
use hyunasf_app::resource_manager::{ResourceBudgets, ResourceManager};
use hyunasf_app::screenshot::write_png;
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_render::{Camera, CameraPose, DirectionalLight, DrawList, FrameOutcome, FrameView, GpuContext, PerspectiveProjection, Renderer, SurfaceSize, WORLD_UP};
use hyunasf_ui::{InterfaceSurface, ListRow, PointerButton, ScreenHandle, ScreenRole, SlotItem, TooltipLine};

const USAGE: &str = "kullanım: interface_viewer <tema klasörü> <ekran> <çıktı.png> [genişlik yükseklik [ölçek [kelime ...]]]
  kelimeler: selected=kimlik  disabled=kimlik  hover=kimlik  pressed=kimlik  pointer=x,y  text=kimlik:metin
             item=kimlik:hücre:yükseklik:ikon[:adet[:ipucu]]  carry=kimlik:hücre  mark=kimlik:hücre  rest=kimlik:hücre:pay  usable=kimlik:sayı
             hide=kimlik  class=kimlik:sınıf  row=liste:şablon[:sınıf,sınıf[:parça=metin;ölçer%=yüzde;parça!=]]  scroll=liste:uzaklık  size=kimlik:genişlik,yükseklik  slide=kimlik:pay";
/// The locale folder the `@KEY` texts are read from.
const INTERFACE_LANGUAGE: &str = "tr";
const DEFAULT_SURFACE_SIZE: (u32, u32) = (480, 640);
/// Stands in for the game world behind the interface.
const BACKGROUND_COLOR: [f32; 4] = [0.30, 0.42, 0.36, 1.0];

/// What the words after the scale ask for, in the order it has to be done.
#[derive(Default)]
struct Staging {
    /// (slot part, item)
    items: Vec<(String, SlotItem)>,
    selected: Vec<String>,
    /// (slot part, how many of its cells take items)
    usable_cells: Vec<(String, usize)>,
    disabled: Vec<String>,
    texts: Vec<(String, String)>,
    hidden: Vec<String>,
    /// (part, class)
    classes: Vec<(String, String)>,
    /// (list part, row), in the order of the words.
    rows: Vec<(String, ListRow)>,
    /// (list part, theme pixels)
    scrolls: Vec<(String, f32)>,
    /// (slider part, share)
    slides: Vec<(String, f32)>,
    /// (part, width and height in theme pixels)
    sizes: Vec<(String, [f32; 2])>,
    /// The part whose middle the pointer is on.
    hovered: Option<String>,
    pointer: Option<[f32; 2]>,
    is_pressed: bool,
    /// (slot part, cell)
    carried: Option<(String, usize)>,
}

impl Staging {
    fn parse(words: &[String]) -> Result<Self> {
        let mut staging = Self::default();
        let mut marked_cells: Vec<(String, usize)> = Vec::new();
        let mut resting_cells: Vec<(String, usize, f32)> = Vec::new();
        for word in words {
            let (name, value) = word.split_once('=').ok_or_else(|| anyhow!("'ad=değer' bekleniyordu: '{word}'\n{USAGE}"))?;
            let number = |text: &str| text.parse::<f32>().map_err(|_| anyhow!("sayı bekleniyordu: '{text}' ('{word}')"));
            match name {
                "selected" => staging.selected.push(value.to_owned()),
                "disabled" => staging.disabled.push(value.to_owned()),
                "hover" => staging.hovered = Some(value.to_owned()),
                "pressed" => (staging.hovered, staging.is_pressed) = (Some(value.to_owned()), true),
                "pointer" => {
                    let (x, y) = value.split_once(',').ok_or_else(|| anyhow!("'pointer=x,y' bekleniyordu: '{word}'"))?;
                    staging.pointer = Some([number(x)?, number(y)?]);
                }
                "text" => {
                    let (id, text) = value.split_once(':').ok_or_else(|| anyhow!("'text=kimlik:metin' bekleniyordu: '{word}'"))?;
                    staging.texts.push((id.to_owned(), text.to_owned()));
                }
                "hide" => staging.hidden.push(value.to_owned()),
                "class" => {
                    let (id, class) = value.split_once(':').ok_or_else(|| anyhow!("'class=kimlik:sınıf' bekleniyordu: '{word}'"))?;
                    staging.classes.push((id.to_owned(), class.to_owned()));
                }
                "row" => {
                    let fields: Vec<&str> = value.splitn(4, ':').collect();
                    let [list, template, rest @ ..] = fields.as_slice() else { bail!("'row=liste:şablon[:sınıflar[:metinler]]' bekleniyordu: '{word}'") };
                    let mut row = ListRow::new(*template);
                    for class in rest.first().into_iter().flat_map(|classes| classes.split(',')).filter(|class| !class.is_empty()) {
                        row = row.with_class(class, true);
                    }
                    for text in rest.get(1).into_iter().flat_map(|texts| texts.split(';')) {
                        let (part_class, text) = text.split_once('=').ok_or_else(|| anyhow!("'parça=metin' bekleniyordu: '{text}' ('{word}')"))?;
                        row = if let Some(gauge_class) = part_class.strip_suffix('%') {
                            row.with_filled_percent(gauge_class, number(text)?.clamp(0.0, 100.0) as u8)
                        } else if let Some(left_out_class) = part_class.strip_suffix('!') {
                            row.without_part(left_out_class, true)
                        } else {
                            row.with_text(part_class, text)
                        };
                    }
                    staging.rows.push(((*list).to_owned(), row));
                }
                "scroll" => {
                    let (list, distance) = value.split_once(':').ok_or_else(|| anyhow!("'scroll=liste:uzaklık' bekleniyordu: '{word}'"))?;
                    staging.scrolls.push((list.to_owned(), number(distance)?));
                }
                "slide" => {
                    let (id, share) = value.split_once(':').ok_or_else(|| anyhow!("'slide=kimlik:pay' bekleniyordu: '{word}'"))?;
                    staging.slides.push((id.to_owned(), number(share)?));
                }
                "size" => {
                    let fields = value.split_once(':').and_then(|(id, size)| Some((id, size.split_once(',')?)));
                    let (id, (width, height)) = fields.ok_or_else(|| anyhow!("'size=kimlik:genişlik,yükseklik' bekleniyordu: '{word}'"))?;
                    staging.sizes.push((id.to_owned(), [number(width)?, number(height)?]));
                }
                "item" => {
                    let fields: Vec<&str> = value.splitn(6, ':').collect();
                    let [id, cell, height_cells, icon, rest @ ..] = fields.as_slice() else { bail!("'item=kimlik:hücre:yükseklik:ikon[:adet[:ipucu]]' bekleniyordu: '{word}'") };
                    let text = |index: usize| rest.get(index).filter(|text| !text.is_empty()).map(|text| (*text).to_owned());
                    staging.items.push(((*id).to_owned(), SlotItem { cell: number(cell)? as usize, icon: (*icon).to_owned(), height_cells: number(height_cells)? as u32, count_text: text(0), tooltip: text(1).as_deref().map(TooltipLine::lines_of).unwrap_or_default(), ..SlotItem::new(0, String::new()) }));
                }
                "usable" => {
                    let (id, count) = value.split_once(':').ok_or_else(|| anyhow!("'usable=kimlik:sayı' bekleniyordu: '{word}'"))?;
                    staging.usable_cells.push((id.to_owned(), number(count)? as usize));
                }
                "carry" => {
                    let (id, cell) = value.split_once(':').ok_or_else(|| anyhow!("'carry=kimlik:hücre' bekleniyordu: '{word}'"))?;
                    staging.carried = Some((id.to_owned(), number(cell)? as usize));
                }
                "mark" => {
                    let (id, cell) = value.split_once(':').ok_or_else(|| anyhow!("'mark=kimlik:hücre' bekleniyordu: '{word}'"))?;
                    marked_cells.push((id.to_owned(), number(cell)? as usize));
                }
                "rest" => {
                    let fields: Vec<&str> = value.split(':').collect();
                    let [id, cell, share] = fields.as_slice() else { bail!("'rest=kimlik:hücre:pay' bekleniyordu: '{word}'") };
                    resting_cells.push(((*id).to_owned(), number(cell)? as usize, number(share)?));
                }
                _ => bail!("bilinmeyen kelime: '{name}'\n{USAGE}"),
            }
        }
        // A mark names an item given by an `item` word, wherever among the words it stands.
        for (id, item) in &mut staging.items {
            item.is_marked = marked_cells.iter().any(|(marked_id, cell)| marked_id == id && *cell == item.cell);
            item.rest_share = resting_cells.iter().find(|(resting_id, cell, _)| resting_id == id && *cell == item.cell).map_or(0.0, |(_, _, share)| *share);
        }
        Ok(staging)
    }
}

/// The middle of the part `id` (or of one of its cells) on the surface.
fn middle_of(host: &InterfaceHost, screen: ScreenHandle, id: &str, cell: Option<usize>, scale: f32) -> Result<[f32; 2]> {
    let view = host.desktop.view(screen).context("ekran açık değil")?;
    let element = view.structure().find(id).ok_or_else(|| anyhow!("'#{id}' bu ekranda yok"))?;
    let rectangle = match cell {
        Some(cell) => {
            let style = view.style(element).context("ekran henüz yerleştirilmedi")?;
            hyunasf_ui::slots::SlotGridStyle::from_style(style).resolve(view.rectangle(element), scale).cell_rectangle(cell).ok_or_else(|| anyhow!("'#{id}' içinde {cell}. hücre yok"))?
        }
        None => view.rectangle(element),
    };
    Ok([rectangle.left + rectangle.width * 0.5, rectangle.top + rectangle.height * 0.5])
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [theme_directory, screen_name, output_path, rest @ ..] = arguments.as_slice() else { bail!(USAGE) };
    let number = |index: usize, default: f32| rest.get(index).map_or(Ok(default), |word| word.parse::<f32>().map_err(|_| anyhow!("sayı bekleniyordu: '{word}'\n{USAGE}")));
    let (width, height, scale) = (number(0, DEFAULT_SURFACE_SIZE.0 as f32)?, number(1, DEFAULT_SURFACE_SIZE.1 as f32)?, number(2, 1.0)?);
    let staging = Staging::parse(rest.get(3..).unwrap_or_default())?;

    let pack_directory = pack_directory()?;
    let packs = PackCollection::open(&pack_directory).with_context(|| format!("paket klasörü açılamadı: {}", pack_directory.display()))?;
    let resources = ResourceManager::new(packs, ResourceBudgets::default());
    let mut context = pollster::block_on(GpuContext::new_offscreen(SurfaceSize::new(width as u32, height as u32)))?;
    let DiscoveredFont { face, .. } = discover_interface_font()?;
    let mut renderer = Renderer::with_font(&context, face);

    let texts = InterfaceTexts::from_packs(resources.packs(), INTERFACE_LANGUAGE).map_err(|error| eprintln!("uyarı: {error:#}")).unwrap_or_default();
    let mut host = InterfaceHost::new(PathBuf::from(theme_directory), texts);
    let screen = host.open_screen(screen_name, &[], ScreenRole::Window)?;
    let surface = InterfaceSurface { viewport_size: [width, height], scale };
    {
        let view = host.desktop.view_mut(screen).context("ekran açılamadı")?;
        let mut slot_parts: Vec<&String> = staging.items.iter().map(|(id, _)| id).collect();
        slot_parts.sort();
        slot_parts.dedup();
        for id in slot_parts {
            view.set_slot_items(id, staging.items.iter().filter(|(item_id, _)| item_id == id).map(|(_, item)| item.clone()).collect());
        }
        staging.usable_cells.iter().for_each(|(id, count)| view.set_usable_cell_count(id, Some(*count)));
        staging.sizes.iter().for_each(|(id, size)| view.set_content_size(id, Some(*size)));
        staging.selected.iter().for_each(|id| view.set_selected(id, true));
        staging.disabled.iter().for_each(|id| view.set_disabled(id, true));
        staging.texts.iter().for_each(|(id, text)| view.set_text(id, text.clone()));
        staging.hidden.iter().for_each(|id| view.set_hidden(id, true));
        staging.classes.iter().for_each(|(id, class)| view.set_class(id, class, true));
        let mut lists: Vec<&String> = staging.rows.iter().map(|(list, _)| list).collect();
        lists.sort();
        lists.dedup();
        for list in lists {
            view.set_list_rows(list, staging.rows.iter().filter(|(row_list, _)| row_list == list).map(|(_, row)| row.clone()).collect());
        }
        staging.slides.iter().for_each(|(id, share)| view.set_slider_share(id, *share));
        staging.scrolls.iter().for_each(|(list, distance)| view.set_list_scroll(list, *distance));
    }
    // The pointer needs to know where the parts are: lay out, act, lay out again inside `prepare_frame`.
    host.layout(surface, &context, &mut renderer, &resources);
    if let Some((id, cell)) = &staging.carried {
        host.desktop.pointer_moved(Some(middle_of(&host, screen, id, Some(*cell), scale)?));
        host.desktop.pointer_button_changed(PointerButton::Primary, true);
        host.desktop.pointer_button_changed(PointerButton::Primary, false);
        if host.desktop.carried_item().is_none() {
            bail!("'#{id}' içinde {cell}. hücrede taşınacak eşya yok");
        }
    }
    let pointer = match &staging.hovered {
        Some(id) => Some(middle_of(&host, screen, id, None, scale)?),
        None => staging.pointer,
    };
    if pointer.is_some() {
        host.desktop.pointer_moved(pointer);
    }
    if staging.is_pressed {
        host.desktop.pointer_button_changed(PointerButton::Primary, true);
    }

    host.prepare_frame(surface, &context, &mut renderer, &resources);
    for problem in &host.problems {
        eprintln!("uyarı: {problem}");
    }
    let mut draw_list = DrawList::new();
    host.draw(&mut draw_list);
    // Nothing of the world is drawn; the view only carries the background color.
    let camera = Camera { pose: CameraPose { eye: glam::Vec3::NEG_Y, target: glam::Vec3::ZERO, up: WORLD_UP }, projection: PerspectiveProjection::game_default(1.0) };
    if renderer.render(&mut context, &FrameView::new(camera, DirectionalLight::default(), BACKGROUND_COLOR), &draw_list) != FrameOutcome::Presented {
        bail!("kare çizilemedi");
    }
    write_png(&context.capture_image()?, &PathBuf::from(output_path))?;
    let part_count = host.desktop.view(screen).map_or(0, |view| view.structure().elements().len());
    println!("{output_path} yazıldı ({part_count} parça, {} uyarı)", host.problems.len());
    Ok(())
}
