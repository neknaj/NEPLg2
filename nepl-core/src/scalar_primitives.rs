#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I32ArithmeticPrimitive {
    Add,
    Sub,
    Mul,
}

impl I32ArithmeticPrimitive {
    pub(crate) fn from_llvm_opcode(opcode: &str) -> Option<Self> {
        match opcode {
            "add" => Some(Self::Add),
            "sub" => Some(Self::Sub),
            "mul" => Some(Self::Mul),
            _ => None,
        }
    }

    pub(crate) const fn base_name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Mul => "mul",
        }
    }

    pub(crate) fn from_codegen_intrinsic_name(name: &str) -> Option<Self> {
        match name {
            "add" => Some(Self::Add),
            _ => None,
        }
    }

    pub(crate) const fn codegen_intrinsic_name(self) -> Option<&'static str> {
        match self {
            Self::Add => Some("add"),
            Self::Sub | Self::Mul => None,
        }
    }

    pub(crate) const fn codegen_argument_count(self) -> Option<usize> {
        match self {
            Self::Add => Some(2),
            Self::Sub | Self::Mul => None,
        }
    }

    pub(crate) fn wrapping_i32(self, left: i32, right: i32) -> i32 {
        match self {
            Self::Add => left.wrapping_add(right),
            Self::Sub => left.wrapping_sub(right),
            Self::Mul => left.wrapping_mul(right),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I32ComparisonPrimitive {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl I32ComparisonPrimitive {
    pub(crate) fn from_llvm_predicate(opcode: &str) -> Option<Self> {
        match opcode {
            "eq" => Some(Self::Eq),
            "ne" => Some(Self::Ne),
            "slt" => Some(Self::Lt),
            "sle" => Some(Self::Le),
            "sgt" => Some(Self::Gt),
            "sge" => Some(Self::Ge),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanPrimitive {
    And,
    Or,
}

impl BooleanPrimitive {
    pub(crate) fn from_llvm_opcode(opcode: &str) -> Option<Self> {
        match opcode {
            "and" => Some(Self::And),
            "or" => Some(Self::Or),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BooleanPrimitive, I32ArithmeticPrimitive, I32ComparisonPrimitive};

    #[test]
    fn i32_arithmetic_llvm_opcodes_round_trip() {
        for (name, primitive) in [
            ("add", I32ArithmeticPrimitive::Add),
            ("sub", I32ArithmeticPrimitive::Sub),
            ("mul", I32ArithmeticPrimitive::Mul),
        ] {
            assert_eq!(
                I32ArithmeticPrimitive::from_llvm_opcode(name),
                Some(primitive)
            );
            assert_eq!(primitive.base_name(), name);
        }
        assert_eq!(I32ArithmeticPrimitive::from_llvm_opcode("div"), None);
    }

    #[test]
    fn backend_i32_arithmetic_intrinsics_are_explicit_subset() {
        assert_eq!(
            I32ArithmeticPrimitive::from_codegen_intrinsic_name("add"),
            Some(I32ArithmeticPrimitive::Add)
        );
        assert_eq!(
            I32ArithmeticPrimitive::Add.codegen_intrinsic_name(),
            Some("add")
        );
        assert_eq!(
            I32ArithmeticPrimitive::Add.codegen_argument_count(),
            Some(2)
        );
        assert_eq!(
            I32ArithmeticPrimitive::from_codegen_intrinsic_name("sub"),
            None
        );
        assert_eq!(I32ArithmeticPrimitive::Sub.codegen_intrinsic_name(), None);
        assert_eq!(I32ArithmeticPrimitive::Mul.codegen_argument_count(), None);
    }

    #[test]
    fn i32_comparison_llvm_predicates_are_signed() {
        for (name, primitive) in [
            ("eq", I32ComparisonPrimitive::Eq),
            ("ne", I32ComparisonPrimitive::Ne),
            ("slt", I32ComparisonPrimitive::Lt),
            ("sle", I32ComparisonPrimitive::Le),
            ("sgt", I32ComparisonPrimitive::Gt),
            ("sge", I32ComparisonPrimitive::Ge),
        ] {
            assert_eq!(
                I32ComparisonPrimitive::from_llvm_predicate(name),
                Some(primitive)
            );
        }
        for unsupported in ["cmp", "lt", "ult", "ule", "ugt", "uge"] {
            assert_eq!(I32ComparisonPrimitive::from_llvm_predicate(unsupported), None);
        }
    }

    #[test]
    fn boolean_llvm_opcodes_are_exact() {
        assert_eq!(
            BooleanPrimitive::from_llvm_opcode("and"),
            Some(BooleanPrimitive::And)
        );
        assert_eq!(
            BooleanPrimitive::from_llvm_opcode("or"),
            Some(BooleanPrimitive::Or)
        );
        assert_eq!(BooleanPrimitive::from_llvm_opcode("xor"), None);
    }
}
