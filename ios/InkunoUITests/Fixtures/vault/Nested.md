# Nested blocks

Blocks inside other blocks: quotes, alerts, lists and table cells.

## Math in a table

| Quantity | Formula | Value |
|---|---|---|
| Area | $\pi r^2$ | 12.57 |
| Energy | $E = mc^2$ | **big** |
| Sum | $\sum_{i=1}^{n} i$ | `n(n+1)/2` |

## Code in a quote

> A quoted snippet:
>
> ```rust
> fn main() {
>     println!("hello");
> }
> ```
>
> Text after the code.

## Mermaid in a quote

> ```mermaid
> flowchart LR
>   A[Draft] --> B[Review] --> C[Publish]
> ```

## Display math in a quote

> $$
> \int_0^1 x^2\,dx = \frac{1}{3}
> $$

## Table in a quote

> | Name | Role |
> |---|---|
> | Ana | Design |
> | Ben | Build |

## Blocks in an alert

> [!NOTE]
> An alert with code and a table:
>
> ```sh
> cargo test --locked
> ```
>
> | Key | Action |
> |---|---|
> | F9 | Focus |

> [!WARNING]
> $$
> a^2 + b^2 = c^2
> $$

## Blocks in a list

- A step with code:

  ```python
  print("in a list")
  ```

- A step with a table:

  | A | B |
  |---|---|
  | 1 | $x^2$ |

- A step with a formula:

  $$
  e^{i\pi} + 1 = 0
  $$

## Nested quote with a list

> > - one
> > - [ ] a task due:2026-11-22 p1 #travel
> > - two with $x_1$
