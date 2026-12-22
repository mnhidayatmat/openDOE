use std::io::Cursor;
use std::sync::{Arc, OnceLock};
use svg2pdf::usvg::{self, ImageHrefResolver, fontdb};
use tiff::encoder::{Compression, Rational, TiffEncoder, colortype};
use tiff::tags::ResolutionUnit;

fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

/// The SVG is sized in CSS pixels, 96 to the inch, so the PDF page keeps the chosen width in mm.
pub fn svg_to_pdf(svg: &str) -> Result<Vec<u8>, String> {
    let options = usvg::Options {
        fontdb: fonts(),
        font_family: "Arial".into(),
        // Figures only carry embedded images; never open files that an SVG names.
        image_href_resolver: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let read = |svg: &str| usvg::Tree::from_str(svg, &options).map_err(|e| format!("The figure could not be read: {e}"));
    let size = read(svg)?.size();
    let (w, h) = (size.width(), size.height());
    // svg2pdf leaves its own page scale out of gradients, which shifts colour bars. Scale in the SVG and use 72 dpi.
    let scaled = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {w} {h}">{}</svg>"#,
        w * 0.75,
        h * 0.75,
        &svg[svg.find("<svg").unwrap_or(0)..]
    );
    svg2pdf::to_pdf(&read(&scaled)?, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions { dpi: 72.0 })
        .map_err(|e| format!("The PDF could not be made: {e}"))
}

struct Pixels {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

fn decode(png_bytes: &[u8]) -> Result<Pixels, String> {
    let bad = |e: png::DecodingError| format!("The figure could not be read: {e}");
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(bad)?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("The figure is too large.")?];
    let info = reader.next_frame(&mut buf).map_err(bad)?;
    let buf = &buf[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => buf.to_vec(),
        png::ColorType::Rgba => buf
            .chunks_exact(4)
            .flat_map(|p| {
                let a = p[3] as u32;
                [0, 1, 2].map(|i| ((p[i] as u32 * a + 255 * (255 - a) + 127) / 255) as u8)
            })
            .collect(),
        _ => return Err("The figure has an unexpected colour format.".into()),
    };
    Ok(Pixels { width: info.width, height: info.height, rgb })
}

/// Rewrites a PNG so that Word and image editors read the right print size.
pub fn png_with_dpi(bytes: &[u8], dpi: u32) -> Result<Vec<u8>, String> {
    let p = decode(bytes)?;
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, p.width, p.height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let ppm = (dpi as f64 / 0.0254).round() as u32;
    enc.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&p.rgb).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn png_to_tiff(bytes: &[u8], dpi: u32) -> Result<Vec<u8>, String> {
    let p = decode(bytes)?;
    let mut out = Cursor::new(Vec::new());
    let write = |out: &mut Cursor<Vec<u8>>| -> tiff::TiffResult<()> {
        let mut enc = TiffEncoder::new(out)?.with_compression(Compression::Lzw);
        let mut image = enc.new_image::<colortype::RGB8>(p.width, p.height)?;
        image.resolution(ResolutionUnit::Inch, Rational { n: dpi, d: 1 });
        image.write_data(&p.rgb)
    };
    write(&mut out).map_err(|e| format!("The TIFF could not be made: {e}"))?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 2, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&[255, 0, 0, 255, 0, 0, 0, 0]).unwrap();
        out
    }

    #[test]
    fn keeps_size_and_sets_dpi() {
        let png = png_with_dpi(&sample(), 300).unwrap();
        let reader = png::Decoder::new(Cursor::new(&png)).read_info().unwrap();
        assert_eq!(reader.info().pixel_dims.unwrap().xppu, 11811);
        assert_eq!(decode(&png).unwrap().rgb, [255, 0, 0, 255, 255, 255]);

        let tif = png_to_tiff(&sample(), 500).unwrap();
        let mut d = tiff::decoder::Decoder::new(Cursor::new(tif)).unwrap();
        assert_eq!(d.dimensions().unwrap(), (2, 1));
        assert!(png_to_tiff(b"nope", 300).is_err());
    }

    #[test]
    fn pdf_page_has_the_print_size_and_ignores_outside_files() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="96" height="48"><image xlink:href="/etc/hosts" width="9" height="9"/><rect width="9" height="9"/></svg>"#;
        let pdf = svg_to_pdf(svg).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/MediaBox [0 0 72 36]"), "{text}");
    }
}
