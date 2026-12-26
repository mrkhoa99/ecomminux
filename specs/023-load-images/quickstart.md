# Quickstart: Load images

```bash
cargo test -p ecomminux-files fetch
cargo test -p catalog --test load_images
cargo test -p start --test copies
cargo test --release -p catalog --test load_images -- --ignored --nocapture
```

By hand: put a photo into a folder and run `python3 -m http.server 8000` there. Start the shop with
`ECOMMINUX_FETCH_FROM=127.0.0.1`, and load a line with the address `http://127.0.0.1:8000/photo.jpg`. Without the setting,
the image is in the list of missing images with the code `not_public`.
