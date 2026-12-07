//! Unit tests of `src/shared/assets/src/formats/sub_image.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn relative_and_absolute_images() {
    let relative = SubImage::parse(b"title subImage\r\nversion 2.0\r\nimage \"45019.dds\"\r\nleft 0\r\ntop 0\r\nright 96\r\nbottom 96\r\n", "icon/hair/45019.sub").unwrap();
    assert_eq!(relative, SubImage { image_path: "icon/hair/45019.dds".to_string(), left: 0, top: 0, right: 96, bottom: 96 });
    let absolute = SubImage::parse(b"version 1.0\nimage \"d:\\ymir work\\ui\\sheet.tga\"\nleft 1\ntop 2\nright 3\nbottom 4\n", "icon/a.sub").unwrap();
    assert_eq!(absolute.image_path, "d:/ymir work/ui/sheet.tga");
    let version_one = SubImage::parse(b"title subImage\nversion 1.0\nimage \"Windows.dds\"\nleft 0\ntop 152\nright 156\nbottom 340\n", "d:/ymir work/ui/game/windows/equipment_base.sub").unwrap();
    assert_eq!(version_one.image_path, "d:/ymir work/ui/Windows.dds");
    assert!(SubImage::parse(b"title subImage\nimage \"a.dds\"\n", "a.sub").is_none());
}
