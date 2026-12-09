---
title: Stress test
tags: [stress, markdown, fixture]
date: 2026-12-08
---

# H1 Heading

## H2 Heading

### H3 Heading

#### H4 Heading

##### H5 Heading

###### H6 Heading

Setext level one
================

Setext level two
----------------

Plain text with **bold**, *italic*, ~~strikethrough~~, `inline code`, a [link to Example](https://example.com), a wiki link to [[Inbox]], a tag #stress-test and a date @2026-12-08.

A long wrapping paragraph: the editor has to break this sentence over several rows, keep the same left edge on every row, and move the caret across the wrap without losing its place. Each row should end at the column edge, the words should not split in the middle, and the bold and italic words inside it, such as **this bold phrase** and *this italic one*, should keep their faces when the line breaks between them. The paragraph goes on for a while on purpose, so that a phone-width column wraps it into many rows and a desktop window wraps it into a few.

- Level one, first
  - Level two, first
    - Level three, first
    - Level three, second
  - Level two, second
- Level one, second

1. Ordered one
   1. Ordered two
      1. Ordered three
2. Ordered back at one

- [x] Checked task
- [ ] Unchecked task
  - [x] Nested checked
  - [ ] Nested unchecked with `code` and a [[Inbox]] link

> First paragraph of a quote, with *emphasis* and a [link](https://example.com).
>
> Second paragraph of the same quote.
>
> > A nested quote inside it.
> > It has two lines.

> [!note] Heads up
> A callout body with **bold** and `code`.
> A second line of the callout.

```rust
use std::collections::HashMap;

/// Counts the words of a text.
fn count(text: &str) -> HashMap<&str, usize> {
    let mut map = HashMap::new();
    for word in text.split_whitespace() {
        *map.entry(word).or_insert(0) += 1;
    }
    map
}
```

```python
def fib(n: int) -> list[int]:
    seq = [0, 1]
    while len(seq) < n:
        seq.append(seq[-1] + seq[-2])
    return seq[:n]
```

```json
{
  "name": "stress",
  "version": 3,
  "tags": ["markdown", "fixture"],
  "enabled": true
}
```

```
A plain fence with no language, and   spaces   kept as they are.
```

```text
THIS IS A VERY LONG LINE INSIDE A CODE FENCE THAT SHOULD NOT WRAP AND SHOULD OVERFLOW THE BLOCK HORIZONTALLY SO THAT THE SCROLL OR THE CLIP CAN BE CHECKED BY EYE: 0123456789 0123456789 0123456789 0123456789 0123456789 END
```

| Left | Center | Right |
|:-----|:------:|------:|
| `code` | centred | 1,234 |
| plain | **bold** | 42 |
| A long cell that keeps going well past the usual width of a column so that it has to wrap or clip in a narrow window | *italic* | 7 |

---

Footnote reference here.[^1] And a second one, with a name.[^stress]

![Chart](media/chart.png)

```mermaid
flowchart LR
    A[Idea] --> B{Written?}
    B -- yes --> C[Saved]
    B -- no --> D[Keep thinking]
    D --> B
```

Inline maths sits in a sentence: $a^2+b^2=c^2$ is the Pythagorean rule, $\alpha \beta \gamma$ are Greek letters, and $\frac{1}{2}$ is a half in the middle of the line.

A display block with an aligned environment:

$$
\begin{aligned}
(a+b)^2 &= a^2 + 2ab + b^2 \\
        &= (a+b)(a+b)
\end{aligned}
$$

A matrix:

$$
\begin{pmatrix} 1 & 2 & 3 \\ 4 & 5 & 6 \\ 7 & 8 & 9 \end{pmatrix}
$$

A sum, an integral and a limit:

$$
\sum_{k=1}^{\infty} \frac{1}{k^2} = \frac{\pi^2}{6} \qquad \int_{0}^{\infty} e^{-x}\,dx = 1 \qquad \lim_{n \to \infty} \left(1 + \frac{1}{n}\right)^n = e
$$

A cube root of nested fractions:

$$
\sqrt[3]{\frac{x}{\frac{y}{\frac{1}{z}}}}
$$

A cases environment:

$$
f(x) = \begin{cases} x^2 & \text{if } x \ge 0 \\ -x & \text{otherwise} \end{cases}
$$

A wide formula, wider than a phone column:

$$
\sum_{n=1}^{\infty} \frac{(-1)^{n+1}}{n} \cdot \frac{x^{2n-1}}{2n-1} + \prod_{p \in \mathbb{P}} \left(1 - p^{-s}\right)^{-1} = \zeta(s) \cdot \Gamma(s) \cdot \sqrt{\frac{\pi}{\sin(\pi s)}} \cdot \int_{-\infty}^{\infty} e^{-t^{2}} \, dt
$$

A display block right before a code block:
$$
E = mc^2
$$
```rust
let energy = mass * C * C;
```

Two display blocks back to back:

$$
a = b + c
$$
$$
d = e \cdot f
$$

A display block inside a list item:

- The estimator is below.
  $$
  \hat{\beta} = (X^\top X)^{-1} X^\top y
  $$
- The next item, with $\lambda = 0.5$ in the text.

日本語のテキスト：これは日本語の段落です。漢字、ひらがな、カタカナが混ざっています。

Emoji in a line: 🚀 📝 ✅ 🧪, and a flag 🇫🇷 at the end.

[^1]: The first footnote, a single line.
[^stress]: A second footnote with `code`, *emphasis* and a [link](https://example.com).
