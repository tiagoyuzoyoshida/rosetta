use crate::anchor::LineSpan;

/// Parses `<start>:<end>` into a span: two base-10 integers. Errors are clap-ready messages.
pub fn parse_lines(text: &str) -> Result<LineSpan, String> {
    let malformed = || "expected <start>:<end>, for example 12:40".to_string();
    let (start, end) = text.split_once(':').ok_or_else(malformed)?;
    let start: usize = start.parse().map_err(|_| malformed())?;
    let end: usize = end.parse().map_err(|_| malformed())?;
    LineSpan::new(start, end).map_err(|error| error.to_string())
}
