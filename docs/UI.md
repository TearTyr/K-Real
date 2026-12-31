# UI specification (draft)

What the UI kit promises, and how far the prototype is. The prototype is
`apps/lib/ui.kv`, with an example in `apps/uidemo.kv`:

```bash
kravo build apps/uidemo.kv -o uidemo
./uidemo play tab enter tab
./uidemo repl
```

It is written in Kravo, because app code will be too, so the API has to be tried
there. Code in another language comes in only when something needs it: a GPU, fonts,
or an Android surface.

## Model

```
use "./lib/ui.kv" as ui

app = ui.new_app(30, 6)
count = ui.state(app, 0)

when counter(cx):
    return ui.column([
        ui.label("Count: {ui.read(cx, count)}"),
        ui.button("Add", when(): ui.write(count, count.value + 1) end)
    ])
end

ui.mount(app, ui.component("counter", counter))
print ui.frame(app)
```

1. **Elements** are plain values that describe the screen. Making one draws nothing.
2. **Nodes** are the retained tree. A node lives as long as its place on screen does.
3. **State** lives outside the tree. Only `read(cx, state)` subscribes a component.
4. **Components** are the unit of rebuilding.

A frame runs four steps, and each one skips what did not change:

| Step | Does | Skips |
|---|---|---|
| `flush` | Reruns components whose state changed | Components that did not read it |
| `measure` | Works out sizes from the top | Clean nodes given the same space |
| `place` | Sets final rectangles | Clean nodes whose rectangle is the same |
| `paint` | Redraws damaged rectangles | Everything outside them |

## Rules

- **Identity.** A child is matched by `key`, or by position among siblings without
  one, and must be the same kind. A matched child keeps its focus. Two siblings
  cannot share a key.
- **Updates.** Several writes before a frame cause one rebuild. Parents rebuild
  before children. Writing an equal value does nothing, so pass a new list or map
  instead of changing the old one.
- **No writes while building.** A `view` that writes state is an error.
- **Errors.** An error in a `view` or handler reaches the caller. If a `view`
  failed, the tree may be half updated: call `mount` again.
- **Unknown style names, bad sizes and bad `align` values are errors.**
- **Focus** follows reading order and wraps. It is cleared when its control goes.
- **Semantics.** `semantics(app)` lists each text and button with its role, label,
  rectangle and focus. New controls must appear there from the start.

## Layout

`row` and `column` take `gap`, `pad`, `align` (`start`, `center`, `end`,
`stretch`, which is the default), and any element takes `grow`, `w` and `h`.

- Children without `grow` get their natural size. The rest share what is left in
  proportion to `grow`. Units that do not divide evenly go to the first ones.
- Text wraps at spaces. A word longer than the line is split.
- Nothing is drawn outside its parent. Children that do not fit are cut off.
- Sizes are whole units. The prototype draws one character per unit.

## Tests

The tests in `ui.kv` need no display. `kreal test apps/lib/ui.kv` runs them until `kravo test`
is there, with a `kreal` built from this source. The main one makes
120 random edits, resizes and focus moves. After each it checks that the partial
repaint equals a full repaint, and that the tree equals one built from nothing.
Any new skip or cache must keep that test passing.

## Not in the prototype

Text input and the on-screen keyboard, scrolling and long lists, images, colour
and themes, animation, navigation, async work, and right-to-left text. Width is
counted in characters, so wide characters and emoji are measured wrongly. Nothing
has been timed on a phone yet, so there are no speed claims.

## Findings about the language

- A closure captures a loop's *variable*, not its current value. Handlers made in a
  `for each` all see the last item. Build lists with `items.map(when(item): ...)`,
  which gives each handler its own `item`.
- `list + list` is an error; there is no short way to join two lists.
- A trailing block argument would read better than `button("Add", when(): ... end)`.

## Open questions

1. Should `for each` give closures a new variable per turn?
2. Pixels or density-independent units, and when do sizes stop being whole numbers?
3. Should a component name the state it uses, so that `kravo check` can verify it?
4. Which text shaping approach works on Android without a large dependency?
