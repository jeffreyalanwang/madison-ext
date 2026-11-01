/// Result for use when querying a master Release file's cache file.
pub enum ReleaseCacheResult<T, E = Box<dyn core::error::Error>> {
    Ok(T),
    NotARepository,
    Err(E)
}

impl<T, E> ReleaseCacheResult<T, E> {
    pub(crate) fn map<R>(self, f: impl FnOnce(T) -> R) -> ReleaseCacheResult<R, E> {
        match self {
            ReleaseCacheResult::Ok(t) => ReleaseCacheResult::Ok(f(t)),
            ReleaseCacheResult::NotARepository => ReleaseCacheResult::NotARepository,
            ReleaseCacheResult::Err(e) => ReleaseCacheResult::Err(e),
        }
    }
}

impl<T, E> From<Result<Option<T>, E>> for ReleaseCacheResult<T, E> {
    fn from(value: Result<Option<T>, E>) -> Self {
        match value {
            Result::Ok(Some(t)) => ReleaseCacheResult::Ok(t),
            Result::Ok(None) => ReleaseCacheResult::NotARepository,
            Result::Err(e) => ReleaseCacheResult::Err(e),
        }
    }
}

impl<T, E> From<ReleaseCacheResult<T, E>> for Result<Option<T>, E> {
    fn from(value: ReleaseCacheResult<T, E>) -> Self {
        match value {
            ReleaseCacheResult::Ok(t) => Result::Ok(Some(t)),
            ReleaseCacheResult::NotARepository => Result::Ok(None),
            ReleaseCacheResult::Err(e) => Result::Err(e),
        }
    }
}
