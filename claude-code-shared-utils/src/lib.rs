use sha2::{Digest, Sha256};

/// Calculate workspace hash from workspace root path
///
/// This uses the same algorithm across all components to ensure consistency.
/// Format: `<16-char-sha256-hash>--<normalized-workspace-name>`
///
/// # Arguments
/// * `workspace_root` - The absolute path to the workspace root
///
/// # Returns
/// A string in the example format: `912e60d598497dfb--claude-code-zed`
///
/// # Example
/// ```
/// use claude_code_shared_utils::calculate_workspace_hash;
///
/// let hash = calculate_workspace_hash("/Users/james/projects/my-project");
/// // Returns something like: "a1b2c3d4e5f6g7h8--my-project"
/// ```
pub fn calculate_workspace_hash(workspace_root: &str) -> String {
    // Hash the workspace root path
    let mut hasher = Sha256::new();
    hasher.update(workspace_root.as_bytes());
    let hash = format!("{:x}", hasher.finalize());
    let hash_prefix = &hash[..16];

    // Extract workspace name from path
    let workspace_name = workspace_root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("unknown");

    // Normalize workspace name: replace unsupported chars with underscore
    let normalized_name: String = workspace_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();

    // Format: <hash>--<normalized-name>
    format!("{}--{}", hash_prefix, normalized_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workspace_hash_format() {
        let hash = calculate_workspace_hash("/Users/james/projects/my-project");

        // Should contain --
        assert!(hash.contains("--"));

        // Should have hash prefix (16 chars) + -- (2 chars) + name
        assert!(hash.len() > 18);

        // Should end with normalized name
        assert!(hash.ends_with("my-project"));
    }

    #[test]
    fn test_workspace_hash_consistency() {
        let path = "/Users/james/projects/test";
        let hash1 = calculate_workspace_hash(path);
        let hash2 = calculate_workspace_hash(path);

        // Same input should produce same hash
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_workspace_name_normalization() {
        let hash = calculate_workspace_hash("/path/to/my project with spaces");

        // Spaces should be replaced with underscores
        assert!(hash.ends_with("my_project_with_spaces"));
    }

    #[test]
    fn test_special_chars_normalized() {
        let hash = calculate_workspace_hash("/path/to/project@#$%");

        // Special chars should be replaced with underscores
        assert!(hash.ends_with("project____"));
    }
}
