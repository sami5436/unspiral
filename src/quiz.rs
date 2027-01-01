//! Random declarations, and multiple choice questions made from them.

use crate::ctype::*;
use crate::english::to_english;
use crate::parse::parse_c;

/// xorshift64*. Good enough for a quiz, and repeatable in tests.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize) % n
    }
}

pub struct Question {
    pub decl: Decl,
    pub choices: Vec<String>,
    pub answer: usize,
}

/// Builds a valid declaration of `x` with `layers` layers.
///
/// `param_depth` is how far functions may nest inside parameter lists. At 0 they take nothing.
pub fn random_decl(rng: &mut Rng, layers: usize, param_depth: usize) -> Decl {
    loop {
        let decl = random_unchecked(rng, layers, param_depth);
        if is_valid(&decl) {
            return decl;
        }
    }
}

/// Like [`random_decl`], but free to break the rules of C.
pub fn random_unchecked(rng: &mut Rng, layers: usize, param_depth: usize) -> Decl {
    Decl {
        storage: None,
        is_inline: false,
        name: Some("x".into()),
        ty: random_type(rng, layers, param_depth),
    }
}

fn is_valid(decl: &Decl) -> bool {
    parse_c(&decl.to_c()).is_ok()
}

fn random_type(rng: &mut Rng, layers: usize, param_depth: usize) -> Type {
    let layers = (0..layers).map(|_| random_layer(rng, param_depth)).collect();
    let prims = [Prim::Int, Prim::Char, Prim::Void, Prim::Double, Prim::ULong];
    let quals = Quals { is_const: rng.below(4) == 0, ..Quals::default() };
    Type { layers, base: Base { quals, name: BaseName::Prim(prims[rng.below(prims.len())]) } }
}

fn random_layer(rng: &mut Rng, param_depth: usize) -> Layer {
    match rng.below(4) {
        0 => Layer::Array(Some((2 + rng.below(7)).to_string())),
        1 => {
            let count = if param_depth == 0 { 0 } else { rng.below(3) };
            let params = (0..count)
                .map(|_| {
                    let layers = rng.below(3);
                    let mut ty = random_type(rng, layers, param_depth - 1);
                    if ty.layers.is_empty() && ty.base.is_void() {
                        // `(void)` already means no parameters.
                        ty.base.name = BaseName::Prim(Prim::Int);
                    }
                    Param { name: None, ty }
                })
                .collect();
            Layer::Function(Params::List { params, variadic: false })
        }
        _ => Layer::Pointer(Quals { is_const: rng.below(5) == 0, ..Quals::default() }),
    }
}

/// One right answer and three near misses. `level` sets how deep it goes.
pub fn question(rng: &mut Rng, level: usize) -> Question {
    let layers = (2 + level / 2).min(6);
    let param_depth = (level / 4).min(2);
    let decl = random_decl(rng, layers, param_depth);
    let right = to_english(&decl);
    let mut choices = vec![right.clone()];
    let mut tries = 0;
    while choices.len() < 4 {
        tries += 1;
        // Some declarations have too few valid neighbours, so fall back to strangers.
        let wrong = if tries < 100 {
            near_miss(rng, &decl, param_depth)
        } else {
            random_decl(rng, layers, param_depth)
        };
        let text = to_english(&wrong);
        if is_valid(&wrong) && !choices.contains(&text) {
            choices.push(text);
        }
    }
    for i in (1..choices.len()).rev() {
        choices.swap(i, rng.below(i + 1));
    }
    let answer = choices.iter().position(|c| *c == right).unwrap_or_default();
    Question { decl, choices, answer }
}

fn near_miss(rng: &mut Rng, decl: &Decl, param_depth: usize) -> Decl {
    let mut wrong = decl.clone();
    let layers = &mut wrong.ty.layers;
    let (i, j) = (rng.below(layers.len()), rng.below(layers.len()));
    match rng.below(4) {
        0 | 1 => layers.swap(i, j),
        2 => layers[i] = random_layer(rng, param_depth),
        _ => {
            if let Layer::Pointer(quals) = &mut layers[i] {
                std::mem::swap(&mut quals.is_const, &mut wrong.ty.base.quals.is_const);
            }
        }
    }
    wrong
}
