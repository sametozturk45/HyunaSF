//! `classic-theme`: generation on small dumps written to a temporary folder, and on the real uiscript dump.
//!
//! The real dump test dumps the client packs with `uiscript-dump`, regenerates the whole theme from that dump and
//! compares it with the generated files the client keeps in `src/client/app/themes/classic/` (those were written by
//! the old Python tools `dump-uiscript.py` + `generate-classic-theme.py`; apart from the generator's name in the
//! header they must be the same). So the whole chain packs -> dump -> theme is checked. It is skipped silently when
//! the client packs are not there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hyunasf_tools::classic_theme::names::NameTable;
use hyunasf_tools::classic_theme::pictures::{PackPictureSource, PictureCatalogue, PictureSource};
use hyunasf_tools::classic_theme::report::GenerationReport;
use hyunasf_tools::classic_theme::{GENERATED_FILE_MARK, GENERATOR_NAME, GenerationInput, collect_dump_files, generate};
use hyunasf_tools::uiscript_dump::{DEFAULT_CLIENT_SOURCE, DumpOptions, PackSource, run_dump};
use serde_json::{Value, json};

/// The generator's name in the files the Python tool wrote.
const PYTHON_GENERATOR_NAME: &str = "tools/client-ui/generate-classic-theme.py";

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repository root")
}

/// An empty folder of its own under the system's temporary folder.
fn scratch_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("hyunasf-classic-theme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn tab_button(name: &str) -> Value {
    json!({"name": name, "type": "radio_button", "x": 0, "y": 0, "default_image": "tab_01.sub", "over_image": "tab_02.sub", "down_image": "tab_03.sub"})
}

fn write_dumps(folder: &Path, windows: &[(&str, Vec<Value>)]) -> BTreeMap<String, PathBuf> {
    for (screen_name, children) in windows {
        let dump = json!({"source": {"path": format!("uiscript/{screen_name}.py")},
                          "window": {"name": "TestWindow", "x": 0, "y": 0, "width": 200, "height": 100, "children": children}});
        std::fs::write(folder.join(format!("{screen_name}.json")), dump.to_string()).unwrap();
    }
    collect_dump_files(folder, &NameTable::default(), &[]).unwrap()
}

fn sorted_file_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn known_pictures() -> PictureCatalogue {
    PictureCatalogue::with_known_sizes(["tab_01.sub", "tab_02.sub", "tab_03.sub"].map(|path| (path.to_string(), [30.0, 20.0])))
}

#[test]
fn include_limits_the_written_screens_but_not_the_common_file() {
    let dump_folder = scratch_folder("include-dump");
    let output_folder = scratch_folder("include-output");
    let dump_files = write_dumps(&dump_folder, &[("first", vec![tab_button("A"), tab_button("B")]), ("second", vec![tab_button("C"), tab_button("D")])]);
    let name_table = NameTable::from_data(&json!({"screens": {"second": {"screen": "renamed"}}})).unwrap();
    let include = vec!["renamed".to_string()];
    let input = GenerationInput { output_folder: &output_folder, name_table: &name_table, include_patterns: &include, picture_source: None };
    let mut report = GenerationReport::default();
    let screens = generate(&dump_files, &mut known_pictures(), &input, &mut report).unwrap();
    assert_eq!(screens, ["renamed"]);
    assert_eq!(sorted_file_names(&output_folder), ["common.css", "renamed.css", "renamed.ui"]);
    assert!(std::fs::read_to_string(output_folder.join("common.css")).unwrap().contains(".tab-selectable {"));
    assert_eq!(report.renamed_screens, vec![("second".to_string(), "renamed".to_string())]);
    let _ = std::fs::remove_dir_all(dump_folder);
    let _ = std::fs::remove_dir_all(output_folder);
}

#[test]
fn the_names_table_chooses_between_two_scripts_of_one_name() {
    let dump_folder = scratch_folder("source-dump");
    let common_folder = dump_folder.join("locale/common/ui");
    std::fs::create_dir_all(&common_folder).unwrap();
    for file in [dump_folder.join("both.json"), common_folder.join("both.json"), common_folder.join("common-only.json")] {
        std::fs::write(file, "{}").unwrap();
    }
    let table = |screen_name: &str, source: &str| NameTable::from_data(&json!({"screens": {screen_name: {"source": source}}})).unwrap();
    let chosen = |name_table: &NameTable| collect_dump_files(&dump_folder, name_table, &[]).unwrap()["both"].clone();
    assert_eq!(chosen(&NameTable::default()), common_folder.join("both.json"));
    assert_eq!(chosen(&table("both", "locale/common/ui")), common_folder.join("both.json"));
    assert_eq!(chosen(&table("both", "uiscript")), dump_folder.join("both.json"));
    let error = collect_dump_files(&dump_folder, &table("common-only", "uiscript"), &[]).unwrap_err();
    assert!(error.to_string().contains("common-only: `source` klasöründe dökümü yok: uiscript"), "{error}");
    let _ = std::fs::remove_dir_all(dump_folder);
}

#[test]
fn a_full_run_removes_generated_files_of_screens_that_are_gone() {
    let dump_folder = scratch_folder("stale-dump");
    let output_folder = scratch_folder("stale-output");
    let dump_files = write_dumps(&dump_folder, &[("first", vec![])]);
    std::fs::write(output_folder.join("old.ui"), format!("// old, klasik tema. {GENERATED_FILE_MARK}: elle düzenlemeyin.\n")).unwrap();
    std::fs::write(output_folder.join("mine.css"), "/* elle yazıldı */\n").unwrap();
    let name_table = NameTable::default();
    let input = GenerationInput { output_folder: &output_folder, name_table: &name_table, include_patterns: &[], picture_source: None };
    generate(&dump_files, &mut known_pictures(), &input, &mut GenerationReport::default()).unwrap();
    assert_eq!(sorted_file_names(&output_folder), ["common.css", "first.css", "first.ui", "mine.css"]);
    let _ = std::fs::remove_dir_all(dump_folder);
    let _ = std::fs::remove_dir_all(output_folder);
}

#[test]
fn a_names_table_that_does_not_fit_writes_nothing() {
    let dump_folder = scratch_folder("broken-dump");
    let output_folder = scratch_folder("broken-output");
    let dump_files = write_dumps(&dump_folder, &[("first", vec![])]);
    let name_table = NameTable::from_data(&json!({"screens": {"first": {"identifiers": {"no-such-part": "x"}}}})).unwrap();
    let input = GenerationInput { output_folder: &output_folder, name_table: &name_table, include_patterns: &[], picture_source: None };
    let error = generate(&dump_files, &mut known_pictures(), &input, &mut GenerationReport::default()).unwrap_err();
    assert!(error.to_string().contains("ekranda yok: no-such-part"), "{error}");
    assert!(sorted_file_names(&output_folder).is_empty());
    let _ = std::fs::remove_dir_all(dump_folder);
    let _ = std::fs::remove_dir_all(output_folder);
}

#[test]
fn real_dump_reproduces_the_generated_theme_files_of_the_client() {
    let root = repository_root();
    let pack_folder = root.join("data/client/pack");
    if !pack_folder.is_dir() {
        return;
    }
    let (Ok(packs), Ok(script_source)) = (PackPictureSource::open(&pack_folder), PackSource::open(&pack_folder)) else {
        return;
    };
    let dump_folder = scratch_folder("real-dump");
    let dump_options = DumpOptions {
        output_folder: dump_folder.clone(),
        include_patterns: Vec::new(),
        locale: "tr".to_string(),
        overrides: Vec::new(),
        client_source: Some(root.join(DEFAULT_CLIENT_SOURCE)),
        repository_root: root.clone(),
        keep_sources: None,
    };
    run_dump(&script_source, &dump_options).unwrap();
    let name_table = NameTable::load(&root.join("tools/client-ui/classic-theme-names.json")).unwrap();
    let dump_files = collect_dump_files(&dump_folder, &name_table, &[]).unwrap();
    if !dump_files.contains_key("inventorywindowex") {
        return;
    }
    assert!(dump_files["inventorywindow"].ends_with("locale/common/ui/inventorywindow.json"));
    // The client opens `UIScript/dragonsoulwindow.py` (six grades), not the one of `locale/common/ui/` (five).
    assert_eq!(dump_files["dragonsoulwindow"], dump_folder.join("dragonsoulwindow.json"));
    let output_folder = scratch_folder("real");
    let input = GenerationInput { output_folder: &output_folder, name_table: &name_table, include_patterns: &[], picture_source: Some(&packs as &dyn PictureSource) };
    let mut report = GenerationReport::default();
    let screens = generate(&dump_files, &mut PictureCatalogue::default(), &input, &mut report).unwrap();
    assert!(report.failed_screens.is_empty(), "{:?}", report.failed_screens);
    for screen in ["area-map", "character", "chest", "dragon-soul", "dragon-soul-refine", "inventory", "item-count", "item-question", "mini-map", "popup", "question", "shop", "special-inventory", "storage", "storage-password", "storage-password-change", "task-bar", "trade", "whisper"] {
        assert!(screens.iter().any(|name| name == screen), "{screen} not written");
    }

    let inventory_style = std::fs::read_to_string(output_folder.join("inventory.css")).unwrap();
    let inventory_structure = std::fs::read_to_string(output_folder.join("inventory.ui")).unwrap();
    let common = std::fs::read_to_string(output_folder.join("common.css")).unwrap();
    // The names table says the dialog opens in the middle of the screen; its script says 125 left of the middle.
    assert!(std::fs::read_to_string(output_folder.join("item-question.css")).unwrap().contains("#question-dialog { left: 50%; top: 50%; margin: -52 0 0 -170; width: 340; height: 105; }"));
    assert!(inventory_style.contains("#inventory { right: 20; bottom: 57; width: 178; height: 545; }"));
    assert!(inventory_style.contains("#bag { left: 8; top: 246; columns: 5; rows: 9; cell-size: 32;"));
    assert!(inventory_style.contains("#weapon { left: 29; top: 5; width: 32; height: 96; }"));
    for heading in ["window#inventory {", "slot#belt", "button#sort-button", "text#title \"@INVENTORY_TITLE\"", "tooltip#item-tooltip"] {
        assert!(inventory_structure.contains(heading), "{heading}");
    }
    assert!(common.contains("* { position: absolute; }"));
    assert!(common.contains("slot { width: 32; height: 32; }"));
    // The thin board of the system dialog is filled by its frame: no helper part.
    assert!(common.contains(".thin-board { frame-fill: #00000082; }"));
    assert!(!std::fs::read_to_string(output_folder.join("systemdialog.ui")).unwrap().contains("thin-board-fill"));

    let stones = std::fs::read_to_string(output_folder.join("dragon-soul.css")).unwrap();
    assert!(stones.contains("#dragon-soul { right: 175; bottom: 77; width: 287; height: 525; }"));
    assert!(stones.contains("#grade-6 {") && stones.contains("#stone-6 {") && stones.contains("#kind-6 {"));

    assert!(inventory_structure.contains("button#sort-button { tooltip \"Otomatik düzenle\" }"));

    // The shop of a non-player character: what the screen logic binds, the parts of the other shop kinds hidden.
    let shop_structure = std::fs::read_to_string(output_folder.join("shop.ui")).unwrap();
    let shop_style = std::fs::read_to_string(output_folder.join("shop.css")).unwrap();
    for heading in ["window#shop {", "button#close.close-button", "text#title \"@SHOP_TITLE\"", "slots#items", "button#buy-button", "button#sell-button", "tooltip#item-tooltip.item-tooltip"] {
        assert!(shop_structure.contains(heading), "{heading}");
    }
    assert!(shop_style.contains("#items { left: 12; top: 34; columns: 5; rows: 8; cell-size: 32;"));
    assert!(shop_style.contains("#close-button, #middle-tab1, #middle-tab2, #small-tab1, #small-tab2, #small-tab3 { display: none; }"));
    let tooltip_rows = |structure: &str| structure.lines().find(|line| line.contains("tooltip#item-tooltip")).map(|line| line.trim().to_string());
    assert_eq!(tooltip_rows(&shop_structure), tooltip_rows(&inventory_structure));

    // The trade: the old client opens it in the middle of the screen; its lights show the acceptance, not a click.
    let trade_structure = std::fs::read_to_string(output_folder.join("trade.ui")).unwrap();
    let trade_style = std::fs::read_to_string(output_folder.join("trade.css")).unwrap();
    for heading in ["window#trade {", "button#close.close-button", "text#title \"@EXCHANGE_TITLE\"", "slots#own-items", "slots#partner-items", "button#own-gem-button", "text#partner-gem \"", "\"@GEM_SYSTEM_NAME\"", "button#accept-button {"] {
        assert!(trade_structure.contains(heading), "{heading}");
    }
    assert!(!trade_structure.contains("\"Gaya\""));
    assert!(trade_style.contains("#trade { left: 50%; top: 50%; margin: -104 0 0 -145; width: 290; height: 209; }"));
    assert!(trade_style.contains("#own-items { left: 0; top: 0; columns: 4; rows: 3; cell-size: 32;"));
    assert!(trade_style.contains("#own-accept-light:selected, #partner-accept-light:selected { image: \"d:/ymir work/ui/game/windows/accept_button_on.sub\"; }"));
    assert_eq!(tooltip_rows(&trade_structure), tooltip_rows(&inventory_structure));

    // The storage: the old client builds the cells and the page buttons in code and makes the window as high as nine rows
    // need (`uisafebox.py` `SetTableSize`, 130 + 32 * 9); the mall, the same screen, opens beside it.
    let storage_structure = std::fs::read_to_string(output_folder.join("storage.ui")).unwrap();
    let storage_style = std::fs::read_to_string(output_folder.join("storage.css")).unwrap();
    for heading in ["window#storage-window {", "text#title \"@SAFE_TITLE\"", "slots#items", "button#page-1 {", "button#page-2 {", "button#page-3 {", "button#change-password-button.large-button", "button#close-button.large-button"] {
        assert!(storage_structure.contains(heading), "{heading}");
    }
    assert!(storage_style.contains("#storage-window, #board { height: 418; }"));
    assert!(storage_style.contains("#storage-window.mall { left: 284; }"));
    assert!(storage_style.contains("#items { left: 8; top: 35; columns: 5; rows: 9; cell-size: 32;"));
    assert_eq!(tooltip_rows(&storage_structure), tooltip_rows(&inventory_structure));

    // The two password windows open in the middle of the screen; the Tab key goes through the inputs in the file's order.
    // The heading is the one the old client sets when it asks (`localeInfo.PASSWORD_TITLE`), not the script's.
    assert!(std::fs::read_to_string(output_folder.join("storage-password.ui")).unwrap().contains("text#title \"Depo Şifresi\""));
    let password_style = std::fs::read_to_string(output_folder.join("storage-password.css")).unwrap();
    assert!(password_style.contains("#password-dialog { left: 50%; top: 50%; margin: -75 0 0 -125; width: 250; height: 150; }"));
    assert!(password_style.contains("#description { left: 8; width: 234; text-wrap: wrap; line-height: 12; }"));
    assert!(password_style.contains("#desc2 { display: none; }"));
    let change_structure = std::fs::read_to_string(output_folder.join("storage-password-change.ui")).unwrap();
    let input_places = ["input#old-password ", "input#new-password ", "input#new-password-again "].map(|input| change_structure.find(input).unwrap_or_else(|| panic!("{input}")));
    assert!(input_places.is_sorted(), "{input_places:?}");

    // The chest: the old client builds the cells in code and opens the window in the middle of the screen. Its two buttons in
    // one place are one button here, which looks different while there are several pages.
    let chest_structure = std::fs::read_to_string(output_folder.join("chest.ui")).unwrap();
    let chest_style = std::fs::read_to_string(output_folder.join("chest.css")).unwrap();
    for heading in ["window#chest {", "slot#chest-item", "slider#amount-slider.slider {", "button#open-button {", "text#open-label.button-label", "button#previous-page-button", "panel#page-number-box", "text#page-number \"1\"", "button#next-page-button", "slots#contents"] {
        assert!(chest_structure.contains(heading), "{heading}");
    }
    // The kit takes the first child of a slider for its handle.
    let slider_child = chest_structure.lines().skip_while(|line| !line.contains("slider#amount-slider")).nth(1).unwrap();
    assert!(slider_child.contains(".slider-cursor"), "{slider_child}");
    assert!(chest_style.contains("#chest { left: 50%; top: 50%; margin: -125 0 0 -250; width: 500; height: 250; }"));
    assert!(chest_style.contains("#contents { left: 8; top: 35; columns: 15; rows: 5; cell-size: 32;"));
    assert!(chest_style.contains("#open-chest-button-multiple { display: none; }"));
    for (state, picture) in [("", "default"), (":hover", "over"), (":pressed", "down")] {
        let rule = format!("#chest.several-pages #open-button{state} {{ image: \"d:/ymir work/ui/minigame/yutnori/yut_throw_button_{picture}.sub\"; }}");
        assert!(chest_style.contains(&rule), "{rule}");
    }
    assert_eq!(tooltip_rows(&chest_structure), tooltip_rows(&inventory_structure));

    // Every generated file the client keeps must be what the generator writes today.
    let theme_folder = root.join("src/client/app/themes/classic");
    let mut compared = 0;
    for file_name in sorted_file_names(&theme_folder) {
        let committed = std::fs::read_to_string(theme_folder.join(&file_name)).unwrap();
        if !committed.lines().next().unwrap_or_default().contains(GENERATED_FILE_MARK) {
            continue;
        }
        let generated = std::fs::read_to_string(output_folder.join(&file_name)).unwrap_or_default();
        assert_eq!(
            committed.replace(PYTHON_GENERATOR_NAME, GENERATOR_NAME),
            generated,
            "src/client/app/themes/classic/{file_name} differs from `hyunasf-tools classic-theme` (dump or names table changed?)"
        );
        compared += 1;
    }
    assert!(compared > 10, "only {compared} generated theme files found");
    let _ = std::fs::remove_dir_all(output_folder);
    let _ = std::fs::remove_dir_all(dump_folder);
}
