/* interpreter.rs
 *
 */

use crate::prelude::*;

use crate::error::*;
use crate::expr::*;
use crate::function::*;
use crate::stmt::*;
use crate::token::*;
use crate::value::*;

use crate::environment::*;
use crate::lox_class::*;

#[derive(Debug, Clone)]
pub enum Control {
    Error(Error),
    Return { keyword: Token, value: Value },
    Break { keyword: Token },
}

impl fmt::Display for Control {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Control::Error(e) => write!(f, "{}", e),
            Control::Return {
                keyword: _k,
                value: _v,
            } => todo!(),
            Control::Break { keyword: _k } => todo!(),
        }
    }
}

impl From<Error> for Control {
    fn from(source: Error) -> Self {
        Self::Error(source)
    }
}

impl std::error::Error for Control {}

impl Control {
    fn into_error(self) -> Error {
        match self {
            Control::Return {
                keyword: k,
                value: _v,
            } => Error::runtime(k.span, "return outside function call."),
            Control::Break { keyword: k } => Error::runtime(k.span, "break outside loop."),
            Control::Error(e) => e,
        }
    }
}

type ExecutionResult = Result<Value, Control>;

#[derive(Debug)]
pub struct Interpreter {
    pub globals: Environment,
    pub env: Environment,
    pub locals: HashMap<NodeId, usize>,
}

impl Interpreter {
    pub fn new() -> Self {
        let globals = Environment::global();

        Self {
            env: globals.clone(),
            globals,
            locals: HashMap::new(),
        }
    }

    /// Interpret a lox program.
    pub fn run(&mut self, program: Program) -> Result<Value, Error> {
        self.execute_statements(&program.0)
            .map_err(Control::into_error)
    }

    fn execute(&mut self, stmt: &Stmt) -> ExecutionResult {
        match &stmt.kind {
            StmtKind::Class(s) => self.class_statement(s),
            StmtKind::Var(s) => self.var_statement(s),
            StmtKind::Function(s) => self.function_statement(s),
            StmtKind::Expression(s) => self.evaluate(&s.expression),
            StmtKind::Print(s) => self.print_statement(s),
            StmtKind::Block(s) => self.block_statement(s),
            StmtKind::If(s) => self.if_statement(s),
            StmtKind::Return(s) => self.return_statement(s),
            StmtKind::Break(s) => self.break_statement(s),
            StmtKind::While(s) => self.while_statement(s),
        }
    }

    fn class_statement(&mut self, stmt: &ClassStmt) -> ExecutionResult {
        let superclass = if let Some(sc_expr) = &stmt.superclass {
            let sc = self.evaluate(sc_expr)?;

            match sc {
                Value::Class(klass) => Some(klass),
                _ => {
                    return Err(Control::from(Error::runtime(
                        sc_expr.span,
                        "Superclass must be a class.",
                    )));
                }
            }
        } else {
            None
        };

        self.env.define(&stmt.name.lexeme, Value::Nil);

        if let Some(superclass_expr) = &stmt.superclass {
            self.env = self.env.child();

            let superclass_value = self.evaluate(superclass_expr)?;
            self.env.define("super", superclass_value);
        }

        /* Note: Also installs the methods */
        let klass = Value::from_class_stmt_and_closure_and_superclass(
            stmt.clone(),
            self.env.clone(),
            superclass,
        );

        if matches!(&stmt.superclass, Some(_))
            && let Some(enclosing) = self.env.enclosing()
        {
            self.env = enclosing;
        }

        self.env.assign(&stmt.name.lexeme, klass);

        Ok(Value::Nil)
    }

    fn var_statement(&mut self, stmt: &VarStmt) -> ExecutionResult {
        let value = match &stmt.initializer {
            Some(init) => self.evaluate(init)?,
            None => Value::Nil,
        };

        self.env.define(&stmt.name.lexeme, value);

        Ok(Value::Nil)
    }

    fn function_statement(&self, stmt: &FunctionStmt) -> ExecutionResult {
        let val = Value::from_function_stmt_with_closure(stmt.clone(), self.env.clone());
        self.env.define(&stmt.name.lexeme, val);

        Ok(Value::Nil)
    }

    fn print_statement(&mut self, stmt: &PrintStmt) -> ExecutionResult {
        let value = self.evaluate(&stmt.expression)?;
        println!("{}", value);
        Ok(Value::Nil)
    }

    fn block_statement(&mut self, stmt: &BlockStmt) -> ExecutionResult {
        self.execute_statements_in_env(&stmt.statements, self.env.child())
    }

    pub fn execute_statements_in_env(
        &mut self,
        statements: &[Stmt],
        env: Environment,
    ) -> ExecutionResult {
        let previous = self.env.clone();
        self.env = env;

        let res = self.execute_statements(statements);
        self.env = previous;

        res
    }

    /* NOTE: See how to make sharing this crate-only */
    pub fn execute_statements(&mut self, statements: &[Stmt]) -> ExecutionResult {
        let mut res = Value::Nil;

        for statement in statements {
            res = self.execute(statement)?;
        }

        Ok(res)
    }

    fn if_statement(&mut self, stmt: &IfStmt) -> ExecutionResult {
        let cond = self.evaluate(&stmt.condition)?;

        if Self::is_truthy(&cond) {
            self.execute(&stmt.then_branch)
        } else if let Some(else_branch) = &stmt.else_branch {
            self.execute(else_branch)
        } else {
            Ok(Value::Nil) /* nothing runs */
        }
    }

    fn return_statement(&mut self, stmt: &ReturnStmt) -> ExecutionResult {
        let keyword = stmt.keyword.clone();
        let value = match &stmt.value {
            Some(expr) => self.evaluate(expr)?,
            None => Value::Nil,
        };

        Err(Control::Return { keyword, value })
    }

    fn break_statement(&self, stmt: &BreakStmt) -> ExecutionResult {
        let keyword = stmt.keyword.clone();

        Err(Control::Break { keyword })
    }

    fn while_statement(&mut self, stmt: &WhileStmt) -> ExecutionResult {
        while let cond = self.evaluate(&stmt.condition)?
            && Self::is_truthy(&cond)
        {
            match self.execute(&stmt.body) {
                Ok(_) => {}
                Err(Control::Break { .. }) => break,
                Err(Control::Error(e)) => return Err(Control::Error(e)),
                Err(Control::Return { keyword, value }) => {
                    return Err(Control::Return { keyword, value });
                }
            }
        }

        Ok(Value::Nil)
    }

    fn evaluate(&mut self, expr: &Expr) -> ExecutionResult {
        match &expr.kind {
            ExprKind::Literal(e) => Ok(e.value.clone()),
            ExprKind::Logical(e) => self.eval_logical(expr, e),
            ExprKind::Set(e) => self.eval_set(expr, e),
            ExprKind::Super(e) => self.eval_super(expr, e),
            ExprKind::This(e) => self.eval_this(expr, e),
            ExprKind::Variable(e) => self.eval_variable(expr, e),
            ExprKind::Assign(e) => self.eval_assign(expr, e),
            ExprKind::Unary(e) => self.eval_unary(expr, e),
            ExprKind::Binary(e) => self.eval_binary(expr, e),
            ExprKind::Call(e) => self.eval_call(expr, e),
            ExprKind::Get(e) => self.eval_get(expr, e),
            ExprKind::Grouping(e) => self.evaluate(&e.expression),
            ExprKind::Function(e) => self.eval_function(expr, e),
        }
    }

    fn eval_logical(&mut self, _expr: &Expr, kind: &LogicalExpr) -> ExecutionResult {
        let left = self.evaluate(&kind.left)?;

        match kind.operator.ty {
            TokenType::And => {
                if !Self::is_truthy(&left) {
                    return Ok(left);
                }
            }
            TokenType::Or => {
                if Self::is_truthy(&left) {
                    return Ok(left);
                }
            }

            /* TODO: Can insert NAND or XOR in here*/
            _ => unreachable!(),
        }

        self.evaluate(&kind.right)
    }

    fn eval_set(&mut self, _expr: &Expr, kind: &SetExpr) -> ExecutionResult {
        let object = self.evaluate(&kind.object)?;

        if let Value::Instance(inst) = object {
            let value = self.evaluate(&kind.value)?;
            inst.set(&kind.name, value.clone())?;

            Ok(value)
        } else {
            Err(Control::from(Error::runtime(
                kind.name.span,
                "Only instances have fields.",
            )))
        }
    }

    fn eval_super(&mut self, expr: &Expr, kind: &SuperExpr) -> ExecutionResult {
        let method_name = &kind.method.lexeme;

        let Some(&distance) = self.locals.get(&expr.id) else {
            panic!("distance not defined for super expression!");
        };
        let Some(Value::Class(superclass)) = self.env.get_at(distance, "super") else {
            panic!("superclass not defined for super!");
        };

        // This is an invariant and a hack!
        let Some(object) = self.env.get_at(distance - 1, "this") else {
            panic!("`this` not where it is expected to be!");
        };

        let method = match superclass.find_method(method_name) {
            Some(m) => m,
            None => {
                return Err(Control::from(Error::runtime(
                    kind.method.span,
                    format!("Undefined property '{}'.", method_name),
                )));
            }
        };

        Ok(Value::from(method.bind(object)))
    }

    fn eval_this(&mut self, expr: &Expr, kind: &ThisExpr) -> ExecutionResult {
        self.look_up_variable(&kind.keyword, expr)
    }

    fn eval_variable(&self, expr: &Expr, kind: &VariableExpr) -> ExecutionResult {
        self.look_up_variable(&kind.name, expr)
    }

    fn look_up_variable(&self, name: &Token, expr: &Expr) -> ExecutionResult {
        match self.locals.get(&expr.id) {
            Some(distance) => Ok(self.env.get_at(*distance, &name.lexeme).unwrap()),
            None => self.globals.get(&name.lexeme).ok_or_else(|| {
                Error::runtime(name.span, format!("Undefined variable '{}'", &name.lexeme)).into()
            }),
        }
    }

    fn eval_assign(&mut self, _expr: &Expr, kind: &AssignExpr) -> ExecutionResult {
        let value = self.evaluate(&kind.expression)?;

        self.env.assign(&kind.name.lexeme, value).ok_or_else(|| {
            Error::runtime(
                kind.name.span,
                format!("Undefined variable '{}'", &kind.name.lexeme),
            )
            .into()
        })
    }

    fn eval_unary(&mut self, _expr: &Expr, kind: &UnaryExpr) -> ExecutionResult {
        let right = self.evaluate(&kind.right)?;

        match kind.operator.ty {
            TokenType::Minus => {
                let a = Self::as_number(&right, &kind.operator)?;

                Ok(Value::Num(-a))
            }
            TokenType::Bang => Ok(Value::Bool(!Self::is_truthy(&right))),

            _ => unreachable!(),
        }
    }

    fn eval_binary(&mut self, expr: &Expr, kind: &BinaryExpr) -> ExecutionResult {
        let left = self.evaluate(kind.left.as_ref())?;
        let right = self.evaluate(kind.right.as_ref())?;

        match kind.operator.ty {
            /* Special Case: Needs to handle strings and numbers */
            TokenType::Plus => match (&left, &right) {
                (Value::Num(a), Value::Num(b)) => Ok(Value::Num(a + b)),
                (Value::Str(a), Value::Str(b)) => Ok(Value::Str(format!("{a}{b}"))),
                _ => Err(Control::Error(Error::runtime(
                    expr.span,
                    "Operands must both be numbers or strings.",
                ))),
            },

            TokenType::EqualEqual => Ok(Value::Bool(Self::is_equal(&left, &right))),
            TokenType::BangEqual => Ok(Value::Bool(!Self::is_equal(&left, &right))),

            TokenType::Minus
            | TokenType::Slash
            | TokenType::Star
            | TokenType::Greater
            | TokenType::GreaterEqual
            | TokenType::Less
            | TokenType::LessEqual => {
                let (a, b) = Self::as_numbers(&left, &right, &kind.operator)?;

                Ok(match kind.operator.ty {
                    TokenType::Minus => Value::Num(a - b),
                    TokenType::Slash => Value::Num(a / b),
                    TokenType::Star => Value::Num(a * b),
                    TokenType::Greater => Value::Bool(a > b),
                    TokenType::GreaterEqual => Value::Bool(a >= b),
                    TokenType::Less => Value::Bool(a < b),
                    TokenType::LessEqual => Value::Bool(a <= b),

                    /* Guaranteed by the match one level up */
                    _ => unreachable!(),
                })
            }

            _ => unreachable!(),
        }
    }

    fn eval_call(&mut self, _expr: &Expr, kind: &CallExpr) -> ExecutionResult {
        let callee = self.evaluate(kind.callee.as_ref())?;

        let mut arguments = Vec::new();
        for argument in kind.arguments.iter() {
            let arg = self.evaluate(argument)?;
            arguments.push(arg);
        }

        match callee {
            Value::Fun(fun) => fun.call(self, &arguments).map_err(Control::from),
            Value::Class(klass) => klass.call(self, &arguments).map_err(Control::from),

            // TODO: The following should pull the span from the callee, not the paren. needs spans
            // in exprs first.
            _ => Err(Control::Error(Error::value_not_callable(kind.paren.span))),
        }
    }

    fn eval_get(&mut self, _expr: &Expr, kind: &GetExpr) -> ExecutionResult {
        let object = self.evaluate(&kind.object)?;

        let result = match object {
            Value::Instance(i) => i.get(&kind.name).map_err(Control::from)?,
            Value::Class(c) => c.get(&kind.name).map_err(Control::from)?,
            _ => {
                return Err(Control::from(Error::runtime(
                    kind.name.span,
                    "Only instances have fields.",
                )));
            }
        };

        // If this is a getter method, we have to unwrap the value to get to it to call it. If at
        // any stage we can't pattern match, short-circuit and return the result.
        if let Value::Fun(callable) = &result
            && let CallableKindInner::User(fun) = callable.0.as_ref()
            && fun.def.is_getter()
        {
            fun.call(self, &[]).map_err(Control::from)
        } else {
            Ok(result)
        }
    }

    fn eval_function(&self, _expr: &Expr, kind: &FunctionExpr) -> ExecutionResult {
        Ok(Value::from_function_expr_with_closure(
            kind.clone(),
            self.env.clone(),
        ))
    }

    /* Helpers */

    pub fn resolve(&mut self, id: NodeId, depth: usize) {
        self.locals.insert(id, depth);
    }

    fn as_numbers(left: &Value, right: &Value, operator: &Token) -> Result<(f64, f64), Error> {
        match (left, right) {
            (Value::Num(a), Value::Num(b)) => Ok((*a, *b)),
            _ => Err(Error::runtime(operator.span, "Operands must be numbers.")),
        }
    }

    fn as_number(right: &Value, operator: &Token) -> Result<f64, Error> {
        match right {
            Value::Num(a) => Ok(*a),
            _ => Err(Error::runtime(operator.span, "Operand must be a number.")),
        }
    }

    fn is_truthy(val: &Value) -> bool {
        !matches!(val, Value::Bool(false) | Value::Nil)
    }

    fn is_equal(left: &Value, right: &Value) -> bool {
        match (left, right) {
            (Value::Nil, Value::Nil) => true,
            (Value::Nil, _) => false,
            (a, b) => a == b,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_result(src: &str) -> eyre::Result<Value> {
        let mut interpreter = Interpreter::new();

        crate::run(&mut interpreter, src)
    }

    fn eval(src: &str) -> Value {
        run_result(src).unwrap_or_else(|e| panic!("interpreting_failed:\n{e}"))
    }

    fn eval_err(src: &str) -> String {
        run_result(src)
            .expect_err("expected a runtime error")
            .to_string()
    }

    #[test]
    fn interpret_arithmetic() {
        assert_eq!(eval("2 + 3 + 5;"), Value::Num(10.0));
    }

    #[test]
    fn interpret_grouping() {
        assert_eq!(eval("(2 + 3) * 5;"), Value::Num(25.0));
    }

    #[test]
    fn interpret_string_concatenation() {
        assert_eq!(eval(r#""foo" + "bar";"#), Value::Str("foobar".to_string()));
    }

    #[test]
    fn interpret_mixed_operand_addition_error() {
        assert!(eval_err(r#"5 + "foo";"#).contains("Operands must both be numbers or strings"));
    }

    #[test]
    fn interpret_nil_comparison() {
        assert_eq!(eval(r#"nil == false;"#), Value::Bool(false));
        assert_eq!(eval(r#"nil == nil;"#), Value::Bool(true));
    }

    #[test]
    fn interpret_numeric_comparison() {
        assert_eq!(eval(r#"5 <= 3;"#), Value::Bool(false));
        assert_eq!(eval(r#"8 == 8;"#), Value::Bool(true));
    }

    #[test]
    fn interpret_eq() {
        assert_eq!(eval(r#"5 == 5;"#), Value::Bool(true));
        assert_eq!(eval(r#"5 == 3;"#), Value::Bool(false));

        assert_eq!(eval(r#""foo" == "foo";"#), Value::Bool(true));
        assert_eq!(eval(r#""foo" == "bar";"#), Value::Bool(false));
    }

    #[test]
    fn interpret_neq() {
        assert_eq!(eval(r#"3 != 5;"#), Value::Bool(true));
        assert_eq!(eval(r#"5 != 5;"#), Value::Bool(false));
        assert_eq!(eval(r#"5 != 3;"#), Value::Bool(true));

        assert_eq!(eval(r#""foo" != "foo";"#), Value::Bool(false));
        assert_eq!(eval(r#""foo" != "bar";"#), Value::Bool(true));
    }

    #[test]
    fn interpret_leq() {
        assert_eq!(eval(r#"3 <= 5;"#), Value::Bool(true));
        assert_eq!(eval(r#"5 <= 5;"#), Value::Bool(true));
        assert_eq!(eval(r#"5 <= 3;"#), Value::Bool(false));
    }

    #[test]
    fn interpret_geq() {
        assert_eq!(eval(r#"3 >= 5;"#), Value::Bool(false));
        assert_eq!(eval(r#"5 >= 5;"#), Value::Bool(true));
        assert_eq!(eval(r#"5 >= 3;"#), Value::Bool(true));
    }

    #[test]
    fn interpret_assignment() {
        assert_eq!(eval(r#"var a = 3;"#), Value::Nil);
    }

    #[test]
    fn interpret_var_expr() {
        assert_eq!(
            eval(
                r#"
var a = 3;
a;
"#
            ),
            Value::Num(3.0)
        );
    }

    #[test]
    fn interpret_block() {
        assert_eq!(
            eval(
                r#"
{
    var b = 2;
    b;
}
"#
            ),
            Value::Num(2.0)
        );
    }

    #[test]
    fn interpret_if() {
        assert_eq!(
            eval(r#"if (true) "foo"; else "bar";"#),
            Value::Str(String::from("foo"))
        );
    }

    #[test]
    fn interpret_logical_or() {
        assert_eq!(eval(r#""hi" or 2;"#), Value::Str(String::from("hi")));
    }

    #[test]
    fn interpret_logical_and() {
        assert_eq!(eval(r#""hi" and 2;"#), Value::Num(2.0));
    }

    #[test]
    fn interpret_while_loop() {
        assert_eq!(
            eval(
                r#"
var a = 1;
while (a < 10) {
    a = a + 1;
    print a;
}
a;
"#
            ),
            Value::Num(10.0)
        );
    }

    #[test]
    fn interpret_variable_shadowing() {
        assert_eq!(
            eval(
                r#"
var a = 1;
{
    var a = 5;
}
a;
"#
            ),
            Value::Num(1.0)
        );
    }

    #[test]
    fn interpret_variable_block_assignment() {
        assert_eq!(
            eval(
                r#"
var a = 1;
{
    a = 5;
}
a;
"#
            ),
            Value::Num(5.0)
        );
    }

    #[test]
    fn interpret_function_definition() {
        assert_eq!(
            eval(
                r#"
fun foo(x, y) {
    x = x + 1;
    print x + y;
}
"#
            ),
            Value::Nil,
        );
    }

    #[test]
    fn interpret_function_call() {
        assert_eq!(
            eval(
                r#"
fun foo(x, y) {
    x = x + 1;
    return x + y;
}
foo(6, 7);
"#
            ),
            Value::Num(14.0)
        );
    }

    #[test]
    fn interpret_break() {
        assert_eq!(
            eval(
                r#"
var x = 0;
while (x < 5 ) {
    if (x == 2) break;
    x = x + 1;
}
x;
"#
            ),
            Value::Num(2.0)
        );
    }

    #[test]
    fn interpret_clock_native_function() {
        assert!(matches!(eval("clock();"), Value::Num(n) if n > 0.0));
    }

    #[test]
    fn interpret_first_class_functions() {
        assert_eq!(
            eval(
                r#"
var func = fun (x) { return x + 3; };

fun somefun (x, fn) {
    return fn(x);
}

somefun(3, func);
"#
            ),
            Value::Num(6.0)
        );
    }

    #[test]
    fn interpret_class() {
        assert_eq!(
            eval(
                r#"
class DevonshireCream {
    serveOn() {
        return "scones";
    }
}
"#
            ),
            Value::Nil
        );
    }

    #[test]
    fn interpret_get_set_properties() {
        assert_eq!(
            eval(
                r#"
class Bagel {}
var bagel = Bagel();
bagel.foo = 100;
bagel.bar = 10;
bagel.foo;
"#
            ),
            Value::Num(100.0)
        );
    }

    #[test]
    fn interpret_method_call() {
        assert_eq!(
            eval(
                r#"
class DevonshireCream {
    serveOn() {
        return "scones";
    }
}
var cream = DevonshireCream();
cream.serveOn();
"#
            ),
            Value::Str(String::from("scones"))
        );
    }

    #[test]
    fn interpret_this() {
        assert_eq!(
            eval(
                r#"
class Foo {
    getValue() {
        return this.value;
    }
}

var foo = Foo();
foo.value = 10;
var bar = foo.getValue();
foo.value = 20;
var baz = bar + foo.value;
baz;
"#
            ),
            Value::Num(30.0)
        );
    }

    #[test]
    fn interpret_this_outside_class() {
        assert!(eval_err("this;").contains("outside of a class."));
    }

    #[test]
    fn interpret_initializer() {
        assert_eq!(
            eval(
                r#"
class Foo {
    init() {
        this.bar = 100;
    }
}

var foo = Foo();
foo.bar;
"#
            ),
            Value::Num(100.0)
        );
    }

    #[test]
    fn interpret_return_value_inside_constructor() {
        assert!(
            eval_err(
                r#"
class Foo {
    init() {
        return 100;
    }
}
var foo = Foo();
"#
            )
            .contains("return a value from an initializer")
        );
    }

    #[test]
    fn interpret_class_methods() {
        assert_eq!(
            eval(
                r#"
class Math {
    class sqrt(x) {
        return x * x;
    }
}
Math.sqrt(2);
"#
            ),
            Value::Num(4.0)
        );
    }

    #[test]
    fn interpret_getter_methods() {
        assert_eq!(
            eval(
                r#"
class Circle {
    init(radius) {
        this.radius = radius;
    }

    area {
        return 3.141592653 * this.radius * this.radius;
    }
}

var circle = Circle(4);
circle.area;
"#
            ),
            Value::Num(50.265482448)
        );
    }

    #[test]
    fn interpret_class_getter_methods() {
        assert_eq!(
            eval(
                r#"
class Math {
    class pi {
        return 3.141592653;
    }

    class sq(x) {
      return x * x;
    }
}

class Circle {
    init(radius) {
        this.radius = radius;
    }

    area {
        return Math.pi * Math.sq(this.radius);
    }
}
var c = Circle(4);
c.area;
"#
            ),
            Value::Num(50.265482448)
        );
    }

    #[test]
    fn interpret_class_inheritance() {
        assert_eq!(
            eval(
                r#"
class Canis {
    speak() {
        return "bark";
    }
}

class Dog < Canis {}
Dog().speak();
"#
            ),
            Value::Str(String::from("bark"))
        );
    }

    #[test]
    fn interpret_super() {
        assert_eq!(
            eval(
                r#"
class Parent {
    foo() {
        return 10;
    }
}

class Child < Parent {
    bar() {
        return super.foo();
    }
}
var c = Child();
c.bar();
"#
            ),
            Value::Num(10.0)
        );
    }
}
