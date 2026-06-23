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
    if !input.exists() {
        return Err(AppError::InputFileMissing);
    }

    if output.exists() {
        return Err(AppError::OutputAlreadyExists);
    }

    let Some(parent) = output.parent() else {
        return Err(AppError::OutputPermissionDenied);
    };

    if !parent.is_dir() {
        return Err(AppError::OutputPermissionDenied);
    }

    let probe = parent.join(".searchable-pdf-write-test");
    match std::fs::write(&probe, b"test") {
        Ok(()) => {
            let _ = std::fs::remove_file(probe);
            Ok(())
        }
        Err(_) => Err(AppError::OutputPermissionDenied),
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
    } else if lower.contains("cancel") {
        AppError::Cancelled
    } else {
        AppError::OcrFailed(log.to_string())
    }
}
