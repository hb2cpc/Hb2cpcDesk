use hbb_common::{bail, config::Config, ResultType};
use image::{
    codecs::jpeg::JpegEncoder, DynamicImage, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
};
use std::{
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

fn saved_path() -> PathBuf {
    Config::file().with_file_name("Hb2cpcDesk-background.jpg")
}

fn read_image(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "图片超过 32 MB"));
    }
    Ok(bytes)
}

fn jpeg_orientation(bytes: &[u8]) -> u16 {
    if bytes.get(..2) != Some(&[0xFF, 0xD8][..]) {
        return 1;
    }
    let mut pos = 2;
    while let (Some(0xFF), Some(&marker), Some(len)) = (
        bytes.get(pos),
        bytes.get(pos + 1),
        bytes.get(pos + 2..pos + 4).map(|s| u16::from_be_bytes([s[0], s[1]])),
    ) {
        if marker == 0xDA {
            break;
        }
        let end = (pos + 2 + len as usize).min(bytes.len());
        if marker == 0xE1 {
            if let Some(orientation) = bytes.get(pos + 4..end).and_then(exif_orientation) {
                return orientation;
            }
        }
        pos = end;
    }
    1
}

fn exif_orientation(app1: &[u8]) -> Option<u16> {
    let tiff = app1.strip_prefix(b"Exif\0\0")?;
    let little = match tiff.get(..2)? {
        [b'I', b'I'] => true,
        [b'M', b'M'] => false,
        _ => return None,
    };
    let u16_at = |i: usize| {
        let s = tiff.get(i..i + 2)?;
        Some(if little {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let ifd = tiff.get(4..8).map(|s| {
        let b = [s[0], s[1], s[2], s[3]];
        if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    })? as usize;
    (0..u16_at(ifd)? as usize)
        .map(|n| ifd + 2 + n * 12)
        .find(|&entry| u16_at(entry) == Some(0x0112))
        .and_then(|entry| u16_at(entry + 8))
}

fn flatten(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over_white =
            |c: u8| ((c as u16 * a as u16 + 255 * (255 - a as u16) + 127) / 255) as u8;
        Rgb([over_white(r), over_white(g), over_white(b)])
    })
}

fn prepare_image(bytes: &[u8]) -> ResultType<Vec<u8>> {
    let orientation = jpeg_orientation(bytes);
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        bail!("请选择 JPG、PNG 或 WebP 图片");
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let original = reader
        .decode()
        .map_err(|_| hbb_common::anyhow::anyhow!("图片无法读取或尺寸过大"))?;
    // Orientations 5-8 swap the axes, so bound the stored pixels by the rotated box.
    let (max_width, max_height) = if matches!(orientation, 5..=8) {
        (1440, 2560)
    } else {
        (2560, 1440)
    };
    let image = if original.width() > max_width || original.height() > max_height {
        original.thumbnail(max_width, max_height)
    } else {
        original
    };
    let image = match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    };
    let mut buffer = Cursor::new(Vec::new());
    flatten(image).write_with_encoder(JpegEncoder::new_with_quality(&mut buffer, 88))?;
    Ok(buffer.into_inner())
}

fn image_url(bytes: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", crate::encode64(bytes))
}

pub fn load() -> String {
    match read_image(&saved_path()) {
        Ok(bytes) => image_url(&bytes),
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            hbb_common::log::warn!("Could not load the desktop background: {err}");
            String::new()
        }
    }
}

pub fn change(source: &str) -> ResultType<String> {
    let path = saved_path();
    if source.is_empty() {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        return Ok(String::new());
    }

    let bytes = prepare_image(&read_image(Path::new(source))?)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("tmp-{:016x}", hbb_common::rand::random::<u64>()));
    let mut staged = File::create_new(&temporary)?;
    let written = staged.write_all(&bytes);
    drop(staged);
    let saved = written.and_then(|_| fs::rename(&temporary, &path));
    if saved.is_err() {
        if let Err(err) = fs::remove_file(&temporary) {
            if err.kind() != io::ErrorKind::NotFound {
                hbb_common::log::warn!("Could not clean up the temporary background: {err}");
            }
        }
    }
    saved?;
    Ok(image_url(&bytes))
}

#[cfg(test)]
mod tests {
    use super::prepare_image;
    use image::{codecs::jpeg::JpegEncoder, ImageFormat, RgbImage, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn turns_a_phone_photo_upright() -> hbb_common::ResultType<()> {
        let mut encoded = Cursor::new(Vec::new());
        RgbImage::new(40, 20).write_with_encoder(JpegEncoder::new_with_quality(&mut encoded, 90))?;
        let jpeg = encoded.into_inner();
        let exif: &[u8] = &[
            0xFF, 0xE1, 0x00, 0x22, b'E', b'x', b'i', b'f', 0, 0, b'M', b'M', 0, 0x2A, 0, 0, 0,
            8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0,
        ];
        let photo = [&jpeg[..2], exif, &jpeg[2..]].concat();
        let stored = image::load_from_memory(&prepare_image(&photo)?)?;
        assert_eq!((stored.width(), stored.height()), (20, 40));
        Ok(())
    }

    #[test]
    fn shows_transparent_areas_as_white() -> hbb_common::ResultType<()> {
        let mut source = Cursor::new(Vec::new());
        RgbaImage::new(16, 16).write_to(&mut source, ImageFormat::Png)?;
        let stored = image::load_from_memory(&prepare_image(source.get_ref())?)?.into_rgb8();
        assert!(stored.pixels().all(|p| p.0.iter().all(|&c| c > 245)));
        Ok(())
    }

    #[test]
    fn accepts_a_landscape_picture_at_a_bounded_size() -> hbb_common::ResultType<()> {
        let mut source = Cursor::new(Vec::new());
        RgbImage::new(3200, 1800).write_to(&mut source, ImageFormat::Png)?;
        let result = prepare_image(source.get_ref())?;
        let stored = image::load_from_memory_with_format(&result, ImageFormat::Jpeg)?;
        assert_eq!((stored.width(), stored.height()), (2560, 1440));
        Ok(())
    }

    #[test]
    fn rejects_invalid_backgrounds() {
        assert!(prepare_image(b"not an image").is_err());
    }
}
