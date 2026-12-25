# Research: Safe Retries

Checked on 2026-12-25 with PostgreSQL 18 and a throwaway Python program. Nothing here was measured in Rust yet.

## 1. How a second copy is stopped

- **Decision**: the first statement of the transaction saves the key, with `INSERT ... ON CONFLICT DO NOTHING`. If another copy has the same key and is still open, PostgreSQL makes this statement wait. Then there are two cases: the first copy was saved, so we read its answer, or it failed, so we do the work.
- **Tested** with 1,000 groups of 5 identical requests at the same moment:

| Way | Groups with more than one order | Groups with different answers |
|---|---|---|
| Look for the key, do the work, save the key | **1,000** | 1,000 |
| **Save the key first (chosen)** | **0** | 0 |

- **Also tested**: when the first copy failed, the waiting one did the work. A request with another key did not wait. A waiting copy stopped at its time limit of 0.7 seconds.
- **Alternative**: an advisory lock on the key. It gave a middle time of 1.34 ms instead of 1.49 ms, but it needs a rule that everybody remembers to follow. The unique key is enforced by the database.

## 2. Cost

- **Tested**, middle time on a local database: 0.99 ms without a key, 1.49 ms with one, and 0.38 ms for a repeat. A request without a key uses the old path and pays nothing.

## 3. After a lost connection while saving

- **Decision**: with a key, run the same attempt again. It either finds the saved answer or does the work, so no separate lookup is needed.
- **Tested**: the first transaction was still open on the server and its `COMMIT` came late. The second attempt waited for it, and returned the first answer.
- **Time**: the first attempt can use up the time limit, so this attempt gets the command's limit once more.
- **Honest result**: if the second attempt fails *before* it holds the key, we still do not know what happened, and the caller gets `UnknownResult`. If it fails after that, the first one was certainly not saved, and the caller gets the real error.

## 4. Comparing two requests

- **Decision**: SHA-256 over the command's name and its input as JSON with sorted fields. `sha2` and `serde_json` become normal dependencies of `kernel`. sqlx already compiles `sha2`, so only the direct use is new.
- **Not chosen**: PostgreSQL's own `sha256`. The input would be sent to the server only for this, and could appear in its log.
- **Limit**: a fingerprint is not encryption. Somebody with access to the database could guess a short input and compare it.
- **Limit**: if an update of the program changes a command's fields, a request that is sent again after the update is refused as different. It is never done twice. A new optional field can avoid this by not being written when it is empty.

## 5. The saved answer

- **Decision**: JSON text, saved in the same transaction. If a newer program cannot read it, the caller gets the new error `AlreadyDone`, and nothing is repeated.

## 6. Errors

- **Decision**: two new kinds, `KeyReused` and `AlreadyDone`. A caller must act differently on them than on a normal conflict.
- This extends the list in FR-009 of spec F3, so that spec is updated in the same change.

## 7. Many copies at once

- **Limit**: each waiting copy uses one database connection until the first copy ends, at most for the time limit. Many identical requests could use all connections of one program for some seconds. Limiting requests for each caller belongs to F9.
