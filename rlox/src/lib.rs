/* lib.rs
 *
 */

pub use eyre;

// prelude
pub mod prelude;

// data types
pub mod chunk;
pub mod debug;
pub mod value;

pub use chunk::{Chunk, OpCode};
pub use value::Value;

pub use debug::*;
