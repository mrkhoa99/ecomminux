# Quickstart: Image sizes

How to check the feature. The answers are in the [contract](contracts/http.md).

```bash
cargo test -p ecomminux-files resize         # each type of image, colours, direction, limits
cargo test -p catalog --test copies          # products, lists, old images, clean-up
cargo test -p start-tests --test copies      # workers that are killed
```

By hand, with a shop that runs as in the [guide](../../docs/guides/product-images.md):

1. Send a photo from a phone, and save it for a product.
2. Read the product at once: `copies` is empty. Read it again after 3 seconds: there are up to 4.
3. Open the copy with the width 640 in a browser. It has the same direction and colours as the photo.
4. Look at `jobs` in `/status` on the operator address. Nothing is waiting or given up.
