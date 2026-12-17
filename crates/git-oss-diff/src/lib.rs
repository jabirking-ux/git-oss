//! Unified diff and binary detection for git-oss.

/// Returns `true` if `data` appears to be binary (contains a NUL byte in the first 8000 bytes).
pub fn is_binary(data: &[u8]) -> bool {
    let check_len = data.len().min(8000);
    data[..check_len].contains(&0)
}

/// Computes a simple unified diff between `old_text` and `new_text`.
pub fn unified_diff(old_label: &str, new_label: &str, old_text: &str, new_text: &str) -> String {
    if old_text == new_text {
        return String::new();
    }
    let old_lines: Vec<&str> = old_text.lines().collect();
    let new_lines: Vec<&str> = new_text.lines().collect();

    // Flat LCS DP table (single allocation)
    let n = old_lines.len();
    let m = new_lines.len();
    let stride = m + 1;
    let mut dp = vec![0usize; (n + 1) * stride];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * stride + j] = if old_lines[i] == new_lines[j] {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
        }
    }

    let mut hunks = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            hunks.push(format!(" {}", old_lines[i]));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
            hunks.push(format!("-{}", old_lines[i]));
            i += 1;
        } else {
            hunks.push(format!("+{}", new_lines[j]));
            j += 1;
        }
    }
    while i < n {
        hunks.push(format!("-{}", old_lines[i]));
        i += 1;
    }
    while j < m {
        hunks.push(format!("+{}", new_lines[j]));
        j += 1;
    }

    let mut out = format!("--- {old_label}\n+++ {new_label}\n@@ -1,{n} +1,{m} @@\n");
    for line in hunks {
        out.push_str(&line);
        out.push('\n');
    }
    out
}
