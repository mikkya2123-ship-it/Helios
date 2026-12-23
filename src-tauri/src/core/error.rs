use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),
    #[error("Сетевая ошибка: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] std::io::Error),
    #[error("Ошибка формата данных: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Ошибка архива: {0}")]
    Zip(#[from] zip::result::ZipError),
}

impl AppError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

impl From<AppError> for String {
    fn from(value: AppError) -> Self {
        value.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;
