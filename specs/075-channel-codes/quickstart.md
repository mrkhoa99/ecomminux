# Quickstart: Channels by their code

1. Set up an empty database. Look at the channels: there is `default`.
2. Add a product and a price in USD. Open the market and the channel.
3. Search without a channel: the product is there.
4. Put it in the cart at `/v1/cart/channels/default/lines`, and order it.
5. Search with `channel=fr`: 404.
6. Try to change the currency of the market: 422 `in_use`.
