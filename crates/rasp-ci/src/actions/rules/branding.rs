pub(super) fn is_color(color: &str) -> bool {
    matches!(
        color.to_lowercase().as_str(),
        "white" | "black" | "yellow" | "blue" | "green" | "orange" | "red" | "purple" | "gray-dark"
    )
}

pub(super) fn is_icon(icon: &str) -> bool {
    let icon = icon.to_lowercase();
    include_str!("../data/branding_icons.txt")
        .lines()
        .any(|known| known == icon)
}
