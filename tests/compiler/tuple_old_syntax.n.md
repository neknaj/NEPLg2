# tuple_old_syntax

旧タプル記法の丸括弧を専用の診断で拒否する。要素の構築には `Tuple:` と字下げを使う。

## old_tuple_literal_call_is_rejected

neplg2:test[compile_fail]
diag_codes: parser.parentheses_not_allowed
```neplg2

#entry main
#indent 4
#target core

fn take <.T> %fn .T i32 \t:
    7

fn main %fn void i32 \void:
    take (1, true)
```

## old_tuple_literal_construct_is_rejected

neplg2:test[compile_fail]
diag_codes: parser.parentheses_not_allowed
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let t (3, true)
    0
```

## old_tuple_type_annotation_is_rejected

neplg2:test[compile_fail]
diag_codes: parser.token.unexpected
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let t %i32,i32 Tuple:
        1
        2
    0
```

## old_tuple_field_access_dot_index_is_rejected

neplg2:test[compile_fail]
diag_codes: parser.identifier.expected, parser.token.unexpected
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let t Tuple:
        1
        2
    t.0
```

## old_tuple_field_access_dot_index_nested_is_rejected

neplg2:test[compile_fail]
diag_codes: parser.identifier.expected
```neplg2

#entry main
#indent 4
#target core

fn main %fn void i32 \void:
    let t Tuple:
        Tuple:
            1
            2
        3
    t.0.1
```
