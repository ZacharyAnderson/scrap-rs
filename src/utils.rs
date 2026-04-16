use anyhow::{bail, Context, Result};
use std::process::Command;

pub fn validate_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        bail!("Note name cannot be empty.");
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        bail!("Note name cannot contain path separators.");
    }
    if trimmed.len() > 100 {
        bail!("Note name cannot exceed 100 characters.");
    }
    Ok(())
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn validate_tags(tags: &[String]) -> Result<()> {
    for tag in tags {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            bail!("Tag cannot be empty.");
        }
        if trimmed.contains(' ') {
            bail!("Tag '{}' cannot contain spaces.", tag);
        }
        if trimmed.len() > 50 {
            bail!("Tag '{}' cannot exceed 50 characters.", tag);
        }
    }
    Ok(())
}

pub fn get_editor() -> Result<String> {
    if let Ok(editor) = std::env::var("EDITOR") {
        return Ok(editor);
    }
    let candidates = ["nvim", "vim", "vi", "nano", "emacs"];
    for name in candidates {
        let check = Command::new("which").arg(name).output();
        if let Ok(output) = check {
            if output.status.success() {
                return Ok(name.to_string());
            }
        }
    }
    bail!("No editor found. Set the $EDITOR environment variable.")
}

pub fn get_user_input(name: &str) -> Result<String> {
    let home = dirs::home_dir().context("Could not determine home directory")?;
    let temp_dir = home.join(".scrap/temp");
    std::fs::create_dir_all(&temp_dir)?;
    let safe_name = sanitize_filename(name);
    let temp_file = temp_dir.join(format!("{}.md", safe_name));

    if !temp_file.exists() {
        std::fs::write(&temp_file, "")?;
    }

    let editor = get_editor()?;
    let status = Command::new(&editor)
        .arg(&temp_file)
        .status()
        .with_context(|| format!("Failed to open editor: {}", editor))?;

    if !status.success() {
        bail!("Editor exited with non-zero status");
    }

    let contents = std::fs::read_to_string(&temp_file)?;
    std::fs::remove_file(&temp_file)?;
    Ok(contents)
}

pub fn get_user_input_with_contents(name: &str, existing: &str) -> Result<String> {
    let home = dirs::home_dir().context("Could not determine home directory")?;
    let temp_dir = home.join(".scrap/temp");
    std::fs::create_dir_all(&temp_dir)?;
    let safe_name = sanitize_filename(name);
    let temp_file = temp_dir.join(format!("{}.md", safe_name));

    std::fs::write(&temp_file, existing)?;

    let editor = get_editor()?;
    let status = Command::new(&editor)
        .arg(&temp_file)
        .status()
        .with_context(|| format!("Failed to open editor: {}", editor))?;

    if !status.success() {
        bail!("Editor exited with non-zero status");
    }

    let contents = std::fs::read_to_string(&temp_file)?;
    std::fs::remove_file(&temp_file)?;
    Ok(contents)
}

use chrono::{Local, NaiveTime, Duration};

pub fn parse_notify_time(input: &str) -> anyhow::Result<String> {
    let now = Local::now();

    // Check for absolute time suffixes first to avoid confusing "9:00am" with a relative duration
    let is_absolute = input.ends_with("am") || input.ends_with("pm") || input.contains(':');

    // Try relative duration: 30m, 2h, 1d
    if !is_absolute && input.len() >= 2 {
        let last = input.as_bytes()[input.len() - 1];
        if matches!(last, b'm' | b'h' | b'd') {
            let num: i64 = input[..input.len() - 1]
                .parse()
                .map_err(|_| anyhow::anyhow!("Invalid notify time: {}", input))?;
            let duration = match last {
                b'm' => Duration::minutes(num),
                b'h' => Duration::hours(num),
                b'd' => Duration::days(num),
                _ => unreachable!(),
            };
            let target = now + duration;
            return Ok(target.format("%Y-%m-%dT%H:%M:%S").to_string());
        }
    }

    // Try absolute time: "9:00am", "14:30", "9pm"
    parse_absolute_time(input, now)
}

fn parse_absolute_time(input: &str, now: chrono::DateTime<Local>) -> anyhow::Result<String> {
    let (time_str, is_pm, is_12h) = if let Some(s) = input.strip_suffix("am") {
        (s, false, true)
    } else if let Some(s) = input.strip_suffix("pm") {
        (s, true, true)
    } else {
        (input, false, false)
    };

    let (hour, minute) = if let Some(colon_pos) = time_str.find(':') {
        let h: u32 = time_str[..colon_pos]
            .parse()
            .map_err(|_| anyhow::anyhow!("Invalid notify time: {}", input))?;
        let m: u32 = time_str[colon_pos + 1..]
            .parse()
            .map_err(|_| anyhow::anyhow!("Invalid notify time: {}", input))?;
        (h, m)
    } else {
        let h: u32 = time_str
            .parse()
            .map_err(|_| anyhow::anyhow!("Invalid notify time: {}", input))?;
        (h, 0)
    };

    let hour = if is_12h {
        if is_pm && hour != 12 { hour + 12 }
        else if !is_pm && hour == 12 { 0 }
        else { hour }
    } else {
        hour
    };

    if hour > 23 || minute > 59 {
        anyhow::bail!("Invalid notify time: {}", input);
    }

    let target_time = NaiveTime::from_hms_opt(hour, minute, 0)
        .ok_or_else(|| anyhow::anyhow!("Invalid notify time: {}", input))?;

    let mut target = now.date_naive().and_time(target_time);
    // If the time has already passed today, schedule for tomorrow
    if target <= now.naive_local() {
        target += Duration::days(1);
    }

    Ok(target.format("%Y-%m-%dT%H:%M:%S").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_relative_minutes() {
        let result = parse_notify_time("30m").unwrap();
        // Should parse without error and produce a valid timestamp
        assert!(result.contains("T"));
        assert_eq!(result.len(), 19); // YYYY-MM-DDTHH:MM:SS
    }

    #[test]
    fn test_relative_hours() {
        let result = parse_notify_time("2h").unwrap();
        assert!(result.contains("T"));
        assert_eq!(result.len(), 19);
    }

    #[test]
    fn test_relative_days() {
        let result = parse_notify_time("1d").unwrap();
        assert!(result.contains("T"));
        assert_eq!(result.len(), 19);
    }

    #[test]
    fn test_invalid_input() {
        assert!(parse_notify_time("abc").is_err());
    }

    #[test]
    fn test_absolute_24h() {
        let result = parse_notify_time("14:30").unwrap();
        assert!(result.contains("T"));
    }

    #[test]
    fn test_absolute_12h_am() {
        let result = parse_notify_time("9:00am").unwrap();
        assert!(result.contains("T"));
    }

    #[test]
    fn test_absolute_12h_pm() {
        let result = parse_notify_time("2:00pm").unwrap();
        assert!(result.contains("T"));
    }
}
