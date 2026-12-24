use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["--version"]) {
        println!("{}", kabiri::VERSION);
        return ExitCode::SUCCESS;
    }
    eprintln!("Usage : kabiri --version");
    ExitCode::from(2)
}
