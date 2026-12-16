use pinas_protocol::JobEvent;

/// Parse one line of recipe script stdout into a [`JobEvent`].
///
/// Recognized directives (see `docs/RECIPES.md`):
/// - `::progress:: <0-100> <message>`
/// - `::warn:: <message>`
/// - `::result:: <json>`
///
/// Anything else is a plain log line.
pub fn parse_output_line(line: &str) -> JobEvent {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(rest) = line.strip_prefix("::progress::") {
        let rest = rest.trim_start();
        let (num, msg) = rest.split_once(' ').unwrap_or((rest, ""));
        if let Ok(p) = num.parse::<u16>() {
            return JobEvent::Progress { percent: p.min(100) as u8, message: msg.trim().to_owned() };
        }
    } else if let Some(rest) = line.strip_prefix("::warn::") {
        return JobEvent::Warn { message: rest.trim().to_owned() };
    } else if let Some(rest) = line.strip_prefix("::result::") {
        return JobEvent::Result { json: rest.trim().to_owned() };
    }
    JobEvent::Log { line: line.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress() {
        assert_eq!(
            parse_output_line("::progress:: 40 Creating uap0 virtual interface\n"),
            JobEvent::Progress { percent: 40, message: "Creating uap0 virtual interface".into() }
        );
        assert_eq!(
            parse_output_line("::progress:: 250"),
            JobEvent::Progress { percent: 100, message: String::new() }
        );
    }

    #[test]
    fn malformed_progress_is_log() {
        assert!(matches!(parse_output_line("::progress:: abc"), JobEvent::Log { .. }));
    }

    #[test]
    fn warn_result_log() {
        assert_eq!(parse_output_line("::warn:: low power"), JobEvent::Warn { message: "low power".into() });
        assert_eq!(parse_output_line("::result:: {\"a\":1}"), JobEvent::Result { json: "{\"a\":1}".into() });
        assert_eq!(parse_output_line("hello"), JobEvent::Log { line: "hello".into() });
    }
}
