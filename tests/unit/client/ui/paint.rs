//! Unit tests of `src/client/ui/src/paint.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::stylesheet::StyleSheet;

/// Every character is half as wide as the letters are high. Pictures named `corner` are 32 x 32, `row` 128 x
/// 32, `column` and the sword 32 x 128, the potion 48 x 48, everything else 128 x 128.
struct FixedSizes;

impl ContentMeasurer for FixedSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, path: &str) -> Option<[f32; 2]> {
        Some(match path {
            "corner" => [32.0, 32.0],
            "row" => [128.0, 32.0],
            "column" | "sword.tga" => [32.0, 128.0],
            "potion.tga" => [48.0, 48.0],
            "socket-frame" => [34.0, 34.0],
            "stone.tga" => [32.0, 32.0],
            _ => [128.0, 128.0],
        })
    }
}

struct Sample {
    structure: Structure,
    styles: Vec<ComputedStyle>,
    rectangles: Vec<LayoutRectangle>,
    hidden: Vec<bool>,
    texts: Vec<Option<String>>,
    slot_items: Vec<Vec<SlotItem>>,
    usable_cell_counts: Vec<Option<usize>>,
}

impl Sample {
    /// Every part gets the rectangle `area`.
    fn new(structure_source: &str, style_source: &str, area: LayoutRectangle) -> Self {
        let structure = Structure::parse(structure_source).unwrap();
        let styles = StyleSheet::parse(style_source).unwrap().computed_styles(&structure, &[]);
        let count = structure.elements().len();
        Self { hidden: crate::layout::hidden_elements(&structure, &styles), texts: structure.texts(), rectangles: vec![area; count], slot_items: vec![Vec::new(); count], usable_cell_counts: vec![None; count], styles, structure }
    }

    fn input(&self, scale: f32) -> PaintInput<'_> {
        PaintInput { structure: &self.structure, styles: &self.styles, rectangles: &self.rectangles, hidden: &self.hidden, texts: &self.texts, input_rules: &[], text_colors: &[], slot_items: &self.slot_items, first_shown_cells: &[], usable_cell_counts: &self.usable_cell_counts, clips: &[], hovered_cell: None, carried_cell: None, caret: None, scale }
    }
}

const AREA: LayoutRectangle = LayoutRectangle { left: 10.0, top: 20.0, width: 100.0, height: 50.0 };

fn picture(path: &str, tiled: bool) -> PaintContent {
    PaintContent::Picture { path: path.to_owned(), tint: WHITE, frame_insets: None, tiled }
}

#[test]
fn parts_are_painted_back_to_front_with_their_look() {
    let mut sample = Sample::new(
        "window#frame { image#base text#label \"Yang\" panel#empty panel#gone { text \"unseen\" } tooltip \"hint\" }",
        "#frame { shadow: #00000080 6 2 3; background: #000000; radius: 4; image: \"frame.tga\"; frame: 8 8 8 8; opacity: 0.5; }\n#base { image: \"base.sub\"; color: #ff0000; image-fit: tile; }\n#label { text-color: #ffd700; font-size: 10; }\n#empty { background: #ffffff; }\n#gone { display: none; }",
        AREA,
    );
    sample.rectangles[3] = LayoutRectangle::default();
    let commands = paint_commands(&sample.input(2.0), &FixedSizes);
    let contents: Vec<&PaintContent> = commands.iter().map(|command| &command.content).collect();
    assert_eq!(
        contents,
        [
            &PaintContent::Fill { color: [0.0, 0.0, 0.0, 128.0 / 255.0 * 0.5], corner_radius: 8.0, edge_softness: 12.0 },
            &PaintContent::Fill { color: [0.0, 0.0, 0.0, 0.5], corner_radius: 8.0, edge_softness: 0.0 },
            &PaintContent::Picture { path: "frame.tga".to_owned(), tint: [1.0, 1.0, 1.0, 0.5], frame_insets: Some([8.0; 4]), tiled: false },
            &PaintContent::Picture { path: "base.sub".to_owned(), tint: [1.0, 0.0, 0.0, 1.0], frame_insets: None, tiled: true },
            &PaintContent::Text { text: "Yang".to_owned(), size_pixels: 20.0, color: [1.0, 215.0 / 255.0, 0.0, 1.0] },
        ]
    );
    assert_eq!(commands[0].rectangle, LayoutRectangle { left: 14.0, top: 26.0, ..AREA }, "the shadow is shifted");
    assert_eq!((commands[1].element, commands[4].element, commands[4].rectangle), (sample.structure.find("frame").unwrap(), sample.structure.find("label").unwrap(), AREA));
}

#[test]
fn a_text_is_placed_inside_its_part_by_its_alignment() {
    let sample = Sample::new("text#middle \"abcd\" text#corner \"ab\" text#point \"abcd\"", "#middle { text-align: center center; }\n#corner { text-align: end; padding: 2 5; }\n#point { text-align: center; }", AREA);
    let mut sample = sample;
    sample.rectangles[2] = LayoutRectangle { left: 77.0, top: 3.0, width: 0.0, height: 0.0 };
    let commands = paint_commands(&sample.input(1.0), &FixedSizes);
    let places: Vec<[f32; 2]> = commands.iter().map(|command| [command.rectangle.left, command.rectangle.top]).collect();
    // Four characters are 24 wide and 12 high in a 100 x 50 part at (10, 20).
    assert_eq!(places, [[10.0 + 38.0, 20.0 + 19.0], [10.0 + 100.0 - 5.0 - 12.0, 20.0 + 2.0], [77.0 - 12.0, 3.0]]);
}

#[test]
fn a_frame_of_separate_pictures_surrounds_its_fill() {
    let sample = Sample::new(
        "panel#board panel#bar",
        "#board { frame-corners: \"corner\" \"corner\" \"corner\" \"corner\"; frame-edges: \"row\" \"column\" \"row\" \"column\"; frame-fill: \"fill\"; }\n#bar { frame-edges: none \"corner\" none \"corner\"; frame-fill: \"fill\"; }",
        LayoutRectangle { left: 0.0, top: 0.0, width: 200.0, height: 100.0 },
    );
    let commands = paint_commands(&sample.input(1.0), &FixedSizes);
    let step = |index: usize| (commands[index].rectangle, commands[index].content.clone());
    let at = |left: f32, top: f32, width: f32, height: f32| LayoutRectangle { left, top, width, height };
    assert_eq!(commands.len(), 9 + 3);
    assert_eq!(step(0), (at(32.0, 32.0, 136.0, 36.0), picture("fill", true)));
    assert_eq!(step(1), (at(32.0, 0.0, 136.0, 32.0), picture("row", true)));
    assert_eq!(step(2), (at(32.0, 68.0, 136.0, 32.0), picture("row", true)));
    assert_eq!(step(3), (at(0.0, 32.0, 32.0, 36.0), picture("column", true)));
    assert_eq!(step(4), (at(168.0, 32.0, 32.0, 36.0), picture("column", true)));
    assert_eq!(step(5), (at(0.0, 0.0, 32.0, 32.0), picture("corner", false)));
    assert_eq!(step(7), (at(168.0, 68.0, 32.0, 32.0), picture("corner", false)));
    // A bar: a picture at each end, the fill between them over the whole height.
    assert_eq!(step(9), (at(32.0, 0.0, 136.0, 100.0), picture("fill", true)));
    assert_eq!(step(10), (at(0.0, 0.0, 32.0, 100.0), picture("corner", true)));
    assert_eq!(step(11), (at(168.0, 0.0, 32.0, 100.0), picture("corner", true)));
}

#[test]
fn a_border_runs_along_the_inside_and_a_frame_can_be_filled_with_a_color() {
    let sample = Sample::new(
        "panel#bar panel#thin",
        "#bar { border-color: #333333 #b3b3b3 #b3b3b3 #333333; }\n#thin { border-color: #ffffff; border-width: 2 0; frame-corners: \"corner\" \"corner\" \"corner\" \"corner\"; frame-fill: #00000080; }",
        LayoutRectangle { left: 0.0, top: 0.0, width: 200.0, height: 100.0 },
    );
    let commands = paint_commands(&sample.input(1.0), &FixedSizes);
    let at = |left: f32, top: f32, width: f32, height: f32| LayoutRectangle { left, top, width, height };
    let fill = |red: f32, alpha: f32| PaintContent::Fill { color: [red, red, red, alpha], corner_radius: 0.0, edge_softness: 0.0 };
    let (dark, light) = (51.0 / 255.0, 179.0 / 255.0);
    let steps: Vec<(LayoutRectangle, PaintContent)> = commands.into_iter().map(|command| (command.rectangle, command.content)).collect();
    assert_eq!(steps[..4], [(at(0.0, 0.0, 200.0, 1.0), fill(dark, 1.0)), (at(0.0, 99.0, 200.0, 1.0), fill(light, 1.0)), (at(0.0, 1.0, 1.0, 98.0), fill(dark, 1.0)), (at(199.0, 1.0, 1.0, 98.0), fill(light, 1.0))]);
    // Only the top and bottom lines have a width; the color fills what the corners leave free.
    assert_eq!(steps[4..7], [(at(0.0, 0.0, 200.0, 2.0), fill(1.0, 1.0)), (at(0.0, 98.0, 200.0, 2.0), fill(1.0, 1.0)), (at(32.0, 32.0, 136.0, 36.0), fill(0.0, 128.0 / 255.0))]);
    assert_eq!(steps.len(), 7 + 4);
}

#[test]
fn a_slot_part_draws_its_items_and_the_cell_under_the_pointer() {
    let mut sample = Sample::new("slots#bag", "#bag { columns: 5; rows: 9; cell-size: 32; cell-highlight: #ffffff40; font-size: 10; }", LayoutRectangle { left: 100.0, top: 0.0, width: 160.0, height: 288.0 });
    let bag = sample.structure.find("bag").unwrap();
    sample.slot_items[0] = vec![SlotItem { height_cells: 2, ..SlotItem::new(1, "sword.tga") }, SlotItem { count_text: Some("200".to_owned()), ..SlotItem::new(5, "potion.tga") }];
    let input = PaintInput { hovered_cell: Some((bag, 6)), carried_cell: Some((bag, 5)), ..sample.input(1.0) };
    let commands = paint_commands(&input, &FixedSizes);
    let at = |left: f32, top: f32, width: f32, height: f32| LayoutRectangle { left, top, width, height };
    let steps: Vec<(LayoutRectangle, PaintContent)> = commands.into_iter().map(|command| (command.rectangle, command.content)).collect();
    let carried = [1.0, 1.0, 1.0, CARRIED_ITEM_OPACITY];
    assert_eq!(
        steps,
        [
            // Pictures are drawn a cell wide and keep their shape, whatever height the logic gave the item.
            (at(132.0, 0.0, 32.0, 128.0), picture("sword.tga", false)),
            (at(100.0, 32.0, 32.0, 32.0), PaintContent::Picture { path: "potion.tga".to_owned(), tint: carried, frame_insets: None, tiled: false }),
            (at(100.0 + 32.0 - 15.0, 32.0 + 32.0 - 10.0, 15.0, 10.0), PaintContent::Text { text: "200".to_owned(), size_pixels: 10.0, color: carried }),
            // Cell 6 is the lower half of the sword: the whole sword is highlighted.
            (at(132.0, 0.0, 32.0, 64.0), PaintContent::Fill { color: [1.0, 1.0, 1.0, 64.0 / 255.0], corner_radius: 0.0, edge_softness: 0.0 }),
        ]
    );
}

#[test]
fn a_tooltips_lines_stand_under_each_other_and_take_their_looks_from_its_children() {
    let sample = Sample::new(
        "slots#bag { tooltip#hint { text.title text.positive } }",
        "#hint { left: 0; top: 0; padding: 10; min-width: 100; line-height: 17; gap: 5; text-align: center; text-color: #808080; font-size: 10; }\n#hint .title { text-color: #ff0000; font-size: 20; }\n#hint .positive { text-color: #00ff00; }",
        AREA,
    );
    let hint = sample.structure.find("hint").unwrap();
    let input = sample.input(1.0);
    assert!(paint_commands(&input, &FixedSizes).is_empty(), "the children of a tooltip are no parts of their own");
    let lines = [TooltipLine::classed("Sword", "title"), TooltipLine::gap(), TooltipLine::classed("+5", "positive"), TooltipLine::classed("odd", "unknown"), TooltipLine::plain("plain")];
    let commands = tooltip_commands(&input, hint, &lines, [50.0, 60.0], [800.0, 600.0], &FixedSizes);
    let texts: Vec<(&str, f32, f32, f32, [f32; 4])> = commands.iter().filter_map(|command| if let PaintContent::Text { text, size_pixels, color } = &command.content { Some((text.as_str(), command.rectangle.left, command.rectangle.top, *size_pixels, *color)) } else { None }).collect();
    let (red, green, grey) = ([1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]);
    // The title is 50 wide (5 letters of size 20): narrower than the least width, so the box is 100 wide and
    // every line is centred in the 80 between the paddings.
    assert_eq!(texts, [("Sword", 75.0, 70.0, 20.0, red), ("+5", 95.0, 92.0, 10.0, green), ("odd", 93.0, 109.0, 10.0, grey), ("plain", 88.0, 126.0, 10.0, grey)]);
    assert_eq!(commands.len(), 4, "the tooltip has no background here");
    let widened = tooltip_commands(&input, hint, &[TooltipLine::classed("A very long name indeed", "title")], [50.0, 60.0], [800.0, 600.0], &FixedSizes);
    assert_eq!((widened[0].rectangle.left, widened[0].rectangle.width), (60.0, 230.0));
}

#[test]
fn a_tooltip_entry_has_its_picture_in_a_frame_and_its_details_under_its_headline() {
    let sample = Sample::new(
        "slots#bag { tooltip#hint { text.socket text.positive } }",
        "#hint { left: 0; top: 0; padding: 10; line-height: 17; text-align: center; text-color: #808080; font-size: 10; }\n#hint .socket { image: \"socket-frame\"; left: -1; top: -1; padding: 2 0 1 40; height: 35; line-height: 16; text-align: start; }\n#hint .positive { text-color: #00ff00; }",
        AREA,
    );
    let (hint, input) = (sample.structure.find("hint").unwrap(), sample.input(1.0));
    let (green, grey) = ([0.0, 1.0, 0.0, 1.0], [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]);
    let stone = TooltipLine::entry("Stone", "socket", Some("stone.tga".to_owned()), vec![TooltipLine::classed("Strength +12", "positive")]);
    let lines = [TooltipLine::plain("Sword"), stone, TooltipLine::entry("Empty", "socket", None, Vec::new()), TooltipLine::plain("end")];
    let commands = tooltip_commands(&input, hint, &lines, [50.0, 60.0], [800.0, 600.0], &FixedSizes);
    let drawn: Vec<(&str, f32, f32)> = commands
        .iter()
        .filter_map(|command| match &command.content {
            PaintContent::Text { text, .. } => Some((text.as_str(), command.rectangle.left, command.rectangle.top)),
            PaintContent::Picture { path, .. } | PaintContent::PixelPicture { path, .. } | PaintContent::PictureTiledUpward { path, .. } => Some((path.as_str(), command.rectangle.left, command.rectangle.top)),
            PaintContent::Fill { .. } | PaintContent::Gradient { .. } | PaintContent::Embedded { .. } => None,
        })
        .collect();
    // The widest row is the stone's: 40 + 12 letters of 5 = 100, so the box is 120 wide. The plain lines are
    // centered in it, the entries' texts start 40 right of the rows' left edge (60). The frame sticks out one
    // pixel to the left and top of its row, the stone lies in its middle; an entry is 35 high.
    assert_eq!(
        drawn,
        [("Sword", 98.0, 70.0), ("socket-frame", 59.0, 86.0), ("stone.tga", 60.0, 87.0), ("Stone", 100.0, 89.0), ("Strength +12", 100.0, 105.0), ("socket-frame", 59.0, 121.0), ("Empty", 100.0, 124.0), ("end", 103.0, 157.0)]
    );
    let colors: Vec<[f32; 4]> = commands.iter().filter_map(|command| if let PaintContent::Text { color, .. } = &command.content { Some(*color) } else { None }).collect();
    assert_eq!(colors, [grey, grey, green, grey, grey]);
    // A long list of details makes the entry higher than its least height.
    let detailed = TooltipLine::entry("Stone", "socket", None, vec![TooltipLine::plain("a"), TooltipLine::plain("b"), TooltipLine::plain("c")]);
    let commands = tooltip_commands(&input, hint, &[detailed, TooltipLine::plain("end")], [0.0, 0.0], [800.0, 600.0], &FixedSizes);
    assert_eq!(commands.last().map(|command| command.rectangle.top), Some(10.0 + 2.0 + 4.0 * 16.0 + 1.0));
}

#[test]
fn marked_items_get_the_slot_parts_mark_over_them() {
    let style = |mark: &str| format!("#bag {{ position: absolute; left: 0; top: 0; columns: 2; rows: 2; cell-size: 32; item-mark: {mark}; }}");
    let marks_of = |mark: &str| {
        let mut sample = Sample::new("slots#bag", &style(mark), AREA);
        let bag = sample.structure.find("bag").unwrap();
        sample.slot_items[bag.index()] = vec![SlotItem { is_marked: true, height_cells: 2, ..SlotItem::new(0, "sword.tga") }, SlotItem::new(1, "potion.tga")];
        paint_commands(&sample.input(1.0), &FixedSizes).into_iter().skip(1).map(|command| (command.rectangle, command.content)).collect::<Vec<_>>()
    };
    let at = |left: f32, top: f32, width: f32, height: f32| LayoutRectangle { left: AREA.left + left, top: AREA.top + top, width, height };
    // A color covers the marked item (the sword is 32 x 128 here); the unmarked potion follows unmarked.
    let colored = marks_of("#ff000080");
    assert_eq!(colored[0], (at(0.0, 0.0, 32.0, 128.0), PaintContent::Fill { color: [1.0, 0.0, 0.0, 128.0 / 255.0], corner_radius: 0.0, edge_softness: 0.0 }));
    assert!(matches!(&colored[1].1, PaintContent::Picture { path, .. } if path == "potion.tga"));
    assert_eq!(colored.len(), 2);
    // A picture is laid over the item's top cell.
    assert_eq!(marks_of("\"corner\"")[0], (at(0.0, 0.0, 32.0, 32.0), PaintContent::Picture { path: "corner".to_owned(), tint: [1.0; 4], frame_insets: None, tiled: false }));
}

#[test]
fn a_tooltip_is_drawn_at_the_pointer_and_kept_on_the_surface() {
    let sample = Sample::new("button#tab { tooltip#hint \"unused\" }", "#hint { left: 10; top: 20; padding: 4 8; background: #000000; text-color: #ffd700; }", AREA);
    let hint = sample.structure.find("hint").unwrap();
    let input = sample.input(1.0);
    assert!(paint_commands(&input, &FixedSizes).is_empty(), "a tooltip is not drawn in place");
    let commands = tooltip_commands(&input, hint, &TooltipLine::lines_of("Envanter"), [100.0, 200.0], [800.0, 600.0], &FixedSizes);
    // Eight characters: 48 x 12, plus the padding.
    assert_eq!(commands[0].rectangle, LayoutRectangle { left: 110.0, top: 220.0, width: 64.0, height: 20.0 });
    assert_eq!(commands[0].content, PaintContent::Fill { color: [0.0, 0.0, 0.0, 1.0], corner_radius: 0.0, edge_softness: 0.0 });
    assert_eq!((commands[1].rectangle.left, commands[1].rectangle.top), (118.0, 224.0));
    assert_eq!(commands[1].content, PaintContent::Text { text: "Envanter".to_owned(), size_pixels: 12.0, color: [1.0, 215.0 / 255.0, 0.0, 1.0] });
    let cornered = tooltip_commands(&input, hint, &TooltipLine::lines_of("Envanter"), [790.0, 595.0], [800.0, 600.0], &FixedSizes);
    assert_eq!((cornered[0].rectangle.left, cornered[0].rectangle.top), (736.0, 580.0));
    assert!(tooltip_commands(&input, hint, &[], [0.0, 0.0], [800.0, 600.0], &FixedSizes).is_empty());
}

#[test]
fn dimmed_items_get_the_slot_parts_dim_color_over_them() {
    let fills_of = |style: &str| {
        let mut sample = Sample::new("slots#bag", style, AREA);
        let bag = sample.structure.find("bag").unwrap();
        sample.slot_items[bag.index()] = vec![SlotItem { is_dimmed: true, ..SlotItem::new(0, "skill.tga") }, SlotItem::new(1, "potion.tga")];
        paint_commands(&sample.input(1.0), &FixedSizes).into_iter().filter_map(|command| if let PaintContent::Fill { color, .. } = command.content { Some((command.rectangle.left - AREA.left, color)) } else { None }).collect::<Vec<_>>()
    };
    // Only the dimmed item is covered (the first cell); a slot part that names no color leaves it as it is.
    assert_eq!(fills_of("#bag { position: absolute; left: 0; top: 0; columns: 2; rows: 1; cell-size: 32; item-dim: #00000080; }"), [(0.0, [0.0, 0.0, 0.0, 128.0 / 255.0])]);
    assert!(fills_of("#bag { position: absolute; left: 0; top: 0; columns: 2; rows: 1; cell-size: 32; }").is_empty());
}

#[test]
fn a_resting_item_is_covered_from_its_top_by_the_share_of_its_rest_that_is_left() {
    let fills_of = |style: &str, rest_share: f32| {
        let mut sample = Sample::new("slots#bar", style, AREA);
        let bar = sample.structure.find("bar").unwrap();
        sample.slot_items[bar.index()] = vec![SlotItem { rest_share, ..SlotItem::new(1, "skill.tga") }, SlotItem::new(0, "potion.tga")];
        paint_commands(&sample.input(1.0), &FixedSizes).into_iter().filter_map(|command| if let PaintContent::Fill { color, .. } = command.content { Some((command.rectangle.left - AREA.left, command.rectangle.top - AREA.top, command.rectangle.height, color)) } else { None }).collect::<Vec<_>>()
    };
    const STYLE: &str = "#bar { position: absolute; left: 0; top: 0; columns: 2; rows: 1; cell-size: 32; item-rest: #00000080; }";
    let cover = [0.0, 0.0, 0.0, 128.0 / 255.0];
    // Only the resting item (the second cell) is covered: all of it right after its use, less and less after.
    let height_of_picture = fills_of(STYLE, 1.0)[0].2;
    assert_eq!(fills_of(STYLE, 1.0), [(32.0, 0.0, height_of_picture, cover)]);
    assert_eq!(fills_of(STYLE, 0.25), [(32.0, 0.0, (height_of_picture * 0.25).round(), cover)]);
    assert!(fills_of(STYLE, 0.0).is_empty(), "ready again: no cover");
    assert!(fills_of("#bar { position: absolute; left: 0; top: 0; columns: 2; rows: 1; cell-size: 32; }", 0.5).is_empty(), "a slot part that names no color leaves it as it is");
}

#[test]
fn a_picture_can_be_tiled_from_the_bottom_upwards() {
    let sample = Sample::new("window#frame { image#mark image#plain }", "#mark { image: \"mark.sub\"; image-fit: tile-up; color: #ff0000; } #plain { image: \"plain.sub\"; image-fit: tile; }", AREA);
    let contents: Vec<PaintContent> = paint_commands(&sample.input(1.0), &FixedSizes).into_iter().map(|command| command.content).collect();
    assert_eq!(contents, [PaintContent::PictureTiledUpward { path: "mark.sub".to_owned(), tint: [1.0, 0.0, 0.0, 1.0] }, picture("plain.sub", true)]);
}

#[test]
fn a_covering_picture_keeps_its_proportions_and_is_cut_off_at_the_part() {
    // The part is 100 x 50 and the picture 128 x 32: as high as the part it is 200 wide, 50 too much on either side.
    let sample = Sample::new("window#frame { image#wide }", "#wide { image: \"row\"; image-fit: cover; }", AREA);
    let commands = paint_commands(&sample.input(1.0), &FixedSizes);
    let [command] = &commands[..] else { panic!("one step: {commands:?}") };
    assert_eq!((command.rectangle, command.clip), (LayoutRectangle { left: -40.0, top: 20.0, width: 200.0, height: 50.0 }, Some(AREA)));
    assert_eq!(command.content, picture("row", false));
    // A picture that is too high loses its upper and lower end; inside a list it is cut off at both.
    let tall = Sample::new("window#frame { image#tall }", "#tall { image: \"column\"; image-fit: cover; }", AREA);
    let list = LayoutRectangle { left: 0.0, top: 0.0, width: 60.0, height: 40.0 };
    let clips = [None, Some(list)];
    let commands = paint_commands(&PaintInput { clips: &clips, ..tall.input(1.0) }, &FixedSizes);
    assert_eq!((commands[0].rectangle, commands[0].clip), (LayoutRectangle { left: 10.0, top: -155.0, width: 100.0, height: 400.0 }, Some(LayoutRectangle { left: 10.0, top: 20.0, width: 50.0, height: 20.0 })));
}

#[test]
fn a_part_can_hold_what_the_program_draws() {
    let sample = Sample::new("window#frame { panel#map }", "#map { background: #000000; radius: 25; content: mini-map; }", AREA);
    let contents: Vec<PaintContent> = paint_commands(&sample.input(2.0), &FixedSizes).into_iter().map(|command| command.content).collect();
    // Over the part's own background, with the part's (scaled) corners.
    assert_eq!(contents, [PaintContent::Fill { color: [0.0, 0.0, 0.0, 1.0], corner_radius: 50.0, edge_softness: 0.0 }, PaintContent::Embedded { name: "mini-map".to_owned(), corner_radius: 50.0 }]);
}


#[test]
fn a_background_of_two_colors_runs_from_the_upper_to_the_lower_one() {
    let sample = Sample::new("panel#shade", "#shade { background: #00000000 #ff0000; radius: 4; opacity: 0.5; }", AREA);
    let commands = paint_commands(&sample.input(2.0), &FixedSizes);
    assert_eq!(commands.into_iter().map(|command| command.content).collect::<Vec<_>>(), [PaintContent::Gradient { upper_color: [0.0; 4], lower_color: [1.0, 0.0, 0.0, 0.5], corner_radius: 8.0 }]);
}

#[test]
fn cells_that_take_no_items_are_covered_with_a_color_or_a_picture() {
    let mut sample = Sample::new("slots#dark slots#capped slots#plain", "slots { columns: 5; rows: 1; }\n#dark { cell-lock: #000000; }\n#capped { cell-lock: \"cap.tga\"; }", AREA);
    assert!(paint_commands(&sample.input(1.0), &FixedSizes).is_empty(), "nothing is locked unless the logic says so");
    sample.usable_cell_counts = vec![Some(3); 3];
    let commands = paint_commands(&sample.input(1.0), &FixedSizes);
    let covers: Vec<(f32, PaintContent)> = commands.iter().map(|command| (command.rectangle.left, command.content.clone())).collect();
    let black = PaintContent::Fill { color: [0.0, 0.0, 0.0, 1.0], corner_radius: 0.0, edge_softness: 0.0 };
    assert_eq!(covers, [(70.0, black.clone()), (90.0, black), (70.0, picture("cap.tga", false)), (90.0, picture("cap.tga", false))], "the cells are 20 wide");
}
