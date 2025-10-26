/// Calculate workspace identifier from workspace root path
///
/// This uses the same algorithm across all components to ensure consistency.
/// Returns just the normalized workspace name (no hash prefix).
///
/// # Arguments
/// * `workspace_root` - The absolute path to the workspace root
///
/// # Returns
/// A string with the normalized workspace name: `claude-code-zed`
///
/// # Example
/// ```
/// use claude_code_shared_utils::calculate_workspace_hash;
///
/// let name = calculate_workspace_hash("/home/user/projects/my-project");
/// // Returns: "my-project"
/// ```
pub fn calculate_workspace_hash(workspace_root: &str) -> String {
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

    normalized_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workspace_hash_format() {
        let hash = calculate_workspace_hash("/home/user/projects/my-project");

        // Should return just the normalized workspace name
        assert_eq!(hash, "my-project");
    }

    #[test]
    fn test_workspace_hash_consistency() {
        let path = "/home/user/projects/test";
        let hash1 = calculate_workspace_hash(path);
        let hash2 = calculate_workspace_hash(path);

        // Same input should produce same hash
        assert_eq!(hash1, hash2);
        assert_eq!(hash1, "test");
    }

    #[test]
    fn test_workspace_name_normalization() {
        let hash = calculate_workspace_hash("/path/to/my project with spaces");

        // Spaces should be replaced with underscores
        assert_eq!(hash, "my_project_with_spaces");
    }

    #[test]
    fn test_special_chars_normalized() {
        let hash = calculate_workspace_hash("/path/to/project@#$%");

        // Special chars should be replaced with underscores
        assert_eq!(hash, "project____");
    }

    #[test]
    fn test_single_char_workspace() {
        let hash = calculate_workspace_hash("/home/user/projects/a");

        // Should handle single character workspace names
        assert_eq!(hash, "a");
    }
}
