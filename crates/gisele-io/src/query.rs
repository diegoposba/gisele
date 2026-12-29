//! Requête écrite sur une couche, comme `surface > 500 and commune = 'Bourges'`. Elle parle la langue
//! de QGIS pour tout ce qu'elle sait faire ; ses règles sont dans `docs/M3.md` (D029).
//!
//! Une réponse a trois états, comme en SQL : oui, non, ou rien quand une case vide empêche de
//! répondre. Seul un oui garde l'entité.

use std::borrow::Cow;
use std::cmp::Ordering;

use serde::Serialize;

use crate::attributes::{Column, Value};
use crate::column::{ColumnValues, parsed};

/// Parenthèses et `not` les uns dans les autres, et calculs, au plus : la suite se lit en
/// s'enfonçant d'autant.
const DEEPEST: usize = 64;
const LONGEST: usize = 200;
/// Un entier plus long ne tiendrait pas dans un nombre à virgule : il se compare comme un texte.
const DIGITS: usize = 15;

/// Pourquoi une requête ne se lit pas. L'interface traduit le code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QueryError {
    pub code: &'static str,
    /// Ce qui pose problème, tel que c'est écrit.
    pub word: String,
    /// Sa place dans le texte, comptée comme en JavaScript.
    pub start: usize,
    pub end: usize,
}

/// La même chose, en octets.
struct Fault {
    code: &'static str,
    start: usize,
    end: usize,
}

impl Fault {
    fn tell(&self, text: &str) -> QueryError {
        let place = |end: usize| text[..end].encode_utf16().count();
        QueryError {
            code: self.code,
            word: text[self.start..self.end].to_owned(),
            start: place(self.start),
            end: place(self.end),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    /// Entre apostrophes : toujours un texte.
    Text(String),
    /// Entre guillemets : une colonne, ou un texte si aucune ne porte ce nom.
    Quoted(String),
    /// Colonne ou commande, en minuscules.
    Word(String),
    Sign(&'static str),
    End,
}

#[derive(Debug, Clone)]
struct Lexeme {
    token: Token,
    start: usize,
    end: usize,
}

/// Les plus longs d'abord : `<=` n'est pas `<` puis `=`.
const SIGNS: [(&str, &str); 24] = [
    ("<>", "<>"),
    ("!=", "<>"),
    ("<=", "<="),
    (">=", ">="),
    ("==", "="),
    ("||", "||"),
    ("//", "//"),
    ("≠", "<>"),
    ("≤", "<="),
    ("≥", ">="),
    ("=", "="),
    ("<", "<"),
    (">", ">"),
    ("+", "+"),
    ("-", "-"),
    ("−", "-"),
    ("*", "*"),
    ("×", "*"),
    ("/", "/"),
    ("%", "%"),
    ("^", "^"),
    ("(", "("),
    (")", ")"),
    (",", ","),
];

fn is_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// Longueur du début d'un texte dont toutes les lettres conviennent.
fn run(text: &str, fits: impl Fn(char) -> bool) -> usize {
    text.find(|letter| !fits(letter)).unwrap_or(text.len())
}

/// Longueur du nombre par lequel commence un texte.
fn number_length(text: &str) -> usize {
    let digits = |from: usize| run(&text[from..], |c| c.is_ascii_digit());
    let mut end = digits(0);
    if text[end..].starts_with('.') {
        end += 1 + digits(end + 1);
    }
    if text[end..].starts_with(['e', 'E']) {
        let sign = usize::from(text[end + 1..].starts_with(['+', '-']));
        let power = digits(end + 1 + sign);
        if power > 0 {
            end += 1 + sign + power;
        }
    }
    end
}

/// Lit ce qui est entre guillemets. Renvoie aussi où ils se ferment, s'ils se ferment.
fn quoted(text: &str) -> Option<(Token, usize)> {
    let mut letters = text.char_indices().peekable();
    let (_, open) = letters.next()?;
    let close = match open {
        '“' | '”' => '”',
        '«' => '»',
        '‘' | '’' => '’',
        same => same,
    };
    let mut inside = String::new();
    while let Some((place, letter)) = letters.next() {
        if letter == close {
            // Doublé, il fait partie du texte : 'L''Isle'.
            if open == close && letters.next_if(|(_, next)| *next == close).is_some() {
                inside.push(letter);
                continue;
            }
            let token = match open {
                '\'' | '‘' | '’' => Token::Text(inside),
                '«' => Token::Quoted(inside.trim().to_owned()),
                _ => Token::Quoted(inside),
            };
            return Some((token, place + letter.len_utf8()));
        }
        let special = letter == '\\' && open == '\'';
        let escaped = |next: char| match next {
            'n' => Some('\n'),
            't' => Some('\t'),
            '\'' | '\\' => Some(next),
            // Les autres comptent dans un modèle : '50\%'.
            _ => None,
        };
        match letters.peek().and_then(|(_, next)| escaped(*next)) {
            Some(next) if special => {
                letters.next();
                inside.push(next);
            }
            _ => inside.push(letter),
        }
    }
    None
}

/// Découpe une requête en mots, nombres, textes et signes.
fn split(text: &str) -> Result<Vec<Lexeme>, Fault> {
    let mut lexemes = Vec::new();
    let mut start = 0;
    while let Some(letter) = text[start..].chars().next() {
        let rest = &text[start..];
        if letter.is_whitespace() {
            start += letter.len_utf8();
            continue;
        }
        let fault = |code, length: usize| Fault {
            code,
            start,
            end: start + length,
        };
        let second = rest[letter.len_utf8()..].chars().next();
        let digit = |letter: char| letter.is_ascii_digit();
        let (token, length) = if "'\"“”«‘’".contains(letter) {
            quoted(rest).ok_or_else(|| fault("unclosed_text", rest.trim_end().len()))?
        } else if digit(letter) || letter == '.' && second.is_some_and(digit) {
            let length = number_length(rest);
            let (number, more) = (&rest[..length], run(&rest[length..], is_letter));
            if more > 0 {
                // « 2A004 » ou « 2020_pop » : un nom, pas un nombre.
                (
                    Token::Word(rest[..length + more].to_lowercase()),
                    length + more,
                )
            } else if length > DIGITS && number.bytes().all(|b| b.is_ascii_digit()) {
                (Token::Text(number.to_owned()), length)
            } else {
                let number = number.parse().map_err(|_| fault("unexpected", length))?;
                (Token::Number(number), length)
            }
        } else if is_letter(letter) {
            let length = run(rest, is_letter);
            (Token::Word(rest[..length].to_lowercase()), length)
        } else if "$@~".contains(letter) {
            return Err(fault("unknown_function", 1 + run(&rest[1..], is_letter)));
        } else if let Some((sign, same)) = SIGNS.iter().find(|(sign, _)| rest.starts_with(sign)) {
            (Token::Sign(same), sign.len())
        } else {
            return Err(fault("unexpected", letter.len_utf8()));
        };
        lexemes.push(Lexeme {
            token,
            start,
            end: start + length,
        });
        start += length;
    }
    lexemes.push(Lexeme {
        token: Token::End,
        start,
        end: start,
    });
    Ok(lexemes)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Compare {
    Equal,
    Different,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Math {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// Division sans ce qui suit la virgule.
    Whole,
    Remainder,
    Power,
}

/// Morceau d'un modèle de `like`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece {
    /// `%` : n'importe quel texte, même vide.
    Any,
    /// `_` : une lettre.
    One,
    Letter(char),
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Literal(Value),
    /// Rang parmi les colonnes de la requête.
    Column(usize),
    Opposite(Box<Expr>),
    Math(Math, Box<[Expr; 2]>),
    /// Deux textes bout à bout.
    Join(Box<[Expr; 2]>),
    Compare(Compare, Box<[Expr; 2]>),
    /// `is` : répond toujours, même pour une case vide.
    Same(Box<[Expr; 2]>),
    /// Une valeur, puis ses deux bornes.
    Between(Box<[Expr; 3]>),
    In(Box<Expr>, Vec<Expr>),
    Like(Box<[Expr; 2]>),
    /// `like`, quand son modèle est écrit dans la requête.
    Matches(Box<Expr>, Vec<Piece>),
    Not(Box<Expr>),
    All(Vec<Expr>),
    Any(Vec<Expr>),
    /// Réponse déjà connue pour chaque valeur différente d'une colonne.
    Known(usize, Vec<Option<bool>>),
}

/// Morceau de la requête, et sa place dans le texte.
struct Part {
    expr: Expr,
    start: usize,
    end: usize,
    /// Texte entre guillemets, faute d'une colonne de ce nom.
    guess: bool,
}

/// Colonne employée seule, comme une réponse.
#[derive(Debug, Clone, PartialEq)]
struct Bare {
    column: usize,
    error: QueryError,
}

struct Parser<'a> {
    text: &'a str,
    lexemes: Vec<Lexeme>,
    next: usize,
    known: &'a [Column],
    columns: Vec<String>,
    bare: Vec<Bare>,
    depth: usize,
    sums: usize,
}

type Parsed<T> = Result<T, Fault>;

impl Parser<'_> {
    fn peek(&self) -> &Lexeme {
        // Le dernier est toujours la fin du texte.
        &self.lexemes[self.next.min(self.lexemes.len() - 1)]
    }

    fn after(&self) -> &Token {
        &self.lexemes[(self.next + 1).min(self.lexemes.len() - 1)].token
    }

    fn take(&mut self) -> Lexeme {
        let lexeme = self.peek().clone();
        self.next += 1;
        lexeme
    }

    fn sign(&mut self, wanted: &[&'static str]) -> Option<&'static str> {
        let Token::Sign(sign) = self.peek().token else {
            return None;
        };
        let found = wanted.contains(&sign);
        found.then(|| {
            self.next += 1;
            sign
        })
    }

    fn word(&mut self, wanted: &[&str]) -> bool {
        let found = matches!(&self.peek().token, Token::Word(word) if wanted.contains(&&**word));
        self.next += usize::from(found);
        found
    }

    fn fault(code: &'static str, start: usize, end: usize) -> Fault {
        Fault { code, start, end }
    }

    /// Ce qui vient n'a pas sa place ici.
    fn stray(&self) -> Fault {
        let Lexeme { token, start, end } = self.peek();
        let before = self.next.checked_sub(1).map(|last| &self.lexemes[last]);
        let code = match token {
            Token::End => {
                // La requête s'arrête trop tôt : c'est son dernier mot qu'il faut montrer.
                let (start, end) = before.map_or((0, 0), |last| (last.start, last.end));
                return Self::fault("incomplete", start, end);
            }
            Token::Word(word) if ["et", "ou"].contains(&&**word) => "english",
            // « 1,5 », qui s'écrit « 1.5 ».
            Token::Sign(",")
                if matches!(self.after(), Token::Number(_))
                    && before.is_some_and(|last| matches!(last.token, Token::Number(_))) =>
            {
                "comma"
            }
            _ => "unexpected",
        };
        Self::fault(code, *start, *end)
    }

    /// Lit un morceau entouré d'un autre.
    fn within<T>(&mut self, read: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.depth == DEEPEST {
            let Lexeme { start, end, .. } = self.peek();
            return Err(Self::fault("too_long", *start, *end));
        }
        self.depth += 1;
        let read = read(self);
        self.depth -= 1;
        read
    }

    fn whole(&mut self) -> Parsed<Expr> {
        let part = self.any()?;
        if self.peek().token != Token::End {
            return Err(self.stray());
        }
        self.condition(part)
    }

    /// Un morceau qui doit répondre oui ou non.
    fn condition(&mut self, part: Part) -> Parsed<Expr> {
        let fault = Self::fault("condition", part.start, part.end);
        match &part.expr {
            Expr::Literal(Value::Text(_)) | Expr::Join(_) => return Err(fault),
            Expr::Column(column) => self.bare.push(Bare {
                column: *column,
                error: fault.tell(self.text),
            }),
            _ => {}
        }
        Ok(part.expr)
    }

    /// Conditions reliées par un même mot.
    fn chain(
        &mut self,
        word: &str,
        read: fn(&mut Self) -> Parsed<Part>,
        join: fn(Vec<Expr>) -> Expr,
    ) -> Parsed<Part> {
        let first = read(self)?;
        let start = first.start;
        let mut last = first;
        let mut list = Vec::new();
        while self.word(&[word]) {
            list.push(self.condition(last)?);
            last = read(self)?;
        }
        if list.is_empty() {
            return Ok(last);
        }
        let end = last.end;
        list.push(self.condition(last)?);
        Ok(Part {
            expr: join(list),
            start,
            end,
            guess: false,
        })
    }

    fn any(&mut self) -> Parsed<Part> {
        self.chain("or", Self::all, Expr::Any)
    }

    fn all(&mut self) -> Parsed<Part> {
        self.chain("and", Self::negation, Expr::All)
    }

    fn negation(&mut self) -> Parsed<Part> {
        let start = self.peek().start;
        if !self.word(&["not"]) {
            return self.comparison();
        }
        let part = self.within(Self::negation)?;
        let end = part.end;
        let expr = Expr::Not(Box::new(self.condition(part)?));
        Ok(Part {
            expr,
            start,
            end,
            guess: false,
        })
    }

    fn comparison(&mut self) -> Parsed<Part> {
        let left = self.sum()?;
        let start = left.start;
        let signs = ["=", "<>", "<", "<=", ">", ">="];
        let sign = self.sign(&signs);
        let answer = |expr: Expr, end: usize| Part {
            expr,
            start,
            end,
            guess: false,
        };
        if let Some(sign) = sign {
            let right = self.sum()?;
            Self::grounded(&left, [&right])?;
            let compare = match sign {
                "=" => Compare::Equal,
                "<>" => Compare::Different,
                "<" => Compare::Less,
                "<=" => Compare::LessOrEqual,
                ">" => Compare::Greater,
                _ => Compare::GreaterOrEqual,
            };
            let end = right.end;
            let expr = Expr::Compare(compare, Box::new([left.expr, right.expr]));
            return Ok(answer(expr, end));
        }
        if self.word(&["is"]) {
            let not = self.word(&["not"]);
            let right = self.sum()?;
            Self::grounded(&left, [&right])?;
            let end = right.end;
            let expr = Expr::Same(Box::new([left.expr, right.expr]));
            return Ok(answer(negated(expr, not), end));
        }
        let not = matches!(self.after(), Token::Word(word) if ["in", "like", "ilike", "between"].contains(&&**word))
            && self.word(&["not"]);
        let (expr, end) = if self.word(&["in"]) {
            let (list, end) = self.list(&left)?;
            (Expr::In(Box::new(left.expr), list), end)
        } else if self.word(&["like", "ilike"]) {
            let right = self.sum()?;
            Self::grounded(&left, [&right])?;
            let expr = match right.expr {
                Expr::Literal(Value::Text(model)) => {
                    Expr::Matches(Box::new(left.expr), pieces(&model))
                }
                right => Expr::Like(Box::new([left.expr, right])),
            };
            (expr, right.end)
        } else if self.word(&["between"]) {
            let least = self.sum()?;
            if !self.word(&["and"]) {
                return Err(self.stray());
            }
            let most = self.sum()?;
            Self::grounded(&left, [&least, &most])?;
            let expr = Expr::Between(Box::new([left.expr, least.expr, most.expr]));
            (expr, most.end)
        } else {
            return Ok(left);
        };
        Ok(answer(negated(expr, not), end))
    }

    /// Valeurs entre parenthèses, séparées par des virgules.
    fn list(&mut self, left: &Part) -> Parsed<(Vec<Expr>, usize)> {
        let open = self.peek().clone();
        if self.sign(&["("]).is_none() {
            let before = &self.lexemes[self.next - 1];
            return Err(Self::fault("list", before.start, before.end));
        }
        let mut list = Vec::new();
        loop {
            let item = self.sum()?;
            Self::grounded(left, [&item])?;
            list.push(item.expr);
            let end = self.peek().end;
            match self.sign(&[",", ")"]) {
                Some(")") => return Ok((list, end)),
                Some(_) => {}
                None => return Err(self.unclosed(&open)),
            }
        }
    }

    /// Une parenthèse qui devrait se fermer ici.
    fn unclosed(&self, open: &Lexeme) -> Fault {
        if self.peek().token == Token::End {
            Self::fault("unclosed_group", open.start, open.end)
        } else {
            self.stray()
        }
    }

    /// Une comparaison doit porter sur une colonne si un nom entre guillemets n'en est pas une :
    /// `"surfce" > 500` ne garderait jamais rien, sans dire pourquoi.
    fn grounded<const N: usize>(left: &Part, others: [&Part; N]) -> Parsed<()> {
        let mut parts = std::iter::once(left).chain(others);
        if parts
            .clone()
            .any(|part| part.expr.reads() != Reads::Nothing)
        {
            return Ok(());
        }
        match parts.find(|part| part.guess) {
            Some(part) => Err(Self::fault("unknown_column", part.start, part.end)),
            None => Ok(()),
        }
    }

    /// Calculs du même rang, de gauche à droite.
    fn calculation(
        &mut self,
        signs: &[&'static str],
        read: fn(&mut Self) -> Parsed<Part>,
    ) -> Parsed<Part> {
        let mut left = read(self)?;
        while let Some(sign) = self.sign(signs) {
            self.sums += 1;
            if self.sums > LONGEST {
                return Err(Self::fault("too_long", left.end, self.peek().start));
            }
            let right = read(self)?;
            let math = match sign {
                "+" => Math::Add,
                "-" => Math::Subtract,
                "*" => Math::Multiply,
                "/" => Math::Divide,
                "//" => Math::Whole,
                "%" => Math::Remainder,
                _ => Math::Power,
            };
            let both = Box::new([left.expr, right.expr]);
            left = Part {
                expr: if sign == "||" {
                    Expr::Join(both)
                } else {
                    Expr::Math(math, both)
                },
                start: left.start,
                end: right.end,
                guess: false,
            };
        }
        Ok(left)
    }

    fn sum(&mut self) -> Parsed<Part> {
        self.calculation(&["+", "-"], Self::product)
    }

    fn product(&mut self) -> Parsed<Part> {
        self.calculation(&["*", "/", "//", "%"], Self::power)
    }

    fn power(&mut self) -> Parsed<Part> {
        self.calculation(&["^"], Self::join)
    }

    fn join(&mut self) -> Parsed<Part> {
        self.calculation(&["||"], Self::single)
    }

    /// Valeur, colonne ou parenthèses.
    fn single(&mut self) -> Parsed<Part> {
        let Lexeme { token, start, end } = self.peek().clone();
        let part = |expr, end| Part {
            expr,
            start,
            end,
            guess: false,
        };
        let literal = |value| Ok(part(Expr::Literal(value), end));
        match token {
            Token::Number(number) => {
                self.next += 1;
                literal(Value::Number(number))
            }
            Token::Text(text) => {
                self.next += 1;
                literal(Value::Text(text))
            }
            Token::Quoted(name) => {
                self.next += 1;
                Ok(match self.column(&name, start, end)? {
                    Some(column) => part(Expr::Column(column), end),
                    None => Part {
                        guess: true,
                        ..part(Expr::Literal(Value::Text(name)), end)
                    },
                })
            }
            Token::Word(word) => {
                let value = match &*word {
                    "null" => Some(Value::Empty),
                    "true" => Some(Value::Boolean(true)),
                    "false" => Some(Value::Boolean(false)),
                    "and" | "or" | "not" | "in" | "like" | "ilike" | "between" | "is" => {
                        return Err(self.stray());
                    }
                    _ => None,
                };
                if let Some(value) = value {
                    self.next += 1;
                    return literal(value);
                }
                if word == "case" || *self.after() == Token::Sign("(") {
                    return Err(Self::fault("unknown_function", start, end));
                }
                let name = &self.text[start..end];
                let Some(column) = self.column(name, start, end)? else {
                    return Err(Self::fault("unknown_column", start, end));
                };
                self.next += 1;
                Ok(part(Expr::Column(column), end))
            }
            Token::Sign("(") => {
                let open = self.take();
                let inside = self.within(Self::any)?;
                let end = self.peek().end;
                if self.sign(&[")"]).is_none() {
                    return Err(self.unclosed(&open));
                }
                Ok(Part {
                    guess: inside.guess,
                    ..part(inside.expr, end)
                })
            }
            Token::Sign(sign @ ("-" | "+")) => {
                self.next += 1;
                let inside = self.within(Self::single)?;
                let end = inside.end;
                Ok(part(
                    if sign == "-" {
                        Expr::Opposite(Box::new(inside.expr))
                    } else {
                        inside.expr
                    },
                    end,
                ))
            }
            Token::Sign(_) | Token::End => Err(self.stray()),
        }
    }

    /// Colonne qui porte ce nom, sans tenir compte des majuscules si aucune ne le porte exactement.
    fn column(&mut self, name: &str, start: usize, end: usize) -> Parsed<Option<usize>> {
        let known = self.known.iter().map(|column| &column.name);
        let found = if known.clone().any(|known| known == name) {
            name
        } else {
            let name = name.to_lowercase();
            let mut close = known.filter(|known| known.to_lowercase() == name);
            let Some(found) = close.next() else {
                return Ok(None);
            };
            if close.next().is_some() {
                return Err(Self::fault("ambiguous", start, end));
            }
            found
        };
        let rank = self.columns.iter().position(|column| column == found);
        Ok(Some(rank.unwrap_or_else(|| {
            self.columns.push(found.to_owned());
            self.columns.len() - 1
        })))
    }
}

fn negated(expr: Expr, not: bool) -> Expr {
    if not { Expr::Not(Box::new(expr)) } else { expr }
}

/// Lettres d'un texte, sans leurs majuscules. Les accents restent.
fn lower(text: &str) -> impl Iterator<Item = char> + Clone {
    text.chars().flat_map(char::to_lowercase)
}

/// Découpe le modèle d'un `like`. `\%` et `\_` sont de vrais caractères.
fn pieces(model: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut letters = lower(model).peekable();
    while let Some(letter) = letters.next() {
        pieces.push(match letter {
            '%' => Piece::Any,
            '_' => Piece::One,
            '\\' => Piece::Letter(letters.next_if(|c| "%_\\".contains(*c)).unwrap_or('\\')),
            letter => Piece::Letter(letter),
        });
    }
    pieces
}

/// Le texte entier suit le modèle.
fn fits(text: &str, model: &[Piece]) -> bool {
    let mut rest = lower(text);
    let mut piece = 0;
    // Ce qui suit le dernier `%` rencontré, et jusqu'où il s'étend pour l'instant.
    let mut any = None;
    loop {
        if model.get(piece) == Some(&Piece::Any) {
            piece += 1;
            if piece == model.len() {
                return true;
            }
            any = Some((piece, rest.clone()));
            continue;
        }
        let Some(letter) = rest.next() else {
            return piece == model.len();
        };
        match model.get(piece) {
            Some(Piece::One) => piece += 1,
            Some(Piece::Letter(wanted)) if *wanted == letter => piece += 1,
            _ => {
                let Some((after, reach)) = &mut any else {
                    return false;
                };
                reach.next();
                (piece, rest) = (*after, reach.clone());
            }
        }
    }
}

/// Colonnes dont dépend un morceau de requête.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reads {
    Nothing,
    One(usize),
    Several,
}

impl Reads {
    fn with(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nothing, reads) | (reads, Self::Nothing) => reads,
            (Self::One(a), Self::One(b)) if a == b => self,
            _ => Self::Several,
        }
    }
}

/// Ce que vaut un morceau de requête pour une entité.
#[derive(Debug, Clone)]
enum Cell<'a> {
    Empty,
    Boolean(bool),
    Number(f64),
    Text(Cow<'a, str>),
    /// Contenu sans écriture lisible : il ne se compare à rien.
    Binary,
}

impl<'a> Cell<'a> {
    fn of(value: &'a Value) -> Self {
        match value {
            Value::Empty => Self::Empty,
            Value::Boolean(value) => Self::Boolean(*value),
            Value::Number(value) => Self::Number(*value),
            Value::Text(text) => Self::Text(Cow::Borrowed(text)),
            Value::Binary { .. } => Self::Binary,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Self::Boolean(value) => Some(f64::from(u8::from(*value))),
            Self::Number(value) => Some(*value),
            Self::Text(text) => parsed(text),
            Self::Empty | Self::Binary => None,
        }
    }

    fn text(self) -> Option<Cow<'a, str>> {
        match self {
            Self::Boolean(value) => Some(Cow::Borrowed(if value { "true" } else { "false" })),
            Self::Number(value) => Some(Cow::Owned(value.to_string())),
            Self::Text(text) => Some(text),
            Self::Empty | Self::Binary => None,
        }
    }

    fn answer(&self) -> Option<bool> {
        self.number().map(|number| number != 0.0)
    }

    /// Deux textes se comparent comme des textes ; dès que l'un des deux n'en est pas un, comme des
    /// nombres si c'est possible.
    fn equals(self, other: Self) -> Option<bool> {
        let same = |a: &str, b: &str| lower(a).eq(lower(b));
        match (&self, &other) {
            // Une case vide et un texte vide ne se distinguent pas dans Gisèle.
            (Self::Empty, Self::Text(text)) | (Self::Text(text), Self::Empty)
                if text.is_empty() =>
            {
                Some(true)
            }
            (Self::Text(a), Self::Text(b)) => Some(same(a, b)),
            _ => match (self.number(), other.number()) {
                (Some(a), Some(b)) => Some((a - b).abs() <= 4.0 * f64::EPSILON),
                _ => Some(same(&self.text()?, &other.text()?)),
            },
        }
    }

    fn order(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => Some(lower(a).cmp(lower(b))),
            _ => self.number()?.partial_cmp(&other.number()?),
        }
    }
}

/// Où lire la valeur d'une colonne.
#[derive(Clone, Copy)]
enum Place<'a> {
    Feature(&'a [&'a ColumnValues], usize),
    /// Celle-ci, pour la seule colonne dont dépend le morceau calculé.
    Value(&'a Value),
}

impl Expr {
    fn reads(&self) -> Reads {
        let all = |list: &[Self]| {
            let reads = list.iter().map(Self::reads);
            reads.fold(Reads::Nothing, Reads::with)
        };
        match self {
            Self::Literal(_) => Reads::Nothing,
            Self::Column(rank) | Self::Known(rank, _) => Reads::One(*rank),
            Self::Opposite(expr) | Self::Matches(expr, _) | Self::Not(expr) => expr.reads(),
            Self::Math(_, both)
            | Self::Compare(_, both)
            | Self::Join(both)
            | Self::Same(both)
            | Self::Like(both) => all(&both[..]),
            Self::Between(parts) => all(&parts[..]),
            Self::In(expr, list) => expr.reads().with(all(list)),
            Self::All(list) | Self::Any(list) => all(list),
        }
    }

    /// La même condition, où ce qui ne dépend que d'une colonne est calculé une fois par valeur
    /// différente, et non par entité.
    fn settled(self, columns: &[&ColumnValues]) -> Self {
        let each = |list: Vec<Self>| {
            let list = list.into_iter();
            list.map(|expr| expr.settled(columns)).collect()
        };
        match (self.reads(), self) {
            (_, Self::Not(expr)) => Self::Not(Box::new(expr.settled(columns))),
            (_, Self::All(list)) => Self::All(each(list)),
            (_, Self::Any(list)) => Self::Any(each(list)),
            (Reads::One(rank), expr) => {
                let values = columns[rank].distinct().iter();
                let answers = values.map(|value| expr.answer(Place::Value(value)));
                Self::Known(rank, answers.collect())
            }
            (_, expr) => expr,
        }
    }

    fn cell<'a>(&'a self, place: Place<'a>) -> Cell<'a> {
        let number = |number: Option<f64>| {
            let number = number.filter(|number| number.is_finite());
            number.map_or(Cell::Empty, Cell::Number)
        };
        match self {
            Self::Literal(value) => Cell::of(value),
            Self::Column(rank) => Cell::of(match place {
                Place::Feature(columns, feature) => columns[*rank].value(feature),
                Place::Value(value) => value,
            }),
            Self::Opposite(expr) => number(expr.cell(place).number().map(|number| -number)),
            Self::Math(math, both) => {
                let [a, b] = both.each_ref().map(|expr| expr.cell(place).number());
                // Diviser par zéro ne donne rien, comme dans QGIS.
                number(a.zip(b).map(|(a, b)| match math {
                    Math::Add => a + b,
                    Math::Subtract => a - b,
                    Math::Multiply => a * b,
                    Math::Divide => a / b,
                    Math::Whole => (a / b).floor(),
                    Math::Remainder => a % b,
                    Math::Power => a.powf(b),
                }))
            }
            Self::Join(both) => {
                let [a, b] = both.each_ref().map(|expr| expr.cell(place).text());
                a.zip(b).map_or(Cell::Empty, |(a, b)| {
                    Cell::Text(Cow::Owned(a.into_owned() + &b))
                })
            }
            condition => condition.answer(place).map_or(Cell::Empty, Cell::Boolean),
        }
    }

    fn answer(&self, place: Place) -> Option<bool> {
        let pair = |both: &'_ [Self; 2]| -> Option<bool> {
            let [a, b] = both.each_ref().map(|expr| expr.cell(place));
            a.equals(b)
        };
        // La réponse qui l'emporte sur les autres : un non pour `and`, un oui pour `or`.
        let decide = |list: &mut dyn Iterator<Item = Option<bool>>, wins: bool| {
            let mut answer = Some(!wins);
            for next in list {
                if next == Some(wins) {
                    return next;
                }
                answer = answer.and(next);
            }
            answer
        };
        match self {
            Self::Known(rank, answers) => match place {
                Place::Feature(columns, feature) => answers[columns[*rank].code(feature)],
                Place::Value(_) => None,
            },
            Self::Not(expr) => expr.answer(place).map(|answer| !answer),
            Self::All(list) => decide(&mut list.iter().map(|expr| expr.answer(place)), false),
            Self::Any(list) => decide(&mut list.iter().map(|expr| expr.answer(place)), true),
            Self::Compare(Compare::Equal, both) => pair(both),
            Self::Compare(Compare::Different, both) => pair(both).map(|same| !same),
            Self::Compare(compare, both) => {
                let [a, b] = both.each_ref().map(|expr| expr.cell(place));
                a.order(&b).map(|order| match compare {
                    Compare::Less => order.is_lt(),
                    Compare::LessOrEqual => order.is_le(),
                    Compare::Greater => order.is_gt(),
                    _ => order.is_ge(),
                })
            }
            Self::Same(both) => {
                let [a, b] = both.each_ref().map(|expr| expr.cell(place));
                Some(match (&a, &b) {
                    (Cell::Empty, Cell::Empty) => true,
                    _ => a.equals(b) == Some(true),
                })
            }
            Self::Between(parts) => {
                let [value, least, most] = parts.each_ref().map(|expr| expr.cell(place));
                let bounds = [
                    value.order(&least).map(Ordering::is_ge),
                    value.order(&most).map(Ordering::is_le),
                ];
                decide(&mut bounds.into_iter(), false)
            }
            Self::In(expr, list) => {
                let value = expr.cell(place);
                let same = |item: &Self| value.clone().equals(item.cell(place));
                decide(&mut list.iter().map(same), true)
            }
            Self::Like(both) => {
                let [text, model] = both.each_ref().map(|expr| expr.cell(place).text());
                Some(fits(&text?, &pieces(&model?)))
            }
            Self::Matches(expr, model) => Some(fits(&expr.cell(place).text()?, model)),
            value => value.cell(place).answer(),
        }
    }
}

/// Requête prête à être calculée.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    expr: Expr,
    columns: Vec<String>,
    bare: Vec<Bare>,
}

impl Query {
    /// `known` : colonnes de la couche.
    pub fn read(text: &str, known: &[Column]) -> Result<Self, QueryError> {
        let read = || {
            let mut parser = Parser {
                text,
                lexemes: split(text)?,
                next: 0,
                known,
                columns: Vec::new(),
                bare: Vec::new(),
                depth: 0,
                sums: 0,
            };
            let expr = parser.whole()?;
            Ok(Self {
                expr,
                columns: parser.columns,
                bare: parser.bare,
            })
        };
        read().map_err(|fault: Fault| fault.tell(text))
    }

    /// Noms des colonnes dont elle dépend.
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// Colonne employée seule, sans comparaison : elle ne répond que si elle contient des oui et des
    /// non, ou des nombres. `None` : il n'y en a pas de douteuse.
    pub fn doubt(&self, column: impl Fn(&str) -> Option<bool>) -> Option<&QueryError> {
        let mut bare = self.bare.iter();
        let doubtful = |bare: &&Bare| column(&self.columns[bare.column]) == Some(false);
        bare.find(doubtful).map(|bare| &bare.error)
    }

    /// Ne laisse que les entités qui répondent oui. `columns` : dans l'ordre de [`Self::columns`].
    pub fn sift(&self, columns: &[&ColumnValues], kept: &mut Vec<u32>) {
        let expr = self.expr.clone().settled(columns);
        kept.retain(|feature| {
            expr.answer(Place::Feature(columns, *feature as usize)) == Some(true)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::tests::{column, text};

    /// Six lieux : nom, code, surface, population, chef-lieu et une colonne à espaces.
    fn places() -> Vec<(Column, ColumnValues)> {
        let number = Value::Number;
        let columns: [(&str, bool, [Value; 6]); 6] = [
            (
                "Nom",
                false,
                [
                    text("Bourges"),
                    text("Épernay"),
                    text("L'Isle"),
                    Value::Empty,
                    text("BOURG"),
                    text("50% nord_est"),
                ],
            ),
            (
                "code",
                false,
                ["18033", "01004", "1004", "2A004", "", "9"].map(text),
            ),
            (
                "surface",
                true,
                [
                    number(68.5),
                    number(22.0),
                    number(0.0),
                    text("."),
                    Value::Empty,
                    number(10.0),
                ],
            ),
            (
                "population",
                true,
                [66000.0, 22000.0, 300.0, 40.0, 500.0, 1000.0].map(number),
            ),
            (
                "chef-lieu",
                false,
                [true, false, false, false, true, true].map(Value::Boolean),
            ),
            (
                "Vu le",
                false,
                [
                    "2013-06-03",
                    "2014-02-13",
                    "2023-07-18",
                    "",
                    "2013-06-03",
                    "2020-01-01",
                ]
                .map(text),
            ),
        ];
        columns
            .into_iter()
            .map(|(name, numeric, values)| {
                let name = name.to_owned();
                (Column { name, numeric }, column(numeric, &values))
            })
            .collect()
    }

    fn keep(query: &str) -> Result<Vec<u32>, QueryError> {
        let places = places();
        let known: Vec<_> = places.iter().map(|(column, _)| column.clone()).collect();
        let query = Query::read(query, &known)?;
        let values = query.columns().iter().map(|name| {
            let mut places = places.iter();
            &places.find(|(column, _)| column.name == *name).unwrap().1
        });
        let mut kept = (0..6).collect();
        query.sift(&values.collect::<Vec<_>>(), &mut kept);
        Ok(kept)
    }

    #[track_caller]
    fn gives(cases: &[(&str, &[u32])]) {
        for (query, expected) in cases {
            assert_eq!(keep(query).as_deref(), Ok(*expected), "{query}");
        }
    }

    #[test]
    fn queries_of_qgis_give_the_same_result() {
        gives(&[
            ("surface > 20", &[0, 1]),
            ("\"surface\" >= 22 AND \"Nom\" = 'Bourges'", &[0]),
            (
                "\"Nom\" IN ('Bourges', 'BOURG') OR population<50",
                &[0, 3, 4],
            ),
            ("NOT surface > 20", &[2, 5]),
            // « . » reste une valeur, différente de 10.
            ("surface <> 10 and surface != 0", &[0, 1, 3]),
            ("surface between 10 and 22", &[1, 5]),
            ("surface not between 10 and 22", &[0, 2]),
            ("surface between 100 and null", &[]),
            ("surface not between 100 and null", &[0, 1, 2, 5]),
            ("Nom is null", &[3]),
            ("\"Nom\" IS NOT NULL and code is not null", &[0, 1, 2, 5]),
            ("Nom like 'Bourg%'", &[0, 4]),
            ("Nom not like '%r%'", &[2]),
            ("Nom ilike '_ourg'", &[4]),
            ("Nom not in ('Bourges')", &[1, 2, 4, 5]),
            ("\"Nom\" = 'L''Isle' or \"Nom\" = 'L\\'Isle'", &[2]),
            ("\"Vu le\" >= '2014-01-01'", &[1, 2, 5]),
            ("\"chef-lieu\" = true", &[0, 4, 5]),
            ("\"chef-lieu\"", &[0, 4, 5]),
            ("not \"chef-lieu\" and true", &[1, 2, 3]),
            ("Nom || code = 'Bourges18033'", &[0]),
        ]);
    }

    #[test]
    fn calculations_follow_the_usual_order() {
        gives(&[
            // Diviser par zéro, par « . » ou par une case vide ne donne rien.
            ("population / surface > 100", &[0, 1]),
            ("population / surface <= 100", &[5]),
            ("population = 2 + 3 * 100 - 2", &[2]),
            ("population = (2 + 3) * 100", &[4]),
            ("population % 1000 = 500", &[4]),
            ("population // 7 = 42", &[2]),
            ("population = 10 ^ 3", &[5]),
            ("-population < -20000", &[0, 1]),
            (
                "population = 1e3 or population = 40.0 or population = .5",
                &[3, 5],
            ),
            ("0.1 + 0.2 = 0.3 and surface = 0", &[2]),
        ]);
    }

    /// Les choix de Diego : majuscules ignorées, accents gardés, guillemets souples.
    #[test]
    fn writing_a_query_is_forgiving() {
        gives(&[
            ("NOM = 'bourges'", &[0]),
            ("nom = \"Bourges\"", &[0]),
            ("'Bourges' = \"nom\"", &[0]),
            ("nom = “Bourges” or nom = « Bourg »", &[0, 4]),
            ("nom = ‘Bourges’", &[0]),
            ("nom = 'epernay'", &[]),
            ("nom = 'ÉPERNAY'", &[1]),
            ("nom like 'épernay'", &[1]),
            ("surface ≥ 22 and nom ≠ 'x'", &[0, 1]),
            ("surface == 22", &[1]),
            ("surface\n>\u{a0}20", &[0, 1]),
            // Un texte vide est une case vide.
            ("nom = ''", &[3]),
            ("nom <> ''", &[0, 1, 2, 4, 5]),
            ("code in ('', '9')", &[4, 5]),
        ]);
    }

    #[test]
    fn a_number_without_quotes_is_compared_as_a_number() {
        gives(&[
            ("code = 01004", &[1, 2]),
            ("code = '01004'", &[1]),
            ("code <> 1004", &[0, 3, 5]),
            // « 2A004 » n'est pas un nombre.
            ("code > 9", &[0, 1, 2]),
            ("code > '9'", &[]),
            ("surface = '22'", &[1]),
            ("surface = '.'", &[3]),
            ("code like '%004'", &[1, 2, 3]),
            ("population like '%000'", &[0, 1, 5]),
        ]);
        let long = [text("9223372036854775807"), text("9223372036854775806")];
        let long = column(true, &long);
        let known = [Column {
            name: "id".into(),
            numeric: true,
        }];
        let query = Query::read("id = 9223372036854775807", &known).unwrap();
        let mut kept = vec![0, 1];
        query.sift(&[&long], &mut kept);
        assert_eq!(kept, [0]);
    }

    #[test]
    fn models_find_texts() {
        let like = |text: &str, model: &str| fits(text, &pieces(model));
        for (text, model) in [
            ("Bourges", "bourges"),
            ("Bourges", "%"),
            ("", "%"),
            ("Bourges", "%ourg%"),
            ("Saint-Martin-d'Auxigny", "saint%d'%y"),
            ("aXbXc", "%x_"),
            ("50% nord_est", "50\\%%\\_est"),
            ("C:\\a", "c:\\\\a"),
            ("aab", "%ab"),
        ] {
            assert!(like(text, model), "{text} {model}");
        }
        for (text, model) in [
            ("Bourges", "ourges"),
            ("Bourges", "bourge"),
            ("", "_"),
            ("501", "50\\%"),
            ("ab", "%abc"),
        ] {
            assert!(!like(text, model), "{text} {model}");
        }
    }

    #[test]
    fn conditions_with_an_empty_cell_do_not_answer() {
        gives(&[
            ("surface > 5 or population > 30", &[0, 1, 2, 3, 4, 5]),
            ("surface > 5 and population > 30", &[0, 1, 5]),
            ("not (surface > 5 and population > 30)", &[2]),
            ("surface = null", &[]),
            ("surface in (22, null)", &[1]),
            ("surface not in (22, null)", &[]),
            // Un morceau qui dépend de deux colonnes, un autre d'aucune.
            ("population > surface * 1000 and 1 = 1", &[2]),
            ("(surface is null) = true", &[4]),
        ]);
    }

    #[test]
    fn mistakes_are_explained_where_they_are() {
        for (query, code, word) in [
            ("", "incomplete", ""),
            ("surface >", "incomplete", ">"),
            ("surface > 5 and", "incomplete", "and"),
            ("surfce > 5", "unknown_column", "surfce"),
            ("\"surfce\" > 5", "unknown_column", "\"surfce\""),
            ("\"surfce\" in (5, 6)", "unknown_column", "\"surfce\""),
            ("nom = Bourges", "unknown_column", "Bourges"),
            ("code = 2A004", "unknown_column", "2A004"),
            ("nom = 'Bourges", "unclosed_text", "'Bourges"),
            ("(surface > 5", "unclosed_group", "("),
            ("nom in ('Bourges'", "unclosed_group", "("),
            ("nom in 'Bourges'", "list", "in"),
            ("surface > 5 et nom = 'x'", "english", "et"),
            ("surface > 5 OU nom = 'x'", "english", "OU"),
            ("surface > 1,5", "comma", ","),
            ("surface > 5)", "unexpected", ")"),
            ("surface > 5 6", "unexpected", "6"),
            ("5 < surface < 9", "unexpected", "<"),
            ("surface > > 5", "unexpected", ">"),
            ("surface ; 5", "unexpected", ";"),
            ("nom = 'Bourges' or 'Bourg'", "condition", "'Bourg'"),
            ("not 'Bourg'", "condition", "'Bourg'"),
            ("$area > 5", "unknown_function", "$area"),
            ("left(code, 2) = '18'", "unknown_function", "left"),
            ("case when surface > 5", "unknown_function", "case"),
            ("nom ~ 'B.*'", "unknown_function", "~"),
        ] {
            let error = keep(query).unwrap_err();
            assert_eq!((error.code, &*error.word), (code, word), "{query}");
            let written: Vec<u16> = query.encode_utf16().collect();
            let word = String::from_utf16(&written[error.start..error.end]).unwrap();
            assert_eq!(word, error.word, "{query}");
        }
        // Une place comptée comme en JavaScript, même après un émoji.
        let error = keep("nom = '🌾' et").unwrap_err();
        assert_eq!((error.start, error.end), (11, 13));
    }

    #[test]
    fn columns_are_found_whatever_their_case() {
        let known = ["Nom", "nom", "Insee"].map(|name| Column {
            name: name.into(),
            numeric: false,
        });
        let columns = |query| Query::read(query, &known).map(|query| query.columns);
        assert_eq!(
            columns("nom = Nom or insee = '1'").unwrap(),
            ["nom", "Nom", "Insee"]
        );
        assert_eq!(columns("NOM = 'x'").unwrap_err().code, "ambiguous");
    }

    #[test]
    fn a_column_alone_must_be_able_to_answer() {
        let known = [Column {
            name: "nom".into(),
            numeric: false,
        }];
        let query = Query::read("nom = 'x' or nom", &known).unwrap();
        assert_eq!(query.doubt(|_| Some(true)), None);
        let error = query.doubt(|_| Some(false)).unwrap();
        assert_eq!((error.code, error.start), ("condition", 13));
        let query = Query::read("nom = 'x'", &known).unwrap();
        assert_eq!(query.doubt(|_| Some(false)), None);
    }

    /// Un projet reçu de quelqu'un peut contenir n'importe quoi.
    #[test]
    fn endless_queries_are_refused() {
        for (start, end) in [("(", ""), ("not ", ""), ("-", ""), ("1+", "1"), ("1^", "1")] {
            let query = format!("{}{end}", start.repeat(50_000));
            assert_eq!(keep(&query).unwrap_err().code, "too_long", "{start}");
        }
        // Chaque niveau ne se calcule qu'une fois.
        let nested = |count| {
            let (start, end) = ("(".repeat(count), " between 0 and 1)".repeat(count));
            keep(&format!("{start}population{end}"))
        };
        assert_eq!(nested(1), Ok(vec![]));
        assert_eq!(nested(60), Ok(vec![0, 1, 2, 3, 4, 5]));
        // Une longue liste, elle, reste permise.
        let query = vec!["population = 40"; 20_000].join(" or ");
        assert_eq!(keep(&query), Ok(vec![3]));
        let query = format!("population in ({} 40)", "1, ".repeat(20_000));
        assert_eq!(keep(&query), Ok(vec![3]));
    }
}
