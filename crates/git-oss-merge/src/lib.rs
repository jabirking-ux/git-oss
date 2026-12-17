//! Three-way merge and conflict marker generation for git-oss.

/// Result of a three-way text merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeResult {
    pub content: String,
    pub has_conflicts: bool,
}

/// Performs a line-level three-way merge of `ours` and `theirs` against `base`.
pub fn three_way_merge(
    base: &str,
    ours: &str,
    theirs: &str,
    ours_label: &str,
    theirs_label: &str,
) -> MergeResult {
    if ours == theirs {
        return MergeResult {
            content: ours.to_owned(),
            has_conflicts: false,
        };
    }
    if ours == base {
        return MergeResult {
            content: theirs.to_owned(),
            has_conflicts: false,
        };
    }
    if theirs == base {
        return MergeResult {
            content: ours.to_owned(),
            has_conflicts: false,
        };
    }

    let base_lines: Vec<&str> = base.lines().collect();
    let our_lines: Vec<&str> = ours.lines().collect();
    let their_lines: Vec<&str> = theirs.lines().collect();

    let max_len = base_lines.len().max(our_lines.len()).max(their_lines.len());
    let mut out = String::new();
    let mut has_conflicts = false;

    for i in 0..max_len {
        let b = base_lines.get(i).copied();
        let o = our_lines.get(i).copied();
        let t = their_lines.get(i).copied();

        match (b, o, t) {
            (_, Some(ol), Some(tl)) if ol == tl => {
                out.push_str(ol);
                out.push('\n');
            }
            (Some(bl), Some(ol), Some(tl)) if ol == bl => {
                out.push_str(tl);
                out.push('\n');
            }
            (Some(bl), Some(ol), Some(tl)) if tl == bl => {
                out.push_str(ol);
                out.push('\n');
            }
            _ => {
                has_conflicts = true;
                out.push_str(&format!("<<<<<<< {ours_label}\n"));
                if let Some(ol) = o {
                    out.push_str(ol);
                    out.push('\n');
                }
                out.push_str("=======\n");
                if let Some(tl) = t {
                    out.push_str(tl);
                    out.push('\n');
                }
                out.push_str(&format!(">>>>>>> {theirs_label}\n"));
            }
        }
    }

    MergeResult {
        content: out,
        has_conflicts,
    }
}
