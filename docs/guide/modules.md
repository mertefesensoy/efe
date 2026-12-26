# Modules

When a program grows, split it into several files. Each file is a module, and a module can use what another one offers.

## Two files

Save these two in the same folder. The first one is `rooms.efe`:

```efe
// rooms.efe
/// A room in metres.
pub struct Room {
    width: f32;
    length: f32;
}

pub fn area(room: Room) -> f32 {
    room.width * room.length
}

fn price_per_metre() -> f32 {
    12.5
}

pub fn floor_price(room: Room) -> f32 {
    area(room) * price_per_metre()
}
```

The second one is `house.efe`:

```efe
// house.efe
import rooms;

fn main() {
    let kitchen = rooms.Room(width: 3.0, length: 4.0);
    print("area", rooms.area(kitchen));
    print("floor", rooms.floor_price(kitchen));
}
```

`efe run house.efe` finds the other file on its own:

```text
area 12.0
floor 150.0
```

- **`import rooms;`** at the top of a file opens `rooms.efe` from the same folder.
- **`rooms.area(…)`** uses something from it. The name in front says where it comes from.
- **`pub`** means that other files may use it. Everything else belongs to its own file.
- **`///`** is a comment that describes what stands right below it.

## What isn't `pub` stays inside

```efe
// secret.efe
import rooms;

fn main() {
    print(rooms.price_per_metre());
}
```

```text
error: `rooms.price_per_metre` is private
 --> secret.efe:5:17
  |
5 |     print(rooms.price_per_metre());
  |                 ^^^^^^^^^^^^^^^

secret.efe: 1 error
```

So you can change `price_per_metre` later, and know that no other file depends on it.

## Folders, and other names

A module can be in a folder. This is `tools/numbers.efe`:

```efe
// tools/numbers.efe
pub let DOZEN = 12;

pub fn double(x: i64) -> i64 {
    2 * x
}
```

A dot in the `import` stands for the folder, and `as` gives the module another name in this file:

```efe
// eggs.efe
import tools.numbers;
import tools.numbers as n;

fn main() {
    print(numbers.DOZEN, numbers.double(4));
    print(n.double(numbers.DOZEN));
}
```

```text
12 8
24
```

Upper and lower case count, also on Windows: `import Rooms;` doesn't find `rooms.efe`. And two files can't import each other.

## Try it

1. Add a function `around(room: Room) -> f32` to `rooms.efe` for the length of all four walls, and use it in `house.efe`.
2. Leave out its `pub`, and read the error.
3. Write `import room;` in place of `import rooms;`. What does Efe say?

## In short

| You want | You write |
|---|---|
| To use `rooms.efe` | `import rooms;` |
| To use `tools/numbers.efe` | `import tools.numbers;` |
| Another name for it | `import tools.numbers as n;` |
| To let other files use something | `pub fn …`, `pub struct …`, `pub let …` |

The [reference](../reference.md#modules) has every rule.
