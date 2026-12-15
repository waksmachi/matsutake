//! The [`CoreError`] of each error of `jpdag` and `bundler`. It lives outside `api`, so that the
//! codegen does not bridge these impls.

use bundler::Service;
use jpdag::{dictionary, user};

use crate::api::{CoreError, CoreErrorKind as K};

impl CoreError {
    fn new(kind: K) -> Self {
        CoreError {
            kind,
            subject: None,
            service: None,
            status: None,
            detail: None,
        }
    }

    fn subject(mut self, subject: impl ToString) -> Self {
        self.subject = Some(subject.to_string());
        self
    }

    fn service(mut self, service: Service) -> Self {
        self.service = Some(service.to_string());
        self
    }

    fn detail(mut self, detail: impl ToString) -> Self {
        self.detail = Some(detail.to_string());
        self
    }

    /// An error that the user cannot act on, with what it says, for a developer.
    pub(crate) fn internal(detail: impl ToString) -> Self {
        Self::new(K::Internal).detail(detail)
    }
}

impl From<bundler::Error> for CoreError {
    fn from(e: bundler::Error) -> Self {
        use bundler::Error as E;
        match e {
            E::Cancelled => Self::new(K::Cancelled),
            E::NoPack(id) => Self::new(K::NoPack).subject(id),
            E::NoShow(show) => Self::new(K::NoShow).subject(show),
            E::NoJapanese(file) => Self::new(K::NoJapanese).subject(file),
            E::TooManyCaptions(file) => Self::new(K::TooManyCaptions).subject(file),
            E::NotText(file) => Self::new(K::NotText).subject(file),
            E::BadArchive { file, detail } => Self::new(K::BadArchive).subject(file).detail(detail),
            E::Unreachable { service, detail } => {
                Self::new(K::Unreachable).service(service).detail(detail)
            }
            E::KeyRefused(service) => Self::new(K::KeyRefused).service(service),
            E::NoCredit => Self::new(K::NoCredit),
            E::Refused {
                service,
                status,
                detail,
            } => CoreError {
                status: Some(status),
                ..Self::new(K::Refused).service(service).detail(detail)
            },
            E::NoAnswer => Self::new(K::NoAnswer),
            E::NoCover(show) => Self::new(K::NoCover).subject(show),
            E::DownloadFailed(detail) => Self::new(K::DownloadFailed).detail(detail),
            E::BadDownload(detail) => Self::new(K::BadDownload).detail(detail),
            E::Sudachi(_)
            | E::SudachiConfig(_)
            | E::Io(_)
            | E::Json(_)
            | E::Data(_)
            | E::Sql(_) => Self::internal(e),
        }
    }
}

impl From<dictionary::Error> for CoreError {
    fn from(e: dictionary::Error) -> Self {
        use dictionary::Error as E;
        match e {
            E::SchemaVersion { .. } | E::BundleSchemaVersion { .. } => {
                Self::new(K::SchemaVersion).detail(e)
            }
            E::NotABundle(file) => Self::new(K::NotABundle).subject(file),
            E::DuplicateBundle(id) => Self::new(K::DuplicateBundle).subject(id),
            _ => Self::internal(e),
        }
    }
}

impl From<user::Error> for CoreError {
    fn from(e: user::Error) -> Self {
        match e {
            user::Error::SchemaVersion { .. } => Self::new(K::SchemaVersion).detail(e),
            user::Error::Dictionary(e) => e.into(),
            _ => Self::internal(e),
        }
    }
}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        Self::internal(e)
    }
}
