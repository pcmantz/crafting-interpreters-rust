/* rlox/src/bin/rlox.rs
 *
 */

use std::io;
use std::io::Write;
use std::path::PathBuf;

use clap::Parser;
use color_eyre::eyre::Result;

#[derive(clap::Parser)]
struct Cli {}

struct Rlox {}

impl Rlox {
    pub fn new() -> Self {
        Self {}
    }

    fn run(&mut self, args: Cli) -> Result<()> {
        todo!()
    }
}

fn main() -> Result<()> {
    let _ = color_eyre::install();

    let args = Cli::parse();
    let mut lox = Rlox::new();

    lox.run(args)
}
