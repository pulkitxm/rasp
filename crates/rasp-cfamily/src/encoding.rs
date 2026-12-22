pub fn column_width(text: &str) -> u32 {
    text.len() as u32
}
pub fn column_width_with_tabs(text: &str, _start_column: u32, _tab_width: u32) -> u32 {
    text.len() as u32
}
pub fn code_point_num_bytes(_first: u8) -> u32 {
    1
}
pub fn escape_sequence_length(_text: &str) -> u32 {
    1
}
