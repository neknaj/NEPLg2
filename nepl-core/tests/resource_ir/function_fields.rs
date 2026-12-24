use super::{compile_resource_source_with_target, CompileTarget};

const EXAMPLE: &str = r#"
#entry main
#indent 4
#target core
#import "core/field" as field
#import "core/math/i32" as *

struct Pending<.T,.U>:
    value %.T
    transform %fn .T .U

fn delay <.T,.U> %fn .T fn fn .T .U Pending .T .U \x\f:
    Pending x f

fn drive <.T,.U> %fn Pending .T .U .U \task:
    let f $read
    let x field::get task "value"
    f x

fn double %fn i32 i32 \x:
    mul 2 x

fn main %fn void i32 \void:
    let task delay 3 @double
    drive task
"#;

#[test]
fn reading_a_generic_callback_preserves_the_input_field() {
    let source = EXAMPLE.replace("$read", r#"field::get task "transform""#);
    compile_resource_source_with_target(&source, CompileTarget::Wasm).unwrap();
}

#[test]
fn borrowing_a_generic_callback_preserves_the_input_field() {
    let source = EXAMPLE.replace("$read", r#"*field::get_ref &task "transform""#);
    compile_resource_source_with_target(&source, CompileTarget::Wasm).unwrap();
}
