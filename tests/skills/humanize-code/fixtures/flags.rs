pub fn render(text: &str, loud: bool) -> String {
    if loud {
        return text.to_uppercase();
    }
    text.to_string()
}

pub struct Settings {
    verbose: bool,
}

pub fn store(verbose: bool) -> Settings {
    Settings { verbose: verbose }
}

pub fn echo(enabled: bool) -> bool {
    if enabled {
        println!("on");
    }
    enabled
}

fn shout() -> String {
    render("hi", true)
}

fn whisper(mode: bool) -> String {
    let quiet = render("hi", false);
    let either = render("hi", mode);
    quiet + &either
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders() {
        super::render("x", true);
    }
}
