/* rlox/src/bin/rlox.rs
 *
 */

use std::io;
use std::io::Write;
use std::path::PathBuf;

use clap::Parser;
use color_eyre::eyre::Result;

use rlox::*;

#[derive(clap::Parser)]
struct Cli {}

struct Rlox {}

impl Rlox {
    pub fn new() -> Self {
        Self {}
    }

    fn run(&mut self, args: Cli) -> Result<()> {
        let mut chunk = Chunk::new();

        let constant = chunk.add_constant(Value::Number(1.2));

        chunk.write(OpCode::Constant as u8, 123);
        chunk.write(constant.try_into().unwrap(), 123);
        chunk.write(OpCode::Return as u8, 123);

        disassemble_chunk(&chunk, "test chunk");

        Ok(())
    }
}

fn main() -> Result<()> {
    let _ = color_eyre::install();

    let args = Cli::parse();
    let mut lox = Rlox::new();

    lox.run(args)
}
