/* value.rs
 *
 */

use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Number(f64),
    // Bool(bool), Nil // add eventually
}

impl Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Value::Number(n) => write!(f, "{}", n),
        }
    }
}
