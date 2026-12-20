pub fn format_name(first: &str, last: &str, upper: bool) -> String {
    let mut out = String::new();
    out.push_str(first);
    out.push(' ');
    out.push_str(last);
    if upper {
        return out.to_uppercase();
    }
    out
}

pub fn greet(first: &str) -> String {
    format_name(first, "Smith", false)
}
