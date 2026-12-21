fn uses_fs(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn uses_net() {
    let _ = std::net::TcpStream::connect("127.0.0.1:80");
}

fn uses_process() {
    let _ = std::process::Command::new("ls").status();
}

fn uses_env() -> Option<String> {
    std::env::var("HOME").ok()
}

fn uses_time() -> std::time::Instant {
    std::time::Instant::now()
}

fn uses_random() -> u32 {
    rand::random::<u32>()
}

fn uses_stdio() {
    println!("hello");
}

fn uses_panic(value: Option<u32>) -> u32 {
    value.unwrap()
}

fn uses_mutates_param(list: &mut Vec<u32>) {
    list.clear();
}

fn uses_fallible(text: &str) -> Result<u32, std::num::ParseIntError> {
    text.parse::<u32>()
}

async fn uses_async() {}

fn uses_unsafe(p: *const u32) -> u32 {
    unsafe { *p }
}

fn uses_lock(shared: &std::sync::Mutex<u32>) -> u32 {
    *shared.lock().unwrap_or_else(|e| e.into_inner())
}

fn pure_sum(a: u32, b: u32) -> u32 {
    let items = [a, b];
    items[0] + items[1]
}
