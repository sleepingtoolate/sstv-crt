fn main() {
    if let Err(err) = sstv_crt::cli::run() {
        eprintln!("sstv-crt: {err}");
        std::process::exit(1);
    }
}
