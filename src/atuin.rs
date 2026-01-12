use crate::error::{CliCleanError, Result};
use jiff::Zoned;
use regex::Regex;
use tokio::process::Command;

pub struct AtuinClient {
    atuin_path: String,
}

impl AtuinClient {
    pub fn new(atuin_path: Option<String>) -> Result<Self> {
        let path = atuin_path.unwrap_or_else(|| "atuin".to_string().into());
        Ok(Self { atuin_path: path })
    }

    /// Check if Atuin is installed
    pub async fn verify_installed(&self) -> Result<()> {
        let output = Command::new(&self.atuin_path)
            .arg("--version")
            .output()
            .await
            .map_err(|_| CliCleanError::AtuinNotFound)?;

        if !output.status.success() {
            return Err(CliCleanError::AtuinNotFound.into());
        }

        Ok(())
    }

    /// Query Atuin for the usage of a specific binary
    /// Returns the most recent usage time and total count
    pub async fn query_command_usage(&self, binary: &str) -> Result<Option<(Zoned, usize)>> {
        tracing::debug!("Querying Atuin for binary: {}", binary);

        // Query atuin with custom format: {time},{command}
        let output = Command::new(&self.atuin_path)
            .args(["search", "-f", "{time},{command}", binary])
            .output()
            .await
            .map_err(|e| CliCleanError::CommandExecutionFailed(e.to_string()))?;

        if !output.status.success() {
            // No matches found is okay, not an error
            tracing::debug!("No Atuin matches found for binary: {}", binary);
            return Ok(None);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = stdout.lines().collect();

        if lines.is_empty() {
            tracing::debug!("No Atuin matches found for binary: {}", binary);
            return Ok(None);
        }

        let mut most_recent: Option<Zoned> = None;
        let mut matched_count = 0;
        let mut parse_failures = 0;

        tracing::debug!(
            "Found {} Atuin raw matches for binary: {}",
            lines.len(),
            binary
        );

        // Parse each line to find the most recent timestamp
        for line in &lines {
            if let Some((timestamp_str, cmd)) = line.split_once(',') {
                // Check if the command actually starts with our binary
                let cmd_name = Self::extract_binary_name(cmd);
                if cmd_name != binary {
                    tracing::trace!(
                        "Binary mismatch: expected '{}', got '{}' from command '{}'",
                        binary,
                        cmd_name,
                        cmd
                    );
                    continue;
                }

                // Parse the timestamp
                match Self::parse_atuin_timestamp(timestamp_str) {
                    Ok(timestamp) => {
                        matched_count += 1;
                        if most_recent.is_none() || timestamp > most_recent.clone().unwrap() {
                            most_recent = Some(timestamp);
                        }
                    }
                    Err(_) => {
                        parse_failures += 1;
                        tracing::trace!(
                            "Failed to parse timestamp '{}' for command '{}'",
                            timestamp_str,
                            cmd
                        );
                    }
                }
            }
        }

        if matched_count > 0 {
            tracing::debug!(
                "Successfully matched {} commands for binary '{}' (parse failures: {})",
                matched_count,
                binary,
                parse_failures
            );
        } else {
            tracing::debug!(
                "No valid matches for binary '{}' (raw lines: {}, parse failures: {})",
                binary,
                lines.len(),
                parse_failures
            );
        }

        Ok(most_recent.map(|ts| (ts, matched_count)))
    }

    /// Extract the binary name from a command string
    fn extract_binary_name(command: &str) -> String {
        // Split on whitespace and take first token
        let first_token = command.split_whitespace().next().unwrap_or("");

        // If it's an absolute path, get just the binary name
        if first_token.contains('/') {
            first_token
                .split('/')
                .last()
                .unwrap_or(first_token)
                .to_string()
        } else {
            first_token.to_string()
        }
    }

    /// Parse Atuin's timestamp format
    /// Atuin outputs timestamps in various formats, we need to handle them
    fn parse_atuin_timestamp(timestamp_str: &str) -> Result<Zoned> {
        // Try parsing as RFC 3339 first (most common)
        if let Ok(timestamp) = timestamp_str.parse::<Zoned>() {
            return Ok(timestamp);
        }

        // Try parsing as Unix timestamp (seconds)
        if let Ok(unix_secs) = timestamp_str.parse::<i64>() {
            use jiff::Timestamp;
            if let Ok(ts) = Timestamp::from_second(unix_secs) {
                return Ok(ts
                    .in_tz("UTC")
                    .map_err(|e: jiff::Error| CliCleanError::AtuinParseError(e.to_string()))?);
            }
        }

        // Try parsing common datetime formats
        // Atuin might use formats like "2024-01-10 15:30:45"
        let re = Regex::new(r"^(\d{4})-(\d{2})-(\d{2})\s+(\d{2}):(\d{2}):(\d{2})$")
            .map_err(|e| CliCleanError::AtuinParseError(e.to_string()))?;

        if let Some(caps) = re.captures(timestamp_str) {
            // Try to parse as local time first, then fall back to UTC
            let datetime_str = format!(
                "{}-{}-{}T{}:{}:{}",
                &caps[1], &caps[2], &caps[3], &caps[4], &caps[5], &caps[6]
            );

            // Try parsing with local timezone
            use jiff::civil::DateTime;
            if let Ok(dt) = datetime_str.parse::<DateTime>() {
                // Convert to system/local timezone
                if let Ok(zoned) = dt.to_zoned(jiff::tz::TimeZone::system()) {
                    return Ok(zoned);
                }
            }

            // Fall back to UTC if local timezone fails
            let datetime_str_utc = format!("{}Z", datetime_str);
            if let Ok(timestamp) = datetime_str_utc.parse::<Zoned>() {
                return Ok(timestamp);
            }
        }

        Err(
            CliCleanError::AtuinParseError(format!("Unable to parse timestamp: {}", timestamp_str))
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_binary_name() {
        assert_eq!(AtuinClient::extract_binary_name("git status"), "git");
        assert_eq!(
            AtuinClient::extract_binary_name("/usr/bin/git status"),
            "git"
        );
        assert_eq!(
            AtuinClient::extract_binary_name("/opt/homebrew/bin/bat file.txt"),
            "bat"
        );
        assert_eq!(AtuinClient::extract_binary_name("ls"), "ls");
    }
}
