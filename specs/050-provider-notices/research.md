# Research: Provider notices

## 1. A notice is a hint

**Decision**: the shop only learns which payment to look at, and asks the company.

**Rationale**: then the order of notices does not matter, a repeat is harmless, and a forged one cannot make anything look paid. There is one place that decides about a
result. **Refused**: read the state from the notice, and compare times or numbers. Each company has other rules for them, and one mistake loses money.

## 2. Answer first, ask later

**Decision**: save a job, answer, and ask in the job. **Rationale**: companies wait only some seconds, and send the notice again without an answer. **Refused**: ask before
the answer. A slow company would get errors because of its own slowness.

## 3. One question for many notices

**Decision**: a mark on the payment. The first notice sets it and adds a job. Others only count. An answer removes the mark if no notice has come since the question began.

**Rationale**: a notice during a question may know more than the answer. So the shop must ask again, but only once. A mark that is older than two days does not count:
its job was given up.

## 4. Unknown payments

**Decision**: accepted, with the same answer as for others. **Rationale**: an error would make the company send it again for days, and some companies then switch the address
off. If the shop does not know the reference yet, it is asking already, and its own jobs find the result.

## 5. Who is it from?

**Decision**: the provider checks it. It gets all headers and the exact bytes. **Rationale**: every company signs in another way. Without a signature, a notice can still only
cause a question.

## 6. The endpoint

**Decision**: a new kind in the framework, without a caller, a retry key and JSON. **Rationale**: some companies send `Authorization` with their own password, which would be
refused as a wrong key of the shop.
