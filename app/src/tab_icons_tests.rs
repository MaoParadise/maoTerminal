use std::io::Cursor;

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, ImageFormat, Rgba, RgbaImage};

use super::*;

fn png_of_size(width: u32, height: u32) -> Vec<u8> {
    let image = RgbaImage::from_pixel(width, height, Rgba([220, 30, 60, 255]));
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

fn ico_with_sizes(sizes: &[u32]) -> Vec<u8> {
    let frames: Vec<IcoFrame> = sizes
        .iter()
        .map(|&size| {
            let pixels = RgbaImage::from_pixel(size, size, Rgba([size as u8, 0, 0, 255]));
            IcoFrame::as_png(pixels.as_raw(), size, size, ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let mut bytes = Vec::new();
    IcoEncoder::new(&mut bytes).encode_images(&frames).unwrap();
    bytes
}

fn write_source(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn persisted_form_round_trips() {
    for icon in [
        TabIcon::Emoji("🦀".to_owned()),
        TabIcon::File("repo-mao.png".to_owned()),
    ] {
        assert_eq!(TabIcon::from_persisted(&icon.to_persisted()), Some(icon));
    }
    assert_eq!(TabIcon::from_persisted("emoji:"), None);
    assert_eq!(TabIcon::from_persisted("file:../x.png"), None);
    assert_eq!(TabIcon::from_persisted("☕"), None);
}

#[test]
fn imports_a_32px_png_and_reuses_identical_files() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let source = write_source(source_dir.path(), "repo mao.png", &png_of_size(32, 32));

    let name = import_custom_icon(&source, library.path()).unwrap();
    assert_eq!(name, "repo-mao.png");
    assert_eq!(import_custom_icon(&source, library.path()).unwrap(), name);
    assert_eq!(list_custom_icons(library.path()), vec![name]);
}

#[test]
fn a_different_image_with_the_same_name_gets_a_suffix() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    std::fs::write(library.path().join("logo.png"), b"other").unwrap();
    let source = write_source(source_dir.path(), "logo.png", &png_of_size(32, 32));

    assert_eq!(
        import_custom_icon(&source, library.path()).unwrap(),
        "logo-2.png"
    );
}

#[test]
fn rejects_pngs_that_are_not_32px() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    for (width, height) in [(512, 512), (32, 16), (16, 16)] {
        let source = write_source(source_dir.path(), "logo.png", &png_of_size(width, height));
        assert_eq!(
            import_custom_icon(&source, library.path()),
            Err(ImportIconError::WrongSize {
                name: "logo.png".to_owned(),
                width,
                height
            })
        );
    }
    assert!(list_custom_icons(library.path()).is_empty());
}

#[test]
fn imports_the_32px_layer_of_a_multi_size_ico() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let source = write_source(
        source_dir.path(),
        "server.ico",
        &ico_with_sizes(&[16, 32, 64]),
    );

    let name = import_custom_icon(&source, library.path()).unwrap();
    assert_eq!(name, "server.png");
    let stored = image::open(library.path().join(&name)).unwrap().to_rgba8();
    assert_eq!(stored.dimensions(), (32, 32));
    // Each layer is filled with its size as the red channel.
    assert_eq!(stored.get_pixel(0, 0)[0], 32);
}

#[test]
fn rejects_an_ico_without_a_32px_layer() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let source = write_source(source_dir.path(), "big.ico", &ico_with_sizes(&[16, 256]));

    assert_eq!(
        import_custom_icon(&source, library.path()),
        Err(ImportIconError::NoMatchingIcoLayer {
            name: "big.ico".to_owned(),
            sizes: "16×16, 256×256".to_owned()
        })
    );
}

#[test]
fn rejects_other_formats() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let source = write_source(source_dir.path(), "notes.txt", b"hello");

    assert!(matches!(
        import_custom_icon(&source, library.path()),
        Err(ImportIconError::UnsupportedFormat { .. })
    ));
}

#[test]
fn library_lists_only_pngs_sorted() {
    let library = tempfile::tempdir().unwrap();
    for name in ["b.png", "A.PNG", "notes.txt"] {
        std::fs::write(library.path().join(name), b"x").unwrap();
    }
    assert_eq!(list_custom_icons(library.path()), vec!["A.PNG", "b.png"]);
}
