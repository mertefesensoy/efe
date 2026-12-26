# The forms of `efe-ir 1` at its freeze

[`efe-ir 1`](../../../../docs/ir/efe-ir-1.md) is frozen, and this is what it was then: every
form that its text can have, and the nine blocks of its grammar. A new, removed or changed
form needs `efe-ir 2`, so this file changes only with that. `EFE_BLESS` doesn't write it.

`inventory.rs` compares it with the compiler's own lists and with the specification. The
other files here are the goldens from the same day, which the reader must always read and
print back exactly.

## Forms

```text
bound: eq
bound: float
bound: int
bound: key
bound: number
built-in: abs
built-in: argmax
built-in: bytes
built-in: ceil
built-in: chars
built-in: concat
built-in: cos
built-in: cross_entropy
built-in: embed
built-in: exp
built-in: expand
built-in: finite
built-in: floor
built-in: format
built-in: from_bits
built-in: from_utf8
built-in: from_utf8_lossy
built-in: gelu
built-in: get
built-in: has
built-in: insert
built-in: keys
built-in: last
built-in: len
built-in: load_bytes
built-in: load_idx
built-in: log
built-in: max
built-in: maximum
built-in: mean
built-in: min
built-in: minimum
built-in: norm
built-in: normal
built-in: ones
built-in: ones_like
built-in: parameters
built-in: parse
built-in: pop
built-in: print_text
built-in: push
built-in: randint
built-in: read_bytes
built-in: read_text
built-in: relu
built-in: remove
built-in: reshape
built-in: round
built-in: sample
built-in: sigmoid
built-in: sin
built-in: softmax
built-in: sqrt
built-in: sum
built-in: tanh
built-in: to_bits
built-in: transpose
built-in: unembed
built-in: uniform
built-in: values
built-in: wrapping_add
built-in: wrapping_mul
built-in: wrapping_sub
built-in: write_bytes
built-in: write_text
built-in: zeros
built-in: zeros_like
check reason: annotation
check reason: dropped_return
check reason: dropped_tail
check reason: field
check reason: item
check reason: loaded
check reason: loaded_bytes
check reason: return
check reason: scalar_logic
constant: bool constant
constant: float constant
constant: integer constant
constant: string constant
constant: unit constant
declaration: enum
declaration: fn
declaration: global
declaration: layer
declaration: struct
element type: bf16
element type: bool
element type: f16
element type: f32
element type: f64
element type: f8e4m3
element type: f8e5m2
element type: i16
element type: i32
element type: i4
element type: i64
element type: i8
element type: u16
element type: u32
element type: u64
element type: u8
function: global initializer
function: item function
function: member initializer
function: method
member: buffer
member: param
op: adapt
op: add
op: and
op: and_then
op: array
op: bitand
op: bitor
op: bitxor
op: call
op: call.method
op: check
op: check.call
op: condition
op: const
op: convert
op: dim
op: dim.unbound
op: div
op: enum.new
op: eq
op: field
op: field by name
op: field_set
op: field_set by name
op: for
op: ge
op: global.get
op: grad
op: gt
op: if
op: index
op: index_set
op: layer.new
op: le
op: list.new
op: local.get
op: local.set
op: lt
op: map.new
op: match
op: matmul
op: mul
op: ne
op: neg
op: not
op: or
op: or_else
op: pow
op: print
op: range
op: rem
op: return
op: shl
op: shr
op: struct.new
op: sub
op: unreachable
op: while
op: yield
option: axis
option: high
option: low
option: mean
option: std
option: temperature
pattern: bool pattern
pattern: integer pattern
pattern: pattern ..b
pattern: pattern _
pattern: pattern a..
pattern: pattern a..b
pattern: string pattern
pattern: variant pattern
type: ()
type: @E[str]
type: @L
type: @S[3, str]
type: D
type: T
type: _
type: bool
type: list[str]
type: map[str, ()]
type: never
type: own @L
type: range
type: str
type: tensor[f32; ..R]
type: tensor[f32; 3]
type: tensor[f32; @SIDE]
type: tensor[f32; N]
type: tensor[f32; _]
type: tensor[f32]
type: unknown
type: {float}
type: {integer}
```

## Grammar

Section 3. File structure:

```ebnf
File    = Header, [ NL, Decls ] ;
Header  = "efe-ir 1", NL ;
Decls   = Layouts, { NL, Global }, { NL, Function }
        | Global, { NL, Global }, { NL, Function }
        | Function, { NL, Function } ;
Layouts = Layout, { Layout } ;
Layout  = Enum | Struct | Layer ;
```

Section 5. Locations:

```ebnf
Location = "@", [ Label, ":" ], Pos, "..", Pos ;
Label    = "std" | Name ;
Pos      = Nat, ":", Nat ;   (* line, column *)
```

Section 6. Types:

```ebnf
Type    = Builtin | "()" | "str" | "range" | "never" | "unknown"
        | "{integer}" | "{float}" | "_"
        | "tensor[", Elem, "]"
        | "tensor[", Elem, ";", SP, Dims, "]"
        | "list[", Type, "]" | "map[", Type, ",", SP, Type, "]"
        | [ "own", SP ], "@", Name, [ "[", Args, "]" ]
        | Ident ;                                (* a variable *)
Elem    = Builtin | "{integer}" | "{float}" | "_" | Ident ;
Builtin = "bool" | "i4" | "i8" | "i16" | "i32" | "i64"
        | "u8" | "u16" | "u32" | "u64"
        | "f16" | "bf16" | "f32" | "f64" | "f8e4m3" | "f8e5m2" ;
Dims    = Dim, { ",", SP, Dim } ;
Dim     = "_" | ".." | "..", Ident | Size ;
Size    = [ "-" ], Term, { SP, ( "+" | "-" ), SP, Term } ;
Term    = Nat | [ Nat, SP, "*", SP ], Atom, { SP, "*", SP, Atom } ;
Atom    = Ident | "@", Name ;                    (* a variable, a constant *)
Args    = Arg, { ",", SP, Arg } ;
Arg     = "_" | Size | Type ;                    (* sizes, then types *)
```

Section 7. Declarations:

```ebnf
Enum    = "enum", SP, "@", Name, [ Params ], [ Where ], SP, "{", SP, [ Variant, { ",", SP, Variant } ], SP, "}", NL ;
Variant = Ident, [ "(", Field, { ",", SP, Field }, ")" ] ;
Struct  = "struct", SP, "@", Name, [ Params ], [ Where ], SP, "{", SP, [ Field, { ",", SP, Field } ], SP, "}", NL ;
Field   = Ident, ":", SP, Type ;
Params  = "[", Param, { ",", SP, Param }, "]" ;
Param   = Ident | "..", Ident | "dtype", SP, Ident | "type", SP, Ident ;
Where   = SP, "where", SP, Bound, { ",", SP, Bound } ;
Bound   = Ident, ":", SP, ( "eq" | "key" | "float" | "int" | "number" ) ;
Layer   = "layer", SP, "@", Name, [ "[", Ident, { ",", SP, Ident }, "]" ], SP, "{", NL,
          { "  ", ( "param" | "buffer" ), SP, Ident, ":", SP, Type, [ SP, "=", SP, "@", Member ], NL },
          { "  fn", SP, Ident, SP, "=", SP, "@", Member, NL },
          "}", NL ;
Member  = Name, "::", Ident, [ "::", Ident ] ;
```

Section 7. Declarations:

```ebnf
Global = "global", SP, "@", Name, ":", SP, Type, [ SP, "untyped" ], SP, Location, SP, Body ;
```

Section 7. Declarations:

```ebnf
Function = "fn", SP, "@", ( Name | Member ), [ Params ], "(", [ FnParam, { ",", SP, FnParam } ], ")",
           [ SP, "->", SP, Type ], [ Where ], [ SP, "tape" ], SP, Location, SP, Body ;
FnParam  = "%", Ident, ":", SP, Type, [ SP, "size_of", SP, Ident ] ;
Body     = "{", NL, { "  local", SP, Slot, ":", SP, Type, NL }, Region(1), "}", NL ;
```

Section 8. Bodies:

```ebnf
Region(d) = { Line(d) } ;               (* indented 2 * d spaces *)
Line(d)   = Indent(d), ( Assign | Unit ), NL, [ Regions(d) ] ;
Assign    = Value, SP, "=", SP, OpText, SP, ":", SP, Type, SP, Location, [ SP, "{" ] ;
Unit      = OpText, SP, Location, [ SP, "{" ] ;
```

Section 8. Bodies:

```ebnf
Arm     = Pattern, SP, "=>", SP, "{" ;
Pattern = "@", Name, "::", Ident, [ "(", Bind, { ",", SP, Bind }, ")" ]
        | Alt, { SP, "|", SP, Alt } ;
Bind    = Ident, ":", SP, Value, SP, ":", SP, Type ;   (* defines Value *)
Alt     = "@", Name, "::", Ident | Integer | Integer, "..", [ Integer ] | "..", Integer
        | "true" | "false" | String | "_" ;
```

Section 10. Constants:

```ebnf
Const   = Integer | Float | "true" | "false" | String | "()" ;
Float   = [ "-" ], Digits, ( ".", Digits, [ Exp ] | Exp ) ;
Exp     = ( "e" | "E" ), [ "+" | "-" ], Digits ;
String  = '"', { Char | Escape }, '"' ;
Escape  = "\\", ( '"' | "\\" | "n" | "t" | "r" | "0" | "u{", Hex, "}" ) ;
```
