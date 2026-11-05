use clap::Parser;

use brainiak_modules_bin::dispatch;

#[derive(Parser)]
#[command(
    name = "brainiak-sandbox",
    version,
    about = "Brainiak sandbox module binary"
)]
struct Cli {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = dispatch::run_sandbox(&cli.args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
