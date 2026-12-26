fn a() -> u8 {
    (
        #[allow(arithmetic_overflow)]
        (1u8 + 255u8)
    )
}
