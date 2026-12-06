/* value.rs
 *
 */

use crate::prelude::*;

use crate::error::*;
use crate::expr::*;
use crate::function::*;
use crate::lox_class::*;
use crate::stmt::*;
use crate::token::*;

use crate::environment::*;
use crate::interpreter::*;

#[derive(Debug, Clone)]
pub enum CallableKindInner {
    User(Function),
    Native(NativeFunction),
}

#[derive(Debug, Clone)]
pub struct CallableKind(pub Rc<CallableKindInner>);

impl From<Function> for CallableKind {
    fn from(source: Function) -> Self {
        Self(Rc::new(CallableKindInner::User(source)))
    }
}

impl From<NativeFunction> for CallableKind {
    fn from(source: NativeFunction) -> Self {
        Self(Rc::new(CallableKindInner::Native(source)))
    }
}

impl PartialEq for CallableKind {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Callable for CallableKind {
    fn arity(&self) -> usize {
        match self.0.as_ref() {
            CallableKindInner::User(f) => f.arity(),
            CallableKindInner::Native(f) => f.arity(),
        }
    }

    fn call(&self, interpreter: &mut Interpreter, args: &[Value]) -> Result<Value, Error> {
        match self.0.as_ref() {
            CallableKindInner::User(f) => f.call(interpreter, args),
            CallableKindInner::Native(f) => f.call(interpreter, args),
        }
    }
}

impl CallableKind {
    fn name(&self) -> &str {
        match self.0.as_ref() {
            CallableKindInner::User(f) => {
                let name = &f.name;

                match name {
                    Some(val) => val,
                    None => "<anonymous>",
                }
            }

            CallableKindInner::Native(f) => &f.name,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    Class(LoxClass),
    Fun(CallableKind),
    Instance(LoxInstance),
    Str(String),
    Num(f64),
    Bool(bool),
    Nil,
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Class(klass) => write!(f, "<class {}>", klass.0.name),
            Value::Fun(fun) => write!(f, "<fun {}>", fun.name()),
            Value::Instance(inst) => write!(f, "<instance {}>", inst.0.klass.0.name),
            Value::Str(str) => write!(f, "{str}"),
            Value::Num(n) => write!(f, "{n}"),
            Value::Bool(true) => write!(f, "true"),
            Value::Bool(false) => write!(f, "false"),
            Value::Nil => write!(f, "nil"),
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Class(s), Value::Class(o)) => s == o,
            (Value::Fun(s), Value::Fun(o)) => s == o,
            (Value::Instance(s), Value::Instance(o)) => s == o,
            (Value::Str(s), Value::Str(o)) => s == o,
            (Value::Num(s), Value::Num(o)) => s == o,
            (Value::Bool(s), Value::Bool(o)) => s == o,
            (Value::Nil, Value::Nil) => true,
            _ => false,
        }
    }
}

impl From<LoxClass> for Value {
    fn from(source: LoxClass) -> Self {
        Self::Class(source)
    }
}

impl From<Function> for Value {
    fn from(source: Function) -> Self {
        Self::Fun(CallableKind::from(source))
    }
}

impl From<NativeFunction> for Value {
    fn from(source: NativeFunction) -> Self {
        Self::Fun(CallableKind::from(source))
    }
}

impl From<LoxInstance> for Value {
    fn from(source: LoxInstance) -> Self {
        Self::Instance(source)
    }
}

impl Value {
    pub fn from_token(token: Token) -> Option<Value> {
        match token.ty {
            TokenType::Str(str) => Some(Value::Str(str)),
            TokenType::Num(num) => Some(Value::Num(num)),
            TokenType::True => Some(Value::Bool(true)),
            TokenType::False => Some(Value::Bool(false)),
            TokenType::Nil => Some(Value::Nil),
            _ => None,
        }
    }

    pub fn native_function(
        name: String,
        arity: usize,
        fun: fn(&[Value]) -> Result<Value, Error>,
    ) -> Value {
        Value::from(NativeFunction { name, arity, fun })
    }

    pub fn from_function_stmt_with_closure(stmt: FunctionStmt, closure: Environment) -> Value {
        Value::Fun(CallableKind::from(Function::from_stmt_with_closure(
            stmt, closure,
        )))
    }

    pub fn from_function_expr_with_closure(expr: FunctionExpr, closure: Environment) -> Value {
        Value::Fun(CallableKind::from(Function::from_expr_with_closure(
            expr, closure,
        )))
    }

    pub fn from_class_stmt_and_closure_and_superclass(
        stmt: ClassStmt,
        closure: Environment,
        superclass: Option<LoxClass>,
    ) -> Value {
        Value::Class(LoxClass::from_class_stmt_and_closure_and_superclass(
            stmt, closure, superclass,
        ))
    }

    pub fn is_getter_method(&self) -> bool {
        let Value::Fun(callable) = self else {
            return false;
        };

        let CallableKindInner::User(fun) = callable.0.as_ref() else {
            return false;
        };

        fun.def.is_getter()
    }
}
