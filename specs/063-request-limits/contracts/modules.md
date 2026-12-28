# Contract for modules: Request limits

`Endpoint::counts_as(50)`: one request counts as 50. Use it where the work is expensive, or where somebody could guess a secret.

```rust
Endpoint::command::<AskReset>(Method::Post, "/password-resets").counts_as(50)
```

For a server of your own: `Api::with_limits(Limits::new(3000, 8, proxies))`, and serve the router with `into_make_service_with_connect_info::<SocketAddr>()`.
