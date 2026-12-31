//! The text in a screenshot (`shot.rs`), read by what Windows has for it (`Windows.Media.Ocr`). It runs on this
//! computer, and nothing of the picture leaves it. It knows the languages of the user that Windows has the
//! recognition of, and takes a while: never on the thread of the windows.
use crate::still::Cut;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::core::Result;

/// Up to this side, a picture is read at twice its size: the letters of a screen are smaller than those of paper.
/// Three and four times were measured too, and more words came out wrong
const SMALL: i32 = 2000;

/// The lines of text, as they are in the picture. Empty if there is none, and an error if Windows can't read. Needs COM
pub fn read(cut: &Cut) -> Result<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let bigger = (cut.wide.max(cut.tall) <= SMALL).then(|| twice(cut));
    let cut = bigger.as_ref().unwrap_or(cut);
    let writer = DataWriter::new()?;
    writer.WriteBytes(&cut.px)?;
    let picture = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, cut.wide, cut.tall)?;
    let mut lines = vec![];
    for line in engine.RecognizeAsync(&picture)?.get()?.Lines()? {
        lines.push(line.Text()?.to_string());
    }
    Ok(lines.join("\r\n").trim().into())
}

/// Twice as wide and as tall, with the mean of the neighbors between each two pixels
fn twice(cut: &Cut) -> Cut {
    let (w, h) = (cut.wide as usize, cut.tall as usize);
    let mut px = Vec::with_capacity(cut.px.len() * 4);
    for y in 0..h * 2 {
        let (up, down) = (y / 2 * w * 4, (y.div_ceil(2)).min(h - 1) * w * 4);
        for x in 0..w * 2 {
            let (left, right) = (x / 2 * 4, (x.div_ceil(2)).min(w - 1) * 4);
            px.extend((0..4).map(|c| {
                let sum: u32 = [up + left, up + right, down + left, down + right].iter().map(|at| cut.px[at + c] as u32).sum();
                (sum / 4) as u8
            }));
        }
    }
    Cut { wide: cut.wide * 2, tall: cut.tall * 2, px }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::still::Paper;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::HSTRING;

    #[test]
    fn twice_keeps_the_pixels_and_fills_between() {
        let c = Cut { wide: 2, tall: 1, px: vec![0, 10, 20, 255, 100, 30, 20, 255] };
        let t = twice(&c);
        assert_eq!((t.wide, t.tall, t.px.len()), (4, 2, 32));
        let line = [0, 10, 20, 255, 50, 20, 20, 255, 100, 30, 20, 255, 100, 30, 20, 255];
        assert_eq!((&t.px[..16], &t.px[16..]), (&line[..], &line[..]));
    }

    /// Lines of text as a program draws them, `high` pixels tall
    fn written(lines: &[&str], high: i32, ink: u32, paper: u32) -> Cut {
        let (wide, tall) = (900, 20 + lines.len() as i32 * high * 2);
        let mut p = Paper::new(wide, tall).unwrap();
        p.px_mut().fill(paper);
        unsafe {
            let font = CreateFontW(-high, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, CLEARTYPE_QUALITY.0 as u32, 0, &HSTRING::from("Segoe UI"));
            let old = SelectObject(p.dc, font);
            SetBkMode(p.dc, TRANSPARENT);
            SetTextColor(p.dc, COLORREF(ink));
            for (i, line) in lines.iter().enumerate() {
                let _ = TextOutW(p.dc, 10, 10 + i as i32 * high * 2, &line.encode_utf16().collect::<Vec<_>>());
            }
            let _ = GdiFlush();
            SelectObject(p.dc, old);
            let _ = DeleteObject(font);
        }
        Cut { wide, tall, px: p.px().iter().flat_map(|c| (c | 0xff00_0000).to_le_bytes()).collect() }
    }

    /// Only where Windows has the recognition of a language of the user: `cargo test reads_for_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_for_real() {
        crate::sys::init_com();
        let lines = ["The file could not be found", "Error 404 in the main window", "Open the settings and try again"];
        for high in [12, 16, 24] {
            for (ink, paper) in [(0x202020, 0xffffff), (0xe0e0e0, 0x1a1a1a)] {
                let start = std::time::Instant::now();
                let text = read(&written(&lines, high, ink, paper)).unwrap();
                println!("{high} px, {paper:06x}, {:?}: {text:?}", start.elapsed());
                assert_eq!(text, lines.join("\r\n"));
            }
        }
        println!("{:?}", read(&written(&["Não foi possível abrir o arquivo: permissão negada", "Ação concluída às 15h30, R$ 1.250,00"], 14, 0x202020, 0xffffff)));
        assert_eq!(read(&written(&[""], 40, 0, 0xffffff)).unwrap(), "");
        // Smaller than Windows says it takes, and as big as a monitor
        assert_eq!(read(&Cut { wide: 1, tall: 1, px: vec![255; 4] }).unwrap(), "");
        let start = std::time::Instant::now();
        assert_eq!(read(&Cut { wide: 3840, tall: 2160, px: vec![255; 3840 * 2160 * 4] }).unwrap(), "");
        println!("an empty 4K: {:?}", start.elapsed());
    }
}
