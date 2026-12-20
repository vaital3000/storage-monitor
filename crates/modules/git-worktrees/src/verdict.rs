use crate::git::Status;
use storage_monitor_core::module::{Level, Reason, Verdict};

pub fn reason(level: Level, code: &str, text: &str) -> Verdict {
    Verdict::new(level, vec![Reason::new(code, text)])
}

pub fn judge(
    status: &Status,
    pr: Option<&str>,
    merged: bool,
    contained: Option<bool>,
    age: Option<i64>,
    threshold: u16,
) -> Verdict {
    use Level::*;
    let mut keep = Vec::new();
    if !status.clean() {
        keep.push(Reason::new(
            "dirty",
            format!(
                "{} changed, {} untracked",
                status.modified, status.untracked
            ),
        ));
    }
    if pr == Some("OPEN") {
        keep.push(Reason::new("open", "Pull request is open"));
    }
    if !merged
        && (status.ahead.is_some_and(|n| n > 0)
            || (status.ahead.is_none() && contained != Some(true)))
    {
        keep.push(Reason::new(
            "unpublished",
            "Commits may exist only in this checkout",
        ));
    }
    if !keep.is_empty() {
        return Verdict::new(Keep, keep);
    }
    if merged {
        return reason(Safe, "merged", "Pull request merged at this commit");
    }
    if contained == Some(true) {
        return reason(Safe, "contained", "Commit is in the default branch");
    }
    if pr == Some("CLOSED") {
        return reason(Review, "closed", "Pull request closed without merging");
    }
    if age.is_some_and(|days| days >= i64::from(threshold)) {
        return Verdict::new(
            Review,
            vec![Reason::new(
                "stale",
                format!("Last commit at least {threshold} days ago"),
            )],
        );
    }
    reason(
        Keep,
        "recent",
        "No confirmed merge and no evidence of inactivity",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use Level::*;
    #[test]
    fn dirty_open_and_unpublished_win_over_safe_signals() {
        let mut s = Status {
            ahead: Some(0),
            ..Default::default()
        };
        let level = |s: &Status, pr, merged, contained, days| {
            judge(s, pr, merged, Some(contained), Some(days), 30).level
        };
        assert_eq!(level(&s, None, false, true, 0), Safe);
        assert_eq!(level(&s, None, false, false, 29), Keep);
        assert_eq!(level(&s, None, false, false, 30), Review);
        assert_eq!(level(&s, Some("CLOSED"), false, false, 1), Review);
        assert_eq!(level(&s, Some("OPEN"), false, true, 90), Keep);
        s.ahead = Some(1);
        assert_eq!(level(&s, Some("MERGED"), false, false, 90), Keep);
        assert_eq!(level(&s, Some("MERGED"), true, false, 90), Safe);
        s.modified = 1;
        assert_eq!(level(&s, Some("MERGED"), true, true, 90), Keep);
    }
}
