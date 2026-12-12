/// Formats a 0.0..=1.0 progress ratio as an integer percentage string.
pub fn format_progress_percent(progress: f32) -> String {
    let pct = (progress.clamp(0.0, 1.0) * 100.0).round() as u8;
    format!("{pct}%")
}
