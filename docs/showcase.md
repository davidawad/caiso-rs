# Showcase

Real program output, generated offline with no network and no keys. The data is invented and keeps the real upstream layout.

```sh
docs/showcase/make-screenshots.sh           # both stages
docs/showcase/make-screenshots.sh --text    # run the command (needs cargo)
docs/showcase/make-screenshots.sh --render  # SVG and PNG (needs rsvg-convert, from librsvg)
```

## Day-ahead prices and their components from an invented file

```sh
cargo run -q --example showcase
```

![Day-ahead prices and their components from an invented file](showcase/showcase.png)
