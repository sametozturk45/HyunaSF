//! Unit tests of `src/client/app/src/interface_pictures.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_sub_image_names_its_sheet_and_rectangle() {
    let sub_image = SubImage { image_path: "D:/Ymir Work/UI/Sheet.tga".to_owned(), left: 4, top: 8, right: 36, bottom: 40 };
    let location = PictureLocation::from_sub_image(&sub_image);
    assert_eq!(location.sheet_path, "d:/ymir work/ui/sheet.tga");
    assert_eq!(location.source, Some(PixelRectangle { left: 4.0, top: 8.0, right: 36.0, bottom: 40.0 }));
}
