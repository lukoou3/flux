fn main() {
    if let Err(err) = flux::app::run() {
        eprintln!("flux failed: {err}");
        std::process::exit(1);
    }
}
