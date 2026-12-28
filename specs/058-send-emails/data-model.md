# Data Model: Send emails

The module has no tables. Its settings, each also for a market or a channel:

| Setting | Default |
|---|---|
| `email.server` | none, needed |
| `email.port` | 587 |
| `email.encryption` | `starttls`. Also `tls` and `none` |
| `email.user` | empty: the server needs none |
| `email.password` | a secret. Needed if there is a user. The variable is `ECOMMINUX_EMAIL_PASSWORD` |
| `email.sender` | none, needed |
| `email.sender_name` | empty |
| `email.reset_link` | none, needed. With one `{code}` |
| `email.reset_subject` | an English one |
| `email.reset_text` | an English one. With `{link}` |
