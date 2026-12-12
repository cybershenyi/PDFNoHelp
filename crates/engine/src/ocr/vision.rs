//! The signed helper lives only inside the app, beside its GUI and CLI. Share the
//! existing private PNG transport, timeout, output cap and TSV decoder.
use super::{Line, OcrError, OcrImage, Recognizer};
use pdfcraft_ocr::RecognizeOptions;
use pdfcraft_ocr::tesseract::TesseractCli;

pub(super) struct Vision(TesseractCli);

impl Vision {
    pub(super) fn bundled() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        if !dir.ends_with("Contents/MacOS") {
            return None;
        }
        let bin = dir.join("pdfcraft-vision");
        let meta = bin.symlink_metadata().ok()?;
        (meta.is_file() && pdfcraft_ocr::tesseract::program_is_usable(&bin)).then(|| Self(TesseractCli::new(bin)))
    }
}
impl Recognizer for Vision {
    fn id(&self) -> &'static str {
        "apple-vision"
    }
    fn available(&self) -> bool {
        true
    }
    fn languages(&self) -> Vec<(String, String)> {
        vec![("zh".into(), "Chinese (Simplified) and English".into())]
    }
    fn recognize(&self, image: &OcrImage, options: &RecognizeOptions) -> Result<Vec<Line>, OcrError> {
        let mut lines = self.0.recognize(image, options)?;
        for word in lines.iter_mut().flat_map(|line| &mut line.words) {
            word.source = self.id().into();
        }
        Ok(lines)
    }
}
