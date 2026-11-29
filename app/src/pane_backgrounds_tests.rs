use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage};

use super::*;

fn image_bytes(format: ImageFormat) -> Vec<u8> {
    let image = RgbaImage::from_pixel(8, 8, Rgba([220, 30, 60, 255]));
    let mut bytes = Vec::new();
    match format {
        ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(image)
            .to_rgb8()
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap(),
        _ => image
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap(),
    }
    bytes
}

fn write_source(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn persisted_form_round_trips() {
    let background = PaneBackground {
        file: "nebulosa.jpg".to_owned(),
        dim: 40,
        fit: BackgroundFit::Tile,
    };
    assert_eq!(
        PaneBackground::from_persisted(&background.to_persisted()),
        Some(background)
    );
    assert_eq!(PaneBackground::new("a.png".to_owned()).dim, DEFAULT_DIM);
    assert_eq!(PaneBackground::from_persisted("nebulosa.jpg"), None);
    assert_eq!(PaneBackground::from_persisted("x|a.png"), None);
    assert_eq!(PaneBackground::from_persisted("100|a.png"), None);
    assert_eq!(PaneBackground::from_persisted("60|../a.png"), None);
}

#[test]
fn own_background_wins_over_default() {
    let own = PaneBackground::new("own.png".to_owned());
    let default = PaneBackground::new("default.png".to_owned());
    assert_eq!(effective_background(Some(&own), Some(&default)), Some(&own));
    assert_eq!(effective_background(None, Some(&default)), Some(&default));
    assert_eq!(effective_background(None, None), None);
}

#[test]
fn imports_supported_formats_with_their_real_extension() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    for (format, name, expected) in [
        (ImageFormat::Png, "bosque.png", "bosque.png"),
        (ImageFormat::Jpeg, "ciudad.jpeg", "ciudad.jpg"),
        (ImageFormat::Gif, "olas.gif", "olas.gif"),
        (ImageFormat::WebP, "nebulosa.webp", "nebulosa.webp"),
        // The content decides the format, not the extension.
        (ImageFormat::Png, "mal nombre.jpg", "mal-nombre.png"),
    ] {
        let source = write_source(source_dir.path(), name, &image_bytes(format));
        assert_eq!(
            import_background(&source, library.path()).unwrap(),
            expected
        );
    }
    assert_eq!(list_backgrounds(library.path()).len(), 5);
}

#[test]
fn rejects_files_over_10_mb() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let mut bytes = image_bytes(ImageFormat::Png);
    bytes.resize(MAX_BACKGROUND_BYTES as usize + 1, 0);
    let source = write_source(source_dir.path(), "enorme.png", &bytes);

    assert!(matches!(
        import_background(&source, library.path()),
        Err(ImportBackgroundError::TooLarge { .. })
    ));
    assert!(list_backgrounds(library.path()).is_empty());
}

#[test]
fn rejects_unsupported_formats() {
    let source_dir = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let source = write_source(
        source_dir.path(),
        "fondo.bmp",
        &image_bytes(ImageFormat::Bmp),
    );

    assert_eq!(
        import_background(&source, library.path()),
        Err(ImportBackgroundError::UnsupportedFormat {
            name: "fondo.bmp".to_owned()
        })
    );
}

#[test]
fn library_lists_only_images_sorted() {
    let library = tempfile::tempdir().unwrap();
    for name in ["b.webp", "A.JPG", "c.gif", "notes.txt", "d.png"] {
        std::fs::write(library.path().join(name), b"x").unwrap();
    }
    assert_eq!(
        list_backgrounds(library.path()),
        vec!["A.JPG", "b.webp", "c.gif", "d.png"]
    );
}

#[test]
fn reads_the_older_form_without_fit_as_cover() {
    assert_eq!(
        PaneBackground::from_persisted("40|nebulosa.jpg"),
        Some(PaneBackground {
            file: "nebulosa.jpg".to_owned(),
            dim: 40,
            fit: BackgroundFit::Cover,
        })
    );
    assert_eq!(PaneBackground::from_persisted("40|spiral|a.png"), None);
}

#[test]
fn a_new_file_keeps_the_dim_and_fit_of_the_previous_background() {
    let previous = PaneBackground {
        file: "old.png".to_owned(),
        dim: 20,
        fit: BackgroundFit::Stretch,
    };
    let next = PaneBackground::with_file(Some(&previous), "new.png".to_owned());
    assert_eq!((next.dim, next.fit), (20, BackgroundFit::Stretch));
    assert_eq!(
        PaneBackground::new("a.png".to_owned()).fit,
        BackgroundFit::Cover
    );
}

#[test]
fn tiles_keep_the_image_size_unless_there_would_be_too_many() {
    assert_eq!(tile_size(256., 128.), (256., 128.));
    let (width, height) = tile_size(8., 8.);
    assert_eq!(width, height);
    let count = (TILE_AREA_WIDTH / width).ceil() * (TILE_AREA_HEIGHT / height).ceil();
    assert!(count <= MAX_TILES * 1.1, "{count} tiles");
}
