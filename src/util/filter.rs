pub trait Filter<T> {
    fn matches(&self, item: &T) -> bool;
}
