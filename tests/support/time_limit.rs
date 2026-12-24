const LONGEST: u64 = 125;

pub(crate) fn enough<T>(run: impl Fn(u64) -> T, ran_out: impl Fn(&T, u64) -> bool) -> (u64, T) {
    let mut limit = 1;
    loop {
        let result = run(limit);
        if limit >= LONGEST || !ran_out(&result, limit) {
            return (limit, result);
        }
        limit *= 5;
    }
}
