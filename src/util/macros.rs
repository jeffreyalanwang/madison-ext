/// Equal to a short-circuiting logical OR of each of the provided arguments.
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
