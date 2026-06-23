#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParsedProgress {
    Fraction(f64),
    Indeterminate,
}

pub fn parse_progress_line(line: &str) -> ParsedProgress {
    let Some(percent_pos) = line.find('%') else {
        return ParsedProgress::Indeterminate;
    };

    let number = line[..percent_pos]
        .split_whitespace()
        .last()
        .and_then(|part| part.parse::<f64>().ok());

    number
        .map(|value| ParsedProgress::Fraction((value / 100.0).clamp(0.0, 1.0)))
        .unwrap_or(ParsedProgress::Indeterminate)
}
