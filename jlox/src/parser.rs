/* parser.rs
 *
 */

use crate::error::*;
use crate::expr::*;
use crate::stmt::*;
use crate::token::*;
use crate::value::*;

pub fn parse(tokens: Vec<Token>) -> Result<Program, ParseErrors> {
    let parser = Parser::default();

    parser.parse(tokens)
}

#[derive(Debug)]
pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
    statements: Vec<Stmt>,
    errors: Vec<Error>,
}

impl Default for Parser {
    fn default() -> Self {
        Self {
            tokens: Vec::new(),
            current: 0,
            statements: Vec::new(),
            errors: Vec::new(),
        }
    }
}

impl Parser {
    /* Patterns */

    fn parse(mut self, tokens: Vec<Token>) -> Result<Program, ParseErrors> {
        self.tokens = tokens;

        while !self.is_at_end() {
            match self.declaration() {
                Ok(decl) => self.statements.push(decl),
                Err(err) => {
                    self.errors.push(err);
                    self.synchronize();
                }
            }
        }

        if self.errors.is_empty() {
            Ok(Program(self.statements))
        } else {
            Err(ParseErrors(self.errors))
        }
    }

    fn declaration(&mut self) -> Result<Stmt, Error> {
        match self.peek().ty {
            TokenType::Var => {
                self.consume(TokenType::Var)?;
                self.var_declaration()
            }
            TokenType::Class => {
                self.consume(TokenType::Class)?;
                self.class_declaration()
            }
            TokenType::Fun => {
                if matches!(self.next().ty, TokenType::Identifier(_)) {
                    self.consume(TokenType::Fun)?;
                    self.function_declaration()
                } else {
                    self.statement()
                }
            }
            _ => self.statement(),
        }
    }

    fn var_declaration(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();
        let name = self.consume_identifier()?;

        let initializer = if self.matches(&[TokenType::Equal]) {
            Some(self.expression()?)
        } else {
            None
        };
        self.consume(TokenType::Semicolon)?;

        Ok(self.make_stmt(&start, StmtKind::var(name, initializer)))
    }

    fn class_declaration(&mut self) -> Result<Stmt, Error> {
        let name = self.consume_identifier()?;

        let superclass = if self.matches(&[TokenType::Less]) {
            let sc_token = self.consume_identifier()?;
            Some(self.make_expr(&sc_token, ExprKind::variable(sc_token.clone())))
        } else {
            None
        };

        self.consume(TokenType::LeftBrace)?;

        let mut methods: Vec<Stmt> = Vec::new();
        while !self.check(&TokenType::RightBrace) && !self.is_at_end() {
            let method = self.method_declaration()?;
            methods.push(method);
        }

        self.consume(TokenType::RightBrace)?;

        Ok(self.make_stmt(&name.clone(), StmtKind::class(name, superclass, methods)))
    }

    fn function_declaration(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();

        /* Function name */
        let name = self.consume_identifier()?;

        /* Function Parameters */
        let _ = self.consume(TokenType::LeftParen)?;
        let params = Some(self.consume_function_parameters()?);
        let _ = self.consume(TokenType::RightParen)?;

        /* Function body */
        self.consume(TokenType::LeftBrace)?;
        let statements = self.block()?;

        Ok(self.make_stmt(&start, StmtKind::function(name, params, statements)))
    }

    fn method_declaration(&mut self) -> Result<Stmt, Error> {
        let is_class_method = self.matches(&[TokenType::Class]);

        /* Function name */
        let name = self.consume_identifier()?;

        /* Function Parameters */
        let params = if self.matches(&[TokenType::LeftParen]) {
            let p = self.consume_function_parameters()?;
            let _ = self.consume(TokenType::RightParen)?;

            Some(p)
        } else {
            // NOTE: init() function must take parameters
            if name.lexeme == "init".to_string() {
                return Err(Error::runtime(
                    name.span,
                    "init function must have parameters",
                ));
            }

            None
        };

        /* Function body */
        self.consume(TokenType::LeftBrace)?;
        let statements = self.block()?;

        let method = if is_class_method {
            StmtKind::class_method(name.clone(), params, statements)
        } else {
            StmtKind::method(name.clone(), params, statements)
        };

        Ok(self.make_stmt(&name.clone(), method))
    }

    fn statement(&mut self) -> Result<Stmt, Error> {
        let ty = self.peek().ty.clone();

        match ty {
            TokenType::For => {
                self.consume(TokenType::For)?;
                self.for_statement()
            }
            TokenType::If => {
                self.consume(TokenType::If)?;
                self.if_statement()
            }
            TokenType::Print => {
                self.consume(TokenType::Print)?;
                self.print_statement()
            }
            TokenType::Return => {
                self.consume(TokenType::Return)?;
                self.return_statement()
            }
            TokenType::Break => {
                self.consume(TokenType::Break)?;
                self.break_statement()
            }

            TokenType::While => {
                self.consume(TokenType::While)?;
                self.while_statement()
            }
            TokenType::LeftBrace => {
                self.consume(TokenType::LeftBrace)?;
                self.block_statement()
            }
            _ => self.expression_statement(),
        }
    }

    fn for_statement(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();
        let _ = self.consume(TokenType::LeftParen)?;

        /* Initializer*/
        let initializer = if self.matches(&[TokenType::Semicolon]) {
            None
        } else if self.matches(&[TokenType::Var]) {
            let decl = self.var_declaration()?;
            Some(decl)
        } else {
            let expr = self.expression_statement()?;
            Some(expr)
        };

        /* Condition */
        let parsed_cond = if !self.check(&TokenType::Semicolon) {
            let expr = self.expression()?;

            Some(expr)
        } else {
            None
        };
        let semicolon = self.consume(TokenType::Semicolon)?;

        /* Condition is true if it isn't explicitly set */
        let cond = match parsed_cond {
            Some(e) => e,
            None => self.make_expr(&semicolon, ExprKind::literal(Value::Bool(true))),
        };

        /* Increment */
        let increment = if !self.check(&TokenType::RightParen) {
            let increment_expr = self.expression()?;

            /* Construct manually to clone the span correctly */
            let increment_stmt = Stmt {
                id: NodeId::fresh(),
                span: increment_expr.span,
                kind: StmtKind::expression(increment_expr),
            };

            Some(increment_stmt)
        } else {
            None
        };

        let _ = self.consume(TokenType::RightParen)?;

        /* Body */
        let body = self.statement()?;

        /* If present, put the increment statement at the end of the body. */
        let while_kind = StmtKind::r#while(
            cond,
            match increment {
                Some(incr) => self.make_stmt(&start, StmtKind::block(vec![body, incr])),
                None => body,
            },
        );
        let while_loop = self.make_stmt(&start, while_kind);

        /* If present, put the initializer before the while loop */
        let for_loop = match initializer {
            Some(init) => self.make_stmt(&start, StmtKind::block(vec![init, while_loop])),
            None => while_loop,
        };

        Ok(for_loop)
    }

    fn if_statement(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();

        let _ = self.consume(TokenType::LeftParen)?;
        let condition = self.expression()?;
        let _ = self.consume(TokenType::RightParen)?;

        let then_branch = self.statement()?;
        let else_branch = if self.matches(&[TokenType::Else]) {
            Some(self.statement()?)
        } else {
            None
        };

        Ok(self.make_stmt(&start, StmtKind::r#if(condition, then_branch, else_branch)))
    }

    fn print_statement(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();

        let value = self.expression()?;
        self.consume(TokenType::Semicolon)?;

        Ok(self.make_stmt(&start, StmtKind::print(value)))
    }

    fn break_statement(&mut self) -> Result<Stmt, Error> {
        let keyword = self.previous().clone();
        let start = keyword.clone();

        self.consume(TokenType::Semicolon)?;

        Ok(self.make_stmt(&start, StmtKind::r#break(keyword)))
    }

    fn return_statement(&mut self) -> Result<Stmt, Error> {
        let keyword = self.previous().clone();
        let start = keyword.clone();

        let value = if !self.check(&TokenType::Semicolon) {
            Some(self.expression()?)
        } else {
            None
        };
        self.consume(TokenType::Semicolon)?;

        Ok(self.make_stmt(&start, StmtKind::r#return(keyword, value)))
    }

    fn while_statement(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();

        let _ = self.consume(TokenType::LeftParen)?;
        let condition = self.expression()?;
        let _ = self.consume(TokenType::RightParen)?;

        let body = self.statement()?;

        Ok(self.make_stmt(&start, StmtKind::r#while(condition, body)))
    }

    fn block_statement(&mut self) -> Result<Stmt, Error> {
        let start = self.previous().clone();

        let kind = StmtKind::block(self.block()?);

        Ok(self.make_stmt(&start, kind))
    }

    fn block(&mut self) -> Result<Vec<Stmt>, Error> {
        let mut statements: Vec<Stmt> = Vec::new();

        while !self.check(&TokenType::RightBrace) && !self.is_at_end() {
            let decl = self.declaration()?;
            statements.push(decl);
        }

        self.consume(TokenType::RightBrace)?;

        Ok(statements)
    }

    fn expression_statement(&mut self) -> Result<Stmt, Error> {
        let start = self.peek().clone();
        let expr = self.expression()?;
        self.consume(TokenType::Semicolon)?;

        Ok(self.make_stmt(&start, StmtKind::expression(expr)))
    }

    fn expression(&mut self) -> Result<Expr, Error> {
        self.assignment()
    }

    fn assignment(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let expr = self.logic_or()?;

        if self.matches(&[TokenType::Equal]) {
            let _equals = self.previous(); /* don't really need */
            let value = self.assignment()?;

            match expr.kind {
                ExprKind::Variable(k) => {
                    Ok(self.make_expr(&start, ExprKind::assign(k.name, value)))
                }
                ExprKind::Get(k) => {
                    Ok(self.make_expr(&start, ExprKind::set(*k.object, k.name, value)))
                }

                /* TODO: make this come from expr instead */
                _ => Err(Error::invalid_assignment(self.peek().span)),
            }
        } else {
            Ok(expr)
        }
    }

    fn logic_or(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let mut expr = self.logic_and()?;

        while self.matches(&[TokenType::Or]) {
            let operator = self.previous().clone();
            let right = self.logic_and()?;

            expr = self.make_expr(&start, ExprKind::logical(expr, operator, right));
        }

        Ok(expr)
    }

    fn logic_and(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let mut expr = self.equality()?;

        while self.matches(&[TokenType::And]) {
            let operator = self.previous().clone();
            let right = self.logic_and()?;

            expr = self.make_expr(&start, ExprKind::logical(expr, operator, right));
        }

        Ok(expr)
    }

    fn equality(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let mut expr: Expr = self.comparison()?;

        while self.matches(&[TokenType::EqualEqual, TokenType::BangEqual]) {
            let operator = self.previous().clone();
            let right = self.comparison()?;

            expr = self.make_expr(&start, ExprKind::binary(expr, operator, right));
        }

        Ok(expr)
    }

    fn comparison(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let mut expr: Expr = self.term()?;

        while self.matches(&[
            TokenType::Greater,
            TokenType::GreaterEqual,
            TokenType::Less,
            TokenType::LessEqual,
        ]) {
            let operator = self.previous().clone();
            let right = self.term()?;

            expr = self.make_expr(&start, ExprKind::binary(expr, operator, right));
        }

        Ok(expr)
    }

    fn term(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let mut expr: Expr = self.factor()?;

        while self.matches(&[TokenType::Plus, TokenType::Minus]) {
            let operator = self.previous().clone();
            let right = self.factor()?;

            expr = self.make_expr(&start, ExprKind::binary(expr, operator, right));
        }

        Ok(expr)
    }

    fn factor(&mut self) -> Result<Expr, Error> {
        let start = self.peek().clone();
        let mut expr: Expr = self.unary()?;

        while self.matches(&[TokenType::Slash, TokenType::Star]) {
            let operator = self.previous().clone();
            let right = self.unary()?;

            expr = self.make_expr(&start, ExprKind::binary(expr, operator, right));
        }

        Ok(expr)
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        if self.matches(&[TokenType::Bang, TokenType::Minus]) {
            let operator = self.previous().clone();
            let right = self.unary()?;

            Ok(self.make_expr(&operator.clone(), ExprKind::unary(operator, right)))
        } else {
            self.call()
        }
    }

    fn call(&mut self) -> Result<Expr, Error> {
        let mut expr = self.primary()?;

        loop {
            if self.matches(&[TokenType::LeftParen]) {
                expr = self.finish_call(expr)?;
            } else if self.matches(&[TokenType::Dot]) {
                let name = self.consume_identifier()?;
                expr = self.make_expr(&name.clone(), ExprKind::get(expr, name))
            } else {
                break;
            }
        }

        Ok(expr)
    }

    fn finish_call(&mut self, callee: Expr) -> Result<Expr, Error> {
        let start = self.previous().clone();
        let mut arguments = Vec::new();

        if !self.check(&TokenType::RightParen) {
            loop {
                let arg = self.expression()?;
                arguments.push(arg);

                if arguments.len() >= 255 {
                    return Err(Error::too_many_arguments(self.peek().span));
                }

                if !self.matches(&[TokenType::Comma]) {
                    break;
                }
            }
        }

        let paren = self.consume(TokenType::RightParen)?;

        Ok(self.make_expr(&start, ExprKind::call(callee, paren, arguments)))
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        let token = self.advance().clone();

        match token.ty {
            TokenType::LeftParen => {
                let expr = self.expression()?;
                self.consume(TokenType::RightParen)?;

                Ok(self.make_expr(&token, ExprKind::grouping(expr)))
            }

            TokenType::Super => {
                let keyword = token;
                self.consume(TokenType::Dot)?;
                let method = self.consume_identifier()?;

                Ok(self.make_expr(&keyword.clone(), ExprKind::super_(keyword, method)))
            }

            TokenType::This => Ok(self.make_expr(&token, ExprKind::this(token.clone()))),

            TokenType::Identifier(_) => {
                Ok(self.make_expr(&token, ExprKind::variable(token.clone())))
            }

            TokenType::Fun => self.function_expr(),

            // NOTE: This tries to pull a value, otherwise it errors. May have to explode into match
            // later.
            _ => {
                let value = Value::from_token(token.clone()).unwrap();
                let kind = ExprKind::literal(value);

                Ok(self.make_expr(&token, kind))
            }
        }
    }

    fn function_expr(&mut self) -> Result<Expr, Error> {
        let start = self.previous().clone();
        /* Function Parameters */
        let _ = self.consume(TokenType::LeftParen)?;
        let params = Some(self.consume_function_parameters()?);
        let _ = self.consume(TokenType::RightParen)?;

        /* Function body */
        self.consume(TokenType::LeftBrace)?;
        let statements = self.block()?;

        Ok(self.make_expr(&start, ExprKind::function(params, statements)))
    }

    /* Helper Functions */

    fn make_expr(&mut self, start: &Token, kind: ExprKind) -> Expr {
        Expr {
            id: NodeId::fresh(),
            span: start.span.to(self.previous().span),
            kind,
        }
    }

    fn make_stmt(&mut self, start: &Token, kind: StmtKind) -> Stmt {
        Stmt {
            id: NodeId::fresh(),
            span: start.span.to(self.previous().span),
            kind,
        }
    }

    fn consume(&mut self, ty: TokenType) -> Result<Token, Error> {
        if self.check(&ty) {
            Ok(self.advance().clone())
        } else {
            Err(Error::wrong_token(ty, self.peek()))
        }
    }

    fn consume_identifier(&mut self) -> Result<Token, Error> {
        if matches!(self.peek().ty, TokenType::Identifier(_)) {
            Ok(self.advance().clone())
        } else {
            Err(Error::wrong_token(
                TokenType::Identifier(String::new()),
                self.peek(),
            ))
        }
    }

    fn consume_function_parameters(&mut self) -> Result<Vec<Token>, Error> {
        let mut params = Vec::new();
        if !self.check(&TokenType::RightParen) {
            loop {
                if params.len() > 255 {
                    return Err(Error::too_many_arguments(self.peek().span));
                }

                let param = self.consume_identifier()?;
                params.push(param);

                if !self.matches(&[TokenType::Comma]) {
                    break;
                }
            }
        }

        Ok(params)
    }

    fn synchronize(&mut self) {
        self.advance();

        while !self.is_at_end() {
            let prev = self.previous();

            if prev.ty == TokenType::Semicolon {
                return;
            }

            let curr = self.peek();

            match curr.ty {
                TokenType::Class
                | TokenType::For
                | TokenType::Fun
                | TokenType::If
                | TokenType::Print
                | TokenType::Return
                | TokenType::Var
                | TokenType::While => return,
                _ => {}
            }

            self.advance();
        }
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.current - 1]
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.current]
    }

    fn next(&self) -> &Token {
        if self.is_at_end() {
            self.peek()
        } else {
            &self.tokens[self.current + 1]
        }
    }

    fn advance(&mut self) -> &Token {
        if !self.is_at_end() {
            self.current += 1;
        }

        self.previous()
    }

    fn matches(&mut self, tokens: &[TokenType]) -> bool {
        let token = self.peek();

        if tokens.contains(&token.ty) {
            self.advance();

            true
        } else {
            false
        }
    }

    fn check(&self, ty: &TokenType) -> bool {
        if self.is_at_end() {
            return false;
        }

        self.peek().ty == *ty
    }

    fn is_at_end(&self) -> bool {
        self.peek().ty == TokenType::EOF
    }
}

#[cfg(test)]
mod tests {
    use crate::scanner;

    use super::*;

    fn sexpr(src: &str) -> String {
        let tokens = scanner::scan(src.to_string()).expect("scanning failed.");
        let ast = parse(tokens).expect("parsing failed.");

        ast.to_string()
    }

    #[test]
    fn parse_print_statement() {
        assert_eq!(sexpr(r#"print "Hello, world!";"#), "(print Hello, world!)");
    }

    #[test]
    fn parse_number() {
        assert_eq!(sexpr("123;"), "(expr 123)")
    }

    #[test]
    fn parse_true() {
        assert_eq!(sexpr("true;"), "(expr true)")
    }

    #[test]
    fn parse_false() {
        assert_eq!(sexpr("false;"), "(expr false)")
    }

    #[test]
    fn parse_nil() {
        assert_eq!(sexpr("nil;"), "(expr nil)")
    }

    #[test]
    fn parse_identifier() {
        assert_eq!(sexpr("identifier;"), "(expr Identifier(\"identifier\"))")
    }

    #[test]
    fn parse_addition() {
        assert_eq!(sexpr("1 + 2;"), "(expr (+ 1 2))")
    }

    #[test]
    fn parse_division() {
        assert_eq!(sexpr("1 / 2;"), "(expr (/ 1 2))")
    }

    #[test]
    fn parse_comparison() {
        assert_eq!(sexpr("3 < 5;"), "(expr (< 3 5))")
    }

    #[test]
    fn parse_equality() {
        assert_eq!(sexpr("100 == 100;"), "(expr (== 100 100))")
    }

    #[test]
    fn parse_negation() {
        assert_eq!(sexpr("-32;"), "(expr (- 32))")
    }

    #[test]
    fn parse_grouping() {
        assert_eq!(sexpr("1 / (2 + 3);"), "(expr (/ 1 (group (+ 2 3))))")
    }

    #[test]
    fn parse_mult_addition_ordering() {
        assert_eq!(sexpr("1 / (2 + 3);"), "(expr (/ 1 (group (+ 2 3))))")
    }

    #[test]
    fn parse_var_decl() {
        assert_eq!(sexpr("var a;"), "(var a)")
    }

    #[test]
    fn parse_var_decl_assign() {
        assert_eq!(sexpr("var a = 5;"), "(var a 5)")
    }

    #[test]
    fn parse_assignment_expr() {
        assert_eq!(sexpr("a = 5;"), "(expr (= Identifier(\"a\") 5))")
    }

    #[test]
    fn parse_multiple_statements() {
        assert_eq!(sexpr("1; 2;"), "(expr 1)(expr 2)")
    }

    #[test]
    fn parse_block_statement() {
        assert_eq!(
            sexpr("{ var a; a = 1; }"),
            r#"(block (var a)(expr (= Identifier("a") 1)))"#
        )
    }

    #[test]
    fn parse_if_statement() {
        assert_eq!(sexpr("if (true) 1; else 0;"), "(if true (expr 1) (expr 0))")
    }

    #[test]
    fn parse_logical_and() {
        assert_eq!(sexpr("1 and 2;"), "(expr (and 1 2))")
    }

    #[test]
    fn parse_logical_or() {
        assert_eq!(sexpr("1 or 2;"), "(expr (or 1 2))")
    }

    #[test]
    fn parse_while_statement() {
        assert_eq!(
            sexpr(
                r#"
var a = 1;
while (a < 10) {
    a = a + 1;
}
"#
            ),
            "(var a 1)(while (< Identifier(\"a\") 10) (block (expr (= Identifier(\"a\") (+ Identifier(\"a\") 1)))))"
        )
    }

    #[test]
    fn parse_break_statement() {
        assert_eq!(
            sexpr(
                r#"
var a = 1;
while (a < 10) {
    a = a + 1;
    if (a > 5) break;
    a = 100;
}
"#
            ),
            r#"(var a 1)(while (< Identifier("a") 10) (block (expr (= Identifier("a") (+ Identifier("a") 1)))(if (> Identifier("a") 5) (break))(expr (= Identifier("a") 100))))"#
        )
    }

    #[test]
    fn parse_for_statement() {
        assert_eq!(
            sexpr(
                r#"
for (var i = 0; i < 10; i = i + 1) {
    print i;
}
"#
            ),
            "(block (var i 0)(while (< Identifier(\"i\") 10) (block (block (print Identifier(\"i\")))(expr (= Identifier(\"i\") (+ Identifier(\"i\") 1))))))"
        )
    }

    #[test]
    fn parse_function_call() {
        assert_eq!(
            sexpr(r#"foo(x, y, z);"#),
            r#"(expr (Identifier("foo") Identifier("x") Identifier("y") Identifier("z")))"#,
        )
    }

    #[test]
    fn parse_function_declaration() {
        assert_eq!(
            sexpr(
                r#"
fun foo(x) {
    y = x + 10;
    print y;
}
"#
            ),
            r#"(fun foo (x) (expr (= Identifier("y") (+ Identifier("x") 10)))(print Identifier("y")))"#
        )
    }

    #[test]
    fn parse_return_statement() {
        assert_eq!(sexpr("fun (x) { return x; };"), "(expr (fn <anonymous>))");
    }

    #[test]
    fn parse_valid_but_useless_function_expr() {
        assert_eq!(sexpr("fun (x) { print x; };"), "(expr (fn <anonymous>))");
    }

    #[test]
    fn parse_class() {
        assert_eq!(
            sexpr(
                r#"
class DevonshireCream {
    serveOn() {
        return "scones";
    }
}
"#
            ),
            r#"(class Identifier("DevonshireCream"))"#
        )
    }
}
