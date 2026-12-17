/* debug.rs
 *
 */

use crate::prelude::*;

use crate::chunk::*;

pub fn disassemble_chunk(chunk: &Chunk, name: &str) {
    println!("== {} ==", name);

    let mut offset = 0;
    while offset < chunk.code.len() {
        offset = disassemble_instruction(chunk, offset)
    }
}

pub fn disassemble_instruction(chunk: &Chunk, offset: usize) -> usize {
    print!("{offset:04} ");

    if offset > 0 && chunk.lines[offset] == chunk.lines[offset - 1] {
        print!("   | ");
    } else {
        print!("{:04} ", chunk.lines[offset]);
    }

    let instruction = OpCode::try_from(chunk.code[offset]).expect("invalid opcode");

    match instruction {
        OpCode::Return => {
            println!("{:?}", instruction);

            offset + 1
        }
        OpCode::Constant => {
            let constant = chunk.code[offset + 1];
            let value = chunk.constants[constant as usize];
            println!("{instruction:?} {constant:4} {value}");

            offset + 2
        }
        _ => {
            println!("unknown opcode {:?}", instruction);

            offset + 1
        }
    }
}
