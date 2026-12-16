#[path = "../../crates/jaxe-game/src/settings.rs"]
#[allow(dead_code)]
mod settings;
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() { match c {
        '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
        c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c),
    }} out.push('"'); out
}
fn main() {
    print!("[");
    for (i, s) in settings::SETTINGS.iter().enumerate() {
        if i != 0 { print!(","); }
        let choices = s.choices.iter().map(|c| quote(c.text)).collect::<Vec<_>>().join(",");
        let vendor = settings::required_vendor(s.key).map_or("null".to_owned(), |v| v.to_string());
        print!("{{\"key\":{},\"label\":{},\"about\":{},\"when\":{},\"choices\":[{}],\"vendor\":{}}}",
            quote(s.key), quote(s.label), quote(s.about), quote(&format!("{:?}",s.when)), choices, vendor);
    }
    println!("]");
}
