#[path = "support/growth.rs"]
mod growth;

fn steps(count: usize) {
    for step in 0..count {
        _ = std::hint::black_box(step);
    }
}

#[test]
fn work_that_grows_with_its_input_passes() {
    growth::in_a_straight_line("steps", 200_000, |count| count, |count| steps(*count));
}

#[test]
#[should_panic(expected = "at once and")]
fn work_that_grows_with_the_square_of_its_input_is_found() {
    growth::in_a_straight_line("steps", 2_000, |count| count, |count| steps(count.pow(2)));
}
