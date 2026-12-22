use calamine::{Data, Reader};
use rust_xlsxwriter::{Color, Format, FormatBorder, Workbook};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Cursor;

#[derive(Deserialize)]
pub struct Table {
    pub title: String,
    pub header: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    /// Columns from this one on are for results, and get a highlight.
    pub input_from: usize,
}

pub fn write(t: &Table) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Cases")?;
    let head = Format::new().set_bold().set_background_color(Color::RGB(0xE3E9EC)).set_border_bottom(FormatBorder::Thin).set_text_wrap();
    let entry = Format::new().set_background_color(Color::RGB(0xFFF6DC)).set_border(FormatBorder::Hair);
    let plain = Format::new();
    for (c, h) in t.header.iter().enumerate() {
        sheet.write_string_with_format(0, c as u16, h, &head)?;
        sheet.set_column_width(c as u16, (h.chars().count() as f64 + 3.0).clamp(10.0, 32.0))?;
    }
    for (r, row) in t.rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            let (r, c, f) = (r as u32 + 1, c as u16, if c >= t.input_from { &entry } else { &plain });
            match v {
                Value::Number(n) => sheet.write_number_with_format(r, c, n.as_f64().unwrap_or_default(), f)?,
                Value::String(s) => sheet.write_string_with_format(r, c, s, f)?,
                _ => sheet.write_blank(r, c, f)?,
            };
        }
    }
    sheet.set_freeze_panes(1, 1)?;
    book.set_properties(&rust_xlsxwriter::DocProperties::new().set_title(&t.title));
    book.save_to_buffer()
}

/// Reads the first sheet of an Excel file, or a CSV file, as plain cells.
pub fn read(bytes: &[u8]) -> Result<Vec<Vec<Value>>, String> {
    if bytes.starts_with(b"PK") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| format!("The Excel file could not be read: {e}"))?;
        let range = book.worksheet_range_at(0).ok_or("The Excel file has no sheets.")?.map_err(|e| e.to_string())?;
        return Ok(range
            .rows()
            .map(|r| {
                r.iter()
                    .map(|c| match c {
                        Data::Int(i) => json!(i),
                        Data::Float(f) => json!(f),
                        Data::String(s) => text(s),
                        Data::Empty => Value::Null,
                        other => json!(other.to_string()),
                    })
                    .collect()
            })
            .collect());
    }
    let body = std::str::from_utf8(bytes).map_err(|_| "Use an Excel file or a CSV file saved as UTF-8.")?;
    let body = body.trim_start_matches('\u{feff}');
    let first = body.lines().next().unwrap_or("");
    let delimiter = [b',', b';', b'\t'].into_iter().max_by_key(|d| first.bytes().filter(|b| b == d).count()).unwrap_or(b',');
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(body.as_bytes())
        .records()
        .map(|r| r.map(|r| r.iter().map(text).collect()).map_err(|e| format!("The CSV file could not be read: {e}")))
        .collect()
}

fn text(s: &str) -> Value {
    let s = s.trim();
    match s.parse::<f64>() {
        Ok(n) if n.is_finite() => json!(n),
        _ if s.is_empty() => Value::Null,
        _ => json!(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_round_trip() {
        let t = Table {
            title: "T".into(),
            header: vec!["Case".into(), "Angle (°)".into(), "=1+1".into()],
            rows: vec![vec![json!(1), json!(30.5), Value::Null], vec![json!(2), json!(60), json!(4.25)]],
            input_from: 2,
        };
        let back = read(&write(&t).unwrap()).unwrap();
        assert_eq!(back[0], vec![json!("Case"), json!("Angle (°)"), json!("=1+1")]);
        assert_eq!(back[1], vec![json!(1.0), json!(30.5), Value::Null]);
        assert_eq!(back[2][2], json!(4.25));
    }

    #[test]
    fn csv_variants() {
        assert_eq!(read("\u{feff}Case;Flow\n1;2.5\n2;\n".as_bytes()).unwrap()[1], vec![json!(1.0), json!(2.5)]);
        assert_eq!(read(b"Case,Flow\n1,abc\n").unwrap()[1][1], json!("abc"));
        assert!(read(&[0xff, 0xfe, 0x41]).is_err());
    }
}
