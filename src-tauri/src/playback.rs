/// Whether a film counts as watched: 90% or more was played.
pub fn is_completed(position: i64, duration: i64) -> bool {
    duration > 0 && position.saturating_mul(10) >= duration.saturating_mul(9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn film_is_completed_at_90_percent() {
        assert!(is_completed(90, 100));
        assert!(!is_completed(89, 100));
        // An unknown length says nothing about the end.
        assert!(!is_completed(50, 0));
    }
}
