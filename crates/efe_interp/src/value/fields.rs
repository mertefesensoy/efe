//! Field storage shared by structs, layers and enums. The common cases
//! fit two complete values beside the declaration and carried type.
use super::Value;
use std::ops::{Deref, DerefMut};

#[derive(Debug, Default, Clone, PartialEq)]
pub enum Fields {
    #[default]
    Empty,
    One([Value; 1]),
    Two([Value; 2]),
    Many(Vec<Value>),
}

impl Fields {
    pub fn slots(count: usize) -> Self {
        match count {
            0 => Self::Empty,
            1 => Self::One([Value::Unit]),
            2 => Self::Two([Value::Unit, Value::Unit]),
            _ => Self::Many(vec![Value::Unit; count]),
        }
    }

    // Drop the head before the tail. A cons chain then needs constant
    // work space as well as constant call stack.
    pub fn drain_into(&mut self, work: &mut Vec<Value>) {
        match std::mem::take(self) {
            Self::Empty => {}
            Self::One([v]) => work.push(v),
            Self::Two([a, b]) => {
                work.push(b);
                work.push(a);
            }
            Self::Many(mut xs) => work.append(&mut xs),
        }
    }

    pub fn into_vec(self) -> Vec<Value> {
        match self {
            Self::Empty => Vec::new(),
            Self::One(v) => Vec::from(v),
            Self::Two(v) => Vec::from(v),
            Self::Many(v) => v,
        }
    }
}

impl From<Vec<Value>> for Fields {
    fn from(mut v: Vec<Value>) -> Self {
        match v.len() {
            0 => Self::Empty,
            1 => Self::One([v.pop().unwrap()]),
            2 => {
                let b = v.pop().unwrap();
                Self::Two([v.pop().unwrap(), b])
            }
            _ => Self::Many(v),
        }
    }
}

impl Deref for Fields {
    type Target = [Value];
    fn deref(&self) -> &[Value] {
        match self {
            Self::Empty => &[],
            Self::One(v) => v,
            Self::Two(v) => v,
            Self::Many(v) => v,
        }
    }
}

impl DerefMut for Fields {
    fn deref_mut(&mut self) -> &mut [Value] {
        match self {
            Self::Empty => &mut [],
            Self::One(v) => v,
            Self::Two(v) => v,
            Self::Many(v) => v,
        }
    }
}
