#[macro_export]
macro_rules! any {
    (
        $( $e:expr ),*
        $(,)?
    ) => {
        (
            $( $e )||*
        )
    };
}
