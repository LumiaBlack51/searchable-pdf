use std::path::Path;

use thiserror::Error;

#[derive(Debug, Error, Clone)]
pub enum AppError {
    #[error("Missing OCRmyPDF")]
    MissingOcrmypdf,
    #[error("Missing Tesseract")]
    MissingTesseract,
    #[error("Missing language pack: {0}")]
    MissingLanguagePack(String),
    #[error("Input file is missing")]
    InputFileMissing,
    #[error("Output directory is not writable")]
    OutputPermissionDenied,
    #[error("Output file already exists")]
    OutputAlreadyExists,
    #[error("Another task has reserved this output")]
    OutputInUse,
    #[error("OCR did not produce a valid PDF")]
    InvalidOutput,
    #[error("Encrypted or password-protected PDF")]
    EncryptedPdf,
    #[error("PDF already has a text layer")]
    ExistingTextLayer,
    #[error("OCR failed")]
    OcrFailed(String),
    #[error("Cancelled")]
    Cancelled,
    #[error("I/O error: {0}")]
    Io(String),
}

impl AppError {
    pub fn user_message(&self) -> String {
        match self {
            Self::MissingOcrmypdf => "缺少 OCRmyPDF，无法开始转换。".to_string(),
            Self::MissingTesseract => "缺少 Tesseract，无法开始转换。".to_string(),
            Self::MissingLanguagePack(lang) => {
                format!("当前选择了 {lang} OCR，但系统没有安装对应语言包。")
            }
            Self::InputFileMissing => "输入 PDF 文件不存在。".to_string(),
            Self::OutputPermissionDenied => "输出目录无法写入，请选择其他位置。".to_string(),
            Self::OutputAlreadyExists => "输出文件已存在，请更换输出位置或文件名。".to_string(),
            Self::OutputInUse => {
                "已有任务使用同名输出，请更改输入文件名或选择其他输出目录。".to_string()
            }
            Self::InvalidOutput => "转换结果不是有效的 PDF，未生成输出文件。".to_string(),
            Self::EncryptedPdf => "这个 PDF 可能受密码保护，请先解锁。".to_string(),
            Self::ExistingTextLayer => {
                "PDF 已经包含文本层。建议使用“跳过已有文本”或“重做 OCR 文字层”。".to_string()
            }
            Self::OcrFailed(_) => "转换失败，可以展开查看详细日志。".to_string(),
            Self::Cancelled => "转换已取消。".to_string(),
            Self::Io(err) => format!("文件操作失败：{err}"),
        }
    }

    pub fn install_hint(&self) -> Option<&'static str> {
        match self {
            Self::MissingOcrmypdf | Self::MissingTesseract => {
                Some("sudo apt install ocrmypdf tesseract-ocr-eng tesseract-ocr-chi-sim")
            }
            Self::MissingLanguagePack(lang) if lang.contains("chi_sim") => {
                Some("sudo apt install tesseract-ocr-chi-sim")
            }
            Self::MissingLanguagePack(lang) if lang.contains("chi_tra") => {
                Some("sudo apt install tesseract-ocr-chi-tra")
            }
            Self::MissingLanguagePack(lang) if lang.contains("jpn") => {
                Some("sudo apt install tesseract-ocr-jpn")
            }
            Self::MissingLanguagePack(_) => Some("sudo apt install tesseract-ocr-eng"),
            _ => None,
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

pub fn validate_input_output(input: &Path, output: &Path) -> Result<(), AppError> {
    if !input.is_file() {
        return Err(AppError::InputFileMissing);
    }
    // Include dangling symlinks. The final no-clobber publish is authoritative.
    match output.symlink_metadata() {
        Ok(_) => Err(AppError::OutputAlreadyExists),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

pub fn classify_ocr_failure(log: &str) -> AppError {
    let lower = log.to_lowercase();
    if lower.contains("encrypted") || lower.contains("password") {
        AppError::EncryptedPdf
    } else if lower.contains("priorocrfounderror")
        || lower.contains("page already has text")
        || lower.contains("already has text")
    {
        AppError::ExistingTextLayer
    } else {
        AppError::OcrFailed(log.to_string())
    }
}
